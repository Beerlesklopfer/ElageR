// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Compartment grid of a box: blocked and joined compartments (ElageR
//! extension v6, table `elager_fachraster`, at most one row per box).
//!
//! The grid itself comes from `kiste.Groesse` ("8x6 …" = 8 columns × 6 rows),
//! its compartments numbered row by row from the top left (01, 02 …). A
//! blocked compartment (e.g. where the handle is) keeps its number but holds
//! nothing. A join is a rectangle of compartments from its top left `a` to its
//! bottom right `b` (movable dividers): it is one compartment numbered `a`, the
//! numbers of the others are not used. A split compartment (drawers with a
//! divider, front/back) holds two places, `15v` (vorne) and `15h` (hinten).
//! Stored readable: `Gesperrt` "44 45 46", `Verbunden` "3-4 11-13", `Geteilt` "15 16".

use super::{conflict, invalid, not_found, Actor};
use crate::db::{crud, Db, Row, RowExt, Tx, Value};
use anyhow::Result;
use serde::{Deserialize, Serialize};

pub const TABLE: &str = "elager_fachraster";

/// Largest number of columns or rows taken as a compartment grid.
pub const MAX_SIDE: u32 = 100;

/// Columns × rows of a box, from the bare "C x R" in `Groesse` (as
/// `frontend/src/lib/boxsize.js`: no decimals, no third dimension, no unit).
pub fn grid_of(groesse: &str) -> Option<(u32, u32)> {
    let c: Vec<char> = groesse.chars().collect();
    let is_x = |ch: char| matches!(ch, 'x' | 'X' | '×' | '*');
    let digits = |mut i: usize| {
        let s = i;
        while i < c.len() && c[i].is_ascii_digit() {
            i += 1;
        }
        (s, i)
    };
    let skip_ws = |mut i: usize| {
        while i < c.len() && c[i].is_whitespace() {
            i += 1;
        }
        i
    };
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() || (i > 0 && c[i - 1].is_ascii_digit()) {
            i += 1;
            continue;
        }
        // not a decimal part ("1,5x…") and no earlier dimension ("2x3x4")
        let before = c[..i].iter().rev().skip_while(|ch| ch.is_whitespace()).copied().next();
        let decimal = i >= 2 && matches!(c[i - 1], '.' | ',') && c[i - 2].is_ascii_digit();
        let (a0, a1) = digits(i);
        let j = skip_ws(a1);
        if decimal || before.is_some_and(is_x) || j >= c.len() || !is_x(c[j]) {
            i = a1;
            continue;
        }
        let k = skip_ws(j + 1);
        let (b0, b1) = digits(k);
        if b0 == b1 {
            i = a1;
            continue;
        }
        // nothing that makes it a measure: decimals, a third dimension, a unit
        let after = skip_ws(b1);
        let rest: String = c[after.min(c.len())..].iter().take(3).collect::<String>().to_lowercase();
        let unit = ["mm", "cm", "m"].iter().any(|u| {
            rest.starts_with(u) && !rest[u.len()..].chars().next().is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        });
        let frac = b1 + 1 < c.len() && matches!(c[b1], '.' | ',') && c[b1 + 1].is_ascii_digit();
        let third = after < c.len() && is_x(c[after]) && c.get(skip_ws(after + 1)).is_some_and(|ch| ch.is_ascii_digit());
        if unit || frac || third {
            i = b1;
            continue;
        }
        let cols: u32 = c[a0..a1].iter().collect::<String>().parse().ok()?;
        let rows: u32 = c[b0..b1].iter().collect::<String>().parse().ok()?;
        // the browser draws up to 20 × 40; larger numbers are no compartment grid
        return (cols > 0 && rows > 0 && cols <= MAX_SIDE && rows <= MAX_SIDE).then_some((cols, rows));
    }
    None
}

/// Blocked compartments and joins of one box.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Layout {
    pub gesperrt: Vec<u32>,
    /// (top left, bottom right) compartment numbers
    pub verbunden: Vec<(u32, u32)>,
    /// split front/back: places `<nr>v` and `<nr>h`
    pub geteilt: Vec<u32>,
}

/// What a compartment number is in a layout.
#[derive(Debug, PartialEq, Eq)]
pub enum Cell {
    Free,
    Blocked,
    /// part of the join numbered `.0`, not its first compartment
    Covered(u32),
}

