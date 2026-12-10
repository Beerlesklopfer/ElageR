// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! AI chat of the camera window: ElageR itself asks a language model
//! (OpenAI-compatible endpoint, e.g. a local server) about the pictures of the
//! microscope. The model may only read the inventory (the read-only MCP tools),
//! search the web (SearXNG), ask the user back and propose a place to put the
//! part away; booking stays with the user.
//!
//! Endpoints are sections `[KI <name>]` of ElageR's settings with `Url` (base,
//! e.g. `http://host:1234/v1`), `ApiKey` and `Modell`; `[KI] Standard` names the
//! default one, `[KI] Suche` the SearXNG address. Read on every request.

use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};

use crate::api::Shared;
use crate::db::RowExt;
use crate::settings::ElagerIni;

/// Rounds of tool calls in one turn before the model must answer.
const MAX_ROUNDS: usize = 8;
/// A tool result is cut to this many characters (small local models, context).
const MAX_TOOL_CHARS: usize = 6000;
/// Earlier messages kept.
const MAX_HISTORY: usize = 30;
/// The whole turn (all rounds and searches) ends after this.
const DEADLINE: Duration = Duration::from_secs(300);
/// Longest text of one message taken from the browser.
const MAX_TEXT: usize = 4000;

/// The inventory tools the model gets (all read-only MCP tools).
const STOCK_TOOLS: &[&str] = &["search", "get_part", "box_contents", "list_boxes", "list_packages", "list_parts", "knowledge_page", "list_datasheets"];

#[derive(Debug, Clone, Serialize)]
pub struct Endpoint {
    pub name: String,
    /// not shown: may name internal hosts or carry a key in its query
    #[serde(skip)]
    pub url: String,
    pub model: String,
    #[serde(skip)]
    pub key: Option<String>,
    /// extra trusted CA (PEM file) for an https endpoint with an own certificate
    #[serde(skip)]
    pub ca: Option<std::path::PathBuf>,
    pub default: bool,
}

/// Endpoints of the settings, the default one first.
pub fn endpoints(ini: &ElagerIni) -> Vec<Endpoint> {
    let default = ini.get("KI", "Standard");
    let mut out: Vec<Endpoint> = ini
        .sections()
        .into_iter()
        .filter_map(|sec| {
            let name = sec.strip_prefix("KI ").or_else(|| sec.strip_prefix("ki "))?.trim().to_string();
            let url = ini.get(&sec, "Url")?;
            Some(Endpoint {
                default: default.as_deref().is_some_and(|d| d.eq_ignore_ascii_case(&name)),
                model: ini.get(&sec, "Modell").unwrap_or_default(),
                key: ini.get(&sec, "ApiKey"),
                ca: ini.get(&sec, "CA").map(std::path::PathBuf::from),
                url: url.trim_end_matches('/').to_string(),
                name,
            })
        })
        .collect();
    if !out.iter().any(|e| e.default) {
        if let Some(e) = out.first_mut() {
            e.default = true;
        }
    }
    out.sort_by_key(|e| !e.default);
    out
}

/// One message of the conversation as the browser keeps it.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Msg {
    /// user | assistant
    pub role: String,
    #[serde(default)]
    pub content: String,
    /// Pictures as data URLs (JPEG/PNG), only on user messages.
    #[serde(default)]
    pub images: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ChatReq {
    /// Endpoint name; empty = the default one.
    #[serde(default)]
    pub endpoint: Option<String>,
    pub messages: Vec<Msg>,
}

