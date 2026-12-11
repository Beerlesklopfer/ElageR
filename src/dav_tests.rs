// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Tests of the WebDAV endpoint over real HTTP (in-process server, ephemeral port).

use super::*;
use crate::api::AppState;
use crate::auth::{hash_password, NewUser};
use crate::domain::Actor;
use base64::Engine;
use http_body_util::BodyExt;

struct Resp {
    status: u16,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Resp {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

async fn call(addr: std::net::SocketAddr, method: &str, path: &str, headers: &[(&str, String)], body: &[u8]) -> Resp {
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let (mut s, conn) = hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(tcp)).await.unwrap();
    tokio::spawn(conn);
    let mut b = axum::http::Request::builder().method(Method::from_bytes(method.as_bytes()).unwrap()).uri(path).header("host", addr.to_string());
    for (k, v) in headers {
        b = b.header(*k, v.as_str());
    }
    let r = s.send_request(b.body(http_body_util::Full::new(bytes::Bytes::copy_from_slice(body))).unwrap()).await.unwrap();
    let status = r.status().as_u16();
    let headers = r.headers().clone();
    let body = r.into_body().collect().await.unwrap().to_bytes().to_vec();
    Resp { status, headers, body }
}

fn basic(name: &str) -> (&'static str, String) {
    ("authorization", format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{name}:geheim123"))))
}

fn bad_basic() -> (&'static str, String) {
    ("authorization", format!("Basic {}", base64::engine::general_purpose::STANDARD.encode("Anna:falsch!!")))
}

fn state(db: crate::db::Db, files: crate::files::FileAccess, loopback_only: bool) -> Shared {
    Arc::new(AppState {
        db,
        loopback_only,
        ini_path: None,
        files,
        default_user: "tester".into(),
        ai_user: "KI-Test".into(),
        ai_readonly: false,
        token: None,
        read_token: "lesekey".into(),
        elager_ini: PathBuf::from("/nonexistent/ElageR.ini"),
        settings_locked: None,
        ui: Default::default(),
        auth: Arc::new(crate::auth::Auth::new(false, false)),
    })
}

/// Served like `main` does: with the peer address (here loopback).
async fn serve(st: Shared) -> std::net::SocketAddr {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(tcp, crate::api::router(st).into_make_service_with_connect_info::<Peer>()).await });
    addr
}

/// Served without the peer address: the client counts as a network client.
async fn serve_remote(st: Shared) -> std::net::SocketAddr {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(tcp, crate::api::router(st)).await });
    addr
}

async fn add_user(db: &crate::db::Db, name: &str, role: &str) {
    let h = hash_password("geheim123").unwrap();
    crate::auth::create_user(db, &Actor::new("t"), &NewUser { name: name.into(), rolle: Some(serde_json::json!(role)), ..Default::default() }, h).await.unwrap();
}

/// Root `proj` with a file, a repository, a hidden `.local` (like the service's
/// HOME with its settings backups), a project folder with its own repository and
/// a symlink leading outside.
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    outside: PathBuf,
    db: crate::db::Db,
    files: crate::files::FileAccess,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("proj");
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join(".git/config"), "[core]").unwrap();
    std::fs::create_dir_all(root.join(".local/state/elager/backup")).unwrap();
    std::fs::write(root.join(".local/state/elager/backup/ElageR.ini"), "Token=geheim").unwrap();
    std::fs::write(root.join(".local/note.txt"), "privat").unwrap();
    std::fs::write(root.join("a.txt"), "alt").unwrap();
    std::fs::create_dir_all(root.join("board/.git")).unwrap();
    std::fs::write(root.join("board/plan.txt"), "x").unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "geheim").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, root.join("out")).unwrap();
    let dbdir = dir.path().join("db");
    std::fs::create_dir_all(&dbdir).unwrap();
    let db = crate::db::test_db(&dbdir).await;
    let files = crate::files::FileAccess::new(std::slice::from_ref(&root), &[]).unwrap();
    let root = std::fs::canonicalize(&root).unwrap();
    let outside = std::fs::canonicalize(&outside).unwrap();
    Fixture { _dir: dir, root, outside, db, files }
}

