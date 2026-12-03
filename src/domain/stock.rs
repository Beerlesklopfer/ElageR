// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Lagerbuchungen: jede Mengenänderung in `bauteilkiste` erzeugt eine Zeile
//! in `bauteilbewegung` – genau wie EleLa (PMMenge = Buchungsmenge, Menge =
//! Bestand nach der Buchung).

use super::{conflict, invalid, not_found, Actor};
use crate::db::crud::{self, Data};
use crate::db::value::now;
use crate::db::{Db, Row, RowExt, Tx, Value};
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Deserialize)]
pub struct Booking {
    /// Lagereintrag (bauteilkiste.ID). Alternativ Variante (+ Kiste).
    pub bauteilkiste_id: Option<i64>,
    pub variante_id: Option<i64>,
    pub kiste_id: Option<i64>,
    /// Positiv = Zugang, negativ = Entnahme.
    pub delta: f64,
    pub reason: Option<String>,
    pub bestellen_id: Option<i64>,
    pub projekt_id: Option<i64>,
    pub projektpos_id: Option<i64>,
    pub epreis: Option<f64>,
    pub fracht: Option<String>,
    /// Neuen Lagereintrag anlegen, wenn für Variante/Kiste keiner existiert.
    #[serde(default)]
    pub anlegen: bool,
}

#[derive(Debug, Serialize)]
pub struct BookingResult {
    pub bauteilkiste_id: i64,
    pub bewegung_id: i64,
    pub menge_vorher: f64,
    pub menge_nachher: f64,
}

/// Findet (oder legt an) den Lagereintrag, auf den gebucht wird.
async fn resolve_entry(tx: &mut Tx, b: &Booking) -> Result<Row> {
    if let Some(id) = b.bauteilkiste_id {
        return crud::get_tx(tx, "bauteilkiste", id)
            .await?
            .ok_or_else(|| not_found(format!("Lagereintrag #{id} nicht gefunden")));
    }
    let vid = b
        .variante_id
        .ok_or_else(|| invalid("bauteilkiste_id oder variante_id angeben"))?;
    let variante = crud::get_tx(tx, "bauteilvariante", vid)
        .await?
        .ok_or_else(|| not_found(format!("Variante #{vid} nicht gefunden")))?;
    let mut entries = tx
        .query(
            "SELECT * FROM bauteilkiste WHERE BauteilVariante_ID = ? ORDER BY ID",
            &[Value::Int(vid)],
        )
        .await?;
    if let Some(kid) = b.kiste_id {
        entries.retain(|e| e.int("kiste_id") == Some(kid));
    }
    match entries.len() {
        1 => Ok(entries.remove(0)),
        0 => {
            if b.delta < 0.0 {
                return Err(conflict(format!(
                    "Variante #{vid} hat keinen Lagereintrag{} – Entnahme nicht möglich",
                    b.kiste_id.map(|k| format!(" in Kiste #{k}")).unwrap_or_default()
                )));
            }
            if !b.anlegen && b.kiste_id.is_none() {
                // EleLa legt bei Zugang ohne Lagerplatz automatisch einen Eintrag an.
            }
            let mut d = crate::data! {
                "bauteil_id" => variante.int("bauteil_id"),
                "bauteilvariante_id" => vid,
                "menge" => 0.0,
                "status" => 0,
            };
            if let Some(k) = b.kiste_id {
                d.insert("kiste_id".into(), Value::Int(k));
            }
            let id = crud::insert(tx, "bauteilkiste", &d).await?;
            crud::get_tx(tx, "bauteilkiste", id)
                .await?
                .ok_or_else(|| not_found("Lagereintrag nach Anlage nicht lesbar"))
        }
        n => {
            let list: Vec<String> = entries
                .iter()
                .map(|e| {
                    format!(
                        "#{} (Kiste {}, Fach {}, Menge {})",
                        e.int("id").unwrap_or(0),
                        e.int("kiste_id").map(|k| k.to_string()).unwrap_or("-".into()),
                        e.text("lagernr").unwrap_or("-".into()),
                        e.float("menge").unwrap_or(0.0)
                    )
                })
                .collect();
            Err(invalid(format!(
                "Variante #{vid} liegt an {n} Lagerplätzen – bitte bauteilkiste_id wählen: {}",
                list.join(", ")
            )))
        }
    }
}

