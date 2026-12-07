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

/// Findet (oder legt an) den Lagereintrag, auf den gebucht wird, und liefert
/// seine ID. Lock order everywhere: bestellen → bauteilvariante → bauteilkiste
/// (ascending ID), so transactions locking several rows cannot deadlock.
async fn resolve_entry(tx: &mut Tx, b: &Booking) -> Result<i64> {
    if let Some(id) = b.bauteilkiste_id {
        return Ok(id);
    }
    let vid = b
        .variante_id
        .ok_or_else(|| invalid("bauteilkiste_id oder variante_id angeben"))?;
    // Locking the variant serialises "look for an entry, create one if none":
    // two bookings cannot both see no entry and create two.
    let variante = crud::lock_row(tx, "bauteilvariante", vid)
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
        1 => Ok(entries[0].int("id").unwrap_or(0)),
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
            crud::insert(tx, "bauteilkiste", &d).await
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

/// Bucht innerhalb einer bestehenden Transaktion. Die Transaktion muss mit
/// [`Db::begin_stock`] geöffnet sein.
pub async fn book_in_tx(tx: &mut Tx, actor: &Actor, b: &Booking) -> Result<BookingResult> {
    if !tx.holds_stock_lock() {
        // Programming error: a booking path opened its transaction with `begin`.
        anyhow::bail!("Interner Fehler: Lagerbuchung ohne Buchungssperre (Db::begin_stock verwenden)");
    }
    if !b.delta.is_finite() || b.delta == 0.0 {
        return Err(invalid("Buchungsmenge muss ungleich 0 sein"));
    }
    let kid = resolve_entry(tx, b).await?;
    // Read under the row lock: the quantity is only valid from here on.
    let entry = crud::lock_row(tx, "bauteilkiste", kid)
        .await?
        .ok_or_else(|| not_found(format!("Lagereintrag #{kid} nicht gefunden")))?;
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
    let mut tx = db.begin_stock(&actor.user).await?;
    let r = book_in_tx(&mut tx, actor, b).await?;
    tx.commit().await?;
    Ok(r)
}

/// Inventur: setzt den Bestand eines Lagereintrags auf einen Zählwert.
pub async fn set_count(db: &Db, actor: &Actor, bauteilkiste_id: i64, menge: f64, grund: Option<String>) -> Result<Option<BookingResult>> {
    if menge < 0.0 {
        return Err(invalid("Menge darf nicht negativ sein"));
    }
    let mut tx = db.begin_stock(&actor.user).await?;
    let e = crud::lock_row(&mut tx, "bauteilkiste", bauteilkiste_id)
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
    let mut tx = db.begin_stock(&actor.user).await?;
    let src = crud::get_tx(&mut tx, "bauteilkiste", von_bauteilkiste_id)
        .await?
        .ok_or_else(|| not_found(format!("Lagereintrag #{von_bauteilkiste_id} nicht gefunden")))?;
    let vid = src.int("bauteilvariante_id").unwrap_or(0);
    // Lock order: variant (guards creating the target entry), then source and
    // target entry in ascending ID order.
    crud::lock_row(&mut tx, "bauteilvariante", vid).await?;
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
    let existing = targets.first().and_then(|t| t.int("id"));
    let mut ids = vec![von_bauteilkiste_id];
    ids.extend(existing);
    crud::lock_ids(&mut tx, "bauteilkiste", &ids).await?;
    let grund = format!("Umlagerung nach Kiste #{nach_kiste_id}");
    let a = book_in_tx(
        &mut tx,
        actor,
        &Booking {
            bauteilkiste_id: Some(von_bauteilkiste_id),
            delta: -menge,
            reason: Some(grund),
            ..Default::default()
        },
    )
    .await?;
    let target_id = match existing {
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

#[cfg(test)]
mod tests {
    //! Concurrency of stock bookings: no lost booking, no gap in the journal
    //! (`bauteilbewegung.Menge` = running stock), no duplicate storage entry,
    //! no duplicate ID. Several `Db` objects on one database stand for several
    //! processes; within one `Db` the process mutex applies.
    use super::*;
    use crate::db::ConnectOptions;
    use std::time::Duration;

    const N: usize = 40;
    const START: f64 = 100.0;
    /// User name of all test writes; the cleanup removes their audit rows.
    const USER: &str = "mutex-test";

    /// Delta of booking `i`: alternating receipts and withdrawals.
    fn delta(i: usize) -> f64 {
        if i.is_multiple_of(2) {
            5.0
        } else {
            -2.0
        }
    }

    fn actor() -> Actor {
        Actor::new(USER)
    }

    async fn scratch_sqlite(dir: &std::path::Path) -> String {
        let path = dir.join("stock.sq3");
        let url = format!("sqlite://{}", path.display());
        let db = Db::connect(ConnectOptions { url: url.clone(), readonly: false, create: true })
            .await
            .unwrap();
        db.execute_raw(include_str!("../../reference/elela_v4_schema_sqlite.sql"))
            .await
            .unwrap();
        url
    }

    async fn connect(url: &str) -> Db {
        Db::connect(ConnectOptions { url: url.into(), readonly: false, create: false })
            .await
            .unwrap()
    }

    /// Ids created by a fixture, removed again by [`cleanup`].
    #[derive(Default, Clone, Copy)]
    struct Fix {
        bauteil: i64,
        variante: i64,
        kiste: i64,
        /// Storage entry with `START` pieces (0 = none).
        entry: i64,
        /// Order line (0 = none).
        bestellen: i64,
    }

    /// Part, variant and box; with `entry` also a storage entry with `START` pieces.
    async fn fixture(db: &Db, tag: &str, entry: bool) -> Fix {
        let mut tx = db.begin(USER).await.unwrap();
        let bauteil = crud::insert(&mut tx, "bauteil", &crate::data! {"tree_typ_id" => 0, "bezeichnung" => tag})
            .await
            .unwrap();
        let variante = crud::insert(
            &mut tx,
            "bauteilvariante",
            &crate::data! {"bauteil_id" => bauteil, "bezeichnung" => tag, "smd" => 0, "status" => 0},
        )
        .await
        .unwrap();
        let kiste = crud::insert(&mut tx, "kiste", &crate::data! {"bezeichnung" => tag}).await.unwrap();
        let mut f = Fix { bauteil, variante, kiste, ..Default::default() };
        if entry {
            f.entry = crud::insert(
                &mut tx,
                "bauteilkiste",
                &crate::data! {"bauteil_id" => bauteil, "bauteilvariante_id" => variante,
                "kiste_id" => kiste, "menge" => START, "status" => 0},
            )
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();
        f
    }

    async fn cleanup(db: &Db, fixes: &[Fix]) {
        let mut tx = db.begin(USER).await.unwrap();
        for f in fixes {
            for (sql, id) in [
                ("DELETE FROM bauteilbewegung WHERE BauteilVariante_ID = ?", f.variante),
                ("DELETE FROM bauteilkiste WHERE BauteilVariante_ID = ?", f.variante),
                ("DELETE FROM bestellen WHERE ID = ?", f.bestellen),
                ("DELETE FROM bauteilvariante WHERE ID = ?", f.variante),
                ("DELETE FROM bauteil WHERE ID = ?", f.bauteil),
                ("DELETE FROM kiste WHERE ID = ?", f.kiste),
            ] {
                tx.execute(sql, &[Value::Int(id)]).await.unwrap();
            }
        }
        // Audit rows of the test writes (only if the ElageR DDL is installed).
        if tx.schema.has_table("elager_audit") {
            tx.execute("DELETE FROM elager_audit WHERE username = ?", &[Value::Text(USER.into())])
                .await
                .unwrap();
        }
        tx.commit().await.unwrap();
    }

    /// Cleans up and hands the problems on (the test asserts at the end, so
    /// every scenario runs and is reported).
    async fn finish(db: &Db, fixes: &[Fix], problems: Vec<String>) -> Vec<String> {
        cleanup(db, fixes).await;
        problems
    }

    async fn stock_of(db: &Db, entry: i64) -> f64 {
        db.scalar("SELECT Menge FROM bauteilkiste WHERE ID = ?", &[Value::Int(entry)])
            .await
            .unwrap()
            .as_f64()
            .unwrap_or(f64::NAN)
    }

    /// Journal of `entry`: `n` rows, each `Menge` the running stock from `start`, ending at `end`.
    async fn check_journal(db: &Db, tag: &str, entry: i64, start: f64, n: usize, end: f64, p: &mut Vec<String>) {
        let journal = db
            .query(
                "SELECT PMMenge, Menge FROM bauteilbewegung WHERE BauteilKiste_ID = ? ORDER BY ID",
                &[Value::Int(entry)],
            )
            .await
            .unwrap();
        if journal.len() != n {
            p.push(format!("{tag}: entry #{entry} has {} journal rows, expected {n}", journal.len()));
        }
        let mut running = start;
        for (i, r) in journal.iter().enumerate() {
            running += r.float("pmmenge").unwrap_or(0.0);
            if r.float("menge") != Some(running) {
                p.push(format!("{tag}: entry #{entry} journal row {i}: Menge {:?}, running stock {running}", r.float("menge")));
            }
        }
        if running != end {
            p.push(format!("{tag}: entry #{entry} journal ends at {running}, expected {end}"));
        }
    }

    async fn errors_of<T>(tasks: Vec<tokio::task::JoinHandle<Result<T>>>) -> (usize, Vec<String>) {
        let (mut ok, mut errors) = (0, Vec::new());
        for t in tasks {
            match t.await.unwrap() {
                Ok(_) => ok += 1,
                Err(e) => errors.push(format!("{e:#}")),
            }
        }
        (ok, errors)
    }

    /// `N` parallel bookings; task `i` uses `dbs[i % dbs.len()]` and storage
    /// entry `i % entries`. Checks final stock and journal of every entry.
    async fn run_bookings(dbs: &[Db], tag: &str, entries: usize) -> Vec<String> {
        let mut fixes = Vec::new();
        for e in 0..entries {
            fixes.push(fixture(&dbs[0], &format!("{tag}-{e}"), true).await);
        }
        let mut tasks = Vec::new();
        for i in 0..N {
            let db = dbs[i % dbs.len()].clone();
            let entry = fixes[i % entries].entry;
            tasks.push(tokio::spawn(async move {
                let b = Booking {
                    bauteilkiste_id: Some(entry),
                    delta: delta(i),
                    reason: Some(format!("parallel {i}")),
                    ..Default::default()
                };
                book(&db, &actor(), &b).await
            }));
        }
        let (_, errors) = errors_of(tasks).await;
        let mut p: Vec<String> = errors.iter().map(|e| format!("{tag}: booking failed: {e}")).collect();
        let db = &dbs[0];
        for (e, f) in fixes.iter().enumerate() {
            let mine: Vec<usize> = (0..N).filter(|i| i % entries == e).collect();
            let expected = START + mine.iter().map(|i| delta(*i)).sum::<f64>();
            let menge = stock_of(db, f.entry).await;
            if menge != expected {
                p.push(format!("{tag}: entry #{} final stock {menge}, expected {expected} (lost bookings)", f.entry));
            }
            check_journal(db, tag, f.entry, START, mine.len(), expected, &mut p).await;
        }
        finish(db, &fixes, p).await
    }

    /// `N` parallel `receive` (rest quantity) of the same order line of 10
    /// packs × VPE 2: exactly one succeeds, the stock grows by 20 once.
    async fn run_receive(dbs: &[Db], tag: &str) -> Vec<String> {
        let db = &dbs[0];
        let mut f = fixture(db, tag, true).await;
        let mut tx = db.begin(USER).await.unwrap();
        f.bestellen = crud::insert(
            &mut tx,
            "bestellen",
            &crate::data! {"bauteil_id" => f.bauteil, "bauteilvariante_id" => f.variante,
            "bauteilkiste_id" => f.entry, "menge" => 10.0, "lief1_mengevpe" => 2.0,
            "uselief12" => 1, "status" => 1},
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        let mut tasks = Vec::new();
        for i in 0..N {
            let db = dbs[i % dbs.len()].clone();
            let id = f.bestellen;
            tasks.push(tokio::spawn(async move {
                super::super::orders::receive(&db, &actor(), id, &Default::default()).await
            }));
        }
        let (ok, errors) = errors_of(tasks).await;
        let mut p = Vec::new();
        if ok != 1 {
            p.push(format!("{tag}: {ok} receives succeeded, expected exactly 1"));
        }
        for e in &errors {
            if !e.contains("nichts mehr offen") {
                p.push(format!("{tag}: unexpected error: {e}"));
            }
        }
        let menge = stock_of(db, f.entry).await;
        if menge != START + 20.0 {
            p.push(format!("{tag}: final stock {menge}, expected {}", START + 20.0));
        }
        let summe = db
            .scalar("SELECT Lager_MengeVPESum FROM bestellen WHERE ID = ?", &[Value::Int(f.bestellen)])
            .await
            .unwrap()
            .as_f64();
        if summe != Some(10.0) {
            p.push(format!("{tag}: Lager_MengeVPESum {summe:?}, expected 10"));
        }
        check_journal(db, tag, f.entry, START, 1, START + 20.0, &mut p).await;
        finish(db, &[f], p).await
    }

    /// `N` parallel receipts by `variante_id` on a variant without storage
    /// entry: exactly one entry is created and holds all pieces.
    async fn run_new_entry(dbs: &[Db], tag: &str) -> Vec<String> {
        let db = &dbs[0];
        let f = fixture(db, tag, false).await;
        let mut tasks = Vec::new();
        for i in 0..N {
            let db = dbs[i % dbs.len()].clone();
            let vid = f.variante;
            tasks.push(tokio::spawn(async move {
                let b = Booking { variante_id: Some(vid), delta: 1.0, anlegen: true, ..Default::default() };
                book(&db, &actor(), &b).await
            }));
        }
        let (_, errors) = errors_of(tasks).await;
        let mut p: Vec<String> = errors.iter().map(|e| format!("{tag}: booking failed: {e}")).collect();
        let entries = db
            .query("SELECT ID, Menge FROM bauteilkiste WHERE BauteilVariante_ID = ?", &[Value::Int(f.variante)])
            .await
            .unwrap();
        if entries.len() != 1 {
            p.push(format!("{tag}: {} storage entries created, expected 1", entries.len()));
        } else {
            let id = entries[0].int("id").unwrap();
            let menge = entries[0].float("menge");
            if menge != Some(N as f64) {
                p.push(format!("{tag}: stock {menge:?}, expected {N}"));
            }
            check_journal(db, tag, id, 0.0, N, N as f64, &mut p).await;
        }
        finish(db, &[f], p).await
    }

    async fn sqlite_dbs(dir: &std::path::Path, n: usize) -> Vec<Db> {
        let url = scratch_sqlite(dir).await;
        let mut dbs = Vec::new();
        for _ in 0..n {
            dbs.push(connect(&url).await);
        }
        dbs
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 8)]
    async fn parallel_bookings_sqlite() {
        let mut p = Vec::new();
        for n in [1, 2] {
            let dir = tempfile::tempdir().unwrap();
            let dbs = sqlite_dbs(dir.path(), n).await;
            p.extend(run_bookings(&dbs, &format!("sqlite-{n}db"), 1).await);
            p.extend(run_bookings(&dbs, &format!("sqlite-{n}db-2entries"), 2).await);
            p.extend(run_receive(&dbs, &format!("sqlite-{n}db-receive")).await);
            p.extend(run_new_entry(&dbs, &format!("sqlite-{n}db-new-entry")).await);
        }
        assert!(p.is_empty(), "{}", p.join("\n"));
    }

    /// A booking transaction opened without the stock lock is refused.
    #[tokio::test]
    async fn book_in_tx_needs_stock_lock() {
        let dir = tempfile::tempdir().unwrap();
        let db = &sqlite_dbs(dir.path(), 1).await[0];
        let f = fixture(db, "no-lock", true).await;
        let mut tx = db.begin(USER).await.unwrap();
        let b = Booking { bauteilkiste_id: Some(f.entry), delta: 1.0, ..Default::default() };
        let err = book_in_tx(&mut tx, &actor(), &b).await.unwrap_err();
        assert!(err.to_string().contains("ohne Buchungssperre"), "{err:#}");
        drop(tx);
        assert_eq!(stock_of(db, f.entry).await, START);
    }

    /// While a booking transaction is open, a second one of the same process
    /// waits for the mutex and gives up after `stock_wait` with a clear message
    /// (without the mutex it would hang in the SQLite busy loop for 15 s and
    /// fail with "database is locked").
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stock_mutex_serialises() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = sqlite_dbs(dir.path(), 1).await.remove(0);
        db.stock_wait = Duration::from_millis(200);
        let first = db.begin_stock(USER).await.unwrap();
        let t = std::time::Instant::now();
        let err = db.begin_stock(USER).await.err().expect("second booking must wait");
        assert!(t.elapsed() < Duration::from_secs(5), "waited {:?}", t.elapsed());
        assert!(
            err.to_string().contains("Lager ist gerade durch eine andere Buchung belegt"),
            "{err:#}"
        );
        drop(first);
        db.begin_stock(USER).await.expect("free again after the first booking");
    }

    fn pg_url() -> Option<String> {
        std::env::var("ELAGER_TEST_PG_URL").ok().filter(|u| !u.is_empty())
    }

    /// Optional: `ELAGER_TEST_PG_URL` names a disposable PostgreSQL with the
    /// EleLa schema. Sequential in one test so the scenarios do not disturb
    /// each other. The disposable database has no ID sequences (EleLa itself
    /// creates SERIAL columns), so it also exercises the `MAX(ID)+1` path.
    #[tokio::test(flavor = "multi_thread", worker_threads = 8)]
    async fn parallel_bookings_pg() {
        let Some(url) = pg_url() else { return };
        let mut p = Vec::new();
        for n in [1, 2] {
            let mut dbs = Vec::new();
            for _ in 0..n {
                dbs.push(connect(&url).await);
            }
            p.extend(run_bookings(&dbs, &format!("pg-{n}db"), 1).await);
            // two processes booking *different* entries at the same time
            p.extend(run_bookings(&dbs, &format!("pg-{n}db-2entries"), 2).await);
            p.extend(run_receive(&dbs, &format!("pg-{n}db-receive")).await);
            p.extend(run_new_entry(&dbs, &format!("pg-{n}db-new-entry")).await);
        }
        assert!(p.is_empty(), "{}", p.join("\n"));
    }
}
