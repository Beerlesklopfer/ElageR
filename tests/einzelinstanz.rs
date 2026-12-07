// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Single instance per database and per port (IPC), end to end with scratch
//! SQLite databases. Everything (run dir, state dir, logs, config) lives in a
//! temporary directory; ports 8499–8520.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_elager");

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        for d in ["run", "state", "home"] {
            std::fs::create_dir_all(dir.path().join(d)).unwrap();
        }
        // empty ElageR.ini: nothing from the real user configuration
        std::fs::write(dir.path().join("ElageR.ini"), "").unwrap();
        Env { dir }
    }
    fn path(&self, p: &str) -> PathBuf {
        self.dir.path().join(p)
    }
    fn run_dir(&self) -> PathBuf {
        self.path("run/elager")
    }
    fn new_db(&self, name: &str) -> String {
        let p = self.path(name);
        let url = format!("sqlite://{}", p.display());
        let o = self.cmd().args(["--db", &url]).arg("new-db").arg(&p).output().unwrap();
        assert!(o.status.success(), "new-db: {}", text(&o));
        url
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(EXE);
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("ELAGER_") {
                c.env_remove(k);
            }
        }
        c.env("XDG_RUNTIME_DIR", self.path("run"))
            .env("XDG_STATE_HOME", self.path("state"))
            .env("HOME", self.path("home"))
            .env("RUST_LOG", "info")
            .arg("--config")
            .arg(self.path("ElageR.ini"))
            .arg("--no-browser");
        c
    }
    /// `serve -f` in the background of the test; log in `<log>`.
    fn serve(&self, db: &str, port: u16, log: &str) -> Server {
        let log = self.path(log);
        let f = std::fs::File::create(&log).unwrap();
        let child = self
            .cmd()
            .args(["serve", "-f", "--db", db, "--bind", &format!("127.0.0.1:{port}")])
            .stdin(Stdio::null())
            .stdout(f.try_clone().unwrap())
            .stderr(f)
            .spawn()
            .unwrap();
        let s = Server { child, log };
        s.wait_log("ElageR läuft");
        s
    }
}

struct Server {
    child: Child,
    log: PathBuf,
}