/// Bucht innerhalb einer bestehenden Transaktion.
pub async fn book_in_tx(tx: &mut Tx, actor: &Actor, b: &Booking) -> Result<BookingResult> {
    if !b.delta.is_finite() || b.delta == 0.0 {
        return Err(invalid("Buchungsmenge muss ungleich 0 sein"));
    }
    let entry = resolve_entry(tx, b).await?;
    let kid = entry.int("id").unwrap_or(0);
    let vorher = entry.float("menge").unwrap_or(0.0);
    let nachher = vorher + b.delta;
    if nachher < -1e-9 {
        return Err(conflict(format!(
            "Nicht genug Bestand in Lagereintrag #{kid}: vorhanden {vorher}, Entnahme {}",
            -b.delta
        )));
    }
    let nachher = if nachher.abs() < 1e-9 { 0.0 } else { nachher };
    crud::update(tx, "bauteilkiste", kid, &crate::data! {"menge" => nachher}).await?;

    let mut d: Data = crate::data! {
        "bauteil_id" => entry.int("bauteil_id"),
        "bauteilvariante_id" => entry.int("bauteilvariante_id"),
        "bauteilkiste_id" => kid,
        "username" => actor.user.clone(),
        "computername" => actor.computer.clone(),
        "pmmenge" => b.delta,
        "menge" => nachher,
        "datum" => now(),
    };
    for (k, v) in [
        ("bestellen_id", b.bestellen_id),
        ("projekt_id", b.projekt_id),
        ("projektpos_id", b.projektpos_id),
    ] {
        if let Some(v) = v {
            d.insert(k.into(), Value::Int(v));
        }
    }
    if let Some(p) = b.epreis {
        d.insert("epreis".into(), Value::Float(p));
    }
    if let Some(f) = &b.fracht {
        d.insert("fracht".into(), Value::Text(f.clone()));
    }
    if let Some(g) = &b.reason {
        d.insert("grund".into(), Value::Text(g.chars().take(200).collect()));
    }
    let bewegung_id = crud::insert(tx, "bauteilbewegung", &d).await?;
    Ok(BookingResult {
        bauteilkiste_id: kid,
        bewegung_id,
        menge_vorher: vorher,
        menge_nachher: nachher,
    })
}

pub async fn book(db: &Db, actor: &Actor, b: &Booking) -> Result<BookingResult> {
    let mut tx = db.begin(&actor.user).await?;
    let r = book_in_tx(&mut tx, actor, b).await?;
    tx.commit().await?;
    Ok(r)
}

