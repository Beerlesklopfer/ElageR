// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Stock value and inventory list: a price per piece for every storage place,
//! its value and the date it was last counted (booking reason "Inventur").
//!
//! Price per piece, first that applies:
//! 1. the variant's `EPreis` (> 0): EleLa's price per piece, kept up to date by
//!    ElageR as weighted purchase price when an order is put away;
//! 2. the cheapest supplier offer (`bauteiladr`) per piece, exactly as the order
//!    code computes it: `EPreis` is the price per pack, so
//!    `EPreis × (1 − Rabatt/100) / VPEMenge` (offer discount, else the
//!    supplier's), price tiers ("Ab Menge") in packs for the place's quantity;
//!    offers of blocked suppliers do not count. When no tier applies to the
//!    quantity, the cheapest offer of all is taken;
//! 3. none.
//!
//! Everything comes from three queries (places, offers, last counts), whatever
//! the number of places.

use super::parts::{choose_offer, piece_price};
use crate::db::{Db, Row, RowExt, Value};
use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;

/// Booking reason of a count; a reason given with a count that does not start
/// with it follows after a colon (see [`super::stock::set_count`]).
pub const INVENTUR: &str = "Inventur";

/// Which storage places to value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    All,
    /// One box; `Box(0)` = the places without a box (like `/boxes/0/contents`).
    Box(i64),
}

impl Scope {
    pub fn from_box(id: Option<i64>) -> Self {
        id.map(Scope::Box).unwrap_or(Scope::All)
    }
}

/// One storage place with its value.
#[derive(Debug, Clone, Serialize)]
pub struct PlaceValue {
    pub bauteilkiste_id: i64,
    pub kiste_id: Option<i64>,
    pub kiste: Option<String>,
    pub lagernr: Option<String>,
    pub bauteil_id: Option<i64>,
    pub bauteil: Option<String>,
    pub bauteilvariante_id: Option<i64>,
    pub variante: Option<String>,
    pub gehause: Option<String>,
    pub menge: f64,
    pub preis_stueck: Option<f64>,
    /// `variante`, `angebot` or `keine`
    pub preis_quelle: &'static str,
    /// supplier of the offer the price comes from
    pub lieferant: Option<String>,
    pub wert: f64,
    /// last booking with reason "Inventur" (`YYYY-MM-DD HH:MM:SS.zzz`)
    pub inventur: Option<String>,
}

impl PlaceValue {
    pub fn priced(&self) -> bool {
        self.preis_stueck.is_some()
    }
    /// Quantity on hand but no price.
    pub fn missing_price(&self) -> bool {
        self.menge > 0.0 && !self.priced()
    }
    /// Never counted, or last counted before `since` (`YYYY-MM-DD`).
    pub fn not_counted(&self, since: Option<&str>) -> bool {
        match (&self.inventur, since) {
            (None, _) => true,
            (Some(d), Some(s)) => d.get(..10).unwrap_or(d) < s,
            (Some(_), None) => false,
        }
    }
}

/// Totals of a set of places. Coverage counts places with stock only.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Totals {
    pub wert: f64,
    pub stueck: f64,
    pub stueck_bepreist: f64,
    pub plaetze: i64,
    pub plaetze_bepreist: i64,
    /// share of the pieces that have a price (0..1; 1 without stock)
    pub abdeckung: f64,
}

impl Totals {
    pub fn of<'a>(places: impl IntoIterator<Item = &'a PlaceValue>) -> Totals {
        let mut t = Totals::default();
        for p in places {
            if p.menge <= 0.0 {
                continue;
            }
            t.plaetze += 1;
            t.stueck += p.menge;
            t.wert += p.wert;
            if p.priced() {
                t.plaetze_bepreist += 1;
                t.stueck_bepreist += p.menge;
            }
        }
        t.abdeckung = if t.stueck > 0.0 { t.stueck_bepreist / t.stueck } else { 1.0 };
        t
    }
}

/// Totals of one box (`kiste_id` None = places without a box).
#[derive(Debug, Clone, Serialize)]
pub struct BoxTotals {
    pub kiste_id: Option<i64>,
    pub kiste: Option<String>,
    #[serde(flatten)]
    pub summe: Totals,
}

