// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Matches BOM lines (KiCad values and footprints) against parts in stock.
//!
//! KiCad writes `33k`, `3p3`, `10 uF / 50V` and footprints like
//! `R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal`; EleLa users name parts
//! `R 33 KOhm` or `100nF` and keep one variant per package (`0207`, `0805`,
//! `DIP 8`). Values are therefore compared as electrical quantities (kind +
//! number), part numbers by a normalised name, and packages token by token.

use crate::db::{Db, Row, RowExt};
use anyhow::Result;

/// What a value measures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Ohm,
    Farad,
    Henry,
}

/// "33k" → 33000 Ω, "4k7" → 4700, "3p3" → 3.3e-12 F, "10 uF / 50V" → 1e-5 F,
/// "R 33 KOhm" → 33000 Ω, "1,0 MOhm" → 1e6 Ω. The kind comes from the unit or,
/// without one, from `hint` (designator prefix / category).
pub fn parse_value(s: &str, hint: Option<Kind>) -> Option<(f64, Kind)> {
    let mut t = s.trim().to_lowercase().replace(',', ".").replace('µ', "u").replace('μ', "u").replace('Ω', "ohm");
    // EleLa resistor naming: "R 33 KOhm"
    let mut hint = hint;
    if let Some(rest) = t.strip_prefix("r ") {
        t = rest.to_string();
        hint = Some(Kind::Ohm);
    }
    // only the first quantity: "10 uf / 50v" → "10 uf"
    let t = t.split(['/', '(']).next()?.trim().replace(' ', "");
    let t = t.as_str();
    let num_end = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    if num_end == 0 {
        return None;
    }
    let int_part: f64 = t[..num_end].parse().ok()?;
    let rest = &t[num_end..];
    let mult = |c: char| -> Option<f64> {
        Some(match c {
            'p' => 1e-12,
            'n' => 1e-9,
            'u' => 1e-6,
            'm' => 1e-3, // "m" = milli for F/H; resistors use "M" (handled below)
            'k' => 1e3,
            'r' => 1.0,
            _ => return None,
        })
    };
    // multiplier letter, optionally followed by more digits ("4k7", "3p3", "2r2")
    let (mut value, mut rest) = (int_part, rest);
    let raw = &s.trim()[..]; // original case for M vs m
    let has_upper_m = raw.contains("MOhm") || raw.contains("MΩ") || raw.ends_with('M') || raw.contains("M ") || raw.contains("Meg");
    if let Some(c) = rest.chars().next() {
        let m = if c == 'm' && (has_upper_m || rest.starts_with("meg")) { Some(1e6) } else { mult(c) };
        if let Some(m) = m {
            let after = &rest[c.len_utf8()..];
            let after = after.strip_prefix("eg").unwrap_or(after);
            let dig_end = after.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(after.len());
            let frac = if dig_end > 0 && !t[..num_end].contains('.') {
                format!("0.{}", &after[..dig_end]).parse::<f64>().unwrap_or(0.0)
            } else {
                0.0
            };
            value = (int_part + frac) * m;
            rest = &after[dig_end..];
        }
    }
    let kind = if rest.starts_with("ohm") || rest.starts_with("hm") {
        Some(Kind::Ohm)
    } else if rest.starts_with('f') {
        Some(Kind::Farad)
    } else if rest.starts_with('h') {
        Some(Kind::Henry)
    } else if rest.is_empty() {
        hint
    } else {
        None // "12v", "rd" …: not a passive value
    };
    kind.map(|k| (value, k))
}

/// Kind implied by a designator: R1 → Ω, C3 → F, L2 → H. RV/VR (potentiometers)
/// and others have none.
pub fn kind_of_ref(r: &str) -> Option<Kind> {
    let p: String = r.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_uppercase();
    match p.as_str() {
        "R" | "RN" => Some(Kind::Ohm),
        "C" => Some(Kind::Farad),
        "L" => Some(Kind::Henry),
        _ => None,
    }
}

/// Kind implied by a category name (tree_typ) in EleLa.
fn kind_of_category(c: &str) -> Option<Kind> {
    let c = c.to_lowercase();
    if c.contains("poti") || c.contains("trimm") {
        None
    } else if c.contains("widerst") || c.contains("resistor") {
        Some(Kind::Ohm)
    } else if c.contains("kondens") || c.contains("elko") || c.contains("capacitor") {
        Some(Kind::Farad)
    } else if c.contains("indukt") || c.contains("spule") || c.contains("drossel") || c.contains("inductor") {
        Some(Kind::Henry)
    } else {
        None
    }
}

