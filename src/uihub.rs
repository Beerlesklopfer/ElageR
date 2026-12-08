// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Remote control of open GUIs by the AI.
//!
//! Every browser tab with ElageR keeps a WebSocket (`/api/ui/ws`, wss:// under
//! TLS) to the instance and reports where it is (page, open record). AI tools
//! (`ui_*` in `mcp`) send it commands – go to a page, open a record, search,
//! show a message – and wait for the tab's answer. Nothing here writes to the
//! database: what the AI changes still goes through the checked domain functions.

use axum::extract::ws::{Message, WebSocket};
use serde_json::{json, Value as J};
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};

/// How long a command waits for the tab's answer.
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a connecting tab has to say hello (and show its token).
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest accepted message from a tab.
pub const MAX_MESSAGE: usize = 64 * 1024;
/// Tabs connected at once.
const MAX_TABS: usize = 64;
/// Messages queued for one tab; a tab that does not read gets no more commands.
const QUEUE: usize = 32;
/// Server ping interval; keeps proxies from cutting the line and finds dead tabs.
const PING_EVERY: Duration = Duration::from_secs(25);
/// A tab that sends nothing (not even a pong) this long is gone.
const IDLE_LIMIT: Duration = Duration::from_secs(60);
/// Longest wait for one send to a tab.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);

struct Client {
    user: String,
    since: String,
    /// Last state report: view, id, sub, query, title, visible, focused.
    state: J,
    /// Last report with the tab visible (picks the default target); None: never seen.
    seen: Option<Instant>,
    tx: mpsc::Sender<String>,
}

type Answer = Result<J, String>;

#[derive(Default)]
struct Inner {
    next: u64,
    clients: BTreeMap<u64, Client>,
    /// Command id → (client id, waiting caller).
    pending: HashMap<u64, (u64, oneshot::Sender<Answer>)>,
}

#[derive(Default)]
pub struct UiHub {
    inner: Mutex<Inner>,
}

impl UiHub {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// New tab; returns its id and the queue of messages for it (None: too many tabs).
    pub fn register(&self, user: &str, state: J) -> Option<(u64, mpsc::Receiver<String>)> {
        let (tx, rx) = mpsc::channel(QUEUE);
        let mut g = self.lock();
        if g.clients.len() >= MAX_TABS {
            return None;
        }
        g.next += 1;
        let id = g.next;
        let since = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let seen = is_visible(&state).then(Instant::now);
        g.clients.insert(id, Client { user: user.to_string(), since, state, seen, tx });
        Some((id, rx))
    }

    /// Tab gone: its open commands fail at once instead of timing out.
    pub fn unregister(&self, id: u64) {
        let mut g = self.lock();
        g.clients.remove(&id);
        let gone: Vec<u64> = g.pending.iter().filter(|(_, (c, _))| *c == id).map(|(k, _)| *k).collect();
        for k in gone {
            if let Some((_, tx)) = g.pending.remove(&k) {
                let _ = tx.send(Err("Die Oberfläche wurde geschlossen".into()));
            }
        }
    }

    pub fn update(&self, id: u64, state: J) {
        let mut g = self.lock();
        if let Some(c) = g.clients.get_mut(&id) {
            if is_visible(&state) {
                c.seen = Some(Instant::now());
            }
            c.state = state;
        }
    }

    /// Answer of a tab to command `cmd`; only the tab that got it may answer.
    pub fn resolve(&self, client: u64, cmd: u64, answer: Answer) {
        let mut g = self.lock();
        if g.pending.get(&cmd).is_some_and(|(c, _)| *c == client) {
            if let Some((_, tx)) = g.pending.remove(&cmd) {
                let _ = tx.send(answer);
            }
        }
    }