/// Per-box totals in the order the places come (box name).
pub fn box_totals(places: &[PlaceValue]) -> Vec<BoxTotals> {
    let mut order: Vec<Option<i64>> = Vec::new();
    let mut by: HashMap<Option<i64>, Vec<&PlaceValue>> = HashMap::new();
    for p in places {
        by.entry(p.kiste_id)
            .or_insert_with(|| {
                order.push(p.kiste_id);
                Vec::new()
            })
            .push(p);
    }
    order
        .into_iter()
        .map(|k| {
            let list = &by[&k];
            BoxTotals { kiste_id: k, kiste: list[0].kiste.clone(), summe: Totals::of(list.iter().copied()) }
        })
        .collect()
}

/// Price per piece of a place: variant price, else the cheapest offer.
fn price_of(variant_price: Option<f64>, offers: Option<&Vec<Row>>, menge: f64) -> (Option<f64>, &'static str, Option<String>) {
    if let Some(p) = variant_price.filter(|p| p.is_finite() && *p > 0.0) {
        return (Some(p), "variante", None);
    }
    let Some(offers) = offers.filter(|o| !o.is_empty()) else { return (None, "keine", None) };
    let best = choose_offer(offers.clone(), menge).map(|(o, _)| o).or_else(|| {
        // no tier applies to this quantity: the cheapest offer of all
        offers.iter().min_by(|a, b| piece_price(a).total_cmp(&piece_price(b))).cloned()
    });
    match best {
        Some(o) => {
            let p = piece_price(&o);
            if p.is_finite() && p > 0.0 {
                (Some(p), "angebot", o.text("lieferant"))
            } else {
                (None, "keine", None)
            }
        }
        None => (None, "keine", None),
    }
}

