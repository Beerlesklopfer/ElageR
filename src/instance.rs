// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Single instance: at most one ElageR process per database and per port.
//!
//! Every process that works on a database (server, standalone MCP, write
//! admin commands) claims a local IPC endpoint named after the database
//! identity (`db-<hash>`), a server additionally one per TCP port
//! (`port-<port>`):
//!
//! * Linux/macOS: Unix domain socket `<run dir>/<name>.sock` (dir 0700,
//!   socket 0600). The run dir is `$XDG_RUNTIME_DIR/elager`, else
//!   `/run/user/<uid>/elager`, else a `run` folder in the state dir. An
//!   exclusive `flock` on `<name>.lock`, held for the life of the process,
//!   makes claiming race-free; a socket file found while holding the lock is
//!   stale by definition and is removed.
//! * Windows: named pipe `\\.\pipe\elager-<name>`; creating the first pipe
//!   instance is atomic and acts as the lock.
//!
//! Protocol: newline-delimited JSON. The client's first line is the request:
//! `{"op":"hello"}` → one line with [`Hello`];
//! `{"op":"mcp","readonly":bool,"ai_user":"…"}` → `{"ok":true}`, then the
//! connection is an MCP JSON-RPC stream (one message per line, as stdio MCP),
//! served by the instance's own MCP handler with the AI actor.

use crate::api::Shared;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::watch;

/// Test-only escape hatch: `elager --mcp` opens the database itself instead of
/// talking to (or starting) the running instance.
pub const STANDALONE_ENV: &str = "ELAGER_MCP_STANDALONE";

// ---------------------------------------------------------------- identity

/// FNV-1a, 64 bit. Hand-written because std's DefaultHasher is not stable
/// across Rust versions, and endpoint names must be.
pub fn fnv1a64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn decode(s: &str) -> String {
    percent_encoding::percent_decode_str(s).decode_utf8_lossy().into_owned()
}

/// Stable identity of a database without credentials:
/// `sqlite:<absolute canonical path>` or `<postgres|mysql>://<host>:<port>/<db>`.
pub fn db_key(url: &str) -> Result<String> {
    let url = url.trim();
    if let Some(rest) = url.strip_prefix("sqlite:") {
        let rest = rest.strip_prefix("//").unwrap_or(rest);
        let file = decode(rest.split('?').next().unwrap_or(""));
        if file.is_empty() || file == ":memory:" {
            // private to this process, nothing to share
            return Ok(format!("sqlite::memory:#{}", std::process::id()));
        }
        let p = Path::new(&file);
        let abs = std::fs::canonicalize(p).or_else(|_| std::path::absolute(p)).with_context(|| format!("Pfad {file} nicht auflösbar"))?;
        let s = abs.display().to_string();
        // Windows file systems ignore case
        return Ok(format!("sqlite:{}", if cfg!(windows) { s.to_lowercase() } else { s }));
    }
    let (scheme, rest) = url.split_once("://").with_context(|| format!("Unbekannte Datenbank-URL '{}'", crate::db::redact_url(url)))?;
    let (backend, default_port) = match scheme.to_ascii_lowercase().as_str() {
        "postgres" | "postgresql" => ("postgres", 5432u16),
        "mysql" | "mariadb" => ("mysql", 3306),
        _ => bail!("Unbekannter Datenbanktyp in URL '{}'", crate::db::redact_url(url)),
    };
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (userinfo, hostport) = authority.rsplit_once('@').unwrap_or(("", authority));
    let user = decode(userinfo.split(':').next().unwrap_or(""));
    let (mut host, mut port) = if let Some(v6) = hostport.strip_prefix('[') {
        let (h, after) = v6.split_once(']').unwrap_or((v6, ""));
        (h.to_string(), after.strip_prefix(':').and_then(|p| p.parse().ok()))
    } else {
        match hostport.rsplit_once(':') {
            Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => (h.to_string(), p.parse().ok()),
            _ => (hostport.to_string(), None),
        }
    };
    host = decode(&host);
    let mut db = decode(path.trim_end_matches('/'));
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        match k {
            "host" | "socket" => host = decode(v),
            "port" => port = v.parse().ok().or(port),
            "dbname" => db = decode(v),
            _ => {}
        }
    }
    if db.is_empty() && backend == "postgres" {
        db = user; // PostgreSQL's default database is named after the user
    }
    let host = if host.is_empty() {
        "localhost".to_string()
    } else if host.starts_with('/') || host.contains('\\') {
        host // socket path or directory: case matters
    } else {
        match host.to_ascii_lowercase().as_str() {
            "127.0.0.1" | "::1" => "localhost".to_string(),
            h => h.to_string(),
        }
    };
    Ok(format!("{backend}://{host}:{}/{db}", port.unwrap_or(default_port)))
}