#[test]
fn root_names_and_locations() {
    let dir = tempfile::tempdir().unwrap();
    let rel = ["a/Projekte", "b/projekte", "c/KiCad Sachen"];
    for p in rel {
        std::fs::create_dir_all(dir.path().join(p).join("Platine 1")).unwrap();
    }
    let roots_in: Vec<PathBuf> = rel.iter().map(|p| dir.path().join(p)).collect();
    let fa = crate::files::FileAccess::new(&roots_in, &[]).unwrap();
    let names: Vec<String> = roots(&fa).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, vec!["Projekte", "projekte-2", "KiCad Sachen"]);
    let p = std::fs::canonicalize(dir.path().join("c/KiCad Sachen/Platine 1")).unwrap();
    assert_eq!(location(&fa, &p).as_deref(), Some("/dav/KiCad%20Sachen/Platine%201/"));
    assert_eq!(location(&fa, Path::new("/nowhere")), None);
}

#[test]
fn basic_only_encrypted_or_local() {
    use crate::auth::Auth;
    let h = HeaderMap::new();
    let far = Some("192.0.2.9:5000".parse().unwrap());
    let near = Some("127.0.0.1:5000".parse().unwrap());
    assert!(!basic_transport_ok(&Auth::new(false, false), &h, far));
    assert!(!basic_transport_ok(&Auth::new(false, false), &h, None));
    assert!(basic_transport_ok(&Auth::new(false, false), &h, near));
    assert!(basic_transport_ok(&Auth::new(false, true), &h, far));
    // behind the proxy: only through it, and not when it reports plain http
    assert!(basic_transport_ok(&Auth::new(true, false), &h, near));
    assert!(!basic_transport_ok(&Auth::new(true, false), &h, far));
    let mut plain = HeaderMap::new();
    plain.insert("x-forwarded-proto", HeaderValue::from_static("http"));
    assert!(!basic_transport_ok(&Auth::new(true, false), &plain, near));
}

#[tokio::test]
async fn no_doc_root_no_dav() {
    let dir = tempfile::tempdir().unwrap();
    let db = crate::db::test_db(dir.path()).await;
    let addr = serve(state(db, Default::default(), true)).await;
    assert_eq!(call(addr, "PROPFIND", "/dav/", &[], b"").await.status, 404);
    assert_eq!(call(addr, "GET", "/dav/x/y", &[], b"").await.status, 404);
}

#[tokio::test]
async fn auth_per_mode_and_right() {
    let f = fixture().await;
    let st = state(f.db.clone(), f.files.clone(), false);
    let addr = serve(st.clone()).await;
    // no users on a network server: reading open as in the API, never writing
    assert_eq!(call(addr, "GET", "/dav/proj/a.txt", &[], b"").await.status, 200);
    let r = call(addr, "PUT", "/dav/proj/x.txt", &[], b"x").await;
    assert_eq!(r.status, 403, "{}", r.text());
    assert!(!f.root.join("x.txt").exists());

    add_user(&f.db, "Root", "admin").await;
    add_user(&f.db, "Anna", "entwickler").await;
    add_user(&f.db, "Lea", "lesen").await;
    st.auth.changed();
    let r = call(addr, "PROPFIND", "/dav/proj/", &[], b"").await;
    assert_eq!(r.status, 401);
    assert!(r.headers.get("www-authenticate").is_some_and(|v| v.to_str().unwrap().starts_with("Basic")), "{:?}", r.headers);
    let r = call(addr, "PROPFIND", "/dav/proj/", &[bad_basic()], b"").await;
    assert_eq!(r.status, 401);
    assert!(r.headers.contains_key("www-authenticate"));
    // read-only role: reads, cannot write
    assert_eq!(call(addr, "GET", "/dav/proj/a.txt", &[basic("Lea")], b"").await.status, 200);
    for (m, p) in [("PUT", "/dav/proj/x.txt"), ("MKCOL", "/dav/proj/neu"), ("DELETE", "/dav/proj/a.txt"), ("LOCK", "/dav/proj/a.txt")] {
        let r = call(addr, m, p, &[basic("Lea")], b"x").await;
        assert_eq!(r.status, 403, "{m} {p}: {}", r.text());
    }
    assert!(f.root.join("a.txt").exists() && !f.root.join("x.txt").exists() && !f.root.join("neu").exists());
    // the right `projekte` writes
    assert_eq!(call(addr, "PUT", "/dav/proj/x.txt", &[basic("Anna")], b"neu").await.status, 201);
    assert_eq!(std::fs::read(f.root.join("x.txt")).unwrap(), b"neu");

    // Basic over plain HTTP from the network: refused with a reason
    let far = serve_remote(st.clone()).await;
    let r = call(far, "GET", "/dav/proj/a.txt", &[basic("Anna")], b"").await;
    assert_eq!(r.status, 403);
    assert!(r.text().contains("HTTPS"), "{}", r.text());
}