fn same_value(a: f64, b: f64) -> bool {
    a > 0.0 && b > 0.0 && ((a - b) / a).abs() < 1e-6
}

/// Part numbers compared without case, spaces, dashes and dots: "BSS 123" = "BSS123".
pub fn name_key(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn pkg_key(s: &str) -> String {
    // "SO 08" / "SOIC-8" → "so8", "DIP 8" → "dip8", "TO-92" → "to92", sizes like "0805" keep their zeros
    let k = name_key(s).replace("soic", "so");
    let letters: String = k.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() {
        return k;
    }
    let digits = k[letters.len()..].trim_start_matches('0');
    format!("{letters}{digits}")
}

/// Does the KiCad footprint fit the EleLa package name?
/// `R_Axial_DIN0207_L6.3mm…` fits `0207`, `DIP-8_W7.62mm` fits `DIP 8`,
/// `TO-92_Wide` fits `TO-92`, `C_0805_2012Metric` fits `0805`.
pub fn footprint_fits(footprint: &str, package: &str) -> bool {
    let p = pkg_key(package);
    if p.is_empty() {
        return false;
    }
    let numeric = p.chars().all(|c| c.is_ascii_digit());
    footprint.split(['_', ' ']).filter(|t| !t.is_empty()).any(|tok| {
        let t = pkg_key(tok);
        t == p || (numeric && name_key(tok).ends_with(&p) && name_key(tok).len() <= p.len() + 3)
    })
}

#[derive(Debug, Clone)]
struct Variant {
    id: i64,
    package: String,
    article: Vec<String>,
    stock: f64,
}

#[derive(Debug, Clone)]
struct Part {
    id: i64,
    name: String,
    key: String,
    value: Option<(f64, Kind)>,
    variants: Vec<Variant>,
}

/// Result for one BOM line.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub part_id: i64,
    pub variant_id: Option<i64>,
    pub by: &'static str,
}

/// All parts and variants, loaded once per import.
pub struct Stock {
    parts: Vec<Part>,
}

impl Stock {
    pub async fn load(db: &Db) -> Result<Stock> {
        let parts = db
            .query(
                "SELECT b.ID, b.Bezeichnung, t.Bezeichnung AS typ, tp.Bezeichnung AS typ2 FROM bauteil b \
                 LEFT JOIN tree_typ t ON t.ID = b.tree_typ_ID LEFT JOIN tree_typ tp ON tp.ID = t.ID_ID \
                 WHERE COALESCE(b.Geloescht, 0) = 0",
                &[],
            )
            .await?;
        let variants = db
            .query(
                "SELECT v.ID, v.Bauteil_ID, v.ArtikelNr, v.ArtikelNr2, g.Bezeichnung AS gehause, \
                 (SELECT COALESCE(SUM(k.Menge), 0) FROM bauteilkiste k WHERE k.BauteilVariante_ID = v.ID) AS menge \
                 FROM bauteilvariante v LEFT JOIN gehause g ON g.ID = v.Gehause_ID WHERE COALESCE(v.Geloescht, 0) = 0",
                &[],
            )
            .await?;
        Ok(Stock::from_rows(&parts, &variants))
    }

    fn from_rows(parts: &[Row], variants: &[Row]) -> Stock {
        let mut out: Vec<Part> = parts
            .iter()
            .filter_map(|r| {
                let name = r.text("bezeichnung")?;
                let hint = r.text("typ").as_deref().and_then(kind_of_category).or_else(|| r.text("typ2").as_deref().and_then(kind_of_category));
                Some(Part { id: r.int("id")?, key: name_key(&name), value: parse_value(&name, hint), name, variants: vec![] })
            })
            .collect();
        for v in variants {
            let (Some(id), Some(pid)) = (v.int("id"), v.int("bauteil_id")) else { continue };
            if let Some(p) = out.iter_mut().find(|p| p.id == pid) {
                p.variants.push(Variant {
                    id,
                    package: v.text("gehause").unwrap_or_default(),
                    article: [v.text("artikelnr"), v.text("artikelnr2")].into_iter().flatten().filter(|a| !a.trim().is_empty()).collect(),
                    stock: v.float("menge").unwrap_or(0.0),
                });
            }
        }
        Stock { parts: out }
    }

