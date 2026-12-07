// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Protection of the ElageR extension in the database (the "ORM" part shared by
//! all ElageR installations working on it, possibly on several machines):
//!
//! * **Version check**: a database whose extension is newer than this program
//!   knows ([`DDL_VERSION`]) is refused with a clear message – an older ElageR
//!   must not work on (or "repair") a newer schema. The program version that
//!   last raised the extension is kept in `elager_meta` (`elager_version`).
//! * **Upgrade marker**: an ElageR that installs, upgrades or removes the
//!   extension first adds a column `upgrade_v<target>_<host>_<pid>` to the helper
//!   table `elager_temp` (committed at once, visible to everybody), does its
//!   work and drops the column again. Another ElageR starting meanwhile sees the
//!   marker, waits until it is gone and checks the version again. A marker that
//!   stays names host and PID; an orphan of this host (PID dead) is removed
//!   automatically. The transactional lock of [`Db::locked_ddl`] remains as a
//!   second layer.

use super::ddl::DDL_VERSION;
use super::{Backend, Db, RowExt};
use anyhow::{bail, Context, Result};
use std::time::{Duration, Instant};

const TABLE: &str = "elager_temp";
const PREFIX: &str = "upgrade_v";

/// How long a start waits for a foreign upgrade (`ELAGER_UPGRADE_WAIT` seconds).
fn max_wait() -> Duration {
    let secs = std::env::var("ELAGER_UPGRADE_WAIT").ok().and_then(|s| s.parse().ok()).unwrap_or(120);
    Duration::from_secs(secs)
}

/// Host name as it may appear in a column name: `[a-z0-9_]`, at most 30 chars.
pub fn host_tag() -> String {
    let h = whoami::fallible::hostname().unwrap_or_else(|_| "unbekannt".into()).to_lowercase();
    let t: String = h.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(30).collect();
    if t.is_empty() {
        "unbekannt".into()
    } else {
        t
    }
}

/// A marker column, parsed from its name.
#[derive(Debug, PartialEq)]
pub struct Marker {
    pub column: String,
    pub target: i64,
    pub host: String,
    pub pid: u32,
}

impl Marker {
    fn own(target: i64) -> Marker {
        let (host, pid) = (host_tag(), std::process::id());
        Marker { column: format!("{PREFIX}{target}_{host}_{pid}"), target, host, pid }
    }

    /// `upgrade_v<target>_<host>_<pid>`; the host may itself contain `_`.
    pub fn parse(column: &str) -> Option<Marker> {
        let rest = column.to_ascii_lowercase();
        let rest = rest.strip_prefix(PREFIX)?;
        let (target, rest) = rest.split_once('_')?;
        let (host, pid) = rest.rsplit_once('_')?;
        Some(Marker { column: column.to_string(), target: target.parse().ok()?, host: host.to_string(), pid: pid.parse().ok()? })
    }

    /// Left behind by a crashed ElageR on this host? (Only decidable where
    /// `daemon::alive` can check a PID; elsewhere a marker is never an orphan.)
    fn orphan(&self) -> bool {
        cfg!(unix) && self.host == host_tag() && self.pid != std::process::id() && !crate::daemon::alive(self.pid)
    }

    fn describe(&self) -> String {
        format!("Upgrade auf v{} durch Rechner {} (PID {})", self.target, self.host, self.pid)
    }
}

async fn markers(db: &Db) -> Result<Vec<Marker>> {
    if !db.schema().await.has_table(TABLE) {
        // the cache may be older than a marker of another process
        db.reload_schema().await?;
        if !db.schema().await.has_table(TABLE) {
            return Ok(Vec::new());
        }
    }
    let sql = match db.backend {
        Backend::Sqlite => format!("SELECT name AS col FROM pragma_table_info('{TABLE}')"),
        Backend::Postgres => format!(
            "SELECT column_name::text AS col FROM information_schema.columns WHERE table_name = '{TABLE}' AND table_schema = current_schema()"
        ),
        Backend::MySql => format!("SELECT COLUMN_NAME AS col FROM information_schema.COLUMNS WHERE TABLE_NAME = '{TABLE}' AND TABLE_SCHEMA = DATABASE()"),
    };
    let rows = db.query(&sql, &[]).await.context("Upgrade-Marker nicht lesbar")?;
    Ok(rows.iter().filter_map(|r| r.text("col")).filter_map(|c| Marker::parse(&c)).collect())
}