/// A place the model proposes to put the part away; the user confirms it.
#[derive(Debug, Clone, Serialize)]
pub struct Putaway {
    pub variant_id: i64,
    pub part_id: i64,
    pub part: String,
    pub box_id: i64,
    pub r#box: String,
    pub compartment: Option<String>,
    pub quantity: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct ChatReply {
    pub reply: String,
    /// The model asks the user something (answer in the next message).
    pub question: bool,
    pub putaway: Vec<Putaway>,
    /// Tools used, for the user to follow: name and a short argument text.
    pub steps: Vec<J>,
    pub endpoint: String,
    pub model: String,
}

const SYSTEM: &str = "Du bist der Bauteil-Assistent der Lagerverwaltung ElageR. Der Benutzer zeigt dir Elektronikbauteile unter dem Mikroskop oder der Kamera \
(Bilder sind oft schwarz-weiß und kontrastverstärkt, damit der Aufdruck lesbar wird). Deine Aufgaben: \
1. Bauteil bestimmen: Gehäuse (Pinzahl, Bauform, z. B. SOT-23, SOIC-8, TSSOP-16, 0805), Aufdruck lesen, Hersteller-Logo erkennen. \
SMD-Codes und Aufdrucke mit web_search nachschlagen (z. B. „SMD code A7 SOT-23“ oder die Teilenummer mit „datasheet“). \
2. Im Bestand suchen (search, get_part, list_parts) und sagen, ob und wo es liegt (Kiste, Fach, Menge). \
3. Beim Einlagern einen Platz vorschlagen: passende vorhandene Variante und Kiste/Fach (box_contents, list_boxes), dann propose_putaway aufrufen. Du buchst nie selbst. \
Wenn du dir nicht sicher bist (Aufdruck unlesbar, mehrere Kandidaten, Menge unbekannt), frag mit ask_user nach, statt zu raten — z. B. „Bitte schräg beleuchten“ oder „Wie viele Stück?“. \
Antworte kurz und auf Deutsch. Nenne Unsicherheit offen. Erfinde keine Lagerplätze oder Bestände: nur, was die Werkzeuge liefern.";

fn own_tools() -> Vec<J> {
    vec![
        json!({"type": "function", "function": {"name": "web_search", "description": "Web search (SearXNG): datasheets, SMD marking codes, manufacturer logos. Returns title, url and snippet of the best hits.", "parameters": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]}}}),
        json!({"type": "function", "function": {"name": "ask_user", "description": "Ask the user a question and end your turn (e.g. better light, another angle, quantity, which candidate). The answer comes as the next message.", "parameters": {"type": "object", "properties": {"question": {"type": "string"}}, "required": ["question"]}}}),
        json!({"type": "function", "function": {"name": "propose_putaway", "description": "Propose to put the part away: a variant of an existing part into a box and compartment. The user sees a button and confirms; nothing is booked by this call.", "parameters": {"type": "object", "properties": {"variant_id": {"type": "integer"}, "box_id": {"type": "integer"}, "compartment": {"type": "string", "description": "compartment number like \"07\" or \"15v\""}, "quantity": {"type": "number"}}, "required": ["variant_id", "box_id"]}}}),
    ]
}

fn short(v: &J) -> String {
    let s = v.to_string();
    if s.chars().count() > 120 { format!("{}…", s.chars().take(120).collect::<String>()) } else { s }
}

fn cut(s: String) -> String {
    if s.chars().count() <= MAX_TOOL_CHARS {
        return s;
    }
    format!("{}… (gekürzt)", s.chars().take(MAX_TOOL_CHARS).collect::<String>())
}

/// Picture data URL check: only images, so nothing else is passed on.
fn image_ok(u: &str) -> bool {
    ["data:image/jpeg;base64,", "data:image/png;base64,", "data:image/webp;base64,"].iter().any(|p| u.starts_with(p))
}

/// The conversation as OpenAI messages; pictures only with the latest user message.
fn build_messages(history: &[Msg]) -> Result<Vec<J>> {
    let hist = &history[history.len().saturating_sub(MAX_HISTORY)..];
    let last_user = hist.iter().rposition(|m| m.role == "user");
    let mut out = vec![json!({"role": "system", "content": SYSTEM})];
    for (i, m) in hist.iter().enumerate() {
        if m.content.chars().count() > MAX_TEXT {
            bail!("Nachricht zu lang (höchstens {MAX_TEXT} Zeichen)");
        }
        match m.role.as_str() {
            "assistant" => out.push(json!({"role": "assistant", "content": m.content})),
            "user" => {
                if Some(i) == last_user && !m.images.is_empty() {
                    let mut parts = vec![json!({"type": "text", "text": if m.content.trim().is_empty() { "Was ist das?" } else { m.content.as_str() }})];
                    for img in m.images.iter().take(4) {
                        if !image_ok(img) {
                            bail!("Bild ist keine JPEG/PNG/WebP-Daten-URL");
                        }
                        parts.push(json!({"type": "image_url", "image_url": {"url": img}}));
                    }
                    out.push(json!({"role": "user", "content": parts}));
                } else {
                    let note = if m.images.is_empty() { "" } else { " [Bild]" };
                    out.push(json!({"role": "user", "content": format!("{}{note}", m.content)}));
                }
            }
            r => bail!("Unbekannte Rolle: {r}"),
        }
    }
    if last_user.is_none() {
        bail!("Keine Frage gestellt");
    }
    Ok(out)
}

async fn web_search(ini: &ElagerIni, q: &str) -> Result<J> {
    let base = ini.get("KI", "Suche").ok_or_else(|| anyhow!("Keine Websuche eingerichtet (Einstellungen: [KI] Suche = SearXNG-Adresse)"))?;
    let url = format!("{}/search?format=json&q={}", base.trim_end_matches('/'), percent_encoding::utf8_percent_encode(q, percent_encoding::NON_ALPHANUMERIC));
    let r = crate::httpc::get_json(&url, &[], crate::httpc::Opts::timeout(Duration::from_secs(20))).await?;
    let hits: Vec<J> = r
        .get("results")
        .and_then(J::as_array)
        .map(|a| a.iter().take(6).map(|h| json!({"title": h.get("title"), "url": h.get("url"), "snippet": h.get("content")})).collect())
        .unwrap_or_default();
    Ok(json!({"results": hits}))
}