    /// Connected tabs (of `user`, if given), visible and most recently used first.
    pub fn list(&self, user: Option<&str>) -> Vec<J> {
        let g = self.lock();
        let mut v: Vec<(&u64, &Client)> = g.clients.iter().filter(|(_, c)| user.is_none_or(|u| c.user.eq_ignore_ascii_case(u))).collect();
        v.sort_by_key(|(_, c)| std::cmp::Reverse(rank(c)));
        v.into_iter()
            .map(|(id, c)| {
                json!({
                    "client_id": id,
                    "user": c.user,
                    "connected_since": c.since,
                    "idle_seconds": c.seen.map(|s| s.elapsed().as_secs()),
                    "state": c.state,
                })
            })
            .collect()
    }

    /// Sends `cmd` to tab `target`, by default to the visible tab used last
    /// (of `user`, if given), and waits for its answer.
    pub async fn command(&self, target: Option<u64>, user: Option<&str>, cmd: &str, args: J) -> anyhow::Result<J> {
        let (rx, cmd_id) = {
            let mut g = self.lock();
            let client = match target {
                Some(t) => g.clients.contains_key(&t).then_some(t).ok_or_else(|| {
                    anyhow::anyhow!("Oberfläche #{t} ist nicht verbunden – ui_status zeigt die verbundenen")
                })?,
                None => g
                    .clients
                    .iter()
                    .filter(|(_, c)| user.is_none_or(|u| c.user.eq_ignore_ascii_case(u)))
                    .max_by_key(|(_, c)| rank(c))
                    .map(|(id, _)| *id)
                    .ok_or_else(|| match user {
                        Some(u) if !g.clients.is_empty() => {
                            let mut others: Vec<&str> = g.clients.values().map(|c| c.user.as_str()).collect();
                            others.sort_unstable();
                            others.dedup();
                            anyhow::anyhow!(
                                "Keine ElageR-Oberfläche von {u} verbunden (verbunden: {}) – mit user oder client_id eine andere wählen",
                                others.join(", ")
                            )
                        }
                        Some(u) => anyhow::anyhow!("Keine ElageR-Oberfläche von {u} verbunden"),
                        None => anyhow::anyhow!("Keine ElageR-Oberfläche verbunden – ElageR im Browser öffnen"),
                    })?,
            };
            g.next += 1;
            let cmd_id = g.next;
            let (tx, rx) = oneshot::channel();
            let msg = json!({"type": "cmd", "id": cmd_id, "cmd": cmd, "args": args}).to_string();
            let sent = g.clients.get(&client).map(|c| c.tx.try_send(msg));
            match sent {
                Some(Ok(())) => {}
                Some(Err(mpsc::error::TrySendError::Full(_))) => anyhow::bail!("Die Oberfläche #{client} kommt nicht hinterher – später erneut versuchen"),
                _ => anyhow::bail!("Die Oberfläche #{client} ist nicht mehr erreichbar"),
            }
            g.pending.insert(cmd_id, (client, tx));
            (rx, cmd_id)
        };
        // Removes the entry also when the caller is dropped mid-wait (MCP request cancelled).
        struct Forget<'a>(&'a UiHub, u64);
        impl Drop for Forget<'_> {
            fn drop(&mut self) {
                self.0.lock().pending.remove(&self.1);
            }
        }
        let _forget = Forget(self, cmd_id);
        let answer = tokio::time::timeout(ANSWER_TIMEOUT, rx).await;
        match answer {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err(e))) => Err(anyhow::anyhow!("Oberfläche: {e}")),
            Ok(Err(_)) => Err(anyhow::anyhow!("Die Oberfläche wurde geschlossen")),
            Err(_) => Err(anyhow::anyhow!("Die Oberfläche antwortet nicht (nach {} s)", ANSWER_TIMEOUT.as_secs())),
        }
    }
}

/// Fields a tab may report (state) or answer with (result).
const TAB_FIELDS: &[&str] = &["view", "id", "sub", "query", "path", "title", "visible", "focused", "shown"];