/// 16 hex digits naming the endpoint of a database.
pub fn db_hash(key: &str) -> String {
    format!("{:016x}", fnv1a64(key.as_bytes()))
}

/// What an endpoint guards.
#[derive(Clone, Debug)]
pub enum Kind {
    Db(String),
    Port(u16),
}

impl Kind {
    pub fn db(url: &str) -> Result<Kind> {
        Ok(Kind::Db(db_hash(&db_key(url)?)))
    }
    fn name(&self) -> String {
        match self {
            Kind::Db(h) => format!("db-{h}"),
            Kind::Port(p) => format!("port-{p}"),
        }
    }
}

// ---------------------------------------------------------------- hello

/// Answer to `{"op":"hello"}`.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Hello {
    pub elager: String,
    pub pid: u32,
    /// Database URL without password.
    pub db: String,
    /// HTTP address (serve only).
    pub bind: Option<String>,
    /// serve | mcp | admin
    pub mode: String,
    pub readonly: bool,
    #[serde(default)]
    pub ai_readonly: bool,
    /// OS user running the instance.
    pub user: String,
    #[serde(default)]
    pub endpoint: String,
}

impl Hello {
    pub fn new(db: &str, bind: Option<std::net::SocketAddr>, mode: &str, readonly: bool, ai_readonly: bool) -> Hello {
        Hello {
            elager: env!("CARGO_PKG_VERSION").into(),
            pid: std::process::id(),
            db: db.into(),
            bind: bind.map(|b| b.to_string()),
            mode: mode.into(),
            readonly,
            ai_readonly,
            user: crate::domain::os_user(),
            endpoint: String::new(),
        }
    }

    /// Browser URL of the instance, if it has an HTTP server.
    pub fn url(&self) -> Option<String> {
        let b: std::net::SocketAddr = self.bind.as_deref()?.parse().ok()?;
        Some(if b.ip().is_unspecified() { format!("http://localhost:{}", b.port()) } else { format!("http://{b}") })
    }

    /// "PID 123, http://127.0.0.1:8484, Modus serve, Datenbank …"
    pub fn describe(&self) -> String {
        let at = self.url().unwrap_or_else(|| "ohne HTTP-Server".into());
        format!("PID {}, {at}, Modus {}, Datenbank {}", self.pid, self.mode, self.db)
    }
}

// ---------------------------------------------------------------- endpoints

#[cfg(unix)]
fn state_run_dir() -> PathBuf {
    let home = || std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/ElageR/run")
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".local/state"))
            .join("elager/run")
    }
}

/// Run directories, the one this process binds in first. Clients look in all
/// of them, so a service started without `XDG_RUNTIME_DIR` is still found.
#[cfg(unix)]
pub fn run_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        Some(x) => dirs.push(PathBuf::from(x).join("elager")),
        None => {
            // SAFETY: getuid() has no preconditions.
            let uid = unsafe { libc::getuid() };
            let user_run = PathBuf::from(format!("/run/user/{uid}"));
            if user_run.is_dir() {
                dirs.push(user_run.join("elager"));
            }
        }
    }
    let st = state_run_dir();
    if !dirs.contains(&st) {
        dirs.push(st);
    }
    dirs
}

