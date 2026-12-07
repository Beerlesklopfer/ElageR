// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Protection of the ElageR extension in the database (the "ORM" part shared by
//! all ElageR installations working on it, possibly on several machines):
//!
//! * **Version check** (at start only): a database whose extension is newer
//!   than this program knows ([`DDL_VERSION`]) is refused with a clear message
//!   – an older ElageR must not work on (or "repair") a newer schema. The
//!   program version that last raised the extension is kept in `elager_meta`
//!   (`elager_version`).
//! * **Upgrade marker**: an ElageR that installs, upgrades or removes the
//!   extension first adds a column `upgrade_v<target>_<host>_<machine id>_<pid>`
//!   (removal: `uninstall_v…`) to the helper table `elager_temp` (committed at
//!   once, visible to everybody), does its work and drops the column again.
//!   Another ElageR starting meanwhile sees the marker, waits until it is gone
//!   and checks the version again. A marker that stays names host and PID; an
//!   orphan of this machine (same machine id, PID dead) is removed
//!   automatically. The transactional lock of [`Db::locked_ddl`] remains as a
//!   second layer.

use super::ddl::DDL_VERSION;
use super::{Backend, Db, RowExt};
use anyhow::{bail, Context, Result};
use std::time::{Duration, Instant};

const TABLE: &str = "elager_temp";
const CREATE: &str = "CREATE TABLE IF NOT EXISTS elager_temp (id INTEGER PRIMARY KEY)";

/// Receives "waiting for …" notes (the IPC state of a starting instance).
pub type Notify<'a> = &'a dyn Fn(String);

/// A [`Notify`] that ignores everything.
pub fn quiet(_: String) {}

/// How long a start waits for a foreign upgrade (`ELAGER_UPGRADE_WAIT` seconds,
/// default 120).
pub fn max_wait() -> Duration {
    let secs = std::env::var("ELAGER_UPGRADE_WAIT").ok().and_then(|s| s.trim().parse().ok()).unwrap_or(120);
    Duration::from_secs(secs)
}

/// Host name as it may appear in a column name: `[a-z0-9_]`, at most 20 chars.
pub fn host_tag() -> String {
    let h = whoami::fallible::hostname().unwrap_or_else(|_| "unbekannt".into()).to_lowercase();
    let t: String = h.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(20).collect();
    if t.is_empty() {
        "unbekannt".into()
    } else {
        t
    }
}

fn hex8(s: &str) -> Option<String> {
    let h: String = s.trim().chars().filter(|c| c.is_ascii_hexdigit()).take(8).collect::<String>().to_ascii_lowercase();
    (h.len() == 8).then_some(h)
}

/// Stable id of this machine (8 hex chars): from `/etc/machine-id` on Linux,
/// otherwise a random id kept in the state dir. Host names may repeat across
/// machines; only a marker with this id can be judged an orphan here.
pub fn machine_id() -> String {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        #[cfg(target_os = "linux")]
        for f in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
            if let Some(h) = std::fs::read_to_string(f).ok().as_deref().and_then(hex8) {
                return h;
            }
        }
        let f = crate::instance::state_dir().join("machine-id");
        if let Some(h) = std::fs::read_to_string(&f).ok().as_deref().and_then(hex8) {
            return h;
        }
        let new = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        // create_new: two first starts at once agree on the file's id
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&f) {
            Ok(mut file) => {
                let _ = std::io::Write::write_all(&mut file, format!("{new}\n").as_bytes());
                new
            }
            Err(_) => std::fs::read_to_string(&f).ok().as_deref().and_then(hex8).unwrap_or(new),
        }
    })
    .clone()
}

/// What a marker announces.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Op {
    /// Installation or upgrade to the target version.
    Upgrade,
    /// Removal of the extension.
    Uninstall,
}

impl Op {
    fn prefix(self) -> &'static str {
        match self {
            Op::Upgrade => "upgrade_v",
            Op::Uninstall => "uninstall_v",
        }
    }
}

