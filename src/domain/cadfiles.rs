// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! CAD files linked directly to a variant (STEP, SolidCraft, GLB …).
//!
//! EleLa has no field for them, so they live in the ElageR extension table
//! `elager_cad` (extension v2, see `db::ddl`), keyed by the variant's IDGUID.
//! Time stamp, user and audit entries are maintained by the table's triggers.

use super::{conflict, invalid, not_found, Actor};
use crate::db::{Db, RowExt, Value};
use crate::files::{FileAccess, Placeholders};
use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

pub const TABLE: &str = "elager_cad";
const MAX_PATH: usize = 500;
const MAX_NOTE: usize = 255;

fn missing_table() -> anyhow::Error {
    conflict("CAD-Dateien an Varianten brauchen die ElageR-Erweiterung v2 (Tabelle elager_cad): ElageR einmal ohne --readonly starten oder „elager db install“ ausführen")
}

/// One linked file with its state on this server.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CadFile {
    pub id: i64,
    pub path: String,
    /// step, sc, glb, stl, obj, wrl, fcstd, f3d, other
    pub kind: String,
    pub bemerkung: Option<String>,
    pub ts: Option<String>,
    pub username: Option<String>,
    /// the file exists (path translated like all EleLa paths)
    pub exists: bool,
    /// inside the released document folders (`--doc-root`)
    pub allowed: bool,
    /// the 3D viewer can show it (mesh, STEP or SolidCraft design)
    pub viewable: bool,
}

/// File kind by extension.
pub fn kind_of(path: &str) -> &'static str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_ascii_lowercase();
    match name.rsplit_once('.').map(|(_, e)| e).unwrap_or("") {
        "step" | "stp" => "step",
        "sc" => "sc",
        "glb" => "glb",
        "stl" => "stl",
        "obj" => "obj",
        "wrl" | "vrml" => "wrl",
        "fcstd" => "fcstd",
        "f3d" => "f3d",
        _ => "other",
    }
}

/// Normalises a path as entered: trimmed, without surrounding quotes and `file://`.
pub fn normalize(path: &str) -> String {
    let s = path.trim().trim_matches('"').trim();
    s.strip_prefix("file://").unwrap_or(s).to_string()
}

/// State of a file on this server: (exists, allowed, viewable).
pub fn file_state(fa: &FileAccess, ph: &Placeholders, raw: &str) -> (bool, bool, bool) {
    match fa.resolve(raw, ph) {
        Some(c) => {
            let exists = c.is_file();
            let viewable = exists && (kind_of(&c.to_string_lossy()) == "sc" || crate::files::mesh_for(fa, &c).is_some());
            (exists, true, viewable)
        }
        None => (fa.translate(raw, ph).is_some_and(|p| p.is_file()), false, false),
    }
}

/// Same for an already local path (3D models found through footprints).
pub fn local_state(fa: &FileAccess, p: &Path) -> (bool, bool) {
    match std::fs::canonicalize(p) {
        Ok(c) if c.is_file() && fa.allowed(&c) => (true, crate::files::mesh_for(fa, &c).is_some()),
        _ => (false, false),
    }
}

/// The table exists (extension v2 installed).
pub async fn available(db: &Db) -> bool {
    db.schema().await.has_table(TABLE)
}

/// Stored rows (without file checks) per variant GUID.
pub async fn rows_by_guid(db: &Db, guids: &[String]) -> Result<HashMap<String, Vec<crate::db::Row>>> {
    let mut out: HashMap<String, Vec<crate::db::Row>> = HashMap::new();
    if guids.is_empty() || !available(db).await {
        return Ok(out);
    }
    let marks = vec!["?"; guids.len()].join(", ");
    let params: Vec<Value> = guids.iter().map(|g| Value::Text(g.clone())).collect();
    let rows = db
        .query(&format!("SELECT * FROM elager_cad WHERE variante_guid IN ({marks}) ORDER BY path"), &params)
        .await?;
    for r in rows {
        if let Some(g) = r.text("variante_guid") {
            out.entry(g).or_default().push(r);
        }
    }
    Ok(out)
}

/// Turns stored rows into [`CadFile`]s (file system checks; call off the async workers).
pub fn with_state(fa: &FileAccess, ph: &Placeholders, rows: &[crate::db::Row]) -> Vec<CadFile> {
    rows.iter()
        .map(|r| {
            let path = r.text("path").unwrap_or_default();
            let (exists, allowed, viewable) = file_state(fa, ph, &path);
            CadFile {
                id: r.int("id").unwrap_or_default(),
                kind: r.text("kind").unwrap_or_else(|| kind_of(&path).to_string()),
                bemerkung: r.text("bemerkung"),
                ts: r.get("ts").and_then(Value::to_text),
                username: r.text("username"),
                path,
                exists,
                allowed,
                viewable,
            }
        })
        .collect()
}

