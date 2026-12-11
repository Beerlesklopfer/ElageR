// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Locks of project folders against concurrent editing (`elager_ordnersperre`).
//!
//! - A lock covers one project folder: the top-level folder below a folder of
//!   `[Dateien] DavSchreibbar` (`--dav-writable`), with everything inside it.
//! - KiCad takes it: a user who creates a KiCad lock file `~<file>.lck` (e.g.
//!   `~Board.kicad_pro.lck`, `~Board.kicad_sch.lck`, `~Board.kicad_pcb.lck`) in a
//!   project folder over WebDAV locks the folder; a mounted share (gvfs, rclone,
//!   davfs2) does that when KiCad opens the project. When the holder removes the
//!   last of these files, the lock is released ([`crate::dav`]).
//! - It belongs to one ElageR user and stays until then, or until the holder or an
//!   administrator releases it in ElageR; there is no expiry. Such a release also
//!   removes the `~*.lck` files left in the folder (a crashed KiCad).
//! - While a folder is locked, every write into it by anyone else is refused
//!   (WebDAV with 423 Locked, the project ZIP upload), also writes with the token
//!   or from this computer, which have no user.
//! - Locking is idempotent for the holder; a folder locked by someone else
//!   answers with the holder ([`DomainError::Locked`], 423).
//!
//! Without the table (extension older than v15, not installed) nothing is
//! locked and writes pass as before; taking a lock then fails with a message.

use super::{conflict, DomainError};
use crate::db::{Db, RowExt, Value};
use crate::files::FileAccess;
use anyhow::Result;
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const TABLE: &str = "elager_ordnersperre";
/// Extension version that brings the table.
pub const MIN_DDL_VERSION: i64 = 15;

/// Whether the lock table exists (extension v15).
pub fn available(schema: &crate::db::Schema) -> bool {
    schema.elager_ddl_version.is_some_and(|v| v >= MIN_DDL_VERSION) && schema.has_table(TABLE)
}

/// The lockable folders that contain the canonical path `real` (or are it): for
/// every `DavSchreibbar` folder strictly above it, the folder directly below that
/// one on the way to `real`. The most specific comes first; empty outside the
/// writable folders and for a writable folder itself.
pub fn keys(fa: &FileAccess, real: &Path) -> Vec<PathBuf> {
    let mut ws: Vec<&PathBuf> = fa.dav_writable.iter().filter(|w| real.starts_with(w) && real != w.as_path()).collect();
    ws.sort_by_key(|w| std::cmp::Reverse(w.components().count()));
    let mut out: Vec<PathBuf> = Vec::new();
    for w in ws {
        if let Some(first) = real.strip_prefix(w).ok().and_then(|rest| rest.components().next()) {
            let k = w.join(first.as_os_str());
            if !out.contains(&k) {
                out.push(k);
            }
        }
    }
    out
}

/// A KiCad lock file: `~<name>.lck` (KiCad's `LOCKFILE`: prefix `~`, the file's
/// full name, extension `lck`).
pub fn is_lock_file(name: &str) -> bool {
    name.len() > 5 && name.starts_with('~') && name.get(name.len() - 4..).is_some_and(|e| e.eq_ignore_ascii_case(".lck"))
}

/// Most entries [`lock_files`] looks at (a project folder is far smaller).
const SCAN_MAX: usize = 50_000;

/// The KiCad lock files of the project folder `folder` (a [`key`]): in it and
/// below, without hidden folders (not reachable over WebDAV), without following
/// symlinks and without nested `DavSchreibbar` folders (their project folders
/// have locks of their own). None when the scan is incomplete (a folder not
/// readable, too many entries) or `folder` is no real project folder (any more).
pub fn lock_files(fa: &FileAccess, folder: &Path) -> Option<Vec<PathBuf>> {
    if !std::fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir()) || key(fa, folder).as_deref() != Some(folder) {
        return None;
    }
    let mut out = Vec::new();
    let mut todo = vec![folder.to_path_buf()];
    let mut seen = 0usize;
    while let Some(dir) = todo.pop() {
        for e in std::fs::read_dir(&dir).ok()? {
            let e = e.ok()?;
            seen += 1;
            if seen > SCAN_MAX {
                return None;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let t = e.file_type().ok()?;
            if t.is_dir() && !name.starts_with('.') && !fa.dav_writable.contains(&e.path()) {
                todo.push(e.path());
            } else if t.is_file() && is_lock_file(&name) {
                out.push(e.path());
            }
        }
    }
    Some(out)
}