#[tokio::test]
async fn local_server_writes_without_login() {
    let f = fixture().await;
    let addr = serve(state(f.db.clone(), f.files.clone(), true)).await;
    assert_eq!(call(addr, "PUT", "/dav/proj/lokal.txt", &[], b"ok").await.status, 201);
    let r = call(addr, "PROPFIND", "/dav/", &[("depth", "1".into())], b"").await;
    assert_eq!(r.status, 207);
    assert!(r.text().contains("<D:href>/dav/proj/</D:href>"), "{}", r.text());
    // the top level itself takes no writes
    assert_eq!(call(addr, "MKCOL", "/dav/neu", &[], b"").await.status, 404);
}

#[tokio::test]
async fn round_trip_put_get_propfind_move_delete() {
    let f = fixture().await;
    let st = state(f.db.clone(), f.files.clone(), false);
    add_user(&f.db, "Root", "admin").await;
    add_user(&f.db, "Anna", "entwickler").await;
    let addr = serve(st).await;
    let a = || vec![basic("Anna")];
    let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let r = call(addr, "PUT", "/dav/proj/board/neu.bin", &a(), &data).await;
    assert_eq!(r.status, 201, "{}", r.text());
    let r = call(addr, "GET", "/dav/proj/board/neu.bin", &a(), b"").await;
    assert_eq!((r.status, r.body == data), (200, true));
    assert_eq!(r.headers.get("x-content-type-options").unwrap(), "nosniff");

    // overwrite: atomic, permissions kept, no temporary file left
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(f.root.join("a.txt"), std::fs::Permissions::from_mode(0o640)).unwrap();
        assert_eq!(call(addr, "PUT", "/dav/proj/a.txt", &a(), b"neu").await.status, 204);
        assert_eq!(std::fs::read(f.root.join("a.txt")).unwrap(), b"neu");
        assert_eq!(std::fs::metadata(f.root.join("a.txt")).unwrap().permissions().mode() & 0o777, 0o640);
    }
    let leftovers: Vec<_> = std::fs::read_dir(&f.root).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("elager-tmp")).collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    let r = call(addr, "PROPFIND", "/dav/proj/", &[basic("Anna"), ("depth", "1".into())], b"").await;
    assert_eq!(r.status, 207);
    let t = r.text();
    assert!(t.contains("/dav/proj/a.txt") && t.contains("/dav/proj/board/"), "{t}");
    assert!(!t.contains(".git") && !t.contains(".local") && !t.contains("elager-tmp"), "{t}");

    let dest = format!("http://{addr}/dav/proj/board/umbenannt.bin");
    let r = call(addr, "MOVE", "/dav/proj/board/neu.bin", &[basic("Anna"), ("destination", dest)], b"").await;
    assert_eq!(r.status, 201, "{}", r.text());
    assert!(!f.root.join("board/neu.bin").exists() && f.root.join("board/umbenannt.bin").exists());
    let r = call(addr, "COPY", "/dav/proj/a.txt", &[basic("Anna"), ("destination", "/dav/proj/b.txt".into())], b"").await;
    assert_eq!(r.status, 201, "{}", r.text());
    assert_eq!(call(addr, "MKCOL", "/dav/proj/neuer%20Ordner", &a(), b"").await.status, 201);
    assert!(f.root.join("neuer Ordner").is_dir());
    assert_eq!(call(addr, "DELETE", "/dav/proj/board/umbenannt.bin", &a(), b"").await.status, 204);
    assert_eq!(call(addr, "GET", "/dav/proj/board/umbenannt.bin", &a(), b"").await.status, 404);
    // fake locks for Windows and macOS
    let lock = r#"<?xml version="1.0"?><D:lockinfo xmlns:D="DAV:"><D:lockscope><D:exclusive/></D:lockscope><D:locktype><D:write/></D:locktype></D:lockinfo>"#;
    assert_eq!(call(addr, "LOCK", "/dav/proj/a.txt", &a(), lock.as_bytes()).await.status, 200);
    let r = call(addr, "OPTIONS", "/dav/proj/", &a(), b"").await;
    assert!(r.headers.get("dav").is_some_and(|v| v.to_str().unwrap().contains('2')), "{:?}", r.headers);
}