impl Layout {
    pub fn is_empty(&self) -> bool {
        self.gesperrt.is_empty() && self.verbunden.is_empty() && self.geteilt.is_empty()
    }

    /// Reads the stored texts ("44 45 46", "3-4 11-13", "15 16"); separators blanks, commas or semicolons.
    pub fn parse(gesperrt: Option<&str>, verbunden: Option<&str>, geteilt: Option<&str>) -> Result<Layout> {
        let parts = |s: Option<&str>| -> Vec<String> {
            s.unwrap_or("").split(|ch: char| ch.is_whitespace() || ch == ',' || ch == ';').filter(|p| !p.is_empty()).map(str::to_string).collect()
        };
        let num = |p: &str| -> Result<u32> {
            p.trim().parse::<u32>().ok().filter(|n| *n > 0).ok_or_else(|| invalid(format!("„{p}“ ist keine Fachnummer")))
        };
        let mut l = Layout::default();
        for p in parts(gesperrt) {
            // "44-46" for a row of blocked compartments is allowed
            match p.split_once('-') {
                Some((a, b)) => {
                    let (a, b) = (num(a)?, num(b)?);
                    if b < a || b - a > 1000 {
                        return Err(invalid(format!("„{p}“ ist kein Bereich von Fächern")));
                    }
                    l.gesperrt.extend(a..=b);
                }
                None => l.gesperrt.push(num(&p)?),
            }
        }
        for p in parts(verbunden) {
            let (a, b) = p.split_once('-').ok_or_else(|| invalid(format!("Verbindung „{p}“: erwartet „von-bis“, z. B. 3-4")))?;
            l.verbunden.push((num(a)?, num(b)?));
        }
        for p in parts(geteilt) {
            l.geteilt.push(num(&p)?);
        }
        l.gesperrt.sort_unstable();
        l.gesperrt.dedup();
        l.verbunden.sort_unstable();
        l.geteilt.sort_unstable();
        l.geteilt.dedup();
        Ok(l)
    }

    /// Blocked compartments, runs as ranges ("44-46 48").
    pub fn gesperrt_text(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut i = 0;
        while i < self.gesperrt.len() {
            let mut j = i;
            while j + 1 < self.gesperrt.len() && self.gesperrt[j + 1] == self.gesperrt[j] + 1 {
                j += 1;
            }
            out.push(if j > i { format!("{}-{}", self.gesperrt[i], self.gesperrt[j]) } else { self.gesperrt[i].to_string() });
            i = j + 1;
        }
        out.join(" ")
    }

    pub fn verbunden_text(&self) -> String {
        self.verbunden.iter().map(|(a, b)| format!("{a}-{b}")).collect::<Vec<_>>().join(" ")
    }

    pub fn geteilt_text(&self) -> String {
        self.geteilt.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
    }

    /// The compartments of the join `a`–`b` in a grid of `cols` columns.
    fn members(a: u32, b: u32, cols: u32) -> impl Iterator<Item = u32> {
        let (ra, ca, rb, cb) = ((a - 1) / cols, (a - 1) % cols, (b - 1) / cols, (b - 1) % cols);
        (ra..=rb).flat_map(move |r| (ca..=cb).map(move |c| r * cols + c + 1))
    }

    /// Checks the layout against the grid (`cols` × `rows`): numbers inside it,
    /// joins proper rectangles of at least two compartments, nothing twice.
    pub fn check(&self, cols: u32, rows: u32) -> Result<()> {
        let n = cols * rows;
        let mut used = vec![0u8; n as usize + 1];
        for &g in &self.gesperrt {
            if g > n {
                return Err(invalid(format!("Fach {g} gibt es nicht: die Kiste hat {cols} × {rows} = {n} Fächer")));
            }
            used[g as usize] = 1;
        }
        for &(a, b) in &self.verbunden {
            for x in [a, b] {
                if x > n {
                    return Err(invalid(format!("Fach {x} gibt es nicht: die Kiste hat {cols} × {rows} = {n} Fächer")));
                }
            }
            if b <= a || (b - 1) % cols < (a - 1) % cols {
                return Err(invalid(format!("Verbindung {a}-{b}: von links oben nach rechts unten angeben (erstes Fach zuerst)")));
            }
            for m in Self::members(a, b, cols) {
                match used[m as usize] {
                    0 => used[m as usize] = 2,
                    1 => return Err(invalid(format!("Fach {m} ist gesperrt und kann nicht zu {a}-{b} gehören"))),
                    _ => return Err(invalid(format!("Fach {m} gehört zu zwei Verbindungen"))),
                }
            }
        }
        for &t in &self.geteilt {
            if t > n {
                return Err(invalid(format!("Fach {t} gibt es nicht: die Kiste hat {cols} × {rows} = {n} Fächer")));
            }
            match self.cell(t, cols) {
                Cell::Blocked => return Err(invalid(format!("Fach {t} ist gesperrt und kann nicht geteilt werden"))),
                Cell::Covered(a) => return Err(invalid(format!("Fach {t} gehört zum verbundenen Fach {a}: dieses teilen"))),
                Cell::Free => {}
            }
        }
        Ok(())
    }