/// What a tab says goes into the AI's context: only known fields with plain
/// values, texts short and without control characters. A forged tab cannot
/// push arbitrary text (instructions) into the conversation this way.
pub fn clean(v: &J) -> J {
    let Some(o) = v.as_object() else { return J::Null };
    let mut out = serde_json::Map::new();
    for k in TAB_FIELDS {
        let val = match o.get(*k) {
            Some(J::String(t)) => J::String(t.chars().filter(|c| !c.is_control()).take(200).collect()),
            Some(x @ (J::Number(_) | J::Bool(_))) => x.clone(),
            // the page's query parameters: flat text pairs only
            Some(J::Object(q)) if *k == "query" => J::Object(
                q.iter()
                    .take(10)
                    .filter_map(|(qk, qv)| {
                        let qv = match qv {
                            J::String(t) => t.clone(),
                            J::Number(n) => n.to_string(),
                            _ => return None,
                        };
                        let short = |t: &str| t.chars().filter(|c| !c.is_control()).take(100).collect::<String>();
                        Some((short(qk), J::String(short(&qv))))
                    })
                    .collect(),
            ),
            _ => continue,
        };
        out.insert((*k).to_string(), val);
    }
    J::Object(out)
}

fn is_visible(state: &J) -> bool {
    state.get("visible").and_then(J::as_bool).unwrap_or(false)
}

/// Default target order: visible now, then most recently seen visible.
fn rank(c: &Client) -> (bool, Option<Instant>) {
    (is_visible(&c.state), c.seen)
}

/// Whether remote control is allowed at all: in the network only with a token.
pub fn allowed(st: &crate::api::AppState) -> Result<(), &'static str> {
    if !st.loopback_only && st.token.is_none() {
        return Err("Fernsteuerung im Netzwerk nur mit --token ([Server] Token)");
    }
    Ok(())
}

