//! Access to documents EleLa references by path (project folders, PDFs, datasheets).
//!
//! EleLa stores paths as the Windows client saw them (`\\PDC\Users\…`, `H:\…`,
//! `($P)\Projekt\`). ElageR resolves them in three steps:
//! 1. `($P)` is replaced by the project directory (`param` "VerzProjekt"),
//!    `($B)` by the parts directory ("VerzBauteil").
//! 2. `--path-map FROM=TO` rewrites prefixes (case-insensitive, `\` and `/` equal).
//! 3. The result must lie inside one of the `--doc-root` directories (after resolving
//!    symlinks and `..`). Without `--doc-root` no file is served at all.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct FileAccess {
    /// Canonical directories files may be served from.
    pub roots: Vec<PathBuf>,
    /// Prefix rewrites, normalised to `/` and sorted longest first.
    pub maps: Vec<(String, String)>,
}

/// Directory placeholders EleLa uses at the start of a path.
#[derive(Debug, Clone, Default)]
pub struct Placeholders {
    pub projekt: Option<String>,
    pub bauteil: Option<String>,
}

fn norm(s: &str) -> String {
    s.replace('\\', "/")
}

impl FileAccess {
    pub fn new(roots: &[PathBuf], maps: &[String]) -> anyhow::Result<FileAccess> {
        let mut out = FileAccess::default();
        for r in roots {
            let c = std::fs::canonicalize(r)
                .map_err(|e| anyhow::anyhow!("--doc-root {}: {e}", r.display()))?;
            if !c.is_dir() {
                anyhow::bail!("--doc-root {} ist kein Verzeichnis", r.display());
            }
            out.roots.push(c);
        }
        for m in maps {
            let (from, to) = m
                .split_once('=')
                .ok_or_else(|| anyhow::anyhow!("--path-map erwartet VON=NACH, erhalten: {m}"))?;
            out.maps.push((norm(from.trim()), norm(to.trim())));
        }
        out.maps.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        Ok(out)
    }

    pub fn enabled(&self) -> bool {
        !self.roots.is_empty()
    }

    /// Turns an EleLa path into a local path (no access check yet).
    pub fn translate(&self, raw: &str, ph: &Placeholders) -> Option<PathBuf> {
        let mut s = raw.trim().trim_matches('"').to_string();
        if let Some(rest) = s.strip_prefix("file://") {
            s = rest.to_string();
        }
        for (token, val) in [("($P)", &ph.projekt), ("($B)", &ph.bauteil)] {
            if s.len() >= token.len() && s[..token.len()].eq_ignore_ascii_case(token) {
                let base = val.as_deref().filter(|v| !v.trim().is_empty())?;
                let rest = s[token.len()..].trim_start_matches(['\\', '/']);
                s = format!("{}/{}", base.trim_end_matches(['\\', '/']), rest);
            }
        }
        if s.starts_with("($") {
            return None; // unknown placeholder
        }
        let mut s = norm(&s);
        for (from, to) in &self.maps {
            if s.len() >= from.len() && s[..from.len()].eq_ignore_ascii_case(from) {
                s = format!("{}{}", to, &s[from.len()..]);
                break;
            }
        }
        let p = PathBuf::from(s.trim_end_matches('/').to_string() + if s == "/" { "/" } else { "" });
        p.is_absolute().then_some(p)
    }

    /// Local, existing path inside a document root – or None.
    pub fn resolve(&self, raw: &str, ph: &Placeholders) -> Option<PathBuf> {
        let p = self.translate(raw, ph)?;
        let c = std::fs::canonicalize(&p).ok()?;
        self.allowed(&c).then_some(c)
    }

    pub fn allowed(&self, canonical: &Path) -> bool {
        self.roots.iter().any(|r| canonical.starts_with(r))
    }
}

/// Rough file category for the GUI and the AI: pdf, kicad, gerber, image, cad, doc, archive, other.
pub fn classify(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    match ext {
        "pdf" => "pdf",
        "kicad_pro" | "kicad_sch" | "kicad_pcb" | "kicad_sym" | "kicad_mod" | "kicad_prl" | "kicad_dru"
        | "kicad_wks" | "pro" | "sch" | "lib" | "net" | "dcm" => "kicad",
        "gbr" | "gbrjob" | "gtl" | "gbl" | "gto" | "gbo" | "gts" | "gbs" | "gtp" | "gbp" | "gko" | "gm1"
        | "gml" | "gtd" | "gbd" | "drl" | "xln" | "exc" | "g1" | "g2" | "g3" | "g4" => "gerber",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => "image",
        "step" | "stp" | "stl" | "wrl" | "3mf" | "f3d" | "fcstd" | "dxf" => "cad",
        "zip" | "7z" | "rar" | "tar" | "gz" => "archive",
        "txt" | "md" | "doc" | "docx" | "odt" | "xls" | "xlsx" | "ods" | "csv" | "rtf" => "doc",
        _ => "other",
    }
}

