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
const MAX_MESSAGE: usize = 64 * 1024;

struct Client {
    user: String,
    since: String,
    /// Last state report: view, id, sub, query, title, visible, focused.
    state: J,
    /// Last report with the tab visible (picks the default target).
    seen: Instant,
    tx: mpsc::UnboundedSender<String>,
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

    /// New tab; returns its id and the queue of messages for it.
    pub fn register(&self, user: &str, state: J) -> (u64, mpsc::UnboundedReceiver<String>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut g = self.lock();
        g.next += 1;
        let id = g.next;
        let since = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        g.clients.insert(id, Client { user: user.to_string(), since, state, seen: Instant::now(), tx });
        (id, rx)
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
            if state.get("visible").and_then(J::as_bool).unwrap_or(true) {
                c.seen = Instant::now();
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

    /// Connected tabs, most recently used first.
    pub fn list(&self) -> Vec<J> {
        let g = self.lock();
        let mut v: Vec<(&u64, &Client)> = g.clients.iter().collect();
        v.sort_by(|a, b| b.1.seen.cmp(&a.1.seen));
        v.into_iter()
            .map(|(id, c)| {
                json!({
                    "client_id": id,
                    "user": c.user,
                    "connected_since": c.since,
                    "idle_seconds": c.seen.elapsed().as_secs(),
                    "state": c.state,
                })
            })
            .collect()
    }

    /// Sends `cmd` to tab `target` (default: the most recently used visible tab)
    /// and waits for its answer.
    pub async fn command(&self, target: Option<u64>, cmd: &str, args: J) -> anyhow::Result<J> {
        let (rx, cmd_id) = {
            let mut g = self.lock();
            let client = match target {
                Some(t) => g.clients.contains_key(&t).then_some(t).ok_or_else(|| {
                    anyhow::anyhow!("Oberfläche #{t} ist nicht verbunden – ui_status zeigt die verbundenen")
                })?,
                None => g
                    .clients
                    .iter()
                    .max_by_key(|(_, c)| c.seen)
                    .map(|(id, _)| *id)
                    .ok_or_else(|| anyhow::anyhow!("Keine ElageR-Oberfläche verbunden – ElageR im Browser öffnen"))?,
            };
            g.next += 1;
            let cmd_id = g.next;
            let (tx, rx) = oneshot::channel();
            let msg = json!({"type": "cmd", "id": cmd_id, "cmd": cmd, "args": args}).to_string();
            let sent = g.clients.get(&client).is_some_and(|c| c.tx.send(msg).is_ok());
            if !sent {
                anyhow::bail!("Die Oberfläche #{client} ist nicht mehr erreichbar");
            }
            g.pending.insert(cmd_id, (client, tx));
            (rx, cmd_id)
        };
        let answer = tokio::time::timeout(ANSWER_TIMEOUT, rx).await;
        self.lock().pending.remove(&cmd_id);
        match answer {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err(e))) => Err(anyhow::anyhow!("Oberfläche: {e}")),
            Ok(Err(_)) => Err(anyhow::anyhow!("Die Oberfläche wurde geschlossen")),
            Err(_) => Err(anyhow::anyhow!("Die Oberfläche antwortet nicht (nach {} s)", ANSWER_TIMEOUT.as_secs())),
        }
    }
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
    let hello = match tokio::time::timeout(HELLO_TIMEOUT, ws.recv()).await {
        Ok(Some(Ok(Message::Text(t)))) if t.len() <= MAX_MESSAGE => serde_json::from_str::<J>(&t).ok(),
        _ => None,
    };
    let Some(hello) = hello.filter(|h| h["type"] == "hello") else {
        return close(ws, "hello erwartet").await;
    };
    if let Err(e) = allowed(&st) {
        return close(ws, e).await;
    }
    if let Some(t) = &st.token {
        let given = hello["token"].as_str().unwrap_or("");
        if !crate::api::constant_eq(given.as_bytes(), t.as_bytes()) {
            return close(ws, "Anmeldung erforderlich (Token)").await;
        }
    }
    let user: String = hello["user"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(50).collect();
    let user = if user.is_empty() { st.default_user.clone() } else { user };
    let (id, mut rx) = st.ui.register(&user, hello["state"].clone());
    let _ = ws.send(Message::Text(json!({"type": "welcome", "client_id": id}).to_string().into())).await;
    loop {
        tokio::select! {
            out = rx.recv() => match out {
                Some(m) => if ws.send(Message::Text(m.into())).await.is_err() { break },
                None => break,
            },
            inc = ws.recv() => match inc {
                Some(Ok(Message::Text(t))) if t.len() <= MAX_MESSAGE => {
                    let Ok(m) = serde_json::from_str::<J>(&t) else { continue };
                    match m["type"].as_str() {
                        Some("state") => st.ui.update(id, m["state"].clone()),
                        Some("result") => {
                            if let Some(cmd) = m["id"].as_u64() {
                                let answer = match m["ok"].as_bool() {
                                    Some(true) => Ok(m.get("data").cloned().unwrap_or(J::Null)),
                                    _ => Err(m["error"].as_str().unwrap_or("Fehler").chars().take(500).collect()),
                                };
                                st.ui.resolve(id, cmd, answer);
                            }
                        }
                        _ => {}
                    }
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                Some(Ok(Message::Text(_))) => break, // too long
                _ => break,
            },
        }
    }
    st.ui.unregister(id);
}

async fn close(mut ws: WebSocket, why: &str) {
    let _ = ws.send(Message::Text(json!({"type": "error", "error": why}).to_string().into())).await;
    let _ = ws.send(Message::Close(None)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn command_roundtrip_and_errors() {
        let hub = std::sync::Arc::new(UiHub::default());
        let e = hub.command(None, "notify", json!({})).await.unwrap_err();
        assert!(e.to_string().contains("Keine ElageR-Oberfläche"), "{e}");

        let (a, mut rx_a) = hub.register("anna", json!({"view": "parts"}));
        let (b, mut rx_b) = hub.register("bert", json!({"view": "orders"}));
        // b reported last: default target
        let h = hub.clone();
        let call = tokio::spawn(async move { h.command(None, "navigate", json!({"view": "storage"})).await });
        let m: J = serde_json::from_str(&rx_b.recv().await.unwrap()).unwrap();
        assert_eq!(m["cmd"], "navigate");
        let cmd = m["id"].as_u64().unwrap();
        hub.resolve(a, cmd, Ok(json!("falsch"))); // a may not answer for b
        hub.resolve(b, cmd, Ok(json!({"path": "#/storage"})));
        assert_eq!(call.await.unwrap().unwrap()["path"], "#/storage");

        // explicit target, tab refuses
        let h = hub.clone();
        let call = tokio::spawn(async move { h.command(Some(a), "navigate", json!({})).await });
        let m: J = serde_json::from_str(&rx_a.recv().await.unwrap()).unwrap();
        hub.resolve(a, m["id"].as_u64().unwrap(), Err("ungespeicherte Änderungen".into()));
        assert!(call.await.unwrap().unwrap_err().to_string().contains("ungespeicherte"));

        // tab closes while a command waits
        let h = hub.clone();
        let call = tokio::spawn(async move { h.command(Some(a), "notify", json!({})).await });
        rx_a.recv().await.unwrap();
        hub.unregister(a);
        assert!(call.await.unwrap().unwrap_err().to_string().contains("geschlossen"));
        assert!(hub.command(Some(a), "notify", json!({})).await.unwrap_err().to_string().contains("nicht verbunden"));
        assert_eq!(hub.list().len(), 1);
    }
}