/// All addresses where an instance of `kind` may listen.
fn endpoints(kind: &Kind) -> Vec<PathBuf> {
    #[cfg(unix)]
    {
        run_dirs().into_iter().map(|d| d.join(format!("{}.sock", kind.name()))).collect()
    }
    #[cfg(windows)]
    {
        vec![PathBuf::from(format!(r"\\.\pipe\elager-{}", kind.name()))]
    }
}

/// Any bidirectional byte stream (Unix socket, named pipe).
pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

async fn connect(ep: &Path) -> std::io::Result<Box<dyn Io>> {
    #[cfg(unix)]
    {
        Ok(Box::new(tokio::net::UnixStream::connect(ep).await?))
    }
    #[cfg(windows)]
    {
        use tokio::net::windows::named_pipe::ClientOptions;
        const ERROR_PIPE_BUSY: i32 = 231;
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match ClientOptions::new().open(ep) {
                Ok(c) => return Ok(Box::new(c)),
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(50)).await
                }
                Err(e) => return Err(e),
            }
        }
    }
}

/// Result of asking an endpoint.
pub enum Probe {
    /// An instance answered.
    Running(Hello),
    /// Something listens but gave no valid answer (starting up, hanging).
    Busy,
    /// Nobody there.
    Absent,
}

async fn read_json_line<R: tokio::io::AsyncBufRead + Unpin>(r: &mut R, wait: Duration) -> Option<J> {
    let mut line = String::new();
    match tokio::time::timeout(wait, r.read_line(&mut line)).await {
        Ok(Ok(n)) if n > 0 => serde_json::from_str(&line).ok(),
        _ => None,
    }
}

async fn probe_endpoint(ep: &Path) -> Probe {
    let s = match tokio::time::timeout(Duration::from_secs(2), connect(ep)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused) => return Probe::Absent,
        // e.g. a socket of another user: somebody is there
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::PermissionDenied => return Probe::Busy,
        Ok(Err(_)) => return Probe::Absent,
        Err(_) => return Probe::Busy,
    };
    let (r, mut w) = tokio::io::split(s);
    if w.write_all(b"{\"op\":\"hello\"}\n").await.is_err() {
        return Probe::Busy;
    }
    let _ = w.flush().await;
    match read_json_line(&mut BufReader::new(r), Duration::from_secs(3)).await.and_then(|v| serde_json::from_value::<Hello>(v).ok()) {
        Some(h) => Probe::Running(h),
        None => Probe::Busy,
    }
}

/// Asks every endpoint of `kind`; a running instance wins over a busy one.
pub async fn probe(kind: &Kind) -> Probe {
    let mut busy = false;
    for ep in endpoints(kind) {
        match probe_endpoint(&ep).await {
            Probe::Running(mut h) => {
                if h.endpoint.is_empty() {
                    h.endpoint = ep.display().to_string();
                }
                return Probe::Running(h);
            }
            Probe::Busy => busy = true,
            Probe::Absent => {}
        }
    }
    if busy {
        Probe::Busy
    } else {
        Probe::Absent
    }
}

/// The running instance of `kind`, if one answers.
pub async fn running(kind: &Kind) -> Option<Hello> {
    match probe(kind).await {
        Probe::Running(h) => Some(h),
        _ => None,
    }
}

// ---------------------------------------------------------------- claiming

/// An endpoint this process owns (not yet answering).
pub struct Claim {
    endpoint: PathBuf,
    #[cfg(unix)]
    listener: tokio::net::UnixListener,
    #[cfg(unix)]
    lock: std::fs::File,
    #[cfg(unix)]
    ino: (u64, u64),
    #[cfg(windows)]
    first: tokio::net::windows::named_pipe::NamedPipeServer,
}

#[cfg(unix)]
fn ensure_dir(dir: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).with_context(|| format!("IPC-Verzeichnis {} nicht anlegbar", dir.display()))?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
        .with_context(|| format!("Rechte von {} nicht setzbar", dir.display()))?;
    Ok(())
}