/// Files of the given variants (by GUID), checked against the file system.
pub async fn files_by_guid(db: &Db, fa: &FileAccess, guids: &[String]) -> Result<HashMap<String, Vec<CadFile>>> {
    let rows = rows_by_guid(db, guids).await?;
    if rows.is_empty() {
        return Ok(HashMap::new());
    }
    let ph = super::projects::placeholders(db).await?;
    let fa = fa.clone();
    Ok(tokio::task::spawn_blocking(move || rows.into_iter().map(|(g, r)| (g, with_state(&fa, &ph, &r))).collect()).await?)
}

/// Links a file to variant `variant_id`. Returns the new row's ID.
pub async fn link(db: &Db, actor: &Actor, variant_id: i64, path: &str, bemerkung: Option<&str>) -> Result<i64> {
    if db.readonly {
        return Err(conflict("Datenbank ist schreibgeschützt geöffnet (--readonly) – CAD-Dateien können nicht zugeordnet werden"));
    }
    if !available(db).await {
        return Err(missing_table());
    }
    let path = normalize(path);
    if path.is_empty() {
        return Err(invalid("Pfad der CAD-Datei fehlt"));
    }
    if path.chars().count() > MAX_PATH {
        return Err(invalid(format!("Pfad ist zu lang (höchstens {MAX_PATH} Zeichen)")));
    }
    let note = bemerkung.map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().take(MAX_NOTE).collect::<String>());
    let mut tx = db.begin(&actor.user).await?;
    let guid = tx
        .query_one("SELECT IDGUID FROM bauteilvariante WHERE ID = ?", &[Value::Int(variant_id)])
        .await?
        .ok_or_else(|| not_found(format!("Variante #{variant_id} nicht gefunden")))?
        .text("idguid")
        .filter(|g| !g.trim().is_empty())
        .ok_or_else(|| conflict(format!("Variante #{variant_id} hat keine IDGUID – CAD-Dateien lassen sich nicht zuordnen")))?;
    let key = [Value::Text(guid.clone()), Value::Text(path.clone())];
    let dup = tx.scalar("SELECT ID FROM elager_cad WHERE variante_guid = ? AND path = ?", &key).await?;
    if dup.as_i64().is_some() {
        return Err(conflict(format!("Die Datei {path} ist dieser Variante bereits zugeordnet")));
    }
    tx.execute(
        "INSERT INTO elager_cad (variante_guid, path, kind, bemerkung) VALUES (?, ?, ?, ?)",
        &[Value::Text(guid), Value::Text(path.clone()), Value::Text(kind_of(&path).into()), note.map(Value::Text).unwrap_or(Value::Null)],
    )
    .await?;
    let id = tx
        .scalar("SELECT ID FROM elager_cad WHERE variante_guid = ? AND path = ?", &key)
        .await?
        .as_i64()
        .ok_or_else(|| anyhow::anyhow!("CAD-Datei wurde nicht gespeichert"))?;
    tx.commit().await?;
    Ok(id)
}

/// Removes a link (the file itself stays).
pub async fn unlink(db: &Db, actor: &Actor, id: i64) -> Result<()> {
    if db.readonly {
        return Err(conflict("Datenbank ist schreibgeschützt geöffnet (--readonly) – CAD-Dateien können nicht entfernt werden"));
    }
    if !available(db).await {
        return Err(missing_table());
    }
    let mut tx = db.begin(&actor.user).await?;
    let n = tx.execute("DELETE FROM elager_cad WHERE ID = ?", &[Value::Int(id)]).await?.rows_affected;
    if n == 0 {
        return Err(not_found(format!("CAD-Zuordnung #{id} nicht gefunden")));
    }
    tx.commit().await?;
    Ok(())
}

