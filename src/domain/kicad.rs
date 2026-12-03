// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Reads the bill of materials straight from a KiCad schematic (`.kicad_sch`,
//! KiCad 6–10, parsed with konnect-sexp), including hierarchical sub-sheets. The result is CSV in the shape
//! of a KiCad BOM export, so it goes through the regular BOM import and matching.

use anyhow::{bail, Result};
use konnect_sexp::{parse_sexp, SexpNode};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Parses a KiCad S-expression document (konnect-sexp, KiCad 6–10).
pub fn parse(src: &str) -> Result<SexpNode> {
    parse_sexp(src).map_err(|e| anyhow::anyhow!("Schaltplan nicht lesbar: {e}"))
}

fn atom(n: &SexpNode, i: usize) -> Option<&str> {
    n.get(i).and_then(SexpNode::as_str)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub mpn: String,
}

fn prop(sym: &SexpNode, names: &[&str]) -> String {
    sym.find_all("property")
        .into_iter()
        .find(|p| atom(p, 1).is_some_and(|n| names.iter().any(|w| n.eq_ignore_ascii_case(w))))
        .and_then(|p| atom(p, 2))
        .map(|s| s.trim().to_string())
        .filter(|s| s != "~")
        .unwrap_or_default()
}

fn yes(sym: &SexpNode, name: &str) -> Option<bool> {
    sym.find_str(name).map(|v| v == "yes")
}

/// What was read, plus hints for the user (German, shown in the GUI).
#[derive(Debug, Default)]
pub struct Schematic {
    pub parts: Vec<Part>,
    pub warnings: Vec<String>,
}