impl Claim {
    /// Claims the endpoint of `kind`. `Ok(Err(hello))` = another instance holds
    /// it (None: it does not answer).
    pub async fn acquire(kind: &Kind) -> Result<std::result::Result<Claim, Option<Hello>>> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
            use std::os::unix::io::AsRawFd;
            let dirs = run_dirs();
            let dir = &dirs[0];
            ensure_dir(dir)?;
            // instances in the other candidate dirs count too
            for d in &dirs[1..] {
                if let Probe::Running(h) = probe_endpoint(&d.join(format!("{}.sock", kind.name()))).await {
                    return Ok(Err(Some(h)));
                }
            }
            let lock_path = dir.join(format!("{}.lock", kind.name()));
            let sock = dir.join(format!("{}.sock", kind.name()));
            let lock = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .open(&lock_path)
                .with_context(|| format!("Sperrdatei {} nicht anlegbar", lock_path.display()))?;
            // SAFETY: valid open file descriptor; flock has no other preconditions.
            if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
                let e = std::io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::EWOULDBLOCK) {
                    return Err(e).with_context(|| format!("Sperre {} nicht setzbar", lock_path.display()));
                }
                // the holder may still be starting: give it a moment to answer
                let deadline = Instant::now() + Duration::from_secs(3);
                loop {
                    if let Probe::Running(mut h) = probe_endpoint(&sock).await {
                        h.endpoint = sock.display().to_string();
                        return Ok(Err(Some(h)));
                    }
                    if Instant::now() > deadline {
                        return Ok(Err(None));
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
            // We hold the lock: a socket file left behind is stale.
            if std::fs::symlink_metadata(&sock).is_ok() {
                std::fs::remove_file(&sock).with_context(|| format!("Veralteter IPC-Socket {} nicht entfernbar", sock.display()))?;
                tracing::info!("Veralteten IPC-Socket {} entfernt", sock.display());
            }
            let listener = tokio::net::UnixListener::bind(&sock).with_context(|| format!("IPC-Socket {} nicht anlegbar", sock.display()))?;
            std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600))?;
            let m = std::fs::metadata(&sock)?;
            Ok(Ok(Claim { endpoint: sock, listener, lock, ino: (m.dev(), m.ino()) }))
        }
        #[cfg(windows)]
        {
            use tokio::net::windows::named_pipe::ServerOptions;
            let ep = endpoints(kind).remove(0);
            match ServerOptions::new().first_pipe_instance(true).create(&ep) {
                Ok(first) => Ok(Ok(Claim { endpoint: ep, first })),
                Err(_) => {
                    let deadline = Instant::now() + Duration::from_secs(3);
                    loop {
                        if let Probe::Running(h) = probe_endpoint(&ep).await {
                            return Ok(Err(Some(h)));
                        }
                        if Instant::now() > deadline {
                            return Ok(Err(None));
                        }
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                }
            }
        }
    }

    /// Starts answering on the endpoint. `mcp` delivers the application state
    /// once the database is open (None: this endpoint offers no MCP).
    pub fn serve(self, mut hello: Hello, mcp: Option<watch::Receiver<Option<Shared>>>) -> Guard {
        hello.endpoint = self.endpoint.display().to_string();
        let ctx = Arc::new(Ctx { hello, mcp });
        #[cfg(unix)]
        {
            let Claim { endpoint, listener, lock, ino } = self;
            let task = tokio::spawn(async move {
                loop {
                    match listener.accept().await {
                        Ok((s, _)) => {
                            tokio::spawn(handle_conn(s, ctx.clone()));
                        }
                        Err(e) => {
                            tracing::warn!("IPC: {e}");
                            tokio::time::sleep(Duration::from_millis(200)).await;
                        }
                    }
                }
            });
            Guard { task, endpoint, ino, _lock: lock }
        }
        #[cfg(windows)]
        {
            use tokio::net::windows::named_pipe::ServerOptions;
            let Claim { endpoint, first } = self;
            let name = endpoint.clone();
            let task = tokio::spawn(async move {
                let mut server = first;
                loop {
                    if let Err(e) = server.connect().await {
                        tracing::warn!("IPC: {e}");
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        continue;
                    }
                    let next = match ServerOptions::new().create(&name) {
                        Ok(n) => n,
                        Err(e) => {
                            tracing::warn!("IPC: {e}");
                            break;
                        }
                    };
                    let conn = std::mem::replace(&mut server, next);
                    tokio::spawn(handle_conn(conn, ctx.clone()));
                }
            });
            Guard { task, endpoint }
        }
    }
}