/// Inventur: setzt den Bestand eines Lagereintrags auf einen Zählwert.
pub async fn set_count(db: &Db, actor: &Actor, bauteilkiste_id: i64, menge: f64, grund: Option<String>) -> Result<Option<BookingResult>> {
    if menge < 0.0 {
        return Err(invalid("Menge darf nicht negativ sein"));
    }
    let mut tx = db.begin(&actor.user).await?;
    let e = crud::get_tx(&mut tx, "bauteilkiste", bauteilkiste_id)
        .await?
        .ok_or_else(|| not_found(format!("Lagereintrag #{bauteilkiste_id} nicht gefunden")))?;
    let delta = menge - e.float("menge").unwrap_or(0.0);
    if delta.abs() < 1e-9 {
        return Ok(None);
    }
    let r = book_in_tx(
        &mut tx,
        actor,
        &Booking {
            bauteilkiste_id: Some(bauteilkiste_id),
            delta,
            reason: Some(grund.unwrap_or_else(|| "Inventur".into())),
            ..Default::default()
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Some(r))
}

/// Umlagern: Entnahme an einem Platz, Zugang an einem anderen (eine Transaktion).
pub async fn transfer(
    db: &Db,
    actor: &Actor,
    von_bauteilkiste_id: i64,
    nach_kiste_id: i64,
    menge: f64,
    nach_lagernr: Option<String>,
) -> Result<(BookingResult, BookingResult)> {
    if menge <= 0.0 {
        return Err(invalid("Menge muss positiv sein"));
    }
    let mut tx = db.begin(&actor.user).await?;
    let src = crud::get_tx(&mut tx, "bauteilkiste", von_bauteilkiste_id)
        .await?
        .ok_or_else(|| not_found(format!("Lagereintrag #{von_bauteilkiste_id} nicht gefunden")))?;
    let vid = src.int("bauteilvariante_id").unwrap_or(0);
    let grund = format!("Umlagerung nach Kiste #{nach_kiste_id}");
    let a = book_in_tx(
        &mut tx,
        actor,
        &Booking {
            bauteilkiste_id: Some(von_bauteilkiste_id),
            delta: -menge,
            reason: Some(grund.clone()),
            ..Default::default()
        },
    )
    .await?;
    // Zielplatz: vorhandener Eintrag gleicher Variante in der Zielkiste (und Fach), sonst neu.
    let mut targets = tx
        .query(
            "SELECT * FROM bauteilkiste WHERE BauteilVariante_ID = ? AND Kiste_ID = ? AND ID <> ?",
            &[Value::Int(vid), Value::Int(nach_kiste_id), Value::Int(von_bauteilkiste_id)],
        )
        .await?;
    if let Some(l) = &nach_lagernr {
        targets.retain(|t| t.text("lagernr").as_deref() == Some(l.as_str()));
    }
    let target_id = match targets.first().and_then(|t| t.int("id")) {
        Some(id) => id,
        None => {
            let mut d = crate::data! {
                "bauteil_id" => src.int("bauteil_id"),
                "bauteilvariante_id" => vid,
                "kiste_id" => nach_kiste_id,
                "menge" => 0.0,
                "status" => 0,
            };
            if let Some(l) = nach_lagernr {
                d.insert("lagernr".into(), Value::Text(l));
            }
            crud::insert(&mut tx, "bauteilkiste", &d).await?
        }
    };
    let b = book_in_tx(
        &mut tx,
        actor,
        &Booking {
            bauteilkiste_id: Some(target_id),
            delta: menge,
            reason: Some(format!("Umlagerung von Lagereintrag #{von_bauteilkiste_id}")),
            ..Default::default()
        },
    )
    .await?;
    tx.commit().await?;
    Ok((a, b))
}

/// Lagerplatz-Stammdaten (Kiste, Fach, Mindestmenge …) ändern – ohne Mengenänderung.
pub async fn update_entry(db: &Db, actor: &Actor, id: i64, mut data: Data) -> Result<()> {
    if data.shift_remove("menge").is_some() {
        return Err(invalid("Menge nur über Buchung/Inventur ändern (für lückenloses Journal)"));
    }
    let mut tx = db.begin(&actor.user).await?;
    crud::update(&mut tx, "bauteilkiste", id, &data).await?;
    tx.commit().await?;
    Ok(())
}

/// Letzte Lagerbewegungen (alle Bauteile).
pub async fn recent_movements(db: &Db, limit: i64) -> Result<Vec<Row>> {
    db.query(
        &format!(
            "SELECT w.*, b.Bezeichnung AS bauteil, v.Bezeichnung AS variante, x.Bezeichnung AS kiste \
             FROM bauteilbewegung w \
             LEFT JOIN bauteil b ON b.ID = w.Bauteil_ID \
             LEFT JOIN bauteilvariante v ON v.ID = w.BauteilVariante_ID \
             LEFT JOIN bauteilkiste k ON k.ID = w.BauteilKiste_ID \
             LEFT JOIN kiste x ON x.ID = k.Kiste_ID \
             ORDER BY w.Datum DESC, w.ID DESC LIMIT {}",
            limit.clamp(1, 2000)
        ),
        &[],
    )
    .await
}

/// Lagereinträge mit unterschrittener Mindestmenge (EleLa: MengeMin >= Menge, MengeMin > 0).
pub async fn below_minimum(db: &Db) -> Result<Vec<Row>> {
    db.query(
        &format!(
            "SELECT k.ID AS bauteilkiste_id, k.Bauteil_ID, k.BauteilVariante_ID, b.Bezeichnung AS bauteil, \
             v.Bezeichnung AS variante, g.Bezeichnung AS gehause, x.Bezeichnung AS kiste, k.Lagernr, \
             k.Menge, k.MengeMin, v.MengeBestellen, \
             (SELECT COALESCE(SUM(o.Menge), 0) FROM bestellen o WHERE o.BauteilVariante_ID = k.BauteilVariante_ID \
                AND o.Status IN {} AND (o.Archiv = 0 OR o.Archiv IS NULL)) AS menge_bestellt \
             FROM bauteilkiste k \
             LEFT JOIN bauteil b ON b.ID = k.Bauteil_ID \
             LEFT JOIN bauteilvariante v ON v.ID = k.BauteilVariante_ID \
             LEFT JOIN gehause g ON g.ID = v.Gehause_ID \
             LEFT JOIN kiste x ON x.ID = k.Kiste_ID \
             WHERE k.MengeMin > 0 AND k.MengeMin >= COALESCE(k.Menge, 0) \
             ORDER BY b.Bezeichnung, v.Bezeichnung",
            super::codes::BEST_OFFEN_SET
        ),
        &[],
    )
    .await
}
