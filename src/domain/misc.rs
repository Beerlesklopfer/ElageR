// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Overview, lookup lists (boxes, packages, addresses, knowledge base),
//! photos and the audit trail.

use super::{invalid, not_found, Actor};
use crate::db::crud::{self, Data};
use crate::db::{Db, Row, RowExt, Value};
use anyhow::Result;
use serde::Serialize;

/// Tables that may be edited through the generic endpoints, with the column
/// that must not be empty.
pub const GENERIC_TABLES: &[(&str, &str)] = &[
    ("kiste", "bezeichnung"),
    ("gehause", "bezeichnung"),
    ("adr", "bezeichnung"),
    ("wissen", "bezeichnung"),
    ("tree_typ", "bezeichnung"),
    ("bauteilverwandt", "bezeichnung"),
    ("projektdoku", "bezeichnung"),
];

/// Columns of `adr` never handed out to the AI interface or the generic GET and
/// never written through ElageR (plain-text logins and bank details in EleLa).
pub const SECRET_COLUMNS: &[&str] = &["passwort", "wlanpasswort", "login", "bank", "blz", "konto", "swift", "iban"];

pub fn strip_secrets(mut r: Row) -> Row {
    for c in SECRET_COLUMNS {
        r.shift_remove(*c);
    }
    r
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub bauteile: i64,
    pub varianten: i64,
    pub lagerplaetze: i64,
    pub stueck_gesamt: f64,
    pub lagerwert: f64,
    pub unter_mindestmenge: i64,
    pub bestellungen_offen: i64,
    pub projekte: i64,
    pub kisten: i64,
    pub letzte_bewegungen: Vec<Row>,
}

pub async fn overview(db: &Db) -> Result<Overview> {
    let n = |sql: &'static str| async move { db.scalar(sql, &[]).await.map(|v| v.as_f64().unwrap_or(0.0)) };
    Ok(Overview {
        bauteile: n("SELECT COUNT(*) FROM bauteil").await? as i64,
        varianten: n("SELECT COUNT(*) FROM bauteilvariante").await? as i64,
        lagerplaetze: n("SELECT COUNT(*) FROM bauteilkiste").await? as i64,
        stueck_gesamt: n("SELECT COALESCE(SUM(Menge), 0) FROM bauteilkiste").await?,
        // Same formula as EleLa's statistics parameter (param ParNr 20).
        lagerwert: n("SELECT COALESCE(SUM(v.EPreis * k.Menge), 0) FROM bauteilkiste k JOIN bauteilvariante v ON v.ID = k.BauteilVariante_ID").await?,
        unter_mindestmenge: n("SELECT COUNT(*) FROM bauteilkiste WHERE MengeMin > 0 AND MengeMin >= COALESCE(Menge, 0)").await? as i64,
        bestellungen_offen: n("SELECT COUNT(*) FROM bestellen WHERE Status IN (0,1,2,5) AND (Archiv = 0 OR Archiv IS NULL)").await? as i64,
        projekte: n("SELECT COUNT(*) FROM projekt").await? as i64,
        kisten: n("SELECT COUNT(*) FROM kiste").await? as i64,
        letzte_bewegungen: super::stock::recent_movements(db, 10).await?,
    })
}

pub async fn boxes(db: &Db) -> Result<Vec<Row>> {
    db.query(
        "SELECT x.ID, x.ID_ID, x.Bezeichnung, x.Nummer, x.Lagerort, x.Groesse, x.Barcode, x.Status, x.Foto_ID, x.PosX, x.PosY, x.Info, \
         (SELECT COUNT(*) FROM bauteilkiste k WHERE k.Kiste_ID = x.ID) AS eintraege, \
         (SELECT COALESCE(SUM(k.Menge), 0) FROM bauteilkiste k WHERE k.Kiste_ID = x.ID) AS menge \
         FROM kiste x ORDER BY x.Bezeichnung",
        &[],
    )
    .await
}

