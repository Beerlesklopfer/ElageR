// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Instance lock on the database itself: the hard guarantee that only one
//! ElageR process works on a database – also across OS users, machines and
//! different spellings of the URL.
//!
//! * PostgreSQL: `pg_try_advisory_lock(<ElageR>, hashtext(current_database()))`
//!   on a dedicated connection outside the pool, held for the life of the process.
//! * MySQL/MariaDB: `GET_LOCK('elager_instance_<db>', 0)` on a dedicated connection.
//! * SQLite: exclusive lock on a file in ElageR's state dir named after the
//!   database file's device and inode (nothing is created next to the
//!   database: that is EleLa's folder).
//!
//! If the lock connection breaks, it is re-established; if somebody else holds
//! the lock by then, [`DbLock::lost`] fires and the process shuts down.

use anyhow::{bail, Context, Result};
use sqlx::Connection;
use std::str::FromStr;
use std::time::Duration;
use tokio::sync::watch;

/// First key of the advisory lock ("ELGR").
const PG_CLASS: i32 = 0x454C_4752;
const MY_LOCK: &str = "LEFT(CONCAT('elager_instance_', DATABASE()), 64)";
const CHECK: Duration = Duration::from_secs(10);

pub struct DbLock {
    lost: watch::Receiver<Option<String>>,
    task: Option<tokio::task::JoinHandle<()>>,
    _file: Option<std::fs::File>,
}

impl Drop for DbLock {
    fn drop(&mut self) {
        if let Some(t) = &self.task {
            t.abort(); // drops the connection: the server releases the lock
        }
    }
}

impl DbLock {
    /// Resolves when the lock was lost for good (with the reason).
    pub fn lost(&self) -> impl std::future::Future<Output = String> + Send + 'static {
        let mut rx = self.lost.clone();
        async move {
            let r = rx.wait_for(|l| l.is_some()).await.map(|l| l.clone().unwrap_or_default());
            match r {
                Ok(reason) => reason,
                // sender gone without a message: never lost
                Err(_) => std::future::pending().await,
            }
        }
    }
}

fn taken_hint() -> &'static str {
    "Es darf nur ein ElageR-Prozess je Datenbank laufen; die Sperre gilt auch rechnerübergreifend."
}

/// Name under which the lock connection shows up (pg_stat_activity).
fn holder_name() -> String {
    let host = whoami::fallible::hostname().unwrap_or_else(|_| "?".into());
    format!("ElageR {} PID {} auf {host}", env!("CARGO_PKG_VERSION"), std::process::id())
}

/// Takes the instance lock of the database at `url`.
pub async fn acquire(url: &str, display_url: &str) -> Result<DbLock> {
    let url = url.trim();
    if url.starts_with("sqlite:") {
        return sqlite(url, display_url);
    }
    let (tx, rx) = watch::channel(None);
    let task = if url.starts_with("postgres:") || url.starts_with("postgresql:") {
        let opts = sqlx::postgres::PgConnectOptions::from_str(url)?.application_name(&holder_name());
        let conn = pg_lock(&opts, display_url).await?;
        let display = display_url.to_string();
        tokio::spawn(async move {
            let mut conn = conn;
            loop {
                tokio::time::sleep(CHECK).await;
                if conn.ping().await.is_ok() {
                    continue;
                }
                tracing::warn!("Verbindung der Datenbanksperre abgerissen – verbinde neu");
                let mut delay = Duration::from_secs(2);
                conn = loop {
                    match pg_lock(&opts, &display).await {
                        Ok(c) => {
                            tracing::info!("Datenbanksperre wieder übernommen");
                            break c;
                        }
                        Err(e) if e.downcast_ref::<Taken>().is_some() => {
                            let _ = tx.send(Some(format!("Datenbanksperre verloren: {e:#}")));
                            return;
                        }
                        Err(e) => {
                            tracing::warn!("Datenbanksperre: {e:#} – neuer Versuch in {} s", delay.as_secs());
                            tokio::time::sleep(delay).await;
                            delay = (delay * 2).min(Duration::from_secs(30));
                        }
                    }
                };
            }
        })
    } else if url.starts_with("mysql:") || url.starts_with("mariadb:") {
        let opts = sqlx::mysql::MySqlConnectOptions::from_str(&url.replacen("mariadb:", "mysql:", 1))?;
        let conn = my_lock(&opts, display_url).await?;
        let display = display_url.to_string();
        tokio::spawn(async move {
            let mut conn = conn;
            loop {
                tokio::time::sleep(CHECK).await;
                if conn.ping().await.is_ok() {
                    continue;
                }
                tracing::warn!("Verbindung der Datenbanksperre abgerissen – verbinde neu");
                let mut delay = Duration::from_secs(2);
                conn = loop {
                    match my_lock(&opts, &display).await {
                        Ok(c) => {
                            tracing::info!("Datenbanksperre wieder übernommen");
                            break c;
                        }
                        Err(e) if e.downcast_ref::<Taken>().is_some() => {
                            let _ = tx.send(Some(format!("Datenbanksperre verloren: {e:#}")));
                            return;
                        }
                        Err(e) => {
                            tracing::warn!("Datenbanksperre: {e:#} – neuer Versuch in {} s", delay.as_secs());
                            tokio::time::sleep(delay).await;
                            delay = (delay * 2).min(Duration::from_secs(30));
                        }
                    }
                };
            }
        })
    } else {
        bail!("Unbekannter Datenbanktyp in URL '{display_url}'");
    };
    Ok(DbLock { lost: rx, task: Some(task), _file: None })
}