/// Recursively collects files below `dir` (depth-limited, hidden entries skipped).
pub fn find_files(fa: &FileAccess, dir: &Path, max_depth: usize, limit: usize) -> Vec<(PathBuf, std::fs::Metadata)> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            // follow symlinks only when they stay inside a document root
            let Ok(c) = std::fs::canonicalize(e.path()) else { continue };
            if !fa.allowed(&c) {
                continue;
            }
            let Ok(m) = std::fs::metadata(&c) else { continue };
            if m.is_dir() {
                if depth + 1 < max_depth {
                    stack.push((e.path(), depth + 1));
                }
            } else if out.len() < limit {
                out.push((e.path(), m));
            } else {
                return out;
            }
        }
    }
    out
}

/// Zips all files below `dir` (paths relative to `dir`).
pub fn zip_dir(fa: &FileAccess, dir: &Path, max_bytes: u64) -> anyhow::Result<Vec<u8>> {
    use std::io::Write;
    let files = find_files(fa, dir, 8, 20_000);
    let total: u64 = files.iter().map(|(_, m)| m.len()).sum();
    if total > max_bytes {
        anyhow::bail!("Ordner ist zu groß für ein ZIP ({} MB)", total / 1_048_576);
    }
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (p, _) in files {
        let rel = p.strip_prefix(dir).unwrap_or(&p).to_string_lossy().replace('\\', "/");
        zw.start_file(rel, opts)?;
        zw.write_all(&std::fs::read(&p)?)?;
    }
    Ok(zw.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translate_placeholders_and_maps() {
        let fa = FileAccess {
            roots: vec![],
            maps: vec![("//PDC/Users".into(), "/srv/pdc".into()), ("H:".into(), "/mnt/h".into())],
        };
        let ph = Placeholders { projekt: Some(r"\\PDC\Users\joerg\Projekte".into()), bauteil: None };
        assert_eq!(
            fa.translate(r"($P)\Demo Unterspannungswächter\", &ph),
            Some(PathBuf::from("/srv/pdc/joerg/Projekte/Demo Unterspannungswächter"))
        );
        assert_eq!(fa.translate(r"h:\Joerg\x.pdf", &ph), Some(PathBuf::from("/mnt/h/Joerg/x.pdf")));
        assert_eq!(fa.translate(r"//pdc/users/a.pdf", &ph), Some(PathBuf::from("/srv/pdc/a.pdf")));
        // unknown or empty placeholder, relative paths → nothing
        assert_eq!(fa.translate(r"($B)\a.pdf", &ph), None);
        assert_eq!(fa.translate(r"($X)\a.pdf", &ph), None);
        assert_eq!(fa.translate("relativ/a.pdf", &ph), None);
    }

    #[test]
    fn classify_kicad_and_gerber() {
        assert_eq!(classify("USP.kicad_pcb"), "kicad");
        assert_eq!(classify("USP-F_Cu.GTL"), "gerber");
        assert_eq!(classify("USP-PTH.drl"), "gerber");
        assert_eq!(classify("Handbuch.PDF"), "pdf");
        assert_eq!(classify("README"), "other");
    }

    #[test]
    fn resolve_stays_inside_roots() {
        let base = std::env::temp_dir().join(format!("elager-files-test-{}", std::process::id()));
        let root = base.join("root");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("sub/a.pdf"), b"%PDF").unwrap();
        std::fs::write(base.join("geheim.txt"), b"x").unwrap();
        let fa = FileAccess::new(&[root.clone()], &[]).unwrap();
        let ph = Placeholders::default();
        assert!(fa.resolve(root.join("sub/a.pdf").to_str().unwrap(), &ph).is_some());
        // .. out of the root, and a symlink pointing outside, are refused
        assert!(fa.resolve(root.join("sub/../../geheim.txt").to_str().unwrap(), &ph).is_none());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(base.join("geheim.txt"), root.join("link.txt")).unwrap();
            assert!(fa.resolve(root.join("link.txt").to_str().unwrap(), &ph).is_none());
        }
        assert!(fa.resolve("/etc/passwd", &ph).is_none());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