impl Server {
    fn log(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
    fn wait_log(&self, what: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !self.log().contains(what) {
            assert!(Instant::now() < deadline, "'{what}' fehlt im Log:\n{}", self.log());
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    fn ipc_path(&self) -> PathBuf {
        let log = self.log();
        let line = log.lines().find(|l| l.contains("IPC: ") && l.contains("/db-")).expect("IPC-Zeile im Log");
        PathBuf::from(line.split("IPC: ").nth(1).unwrap().trim())
    }
    fn signal(&self, sig: &str) {
        Command::new("kill").args([sig, &self.child.id().to_string()]).status().unwrap();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            self.signal("-TERM");
            let deadline = Instant::now() + Duration::from_secs(5);
            while let Ok(None) = self.child.try_wait() {
                if Instant::now() > deadline {
                    let _ = self.child.kill();
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

/// MCP client session over stdin/stdout of `elager --mcp`.
struct Mcp {
    child: Child,
    out: BufReader<std::process::ChildStdout>,
}

impl Mcp {
    fn start(env: &Env, args: &[&str]) -> Mcp {
        let mut child = env
            .cmd()
            .arg("--mcp")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Mcp { child, out }
    }
    fn call(&mut self, msg: serde_json::Value) -> serde_json::Value {
        let stdin = self.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line:?}"))
    }
    /// Closes stdin, expects a clean exit, returns stderr.
    fn finish(mut self) -> String {
        drop(self.child.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(st) = self.child.try_wait().unwrap() {
                let mut err = String::new();
                std::io::Read::read_to_string(&mut self.child.stderr.take().unwrap(), &mut err).unwrap();
                assert!(st.success(), "elager --mcp: {st}\n{err}");
                return err;
            }
            assert!(Instant::now() < deadline, "elager --mcp endet nicht, obwohl stdin geschlossen ist");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn mcp_roundtrip(m: &mut Mcp) {
    let r = m.call(serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}));
    assert_eq!(r["result"]["serverInfo"]["name"], "elager", "{r}");
    let r = m.call(serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    assert!(r["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "overview"), "{r}");
    let r = m.call(serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_boxes","arguments":{}}}));
    assert_eq!(r["result"]["isError"], false, "{r}");
}

#[test]
fn second_serve_same_db_refused_and_db_install_too() {
    let env = Env::new();
    let db = env.new_db("a.sq3");
    let s = env.serve(&db, 8501, "a.log");
    assert!(s.ipc_path().starts_with(env.run_dir()), "{}", s.log());
    let pid = s.child.id().to_string();

    // foreground on another port
    let o = env.cmd().args(["serve", "-f", "--db", &db, "--bind", "127.0.0.1:8502"]).output().unwrap();
    assert!(!o.status.success());
    let t = text(&o);
    assert!(t.contains("läuft bereits ElageR") && t.contains(&pid) && t.contains("127.0.0.1:8501"), "{t}");

    // detaching default: refused in the terminal, nothing started
    let o = env
        .cmd()
        .args(["serve", "--db", &db, "--bind", "127.0.0.1:8503", "--log"])
        .arg(env.path("b.log"))
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(text(&o).contains("läuft bereits ElageR"), "{}", text(&o));
    assert!(std::net::TcpStream::connect("127.0.0.1:8503").is_err());

    // the same database through another spelling of the path
    let rel = format!("sqlite://{}/./a.sq3", env.dir.path().display());
    let o = env.cmd().args(["serve", "-f", "--db", &rel, "--bind", "127.0.0.1:8504"]).output().unwrap();
    assert!(!o.status.success() && text(&o).contains("läuft bereits ElageR"), "{}", text(&o));

    // write admin commands wait for the instance to stop; reading ones may run
    let o = env.cmd().args(["db", "install", "--db", &db]).output().unwrap();
    assert!(!o.status.success());
    assert!(text(&o).contains("zuerst beenden"), "{}", text(&o));
    let o = env.cmd().args(["db", "info", "--db", &db]).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));

    let o = env.cmd().args(["--db", &db, "status"]).output().unwrap();
    assert!(text(&o).contains(&format!("PID {pid}")), "{}", text(&o));

    // clean shutdown removes the socket; afterwards install works
    let sock = s.ipc_path();
    drop(s);
    assert!(!sock.exists(), "Socket {} nach SIGTERM noch da", sock.display());
    let o = env.cmd().args(["db", "install", "--db", &db]).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
}

#[test]
fn same_port_other_db_refused() {
    let env = Env::new();
    let a = env.new_db("a.sq3");
    let b = env.new_db("b.sq3");
    let s = env.serve(&a, 8506, "a.log");
    let o = env.cmd().args(["serve", "-f", "--db", &b, "--bind", "127.0.0.1:8506"]).output().unwrap();
    assert!(!o.status.success());
    let t = text(&o);
    assert!(t.contains("Port 8506 ist bereits von ElageR belegt") && t.contains(&s.child.id().to_string()) && t.contains("a.sq3"), "{t}");
    // other database, other port: fine
    let s2 = env.serve(&b, 8507, "b.log");
    drop(s2);
    drop(s);
}

#[test]
fn foreign_program_on_port_gives_clear_message() {
    let env = Env::new();
    let db = env.new_db("a.sq3");
    let _l = std::net::TcpListener::bind("127.0.0.1:8508").unwrap();
    let o = env.cmd().args(["serve", "-f", "--db", &db, "--bind", "127.0.0.1:8508"]).output().unwrap();
    assert!(!o.status.success());
    assert!(text(&o).contains("Port 8508 ist bereits von einem anderen Programm belegt"), "{}", text(&o));
}

#[test]
fn stale_socket_is_cleaned() {
    let env = Env::new();
    let db = env.new_db("a.sq3");
    let s = env.serve(&db, 8510, "a.log");
    let sock = s.ipc_path();
    s.signal("-KILL"); // no cleanup: socket file stays behind
    drop(s);
    assert!(sock.exists());
    let s = env.serve(&db, 8510, "a2.log");
    assert!(s.log().contains("Veralteten IPC-Socket"), "{}", s.log());
    assert_eq!(s.ipc_path(), sock);
}

#[test]
fn mcp_proxies_to_running_instance() {
    let env = Env::new();
    let db = env.new_db("a.sq3");
    let s = env.serve(&db, 8512, "a.log");
    let mut m = Mcp::start(&env, &["--db", &db]);
    mcp_roundtrip(&mut m);
    // the client asks for read-only: the instance narrows this session
    let mut ro = Mcp::start(&env, &["--db", &db, "--ai-readonly"]);
    let r = ro.call(serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}));
    assert!(!r["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "book_stock"), "{r}");
    ro.finish();
    let err = m.finish();
    // the proxy never opened the database itself
    assert!(!err.contains("EleLa V") && !err.contains("· EleLa"), "{err}");
    assert!(err.contains("MCP über die laufende ElageR-Instanz"), "{err}");
    s.wait_log("MCP-Sitzung über IPC beendet");
    assert!(s.log().contains("MCP-Sitzung über IPC geöffnet"));
}

#[test]
fn mcp_starts_a_server_when_none_runs() {
    let env = Env::new();
    let db = env.new_db("a.sq3");
    let log = env.path("spawned.log");
    let mut m = Mcp::start(&env, &["--db", &db, "--bind", "127.0.0.1:8514", "--log", log.to_str().unwrap()]);
    mcp_roundtrip(&mut m);
    let err = m.finish();
    assert!(err.contains("starte 'elager serve'"), "{err}");
    // the started server keeps running: GUI reachable, second client reuses it
    assert!(std::net::TcpStream::connect("127.0.0.1:8514").is_ok());
    let mut m = Mcp::start(&env, &["--db", &db]);
    mcp_roundtrip(&mut m);
    assert!(!m.finish().contains("starte 'elager serve'"));
    // stop it by its PID (from `elager status`)
    let o = env.cmd().args(["--db", &db, "status"]).output().unwrap();
    let t = text(&o);
    let pid: u32 = t.split("PID ").nth(1).and_then(|r| r.split(',').next()).and_then(|p| p.trim().parse().ok()).unwrap_or_else(|| panic!("{t}"));
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap();
    assert!(String::from_utf8_lossy(&cmdline).contains(log.to_str().unwrap()), "fremder Prozess {pid}?");
    Command::new("kill").arg(pid.to_string()).status().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Path::new(&format!("/proc/{pid}")).exists() {
        assert!(Instant::now() < deadline, "Server {pid} endet nicht");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn standalone_mcp_holds_the_database_too() {
    let env = Env::new();
    let db = env.new_db("a.sq3");
    let mut m = {
        let mut c = env.cmd();
        c.env("ELAGER_MCP_STANDALONE", "1");
        let mut child = c
            .args(["--mcp", "--db", &db])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Mcp { child, out }
    };
    mcp_roundtrip(&mut m);
    let o = env.cmd().args(["serve", "-f", "--db", &db, "--bind", "127.0.0.1:8516"]).output().unwrap();
    assert!(!o.status.success());
    assert!(text(&o).contains("Modus mcp"), "{}", text(&o));
    m.finish();
}
