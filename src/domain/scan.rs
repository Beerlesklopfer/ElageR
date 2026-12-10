// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Reading codes from a camera frame (`POST /api/scan`): all barcodes and 2D codes of the
//! picture (rxing), what each means (`scancode`), and the matching parts of the inventory
//! with their places. Only reads the database.

use super::parts::variant_rows;
use super::scancode::{interpret, Label, Meaning};
use super::{invalid, like};
use crate::db::{Db, RowExt, Value};
use anyhow::Result;
use rxing::{BarcodeFormat, DecodeHints};
use serde::Serialize;
use std::collections::HashSet;

/// Largest picture accepted (bytes of the request body).
pub const MAX_BYTES: usize = 16 * 1024 * 1024;
/// Largest picture side accepted; bigger pictures are refused before decoding.
const MAX_SIDE: u32 = 8192;
/// Longest side the decoder works on (larger frames are scaled down first).
const WORK_SIDE: u32 = 2400;
/// Candidates per code at most.
const MAX_CANDIDATES: usize = 12;

/// An 8-bit grey picture.
#[derive(Debug, Clone)]
pub struct Gray {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Gray {
    /// Halves the picture (2×2 average).
    fn half(&self) -> Gray {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = Vec::with_capacity((w * h) as usize);
        let s = self.w as usize;
        for y in 0..h as usize {
            for x in 0..w as usize {
                let i = 2 * y * s + 2 * x;
                let sum = self.px[i] as u32 + self.px[i + 1] as u32 + self.px[i + s] as u32 + self.px[i + s + 1] as u32;
                px.push((sum / 4) as u8);
            }
        }
        Gray { w, h, px }
    }

    /// Contrast stretched to the 1st/99th percentile (dim microscope or overview frames).
    fn stretched(&self) -> Gray {
        let mut hist = [0usize; 256];
        for &p in &self.px {
            hist[p as usize] += 1;
        }
        let n = self.px.len();
        let (mut lo, mut acc) = (0usize, 0usize);
        while lo < 255 && acc + hist[lo] < n / 100 {
            acc += hist[lo];
            lo += 1;
        }
        let (mut hi, mut acc) = (255usize, 0usize);
        while hi > 0 && acc + hist[hi] < n / 100 {
            acc += hist[hi];
            hi -= 1;
        }
        if hi <= lo + 8 {
            return self.clone();
        }
        let scale = 255.0 / (hi - lo) as f32;
        let px = self.px.iter().map(|&p| ((p as f32 - lo as f32) * scale).clamp(0.0, 255.0) as u8).collect();
        Gray { w: self.w, h: self.h, px }
    }
}

/// Reads the picture: PNG (any colour type) or binary PGM (`P5`, what the camera window
/// sends: grey already, no encoding cost).
pub fn load_image(bytes: &[u8]) -> Result<Gray> {
    if bytes.starts_with(b"\x89PNG") {
        png_gray(bytes)
    } else if bytes.starts_with(b"P5") {
        pgm_gray(bytes)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        Err(invalid("JPEG wird zum Code-Lesen nicht unterstützt, bitte PNG oder PGM schicken"))
    } else {
        Err(invalid("Unbekanntes Bildformat (erwartet PNG oder PGM)"))
    }
}

fn check_size(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(invalid(format!("Bildgröße {w} × {h} nicht unterstützt (höchstens {MAX_SIDE} Pixel je Seite)")));
    }
    Ok(())
}

fn png_gray(bytes: &[u8]) -> Result<Gray> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| invalid(format!("PNG nicht lesbar: {e}")))?;
    let (w, h) = (reader.info().width, reader.info().height);
    check_size(w, h)?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or_else(|| invalid("PNG zu groß"))?];
    let info = reader.next_frame(&mut buf).map_err(|e| invalid(format!("PNG nicht lesbar: {e}")))?;
    let channels = info.color_type.samples();
    let line = info.line_size;
    let mut px = Vec::with_capacity((w * h) as usize);
    for y in 0..h as usize {
        let row = &buf[y * line..y * line + w as usize * channels];
        for p in row.chunks_exact(channels) {
            px.push(match channels {
                1 | 2 => p[0],
                _ => ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8,
            });
        }
    }
    Ok(Gray { w, h, px })
}