/// Checks a proposal against the database and names its part and box.
async fn putaway(st: &Shared, a: &J) -> Result<Putaway> {
    let vid = a.get("variant_id").and_then(J::as_i64).ok_or_else(|| anyhow!("variant_id fehlt"))?;
    let bid = a.get("box_id").and_then(J::as_i64).ok_or_else(|| anyhow!("box_id fehlt"))?;
    let v = st.db.query("SELECT v.Bauteil_ID AS bauteil_id, b.Bezeichnung AS bauteil FROM bauteilvariante v JOIN bauteil b ON b.ID = v.Bauteil_ID WHERE v.ID = ?", &[crate::db::Value::Int(vid)]).await?;
    let v = v.first().ok_or_else(|| anyhow!("Variante #{vid} gibt es nicht"))?;
    let k = st.db.query("SELECT Bezeichnung AS name FROM kiste WHERE ID = ?", &[crate::db::Value::Int(bid)]).await?;
    let k = k.first().ok_or_else(|| anyhow!("Kiste #{bid} gibt es nicht"))?;
    let compartment = a.get("compartment").and_then(|c| match c {
        J::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        J::Number(n) => Some(n.to_string()),
        _ => None,
    });
    let quantity = a.get("quantity").and_then(J::as_f64).filter(|q| q.is_finite() && *q >= 0.0);
    Ok(Putaway {
        variant_id: vid,
        part_id: v.int("bauteil_id").unwrap_or(0),
        part: v.text("bauteil").unwrap_or_default(),
        box_id: bid,
        r#box: k.text("name").unwrap_or_default(),
        compartment,
        quantity,
    })
}

pub async fn chat(st: &Shared, req: ChatReq) -> Result<ChatReply> {
    match tokio::time::timeout(DEADLINE, chat_turn(st, req)).await {
        Ok(r) => r,
        Err(_) => Err(anyhow!("Die KI hat nicht innerhalb von {} Minuten geantwortet", DEADLINE.as_secs() / 60)),
    }
}