/// Every storage place in `scope` with price, value and last count, ordered by
/// box, compartment and part.
pub async fn place_values(db: &Db, scope: Scope) -> Result<Vec<PlaceValue>> {
    let (cond, params) = match scope {
        Scope::All => ("1 = 1", vec![]),
        Scope::Box(0) => ("k.Kiste_ID IS NULL", vec![]),
        Scope::Box(id) => ("k.Kiste_ID = ?", vec![Value::Int(id)]),
    };
    let places = db
        .query(
            &format!(
                "SELECT k.ID AS id, k.Kiste_ID AS kiste_id, x.Bezeichnung AS kiste, k.Lagernr AS lagernr, k.Bauteil_ID AS bauteil_id, \
                 b.Bezeichnung AS bauteil, k.BauteilVariante_ID AS bauteilvariante_id, v.Bezeichnung AS variante, \
                 g.Bezeichnung AS gehause, k.Menge AS menge, v.EPreis AS v_epreis \
                 FROM bauteilkiste k \
                 LEFT JOIN kiste x ON x.ID = k.Kiste_ID \
                 LEFT JOIN bauteil b ON b.ID = k.Bauteil_ID \
                 LEFT JOIN bauteilvariante v ON v.ID = k.BauteilVariante_ID \
                 LEFT JOIN gehause g ON g.ID = v.Gehause_ID \
                 WHERE {cond} \
                 ORDER BY CASE WHEN x.Bezeichnung IS NULL THEN 1 ELSE 0 END, x.Bezeichnung, k.Kiste_ID, k.Lagernr, b.Bezeichnung, v.Bezeichnung, k.ID"
            ),
            &params,
        )
        .await?;
    // offers of the variants in scope (only those without their own price matter)
    let offer_rows = db
        .query(
            &format!(
                "SELECT a.ID AS id, a.BauteilVariante_ID AS bauteilvariante_id, a.Adr_ID AS adr_id, a.EPreis AS epreis, \
                 a.VPEMenge AS vpemenge, a.EPMenge AS epmenge, a.Rabatt AS rabatt, l.Bezeichnung AS lieferant, l.Rabatt AS adr_rabatt \
                 FROM bauteiladr a LEFT JOIN adr l ON l.ID = a.Adr_ID \
                 WHERE a.EPreis > 0 AND (l.Gesperrt = 0 OR l.Gesperrt IS NULL) \
                 AND a.BauteilVariante_ID IN (SELECT k.BauteilVariante_ID FROM bauteilkiste k \
                   LEFT JOIN bauteilvariante v ON v.ID = k.BauteilVariante_ID WHERE {cond} AND (v.EPreis IS NULL OR v.EPreis <= 0)) \
                 ORDER BY a.ID"
            ),
            &params,
        )
        .await?;
    let mut offers: HashMap<i64, Vec<Row>> = HashMap::new();
    for o in offer_rows {
        if let Some(v) = o.int("bauteilvariante_id") {
            offers.entry(v).or_default().push(o);
        }
    }
    // last count per place
    let mut counted: HashMap<i64, String> = HashMap::new();
    let mut p = vec![Value::Text(format!("{INVENTUR}%"))];
    p.extend(params.iter().cloned());
    for r in db
        .query(
            &format!(
                "SELECT w.BauteilKiste_ID AS id, MAX(w.Datum) AS datum FROM bauteilbewegung w \
                 WHERE w.Grund LIKE ? AND w.BauteilKiste_ID IN (SELECT k.ID FROM bauteilkiste k WHERE {cond}) \
                 GROUP BY w.BauteilKiste_ID"
            ),
            &p,
        )
        .await?
    {
        if let (Some(id), Some(d)) = (r.int("id"), r.text("datum")) {
            counted.insert(id, d);
        }
    }
    Ok(places
        .into_iter()
        .filter_map(|r| {
            let id = r.int("id")?;
            let vid = r.int("bauteilvariante_id");
            let menge = r.float("menge").unwrap_or(0.0);
            let (preis, quelle, lieferant) = price_of(r.float("v_epreis"), vid.and_then(|v| offers.get(&v)), menge);
            Some(PlaceValue {
                bauteilkiste_id: id,
                kiste_id: r.int("kiste_id"),
                kiste: r.text("kiste"),
                lagernr: r.text("lagernr").filter(|s| !s.trim().is_empty()),
                bauteil_id: r.int("bauteil_id"),
                bauteil: r.text("bauteil"),
                bauteilvariante_id: vid,
                variante: r.text("variante"),
                gehause: r.text("gehause"),
                menge,
                preis_stueck: preis,
                preis_quelle: quelle,
                lieferant,
                wert: preis.map(|p| p * menge.max(0.0)).unwrap_or(0.0),
                inventur: counted.remove(&id),
            })
        })
        .collect())
}

/// Which places the inventory list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    /// quantity > 0 without a price
    MissingPrice,
    /// never counted or counted before the cutoff date
    NotCounted,
}

impl Filter {
    pub fn parse(s: Option<&str>) -> Result<Filter> {
        Ok(match s.map(str::trim).unwrap_or("") {
            "" | "alle" | "all" => Filter::All,
            "ohne_preis" | "missing_price" => Filter::MissingPrice,
            "nicht_gezaehlt" | "not_counted" => Filter::NotCounted,
            other => return Err(super::invalid(format!("Unbekannter Filter „{other}“ (ohne_preis, nicht_gezaehlt)"))),
        })
    }
}

/// The inventory list: places, totals per box and overall (of the places shown).
#[derive(Debug, Clone, Serialize)]
pub struct Inventory {
    pub plaetze: Vec<PlaceValue>,
    pub kisten: Vec<BoxTotals>,
    pub summe: Totals,
}

/// Checks a cutoff date (`YYYY-MM-DD`).
pub fn parse_since(s: Option<&str>) -> Result<Option<String>> {
    match s.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(d) => chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d")
            .map(|d| Some(d.format("%Y-%m-%d").to_string()))
            .map_err(|_| super::invalid(format!("Ungültiges Datum „{d}“ (JJJJ-MM-TT)"))),
    }
}