async fn drop_column(db: &Db, column: &str) -> Result<()> {
    let sql = format!("ALTER TABLE {TABLE} DROP COLUMN {column}");
    if let Err(e) = db.execute_raw(&sql).await {
        // SQLite before 3.35 knows no DROP COLUMN: the table only holds markers,
        // so it is re-created without them unless others are pending.
        if db.backend == Backend::Sqlite && markers(db).await?.iter().all(|m| m.column == column) {
            db.execute_raw(&format!("DROP TABLE {TABLE}")).await?;
            db.execute_raw(&format!("CREATE TABLE {TABLE} (id INTEGER)")).await?;
        } else {
            return Err(e).with_context(|| format!("Upgrade-Marker {TABLE}.{column} nicht entfernbar"));
        }
    }
    Ok(())
}

/// Waits until no foreign marker is left (removing own orphans), then
/// re-reads the schema. Fails after [`max_wait`] naming the marker.
pub async fn wait_for_markers(db: &Db) -> Result<()> {
    let deadline = Instant::now() + max_wait();
    let mut said = Instant::now() - Duration::from_secs(60);
    loop {
        let mut pending = Vec::new();
        for m in markers(db).await? {
            if m.orphan() && !db.readonly {
                tracing::warn!("Verwaisten Upgrade-Marker {TABLE}.{} dieses Rechners entfernt (PID {} läuft nicht mehr)", m.column, m.pid);
                drop_column(db, &m.column).await?;
            } else if m.pid != std::process::id() || m.host != host_tag() {
                pending.push(m);
            }
        }
        let Some(m) = pending.first() else {
            db.reload_schema().await?;
            return Ok(());
        };
        if Instant::now() > deadline {
            bail!(
                "{} ist nicht abgeschlossen (Markerspalte {TABLE}.{}). Läuft dort kein ElageR mehr, ist das Upgrade \
                 abgebrochen: die Spalte von Hand entfernen (ALTER TABLE {TABLE} DROP COLUMN {}) und ElageR neu starten.",
                m.describe(),
                m.column,
                m.column
            );
        }
        if said.elapsed() >= Duration::from_secs(10) {
            tracing::info!("Warte auf das laufende {} der ElageR-Erweiterung …", m.describe());
            said = Instant::now();
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Program version that last raised the extension (if recorded).
async fn last_program(db: &Db) -> Option<String> {
    db.query("SELECT txt FROM elager_meta WHERE name = 'elager_version'", &[]).await.ok()?.first()?.text("txt")
}

/// Refuses a database whose extension is newer than this program knows.
pub async fn check_version(db: &Db) -> Result<()> {
    let Some(v) = db.schema().await.elager_ddl_version else { return Ok(()) };
    if v > DDL_VERSION {
        let by = last_program(db).await.map(|p| format!(" (zuletzt aktualisiert von ElageR {p})")).unwrap_or_default();
        bail!(
            "Die Datenbank hat ElageR-Schema v{v}{by}, diese ElageR-Version ({}) kennt nur bis v{DDL_VERSION} – bitte ElageR aktualisieren.",
            env!("CARGO_PKG_VERSION")
        );
    }
    Ok(())
}

/// Start check of every process that works on the database: wait for a
/// running upgrade elsewhere, then refuse a too new extension.
pub async fn check(db: &Db) -> Result<()> {
    wait_for_markers(db).await?;
    check_version(db).await
}

/// Runs `work` (install, upgrade, uninstall of the extension) under an upgrade
/// marker. Only one ElageR at a time gets to set its marker: if another one
/// shows up right after ours, ours is taken back and we wait.
pub async fn with_marker<T, F, Fut>(db: &Db, target: i64, work: F) -> Result<T>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    if db.readonly {
        bail!("Datenbank ist schreibgeschützt geöffnet");
    }
    let own = Marker::own(target);
    let mut round = 0u64;
    loop {
        wait_for_markers(db).await?;
        check_version(db).await?;
        db.execute_raw(&format!("CREATE TABLE IF NOT EXISTS {TABLE} (id INTEGER)")).await?;
        // a separate, auto-committed statement: visible to everybody at once
        db.execute_raw(&format!("ALTER TABLE {TABLE} ADD COLUMN {} INTEGER", own.column)).await.context("Upgrade-Marker nicht anlegbar")?;
        db.reload_schema().await?;
        let others = markers(db).await?.into_iter().filter(|m| m.column != own.column && !m.orphan()).count();
        if others == 0 {
            break;
        }
        // somebody else started at the same moment: back off, try again
        drop_column(db, &own.column).await?;
        round += 1;
        let jitter = (u64::from(std::process::id()) * 37 + round * 101) % 700;
        tokio::time::sleep(Duration::from_millis(300 + jitter)).await;
    }
    tracing::info!("Upgrade-Marker {TABLE}.{} gesetzt", own.column);
    let res = work().await;
    let dropped = drop_column(db, &own.column).await;
    db.reload_schema().await?;
    let v = res?;
    dropped?;
    tracing::info!("Upgrade-Marker {TABLE}.{} entfernt", own.column);
    Ok(v)
}

/// Records which program version raised the extension.
pub async fn record_program(db: &Db) -> Result<()> {
    let ver = env!("CARGO_PKG_VERSION");
    let head = format!("INSERT INTO elager_meta (name, val, txt) VALUES ('elager_version', {DDL_VERSION}, '{ver}')");
    let sql = match db.backend {
        Backend::Sqlite => format!("{head} ON CONFLICT(name) DO UPDATE SET val = excluded.val, txt = excluded.txt"),
        Backend::Postgres => format!("{head} ON CONFLICT (name) DO UPDATE SET val = EXCLUDED.val, txt = EXCLUDED.txt"),
        Backend::MySql => format!("{head} ON DUPLICATE KEY UPDATE val = VALUES(val), txt = VALUES(txt)"),
    };
    db.execute_raw(&sql).await
}

/// Upgrade at start (GUI server): raises an older extension under a marker.
/// Returns the previous version if it upgraded.
pub async fn upgrade(db: &Db) -> Result<Option<i64>> {
    let needs = |v: Option<i64>| v.is_some_and(|v| v < DDL_VERSION);
    if db.readonly || !needs(db.schema().await.elager_ddl_version) {
        return Ok(None);
    }
    with_marker(db, DDL_VERSION, || async {
        // somebody else may have done it while we waited
        if !needs(db.schema().await.elager_ddl_version) {
            return Ok(None);
        }
        let r = super::ddl::upgrade(db).await?;
        if r.is_some() {
            record_program(db).await?;
        }
        Ok(r)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_names() {
        let m = Marker::parse("upgrade_v2_pc_werkstatt_4711").unwrap();
        assert_eq!((m.target, m.host.as_str(), m.pid), (2, "pc_werkstatt", 4711));
        assert_eq!(Marker::parse("UPGRADE_V3_host_1").unwrap().host, "host");
        assert!(Marker::parse("id").is_none());
        assert!(Marker::parse("upgrade_vx_host_1").is_none());
        let own = Marker::own(2);
        assert_eq!(Marker::parse(&own.column), Some(own));
        assert!(host_tag().chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        // PostgreSQL identifiers: at most 63 bytes
        assert!(Marker::own(99).column.len() <= 63);
    }
}
