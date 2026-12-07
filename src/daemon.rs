// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Background operation: `elager serve` restarts itself detached from the
//! terminal (Unix: new session, Windows: detached process) with `--foreground`,
//! waits until the server answers and returns. Output of the background process
//! goes to a log file. `-f/--foreground` skips all of this (systemd, debugging).

use anyhow::{bail, Context, Result};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Set in the background process so it does not detach again.
const CHILD_ENV: &str = "ELAGER_DAEMON_CHILD";

pub fn is_child() -> bool {
    std::env::var_os(CHILD_ENV).is_some()
}

/// Default log file: XDG state dir (Linux), ~/Library/Logs (macOS), %LOCALAPPDATA% (Windows).
pub fn default_log() -> PathBuf {
    let home = || std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("ElageR")
    } else if cfg!(target_os = "macos") {
        home().join("Library/Logs/ElageR")
    } else {
        std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/state")).join("elager")
    };
    dir.join("elager.log")
}

/// Starts the background process and waits until it is ready: it accepts
/// connections on `bind` and is verifiably our child (its IPC hello or the
/// PID file it writes names its PID). `envs` carries secrets the parent read
/// from the environment (removed there, see main). `open_browser`: if an older
/// ElageR (without IPC) already runs on the port, open its page instead of
/// failing (the desktop launcher calls `elager serve` on every click).
pub async fn detach(bind: SocketAddr, log: &Path, open_browser: bool, envs: &[(&str, String)], kind: &crate::instance::Kind) -> Result<()> {
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("Log-Verzeichnis {} nicht anlegbar", dir.display()))?;
    }
    let out = std::fs::OpenOptions::new().create(true).append(true).open(log).with_context(|| format!("Logdatei {}", log.display()))?;
    let start_len = out.metadata().map(|m| m.len()).unwrap_or(0);
    let probe = probe_addr(bind);
    if bind.port() == 0 {
        bail!("Im Hintergrund wird ein fester Port gebraucht (--bind …:8484); mit Port 0 nur zusammen mit -f");
    }
    if TcpStream::connect_timeout(&probe, Duration::from_millis(300)).is_ok() {
        // ElageR instances of this user were already asked over IPC (see instance.rs)
        if is_elager(probe) {
            let url = browser_url(bind);
            if open_browser {
                match open::that_detached(&url) {
                    Ok(()) => println!("ElageR läuft bereits: {url} (im Browser geöffnet)"),
                    Err(e) => println!("ElageR läuft bereits: {url} (Browser ließ sich nicht öffnen: {e})"),
                }
            } else {
                println!("ElageR läuft bereits: {url}");
            }
            return Ok(());
        }
        bail!(
            "Port {} ist bereits belegt (ein anderes Programm oder ElageR eines anderen Benutzers). \
             Das Programm beenden oder mit --bind einen anderen Port wählen.",
            bind.port()
        );
    }
    let exe = std::env::current_exe().context("Programmpfad nicht ermittelbar")?;
    let mut cmd = Command::new(exe);
    cmd.args(std::env::args_os().skip(1))
        .arg("--foreground")
        .envs(envs.iter().map(|(k, v)| (*k, v.as_str())))
        .env(CHILD_ENV, "1")
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(out);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid() is async-signal-safe and touches no Rust state.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    let mut child = cmd.spawn().context("Hintergrundprozess nicht startbar")?;
    let pid = child.id();
    // a start may wait for an upgrade of the extension running elsewhere
    let wait = crate::instance::start_wait();
    let deadline = Instant::now() + wait;
    loop {
        if let Some(status) = child.try_wait()? {
            bail!("ElageR hat sich gleich wieder beendet ({status}).\n{}", log_tail(log, start_len));
        }
        if TcpStream::connect_timeout(&probe, Duration::from_millis(300)).is_ok() {
            // make sure it is our process that answers, not a foreign one
            let ours = crate::instance::running(kind).await.is_some_and(|h| h.pid == pid)
                || read_pid(&pid_file(log)) == Some(pid);
            if ours && child.try_wait()?.is_none() {
                break;
            }
        }
        if Instant::now() > deadline {
            // what the instance was busy with (e.g. waiting for an upgrade marker)
            let why = match crate::instance::running(kind).await {
                Some(h) if h.pid == pid && h.state.starts_with("connecting: ") => format!(" ({})", &h.state["connecting: ".len()..]),
                _ => String::new(),
            };
            let _ = child.kill();
            bail!(
                "ElageR antwortet nach {} s nicht auf {probe}{why} und wurde wieder beendet (PID {pid}).\n{}",
                wait.as_secs(),
                log_tail(log, start_len)
            );
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let url = browser_url(bind);
    let stop = if cfg!(windows) { format!("taskkill /F /PID {pid}") } else { format!("kill {pid}") };
    println!("ElageR läuft im Hintergrund (PID {pid}): {url}");
    println!("Log: {}  ·  Beenden: {stop}  ·  Im Vordergrund starten: -f/--foreground", log.display());
    Ok(())
}

fn read_pid(f: &Path) -> Option<u32> {
    std::fs::read_to_string(f).ok()?.trim().parse().ok()
}

/// Is a process with this PID alive? (Windows: unknown, assume not.)
pub fn alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: signal 0 only checks for existence and permission.
        let r = unsafe { libc::kill(pid as libc::pid_t, 0) };
        r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

/// The background server records its PID next to the log, unless the file
/// names another live process.
pub fn write_pid_file(log: &Path) {
    let f = pid_file(log);
    match read_pid(&f) {
        Some(p) if p != std::process::id() && alive(p) => {
            tracing::info!("{} nennt den laufenden Prozess {p} – nicht überschrieben", f.display());
        }
        _ => {
            let _ = std::fs::write(&f, format!("{}\n", std::process::id()));
        }
    }
}

/// Where to reach a server bound to `bind` locally (loopback for 0.0.0.0/::).
fn probe_addr(bind: SocketAddr) -> SocketAddr {
    match bind.ip() {
        std::net::IpAddr::V4(ip) if ip.is_unspecified() => SocketAddr::new(std::net::Ipv4Addr::LOCALHOST.into(), bind.port()),
        std::net::IpAddr::V6(ip) if ip.is_unspecified() => SocketAddr::new(std::net::Ipv6Addr::LOCALHOST.into(), bind.port()),
        _ => bind,
    }
}

/// Whether ElageR already answers on the port of `bind`.
pub fn elager_running(bind: SocketAddr) -> bool {
    bind.port() != 0 && is_elager(probe_addr(bind))
}

/// Exit code for "no database configured" (sysexits EX_CONFIG); the systemd
/// unit does not restart on it (RestartPreventExitStatus).
pub const EXIT_CONFIG: i32 = 78;

/// Error marker for a missing database configuration, mapped to [`EXIT_CONFIG`].
#[derive(Debug)]
pub struct NoDatabase;

impl std::fmt::Display for NoDatabase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "Keine Datenbank angegeben: EleLa.ini nicht gefunden. Mit --ini <Pfad> oder --db <URL> starten \
             (oder 'elager new-db EleLa.sq3' für eine neue Datenbank).",
        )
    }
}