/// The lock is held by somebody else (message names the holder).
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct Taken(String);

async fn pg_lock(opts: &sqlx::postgres::PgConnectOptions, display_url: &str) -> Result<sqlx::PgConnection> {
    let mut conn = tokio::time::timeout(Duration::from_secs(10), sqlx::PgConnection::connect_with(opts))
        .await
        .map_err(|_| anyhow::anyhow!("PostgreSQL {display_url} antwortet nicht"))?
        .with_context(|| format!("PostgreSQL {display_url} nicht erreichbar"))?;
    let got: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1, hashtext(current_database()))")
        .bind(PG_CLASS)
        .fetch_one(&mut conn)
        .await
        .context("Datenbanksperre (pg_try_advisory_lock)")?;
    if got {
        return Ok(conn);
    }
    // name the holder, as far as this user may see it
    type Holder = (Option<String>, Option<String>, Option<String>, Option<String>, i32);
    let holder: Option<Holder> = sqlx::query_as(
        "SELECT a.application_name::text, host(a.client_addr), to_char(a.backend_start, 'YYYY-MM-DD HH24:MI:SS'), a.usename::text, a.pid \
         FROM pg_locks l JOIN pg_stat_activity a ON a.pid = l.pid \
         WHERE l.locktype = 'advisory' AND l.granted AND l.objsubid = 2 \
           AND l.database = (SELECT oid FROM pg_database WHERE datname = current_database()) \
           AND l.classid::bigint = $1 AND l.objid::bigint = (hashtext(current_database())::bigint & 4294967295) \
         LIMIT 1",
    )
    .bind(i64::from(PG_CLASS))
    .fetch_optional(&mut conn)
    .await
    .unwrap_or(None);
    let who = match holder {
        Some((app, addr, start, user, pid)) => format!(
            "Halter: {}, DB-Benutzer {}, Client {}, verbunden seit {}, Server-PID {pid}",
            app.filter(|a| !a.is_empty()).unwrap_or_else(|| "unbekannt".into()),
            user.unwrap_or_else(|| "?".into()),
            addr.unwrap_or_else(|| "lokal (Unix-Socket)".into()),
            start.unwrap_or_else(|| "?".into()),
        ),
        None => "Halter nicht einsehbar".into(),
    };
    Err(Taken(format!("Die Datenbank {display_url} wird bereits von einer anderen ElageR-Instanz benutzt ({who}). {}", taken_hint())).into())
}