pub async fn inventory(db: &Db, scope: Scope, filter: Filter, since: Option<&str>) -> Result<Inventory> {
    let mut plaetze = place_values(db, scope).await?;
    match filter {
        Filter::All => {}
        Filter::MissingPrice => plaetze.retain(PlaceValue::missing_price),
        Filter::NotCounted => plaetze.retain(|p| p.not_counted(since)),
    }
    let kisten = box_totals(&plaetze);
    let summe = Totals::of(&plaetze);
    Ok(Inventory { plaetze, kisten, summe })
}

/// German number: decimal comma, no thousands separator (for CSV).
fn de_num(v: f64, decimals: usize) -> String {
    format!("{v:.decimals$}").replace('.', ",")
}

fn de_qty(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.replace('.', ",")
}

/// A CSV field: quoted when it holds the separator, quotes or line breaks.
fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The inventory list as CSV for spreadsheets: semicolon separated, decimal
/// comma, UTF-8 with BOM, the overall total as last line.
pub fn inventory_csv(inv: &Inventory) -> String {
    let mut out = String::from("\u{feff}");
    out.push_str("Kiste;Fach;Bauteil;Variante;Gehäuse;Menge;Stückpreis;Preisquelle;Lieferant;Wert;Letzte Inventur\r\n");
    for p in &inv.plaetze {
        let quelle = match p.preis_quelle {
            "variante" => "Variante",
            "angebot" => "Angebot",
            _ => "ohne Preis",
        };
        let cells = [
            p.kiste.clone().unwrap_or_else(|| "ohne Kiste".into()),
            p.lagernr.clone().unwrap_or_default(),
            p.bauteil.clone().unwrap_or_default(),
            p.variante.clone().unwrap_or_default(),
            p.gehause.clone().unwrap_or_default(),
            de_qty(p.menge),
            p.preis_stueck.map(|v| de_num(v, 4)).unwrap_or_default(),
            quelle.to_string(),
            p.lieferant.clone().unwrap_or_default(),
            de_num(p.wert, 2),
            p.inventur.as_deref().and_then(|d| d.get(..10)).unwrap_or_default().to_string(),
        ];
        out.push_str(&cells.iter().map(|c| csv_field(c)).collect::<Vec<_>>().join(";"));
        out.push_str("\r\n");
    }
    out.push_str(&format!(";;Summe;;;{};;;;{};\r\n", de_qty(inv.summe.stueck), de_num(inv.summe.wert, 2)));
    out
}

/// Value of the whole stock (or one box) for the overview and the AI.
#[derive(Debug, Clone, Serialize)]
pub struct StockValue {
    #[serde(flatten)]
    pub summe: Totals,
    pub kisten: Vec<BoxTotals>,
    /// places with stock but no price (at most `limit`)
    pub ohne_preis: Vec<PlaceValue>,
    pub ohne_preis_gesamt: usize,
}