    /// Best match for one BOM line, or `None`.
    pub fn find(&self, value: &str, footprint: &str, mpn: &str, first_ref: &str) -> Option<Hit> {
        // 1) manufacturer part number against the variants' article numbers
        if !mpn.trim().is_empty() {
            let k = name_key(mpn);
            for p in &self.parts {
                if let Some(v) = p.variants.iter().find(|v| v.article.iter().any(|a| name_key(a) == k)) {
                    return Some(Hit { part_id: p.id, variant_id: Some(v.id), by: "mpn" });
                }
            }
        }
        if value.trim().is_empty() {
            return None;
        }
        // 2) candidates: same electrical value of the same kind, or same part number
        let hint = kind_of_ref(first_ref);
        let wanted = parse_value(value, hint);
        let key = name_key(value);
        let by_value = |p: &&Part| match (wanted, p.value) {
            (Some((a, ka)), Some((b, kb))) => ka == kb && same_value(a, b),
            _ => false,
        };
        let (cands, kind): (Vec<&Part>, &str) = match wanted {
            Some(_) => (self.parts.iter().filter(by_value).collect(), "wert"),
            None => (self.parts.iter().filter(|p| !key.is_empty() && p.key == key).collect(), "name"),
        };
        // 3) prefer a variant in the right package, then stock
        let mut best: Option<(&Part, Option<&Variant>)> = None;
        let score = |pv: &(&Part, Option<&Variant>)| (pv.1.is_some() as u8, pv.1.map(|v| v.stock).unwrap_or(-1.0));
        for p in cands {
            let v = p
                .variants
                .iter()
                .filter(|v| !footprint.is_empty() && footprint_fits(footprint, &v.package))
                .max_by(|a, b| a.stock.total_cmp(&b.stock));
            let cand = (p, v);
            if best.as_ref().is_none_or(|b| score(&cand) > score(b)) {
                best = Some(cand);
            }
        }
        let (p, v) = best?;
        let by = match (kind, v.is_some()) {
            ("wert", true) => "wert+gehäuse",
            ("wert", false) => "wert (Gehäuse fehlt)",
            (_, true) => "name+gehäuse",
            _ => "name (Gehäuse fehlt)",
        };
        let _ = &p.name;
        Some(Hit { part_id: p.id, variant_id: v.map(|v| v.id), by })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Value;

    fn approx(s: &str, hint: Option<Kind>) -> Option<(f64, Kind)> {
        parse_value(s, hint)
    }

    #[test]
    fn values() {
        let ohm = Some(Kind::Ohm);
        let f = Some(Kind::Farad);
        assert_eq!(approx("33k", ohm), Some((33e3, Kind::Ohm)));
        assert_eq!(approx("R 33 KOhm", None), Some((33e3, Kind::Ohm)));
        assert_eq!(approx("R 1,0 MOhm", None), Some((1e6, Kind::Ohm)));
        assert_eq!(approx("R 4,7 KOhm", None), Some((4.7e3, Kind::Ohm)));
        assert_eq!(approx("4k7", ohm), Some((4.7e3, Kind::Ohm)));
        assert_eq!(approx("100", ohm), Some((100.0, Kind::Ohm)));
        assert_eq!(approx("R 100 Ohm", None), Some((100.0, Kind::Ohm)));
        assert_eq!(approx("1M", ohm), Some((1e6, Kind::Ohm)));
        assert_eq!(approx("2R2", ohm), Some((2.2, Kind::Ohm)));
        let (v, k) = approx("3p3", f).unwrap();
        assert!(same_value(v, 3.3e-12) && k == Kind::Farad);
        let (v, _) = approx("10 uF / 50V", None).unwrap();
        assert!(same_value(v, 1e-5));
        let (v, _) = approx("100nF", None).unwrap();
        assert!(same_value(v, 1e-7));
        let (v, _) = approx("100n", f).unwrap();
        assert!(same_value(v, 1e-7));
        let (v, _) = approx("560p", None).map(|x| x).or(approx("560p", f)).unwrap();
        assert!(same_value(v, 5.6e-10));
        assert_eq!(approx("TL082", None), None);
        assert_eq!(approx("12 V", None), None);
        assert_eq!(approx("BC547", ohm), None);
        assert_eq!(approx("10k", None), None); // no kind without hint
    }

    #[test]
    fn packages() {
        assert!(footprint_fits("R_Axial_DIN0207_L6.3mm_D2.5mm_P15.24mm_Horizontal", "0207"));
        assert!(!footprint_fits("R_Axial_DIN0309_L9.0mm_D3.2mm_P2.54mm_Vertical", "0207"));
        assert!(footprint_fits("C_0805_2012Metric", "0805"));
        assert!(footprint_fits("DIP-8_W7.62mm", "DIP 8"));
        assert!(!footprint_fits("DIP-8_W7.62mm", "DIP 18"));
        assert!(footprint_fits("TO-92_Wide", "TO-92"));
        assert!(footprint_fits("SOIC-8_3.9x4.9mm_P1.27mm", "SO 08"));
        assert!(footprint_fits("SOT-23", "SOT 23"));
        assert!(!footprint_fits("SOT-23-5", "SOT 23"));
        assert!(footprint_fits("D_DO-41_SOD81_P10.16mm_Horizontal", "DO 41"));
        assert!(!footprint_fits("R_0805_2012Metric", "DUMMY"));
    }

    fn row(kv: &[(&str, Value)]) -> Row {
        kv.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    #[test]
    fn matching() {
        use Value::{Float as F, Int as I, Null as N, Text as T};
        let t = |s: &str| T(s.into());
        let parts = vec![
            row(&[("id", I(21)), ("bezeichnung", t("R 33 KOhm")), ("typ", t("Widerstände")), ("typ2", N)]),
            row(&[("id", I(30)), ("bezeichnung", t("100nF")), ("typ", t("Keramische Kondensatoren")), ("typ2", N)]),
            row(&[("id", I(31)), ("bezeichnung", t("100n")), ("typ", t("Folienkondensatoren")), ("typ2", N)]),
            row(&[("id", I(40)), ("bezeichnung", t("BSS 123")), ("typ", t("MOSFET-N")), ("typ2", N)]),
            row(&[("id", I(50)), ("bezeichnung", t("33p")), ("typ", t("Keramische Kondensatoren")), ("typ2", N)]),
            row(&[("id", I(60)), ("bezeichnung", t("Poti 470k")), ("typ", t("Potentiometer")), ("typ2", N)]),
        ];
        let v = |id: i64, part: i64, pkg: &str, art: Value, stock: f64| {
            row(&[("id", I(id)), ("bauteil_id", I(part)), ("artikelnr", art), ("artikelnr2", N), ("gehause", t(pkg)), ("menge", F(stock))])
        };
        let variants = vec![
            v(38, 21, "0207", N, 0.0),
            v(39, 21, "0805", N, 5.0),
            v(70, 30, "0805", N, 100.0),
            v(71, 31, "RM5", N, 3.0),
            v(80, 40, "SOT 23", t("BSS123LT1G"), 10.0),
        ];
        let s = Stock::from_rows(&parts, &variants);
        // value + package: KiCad "33k" on DIN0207 → R 33 KOhm, variant 0207
        assert_eq!(s.find("33k", "R_Axial_DIN0207_L6.3mm_D2.5mm_P15.24mm", "", "R1"), Some(Hit { part_id: 21, variant_id: Some(38), by: "wert+gehäuse" }));
        // package not in stock: part only
        assert_eq!(s.find("33k", "R_Axial_DIN0309_L9.0mm", "", "R1"), Some(Hit { part_id: 21, variant_id: None, by: "wert (Gehäuse fehlt)" }));
        // a 33 pF capacitor is not the 33 kΩ resistor
        assert_eq!(s.find("33p", "C_Disc_D5.0mm", "", "C1").map(|h| h.part_id), Some(50));
        // same value twice (100nF ceramic, 100n film): the one with the fitting package wins
        assert_eq!(s.find("100n", "C_0805_2012Metric", "", "C5"), Some(Hit { part_id: 30, variant_id: Some(70), by: "wert+gehäuse" }));
        // part number, normalised
        assert_eq!(s.find("BSS123", "SOT-23", "", "Q1"), Some(Hit { part_id: 40, variant_id: Some(80), by: "name+gehäuse" }));
        // MPN wins
        assert_eq!(s.find("whatever", "", "BSS123LT1G", "Q1").map(|h| h.by), Some("mpn"));
        // potentiometer RV1 470k must not hit a resistor, unknown parts → None
        assert_eq!(s.find("470k", "Potentiometer_Piher", "", "RV1"), None);
        assert_eq!(s.find("TL082", "DIP-8_W7.62mm", "", "U2"), None);
    }
}