/// Serializes the steps that take or give back a lock with KiCad lock files on
/// one project folder (take → write the file → check what is left), so that a
/// lock file written meanwhile is never left without its lock. One mutex per
/// folder: a slow upload holds up only its own folder.
pub async fn guard(folders: &[PathBuf]) -> Vec<tokio::sync::OwnedMutexGuard<()>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static MAP: OnceLock<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> = OnceLock::new();
    let mut keys: Vec<PathBuf> = folders.to_vec();
    // always in the same order: no deadlock between two requests on two folders
    keys.sort();
    keys.dedup();
    let mutexes: Vec<Arc<tokio::sync::Mutex<()>>> = {
        let mut map = MAP.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        keys.into_iter().map(|k| map.entry(k).or_default().clone()).collect()
    };
    let mut out = Vec::with_capacity(mutexes.len());
    for m in mutexes {
        out.push(m.lock_owned().await);
    }
    out
}

/// Whether locks can be taken at all (table there, database writable).
pub async fn usable(db: &Db) -> bool {
    !db.readonly && available(&*db.schema().await)
}

/// The folder a lock on `real` covers (the most specific of [`keys`]).
pub fn key(fa: &FileAccess, real: &Path) -> Option<PathBuf> {
    keys(fa, real).into_iter().next()
}

/// One lock as the API and the tools show it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FolderLock {
    pub id: i64,
    /// Canonical local folder (not sent out: the server's paths stay inside).
    #[serde(skip)]
    pub folder: PathBuf,
    /// Folder name (last path component).
    pub name: String,
    /// Path below `/dav/` (decoded, with trailing `/`); None when DAV does not reach it.
    pub path: Option<String>,
    /// Holder (ElageR user name).
    pub user: String,
    pub user_id: Option<i64>,
    /// Taken at (local time, `YYYY-MM-DD HH:MM:SS`).
    pub since: String,
    /// Project whose folder it is (found when the lock was taken).
    pub project_id: Option<i64>,
}

impl FolderLock {
    /// User names are unique without regard to case (as the login checks them).
    pub fn held_by(&self, user: &str) -> bool {
        self.user.to_lowercase() == user.trim().to_lowercase()
    }

    /// `since` the way a German reader expects it (`11.12.2026 14:03`).
    pub fn since_shown(&self) -> String {
        chrono::NaiveDateTime::parse_from_str(&self.since, "%Y-%m-%d %H:%M:%S")
            .map(|t| t.format("%d.%m.%Y %H:%M").to_string())
            .unwrap_or_else(|_| self.since.clone())
    }

    /// Why a write is refused, naming the holder.
    pub fn message(&self) -> String {
        format!(
            "Der Projektordner „{}“ ist gesperrt von {} seit {} – Änderungen sind erst möglich, wenn {} die Sperre freigibt (oder ein Administrator sie aufhebt)",
            self.name,
            self.user,
            self.since_shown(),
            self.user
        )
    }
}

/// 423 Locked with the holder's name.
pub fn locked_error(l: &FolderLock) -> anyhow::Error {
    DomainError::Locked(l.message()).into()
}