pub async fn stock_value(db: &Db, scope: Scope, limit: usize) -> Result<StockValue> {
    let places = place_values(db, scope).await?;
    let summe = Totals::of(&places);
    let kisten = box_totals(&places);
    let missing: Vec<PlaceValue> = places.into_iter().filter(PlaceValue::missing_price).collect();
    let ohne_preis_gesamt = missing.len();
    Ok(StockValue { summe, kisten, ohne_preis: missing.into_iter().take(limit).collect(), ohne_preis_gesamt })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data;
    use crate::db::crud;
    use crate::domain::stock::{self, Booking};
    use crate::domain::Actor;

    async fn setup() -> (tempfile::TempDir, Db, Actor) {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::test_db(dir.path()).await;
        (dir, db, Actor::new("tester"))
    }

    async fn ins(db: &Db, actor: &Actor, table: &str, d: crud::Data) -> i64 {
        let mut tx = db.begin(&actor.user).await.unwrap();
        let id = crud::insert(&mut tx, table, &d).await.unwrap();
        tx.commit().await.unwrap();
        id
    }

    /// part + variant (with `epreis`) + storage place in `kiste` with `menge`
    async fn place(db: &Db, actor: &Actor, name: &str, epreis: Option<f64>, kiste: Option<i64>, lagernr: &str, menge: f64) -> (i64, i64) {
        let b = ins(db, actor, "bauteil", data! {"bezeichnung" => name, "tree_typ_id" => 1}).await;
        let mut v = data! {"bauteil_id" => b, "bezeichnung" => format!("{name}-V")};
        if let Some(p) = epreis {
            v.insert("epreis".into(), Value::Float(p));
        }
        let v = ins(db, actor, "bauteilvariante", v).await;
        let mut k = data! {"bauteil_id" => b, "bauteilvariante_id" => v, "lagernr" => lagernr, "menge" => 0.0};
        if let Some(x) = kiste {
            k.insert("kiste_id".into(), Value::Int(x));
        }
        let k = ins(db, actor, "bauteilkiste", k).await;
        if menge > 0.0 {
            stock::book(db, actor, &Booking { bauteilkiste_id: Some(k), delta: menge, reason: Some("Zugang".into()), ..Default::default() }).await.unwrap();
        }
        (v, k)
    }

    async fn offer(db: &Db, actor: &Actor, variant: i64, adr: i64, epreis: f64, vpe: f64, rabatt: Option<f64>, ab: f64) {
        let b = crud::get(db, "bauteilvariante", variant).await.unwrap().unwrap().int("bauteil_id").unwrap();
        let mut d = data! {"bauteil_id" => b, "bauteilvariante_id" => variant, "adr_id" => adr, "epreis" => epreis, "vpemenge" => vpe, "epmenge" => ab};
        if let Some(r) = rabatt {
            d.insert("rabatt".into(), Value::Float(r));
        }
        ins(db, actor, "bauteiladr", d).await;
    }

    fn by_id(v: &[PlaceValue], id: i64) -> &PlaceValue {
        v.iter().find(|p| p.bauteilkiste_id == id).unwrap()
    }

    #[tokio::test]
    async fn prices_values_and_totals() {
        let (_dir, db, actor) = setup().await;
        let reichelt = ins(&db, &actor, "adr", data! {"bezeichnung" => "Reichelt", "lieferant" => 1}).await;
        let mouser = ins(&db, &actor, "adr", data! {"bezeichnung" => "Mouser", "lieferant" => 1, "rabatt" => 10.0}).await;
        let gesperrt = ins(&db, &actor, "adr", data! {"bezeichnung" => "Alt", "lieferant" => 1, "gesperrt" => 1}).await;
        let k1 = ins(&db, &actor, "kiste", data! {"bezeichnung" => "A-Kiste"}).await;
        let k2 = ins(&db, &actor, "kiste", data! {"bezeichnung" => "B-Kiste"}).await;

        // variant price wins over a cheaper offer
        let (v1, p1) = place(&db, &actor, "R1", Some(0.5), Some(k1), "1", 10.0).await;
        offer(&db, &actor, v1, reichelt, 0.01, 1.0, None, 1.0).await;
        // offer price per pack divided by the pack size; the cheapest per piece wins
        let (v2, p2) = place(&db, &actor, "C1", None, Some(k1), "2", 100.0).await;
        offer(&db, &actor, v2, reichelt, 2.0, 100.0, None, 1.0).await; // 0.02 / piece
        offer(&db, &actor, v2, mouser, 3.0, 1.0, None, 1.0).await; // 2.70 / piece
        // supplier discount applies, the blocked supplier's offer does not count
        let (v3, p3) = place(&db, &actor, "IC1", Some(0.0), Some(k2), "", 4.0).await;
        offer(&db, &actor, v3, mouser, 10.0, 1.0, None, 1.0).await; // 9.00 after 10 %
        offer(&db, &actor, v3, gesperrt, 1.0, 1.0, None, 1.0).await;
        // tier above the quantity: not used while a lower tier applies
        let (v4, p4) = place(&db, &actor, "D1", None, Some(k2), "3", 5.0).await;
        offer(&db, &actor, v4, reichelt, 0.10, 1.0, None, 1.0).await;
        offer(&db, &actor, v4, mouser, 0.01, 1.0, Some(0.0), 1000.0).await;
        // no price at all
        let (_v5, p5) = place(&db, &actor, "X1", None, Some(k2), "4", 7.0).await;
        // place without stock and without box
        let (_v6, p6) = place(&db, &actor, "Leer", None, None, "", 0.0).await;

        let all = place_values(&db, Scope::All).await.unwrap();
        assert_eq!(all.len(), 6);
        let a = by_id(&all, p1);
        assert_eq!((a.preis_stueck, a.preis_quelle, a.wert), (Some(0.5), "variante", 5.0));
        let b = by_id(&all, p2);
        assert_eq!((b.preis_stueck, b.preis_quelle, b.lieferant.as_deref()), (Some(0.02), "angebot", Some("Reichelt")));
        assert!((b.wert - 2.0).abs() < 1e-9);
        let c = by_id(&all, p3);
        assert_eq!((c.preis_quelle, c.lieferant.as_deref()), ("angebot", Some("Mouser")));
        assert!((c.preis_stueck.unwrap() - 9.0).abs() < 1e-9, "{c:?}");
        let d = by_id(&all, p4);
        assert_eq!((d.preis_stueck, d.lieferant.as_deref()), (Some(0.10), Some("Reichelt")));
        let e = by_id(&all, p5);
        assert_eq!((e.preis_stueck, e.preis_quelle, e.wert), (None, "keine", 0.0));
        assert!(e.missing_price());
        assert!(!by_id(&all, p6).missing_price(), "no stock: not missing a price");
        // ordered by box name, places without box last
        assert_eq!(all.first().unwrap().kiste.as_deref(), Some("A-Kiste"));
        assert_eq!(all.last().unwrap().bauteilkiste_id, p6);

        let t = Totals::of(&all);
        assert_eq!((t.plaetze, t.plaetze_bepreist), (5, 4));
        assert_eq!((t.stueck, t.stueck_bepreist), (126.0, 119.0));
        assert!((t.wert - (5.0 + 2.0 + 36.0 + 0.5)).abs() < 1e-9, "{t:?}");
        assert!((t.abdeckung - 119.0 / 126.0).abs() < 1e-9);

        let boxes = box_totals(&all);
        assert_eq!(boxes.len(), 3);
        assert_eq!((boxes[0].kiste_id, boxes[0].summe.wert), (Some(k1), 7.0));
        assert_eq!(boxes[1].summe.plaetze_bepreist, 2);
        assert_eq!(boxes[2].kiste_id, None);

        // one box only; box 0 = without box
        let only = place_values(&db, Scope::Box(k1)).await.unwrap();
        assert_eq!(only.iter().map(|p| p.bauteilkiste_id).collect::<Vec<_>>(), vec![p1, p2]);
        assert_eq!(place_values(&db, Scope::Box(0)).await.unwrap().len(), 1);

        let sv = stock_value(&db, Scope::All, 10).await.unwrap();
        assert_eq!(sv.ohne_preis_gesamt, 1);
        assert_eq!(sv.ohne_preis[0].bauteilkiste_id, p5);
        assert_eq!(sv.summe, t);

        // box contents and the box list carry the same values
        let contents = crate::domain::misc::box_contents(&db, Some(k1)).await.unwrap();
        let c2 = contents.iter().find(|r| r.int("id") == Some(p2)).unwrap();
        assert_eq!((c2.float("preis_stueck"), c2.text("preis_quelle").as_deref(), c2.text("lieferant").as_deref()), (Some(0.02), Some("angebot"), Some("Reichelt")));
        assert!((c2.float("wert").unwrap() - 2.0).abs() < 1e-9);
        let without = crate::domain::misc::box_contents(&db, None).await.unwrap();
        assert_eq!(without[0].text("preis_quelle").as_deref(), Some("keine"));
        let list = crate::domain::misc::boxes(&db).await.unwrap();
        let b2 = list.iter().find(|r| r.int("id") == Some(k2)).unwrap();
        assert_eq!((b2.int("plaetze_bestand"), b2.int("plaetze_bepreist")), (Some(3), Some(2)));
        assert!((b2.float("wert").unwrap() - 36.5).abs() < 1e-9);

        // the overview uses the same computation
        let o = crate::domain::misc::overview(&db).await.unwrap();
        assert!((o.lagerwert - t.wert).abs() < 1e-9);
        assert!((o.lagerwert_abdeckung - t.abdeckung).abs() < 1e-9);
    }

    #[tokio::test]
    async fn inventory_dates_and_filters() {
        let (_dir, db, actor) = setup().await;
        let k = ins(&db, &actor, "kiste", data! {"bezeichnung" => "Kiste"}).await;
        let (_, a) = place(&db, &actor, "A", Some(1.0), Some(k), "1", 3.0).await;
        let (_, b) = place(&db, &actor, "B", None, Some(k), "2", 2.0).await;
        // a count that changes the stock, one with own reason, one that confirms it
        stock::set_count(&db, &actor, a, 5.0, None).await.unwrap();
        stock::set_count(&db, &actor, a, 5.0, Some("Jahresinventur".into())).await.unwrap();
        let journal = db.query("SELECT Grund AS grund, PMMenge AS d FROM bauteilbewegung WHERE BauteilKiste_ID = ? ORDER BY ID", &[Value::Int(a)]).await.unwrap();
        let reasons: Vec<_> = journal.iter().map(|r| r.text("grund").unwrap_or_default()).collect();
        assert_eq!(reasons, vec!["Zugang", "Inventur", "Inventur: Jahresinventur"]);
        assert_eq!(journal[2].float("d"), Some(0.0), "confirmed count journaled with 0");
        // an older count of b (dated back)
        stock::set_count(&db, &actor, b, 2.0, None).await.unwrap();
        let mut tx = db.begin(&actor.user).await.unwrap();
        tx.execute("UPDATE bauteilbewegung SET Datum = '2020-01-02 10:00:00.000' WHERE BauteilKiste_ID = ? AND Grund = 'Inventur'", &[Value::Int(b)]).await.unwrap();
        tx.commit().await.unwrap();

        let all = place_values(&db, Scope::All).await.unwrap();
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        assert!(by_id(&all, a).inventur.as_deref().is_some_and(|d| d.starts_with(&today)), "{:?}", by_id(&all, a).inventur);
        assert_eq!(by_id(&all, b).inventur.as_deref(), Some("2020-01-02 10:00:00.000"));

        let inv = inventory(&db, Scope::All, Filter::NotCounted, Some("2024-01-01")).await.unwrap();
        assert_eq!(inv.plaetze.iter().map(|p| p.bauteilkiste_id).collect::<Vec<_>>(), vec![b]);
        assert!(inventory(&db, Scope::All, Filter::NotCounted, None).await.unwrap().plaetze.is_empty());
        let inv = inventory(&db, Scope::Box(k), Filter::MissingPrice, None).await.unwrap();
        assert_eq!(inv.plaetze.len(), 1);
        assert_eq!((inv.summe.stueck, inv.summe.wert, inv.summe.abdeckung), (2.0, 0.0, 0.0));

        let csv = inventory_csv(&inventory(&db, Scope::All, Filter::All, None).await.unwrap());
        let lines: Vec<&str> = csv.lines().collect();
        assert!(lines[0].starts_with("\u{feff}Kiste;Fach;Bauteil"));
        assert_eq!(lines[1], format!("Kiste;1;A;A-V;;5;1,0000;Variante;;5,00;{today}"));
        assert_eq!(lines[2], "Kiste;2;B;B-V;;2;;ohne Preis;;0,00;2020-01-02");
        assert_eq!(lines[3], ";;Summe;;;7;;;;5,00;");

        assert!(Filter::parse(Some("quatsch")).is_err());
        assert!(parse_since(Some("2024-13-01")).is_err());
        assert_eq!(parse_since(Some(" 2024-02-01 ")).unwrap().as_deref(), Some("2024-02-01"));
    }

    #[test]
    fn csv_quotes_separator() {
        assert_eq!(csv_field("a;b"), "\"a;b\"");
        assert_eq!(csv_field("5\" Disk"), "\"5\"\" Disk\"");
        assert_eq!(de_qty(2.5), "2,5");
        assert_eq!(de_qty(1000.0), "1000");
    }
}