async fn chat_turn(st: &Shared, req: ChatReq) -> Result<ChatReply> {
    let ini = ElagerIni::load(st.elager_ini.clone())?;
    let eps = endpoints(&ini);
    if eps.is_empty() {
        bail!("Keine KI eingerichtet: in den Einstellungen (ElageR) einen Abschnitt [KI <Name>] mit Url, ApiKey und Modell anlegen");
    }
    let ep = match req.endpoint.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => eps.iter().find(|e| e.name.eq_ignore_ascii_case(n)).ok_or_else(|| anyhow!("KI-Endpunkt „{n}“ ist nicht eingerichtet"))?,
        None => &eps[0],
    };
    if ep.model.is_empty() {
        bail!("KI-Endpunkt „{}“: Modell fehlt (Einstellung Modell)", ep.name);
    }
    let mut messages = build_messages(&req.messages)?;
    let mut tools = crate::mcp::chat_tools(STOCK_TOOLS);
    tools.extend(own_tools());
    let headers: Vec<(&str, String)> = ep.key.iter().map(|k| ("authorization", format!("Bearer {k}"))).collect();
    let url = format!("{}/chat/completions", ep.url);
    let mut steps = Vec::new();
    let mut proposals = Vec::new();
    for round in 0..=MAX_ROUNDS {
        // last round: no tools, the model must answer
        // (the tools stay listed: some servers refuse earlier tool messages without them)
        let mut body = json!({"model": ep.model, "messages": messages, "temperature": 0.2, "tools": tools});
        if round == MAX_ROUNDS {
            body["tool_choice"] = json!("none");
        }
        let opts = crate::httpc::Opts { timeout: DEADLINE, ca: ep.ca.as_deref() };
        let r = crate::httpc::post_json(&url, &headers, &body, opts).await.map_err(|e| anyhow!("KI „{}“: {e:#}", ep.name))?;
        let msg = r.pointer("/choices/0/message").cloned().ok_or_else(|| anyhow!("KI „{}“: Antwort ohne Nachricht", ep.name))?;
        let calls = msg.get("tool_calls").and_then(J::as_array).cloned().unwrap_or_default();
        if calls.is_empty() {
            let reply = msg.get("content").and_then(J::as_str).unwrap_or("").trim().to_string();
            // small models often ask back in plain text instead of calling ask_user
            let question = reply.ends_with('?');
            return Ok(ChatReply { reply, question, putaway: proposals, steps, endpoint: ep.name.clone(), model: ep.model.clone() });
        }
        messages.push(json!({"role": "assistant", "content": msg.get("content").cloned().unwrap_or(J::Null), "tool_calls": calls}));
        for c in &calls {
            let id = c.get("id").and_then(J::as_str).unwrap_or("").to_string();
            let name = c.pointer("/function/name").and_then(J::as_str).unwrap_or("").to_string();
            // arguments as a JSON string (OpenAI) or, by some servers, as an object
            let args: J = match c.pointer("/function/arguments") {
                Some(J::String(s)) => serde_json::from_str(s).unwrap_or(json!({})),
                Some(o @ J::Object(_)) => o.clone(),
                _ => json!({}),
            };
            steps.push(json!({"tool": name, "args": short(&args)}));
            if name == "ask_user" {
                let q = args.get("question").and_then(J::as_str).unwrap_or("").trim().to_string();
                let text = msg.get("content").and_then(J::as_str).map(str::trim).filter(|s| !s.is_empty());
                let reply = match text {
                    Some(t) if !q.is_empty() && !t.contains(&q) => format!("{t}\n\n{q}"),
                    Some(t) => t.to_string(),
                    None => q,
                };
                return Ok(ChatReply { reply, question: true, putaway: proposals, steps, endpoint: ep.name.clone(), model: ep.model.clone() });
            }
            let result = match name.as_str() {
                "web_search" => web_search(&ini, args.get("query").and_then(J::as_str).unwrap_or("")).await,
                "propose_putaway" => putaway(st, &args).await.map(|p| {
                    let v = json!({"ok": true, "shown_to_user": &p});
                    proposals.push(p);
                    v
                }),
                n if STOCK_TOOLS.contains(&n) => crate::mcp::call_readonly(st, n, &args).await,
                n => Err(anyhow!("Unbekanntes Werkzeug: {n}")),
            };
            let text = match result {
                Ok(v) => cut(v.to_string()),
                Err(e) => format!("Fehler: {e:#}"),
            };
            messages.push(json!({"role": "tool", "tool_call_id": id, "content": text}));
        }
    }
    Err(anyhow!("KI „{}“ hat nach {MAX_ROUNDS} Werkzeugrunden nicht geantwortet", ep.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ini(text: &str) -> ElagerIni {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("ElageR.ini");
        std::fs::write(&p, text).unwrap();
        let i = ElagerIni::load(p).unwrap();
        drop(dir);
        i
    }

    #[test]
    fn endpoints_come_from_ki_sections() {
        let i = ini("[KI]\nStandard=Zwei\n[KI Eins]\nUrl=http://a:1/v1/\nModell=m1\nApiKey=k1\n[KI Zwei]\nUrl=http://b/v1\nModell=m2\n[KI Ohne]\nModell=x\n[Server]\nBind=x\n");
        let e = endpoints(&i);
        assert_eq!(e.len(), 2, "a section without Url is left out");
        assert_eq!(e[0].name, "Zwei");
        assert!(e[0].default && e[0].key.is_none());
        assert_eq!(e[1].url, "http://a:1/v1");
        assert_eq!(e[1].key.as_deref(), Some("k1"));
        let shown = serde_json::to_string(&e).unwrap();
        assert!(!shown.contains("k1"), "keys never leave the server: {shown}");
    }

    #[test]
    fn first_endpoint_is_default_without_setting() {
        let e = endpoints(&ini("[KI A]\nUrl=http://a/v1\n[KI B]\nUrl=http://b/v1\n"));
        assert!(e[0].default && e[0].name == "A" && !e[1].default);
    }

    #[test]
    fn pictures_go_with_the_last_question_only() {
        let img = "data:image/jpeg;base64,AAAA".to_string();
        let h = vec![
            Msg { role: "user".into(), content: "Was ist das?".into(), images: vec![img.clone()] },
            Msg { role: "assistant".into(), content: "Ein IC.".into(), images: vec![] },
            Msg { role: "user".into(), content: "Und jetzt?".into(), images: vec![img.clone()] },
        ];
        let m = build_messages(&h).unwrap();
        assert_eq!(m.len(), 4);
        assert_eq!(m[1]["content"], "Was ist das? [Bild]");
        assert_eq!(m[3]["content"][1]["image_url"]["url"], img.as_str());
        let bad = vec![Msg { role: "user".into(), content: "x".into(), images: vec!["file:///etc/passwd".into()] }];
        assert!(build_messages(&bad).is_err());
        assert!(build_messages(&[]).is_err());
    }
}