/// A marker column, parsed from its name.
#[derive(Debug, PartialEq)]
pub struct Marker {
    pub column: String,
    pub op: Op,
    pub target: i64,
    pub host: String,
    /// Machine id (None: marker of an older ElageR without it).
    pub machine: Option<String>,
    pub pid: u32,
}

impl Marker {
    fn own(op: Op, target: i64) -> Marker {
        let (host, machine, pid) = (host_tag(), machine_id(), std::process::id());
        Marker { column: format!("{}{target}_{host}_{machine}_{pid}", op.prefix()), op, target, host, machine: Some(machine), pid }
    }

    /// `<op>_v<target>_<host>_<machine id>_<pid>`; the host may itself contain `_`.
    pub fn parse(column: &str) -> Option<Marker> {
        let lower = column.to_ascii_lowercase();
        let (op, rest) = [Op::Upgrade, Op::Uninstall].into_iter().find_map(|op| lower.strip_prefix(op.prefix()).map(|r| (op, r)))?;
        let (target, rest) = rest.split_once('_')?;
        let (rest, pid) = rest.rsplit_once('_')?;
        let (host, machine) = match rest.rsplit_once('_') {
            Some((h, m)) if !h.is_empty() && m.len() == 8 && m.chars().all(|c| c.is_ascii_hexdigit()) => (h.to_string(), Some(m.to_string())),
            _ => (rest.to_string(), None),
        };
        if host.is_empty() {
            return None;
        }
        Some(Marker { column: column.to_string(), op, target: target.parse().ok()?, host, machine, pid: pid.parse().ok()? })
    }

    fn mine(&self) -> bool {
        self.machine.as_deref() == Some(machine_id().as_str()) && self.host == host_tag()
    }

    /// Left behind by a crashed ElageR on this machine? Only decidable where
    /// `daemon::alive` can check a PID; elsewhere a marker is never an orphan.
    fn orphan(&self) -> bool {
        cfg!(unix) && self.mine() && self.pid != std::process::id() && !crate::daemon::alive(self.pid)
    }

    /// "Upgrade der ElageR-Erweiterung auf v2 (Rechner pc, PID 12)"
    pub fn describe(&self) -> String {
        let what = match self.op {
            Op::Upgrade => format!("Upgrade der ElageR-Erweiterung auf v{}", self.target),
            Op::Uninstall => "Entfernen der ElageR-Erweiterung".to_string(),
        };
        format!("{what} (Rechner {}, PID {})", self.host, self.pid)
    }
}

/// Does `elager_temp` exist? Asked the database, not the schema cache (another
/// process may just have created it).
async fn table_exists(db: &Db) -> Result<bool> {
    let sql = match db.backend {
        Backend::Sqlite => format!("SELECT name AS t FROM sqlite_master WHERE type = 'table' AND name = '{TABLE}'"),
        Backend::Postgres => format!("SELECT to_regclass('{TABLE}')::text AS t"),
        Backend::MySql => format!("SELECT TABLE_NAME AS t FROM information_schema.TABLES WHERE TABLE_NAME = '{TABLE}' AND TABLE_SCHEMA = DATABASE()"),
    };
    let rows = db.query(&sql, &[]).await.context("Tabelle elager_temp nicht prüfbar")?;
    Ok(rows.iter().any(|r| r.text("t").is_some()))
}

/// All columns of `elager_temp` (empty without the table).
async fn columns(db: &Db) -> Result<Vec<String>> {
    if !table_exists(db).await? {
        return Ok(Vec::new());
    }
    let sql = match db.backend {
        Backend::Sqlite => format!("SELECT name AS col FROM pragma_table_info('{TABLE}')"),
        Backend::Postgres => format!(
            "SELECT column_name::text AS col FROM information_schema.columns WHERE table_name = '{TABLE}' AND table_schema = current_schema()"
        ),
        Backend::MySql => format!("SELECT COLUMN_NAME AS col FROM information_schema.COLUMNS WHERE TABLE_NAME = '{TABLE}' AND TABLE_SCHEMA = DATABASE()"),
    };
    let rows = db.query(&sql, &[]).await.context("Upgrade-Marker nicht lesbar")?;
    Ok(rows.iter().filter_map(|r| r.text("col")).collect())
}