/// Inside a variant/part deletion: drops the links of the variants matched by
/// `where_sql` (on `bauteilvariante`).
pub async fn delete_for_variants(tx: &mut crate::db::Tx, where_sql: &str, params: &[Value]) -> Result<()> {
    if tx.schema.has_table(TABLE) {
        tx.execute(
            &format!("DELETE FROM elager_cad WHERE variante_guid IN (SELECT IDGUID FROM bauteilvariante WHERE {where_sql})"),
            params,
        )
        .await?;
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::db::{ConnectOptions, Db};

    const ELELA_SCHEMA: &str = include_str!("../../reference/elela_v4_schema_sqlite.sql");

    /// Fresh EleLa SQLite database in `dir` (no extension installed).
    pub async fn elela_db(dir: &Path) -> (Db, String) {
        let url = format!("sqlite://{}", dir.join("t.sq3").display());
        let db = Db::connect(ConnectOptions { url: url.clone(), readonly: false, create: true }).await.unwrap();
        db.execute_raw(ELELA_SCHEMA).await.unwrap();
        db.reload_schema().await.unwrap();
        (db, url)
    }

    /// Installs extension v1 as it was before this version (triggers + audit, no elager_cad).
    async fn install_v1(db: &Db) {
        let tables = crate::db::ddl::stamped_tables(&*db.schema().await);
        for s in crate::db::ddl::install_statements(db.backend, &tables) {
            if s.contains("elager_cad") {
                continue;
            }
            db.execute_raw(&s.replace("VALUES ('ddl_version', 2,", "VALUES ('ddl_version', 1,")).await.unwrap();
        }
        db.reload_schema().await.unwrap();
        assert_eq!(db.schema().await.elager_ddl_version, Some(1));
        assert!(!db.schema().await.has_table(TABLE));
    }

    async fn part_with_variant(db: &Db) -> (i64, i64) {
        let a = Actor::new("tester");
        let mut tx = db.begin(&a.user).await.unwrap();
        tx.execute("INSERT INTO tree_typ (ID, Bezeichnung) VALUES (1, 'Typ')", &[]).await.unwrap();
        tx.execute("INSERT INTO bauteil (ID, tree_typ_ID, Bezeichnung) VALUES (1, 1, 'Buchse')", &[]).await.unwrap();
        tx.execute("INSERT INTO bauteilvariante (ID, Bauteil_ID, Bezeichnung) VALUES (7, 1, 'ohne Gehäuse')", &[]).await.unwrap();
        tx.commit().await.unwrap();
        (1, 7)
    }

    #[tokio::test]
    async fn upgrade_link_list_delete() {
        let dir = tempfile::tempdir().unwrap();
        let (db, _) = elela_db(dir.path()).await;
        install_v1(&db).await;

        // v1 → v2 creates the table, twice is harmless
        assert_eq!(crate::db::ddl::upgrade(&db).await.unwrap(), Some(1));
        assert_eq!(db.schema().await.elager_ddl_version, Some(2));
        assert!(db.schema().await.has_table(TABLE));
        assert_eq!(crate::db::ddl::upgrade(&db).await.unwrap(), None);
        crate::db::ddl::run(&db, &crate::db::ddl::upgrade_statements(db.backend)).await.unwrap();

        let (part, var) = part_with_variant(&db).await;
        let docs = dir.path().join("docs");
        std::fs::create_dir(&docs).unwrap();
        let step = docs.join("Buchse.step");
        std::fs::write(&step, "ISO-10303-21;").unwrap();
        let wrl = docs.join("Buchse.wrl");
        std::fs::write(&wrl, "#VRML").unwrap();
        let a = Actor::new("tester");
        let id = link(&db, &a, var, &format!(" \"{}\" ", step.display()), Some("Gehäuse")).await.unwrap();
        link(&db, &a, var, &wrl.display().to_string(), None).await.unwrap();
        link(&db, &a, var, "/nirgends/fehlt.sc", None).await.unwrap();
        let e = link(&db, &a, var, &step.display().to_string(), None).await.unwrap_err();
        assert!(e.to_string().contains("bereits zugeordnet"), "{e}");
        assert!(link(&db, &a, var, "  ", None).await.is_err());
        assert!(link(&db, &a, 999, "/x.step", None).await.unwrap_err().to_string().contains("nicht gefunden"));

        // triggers stamped time and user, and wrote the audit
        let r = db.query_one("SELECT * FROM elager_cad WHERE ID = ?", &[Value::Int(id)]).await.unwrap().unwrap();
        assert_eq!(r.text("username").as_deref(), Some("tester"));
        assert!(r.get("ts").and_then(Value::to_text).is_some());
        assert_eq!(r.text("kind").as_deref(), Some("step"));
        let n = db.scalar("SELECT COUNT(*) FROM elager_audit WHERE tabelle = 'elager_cad' AND op = 'I' AND username = 'tester'", &[]).await.unwrap();
        assert_eq!(n.as_i64(), Some(3));

        // listing in the CAD data of the part
        let fa = FileAccess::new(std::slice::from_ref(&docs), &[]).unwrap();
        let cad = crate::domain::ecad::part_cad(&db, &fa, part, false).await.unwrap();
        let files = &cad.variants[0].files;
        assert!(cad.files_available);
        assert_eq!(files.len(), 3);
        let by = |k: &str| files.iter().find(|f| f.kind == k).unwrap().clone();
        let (s, w, m) = (by("step"), by("wrl"), by("sc"));
        assert!(s.exists && s.allowed && s.viewable);
        assert_eq!(s.bemerkung.as_deref(), Some("Gehäuse"));
        assert!(w.exists && w.allowed && !w.viewable, "VRML without mesh next to it");
        assert!(!m.exists && !m.allowed && !m.viewable);

        // unlink
        unlink(&db, &a, m.id).await.unwrap();
        assert!(unlink(&db, &a, m.id).await.is_err());
        let n = db.scalar("SELECT COUNT(*) FROM elager_audit WHERE tabelle = 'elager_cad' AND op = 'D'", &[]).await.unwrap();
        assert_eq!(n.as_i64(), Some(1));

        // deleting the variant removes its links
        crate::domain::parts::delete_variant(&db, &a, var).await.unwrap();
        let n = db.scalar("SELECT COUNT(*) FROM elager_cad", &[]).await.unwrap();
        assert_eq!(n.as_i64(), Some(0));
    }

    #[tokio::test]
    async fn part_delete_removes_links() {
        let dir = tempfile::tempdir().unwrap();
        let (db, _) = elela_db(dir.path()).await;
        crate::db::ddl::install(&db).await.unwrap();
        assert_eq!(db.schema().await.elager_ddl_version, Some(crate::db::ddl::DDL_VERSION));
        let (part, var) = part_with_variant(&db).await;
        let a = Actor::new("tester");
        link(&db, &a, var, "/x/a.step", None).await.unwrap();
        crate::domain::parts::delete_part(&db, &a, part).await.unwrap();
        assert_eq!(db.scalar("SELECT COUNT(*) FROM elager_cad", &[]).await.unwrap().as_i64(), Some(0));
    }

    #[tokio::test]
    async fn readonly_and_missing_table() {
        let dir = tempfile::tempdir().unwrap();
        let (db, url) = elela_db(dir.path()).await;
        install_v1(&db).await;
        let (part, var) = part_with_variant(&db).await;
        let a = Actor::new("tester");
        // v1 without upgrade: no files, writes refused with a German hint
        let e = link(&db, &a, var, "/x/a.step", None).await.unwrap_err();
        assert!(e.to_string().contains("elager_cad"), "{e}");
        let cad = crate::domain::ecad::part_cad(&db, &FileAccess::default(), part, false).await.unwrap();
        assert!(!cad.files_available && cad.variants[0].files.is_empty());
        drop(db);

        // read-only: no DDL, no writes
        let ro = Db::connect(ConnectOptions { url, readonly: true, create: false }).await.unwrap();
        assert_eq!(crate::db::ddl::upgrade(&ro).await.unwrap(), None);
        assert!(!ro.schema().await.has_table(TABLE));
        let e = link(&ro, &a, var, "/x/a.step", None).await.unwrap_err();
        assert!(e.to_string().contains("schreibgeschützt"), "{e}");
        assert!(unlink(&ro, &a, 1).await.unwrap_err().to_string().contains("schreibgeschützt"));
    }

    #[test]
    fn kinds_and_normalising() {
        assert_eq!(kind_of("/a/B.STEP"), "step");
        assert_eq!(kind_of("C:\\x\\y.stp"), "step");
        assert_eq!(kind_of("g.sc"), "sc");
        assert_eq!(kind_of("g.FCStd"), "fcstd");
        assert_eq!(kind_of("a.dir/noext"), "other");
        assert_eq!(normalize("  \"file:///a/b.step\" "), "/a/b.step");
    }

    #[test]
    fn ddl_for_all_dialects() {
        use crate::db::Backend;
        for b in [Backend::Sqlite, Backend::Postgres, Backend::MySql] {
            let s = crate::db::ddl::upgrade_statements(b).join(";\n");
            assert!(s.contains("CREATE TABLE IF NOT EXISTS elager_cad"), "{b:?}");
            assert!(s.contains("variante_guid VARCHAR(38) NOT NULL"), "{b:?}");
            assert!(s.contains("'ddl_version', 2"), "{b:?}");
            assert!(s.contains("INSERT INTO elager_audit"), "{b:?}");
            let all = crate::db::ddl::install_statements(b, &["bauteil".to_string()]).join(";\n");
            assert!(all.contains("elager_cad"), "{b:?}");
            let un = crate::db::ddl::uninstall_statements(b, &["bauteil".to_string()], true).join(";\n");
            assert!(un.contains("elager_cad") && !un.contains("DROP TABLE IF EXISTS elager_cad"), "{b:?}");
        }
    }
}