async fn my_lock(opts: &sqlx::mysql::MySqlConnectOptions, display_url: &str) -> Result<sqlx::MySqlConnection> {
    let mut conn = tokio::time::timeout(Duration::from_secs(10), sqlx::MySqlConnection::connect_with(opts))
        .await
        .map_err(|_| anyhow::anyhow!("MySQL/MariaDB {display_url} antwortet nicht"))?
        .with_context(|| format!("MySQL/MariaDB {display_url} nicht erreichbar"))?;
    let got: Option<i64> = sqlx::query_scalar(&format!("SELECT GET_LOCK({MY_LOCK}, 0)"))
        .fetch_one(&mut conn)
        .await
        .context("Datenbanksperre (GET_LOCK)")?;
    if got == Some(1) {
        return Ok(conn);
    }
    let holder: Option<i64> = sqlx::query_scalar(&format!("SELECT IS_USED_LOCK({MY_LOCK})")).fetch_one(&mut conn).await.unwrap_or(None);
    let who = match holder {
        Some(id) => {
            let info: Option<(Option<String>, Option<String>)> =
                sqlx::query_as("SELECT USER, HOST FROM information_schema.PROCESSLIST WHERE ID = ?").bind(id).fetch_optional(&mut conn).await.unwrap_or(None);
            match info {
                Some((u, h)) => format!("Halter: Verbindung {id}, Benutzer {}, Client {}", u.unwrap_or_default(), h.unwrap_or_default()),
                None => format!("Halter: Verbindung {id}"),
            }
        }
        None => "Halter nicht einsehbar".into(),
    };
    Err(Taken(format!("Die Datenbank {display_url} wird bereits von einer anderen ElageR-Instanz benutzt ({who}). {}", taken_hint())).into())
}

fn sqlite(url: &str, display_url: &str) -> Result<DbLock> {
    let (_tx, rx) = watch::channel(None);
    let Some(file) = crate::instance::sqlite_file(url) else {
        return Ok(DbLock { lost: rx, task: None, _file: None }); // in-memory
    };
    // a missing file is reported by the connect that follows
    let Ok(meta) = std::fs::metadata(&file) else {
        return Ok(DbLock { lost: rx, task: None, _file: None });
    };
    #[cfg(unix)]
    let key = {
        use std::os::unix::fs::MetadataExt;
        format!("sqlite-{:x}-{:x}", meta.dev(), meta.ino())
    };
    #[cfg(windows)]
    let key = {
        let _ = &meta;
        let p = std::fs::canonicalize(&file).unwrap_or(file.clone());
        format!("sqlite-{:016x}", crate::instance::fnv1a64(p.display().to_string().to_lowercase().as_bytes()))
    };
    let dir = crate::instance::lock_dir();
    crate::instance::ensure_private_dir(&dir).context("Sperrverzeichnis für SQLite-Datenbanken")?;
    let path = dir.join(format!("{key}.lock"));
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(0); // exclusive while open
    }
    let busy = |f: &std::path::Path| {
        let who = std::fs::read_to_string(f).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        anyhow::anyhow!(
            "Die Datenbank {display_url} wird bereits von einem anderen ElageR-Prozess benutzt ({}; Sperre {}). {}",
            who.unwrap_or_else(|| "Halter unbekannt".into()),
            f.display(),
            "Es darf nur ein ElageR-Prozess je Datenbank laufen."
        )
    };
    let f = match opts.open(&path) {
        Ok(f) => f,
        #[cfg(windows)]
        Err(e) if e.raw_os_error() == Some(32) => return Err(busy(&path)), // sharing violation
        Err(e) => return Err(e).with_context(|| format!("Sperrdatei {} nicht anlegbar", path.display())),
    };
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        // SAFETY: valid open file descriptor.
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() == Some(libc::EWOULDBLOCK) {
                return Err(busy(&path));
            }
            return Err(e).with_context(|| format!("Sperre {} nicht setzbar", path.display()));
        }
    }
    {
        use std::io::{Seek, Write};
        let mut w = &f;
        let _ = w.set_len(0);
        let _ = w.seek(std::io::SeekFrom::Start(0));
        let _ = writeln!(
            w,
            "PID {}, Benutzer {}, seit {}, Datei {}",
            std::process::id(),
            crate::domain::os_user(),
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            file.display()
        );
    }
    Ok(DbLock { lost: rx, task: None, _file: Some(f) })
}