/// Keeps the endpoint while alive; removes the socket on drop.
pub struct Guard {
    task: tokio::task::JoinHandle<()>,
    endpoint: PathBuf,
    #[cfg(unix)]
    ino: (u64, u64),
    #[cfg(unix)]
    _lock: std::fs::File,
}

impl Guard {
    pub fn endpoint(&self) -> &Path {
        &self.endpoint
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.task.abort();
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // only our own socket (the lock file stays: removing it would race)
            if std::fs::symlink_metadata(&self.endpoint).is_ok_and(|m| (m.dev(), m.ino()) == self.ino) {
                let _ = std::fs::remove_file(&self.endpoint);
            }
        }
    }
}

struct Ctx {
    hello: Hello,
    mcp: Option<watch::Receiver<Option<Shared>>>,
}

async fn write_line<W: AsyncWrite + Unpin>(w: &mut W, v: &J) -> std::io::Result<()> {
    w.write_all(format!("{v}\n").as_bytes()).await?;
    w.flush().await
}

async fn handle_conn<S: Io + 'static>(s: S, ctx: Arc<Ctx>) {
    let (r, mut w) = tokio::io::split(s);
    let mut r = BufReader::new(r);
    let Some(req) = read_json_line(&mut r, Duration::from_secs(10)).await else {
        let _ = write_line(&mut w, &json!({"error": "Ungültige Anfrage"})).await;
        return;
    };
    match req.get("op").and_then(|o| o.as_str()).unwrap_or("") {
        "hello" => {
            let _ = write_line(&mut w, &serde_json::to_value(&ctx.hello).unwrap_or(J::Null)).await;
        }
        "mcp" => {
            let Some(rx) = &ctx.mcp else {
                let _ = write_line(&mut w, &json!({"error": format!("Diese ElageR-Instanz (Modus {}) bietet hier kein MCP an", ctx.hello.mode)})).await;
                return;
            };
            let mut rx = rx.clone();
            let st = match rx.wait_for(|s| s.is_some()).await {
                Ok(s) => s.clone().expect("checked by wait_for"),
                Err(_) => return,
            };
            let session = crate::mcp::Session {
                readonly: req.get("readonly").and_then(|v| v.as_bool()).unwrap_or(false),
                ai_user: req.get("ai_user").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()).map(String::from),
            };
            if write_line(&mut w, &json!({"ok": true})).await.is_err() {
                return;
            }
            tracing::info!("MCP-Sitzung über IPC geöffnet");
            if let Err(e) = crate::mcp::serve_lines(&st, &session, r, w).await {
                tracing::warn!("MCP-Sitzung über IPC: {e:#}");
            }
            tracing::info!("MCP-Sitzung über IPC beendet");
        }
        op => {
            let _ = write_line(&mut w, &json!({"error": format!("Unbekannte Operation '{op}'")})).await;
        }
    }
}

// ---------------------------------------------------------------- MCP client

