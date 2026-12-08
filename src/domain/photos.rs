// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Pictures (EleLa table `foto`): store, assign as main picture, delete.
//!
//! `foto` is polymorphic: `Tabelle` names the owner kind (EleLa's short names,
//! e.g. `bvari` for a variant), `ID_ID` the owner row. The main picture of a
//! row is its `Foto_ID`. Projects are special in EleLa: further pictures point
//! to the main picture (`ID_ID` = projekt.Foto_ID), not to the project.

use super::{invalid, not_found, Actor};
use anyhow::Result;
use crate::db::{crud, Db, RowExt, Value};

/// Largest picture accepted (bytes).
pub const MAX_BYTES: usize = 10 * 1024 * 1024;

/// What a picture can belong to: API name, table, `foto.Tabelle`, German label.
pub const KINDS: &[(&str, &str, &str, &str)] = &[
    ("part", "bauteil", "bauteil", "Bauteil"),
    ("variant", "bauteilvariante", "bvari", "Variante"),
    ("package", "gehause", "gehause", "Gehäuse"),
    ("box", "kiste", "kiste", "Kiste"),
    ("address", "adr", "adr", "Adresse"),
    ("project", "projekt", "projekt", "Projekt"),
    ("category", "tree_typ", "tree_Typ", "Kategorie"),
];

/// Tables whose `Foto_ID` may point at a picture (cleared when it is deleted).
const FOTO_ID_TABLES: &[&str] = &["bauteil", "bauteilvariante", "gehause", "kiste", "adr", "projekt", "tree_typ", "kosten", "projektpos", "projekteinzel"];

pub fn kind(name: &str) -> Result<(&'static str, &'static str, &'static str)> {
    KINDS
        .iter()
        .find(|k| k.0 == name)
        .map(|k| (k.1, k.2, k.3))
        .ok_or_else(|| invalid(format!("Unbekannte Art '{name}' (erlaubt: {})", KINDS.iter().map(|k| k.0).collect::<Vec<_>>().join(", "))))
}

/// EleLa's `BildTyp` from the file content. Only formats EleLa can show.
pub fn sniff(b: &[u8]) -> Result<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Ok("JPG")
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok("PNG")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Ok("GIF")
    } else if b.starts_with(b"BM") && b.len() > 26 {
        Ok("BMP")
    } else {
        Err(invalid("Kein Bild im Format JPG, PNG, GIF oder BMP (andere Formate kann EleLa nicht anzeigen)"))
    }
}

/// A new picture.
#[derive(Default)]
pub struct NewPhoto {
    pub bytes: Vec<u8>,
    /// Caption (`Bezeichnung`).
    pub name: Option<String>,
    /// Original file name (`BildDatei`).
    pub file: Option<String>,
    /// Make it the main picture; `None` = only if the row has none yet.
    pub main: Option<bool>,
}

/// Stores a picture for row `id` of `kind`. Returns the picture id.
pub async fn add(db: &Db, actor: &Actor, kind_name: &str, id: i64, p: NewPhoto) -> Result<i64> {
    let (table, tabelle, label) = kind(kind_name)?;
    if p.bytes.is_empty() {
        return Err(invalid("Das Bild ist leer"));
    }
    if p.bytes.len() > MAX_BYTES {
        return Err(invalid(format!("Bild ist zu groß ({} KiB, max. {} MiB)", p.bytes.len() / 1024, MAX_BYTES >> 20)));
    }
    let typ = sniff(&p.bytes)?;
    let mut tx = db.begin(&actor.user).await?;
    let row = crud::lock_row(&mut tx, table, id)
        .await?
        .ok_or_else(|| not_found(format!("{label} #{id} nicht gefunden")))?;
    let current = row.int("foto_id").filter(|f| *f > 0);
    let main = p.main.unwrap_or(current.is_none()) || current.is_none();
    // Projects: further pictures hang on the main picture (EleLa convention).
    let owner = match (table, current, main) {
        ("projekt", Some(f), false) => f,
        _ => id,
    };
    let mut d = crate::data! {
        "id_id" => owner,
        "tabelle" => tabelle,
        "bildtyp" => typ,
        "bild" => Value::Blob(p.bytes),
    };
    for (col, v) in [("bezeichnung", p.name), ("bilddatei", p.file)] {
        if let Some(s) = v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            d.insert(col.into(), Value::Text(s));
        }
    }
    if let Some(col) = d.iter().find_map(|(k, v)| super::misc::too_long(&tx.schema, "foto", k, v)) {
        return Err(invalid(format!("Feld {}: höchstens {} Zeichen", col.0, col.1)));
    }
    let fid = crud::insert(&mut tx, "foto", &d).await?;
    if main {
        crud::update(&mut tx, table, id, &crate::data! {"foto_id" => fid}).await?;
    }
    tx.commit().await?;
    Ok(fid)
}