    /// What compartment `nr` is (the layout checked against `cols`).
    pub fn cell(&self, nr: u32, cols: u32) -> Cell {
        if self.gesperrt.contains(&nr) {
            return Cell::Blocked;
        }
        for &(a, b) in &self.verbunden {
            if nr != a && Self::members(a, b, cols).any(|m| m == nr) {
                return Cell::Covered(a);
            }
        }
        Cell::Free
    }
}

/// Compartment number and half of a `Lagernr` ("07" → (7, None), "15v" →
/// (15, Some('v')), v = vorne, h = hinten); other texts are not grid compartments.
pub fn fach_nr(lagernr: &str) -> Option<(u32, Option<char>)> {
    let t = lagernr.trim();
    let (num, half) = match t.chars().last()?.to_ascii_lowercase() {
        c @ ('v' | 'h') => (t[..t.len() - 1].trim_end(), Some(c)),
        _ => (t, None),
    };
    if num.is_empty() || !num.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((num.parse().ok()?, half))
}

/// Why `lagernr` cannot hold anything in the layout, if so.
fn refusal(l: &Layout, cols: u32, lagernr: &str) -> Option<String> {
    let (nr, half) = fach_nr(lagernr)?;
    let f = lagernr.trim();
    match l.cell(nr, cols) {
        Cell::Blocked => return Some(format!("Fach {f} ist gesperrt")),
        Cell::Covered(a) => return Some(format!("Fach {f} gehört zum verbundenen Fach {a:02}")),
        Cell::Free => {}
    }
    match (l.geteilt.contains(&nr), half) {
        (true, None) => Some(format!("Fach {f} ist geteilt: vorne ({f}v) oder hinten ({f}h) angeben")),
        (false, Some(_)) => Some(format!("Fach {nr:02} ist nicht vorne/hinten geteilt")),
        _ => None,
    }
}

/// The layout row of box `kiste` (its IDGUID `guid`): a row of an earlier box
/// with this ID (deleted outside ElageR) does not count.
fn own<'a>(rows: &'a [Row], guid: &Option<String>) -> Option<&'a Row> {
    rows.iter().find(|r| r.text("kiste_guid").is_none() || r.text("kiste_guid") == *guid)
}

/// Layout and columns of box `kiste_id` inside a transaction (None: no
/// extension table, no grid in Groesse or nothing blocked or joined).
pub async fn load_tx(tx: &mut Tx, kiste_id: i64) -> Result<Option<(Layout, u32)>> {
    if !tx.schema.has_table(TABLE) {
        return Ok(None);
    }
    let Some(k) = crud::get_tx(tx, "kiste", kiste_id).await? else { return Ok(None) };
    let Some((cols, _)) = k.text("groesse").as_deref().and_then(grid_of) else { return Ok(None) };
    let rows = tx.query(&format!("SELECT * FROM {TABLE} WHERE Kiste_ID = ?"), &[Value::Int(kiste_id)]).await?;
    let Some(r) = own(&rows, &k.text("idguid")) else { return Ok(None) };
    // a stored layout that no longer parses blocks nothing rather than everything
    let l = Layout::parse(r.text("gesperrt").as_deref(), r.text("verbunden").as_deref(), r.text("geteilt").as_deref()).unwrap_or_default();
    Ok((!l.is_empty()).then_some((l, cols)))
}

/// Refuses a storage place in a blocked compartment or in a joined one other
/// than its first (called with the box locked).
pub async fn check_place(tx: &mut Tx, kiste_id: i64, lagernr: Option<&str>) -> Result<()> {
    let Some(f) = lagernr else { return Ok(()) };
    if let Some((l, cols)) = load_tx(tx, kiste_id).await? {
        if let Some(why) = refusal(&l, cols, f) {
            return Err(invalid(why));
        }
    }
    Ok(())
}