/// Proxies stdin/stdout to the MCP stream of the instance at `endpoint` until
/// stdin closes (or the instance goes away).
pub async fn mcp_proxy(endpoint: &str, readonly: bool, ai_user: Option<&str>) -> Result<()> {
    let s = connect(Path::new(endpoint)).await.with_context(|| format!("ElageR-Instanz unter {endpoint} nicht erreichbar"))?;
    let (r, mut w) = tokio::io::split(s);
    let mut r = BufReader::new(r);
    let mut req = json!({"op": "mcp", "readonly": readonly});
    if let Some(u) = ai_user {
        req["ai_user"] = J::String(u.into());
    }
    write_line(&mut w, &req).await.context("Anfrage an die ElageR-Instanz fehlgeschlagen")?;
    // the instance may still be opening its database
    match read_json_line(&mut r, Duration::from_secs(30)).await {
        Some(v) if v.get("ok").and_then(|o| o.as_bool()) == Some(true) => {}
        Some(v) => bail!("ElageR-Instanz lehnt MCP ab: {}", v.get("error").and_then(|e| e.as_str()).unwrap_or("unbekannter Grund")),
        None => bail!("ElageR-Instanz unter {endpoint} antwortet nicht"),
    }
    let up = async {
        let mut stdin = BufReader::new(tokio::io::stdin()).lines();
        while let Ok(Some(line)) = stdin.next_line().await {
            if w.write_all(format!("{line}\n").as_bytes()).await.is_err() || w.flush().await.is_err() {
                break;
            }
        }
        // stdin closed: the instance answers what is pending and then closes
        let _ = w.shutdown().await;
    };
    let down = async {
        let mut out = tokio::io::stdout();
        let mut lines = r.lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if out.write_all(format!("{line}\n").as_bytes()).await.is_err() || out.flush().await.is_err() {
                break;
            }
        }
    };
    tokio::pin!(down);
    tokio::select! {
        _ = up => down.await,
        _ = &mut down => {}
    }
    Ok(())
}