/// One GUI tab. First message: `{"type":"hello","token":…,"user":…,"state":{…}}`
/// (browsers cannot send an Authorization header on a WebSocket, and the token
/// does not belong into the URL). Then `state` reports and `result` answers.
pub async fn serve_tab(st: crate::api::Shared, mut ws: WebSocket) {
    let first_text = async {
        loop {
            match ws.recv().await {
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                Some(Ok(Message::Text(t))) if t.len() <= MAX_MESSAGE => return serde_json::from_str::<J>(&t).ok(),
                _ => return None,
            }
        }
    };
    let hello = tokio::time::timeout(HELLO_TIMEOUT, first_text).await.ok().flatten();
    let Some(hello) = hello.filter(|h| h["type"] == "hello") else {
        return close(ws, "hello", "hello erwartet").await;
    };
    if let Err(e) = allowed(&st) {
        return close(ws, "network", e).await;
    }
    if let Some(t) = &st.token {
        let given = hello["token"].as_str().unwrap_or("");
        if !crate::api::constant_eq(given.as_bytes(), t.as_bytes()) {
            return close(ws, "token", "Anmeldung erforderlich (Token)").await;
        }
    }
    let user: String = hello["user"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(50).collect();
    let user = if user.is_empty() { st.default_user.clone() } else { user };
    let Some((id, mut rx)) = st.ui.register(&user, clean(&hello["state"])) else {
        return close(ws, "busy", "Zu viele Oberflächen verbunden").await;
    };
    let welcome = json!({"type": "welcome", "client_id": id}).to_string();
    let mut ok = send(&mut ws, Message::Text(welcome.into())).await;
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + PING_EVERY, PING_EVERY);
    let mut last_heard = tokio::time::Instant::now();
    while ok {
        tokio::select! {
            out = rx.recv() => match out {
                Some(m) => ok = send(&mut ws, Message::Text(m.into())).await,
                None => break,
            },
            _ = ping.tick() => {
                if last_heard.elapsed() >= IDLE_LIMIT {
                    break;
                }
                ok = send(&mut ws, Message::Ping(Default::default())).await;
            }
            inc = ws.recv() => match inc {
                Some(Ok(Message::Text(t))) if t.len() <= MAX_MESSAGE => {
                    last_heard = tokio::time::Instant::now();
                    let Ok(m) = serde_json::from_str::<J>(&t) else { continue };
                    match m["type"].as_str() {
                        Some("state") => st.ui.update(id, clean(&m["state"])),
                        Some("result") => {
                            if let Some(cmd) = m["id"].as_u64() {
                                let answer = match m["ok"].as_bool() {
                                    Some(true) => Ok(clean(&m["data"])),
                                    // the reason reaches the AI as well: short, one line
                                    _ => Err(m["error"].as_str().unwrap_or("Fehler").chars().filter(|c| !c.is_control()).take(200).collect()),
                                };
                                st.ui.resolve(id, cmd, answer);
                            }
                        }
                        _ => {}
                    }
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => last_heard = tokio::time::Instant::now(),
                Some(Ok(Message::Text(_))) => break, // too long
                _ => break,
            },
        }
    }
    st.ui.unregister(id);
}

/// One send with a time limit; false: the tab is gone or stuck.
async fn send(ws: &mut WebSocket, m: Message) -> bool {
    matches!(tokio::time::timeout(SEND_TIMEOUT, ws.send(m)).await, Ok(Ok(())))
}

/// Refuses a tab. `code` tells the client whether retrying can help:
/// "token" and "network" need new settings, everything else may retry later.
async fn close(mut ws: WebSocket, code: &str, why: &str) {
    let _ = send(&mut ws, Message::Text(json!({"type": "error", "code": code, "error": why}).to_string().into())).await;
    let _ = send(&mut ws, Message::Close(None)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn command_roundtrip_and_errors() {
        let hub = std::sync::Arc::new(UiHub::default());
        let e = hub.command(None, None, "notify", json!({})).await.unwrap_err();
        assert!(e.to_string().contains("Keine ElageR-Oberfläche"), "{e}");

        let (a, mut rx_a) = hub.register("anna", json!({"view": "parts", "visible": true})).unwrap();
        let (hidden, _rx_h) = hub.register("anna", json!({"view": "parts", "visible": false})).unwrap();
        let (b, mut rx_b) = hub.register("bert", json!({"view": "orders", "visible": true})).unwrap();
        // b is visible and was seen last: default target; the hidden tab that came
        // after a never is
        assert_ne!(hub.list(None)[0]["client_id"], hidden);
        assert_eq!(hub.list(Some("ANNA")).len(), 2);
        let h = hub.clone();
        let call = tokio::spawn(async move { h.command(None, None, "navigate", json!({"view": "storage"})).await });
        let m: J = serde_json::from_str(&rx_b.recv().await.unwrap()).unwrap();
        assert_eq!(m["cmd"], "navigate");
        let cmd = m["id"].as_u64().unwrap();
        hub.resolve(a, cmd, Ok(json!("falsch"))); // a may not answer for b
        hub.resolve(b, cmd, Ok(json!({"path": "#/storage"})));
        assert_eq!(call.await.unwrap().unwrap()["path"], "#/storage");

        // a user's own tab, tab refuses
        let h = hub.clone();
        let call = tokio::spawn(async move { h.command(None, Some("anna"), "navigate", json!({})).await });
        let m: J = serde_json::from_str(&rx_a.recv().await.unwrap()).unwrap();
        hub.resolve(a, m["id"].as_u64().unwrap(), Err("ungespeicherte Änderungen".into()));
        assert!(call.await.unwrap().unwrap_err().to_string().contains("ungespeicherte"));

        // tab closes while a command waits
        let h = hub.clone();
        let call = tokio::spawn(async move { h.command(Some(a), None, "notify", json!({})).await });
        rx_a.recv().await.unwrap();
        hub.unregister(a);
        assert!(call.await.unwrap().unwrap_err().to_string().contains("geschlossen"));
        assert!(hub.command(Some(a), None, "notify", json!({})).await.unwrap_err().to_string().contains("nicht verbunden"));
        assert!(hub.command(None, Some("carl"), "notify", json!({})).await.unwrap_err().to_string().contains("von carl"));
        assert_eq!(hub.list(None).len(), 2);
        hub.unregister(hidden);
    }
}