/// Parts placed on one sheet (not recursing). `project` filters instance paths of
/// sheets shared between projects. Returns the number of DNP parts skipped.
pub fn sheet_parts(root: &SexpNode, project: &str) -> (Vec<Part>, usize, usize) {
    let mut out = Vec::new();
    let (mut dnp, mut unannotated) = (0, 0);
    // direct children only: the placed symbols, not the lib_symbols definitions
    for sym in root.find_all("symbol").into_iter().filter(|s| s.find("lib_id").is_some()) {
        if yes(sym, "in_bom") == Some(false) {
            continue;
        }
        if yes(sym, "dnp") == Some(true) {
            dnp += 1;
            continue;
        }
        let value = prop(sym, &["Value"]);
        let footprint = prop(sym, &["Footprint"]);
        let footprint = footprint.split_once(':').map(|(_, f)| f.to_string()).unwrap_or(footprint);
        let mpn = prop(sym, &["MPN", "Manufacturer Part Number", "Manufacturer_Part_Number", "ArtikelNr", "Part Number"]);
        // Designators per instance (hierarchical sheets used several times), else the property.
        let mut refs: Vec<String> = sym
            .find("instances")
            .map(|inst| {
                inst.find_all("project")
                    .into_iter()
                    .filter(|p| project.is_empty() || atom(p, 1).is_none_or(|n| n == project))
                    .flat_map(|p| p.find_all("path"))
                    .filter_map(|path| path.find_str("reference").map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if refs.is_empty() {
            refs.push(prop(sym, &["Reference"]));
        }
        for r in refs {
            // power symbols and flags are no BOM positions
            if r.is_empty() || r.starts_with('#') {
                continue;
            }
            if r.ends_with('?') {
                unannotated += 1;
                continue;
            }
            out.push(Part { reference: r, value: value.clone(), footprint: footprint.clone(), mpn: mpn.clone() });
        }
    }
    (out, dnp, unannotated)
}

/// Parts of a schematic and all its sub-sheets. `allowed` decides whether a
/// sub-sheet file may be read (document roots).
pub fn schematic_parts(file: &Path, allowed: &dyn Fn(&Path) -> bool) -> Result<Schematic> {
    let project = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut seen: Vec<PathBuf> = vec![];
    let mut todo = vec![file.to_path_buf()];
    let mut acc = Acc::default();
    while let Some(f) = todo.pop() {
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let c = match std::fs::canonicalize(&f) {
            Ok(c) if allowed(&c) => c,
            _ => {
                acc.warnings.push(format!("Unterplan „{name}“ nicht gefunden oder nicht freigegeben"));
                continue;
            }
        };
        if seen.contains(&c) || seen.len() > 200 {
            continue;
        }
        seen.push(c.clone());
        let root = parse(&std::fs::read_to_string(&c)?)?;
        if root.head() != Some("kicad_sch") {
            bail!("{name} ist kein KiCad-Schaltplan (KiCad 6 oder neuer)");
        }
        acc.add(&root, &project);
        for sf in sub_sheets(&root) {
            todo.push(c.parent().unwrap_or(Path::new(".")).join(sf));
        }
    }
    Ok(acc.finish())
}

/// Parts from schematic text (uploaded file): only this sheet, sub-sheets are reported.
pub fn schematic_text(text: &str, project: &str) -> Result<Schematic> {
    let root = parse(text)?;
    if root.head() != Some("kicad_sch") {
        bail!("Die Datei ist kein KiCad-Schaltplan (KiCad 6 oder neuer)");
    }
    let mut acc = Acc::default();
    acc.add(&root, project);
    for sf in sub_sheets(&root) {
        acc.warnings.push(format!(
            "Unterplan „{sf}“ nicht enthalten – beim Hochladen wird nur der Hauptplan gelesen; über den Projektordner werden Unterpläne mitgelesen"
        ));
    }
    Ok(acc.finish())
}

fn sub_sheets(root: &SexpNode) -> Vec<String> {
    root.find_all("sheet")
        .into_iter()
        .map(|sh| prop(sh, &["Sheetfile", "Sheet file"]).replace('\\', "/"))
        .filter(|s| !s.is_empty())
        .collect()
}

#[derive(Default)]
struct Acc {
    by_ref: BTreeMap<String, Part>,
    dnp: usize,
    unannotated: usize,
    warnings: Vec<String>,
}

impl Acc {
    fn add(&mut self, root: &SexpNode, project: &str) {
        let (parts, dnp, un) = sheet_parts(root, project);
        self.dnp += dnp;
        self.unannotated += un;
        for p in parts {
            // multi-unit parts (U1A, U1B …) appear once per unit: keep one
            self.by_ref.entry(p.reference.clone()).or_insert(p);
        }
    }
    fn finish(mut self) -> Schematic {
        if self.dnp > 0 {
            self.warnings.push(format!("{} Bauteil(e) als „nicht bestücken“ (DNP) markiert – nicht übernommen", self.dnp));
        }
        if self.unannotated > 0 {
            self.warnings.push(format!("{} Bauteil(e) ohne Referenz (z. B. „R?“) – erst in KiCad annotieren", self.unannotated));
        }
        let mut parts: Vec<Part> = self.by_ref.into_values().collect();
        parts.sort_by(|a, b| natural(&a.reference).cmp(&natural(&b.reference)));
        Schematic { parts, warnings: self.warnings }
    }
}

/// Sort key for designators: C2 before C10.
pub fn natural(r: &str) -> (String, u64, String) {
    let prefix: String = r.chars().take_while(|c| !c.is_ascii_digit()).collect();
    let rest = &r[prefix.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    (prefix, digits.parse().unwrap_or(0), rest[digits.len()..].to_string())
}

/// Parts as CSV for `projects::import_bom`, grouped like a KiCad BOM export
/// (one line per value/footprint/MPN with all designators), so each part type is
/// matched against stock once.
pub fn to_csv(parts: &[Part]) -> Result<String> {
    let mut groups: Vec<((String, String, String), Vec<String>)> = vec![];
    for p in parts {
        let key = (p.value.clone(), p.footprint.clone(), p.mpn.clone());
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, refs)) => refs.push(p.reference.clone()),
            None => groups.push((key, vec![p.reference.clone()])),
        }
    }
    let mut w = csv::Writer::from_writer(vec![]);
    w.write_record(["Reference", "Value", "Footprint", "Qty", "MPN"])?;
    for ((value, footprint, mpn), refs) in groups {
        w.write_record([refs.join(","), value, footprint, refs.len().to_string(), mpn])?;
    }
    Ok(String::from_utf8(w.into_inner()?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCH: &str = r##"(kicad_sch (version 20250114) (generator "eeschema")
      (lib_symbols (symbol "Device:R" (property "Reference" "R" (at 0 0 0)) (property "Value" "R" (at 0 0 0))))
      (symbol (lib_id "Device:R") (unit 1) (in_bom yes) (on_board yes) (dnp no)
        (property "Reference" "R1" (at 0 0 0)) (property "Value" "10k" (at 0 0 0))
        (property "Footprint" "Resistor_SMD:R_0805_2012Metric" (at 0 0 0)) (property "MPN" "RC0805FR-0710KL" (at 0 0 0))
        (instances (project "demo" (path "/abc" (reference "R1") (unit 1)))))
      (symbol (lib_id "Amp:AD823") (unit 1) (in_bom yes) (property "Reference" "U1" (at 0 0 0)) (property "Value" "AD823" (at 0 0 0)) (property "Footprint" "Package_DIP:DIP-8_W7.62mm" (at 0 0 0)))
      (symbol (lib_id "Amp:AD823") (unit 2) (in_bom yes) (property "Reference" "U1" (at 0 0 0)) (property "Value" "AD823" (at 0 0 0)))
      (symbol (lib_id "power:GND") (unit 1) (in_bom yes) (property "Reference" "#PWR01" (at 0 0 0)) (property "Value" "GND" (at 0 0 0)))
      (symbol (lib_id "Device:C") (unit 1) (in_bom no) (property "Reference" "C9" (at 0 0 0)))
      (symbol (lib_id "Device:C") (unit 1) (dnp yes) (property "Reference" "C8" (at 0 0 0)))
      (symbol (lib_id "Device:R") (unit 1) (in_bom yes) (property "Reference" "R?" (at 0 0 0)) (property "Value" "x \"q\"" (at 0 0 0))))"##;

    #[test]
    fn parts_from_schematic() {
        let base = std::env::temp_dir().join(format!("elager-kicad-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let f = base.join("demo.kicad_sch");
        std::fs::write(&f, SCH).unwrap();
        let sch = schematic_parts(&f, &|_| true).unwrap();
        std::fs::remove_dir_all(&base).unwrap();
        let parts = sch.parts;
        assert_eq!(sch.warnings.len(), 2, "{:?}", sch.warnings); // DNP + unannotated
        let refs: Vec<_> = parts.iter().map(|p| p.reference.as_str()).collect();
        assert_eq!(refs, ["R1", "U1"]);
        assert_eq!(parts[0].footprint, "R_0805_2012Metric");
        assert_eq!(parts[0].mpn, "RC0805FR-0710KL");
        assert_eq!(parts[1].footprint, "DIP-8_W7.62mm");
    }

    #[test]
    fn sub_sheets_and_grouping() {
        let base = std::env::temp_dir().join(format!("elager-kicad-h-{}", std::process::id()));
        std::fs::create_dir_all(base.join("sub")).unwrap();
        let top = r##"(kicad_sch (version 1)
          (symbol (lib_id "Device:R") (in_bom yes) (property "Reference" "R1" (at 0 0 0)) (property "Value" "10k" (at 0 0 0)) (property "Footprint" "R:R_0805" (at 0 0 0)))
          (sheet (property "Sheetname" "Kanal" (at 0 0 0)) (property "Sheetfile" "sub/kanal.kicad_sch" (at 0 0 0)))
          (sheet (property "Sheetname" "Fehlt" (at 0 0 0)) (property "Sheetfile" "fehlt.kicad_sch" (at 0 0 0))))"##;
        // sheet used twice: designators come from the instance paths
        let sub = r##"(kicad_sch (version 1)
          (symbol (lib_id "Device:R") (in_bom yes) (property "Reference" "R10" (at 0 0 0)) (property "Value" "10k" (at 0 0 0)) (property "Footprint" "R:R_0805" (at 0 0 0))
            (instances (project "top" (path "/a/b" (reference "R10") (unit 1)) (path "/a/c" (reference "R20") (unit 1))) (project "anderes" (path "/x" (reference "R99") (unit 1))))))"##;
        std::fs::write(base.join("top.kicad_sch"), top).unwrap();
        std::fs::write(base.join("sub/kanal.kicad_sch"), sub).unwrap();
        let sch = schematic_parts(&base.join("top.kicad_sch"), &|_| true).unwrap();
        let text = schematic_text(top, "top").unwrap();
        std::fs::remove_dir_all(&base).unwrap();
        let refs: Vec<_> = sch.parts.iter().map(|p| p.reference.as_str()).collect();
        assert_eq!(refs, ["R1", "R10", "R20"]);
        assert!(sch.warnings.iter().any(|w| w.contains("fehlt.kicad_sch")), "{:?}", sch.warnings);
        let csv = to_csv(&sch.parts).unwrap();
        assert_eq!(csv.lines().nth(1), Some("\"R1,R10,R20\",10k,R_0805,3,"));
        assert_eq!(text.parts.len(), 1);
        assert_eq!(text.warnings.len(), 2);
    }

    #[test]
    fn natural_order() {
        let mut v = vec!["R10", "R2", "C1", "R1"];
        v.sort_by(|a, b| natural(a).cmp(&natural(b)));
        assert_eq!(v, ["C1", "R1", "R2", "R10"]);
    }
}