async fn markers(db: &Db) -> Result<Vec<Marker>> {
    Ok(columns(db).await?.iter().filter_map(|c| Marker::parse(c)).collect())
}

/// SQLite before 3.35 knows no `ALTER TABLE … DROP COLUMN`.
async fn sqlite_without_drop_column(db: &Db) -> Result<bool> {
    if db.backend != Backend::Sqlite {
        return Ok(false);
    }
    let v = db.scalar("SELECT sqlite_version() AS v", &[]).await?;
    let v = v.as_str().unwrap_or("3.35").to_string();
    let mut parts = v.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let (major, minor) = (parts.next().unwrap_or(3), parts.next().unwrap_or(35));
    Ok((major, minor) < (3, 35))
}

/// Creates the marker table; another starter doing the same at this moment
/// is fine (PostgreSQL may then report 23505/42P07 although `IF NOT EXISTS`).
async fn create_table(db: &Db) -> Result<()> {
    match db.execute_raw(CREATE).await {
        Ok(()) => Ok(()),
        Err(e) if table_exists(db).await.unwrap_or(false) => {
            tracing::debug!("{TABLE} gleichzeitig von einem anderen ElageR angelegt: {e:#}");
            Ok(())
        }
        Err(e) => Err(e).context("Tabelle elager_temp nicht anlegbar"),
    }
}

/// Drops a marker column. A column already gone (another starter removed the
/// same orphan) counts as success.
async fn drop_column(db: &Db, column: &str) -> Result<()> {
    let res = if sqlite_without_drop_column(db).await? {
        // re-create the table with the remaining columns, in one transaction
        let keep: Vec<String> = columns(db).await?.into_iter().filter(|c| c != column && c != "id").collect();
        let cols: String = keep.iter().map(|c| format!(", {c} INTEGER")).collect();
        let script = format!(
            "BEGIN IMMEDIATE;\nCREATE TABLE {TABLE}_neu (id INTEGER PRIMARY KEY{cols});\nDROP TABLE {TABLE};\n\
             ALTER TABLE {TABLE}_neu RENAME TO {TABLE};\nCOMMIT"
        );
        db.execute_raw(&script).await
    } else if db.backend == Backend::Postgres {
        db.execute_raw(&format!("ALTER TABLE {TABLE} DROP COLUMN IF EXISTS {column}")).await
    } else {
        db.execute_raw(&format!("ALTER TABLE {TABLE} DROP COLUMN {column}")).await
    };
    match res {
        Ok(()) => Ok(()),
        Err(e) => {
            let gone = !columns(db).await?.iter().any(|c| c.eq_ignore_ascii_case(column));
            if gone {
                Ok(())
            } else {
                Err(e).with_context(|| format!("Upgrade-Marker {TABLE}.{column} nicht entfernbar"))
            }
        }
    }
}

/// PostgreSQL keeps dropped columns until the table is rewritten, and a table
/// has at most 1600 columns: re-create `elager_temp` once it has seen many
/// markers – only while none is set.
async fn compact(db: &Db) -> Result<()> {
    if db.backend != Backend::Postgres {
        return Ok(());
    }
    let n = db.scalar(&format!("SELECT max(attnum)::bigint AS n FROM pg_attribute WHERE attrelid = to_regclass('{TABLE}')"), &[]).await?;
    if n.as_i64().unwrap_or(0) <= 1000 || !markers(db).await?.is_empty() {
        return Ok(());
    }
    let script = vec![
        format!("LOCK TABLE {TABLE} IN ACCESS EXCLUSIVE MODE"),
        format!(
            "DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_name = '{TABLE}' \
             AND table_schema = current_schema() AND column_name <> 'id') THEN DROP TABLE {TABLE}; \
             CREATE TABLE {TABLE} (id INTEGER PRIMARY KEY); END IF; END $$"
        ),
    ];
    db.locked_script(&script).await.context("elager_temp nicht neu anlegbar")?;
    tracing::info!("Tabelle {TABLE} neu angelegt (viele gelöschte Marker-Spalten)");
    Ok(())
}