/// Contents of one box (or of entries without a box when `id` is None).
pub async fn box_contents(db: &Db, id: Option<i64>) -> Result<Vec<Row>> {
    let (cond, params) = match id {
        Some(i) => ("k.Kiste_ID = ?", vec![Value::Int(i)]),
        None => ("k.Kiste_ID IS NULL", vec![]),
    };
    db.query(
        &format!(
            "SELECT k.*, b.Bezeichnung AS bauteil, v.Bezeichnung AS variante, g.Bezeichnung AS gehause, v.ArtikelNr AS artikelnr, \
             b.Foto_ID AS bauteil_foto_id, v.Foto_ID AS variante_foto_id, g.Foto_ID AS gehause_foto_id \
             FROM bauteilkiste k \
             LEFT JOIN bauteil b ON b.ID = k.Bauteil_ID \
             LEFT JOIN bauteilvariante v ON v.ID = k.BauteilVariante_ID \
             LEFT JOIN gehause g ON g.ID = v.Gehause_ID \
             WHERE {cond} ORDER BY k.Lagernr, k.LagerPosY, k.LagerPosX, b.Bezeichnung"
        ),
        &params,
    )
    .await
}

pub async fn packages(db: &Db, q: Option<&str>) -> Result<Vec<Row>> {
    let mut sql = "SELECT g.ID, g.Bezeichnung, g.Typ, g.Normbez, g.Herstellerbez, g.Pins, g.Raster, g.SMD, g.Foto_ID, g.Status, \
                   (SELECT COUNT(*) FROM bauteilvariante v WHERE v.Gehause_ID = g.ID) AS varianten FROM gehause g"
        .to_string();
    let mut p = vec![];
    if let Some(q) = q.filter(|q| !q.trim().is_empty()) {
        sql.push_str(" WHERE LOWER(g.Bezeichnung) LIKE ? OR LOWER(g.Typ) LIKE ? OR LOWER(g.Normbez) LIKE ?");
        p = vec![super::like(q), super::like(q), super::like(q)];
    }
    sql.push_str(" ORDER BY g.Bezeichnung");
    db.query(&sql, &p).await
}

pub async fn addresses(db: &Db, q: Option<&str>, role: Option<&str>) -> Result<Vec<Row>> {
    let mut wh = Vec::new();
    let mut p = vec![];
    if let Some(q) = q.filter(|q| !q.trim().is_empty()) {
        wh.push("(LOWER(a.Bezeichnung) LIKE ? OR LOWER(a.Firma) LIKE ? OR LOWER(a.Ort) LIKE ?)".to_string());
        p = vec![super::like(q), super::like(q), super::like(q)];
    }
    match role {
        Some("lieferant") => wh.push("a.Lieferant <> 0".into()),
        Some("hersteller") => wh.push("a.Hersteller <> 0".into()),
        Some("kunde") => wh.push("a.Kunde <> 0".into()),
        _ => {}
    }
    let w = if wh.is_empty() { String::new() } else { format!("WHERE {}", wh.join(" AND ")) };
    db.query(
        &format!(
            "SELECT a.ID, a.ID_ID, a.Bezeichnung, a.Firma, a.Strasse, a.PLZ, a.Ort, a.Land, a.Name, a.Telefon, a.EMail, \
             a.Internet, a.KundNr, a.Lieferant, a.Hersteller, a.Kunde, a.Gesperrt, a.Rabatt, a.Bewertung, a.Foto_ID, a.Status \
             FROM adr a {w} ORDER BY a.Bezeichnung"
        ),
        &p,
    )
    .await
}

pub async fn knowledge(db: &Db, q: Option<&str>) -> Result<Vec<Row>> {
    let mut sql = "SELECT ID, Bezeichnung, Thema, Beschreibung, Status, Handbuch, AendDatum FROM wissen".to_string();
    let mut p = vec![];
    if let Some(q) = q.filter(|q| !q.trim().is_empty()) {
        sql.push_str(" WHERE LOWER(Bezeichnung) LIKE ? OR LOWER(Thema) LIKE ? OR LOWER(Beschreibung) LIKE ?");
        p = vec![super::like(q), super::like(q), super::like(q)];
    }
    sql.push_str(" ORDER BY Thema, Bezeichnung");
    db.query(&sql, &p).await
}