impl std::error::Error for NoDatabase {}

/// Address for the browser: `localhost` for an unspecified bind address, so that
/// every start opens the same origin (local storage, saved settings).
pub fn browser_url(bind: SocketAddr) -> String {
    if bind.ip().is_unspecified() {
        format!("http://localhost:{}", bind.port())
    } else {
        format!("http://{bind}")
    }
}

/// Shows a failed background start as a desktop notification when nobody sees
/// stderr (started from the desktop launcher). Best effort, Linux/BSD only.
pub fn notify_failure(err: &anyhow::Error) {
    use std::io::IsTerminal;
    if cfg!(any(windows, target_os = "macos")) || std::io::stderr().is_terminal() {
        return;
    }
    let first = format!("{err:#}");
    let body: String = first.lines().take(6).collect::<Vec<_>>().join("\n");
    let _ = Command::new("notify-send")
        .args(["--app-name=ElageR", "--icon=elager", "--urgency=critical", "ElageR startet nicht"])
        .arg(body)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Whether the server on `addr` is ElageR: its start page carries `<title>ElageR</title>`.
fn is_elager(addr: SocketAddr) -> bool {
    use std::io::{Read, Write};
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    if s.write_all(format!("GET / HTTP/1.0\r\nHost: {addr}\r\n\r\n").as_bytes()).is_err() {
        return false;
    }
    let mut buf = Vec::new();
    let _ = s.take(256 * 1024).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).contains("<title>ElageR</title>")
}

/// What the background process wrote since it was started (last 20 lines).
fn log_tail(log: &Path, from: u64) -> String {
    let text = std::fs::read(log).unwrap_or_default();
    let new = String::from_utf8_lossy(text.get(from as usize..).unwrap_or(&[]));
    let lines: Vec<&str> = new.lines().collect();
    let tail = lines[lines.len().saturating_sub(20)..].join("\n");
    if tail.trim().is_empty() {
        format!("Log: {}", log.display())
    } else {
        format!("Aus {}:\n{tail}", log.display())
    }
}

/// PID file of the background server: next to the log file, named after it
/// (`elager.log` → `elager.pid`), so instances logging into the same folder
/// keep separate PID files.
pub fn pid_file(log: &Path) -> PathBuf {
    log.with_extension("pid")
}

/// Removes the PID file when the background server stops (only if it is still ours).
pub fn remove_pid_file(log: &Path) {
    let f = pid_file(log);
    if std::fs::read_to_string(&f).ok().and_then(|s| s.trim().parse::<u32>().ok()) == Some(std::process::id()) {
        let _ = std::fs::remove_file(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_url_uses_localhost_for_unspecified() {
        assert_eq!(browser_url("0.0.0.0:8484".parse().unwrap()), "http://localhost:8484");
        assert_eq!(browser_url("[::]:8484".parse().unwrap()), "http://localhost:8484");
        assert_eq!(browser_url("127.0.0.1:8485".parse().unwrap()), "http://127.0.0.1:8485");
        assert_eq!(browser_url("[::1]:8485".parse().unwrap()), "http://[::1]:8485");
    }

    #[test]
    fn pid_file_follows_log_name() {
        assert_eq!(pid_file(Path::new("/var/log/elager.log")), PathBuf::from("/var/log/elager.pid"));
        assert_eq!(pid_file(Path::new("/tmp/prod-ro.log")), PathBuf::from("/tmp/prod-ro.pid"));
        assert_eq!(pid_file(Path::new("/tmp/server")), PathBuf::from("/tmp/server.pid"));
        assert_ne!(pid_file(Path::new("/tmp/a.log")), pid_file(Path::new("/tmp/b.log")));
    }
}
