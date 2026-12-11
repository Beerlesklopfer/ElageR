// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Small outbound HTTP/1.1 client (AI endpoints, web search): one request per
//! connection, http or https (system-independent Mozilla roots), JSON in and out.

use std::path::Path;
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
    let (authority, path) = match rest.find(['/', '?']) {
        Some(i) if rest[i..].starts_with('?') => (&rest[..i], format!("/{}", &rest[i..])),
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() || authority.contains('@') {
        bail!("Ungültige Adresse: {url}");
    }
    let default_port = if tls { 443 } else { 80 };
    let port_of = |p: &str| p.parse::<u16>().with_context(|| format!("Ungültiger Port in {url}"));
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        // [::1] or [::1]:8080
        let (h, after) = v6.split_once(']').ok_or_else(|| anyhow!("Ungültige Adresse: {url}"))?;
        match after.strip_prefix(':') {
            Some(p) => (h.to_string(), port_of(p)?),
            None if after.is_empty() => (h.to_string(), default_port),
            None => bail!("Ungültige Adresse: {url}"),
        }
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), port_of(p)?),
            None => (authority.to_string(), default_port),
        }
    };
    Ok(Target { tls, host, port, path })
}

/// Mozilla's roots plus the certificates of `ca` (PEM file, e.g. an intranet CA).
fn tls_config(ca: Option<&Path>) -> Result<Arc<rustls::ClientConfig>> {
    use rustls::pki_types::pem::PemObject;
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if let Some(ca) = ca {
        let certs = rustls::pki_types::CertificateDer::pem_file_iter(ca)
            .and_then(|i| i.collect::<Result<Vec<_>, _>>())
            .with_context(|| format!("CA-Zertifikat {} nicht lesbar (PEM erwartet)", ca.display()))?;
        if certs.is_empty() {
            bail!("CA-Zertifikat {}: kein Zertifikat gefunden", ca.display());
        }
        for c in certs {
            roots.add(c).with_context(|| format!("CA-Zertifikat {} ungültig", ca.display()))?;
        }
    }
    Ok(Arc::new(
        rustls::ClientConfig::builder_with_provider(crate::tls::provider())
            .with_safe_default_protocol_versions()
            .expect("ring supports the default TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth(),
    ))
}

/// Options of a request: `timeout` covers the whole exchange, `ca` adds a trusted CA (PEM).
#[derive(Clone, Copy)]
pub struct Opts<'a> {
    pub timeout: Duration,
    pub ca: Option<&'a Path>,
}

impl Opts<'_> {
    pub fn timeout(timeout: Duration) -> Opts<'static> {
        Opts { timeout, ca: None }
    }
}

/// One request; returns status and body.
pub async fn request(method: &str, url: &str, headers: &[(&str, String)], body: Option<Vec<u8>>, o: Opts<'_>) -> Result<(u16, Bytes)> {
    let t = parse(url)?;
    let timeout = o.timeout;
    // the connection task is ended with the request (a timeout must not leave the
    // remote side generating for nobody)
    let mut conn_task: Option<tokio::task::JoinHandle<()>> = None;
    let conn_slot = &mut conn_task;
    let fut = async {
        let tcp = tokio::net::TcpStream::connect((t.host.as_str(), t.port)).await.with_context(|| format!("{}:{} nicht erreichbar", t.host, t.port))?;
        let host = if t.host.contains(':') { format!("[{}]", t.host) } else { t.host.clone() };
        let host_header = if (t.tls && t.port == 443) || (!t.tls && t.port == 80) { host } else { format!("{host}:{}", t.port) };
        let mut req = hyper::Request::builder().method(method).uri(&t.path).header("host", host_header).header("user-agent", concat!("ElageR/", env!("CARGO_PKG_VERSION")));
        for (k, v) in headers {
            req = req.header(*k, v.as_str());
        }
        let req = req.body(Full::new(Bytes::from(body.unwrap_or_default())))?;
        let resp = if t.tls {
            let name = rustls::pki_types::ServerName::try_from(t.host.clone()).map_err(|_| anyhow!("Ungültiger Hostname: {}", t.host))?;
            let stream = tokio_rustls::TlsConnector::from(tls_config(o.ca)?).connect(name, tcp).await.with_context(|| format!("TLS mit {} fehlgeschlagen", t.host))?;
            let (mut send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
            *conn_slot = Some(tokio::spawn(async move { let _ = conn.await; }));
            send.send_request(req).await?
        } else {
            let (mut send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp)).await?;
            *conn_slot = Some(tokio::spawn(async move { let _ = conn.await; }));
            send.send_request(req).await?
        };
        let status = resp.status().as_u16();
        let bytes = Limited::new(resp.into_body(), MAX_BODY).collect().await.map_err(|e| anyhow!("Antwort nicht lesbar: {e}"))?.to_bytes();
        Ok::<_, anyhow::Error>((status, bytes))
    };
    let r = tokio::time::timeout(timeout, fut).await;
    if let Some(c) = conn_task {
        c.abort();
    }
    r.map_err(|_| anyhow!("Keine Antwort von {} nach {} s", t.host, timeout.as_secs()))?
}

/// The server's error text of a failed request: `error.message`, else the start of the body.
fn error_text(body: &[u8]) -> String {
    let v: Option<J> = serde_json::from_slice(body).ok();
    v.as_ref()
        .and_then(|v| v.pointer("/error/message").or_else(|| v.get("error")).or_else(|| v.get("message")))
        .and_then(|m| m.as_str().map(str::to_string))
        .unwrap_or_else(|| String::from_utf8_lossy(&body[..body.len().min(300)]).into_owned())
}

/// A request answered with a status other than 2xx; shown as `HTTP <status>: <text>`.
/// Kept as a type so callers can tell e.g. "model cannot read images" apart.
#[derive(Debug)]
pub struct HttpStatus {
    pub status: u16,
    /// the server's error text (see `error_text`)
    pub text: String,
}

impl std::fmt::Display for HttpStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HTTP {}: {}", self.status, self.text)
    }
}

impl std::error::Error for HttpStatus {}

/// POST JSON, expect JSON back (status 2xx).
pub async fn post_json(url: &str, headers: &[(&str, String)], body: &J, o: Opts<'_>) -> Result<J> {
    let mut h = vec![("content-type", "application/json".to_string()), ("accept", "application/json".to_string())];
    h.extend(headers.iter().cloned());
    let (status, bytes) = request("POST", url, &h, Some(serde_json::to_vec(body)?), o).await?;
    if !(200..300).contains(&status) {
        return Err(HttpStatus { status, text: error_text(&bytes) }.into());
    }
    serde_json::from_slice(&bytes).context("Antwort ist kein JSON")
}

/// GET, expect JSON back (status 2xx).
pub async fn get_json(url: &str, headers: &[(&str, String)], o: Opts<'_>) -> Result<J> {
    let mut h = vec![("accept", "application/json".to_string())];
    h.extend(headers.iter().cloned());
    let (status, bytes) = request("GET", url, &h, None, o).await?;
    if !(200..300).contains(&status) {
        return Err(HttpStatus { status, text: error_text(&bytes) }.into());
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
        let t = parse("http://[::1]/v1").unwrap();
        assert!(t.host == "::1" && t.port == 80 && t.path == "/v1");
        let t = parse("http://h:1234?x=1").unwrap();
        assert!(t.host == "h" && t.port == 1234 && t.path == "/?x=1");
        assert!(parse("http://[::1]x/").is_err());
        assert!(parse("ftp://x").is_err());
        assert!(parse("http://user@host/").is_err());
    }
}