fn check_generic(table: &str) -> Result<&'static str> {
    GENERIC_TABLES
        .iter()
        .find(|(t, _)| *t == table)
        .map(|(_, c)| *c)
        .ok_or_else(|| invalid(format!("Tabelle {table} ist hier nicht bearbeitbar")))
}

pub async fn generic_get(db: &Db, table: &str, id: i64) -> Result<Row> {
    check_generic(table)?;
    let r = crud::get(db, table, id)
        .await?
        .ok_or_else(|| not_found(format!("{table} #{id} nicht gefunden")))?;
    Ok(if table == "adr" { strip_secrets(r) } else { r })
}

pub async fn generic_save(db: &Db, actor: &Actor, table: &str, id: Option<i64>, mut data: Data) -> Result<i64> {
    let required = check_generic(table)?;
    if table == "adr" {
        // Logins and bank details stay EleLa's business: never set or cleared from here.
        data.retain(|k, _| !SECRET_COLUMNS.contains(&k.as_str()));
    }
    let mut tx = db.begin(&actor.user).await?;
    if let Some(v) = data.get(required) {
        let s = v.to_text().unwrap_or_default();
        if s.trim().is_empty() {
            return Err(invalid("Bezeichnung darf nicht leer sein"));
        }
        // EleLa has unique indexes on Bezeichnung for these tables (adr/tree_typ per parent).
        if matches!(table, "kiste" | "gehause" | "bauteilverwandt") {
            let dup = tx
                .scalar(
                    &format!("SELECT ID FROM {table} WHERE LOWER(Bezeichnung) = LOWER(?) AND ID <> ?"),
                    &[Value::Text(s.clone()), Value::Int(id.unwrap_or(-1))],
                )
                .await?;
            if let Some(d) = dup.as_i64() {
                return Err(super::conflict(format!("'{s}' existiert bereits (#{d})")));
            }
        }
        // adr: unique per parent address (ID_ID); a clear message beats the index error.
        if table == "adr" {
            let parent = match (data.get("id_id"), id) {
                (Some(p), _) => p.as_i64(),
                (None, Some(i)) => tx.scalar("SELECT ID_ID FROM adr WHERE ID = ?", &[Value::Int(i)]).await?.as_i64(),
                (None, None) => None,
            };
            let dup = tx
                .scalar(
                    "SELECT ID FROM adr WHERE LOWER(Bezeichnung) = LOWER(?) AND ID <> ? AND COALESCE(ID_ID, 0) = ?",
                    &[Value::Text(s.clone()), Value::Int(id.unwrap_or(-1)), Value::Int(parent.unwrap_or(0))],
                )
                .await?;
            if let Some(d) = dup.as_i64() {
                return Err(super::conflict(format!("Adresse '{s}' existiert bereits (#{d})")));
            }
        }
    } else if id.is_none() {
        return Err(invalid("Bezeichnung fehlt"));
    }
    let id = match id {
        Some(id) => {
            crud::update(&mut tx, table, id, &data).await?;
            id
        }
        None => crud::insert(&mut tx, table, &data).await?,
    };
    tx.commit().await?;
    Ok(id)
}