/// Input of [`save`]: the texts as stored ("44-46", "3-4 11-13", "15 16"); an
/// empty text clears that part, a missing one keeps it as stored. The box's
/// kind (`elager_kistenart`, extension v7): missing keeps it, null clears it.
#[derive(Debug, Default, Deserialize)]
pub struct LayoutInput {
    pub gesperrt: Option<String>,
    pub verbunden: Option<String>,
    pub geteilt: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub kistenart_id: Option<Option<i64>>,
}

/// A field given (also as null) is `Some`, a missing one `None`.
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Option<i64>>, D::Error> {
    Ok(Some(Option::<i64>::deserialize(d)?))
}

/// The kind kept with the layout: the one given, else the stored one; checked to exist.
async fn kind_of(tx: &mut Tx, input: &LayoutInput, stored: Option<&Row>) -> Result<Option<i64>> {
    let kind = match input.kistenart_id {
        Some(k) => k.filter(|k| *k > 0),
        // the stored kind is kept only while it exists (a deleted kind leaves
        // no dangling reference behind on the next save)
        None => match stored.and_then(|r| r.int("kistenart_id")).filter(|k| *k > 0) {
            Some(k) if tx.schema.has_table(KINDS) => crud::lock_ref(tx, KINDS, k).await?.map(|_| k),
            _ => None,
        },
    };
    if input.kistenart_id.is_some_and(|k| k.is_some_and(|k| k > 0)) {
        if !tx.schema.has_col(TABLE, "Kistenart_ID") || !tx.schema.has_table(KINDS) {
            return Err(invalid("Kistenarten gibt es erst mit der ElageR-Erweiterung v7 (Server neu starten)"));
        }
        let k = kind.unwrap_or(0);
        // share-locked: the kind cannot be deleted under the reference
        if crud::lock_ref(tx, KINDS, k).await?.is_none() {
            return Err(not_found(format!("Kistenart #{k} nicht gefunden")));
        }
    }
    Ok(kind)
}

/// Kinds of boxes (extension v7): compartments and inner size of the lid.
pub const KINDS: &str = "elager_kistenart";