/// Removes an orphan of this machine (read-only: only reports it). Returns
/// whether the marker may be ignored.
async fn clear_orphan(db: &Db, m: &Marker, reported: &mut Vec<String>) -> Result<bool> {
    if db.readonly {
        if !reported.contains(&m.column) {
            tracing::warn!(
                "Verwaister Upgrade-Marker {TABLE}.{} dieses Rechners (PID {} läuft nicht mehr) – mit --readonly nicht entfernt",
                m.column,
                m.pid
            );
            reported.push(m.column.clone());
        }
        return Ok(true);
    }
    drop_column(db, &m.column).await?;
    tracing::warn!("Verwaisten Upgrade-Marker {TABLE}.{} dieses Rechners entfernt (PID {} lief nicht mehr)", m.column, m.pid);
    Ok(true)
}

/// Waits until no foreign marker is left (removing own orphans), then
/// re-reads the schema. Fails after [`max_wait`] naming the marker.
pub async fn wait_for_markers(db: &Db, notify: Notify<'_>) -> Result<()> {
    let wait = max_wait();
    let deadline = Instant::now() + wait;
    let mut said = Instant::now() - Duration::from_secs(60);
    let mut reported = Vec::new();
    loop {
        let mut pending = Vec::new();
        for m in markers(db).await? {
            if m.orphan() {
                clear_orphan(db, &m, &mut reported).await?;
            } else if !(m.mine() && m.pid == std::process::id()) {
                pending.push(m);
            }
        }
        let Some(m) = pending.first() else {
            db.reload_schema().await?;
            return Ok(());
        };
        if Instant::now() > deadline {
            bail!(
                "{} ist nach {} s Wartezeit nicht abgeschlossen (Markerspalte {TABLE}.{}). Läuft dort kein ElageR mehr, ist der \
                 Vorgang abgebrochen: die Spalte von Hand entfernen (ALTER TABLE {TABLE} DROP COLUMN {}) und ElageR neu starten.",
                m.describe(),
                wait.as_secs(),
                m.column,
                m.column
            );
        }
        if said.elapsed() >= Duration::from_secs(10) {
            tracing::info!("Warte auf das laufende {} …", m.describe());
            notify(format!("warte auf Upgrade-Marker ({}) …", m.describe()));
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
pub async fn check(db: &Db, notify: Notify<'_>) -> Result<()> {
    wait_for_markers(db, notify).await?;
    check_version(db).await
}

/// A random pause of 300–1000 ms (concurrent starters must not meet again).
fn jitter() -> Duration {
    Duration::from_millis(300 + (uuid::Uuid::new_v4().as_u128() % 700) as u64)
}

/// Runs `work` (install, upgrade, uninstall of the extension) under a marker.
/// Only one ElageR at a time gets to set its marker: if another one shows up
/// right after ours, ours is taken back and we wait.
pub async fn with_marker<T, F, Fut>(db: &Db, op: Op, target: i64, notify: Notify<'_>, work: F) -> Result<T>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    if db.readonly {
        bail!("Datenbank ist schreibgeschützt geöffnet");
    }
    let own = Marker::own(op, target);
    let deadline = Instant::now() + max_wait();
    loop {
        wait_for_markers(db, notify).await?;
        check_version(db).await?;
        create_table(db).await?;
        // a separate, auto-committed statement: visible to everybody at once
        if let Err(e) = db.execute_raw(&format!("ALTER TABLE {TABLE} ADD COLUMN {} INTEGER", own.column)).await {
            if !table_exists(db).await? && Instant::now() < deadline {
                continue; // re-created by another starter (compact) meanwhile
            }
            return Err(e).context("Upgrade-Marker nicht anlegbar");
        }
        let others: Vec<Marker> = markers(db).await?.into_iter().filter(|m| m.column != own.column && !m.orphan()).collect();
        let Some(other) = others.first() else { break };
        // somebody else started at the same moment: back off, try again
        drop_column(db, &own.column).await?;
        if Instant::now() > deadline {
            bail!("{} läuft gleichzeitig – nach {} s aufgegeben, bitte später erneut versuchen.", other.describe(), max_wait().as_secs());
        }
        tokio::time::sleep(jitter()).await;
    }
    db.reload_schema().await?;
    tracing::info!("Upgrade-Marker {TABLE}.{} gesetzt", own.column);
    // tests only: hold the marker a while, so concurrent starters meet it
    if let Some(ms) = std::env::var("ELAGER_TEST_MARKER_HOLD_MS").ok().and_then(|v| v.parse().ok()) {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }
    let res = work().await;
    let dropped = drop_column(db, &own.column).await;
    db.reload_schema().await?;
    let v = res?;
    dropped?;
    tracing::info!("Upgrade-Marker {TABLE}.{} entfernt", own.column);
    if let Err(e) = compact(db).await {
        tracing::warn!("{e:#}");
    }
    Ok(v)
}

/// After `db uninstall --purge`: removes `elager_temp` too, unless a foreign
/// marker is set.
pub async fn drop_table_if_unused(db: &Db) -> Result<bool> {
    if !markers(db).await?.is_empty() {
        return Ok(false);
    }
    db.execute_raw(&format!("DROP TABLE IF EXISTS {TABLE}")).await?;
    db.reload_schema().await?;
    Ok(true)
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
pub async fn upgrade(db: &Db, notify: Notify<'_>) -> Result<Option<i64>> {
    let needs = |v: Option<i64>| v.is_some_and(|v| v < DDL_VERSION);
    if db.readonly || !needs(db.schema().await.elager_ddl_version) {
        return Ok(None);
    }
    with_marker(db, Op::Upgrade, DDL_VERSION, notify, || async {
        // somebody else may have done it while we waited
        if !needs(db.schema().await.elager_ddl_version) {
            tracing::info!("ElageR-Erweiterung wurde inzwischen von einem anderen ElageR aktualisiert");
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
        let m = Marker::parse("upgrade_v2_pc_werkstatt_0a1b2c3d_4711").unwrap();
        assert_eq!((m.op, m.target, m.host.as_str(), m.machine.as_deref(), m.pid), (Op::Upgrade, 2, "pc_werkstatt", Some("0a1b2c3d"), 4711));
        let m = Marker::parse("uninstall_v0_host_deadbeef_1").unwrap();
        assert_eq!((m.op, m.host.as_str()), (Op::Uninstall, "host"));
        // older form without machine id: never an orphan
        let m = Marker::parse("UPGRADE_V3_host_1").unwrap();
        assert_eq!((m.host.as_str(), m.machine.as_deref()), ("host", None));
        assert!(!m.orphan());
        assert!(Marker::parse("id").is_none());
        assert!(Marker::parse("upgrade_vx_host_1").is_none());
        let own = Marker::own(Op::Upgrade, 2);
        assert_eq!(Marker::parse(&own.column), Some(own));
        assert!(host_tag().chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        assert_eq!(machine_id().len(), 8);
        // PostgreSQL identifiers: at most 63 bytes, also with the longest PID
        let longest = format!("uninstall_v999_{}_{}_{}", "h".repeat(20), machine_id(), u32::MAX);
        assert!(longest.len() <= 63, "{longest}");
    }
}