pub async fn generic_delete(db: &Db, actor: &Actor, table: &str, id: i64) -> Result<()> {
    check_generic(table)?;
    // Refuse deletes that would orphan references (EleLa may have FKs, we always check).
    let refs: &[(&str, &str)] = match table {
        "kiste" => &[("bauteilkiste", "Kiste_ID")],
        "gehause" => &[("bauteilvariante", "Gehause_ID")],
        "adr" => &[("bauteiladr", "Adr_ID"), ("bauteilvariante", "Adr_ID"), ("bestellen", "Lief1_Adr_ID"), ("projekt", "Adr_ID")],
        "tree_typ" => &[("bauteil", "tree_typ_ID"), ("tree_typ", "ID_ID")],
        "bauteilverwandt" => &[("bauteilvariante", "BauteilVerwandt_ID")],
        _ => &[],
    };
    let mut tx = db.begin(&actor.user).await?;
    for (t, c) in refs {
        let n = tx
            .scalar(&format!("SELECT COUNT(*) AS n FROM {t} WHERE {c} = ?"), &[Value::Int(id)])
            .await?
            .as_i64()
            .unwrap_or(0);
        if n > 0 {
            return Err(super::conflict(format!("Wird noch verwendet: {n} {} ({t})", ref_label(t, c))));
        }
    }
    // Project documents carry EleLa's "Geloescht" flag: mark instead of removing.
    let n = if table == "projektdoku" {
        let mut d = crud::Data::new();
        d.insert("geloescht".into(), Value::Int(1));
        crud::update(&mut tx, table, id, &d).await?
    } else {
        crud::delete(&mut tx, table, id).await?
    };
    if n == 0 {
        return Err(not_found(format!("{table} #{id} nicht gefunden")));
    }
    tx.commit().await?;
    Ok(())
}

/// German name of a referencing table for the "still in use" message.
fn ref_label(table: &str, col: &str) -> &'static str {
    match (table, col) {
        ("bauteilkiste", _) => "Lagerplätze",
        ("bauteiladr", _) => "Lieferantenangebote",
        ("bauteilvariante", "Adr_ID") => "Varianten (als Hersteller)",
        ("bauteilvariante", _) => "Varianten",
        ("bestellen", _) => "Bestellungen",
        ("projekt", _) => "Projekte (als Kunde)",
        ("bauteil", _) => "Bauteile",
        ("tree_typ", _) => "Unterkategorien",
        _ => "Einträge",
    }
}

/// Photo bytes and MIME type.
pub async fn photo(db: &Db, id: i64) -> Result<Option<(Vec<u8>, String)>> {
    let r = db
        .query_one("SELECT Bild, BildTyp FROM foto WHERE ID = ?", &[Value::Int(id)])
        .await?;
    Ok(r.and_then(|r| {
        let mime = match r.text("bildtyp").unwrap_or_default().to_uppercase().as_str() {
            "PNG" => "image/png",
            "GIF" => "image/gif",
            "BMP" => "image/bmp",
            "SVG" => "image/svg+xml",
            "WEBP" => "image/webp",
            _ => "image/jpeg",
        }
        .to_string();
        match r.get("bild") {
            Some(Value::Blob(b)) if !b.is_empty() => Some((b.clone(), mime)),
            _ => None,
        }
    }))
}

/// Latest changes from the ElageR audit trail (if installed).
pub async fn audit(db: &Db, table: Option<&str>, row_id: Option<i64>, limit: i64) -> Result<Vec<Row>> {
    if !db.schema().await.has_table("elager_audit") {
        return Ok(vec![]);
    }
    let mut wh = Vec::new();
    let mut p = Vec::new();
    if let Some(t) = table {
        wh.push("tabelle = ?");
        p.push(Value::Text(t.to_lowercase()));
    }
    if let Some(r) = row_id {
        wh.push("row_id = ?");
        p.push(Value::Int(r));
    }
    let w = if wh.is_empty() { String::new() } else { format!("WHERE {}", wh.join(" AND ")) };
    db.query(
        &format!("SELECT * FROM elager_audit {w} ORDER BY ts DESC LIMIT {}", limit.clamp(1, 5000)),
        &p,
    )
    .await
}

#[cfg(test)]
mod adr_tests {
    use super::*;
    use crate::data;

    async fn setup() -> (tempfile::TempDir, Db, Actor) {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::test_db(dir.path()).await;
        (dir, db, Actor::new("tester"))
    }