/// Starts `elager serve` in the background (same executable) and waits up to
/// 15 s until it answers on the database endpoint.
pub async fn spawn_serve(kind: &Kind, args: &[std::ffi::OsString], envs: &[(&str, String)]) -> Result<Hello> {
    let exe = std::env::current_exe().context("Programmpfad nicht ermittelbar")?;
    let mut cmd = tokio::process::Command::new(&exe);
    cmd.arg("serve")
        .arg("--no-browser")
        .args(args)
        .envs(envs.iter().map(|(k, v)| (*k, v.as_str())))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().with_context(|| format!("{} serve ließ sich nicht starten", exe.display()))?;
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut exited_ok = false;
    loop {
        if !exited_ok {
            if let Some(status) = child.try_wait()? {
                if status.success() {
                    exited_ok = true;
                } else {
                    // perhaps another client started the server at the same moment
                    if let Some(h) = running(kind).await {
                        return Ok(h);
                    }
                    let out = child.wait_with_output().await?;
                    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
                    bail!("ElageR-Server ließ sich nicht starten ({status}):\n{}", text.trim());
                }
            }
        }
        // wait for the starter to finish too, so its output pipe stays open
        if exited_ok {
            if let Some(h) = running(kind).await {
                return Ok(h);
            }
        }
        if Instant::now() > deadline {
            bail!("ElageR-Server antwortet nach 15 s nicht auf dem IPC-Kanal (siehe Logdatei)");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

// ---------------------------------------------------------------- status

/// `elager status`: lists the running instances.
pub async fn status() -> Result<()> {
    let mut eps: Vec<PathBuf> = Vec::new();
    #[cfg(unix)]
    for d in run_dirs() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with("db-") && n.ends_with(".sock") {
                    eps.push(e.path());
                }
            }
        }
    }
    #[cfg(windows)]
    if let Ok(rd) = std::fs::read_dir(r"\\.\pipe\") {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("elager-db-") {
                eps.push(PathBuf::from(r"\\.\pipe\").join(e.file_name()));
            }
        }
    }
    eps.sort();
    let mut n = 0;
    for ep in eps {
        match probe_endpoint(&ep).await {
            Probe::Running(h) => {
                n += 1;
                println!("{}", h.describe());
                println!("    ElageR {} · Benutzer {} · IPC {}{}", h.elager, h.user, ep.display(), if h.readonly { " · schreibgeschützt" } else { "" });
            }
            Probe::Busy => println!("{}: antwortet nicht", ep.display()),
            Probe::Absent => println!("{}: veraltet (kein Prozess)", ep.display()),
        }
    }
    if n == 0 {
        println!("Keine laufende ElageR-Instanz gefunden.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_is_stable() {
        // published FNV-1a 64 test vectors
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
        assert_eq!(fnv1a64(b"foobar"), 0x85944171f73967e8);
        assert_eq!(db_hash("postgres://pdc:5432/elela"), format!("{:016x}", fnv1a64(b"postgres://pdc:5432/elela")));
        assert_eq!(db_hash("").len(), 16);
    }

    #[test]
    fn sqlite_relative_and_absolute_agree() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("x.sq3");
        std::fs::write(&f, b"").unwrap();
        let abs = db_key(&format!("sqlite://{}", f.display())).unwrap();
        let canon = std::fs::canonicalize(&f).unwrap();
        assert_eq!(abs, format!("sqlite:{}", canon.display()));
        assert_eq!(db_key(&format!("sqlite:{}?mode=ro", f.display())).unwrap(), abs);
        // relative to the working directory
        let cwd = std::env::current_dir().unwrap();
        let rel = pathdiff(&canon, &cwd);
        assert_eq!(db_key(&format!("sqlite://{}", rel.display())).unwrap(), abs);
        // via a detour
        let detour = dir.path().join(".").join("x.sq3");
        assert_eq!(db_key(&format!("sqlite://{}", detour.display())).unwrap(), abs);
    }

    /// `to` relative to `from` (both absolute).
    fn pathdiff(to: &Path, from: &Path) -> PathBuf {
        let (t, f): (Vec<_>, Vec<_>) = (to.components().collect(), from.components().collect());
        let common = t.iter().zip(&f).take_while(|(a, b)| a == b).count();
        let mut p = PathBuf::new();
        for _ in common..f.len() {
            p.push("..");
        }
        for c in &t[common..] {
            p.push(c);
        }
        p
    }

    #[test]
    fn postgres_keys_ignore_credentials() {
        let k = db_key("postgres://elela:geheim@PDC.local:5432/EleLa").unwrap();
        assert_eq!(k, "postgres://pdc.local:5432/EleLa");
        assert!(!k.contains("geheim"));
        assert_eq!(db_key("postgres://elela@pdc.local/EleLa").unwrap(), k);
        assert_eq!(db_key("postgresql://other:pw@pdc.local:5432/EleLa?sslmode=require").unwrap(), k);
        assert_ne!(db_key("postgres://pdc.local:5433/EleLa").unwrap(), k);
        assert_eq!(db_key("postgres://u:p@127.0.0.1/db").unwrap(), "postgres://localhost:5432/db");
        assert_eq!(db_key("postgres://u:p@[::1]:6000/db").unwrap(), "postgres://localhost:6000/db");
        // unix socket directory
        assert_eq!(db_key("postgres://u@%2Fvar%2Frun%2Fpostgresql/db").unwrap(), "postgres:///var/run/postgresql:5432/db");
        assert_eq!(db_key("postgres:///db?host=/var/run/postgresql").unwrap(), "postgres:///var/run/postgresql:5432/db");
        // default database = user name
        assert_eq!(db_key("postgres://elela:pw@pdc").unwrap(), "postgres://pdc:5432/elela");
        // password with @ and :
        assert_eq!(db_key("postgres://u:a%40b:c@pdc:5432/db").unwrap(), "postgres://pdc:5432/db");
    }

    #[test]
    fn mysql_keys() {
        let k = db_key("mysql://root:pw@DB.example:3306/elela").unwrap();
        assert_eq!(k, "mysql://db.example:3306/elela");
        assert_eq!(db_key("mariadb://root@db.example/elela").unwrap(), k);
        assert_eq!(db_key("mysql://root@localhost/elela?socket=/run/mysqld/mysqld.sock").unwrap(), "mysql:///run/mysqld/mysqld.sock:3306/elela");
    }

    #[test]
    fn hello_url() {
        let mut h = Hello::new("sqlite:/x", Some("0.0.0.0:8500".parse().unwrap()), "serve", false, false);
        assert_eq!(h.url().as_deref(), Some("http://localhost:8500"));
        h.bind = Some("127.0.0.1:8484".into());
        assert_eq!(h.url().as_deref(), Some("http://127.0.0.1:8484"));
        h.bind = None;
        assert!(h.describe().contains("ohne HTTP-Server"));
    }
}
