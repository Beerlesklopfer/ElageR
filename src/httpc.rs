// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Small outbound HTTP/1.1 client (AI endpoints, web search): one request per
//! connection, http or https (system-independent Mozilla roots), JSON in and out.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use serde_json::Value as J;

/// Largest answer read (a chat answer or search results are far smaller).
const MAX_BODY: usize = 8 * 1024 * 1024;

struct Target {
    tls: bool,
    host: String,
    port: u16,
    /// path with query, starting with '/'
    path: String,
}

fn parse(url: &str) -> Result<Target> {
    let (tls, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        bail!("Adresse muss mit http:// oder https:// beginnen: {url}");
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        bail!("Ungültige Adresse: {url}");
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || authority.starts_with('[') => {
            (h.trim_matches(|c| c == '[' || c == ']').to_string(), p.parse::<u16>().with_context(|| format!("Ungültiger Port in {url}"))?)
        }
        _ => (authority.trim_matches(|c| c == '[' || c == ']').to_string(), if tls { 443 } else { 80 }),
    };
    Ok(Target { tls, host, port, path: path.to_string() })
}

fn tls_config() -> Arc<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Arc::new(
        rustls::ClientConfig::builder_with_provider(crate::tls::provider())
            .with_safe_default_protocol_versions()
            .expect("ring supports the default TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

/// One request; returns status and body. `timeout` covers the whole exchange.
pub async fn request(method: &str, url: &str, headers: &[(&str, String)], body: Option<Vec<u8>>, timeout: Duration) -> Result<(u16, Bytes)> {
    let t = parse(url)?;
    let fut = async {
        let tcp = tokio::net::TcpStream::connect((t.host.as_str(), t.port)).await.with_context(|| format!("{}:{} nicht erreichbar", t.host, t.port))?;
        let host_header = if (t.tls && t.port == 443) || (!t.tls && t.port == 80) { t.host.clone() } else { format!("{}:{}", t.host, t.port) };
        let mut req = hyper::Request::builder().method(method).uri(&t.path).header("host", host_header).header("user-agent", concat!("ElageR/", env!("CARGO_PKG_VERSION")));
        for (k, v) in headers {
            req = req.header(*k, v.as_str());
        }
        let req = req.body(Full::new(Bytes::from(body.unwrap_or_default())))?;
        let resp = if t.tls {
            let name = rustls::pki_types::ServerName::try_from(t.host.clone()).map_err(|_| anyhow!("Ungültiger Hostname: {}", t.host))?;
            let stream = tokio_rustls::TlsConnector::from(tls_config()).connect(name, tcp).await.with_context(|| format!("TLS mit {} fehlgeschlagen", t.host))?;
            let (mut send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
            tokio::spawn(conn);
            send.send_request(req).await?
        } else {
            let (mut send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp)).await?;
            tokio::spawn(conn);
            send.send_request(req).await?
        };
        let status = resp.status().as_u16();
        let bytes = Limited::new(resp.into_body(), MAX_BODY).collect().await.map_err(|e| anyhow!("Antwort nicht lesbar: {e}"))?.to_bytes();
        Ok::<_, anyhow::Error>((status, bytes))
    };
    tokio::time::timeout(timeout, fut).await.map_err(|_| anyhow!("Keine Antwort von {} nach {} s", t.host, timeout.as_secs()))?
}

/// The server's error text of a failed request: `error.message`, else the start of the body.
fn error_text(body: &[u8]) -> String {
    let v: Option<J> = serde_json::from_slice(body).ok();
    v.as_ref()
        .and_then(|v| v.pointer("/error/message").or_else(|| v.get("error")).or_else(|| v.get("message")))
        .and_then(|m| m.as_str().map(str::to_string))
        .unwrap_or_else(|| String::from_utf8_lossy(&body[..body.len().min(300)]).into_owned())
}

/// POST JSON, expect JSON back (status 2xx).
pub async fn post_json(url: &str, headers: &[(&str, String)], body: &J, timeout: Duration) -> Result<J> {
    let mut h = vec![("content-type", "application/json".to_string()), ("accept", "application/json".to_string())];
    h.extend(headers.iter().cloned());
    let (status, bytes) = request("POST", url, &h, Some(serde_json::to_vec(body)?), timeout).await?;
    if !(200..300).contains(&status) {
        bail!("HTTP {status}: {}", error_text(&bytes));
    }
    serde_json::from_slice(&bytes).context("Antwort ist kein JSON")
}

/// GET, expect JSON back (status 2xx).
pub async fn get_json(url: &str, headers: &[(&str, String)], timeout: Duration) -> Result<J> {
    let mut h = vec![("accept", "application/json".to_string())];
    h.extend(headers.iter().cloned());
    let (status, bytes) = request("GET", url, &h, None, timeout).await?;
    if !(200..300).contains(&status) {
        bail!("HTTP {status}: {}", error_text(&bytes));
    }
    serde_json::from_slice(&bytes).context("Antwort ist kein JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_split() {
        let t = parse("http://ai.example:1234/v1/chat/completions").unwrap();
        assert!(!t.tls && t.host == "ai.example" && t.port == 1234 && t.path == "/v1/chat/completions");
        let t = parse("https://search.example/search?q=x").unwrap();
        assert!(t.tls && t.port == 443 && t.path == "/search?q=x");
        let t = parse("http://[::1]:8080").unwrap();
        assert!(t.host == "::1" && t.port == 8080 && t.path == "/");
        assert!(parse("ftp://x").is_err());
        assert!(parse("http://user@host/").is_err());
    }
}