    #[tokio::test]
    async fn create_update_delete_address() {
        let (_dir, db, actor) = setup().await;
        let id = generic_save(&db, &actor, "adr", None, data! {"bezeichnung" => "Reichelt", "ort" => "Sande", "lieferant" => 1})
            .await
            .unwrap();
        let r = generic_get(&db, "adr", id).await.unwrap();
        assert_eq!(r.text("bezeichnung").as_deref(), Some("Reichelt"));
        assert!(r.text("idguid").is_some_and(|g| g.starts_with('{')), "IDGUID set");
        assert!(addresses(&db, None, Some("lieferant")).await.unwrap().iter().any(|a| a.int("id") == Some(id)));
        assert!(addresses(&db, None, Some("hersteller")).await.unwrap().is_empty());

        generic_save(&db, &actor, "adr", Some(id), data! {"telefon" => "04422 955-333", "hersteller" => 1}).await.unwrap();
        let r = generic_get(&db, "adr", id).await.unwrap();
        assert_eq!(r.text("telefon").as_deref(), Some("04422 955-333"));
        assert_eq!(r.text("ort").as_deref(), Some("Sande"), "untouched field kept");
        assert_eq!(r.int("lieferant"), Some(1));

        // Empty name and duplicates are refused.
        assert!(generic_save(&db, &actor, "adr", Some(id), data! {"bezeichnung" => " "}).await.is_err());
        let e = generic_save(&db, &actor, "adr", None, data! {"bezeichnung" => "reichelt"}).await.unwrap_err();
        assert!(e.to_string().contains("existiert bereits"), "{e}");

        generic_delete(&db, &actor, "adr", id).await.unwrap();
        assert!(generic_get(&db, "adr", id).await.is_err());
        let audit = audit(&db, Some("adr"), Some(id), 10).await.unwrap();
        assert!(audit.iter().any(|a| a.text("op").as_deref() == Some("D")), "delete journaled by trigger");
    }

    #[tokio::test]
    async fn secrets_are_neither_returned_nor_cleared() {
        let (_dir, db, actor) = setup().await;
        let id = generic_save(&db, &actor, "adr", None, data! {"bezeichnung" => "Shop"}).await.unwrap();
        db.execute_raw(&format!(
            "UPDATE adr SET Login = 'me', Passwort = 'geheim', WLanPasswort = 'wlan', Bank = 'B', BLZ = '1', \
             Konto = '2', SWIFT = 'S', IBAN = 'DE00' WHERE ID = {id}"
        ))
        .await
        .unwrap();
        let r = generic_get(&db, "adr", id).await.unwrap();
        for c in SECRET_COLUMNS {
            assert!(!r.contains_key(*c), "{c} must not be returned");
        }
        // An edit that sends the secret columns (empty) must not clear them.
        let mut d = data! {"firma" => "Shop GmbH"};
        for c in SECRET_COLUMNS {
            d.insert((*c).to_string(), Value::Null);
        }
        generic_save(&db, &actor, "adr", Some(id), d).await.unwrap();
        let raw = crud::get(&db, "adr", id).await.unwrap().unwrap();
        assert_eq!(raw.text("firma").as_deref(), Some("Shop GmbH"));
        for (c, v) in [("login", "me"), ("passwort", "geheim"), ("wlanpasswort", "wlan"), ("bank", "B"), ("blz", "1"), ("konto", "2"), ("swift", "S"), ("iban", "DE00")] {
            assert_eq!(raw.text(c).as_deref(), Some(v), "{c} kept");
        }
        // Not settable on create either.
        let id2 = generic_save(&db, &actor, "adr", None, data! {"bezeichnung" => "X", "passwort" => "neu"}).await.unwrap();
        assert!(crud::get(&db, "adr", id2).await.unwrap().unwrap().text("passwort").is_none());
    }

    #[tokio::test]
    async fn delete_refused_when_referenced() {
        let (_dir, db, actor) = setup().await;
        let id = generic_save(&db, &actor, "adr", None, data! {"bezeichnung" => "Mouser"}).await.unwrap();
        db.execute_raw(&format!("INSERT INTO bauteiladr (ID, Bauteil_ID, Adr_ID) VALUES (1, 1, {id})")).await.unwrap();
        let e = generic_delete(&db, &actor, "adr", id).await.unwrap_err();
        assert!(e.to_string().contains("Wird noch verwendet: 1 Lieferantenangebote"), "{e}");
        assert!(generic_get(&db, "adr", id).await.is_ok());
    }
}