/// Sets (or with `None` clears) the main picture of row `id` of `kind`.
pub async fn assign(db: &Db, actor: &Actor, kind_name: &str, id: i64, photo: Option<i64>) -> Result<()> {
    let (table, _, label) = kind(kind_name)?;
    let mut tx = db.begin(&actor.user).await?;
    if crud::lock_row(&mut tx, table, id).await?.is_none() {
        return Err(not_found(format!("{label} #{id} nicht gefunden")));
    }
    let v = match photo {
        Some(f) => {
            if crud::get_tx(&mut tx, "foto", f).await?.is_none() {
                return Err(not_found(format!("Bild #{f} nicht gefunden")));
            }
            Value::Int(f)
        }
        None => tx.schema.coerce(table, "foto_id", Value::Null),
    };
    crud::update(&mut tx, table, id, &crate::data! {"foto_id" => v}).await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes a picture and clears every `Foto_ID` pointing at it.
pub async fn delete(db: &Db, actor: &Actor, photo: i64) -> Result<()> {
    let mut tx = db.begin(&actor.user).await?;
    if crud::lock_row(&mut tx, "foto", photo).await?.is_none() {
        return Err(not_found(format!("Bild #{photo} nicht gefunden")));
    }
    for t in FOTO_ID_TABLES {
        if tx.schema.has_col(t, "foto_id") {
            let null = tx.schema.coerce(t, "foto_id", Value::Null);
            tx.execute(&format!("UPDATE {t} SET Foto_ID = ? WHERE Foto_ID = ?"), &[null, Value::Int(photo)]).await?;
        }
    }
    crud::delete(&mut tx, "foto", photo).await?;
    tx.commit().await?;
    Ok(())
}

/// Pictures of a row (main picture first), without the image data.
pub async fn list(db: &Db, kind_name: &str, id: i64) -> Result<Vec<crate::db::Row>> {
    let (table, tabelle, label) = kind(kind_name)?;
    let row = crud::get(db, table, id)
        .await?
        .ok_or_else(|| not_found(format!("{label} #{id} nicht gefunden")))?;
    let main = row.int("foto_id").filter(|f| *f > 0).unwrap_or(-1);
    // Projects: further pictures hang on the main picture.
    let owner = if table == "projekt" { main } else { id };
    let mut rows = db
        .query(
            "SELECT ID, Bezeichnung, BildTyp, BildDatei FROM foto \
             WHERE ID = ? OR (ID_ID = ? AND LOWER(Tabelle) = ?) ORDER BY ID",
            &[Value::Int(main), Value::Int(owner), Value::Text(tabelle.to_lowercase())],
        )
        .await?;
    rows.sort_by_key(|r| r.int("id") != Some(main));
    for r in &mut rows {
        let is_main = r.int("id") == Some(main);
        r.insert("main".into(), Value::Bool(is_main));
    }
    Ok(rows)
}

/// Image from the clipboard of the server's desktop session as PNG (or the
/// format the clipboard offers). Errors in German if there is none.
pub async fn from_clipboard() -> Result<Vec<u8>> {
    use tokio::process::Command;
    let mut tries: Vec<(&str, Vec<&str>)> = Vec::new();
    if cfg!(windows) {
        tries.push((
            "powershell",
            vec![
                "-NoProfile",
                "-STA",
                "-Command",
                "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
                 $i=[Windows.Forms.Clipboard]::GetImage(); if($i -eq $null){exit 3}; \
                 $m=New-Object IO.MemoryStream; $i.Save($m,[Drawing.Imaging.ImageFormat]::Png); \
                 $o=[Console]::OpenStandardOutput(); $o.Write($m.ToArray(),0,$m.Length); $o.Flush()",
            ],
        ));
    } else {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            tries.push(("wl-paste", vec!["--no-newline", "--type", "image/png"]));
        }
        if std::env::var_os("DISPLAY").is_some() {
            tries.push(("xclip", vec!["-selection", "clipboard", "-target", "image/png", "-out"]));
        }
        if cfg!(target_os = "macos") {
            tries.push(("pngpaste", vec!["-"]));
        }
    }
    if tries.is_empty() {
        return Err(invalid(
            "Keine Zwischenablage erreichbar: der Server läuft ohne grafische Sitzung. Bild stattdessen im Browser mit Strg+V einfügen oder als Datei angeben",
        ));
    }
    let mut last = String::new();
    for (cmd, args) in tries {
        let out = Command::new(cmd).args(&args).stdin(std::process::Stdio::null()).kill_on_drop(true).output();
        match tokio::time::timeout(std::time::Duration::from_secs(5), out).await {
            Ok(Ok(o)) if o.status.success() && !o.stdout.is_empty() => {
                if o.stdout.len() > MAX_BYTES {
                    return Err(invalid(format!("Bild in der Zwischenablage ist zu groß (max. {} MiB)", MAX_BYTES >> 20)));
                }
                return Ok(o.stdout);
            }
            Ok(Ok(_)) => last = "Die Zwischenablage enthält kein Bild".into(),
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => last = format!("{cmd} ist nicht installiert"),
            Ok(Err(e)) => last = format!("{cmd}: {e}"),
            Err(_) => last = format!("{cmd} antwortet nicht"),
        }
    }
    Err(invalid(last))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\x0f\x00\x00\x01\x01\x00\x05\x18\xd8N\0\0\0\0IEND\xaeB`\x82";

    #[tokio::test]
    async fn add_assign_delete() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::test_db(dir.path()).await;
        let actor = Actor::new("tester");
        let tt = super::super::misc::generic_save(&db, &actor, "tree_typ", None, crate::data! {"bezeichnung" => "Fotos"}).await.unwrap();
        let part = super::super::parts::create_part(&db, &actor, crate::data! {"bezeichnung" => "Foto-Test", "tree_typ_id" => tt})
            .await
            .unwrap();
        // first picture becomes the main picture
        let f1 = add(&db, &actor, "part", part, NewPhoto { bytes: PNG.to_vec(), name: Some("vorne".into()), ..Default::default() }).await.unwrap();
        let row = crud::get(&db, "bauteil", part).await.unwrap().unwrap();
        assert_eq!(row.int("foto_id"), Some(f1));
        // a second one does not replace it unless asked
        let f2 = add(&db, &actor, "part", part, NewPhoto { bytes: PNG.to_vec(), ..Default::default() }).await.unwrap();
        assert_eq!(crud::get(&db, "bauteil", part).await.unwrap().unwrap().int("foto_id"), Some(f1));
        let l = list(&db, "part", part).await.unwrap();
        assert_eq!(l.iter().map(|r| r.int("id").unwrap()).collect::<Vec<_>>(), vec![f1, f2]);
        assert_eq!(super::super::misc::photo(&db, f2).await.unwrap().unwrap().1, "image/png");
        // assign, refuse unknown, delete clears the reference
        assign(&db, &actor, "part", part, Some(f2)).await.unwrap();
        assert!(assign(&db, &actor, "part", part, Some(999_999)).await.is_err());
        delete(&db, &actor, f2).await.unwrap();
        assert_eq!(crud::get(&db, "bauteil", part).await.unwrap().unwrap().int("foto_id"), None);
        // not a picture, unknown kind, unknown row
        assert!(add(&db, &actor, "part", part, NewPhoto { bytes: b"<svg/>".to_vec(), ..Default::default() }).await.is_err());
        assert!(add(&db, &actor, "kunde", part, NewPhoto { bytes: PNG.to_vec(), ..Default::default() }).await.is_err());
        assert!(add(&db, &actor, "package", 999_999, NewPhoto { bytes: PNG.to_vec(), ..Default::default() }).await.is_err());
    }
}