fn pgm_gray(bytes: &[u8]) -> Result<Gray> {
    // header: "P5" whitespace width whitespace height whitespace maxval one whitespace, comments with #
    let mut fields = Vec::new();
    let mut i = 2;
    while fields.len() < 3 {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'#') {
            if bytes[i] == b'#' {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            } else {
                i += 1;
            }
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if start == i || i - start > 6 {
            return Err(invalid("PGM-Kopf nicht lesbar"));
        }
        fields.push(std::str::from_utf8(&bytes[start..i]).ok().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0));
    }
    if !bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
        return Err(invalid("PGM-Kopf nicht lesbar"));
    }
    let (w, h, max) = (fields[0], fields[1], fields[2]);
    check_size(w, h)?;
    if max == 0 || max > 255 {
        return Err(invalid("PGM mit mehr als 8 Bit nicht unterstützt"));
    }
    let data = &bytes[i + 1..];
    let n = (w * h) as usize;
    if data.len() < n {
        return Err(invalid("PGM unvollständig"));
    }
    let px = if max == 255 { data[..n].to_vec() } else { data[..n].iter().map(|&p| ((p as u32 * 255) / max) as u8).collect() };
    Ok(Gray { w, h, px })
}

/// One code read from the picture.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Code {
    /// rxing's name of the symbology ("qrcode", "datamatrix", "code 128", "ean 13", …).
    pub format: String,
    pub text: String,
}

fn hints() -> DecodeHints {
    DecodeHints {
        TryHarder: Some(true),
        AlsoInverted: Some(true),
        // short 1D symbologies (UPC-E, EAN-8, ITF) are left out: in a noisy frame they are
        // "found" in texture far too often
        PossibleFormats: Some(HashSet::from([
            BarcodeFormat::QR_CODE,
            BarcodeFormat::DATA_MATRIX,
            BarcodeFormat::PDF_417,
            BarcodeFormat::CODE_128,
            BarcodeFormat::CODE_39,
            BarcodeFormat::CODE_93,
            BarcodeFormat::EAN_13,
            BarcodeFormat::UPC_A,
        ])),
        ..Default::default()
    }
}