/// Sets the blocked, joined and split compartments of box `kiste_id` (the
/// parts given replace the stored ones; all empty removes the row). The box must have a grid in Groesse; no
/// storage place may lie in a compartment that becomes blocked or covered.
pub async fn save(db: &Db, actor: &Actor, kiste_id: i64, input: &LayoutInput) -> Result<Layout> {
    if !db.schema().await.has_table(TABLE) {
        return Err(invalid(format!("Die Tabelle {TABLE} fehlt (ElageR-Erweiterung v6 nicht installiert)")));
    }
    let mut tx = db.begin(&actor.user).await?;
    // exclusive: no storage place is created in the box while its layout changes
    let k = crud::lock_row(&mut tx, "kiste", kiste_id).await?.ok_or_else(|| not_found(format!("Kiste #{kiste_id} nicht gefunden")))?;
    let guid = k.text("idguid");
    let rows = crud::lock_where(&mut tx, TABLE, "Kiste_ID = ?", &[Value::Int(kiste_id)]).await?;
    // parts not given stay as stored
    let stored = own(&rows, &guid);
    let part = |given: &Option<String>, col: &str| given.clone().or_else(|| stored.and_then(|r| r.text(col)));
    let l = Layout::parse(
        part(&input.gesperrt, "gesperrt").as_deref(),
        part(&input.verbunden, "verbunden").as_deref(),
        part(&input.geteilt, "geteilt").as_deref(),
    )?;
    if !l.is_empty() {
        let Some((cols, nrows)) = k.text("groesse").as_deref().and_then(grid_of) else {
            return Err(invalid("Die Kiste hat kein Fachraster: zuerst in der Größe Spalten × Reihen angeben, z. B. „8x6“"));
        };
        if let Err(e) = l.check(cols, nrows) {
            // the hint only when the parts given alone would fit: then the stored rest is the cause
            let kept = [&input.gesperrt, &input.verbunden, &input.geteilt].iter().any(|p| p.is_none())
                && stored.is_some()
                && Layout::parse(input.gesperrt.as_deref(), input.verbunden.as_deref(), input.geteilt.as_deref()).is_ok_and(|g| g.check(cols, nrows).is_ok());
            return Err(if kept { invalid(format!("{e} (gespeichertes Raster passt nicht mehr zur Größe: den Teil neu angeben oder mit leerem Text löschen)")) } else { e });
        }
        let places = tx
            .query(
                "SELECT k.Lagernr, b.Bezeichnung AS bauteil FROM bauteilkiste k LEFT JOIN bauteil b ON b.ID = k.Bauteil_ID WHERE k.Kiste_ID = ?",
                &[Value::Int(kiste_id)],
            )
            .await?;
        for p in &places {
            if let Some(why) = p.text("lagernr").and_then(|f| refusal(&l, cols, &f)) {
                let what = p.text("bauteil").unwrap_or_else(|| "ein Lagerplatz".into());
                return Err(conflict(format!("{why}, liegt dort aber schon: {what}")));
            }
        }
    }
    let kind = kind_of(&mut tx, input, stored).await?;
    let mut current = None;
    for r in &rows {
        let Some(id) = r.int("id") else { continue };
        if current.is_none() && own(std::slice::from_ref(r), &guid).is_some() {
            current = Some(id);
        } else {
            crud::delete(&mut tx, TABLE, id).await?;
        }
    }
    for (s, max, what) in [(l.gesperrt_text(), 1000, "Gesperrt"), (l.verbunden_text(), 2000, "Verbunden"), (l.geteilt_text(), 1000, "Geteilt")] {
        if s.len() > max {
            return Err(invalid(format!("Raster zu lang: „{what}“ hat {} Zeichen, höchstens {max} passen", s.len())));
        }
    }
    let text = |s: String| if s.is_empty() { Value::Null } else { Value::Text(s) };
    let mut d = crud::Data::new();
    d.insert("gesperrt".into(), text(l.gesperrt_text()));
    d.insert("verbunden".into(), text(l.verbunden_text()));
    d.insert("geteilt".into(), text(l.geteilt_text()));
    if tx.schema.has_col(TABLE, "Kistenart_ID") {
        d.insert("kistenart_id".into(), kind.map(Value::Int).unwrap_or_else(|| tx.schema.coerce(TABLE, "kistenart_id", Value::Null)));
    }
    // the row stays while it holds a layout or the box's kind
    match (current, l.is_empty() && kind.is_none()) {
        (Some(id), true) => {
            crud::delete(&mut tx, TABLE, id).await?;
        }
        (Some(id), false) => {
            d.insert("kiste_guid".into(), guid.map(Value::Text).unwrap_or(Value::Null));
            crud::update(&mut tx, TABLE, id, &d).await?;
        }
        (None, false) => {
            d.insert("kiste_id".into(), Value::Int(kiste_id));
            d.insert("kiste_guid".into(), guid.map(Value::Text).unwrap_or(Value::Null));
            crud::insert(&mut tx, TABLE, &d).await?;
        }
        (None, true) => {}
    }
    tx.commit().await?;
    Ok(l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_from_size_text() {
        assert_eq!(grid_of("8x6 + 2 Fächer"), Some((8, 6)));
        assert_eq!(grid_of("5*5 + 2 Fächer"), Some((5, 5)));
        assert_eq!(grid_of("5x10 Einschübe, 300x525 mm"), Some((5, 10)));
        assert_eq!(grid_of("Fächer 2 × 4"), Some((2, 4)));
        assert_eq!(grid_of("300x525 mm"), None);
        assert_eq!(grid_of("1,5x3"), None);
        assert_eq!(grid_of("2x3x4"), None);
        assert_eq!(grid_of("2x4"), Some((2, 4)));
        assert_eq!(grid_of("180x150x36 mm, 2x4"), Some((2, 4)));
        assert_eq!(grid_of(""), None);
        assert_eq!(grid_of("8x6 Möbelgriff"), None);
        assert_eq!(grid_of("8x6 m_"), Some((8, 6)));
        assert_eq!(grid_of("70000x70000"), None);
    }

    #[test]
    fn layout_parse_check_and_cells() {
        let l = Layout::parse(Some("46 44-45"), Some("11-13, 3-4 23-24"), Some("16 15")).unwrap();
        assert_eq!(l.gesperrt, [44, 45, 46]);
        assert_eq!(l.verbunden, [(3, 4), (11, 13), (23, 24)]);
        assert_eq!((l.gesperrt_text().as_str(), l.verbunden_text().as_str()), ("44-46", "3-4 11-13 23-24"));
        assert_eq!(Layout { gesperrt: vec![1, 3, 4, 5, 9], ..Layout::default() }.gesperrt_text(), "1 3-5 9");
        l.check(8, 6).unwrap();
        assert_eq!(l.cell(44, 8), Cell::Blocked);
        assert_eq!(l.cell(12, 8), Cell::Covered(11));
        assert_eq!(l.cell(11, 8), Cell::Free);
        assert_eq!(l.cell(10, 8), Cell::Free);
        // a block over two rows: 1-10 in 8 columns is 1, 2, 9, 10
        let r = Layout::parse(None, Some("1-10"), None).unwrap();
        r.check(8, 6).unwrap();
        assert_eq!(r.cell(9, 8), Cell::Covered(1));
        assert_eq!(r.cell(3, 8), Cell::Free);
        for (g, v, msg) in [
            ("49", "", "gibt es nicht"),
            ("", "4-3", "links oben"),
            ("", "4-11", "links oben"), // column 3 is left of column 4
            ("", "5-5", "links oben"),
            ("12", "11-13", "gesperrt"),
            ("", "1-3 2-10", "zwei Verbindungen"),
        ] {
            let e = Layout::parse(Some(g), Some(v), None).unwrap().check(8, 6).unwrap_err().to_string();
            assert!(e.contains(msg), "{g}/{v}: {e}");
        }
        assert!(Layout::parse(Some("x"), None, None).is_err());
        assert!(Layout::parse(None, Some("3"), None).is_err());
        assert!(Layout::parse(Some("0"), None, None).is_err());
        assert_eq!(l.geteilt, [15, 16]);
        for (t, msg) in [("44", "gesperrt"), ("12", "verbundenen Fach 11"), ("49", "gibt es nicht")] {
            let e = Layout::parse(None, Some("11-13"), Some(t)).unwrap();
            let e = Layout { gesperrt: vec![44], ..e }.check(8, 6).unwrap_err().to_string();
            assert!(e.contains(msg), "{t}: {e}");
        }
        assert_eq!(fach_nr("15v"), Some((15, Some('v'))));
        assert_eq!(fach_nr(" 07 H"), Some((7, Some('h'))));
        assert_eq!(fach_nr("A1"), None);
        assert_eq!(fach_nr("v"), None);
        assert_eq!(refusal(&l, 8, "15").as_deref(), Some("Fach 15 ist geteilt: vorne (15v) oder hinten (15h) angeben"));
        assert_eq!(refusal(&l, 8, "15h"), None);
        assert_eq!(refusal(&l, 8, "14v").as_deref(), Some("Fach 14 ist nicht vorne/hinten geteilt"));
        assert_eq!(refusal(&l, 8, "45v").as_deref(), Some("Fach 45v ist gesperrt"));
        assert_eq!(refusal(&l, 8, "45").as_deref(), Some("Fach 45 ist gesperrt"));
        assert_eq!(refusal(&l, 8, "04").as_deref(), Some("Fach 04 gehört zum verbundenen Fach 03"));
        assert_eq!(refusal(&l, 8, "03"), None);
        assert_eq!(refusal(&l, 8, "A1"), None);
    }

    /// Saved per box, refused without grid or over a stock entry, places
    /// refused in blocked/covered compartments, removed with the box.
    #[tokio::test]
    async fn box_kind_set_kept_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::test_db(dir.path()).await;
        let actor = Actor::new("test");
        let gen = |t: &'static str, v: serde_json::Value| {
            let (db, actor) = (db.clone(), actor.clone());
            async move { super::super::misc::generic_save(&db, &actor, t, None, crud::data_from_json(&v).unwrap()).await.unwrap() }
        };
        let kind = gen(KINDS, serde_json::json!({"bezeichnung": "Sortimentskasten", "spalten": 4, "zeilen": 3, "deckel_breite": 120, "deckel_hoehe": 85})).await;
        let k = gen("kiste", serde_json::json!({"bezeichnung": "Kasten", "groesse": "4x3"})).await;
        let kind_of_box = || {
            let db = db.clone();
            async move { db.query(&format!("SELECT * FROM {TABLE} WHERE Kiste_ID = ?"), &[crate::db::Value::Int(k)]).await.unwrap().first().and_then(|r| r.int("kistenart_id")) }
        };
        let rows = || {
            let db = db.clone();
            async move { db.query(&format!("SELECT * FROM {TABLE}"), &[]).await.unwrap().len() }
        };
        // a kind alone keeps the row
        save(&db, &actor, k, &LayoutInput { kistenart_id: Some(Some(kind)), ..Default::default() }).await.unwrap();
        assert_eq!(kind_of_box().await, Some(kind));
        // a layout change leaves the kind as it is
        save(&db, &actor, k, &LayoutInput { gesperrt: Some("12".into()), ..Default::default() }).await.unwrap();
        assert_eq!(kind_of_box().await, Some(kind));
        // an unknown kind is refused, nothing changes
        let e = save(&db, &actor, k, &LayoutInput { kistenart_id: Some(Some(9999)), ..Default::default() }).await.unwrap_err().to_string();
        assert!(e.contains("9999"), "{e}");
        assert_eq!(kind_of_box().await, Some(kind));
        // counted with its box; a row of a box that is gone does not count
        let kinds = super::super::misc::box_kinds(&db).await.unwrap();
        assert_eq!(kinds[0].int("kisten"), Some(1));
        // cleared with the layout: the row goes
        save(&db, &actor, k, &LayoutInput { gesperrt: Some(String::new()), kistenart_id: Some(None), ..Default::default() }).await.unwrap();
        assert_eq!(rows().await, 0);
        // the boxes list carries kind and lid
        save(&db, &actor, k, &LayoutInput { kistenart_id: Some(Some(kind)), ..Default::default() }).await.unwrap();
        let bx = super::super::misc::boxes(&db).await.unwrap();
        let r = bx.iter().find(|r| r.int("id") == Some(k)).unwrap();
        assert_eq!((r.int("kistenart_id"), r.float("deckel_breite"), r.float("deckel_hoehe")), (Some(kind), Some(120.0), Some(85.0)));
        // in use: not deleted; a row left behind by a box EleLa deleted does not count
        let e = super::super::misc::generic_delete(&db, &actor, KINDS, kind).await.unwrap_err().to_string();
        assert!(e.contains("Kiste"), "{e}");
        let mut tx = db.begin("test").await.unwrap();
        crud::insert(&mut tx, TABLE, &crate::data! {"kiste_id" => 9999, "kistenart_id" => kind}).await.unwrap();
        tx.commit().await.unwrap();
        save(&db, &actor, k, &LayoutInput { kistenart_id: Some(None), ..Default::default() }).await.unwrap();
        assert_eq!(super::super::misc::box_kinds(&db).await.unwrap()[0].int("kisten"), Some(0));
        super::super::misc::generic_delete(&db, &actor, KINDS, kind).await.unwrap();
        // the row left behind no longer points at the deleted kind
        let left = db.query(&format!("SELECT * FROM {TABLE} WHERE Kiste_ID = 9999"), &[]).await.unwrap();
        assert_eq!(left[0].int("kistenart_id"), None);
    }

    #[tokio::test]
    async fn save_and_guard() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::test_db(dir.path()).await;
        for st in crate::db::ddl::raster_statements(db.backend) {
            let r = db.execute_raw(&st).await;
            assert!(r.is_ok() || st.starts_with(crate::db::ddl::TRY), "{st}: {r:?}");
        }
        db.reload_schema().await.unwrap();
        let actor = Actor::new("test");
        let gen = |t: &'static str, v: serde_json::Value| {
            let (db, actor) = (db.clone(), actor.clone());
            async move { super::super::misc::generic_save(&db, &actor, t, None, crud::data_from_json(&v).unwrap()).await.unwrap() }
        };
        let k = gen("kiste", serde_json::json!({"bezeichnung": "Koffer", "groesse": "8x6 + 2 Fächer"})).await;
        let ohne = gen("kiste", serde_json::json!({"bezeichnung": "Karton"})).await;
        let input = |g: &str, v: &str| LayoutInput { gesperrt: Some(g.into()), verbunden: Some(v.into()), geteilt: Some(String::new()), ..Default::default() };
        let e = save(&db, &actor, ohne, &input("1", "")).await.unwrap_err().to_string();
        assert!(e.contains("kein Fachraster"), "{e}");
        let l = save(&db, &actor, k, &input("44-46", "23-24")).await.unwrap();
        assert_eq!(l.gesperrt, [44, 45, 46]);
        // saved again: still one row
        save(&db, &actor, k, &input("44 45 46", "23-24 7-8")).await.unwrap();
        // a part not given stays: only the split changes
        let l = save(&db, &actor, k, &LayoutInput { geteilt: Some("9".into()), ..Default::default() }).await.unwrap();
        assert_eq!((l.gesperrt_text().as_str(), l.verbunden_text().as_str(), l.geteilt_text().as_str()), ("44-46", "7-8 23-24", "9"));
        save(&db, &actor, k, &LayoutInput { geteilt: Some(String::new()), ..Default::default() }).await.unwrap();
        let rows = db.query(&format!("SELECT * FROM {TABLE}"), &[]).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text("verbunden").as_deref(), Some("7-8 23-24"));

        // a storage place
        let mut tx = db.begin("test").await.unwrap();
        let typ = crud::insert(&mut tx, "tree_typ", &crate::data! {"bezeichnung" => "Anzeigen"}).await.unwrap();
        let b = crud::insert(&mut tx, "bauteil", &crate::data! {"bezeichnung" => "5461AB", "tree_typ_id" => typ}).await.unwrap();
        let v = crud::insert(&mut tx, "bauteilvariante", &crate::data! {"bauteil_id" => b, "smd" => 0, "status" => 0}).await.unwrap();
        tx.commit().await.unwrap();
        for (f, msg) in [("45", "gesperrt"), ("24", "verbundenen Fach 23")] {
            let e = super::super::stock::create_entry(&db, &actor, v, k, Some(f.into()), None, None).await.unwrap_err().to_string();
            assert!(e.contains(msg), "{f}: {e}");
        }
        // split front/back: only 05v / 05h
        save(&db, &actor, k, &LayoutInput { gesperrt: Some("44-46".into()), verbunden: Some("23-24 7-8".into()), geteilt: Some("5".into()), ..Default::default() }).await.unwrap();
        let e = super::super::stock::create_entry(&db, &actor, v, k, Some("05".into()), None, None).await.unwrap_err().to_string();
        assert!(e.contains("05v"), "{e}");
        let vorne = super::super::stock::create_entry(&db, &actor, v, k, Some("05v".into()), None, None).await.unwrap();
        // no longer split while 05v is used
        let e = save(&db, &actor, k, &input("44-46", "23-24 7-8")).await.unwrap_err().to_string();
        assert!(e.contains("nicht vorne/hinten geteilt"), "{e}");
        super::super::stock::update_entry(&db, &actor, vorne, crud::data_from_json(&serde_json::json!({"kiste_id": ohne})).unwrap()).await.unwrap();
        save(&db, &actor, k, &input("44-46", "23-24 7-8")).await.unwrap();
        let place = super::super::stock::create_entry(&db, &actor, v, k, Some("23".into()), None, None).await.unwrap();
        let e = super::super::stock::update_entry(&db, &actor, place, crud::data_from_json(&serde_json::json!({"lagernr": "46"})).unwrap()).await.unwrap_err().to_string();
        assert!(e.contains("gesperrt"), "{e}");
        // the layout cannot cover the occupied compartment 23
        let e = save(&db, &actor, k, &input("", "22-23")).await.unwrap_err().to_string();
        assert!(e.contains("5461AB"), "{e}");
        // boxes list carries the layout
        let bx = super::super::misc::boxes(&db).await.unwrap();
        let r = bx.iter().find(|r| r.int("id") == Some(k)).unwrap();
        assert_eq!(r.text("gesperrt").as_deref(), Some("44-46"));
        assert_eq!(r.text("verbunden").as_deref(), Some("7-8 23-24"));
        assert!(r.contains_key("geteilt"), "{r:?}");
        // cleared: row gone
        super::super::stock::update_entry(&db, &actor, place, crud::data_from_json(&serde_json::json!({"kiste_id": ohne})).unwrap()).await.unwrap();
        save(&db, &actor, k, &input("", "")).await.unwrap();
        assert!(db.query(&format!("SELECT * FROM {TABLE}"), &[]).await.unwrap().is_empty());
        // removed with the box
        save(&db, &actor, k, &input("1", "")).await.unwrap();
        super::super::misc::generic_delete(&db, &actor, "kiste", k).await.unwrap();
        assert!(db.query(&format!("SELECT * FROM {TABLE}"), &[]).await.unwrap().is_empty());
    }
}