#[tokio::test]
async fn paths_stay_inside_and_hidden_stays_hidden() {
    let f = fixture().await;
    let st = state(f.db.clone(), f.files.clone(), false);
    add_user(&f.db, "Anna", "admin").await;
    let addr = serve(st).await;
    let a = || vec![basic("Anna")];
    // `..`, encoded or not, and hidden entries do not exist for reading
    for p in [
        "/dav/proj/../outside/secret.txt",
        "/dav/proj/%2e%2e/outside/secret.txt",
        "/dav/proj/.git/config",
        "/dav/proj/.local/note.txt",
        "/dav/proj/.local/state/elager/backup/ElageR.ini",
        "/dav/proj/board/.git",
    ] {
        let r = call(addr, "GET", p, &a(), b"").await;
        assert_eq!(r.status, 404, "{p}: {}", r.text());
        assert_eq!(call(addr, "PROPFIND", p, &a(), b"").await.status, 404, "{p}");
    }
    // … and refuse writing
    for (m, p) in [
        ("PUT", "/dav/proj/.git/config"),
        ("PUT", "/dav/proj/.git/hooks/post-checkout"),
        ("PUT", "/dav/proj/.local/x.txt"),
        ("PUT", "/dav/proj/.DS_Store"),
        ("PUT", "/dav/proj/._a.txt"),
        ("MKCOL", "/dav/proj/.hidden"),
        ("DELETE", "/dav/proj/.local"),
        ("DELETE", "/dav/proj/.git"),
        ("PUT", "/dav/proj/../outside/x.txt"),
        ("PUT", "/dav/proj/einstellungen.ini"),
    ] {
        let r = call(addr, m, p, &a(), b"x").await;
        assert_eq!(r.status, 403, "{m} {p}: {}", r.text());
    }
    assert_eq!(std::fs::read_to_string(f.root.join(".git/config")).unwrap(), "[core]");
    assert!(f.root.join(".local/note.txt").exists() && !f.root.join(".DS_Store").exists());
    // the root itself cannot be removed, nothing in it is touched
    assert_eq!(call(addr, "DELETE", "/dav/proj/", &a(), b"").await.status, 403);
    assert_eq!(call(addr, "DELETE", "/dav/proj", &a(), b"").await.status, 403);
    assert!(f.root.join("a.txt").exists());
    // a folder holding a repository (released revisions) is neither moved, deleted nor overwritten
    let r = call(addr, "MOVE", "/dav/proj/board/", &[basic("Anna"), ("destination", "/dav/proj/board2/".into())], b"").await;
    assert_eq!(r.status, 403, "{}", r.text());
    let r = call(addr, "DELETE", "/dav/proj/board/", &a(), b"").await;
    assert_eq!(r.status, 403, "{}", r.text());
    std::fs::create_dir_all(f.root.join("leer")).unwrap();
    let r = call(addr, "COPY", "/dav/proj/leer/", &[basic("Anna"), ("destination", "/dav/proj/board/".into())], b"").await;
    assert_eq!(r.status, 403, "{}", r.text());
    assert!(f.root.join("board/.git").is_dir() && f.root.join("board/plan.txt").exists());
    // Destination outside the root, into another root, hidden, or the top level
    for d in [
        "/dav/proj/../outside/a.txt".to_string(),
        "/dav/anders/a.txt".to_string(),
        "/dav/proj/.git/a.txt".to_string(),
        "/dav/proj/.local/a.txt".to_string(),
        format!("http://{addr}/dav/proj/%2e%2e/a.txt"),
        "/dav/".to_string(),
    ] {
        for m in ["MOVE", "COPY"] {
            let r = call(addr, m, "/dav/proj/a.txt", &[basic("Anna"), ("destination", d.clone())], b"").await;
            assert_eq!(r.status, 403, "{m} → {d}: {}", r.text());
        }
    }
    #[cfg(unix)]
    {
        // a symlink to a folder outside: neither readable nor writable, also as target
        assert_eq!(call(addr, "GET", "/dav/proj/out/secret.txt", &a(), b"").await.status, 404);
        let r = call(addr, "PUT", "/dav/proj/out/evil.txt", &a(), b"x").await;
        assert!(r.status == 403 || r.status == 409, "{}", r.status);
        let r = call(addr, "COPY", "/dav/proj/a.txt", &[basic("Anna"), ("destination", "/dav/proj/out/a.txt".into())], b"").await;
        assert!(!(200..300).contains(&r.status), "{}", r.status);
        let r = call(addr, "PROPFIND", "/dav/proj/out/", &[basic("Anna"), ("depth", "1".into())], b"").await;
        assert_eq!(r.status, 404);
        assert!(!f.outside.join("evil.txt").exists() && !f.outside.join("a.txt").exists());
    }
    assert!(f.root.join("a.txt").exists());
}