fn detect(g: &Gray) -> Vec<Code> {
    let found = rxing::helpers::detect_multiple_in_luma_with_hints(g.px.clone(), g.w, g.h, &mut hints()).unwrap_or_default();
    let mut out = Vec::new();
    for r in found {
        let c = Code { format: r.getBarcodeFormat().to_string(), text: r.getText().to_string() };
        if !c.text.is_empty() && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// All codes of the picture. Tries the picture as it is (scaled to a workable size), then
/// with stretched contrast, then halved (a close-up code too big for the finder patterns).
pub fn decode(g: &Gray) -> Vec<Code> {
    let mut g = g.clone();
    while g.w.max(g.h) > WORK_SIDE {
        g = g.half();
    }
    let mut codes = detect(&g);
    if codes.is_empty() {
        codes = detect(&g.stretched());
    }
    if codes.is_empty() && g.w.min(g.h) >= 400 {
        codes = detect(&g.half());
    }
    codes
}

// ---------------------------------------------------------------------------
// What the codes are in the inventory
// ---------------------------------------------------------------------------

/// A storage place of a candidate variant.
#[derive(Debug, Serialize)]
pub struct Place {
    /// bauteilkiste.ID
    pub id: i64,
    pub kiste_id: Option<i64>,
    pub kiste: Option<String>,
    pub lagernr: Option<String>,
    pub menge: f64,
}

/// A part (variant) the code may be.
#[derive(Debug, Serialize)]
pub struct Candidate {
    pub part_id: i64,
    pub part: String,
    pub variant_id: i64,
    pub variant: Option<String>,
    pub artikelnr: Option<String>,
    pub hersteller: Option<String>,
    pub gehause: Option<String>,
    /// Stock of the variant over all places.
    pub menge: f64,
    pub places: Vec<Place>,
    /// How it was found: Kanban-Karte, Herstellernummer, Bestellnummer, Barcode, Name.
    pub matched: String,
}

#[derive(Debug, Serialize)]
pub struct BoxInfo {
    pub id: i64,
    pub bezeichnung: String,
    pub lagerort: Option<String>,
}

/// One read code with its meaning and what the inventory holds for it.
#[derive(Debug, Serialize)]
pub struct ScanHit {
    pub format: String,
    pub text: String,
    pub meaning: Meaning,
    #[serde(rename = "box")]
    pub box_: Option<BoxInfo>,
    pub candidates: Vec<Candidate>,
}

/// Decodes the picture `bytes` and looks every code up (read only).
pub async fn scan(db: &Db, bytes: Vec<u8>) -> Result<Vec<ScanHit>> {
    let codes = tokio::task::spawn_blocking(move || -> Result<Vec<Code>> { Ok(decode(&load_image(&bytes)?)) }).await??;
    let mut out = Vec::new();
    for c in codes {
        out.push(resolve(db, c).await?);
    }
    Ok(out)
}

/// What one code is in the inventory.
pub async fn resolve(db: &Db, c: Code) -> Result<ScanHit> {
    let meaning = interpret(&c.text);
    let mut hit = ScanHit { format: c.format, text: c.text, meaning: meaning.clone(), box_: None, candidates: vec![] };
    let mut found = Found::default();
    match &meaning {
        Meaning::Variant { id } => found.add(db, "v.ID = ?", vec![Value::Int(*id)], "Kanban-Karte").await?,
        Meaning::Box { id } => {
            if let Some(r) = db.query_one("SELECT ID, Bezeichnung, Lagerort FROM kiste WHERE ID = ?", &[Value::Int(*id)]).await? {
                hit.box_ =
                    Some(BoxInfo { id: *id, bezeichnung: r.text("bezeichnung").unwrap_or_default(), lagerort: r.text("lagerort").filter(|s| !s.is_empty()) });
            }
        }
        Meaning::Label(l) => label_candidates(db, l, &mut found).await?,
        Meaning::Plain { text } => plain_candidates(db, text, &mut found).await?,
    }
    hit.candidates = found.into_candidates(db).await?;
    Ok(hit)
}

/// Variants found so far, in order, each with the first way it was found.
#[derive(Default)]
struct Found(Vec<(i64, &'static str)>);

impl Found {
    fn full(&self) -> bool {
        self.0.len() >= MAX_CANDIDATES
    }
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn push(&mut self, id: i64, why: &'static str) {
        if !self.full() && !self.0.iter().any(|(v, _)| *v == id) {
            self.0.push((id, why));
        }
    }
    /// Variants of `bauteilvariante v` (joined with `bauteil b`) matching `cond`.
    async fn add(&mut self, db: &Db, cond: &str, params: Vec<Value>, why: &'static str) -> Result<()> {
        if self.full() {
            return Ok(());
        }
        let rows = db
            .query(
                &format!("SELECT v.ID FROM bauteilvariante v LEFT JOIN bauteil b ON b.ID = v.Bauteil_ID WHERE {cond} ORDER BY b.Bezeichnung, v.ID LIMIT {MAX_CANDIDATES}"),
                &params,
            )
            .await?;
        for r in rows {
            if let Some(id) = r.int("id") {
                self.push(id, why);
            }
        }
        Ok(())
    }
    /// Variants with the supplier order number `pn` (bauteiladr.BestellNr); an entry of the
    /// whole part stands for all its variants.
    async fn add_order_number(&mut self, db: &Db, pn: &str) -> Result<()> {
        let key = pn.trim().to_lowercase();
        if key.is_empty() {
            return Ok(());
        }
        self.add(
            db,
            "v.ID IN (SELECT a.BauteilVariante_ID FROM bauteiladr a WHERE LOWER(TRIM(a.BestellNr)) = ?) \
             OR v.Bauteil_ID IN (SELECT a.Bauteil_ID FROM bauteiladr a WHERE a.BauteilVariante_ID IS NULL AND LOWER(TRIM(a.BestellNr)) = ?)",
            vec![Value::Text(key.clone()), Value::Text(key)],
            "Bestellnummer",
        )
        .await
    }
    /// Variants with the manufacturer part number `mpn`: exact, then without dashes and
    /// spaces, then as the start of a longer number (packaging suffixes like `-TR`, `E4`).
    async fn add_mpn(&mut self, db: &Db, mpn: &str) -> Result<()> {
        let key = mpn.trim().to_lowercase();
        if key.is_empty() {
            return Ok(());
        }
        self.add(
            db,
            "LOWER(TRIM(v.ArtikelNr)) = ? OR LOWER(TRIM(v.ArtikelNr2)) = ?",
            vec![Value::Text(key.clone()), Value::Text(key.clone())],
            "Herstellernummer",
        )
        .await?;
        let squeezed: String = key.chars().filter(|c| !matches!(c, '-' | ' ' | '/' | '.')).collect();
        if self.is_empty() && squeezed.len() >= 4 {
            let norm = |col: &str| format!("REPLACE(REPLACE(REPLACE(REPLACE(LOWER({col}), '-', ''), ' ', ''), '/', ''), '.', '')");
            self.add(
                db,
                &format!("{} = ? OR {} = ?", norm("v.ArtikelNr"), norm("v.ArtikelNr2")),
                vec![Value::Text(squeezed.clone()), Value::Text(squeezed)],
                "Herstellernummer",
            )
            .await?;
        }
        if self.is_empty() && key.len() >= 5 {
            let prefix = Value::Text(format!("{}%", escape_like(&key)));
            self.add(db, "LOWER(v.ArtikelNr) LIKE ? OR LOWER(v.ArtikelNr2) LIKE ?", vec![prefix.clone(), prefix], "Herstellernummer (Anfang)").await?;
        }
        // the label's number is longer than the stored one (packaging or revision suffix)
        let chars: Vec<char> = key.chars().collect();
        for cut in 1..=4 {
            if !self.is_empty() || chars.len() < cut + 5 {
                break;
            }
            let short: String = chars[..chars.len() - cut].iter().collect();
            let short = short.trim_end_matches(['-', '/', ' ', '.']).to_string();
            self.add(
                db,
                "LOWER(TRIM(v.ArtikelNr)) = ? OR LOWER(TRIM(v.ArtikelNr2)) = ?",
                vec![Value::Text(short.clone()), Value::Text(short)],
                "Herstellernummer (ähnlich)",
            )
            .await?;
        }
        Ok(())
    }
    /// Variants whose part is named like `name` (parts are often named by their number, e.g. NE555).
    async fn add_name(&mut self, db: &Db, name: &str) -> Result<()> {
        let key = name.trim().to_lowercase();
        if key.chars().count() < 3 {
            return Ok(());
        }
        self.add(db, "LOWER(TRIM(b.Bezeichnung)) = ? OR LOWER(TRIM(v.Bezeichnung)) = ?", vec![Value::Text(key.clone()), Value::Text(key.clone())], "Name")
            .await?;
        if self.is_empty() && key.chars().count() >= 4 {
            self.add(db, "LOWER(b.Bezeichnung) LIKE ? OR LOWER(v.Bezeichnung) LIKE ?", vec![like(&key), like(&key)], "Name (Teil)").await?;
        }
        Ok(())
    }
    async fn add_barcode(&mut self, db: &Db, code: &str) -> Result<()> {
        let code = code.trim();
        if code.is_empty() {
            return Ok(());
        }
        self.add(db, "v.Barcode = ? OR v.EAN = ?", vec![Value::Text(code.into()), Value::Text(code.into())], "Barcode").await
    }

    async fn into_candidates(self, db: &Db) -> Result<Vec<Candidate>> {
        if self.0.is_empty() {
            return Ok(vec![]);
        }
        let marks = vec!["?"; self.0.len()].join(", ");
        let ids: Vec<Value> = self.0.iter().map(|(id, _)| Value::Int(*id)).collect();
        let rows = variant_rows(db, &format!("v.ID IN ({marks})"), &ids).await?;
        let places = db
            .query(
                &format!(
                    "SELECT k.ID, k.BauteilVariante_ID, k.Kiste_ID, k.Lagernr, k.Menge, x.Bezeichnung AS kiste FROM bauteilkiste k \
                     LEFT JOIN kiste x ON x.ID = k.Kiste_ID WHERE k.BauteilVariante_ID IN ({marks}) ORDER BY x.Bezeichnung, k.Lagernr"
                ),
                &ids,
            )
            .await?;
        let mut out = Vec::new();
        for (id, why) in self.0 {
            let Some(v) = rows.iter().find(|r| r.int("id") == Some(id)) else { continue };
            out.push(Candidate {
                part_id: v.int("bauteil_id").unwrap_or(0),
                part: v.text("bauteil").unwrap_or_default(),
                variant_id: id,
                variant: v.text("bezeichnung").filter(|s| !s.trim().is_empty()),
                artikelnr: v.text("artikelnr").filter(|s| !s.trim().is_empty()),
                hersteller: v.text("hersteller").filter(|s| !s.trim().is_empty()),
                gehause: v.text("gehause").filter(|s| !s.trim().is_empty()),
                menge: v.float("menge").unwrap_or(0.0),
                places: places
                    .iter()
                    .filter(|p| p.int("bauteilvariante_id") == Some(id))
                    .map(|p| Place {
                        id: p.int("id").unwrap_or(0),
                        kiste_id: p.int("kiste_id"),
                        kiste: p.text("kiste"),
                        lagernr: p.text("lagernr").filter(|s| !s.trim().is_empty()),
                        menge: p.float("menge").unwrap_or(0.0),
                    })
                    .collect(),
                matched: why.to_string(),
            });
        }
        Ok(out)
    }
}

fn escape_like(s: &str) -> String {
    s.replace(['%', '_'], "")
}

async fn label_candidates(db: &Db, l: &Label, found: &mut Found) -> Result<()> {
    if let Some(pn) = &l.supplier_pn {
        found.add_order_number(db, pn).await?;
    }
    if let Some(mpn) = &l.mpn {
        found.add_mpn(db, mpn).await?;
        if found.is_empty() {
            found.add_name(db, mpn).await?;
        }
    }
    Ok(())
}

async fn plain_candidates(db: &Db, text: &str, found: &mut Found) -> Result<()> {
    found.add_barcode(db, text).await?;
    found.add_order_number(db, text).await?;
    if found.is_empty() {
        found.add_mpn(db, text).await?;
    }
    if found.is_empty() {
        found.add_name(db, text).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data;
    use rxing::Writer;

    /// Draws `text` as `format` with a quiet zone, `scale` pixels per module.
    fn draw(text: &str, format: BarcodeFormat, w: i32, h: i32) -> Gray {
        let m = rxing::MultiFormatWriter.encode(text, &format, w, h).unwrap();
        let (mw, mh) = (m.getWidth(), m.getHeight());
        // white border around it
        let pad = 40;
        let (gw, gh) = (mw + 2 * pad, mh + 2 * pad);
        let mut px = vec![255u8; (gw * gh) as usize];
        for y in 0..mh {
            for x in 0..mw {
                if m.get(x, y) {
                    px[((y + pad) * gw + x + pad) as usize] = 0;
                }
            }
        }
        Gray { w: gw, h: gh, px }
    }

    fn to_png(g: &Gray) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut buf, g.w, g.h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().unwrap();
            let rgb: Vec<u8> = g.px.iter().flat_map(|&p| [p, p, p]).collect();
            wr.write_image_data(&rgb).unwrap();
        }
        buf
    }

    fn to_pgm(g: &Gray) -> Vec<u8> {
        let mut b = format!("P5\n# ElageR\n{} {}\n255\n", g.w, g.h).into_bytes();
        b.extend_from_slice(&g.px);
        b
    }

    #[test]
    fn reads_qr_datamatrix_code128() {
        for (text, fmt, w, h, name) in [
            ("EL-K22", BarcodeFormat::QR_CODE, 300, 300, "qrcode"),
            ("[)>\u{1e}06\u{1d}P296-1395-5-ND\u{1d}1PSN74HC00N\u{1d}Q25\u{1e}\u{04}", BarcodeFormat::DATA_MATRIX, 300, 300, "datamatrix"),
            ("EL-V1234", BarcodeFormat::CODE_128, 600, 160, "code 128"),
        ] {
            let g = draw(text, fmt, w, h);
            let codes = decode(&load_image(&to_png(&g)).unwrap());
            assert_eq!(codes, vec![Code { format: name.into(), text: text.into() }], "{name}");
            let codes = decode(&load_image(&to_pgm(&g)).unwrap());
            assert_eq!(codes.len(), 1, "{name} pgm");
        }
    }

    #[test]
    fn reads_two_codes_and_rotated() {
        // a QR code and a Code 128 side by side
        let a = draw("{pc:C17414,pm:0805W8F1001T5E,qty:100}", BarcodeFormat::QR_CODE, 300, 300);
        let b = draw("4016138112238", BarcodeFormat::EAN_13, 400, 160);
        let (w, h) = (a.w + b.w, a.h.max(b.h));
        let mut px = vec![255u8; (w * h) as usize];
        for (img, x0) in [(&a, 0), (&b, a.w)] {
            for y in 0..img.h {
                for x in 0..img.w {
                    px[(y * w + x0 + x) as usize] = img.px[(y * img.w + x) as usize];
                }
            }
        }
        let codes = decode(&Gray { w, h, px });
        let texts: HashSet<_> = codes.iter().map(|c| c.text.as_str()).collect();
        assert!(texts.contains("{pc:C17414,pm:0805W8F1001T5E,qty:100}"), "{codes:?}");
        assert!(texts.contains("4016138112238"), "{codes:?}");
        // a Code 128 turned by 90°
        let c = draw("EL-V7", BarcodeFormat::CODE_128, 500, 140);
        let mut px = vec![0u8; c.px.len()];
        for y in 0..c.h {
            for x in 0..c.w {
                px[(x * c.h + (c.h - 1 - y)) as usize] = c.px[(y * c.w + x) as usize];
            }
        }
        let codes = decode(&Gray { w: c.h, h: c.w, px });
        assert_eq!(codes.first().map(|c| c.text.as_str()), Some("EL-V7"));
    }

    #[test]
    fn refuses_bad_pictures() {
        assert!(load_image(&[0xff, 0xd8, 0xff, 0xe0]).unwrap_err().to_string().contains("JPEG"));
        assert!(load_image(b"GIF89a").is_err());
        assert!(load_image(b"P5\n10 10\n255\n").unwrap_err().to_string().contains("unvollständig"));
        assert!(load_image(b"P5\n99999 1\n255\n").is_err());
        assert!(load_image(b"P5\n2 1\n65535\n\0\0\0\0").is_err());
        let g = load_image(b"P5 2 1 15 \x00\x0f").unwrap();
        assert_eq!(g.px, vec![0, 255]);
        // an empty picture has no codes
        assert!(decode(&Gray { w: 64, h: 64, px: vec![255; 64 * 64] }).is_empty());
    }

    #[tokio::test]
    async fn resolves_codes_in_the_inventory() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::test_db(dir.path()).await;
        let mut tx = db.begin("t").await.unwrap();
        let shop = crate::db::crud::insert(&mut tx, "adr", &data! {"bezeichnung" => "DigiKey"}).await.unwrap();
        let k = crate::db::crud::insert(&mut tx, "kiste", &data! {"bezeichnung" => "Kiste 22", "lagerort" => "Regal A"}).await.unwrap();
        let p = crate::db::crud::insert(&mut tx, "bauteil", &data! {"tree_typ_id" => 0, "bezeichnung" => "74HC00"}).await.unwrap();
        let v = crate::db::crud::insert(&mut tx, "bauteilvariante", &data! {"bauteil_id" => p, "bezeichnung" => "DIP-14", "artikelnr" => "SN74HC00N"})
            .await
            .unwrap();
        let p2 = crate::db::crud::insert(&mut tx, "bauteil", &data! {"tree_typ_id" => 0, "bezeichnung" => "NE555"}).await.unwrap();
        let v2 =
            crate::db::crud::insert(&mut tx, "bauteilvariante", &data! {"bauteil_id" => p2, "bezeichnung" => "SO-8", "ean" => "4016138112238"}).await.unwrap();
        crate::db::crud::insert(&mut tx, "bauteiladr", &data! {"bauteil_id" => p2, "adr_id" => shop, "bestellnr" => "296-NE555-ND"}).await.unwrap();
        crate::db::crud::insert(
            &mut tx,
            "bauteilkiste",
            &data! {"bauteil_id" => p, "bauteilvariante_id" => v, "kiste_id" => k, "lagernr" => "07", "menge" => 12},
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();

        let r = resolve(&db, Code { format: "code 128".into(), text: format!("EL-V{v}") }).await.unwrap();
        assert_eq!(r.candidates.len(), 1);
        let c = &r.candidates[0];
        assert_eq!((c.part.as_str(), c.matched.as_str(), c.menge), ("74HC00", "Kanban-Karte", 12.0));
        assert_eq!((c.places[0].kiste.as_deref(), c.places[0].lagernr.as_deref()), (Some("Kiste 22"), Some("07")));

        let r = resolve(&db, Code { format: "qrcode".into(), text: format!("EL-K{k}") }).await.unwrap();
        assert_eq!(r.box_.as_ref().map(|b| b.bezeichnung.as_str()), Some("Kiste 22"));

        // DigiKey label: manufacturer number (with a packaging suffix) finds the variant
        let r = resolve(&db, Code { format: "datamatrix".into(), text: "[)>\u{1e}06\u{1d}P296-X-ND\u{1d}1PSN74HC00NE4\u{1d}Q25\u{1e}\u{04}".into() })
            .await
            .unwrap();
        assert!(matches!(&r.meaning, Meaning::Label(l) if l.quantity == Some(25.0)));
        assert_eq!(r.candidates.iter().map(|c| (c.variant_id, c.matched.as_str())).collect::<Vec<_>>(), vec![(v, "Herstellernummer (ähnlich)")]);
        let r = resolve(&db, Code { format: "datamatrix".into(), text: "[)>\u{1e}06\u{1d}1Psn74-hc00n\u{1d}Q5\u{1e}\u{04}".into() }).await.unwrap();
        assert_eq!(r.candidates.iter().map(|c| (c.variant_id, c.matched.as_str())).collect::<Vec<_>>(), vec![(v, "Herstellernummer")]);
        // order number of the part (no variant) stands for its variants
        let r = resolve(&db, Code { format: "datamatrix".into(), text: "[)>\u{1e}06\u{1d}P296-ne555-ND\u{1d}1PXYZ\u{1d}Q5\u{1e}\u{04}".into() }).await.unwrap();
        assert_eq!(r.candidates.iter().map(|c| (c.variant_id, c.matched.as_str())).collect::<Vec<_>>(), vec![(v2, "Bestellnummer")]);
        // EAN of a bag, then a part name
        let r = resolve(&db, Code { format: "ean 13".into(), text: "4016138112238".into() }).await.unwrap();
        assert_eq!(r.candidates[0].variant_id, v2);
        assert!(r.candidates[0].places.is_empty());
        let r = resolve(&db, Code { format: "code 128".into(), text: "ne555".into() }).await.unwrap();
        assert_eq!(r.candidates.iter().map(|c| (c.variant_id, c.matched.as_str())).collect::<Vec<_>>(), vec![(v2, "Name")]);
        // nothing known: no candidates, the label still read
        let r = resolve(&db, Code { format: "qrcode".into(), text: "{pc:C99999,pm:UNKNOWN-PART,qty:10}".into() }).await.unwrap();
        assert!(r.candidates.is_empty());
        assert!(matches!(&r.meaning, Meaning::Label(l) if l.mpn.as_deref() == Some("UNKNOWN-PART")));
    }
}