fn hash(folder: &Path) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(folder_text(folder).as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn folder_text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

const COLUMNS: &str = "ID, Ordner, Benutzer, Benutzer_ID, Seit, Projekt_ID";

fn from_row(fa: &FileAccess, r: &crate::db::Row) -> FolderLock {
    let folder = PathBuf::from(r.text("ordner").unwrap_or_default());
    let since = match r.get("seit") {
        Some(Value::DateTime(d)) => d.format("%Y-%m-%d %H:%M:%S").to_string(),
        Some(v) => v.to_text().map(|s| s.chars().take(19).collect::<String>().replace('T', " ")).unwrap_or_default(),
        None => String::new(),
    };
    FolderLock {
        id: r.int("id").unwrap_or(0),
        name: folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        path: crate::dav::dav_path(fa, &folder),
        folder,
        user: r.text("benutzer").unwrap_or_default(),
        user_id: r.int("benutzer_id"),
        since,
        project_id: r.int("projekt_id"),
    }
}

/// The first lock on one of `folders` (none without the table).
pub async fn find(db: &Db, fa: &FileAccess, folders: &[PathBuf]) -> Result<Option<FolderLock>> {
    if folders.is_empty() || !available(&*db.schema().await) {
        return Ok(None);
    }
    let marks = vec!["?"; folders.len()].join(", ");
    let params: Vec<Value> = folders.iter().map(|f| Value::Text(hash(f))).collect();
    let rows = db.query(&format!("SELECT {COLUMNS} FROM {TABLE} WHERE Ordner_Hash IN ({marks}) ORDER BY ID"), &params).await?;
    // in the order asked (the most specific folder first)
    let locks: Vec<FolderLock> = rows.iter().map(|r| from_row(fa, r)).collect();
    Ok(folders.iter().find_map(|f| locks.iter().find(|l| &l.folder == f).cloned()).or_else(|| locks.into_iter().next()))
}

/// All locks, oldest first (empty without the table).
pub async fn list(db: &Db, fa: &FileAccess) -> Result<Vec<FolderLock>> {
    if !available(&*db.schema().await) {
        return Ok(Vec::new());
    }
    let rows = db.query(&format!("SELECT {COLUMNS} FROM {TABLE} ORDER BY Seit, ID"), &[]).await?;
    Ok(rows.iter().map(|r| from_row(fa, r)).collect())
}

/// Refuses a write into `folders` (the [`keys`] of every path written) by
/// `writer` (None: token or this computer, no user) while someone else holds a
/// lock on one of them.
pub async fn check_write(db: &Db, fa: &FileAccess, folders: &[PathBuf], writer: Option<&str>) -> Result<()> {
    match find(db, fa, folders).await? {
        Some(l) if !writer.is_some_and(|w| l.held_by(w)) => Err(locked_error(&l)),
        _ => Ok(()),
    }
}

/// Refuses removing or moving away `dirs` (canonical) while someone other than
/// `writer` holds a lock on a folder inside one of them (with nested
/// `DavSchreibbar` folders a project folder can lie deeper than the key of the
/// path removed).
pub async fn check_remove(db: &Db, fa: &FileAccess, dirs: &[PathBuf], writer: Option<&str>) -> Result<()> {
    if dirs.is_empty() || !available(&*db.schema().await) {
        return Ok(());
    }
    let held = list(db, fa).await?.into_iter().find(|l| dirs.iter().any(|d| l.folder.starts_with(d)) && !writer.is_some_and(|w| l.held_by(w)));
    match held {
        Some(l) => Err(locked_error(&l)),
        None => Ok(()),
    }
}

/// Refuses a server-side write into the folder of project `id` (ZIP upload,
/// repository, release tag) while someone other than `writer` holds its lock.
pub async fn check_project(db: &Db, fa: &FileAccess, id: i64, writer: Option<&str>) -> Result<()> {
    match of_project(db, fa, id).await? {
        Some(l) if !writer.is_some_and(|w| l.held_by(w)) => Err(locked_error(&l)),
        _ => Ok(()),
    }
}

/// The project whose folder (`projekt.Handbuch`) is `folder` itself; the current
/// working copy before older version rows.
pub async fn project_of(db: &Db, fa: &FileAccess, folder: &Path) -> Result<Option<i64>> {
    let rows = db
        .query("SELECT ID, Handbuch, ID_ID_Version FROM projekt WHERE Handbuch IS NOT NULL AND Handbuch <> '' ORDER BY ID", &[])
        .await?;
    let ph = super::projects::placeholders(db).await?;
    let cand: Vec<(i64, String, bool)> = rows.iter().filter_map(|r| Some((r.int("id")?, r.text("handbuch")?, r.int("id_id_version").is_some()))).collect();
    let (fa, folder) = (fa.clone(), folder.to_path_buf());
    let found = tokio::task::spawn_blocking(move || {
        let mut hits: Vec<(bool, i64)> = cand.into_iter().filter(|(_, h, _)| fa.resolve(h, &ph).is_some_and(|p| p == folder)).map(|(id, _, old)| (old, id)).collect();
        hits.sort();
        hits.first().map(|(_, id)| *id)
    })
    .await?;
    Ok(found)
}

/// Locks `folder` (a [`key`]) for `user`. Returns the lock and whether it is new;
/// a lock the user already holds is kept as it is.
pub async fn acquire(db: &Db, fa: &FileAccess, folder: &Path, user: &str, user_id: Option<i64>) -> Result<(FolderLock, bool)> {
    if !available(&*db.schema().await) {
        return Err(conflict(format!(
            "Sperren von Projektordnern sind nicht verfügbar: die Tabelle {TABLE} fehlt (ElageR-Erweiterung v{MIN_DDL_VERSION} nicht installiert)"
        )));
    }
    if db.readonly {
        return Err(conflict("Datenbank ist schreibgeschützt geöffnet – es lässt sich nichts sperren"));
    }
    let folders = [folder.to_path_buf()];
    if let Some(l) = find(db, fa, &folders).await? {
        return if l.held_by(user) { Ok((l, false)) } else { Err(locked_error(&l)) };
    }
    let project = project_of(db, fa, folder).await.unwrap_or_else(|e| {
        tracing::warn!("Ordnersperre: Projekt zu {} nicht ermittelbar: {e:#}", folder.display());
        None
    });
    let now = crate::db::value::now();
    let name: String = user.trim().chars().take(50).collect();
    let mut tx = db.begin(&name).await?;
    let ins = tx
        .execute(
            &format!("INSERT INTO {TABLE} (AendDatum, Ordner, Ordner_Hash, Benutzer, Benutzer_ID, Seit, Projekt_ID) VALUES (?, ?, ?, ?, ?, ?, ?)"),
            &[
                Value::DateTime(now),
                Value::Text(folder_text(folder)),
                Value::Text(hash(folder)),
                Value::Text(name.clone()),
                user_id.map(Value::Int).unwrap_or(Value::NullOf(crate::db::ColKind::Int)),
                Value::DateTime(now),
                project.map(Value::Int).unwrap_or(Value::NullOf(crate::db::ColKind::Int)),
            ],
        )
        .await;
    match ins {
        Ok(_) => tx.commit().await?,
        Err(e) => {
            drop(tx);
            // taken at the same moment by another request: whoever won holds it
            if let Some(l) = find(db, fa, &folders).await? {
                return if l.held_by(user) { Ok((l, false)) } else { Err(locked_error(&l)) };
            }
            return Err(e);
        }
    }
    let l = find(db, fa, &folders).await?.ok_or_else(|| anyhow::anyhow!("Sperre nach dem Anlegen nicht gefunden"))?;
    tracing::info!("Projektordner {} gesperrt von {}", folder.display(), l.user);
    Ok((l, true))
}

/// Who releases a lock.
#[derive(Debug, Clone)]
pub enum Releaser {
    /// administrator, the token or this computer: any lock
    Admin(String),
    /// a user without the administration right: only their own lock
    User(String),
}

/// Releases the lock on `folder`. Ok(None): there was none. `clean`: also remove
/// the KiCad lock files left in it, so that the next KiCad does not report the
/// folder as open (a release in ElageR after a crashed or forgotten KiCad).
pub async fn release(db: &Db, fa: &FileAccess, folder: &Path, by: &Releaser, clean: bool) -> Result<Option<FolderLock>> {
    if !available(&*db.schema().await) {
        return Ok(None);
    }
    let Some(l) = find(db, fa, &[folder.to_path_buf()]).await? else { return Ok(None) };
    let who = match by {
        Releaser::Admin(n) => n,
        Releaser::User(n) if l.held_by(n) => n,
        Releaser::User(_) => {
            return Err(DomainError::Forbidden(format!(
                "Die Sperre des Projektordners „{}“ hält {} (seit {}) – aufheben kann sie nur {} oder ein Administrator",
                l.name,
                l.user,
                l.since_shown(),
                l.user
            ))
            .into())
        }
    };
    // lock files go while the lock still keeps others out, and no KiCad of the
    // next holder can create one in between ([`guard`])
    let _g = if clean { guard(std::slice::from_ref(&l.folder)).await } else { Vec::new() };
    if clean {
        let (f, fa) = (folder.to_path_buf(), fa.clone());
        let removed = tokio::task::spawn_blocking(move || {
            let mut n = Vec::new();
            for p in lock_files(&fa, &f).unwrap_or_default() {
                match std::fs::remove_file(&p) {
                    Ok(()) => n.push(p),
                    Err(e) => tracing::warn!("KiCad-Sperrdatei {} nicht löschbar: {e}", p.display()),
                }
            }
            n
        })
        .await
        .unwrap_or_default();
        for p in &removed {
            tracing::info!("KiCad-Sperrdatei {} entfernt (Sperre aufgehoben durch {who})", p.display());
        }
    }
    let mut tx = db.begin(who).await?;
    tx.execute(&format!("DELETE FROM {TABLE} WHERE ID = ?"), &[Value::Int(l.id)]).await?;
    tx.commit().await?;
    tracing::info!("Sperre des Projektordners {} (von {}) aufgehoben durch {who}", folder.display(), l.user);
    Ok(Some(l))
}

/// The lock on the folder of project `id` (its `Handbuch`), if any.
pub async fn of_project(db: &Db, fa: &FileAccess, id: i64) -> Result<Option<FolderLock>> {
    if !available(&*db.schema().await) || fa.dav_writable.is_empty() {
        return Ok(None);
    }
    let Some(p) = crate::db::crud::get(db, "projekt", id).await? else { return Ok(None) };
    let Some(raw) = p.text("handbuch").filter(|h| !h.trim().is_empty()) else { return Ok(None) };
    let ph = super::projects::placeholders(db).await?;
    let fa2 = fa.clone();
    let keys = tokio::task::spawn_blocking(move || fa2.resolve(&raw, &ph).map(|real| keys(&fa2, &real)).unwrap_or_default()).await?;
    find(db, fa, &keys).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, FileAccess, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let docs = dir.path().join("docs");
        std::fs::create_dir_all(docs.join("projekte/Netzteil/sub")).unwrap();
        std::fs::create_dir_all(docs.join("projekte/Verstärker")).unwrap();
        let (fa, w) = FileAccess::new(std::slice::from_ref(&docs), &[]).unwrap().with_dav_writable(&[docs.join("projekte")]);
        assert!(w.is_empty(), "{w:?}");
        let root = std::fs::canonicalize(docs.join("projekte")).unwrap();
        (dir, fa, root)
    }

    #[test]
    fn keys_are_the_top_folders_below_dav_writable() {
        let (_d, fa, root) = setup();
        assert_eq!(key(&fa, &root.join("Netzteil/sub/a.kicad_pcb")), Some(root.join("Netzteil")));
        assert_eq!(key(&fa, &root.join("Netzteil")), Some(root.join("Netzteil")));
        assert_eq!(key(&fa, &root), None, "the writable folder itself");
        assert_eq!(key(&fa, root.parent().unwrap()), None, "outside");
    }

    #[test]
    fn kicad_lock_file_names() {
        for n in ["~MCP230-232.kicad_pro.lck", "~MCP230-232.kicad_sch.lck", "~a.kicad_pcb.LCK"] {
            assert!(is_lock_file(n), "{n}");
        }
        for n in ["MCP230-232.kicad_pro", "~.lck", "a.lck", "~a.kicad_pcb", "~a.lck.bak"] {
            assert!(!is_lock_file(n), "{n}");
        }
    }

    #[tokio::test]
    async fn lock_idempotent_refused_released() {
        let (d, fa, root) = setup();
        let db = crate::db::test_db(d.path()).await;
        let f = root.join("Netzteil");
        let id = super::super::projects::create(&db, &super::super::Actor::new("t"), crate::data! {"bezeichnung" => "Netzteil", "handbuch" => f.to_string_lossy().into_owned()})
            .await
            .unwrap();
        let (l, new) = acquire(&db, &fa, &f, "Anna", Some(7)).await.unwrap();
        assert!(new);
        assert_eq!((l.user.as_str(), l.user_id, l.project_id, l.name.as_str()), ("Anna", Some(7), Some(id), "Netzteil"));
        assert_eq!(l.path.as_deref(), Some("/dav/docs/projekte/Netzteil/"));
        assert_eq!(l.since.len(), 19, "{}", l.since);
        // idempotent for the holder (any case)
        let (l2, new) = acquire(&db, &fa, &f, "anna", None).await.unwrap();
        assert!(!new);
        assert_eq!(l2.id, l.id);
        // someone else: 423 with the holder
        let e = acquire(&db, &fa, &f, "Ben", None).await.unwrap_err();
        assert!(matches!(e.downcast_ref::<DomainError>(), Some(DomainError::Locked(m)) if m.contains("Anna")), "{e}");
        // writes: the holder yes, others and the token (no user) no; another folder is free
        let inner = keys(&fa, &f.join("sub/x.txt"));
        check_write(&db, &fa, &inner, Some("ANNA")).await.unwrap();
        assert!(check_write(&db, &fa, &inner, Some("Ben")).await.is_err());
        assert!(check_write(&db, &fa, &inner, None).await.is_err());
        check_write(&db, &fa, &keys(&fa, &root.join("Verstärker/a")), Some("Ben")).await.unwrap();
        // shown at the project
        assert_eq!(of_project(&db, &fa, id).await.unwrap().map(|l| l.id), Some(l.id));
        assert_eq!(list(&db, &fa).await.unwrap().len(), 1);
        // only the holder or an administrator releases it
        let e = release(&db, &fa, &f, &Releaser::User("Ben".into()), true).await.unwrap_err();
        assert!(matches!(e.downcast_ref::<DomainError>(), Some(DomainError::Forbidden(_))), "{e}");
        assert!(release(&db, &fa, &f, &Releaser::User("anna".into()), false).await.unwrap().is_some());
        assert!(release(&db, &fa, &f, &Releaser::User("Anna".into()), false).await.unwrap().is_none(), "already free");
        acquire(&db, &fa, &f, "Ben", None).await.unwrap();
        // a release in ElageR removes the KiCad lock files left behind, nothing else
        for n in ["~Netzteil.kicad_pro.lck", "sub/~Netzteil.kicad_sch.lck", "Netzteil.kicad_pcb"] {
            std::fs::write(f.join(n), b"{}").unwrap();
        }
        assert_eq!(lock_files(&fa, &f).map(|v| v.len()), Some(2));
        assert_eq!(lock_files(&fa, &f.join("sub")), None, "no project folder");
        assert!(release(&db, &fa, &f, &Releaser::Admin("Chef".into()), true).await.unwrap().is_some());
        assert!(list(&db, &fa).await.unwrap().is_empty());
        assert_eq!(lock_files(&fa, &f), Some(Vec::new()));
        assert!(f.join("Netzteil.kicad_pcb").exists());
    }
}
