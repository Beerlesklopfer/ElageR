// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Git repositories of project folders: revisions are annotated tags
//! `v<Version>-<Revision>` in the project's own repository.
//!
//! Runs the `git` program (Git for Windows on Windows; `ELAGER_GIT` overrides
//! the path). Hooks and the file-system monitor are switched off for every
//! call: the folder comes from the database, and a repository there must not
//! make ElageR run programs it names.

use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

/// Longest a single git call may take (network shares can be slow).
const TIMEOUT: Duration = Duration::from_secs(120);

/// `.gitignore` written into a new repository: KiCad's local and generated files.
pub const KICAD_GITIGNORE: &str = "\
# KiCad: local state, locks, backups and caches (written by ElageR)
*.lck
~*.lck
*.kicad_prl
*-backups/
_autosave-*
\\#auto_saved_files\\#
fp-info-cache
*.bak
*-bak
*.kicad_sch-bak
*.kicad_pcb-bak
.history/
# SolidCraft / FreeCAD backups
*.FCBak
# Operating systems
.DS_Store
Thumbs.db
desktop.ini
";

fn program() -> String {
    std::env::var("ELAGER_GIT").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "git".into())
}

/// Output of one git call.
struct Out {
    ok: bool,
    stdout: Vec<u8>,
    stderr: String,
}

impl Out {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim_end().to_string()
    }
    /// Last lines of stderr for an error message.
    fn reason(&self) -> String {
        let lines: Vec<&str> = self.stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        lines[lines.len().saturating_sub(2)..].join(" / ")
    }
}

/// Runs git in `dir`. `identity` supplies author/committer when the user has none configured.
async fn run(dir: &Path, args: &[&str], identity: Option<&(String, String)>) -> Result<Out> {
    let mut cmd = tokio::process::Command::new(program());
    // A hooks directory that does not exist: no hook can run.
    let no_hooks = std::env::temp_dir().join("elager-no-git-hooks");
    cmd.arg("-C")
        .arg(dir)
        .arg("-c")
        .arg(format!("core.hooksPath={}", no_hooks.display()))
        .args(["-c", "core.fsmonitor=false", "-c", "commit.gpgSign=false", "-c", "tag.gpgSign=false"]);
    if let Some((name, mail)) = identity {
        cmd.arg("-c").arg(format!("user.name={name}")).arg("-c").arg(format!("user.email={mail}"));
    }
    cmd.args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = match tokio::time::timeout(TIMEOUT, cmd.output()).await {
        Err(_) => bail!("git hat nach {} Sekunden nicht geantwortet", TIMEOUT.as_secs()),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            bail!("git nicht gefunden (Git installieren oder ELAGER_GIT auf das Programm setzen)")
        }
        Ok(Err(e)) => bail!("git konnte nicht gestartet werden: {e}"),
        Ok(Ok(o)) => o,
    };
    Ok(Out { ok: out.status.success(), stdout: out.stdout, stderr: String::from_utf8_lossy(&out.stderr).into_owned() })
}

async fn must(dir: &Path, args: &[&str], identity: Option<&(String, String)>) -> Result<Out> {
    let o = run(dir, args, identity).await?;
    if !o.ok {
        bail!("git {}: {}", args.first().unwrap_or(&""), o.reason());
    }
    Ok(o)
}

/// One revision tag.
#[derive(Debug, Clone, Serialize)]
pub struct Tag {
    pub name: String,
    /// Commit the tag points to.
    pub commit: String,
    /// Tag date (annotated) or commit date, ISO 8601.
    pub date: String,
    /// First line of the tag message.
    pub subject: String,
}

/// State of a project folder's repository.
#[derive(Debug, Serialize)]
pub struct RepoState {
    /// The folder is the top level of its own repository.
    pub repo: bool,
    /// Top level of an enclosing repository when the folder is not its own one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_repo: Option<String>,
    pub branch: Option<String>,
    pub head: Option<String>,
    /// Changed or untracked files (porcelain lines), at most 50.
    pub changes: Vec<String>,
    pub tags: Vec<Tag>,
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (dunce_canon(a), dunce_canon(b)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Canonical path; on Windows without the `\\?\` prefix git does not print.
fn dunce_canon(p: &Path) -> Option<PathBuf> {
    let c = std::fs::canonicalize(p).ok()?;
    #[cfg(windows)]
    {
        let s = c.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return Some(PathBuf::from(format!(r"\\{rest}")));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return Some(PathBuf::from(rest));
        }
    }
    Some(c)
}

/// Top level of the repository `dir` belongs to, if any.
async fn toplevel(dir: &Path) -> Result<Option<PathBuf>> {
    let o = run(dir, &["rev-parse", "--show-toplevel"], None).await?;
    if o.ok {
        return Ok(Some(PathBuf::from(o.text())));
    }
    // "dubious ownership" must not read as "no repository": ElageR would offer git init.
    if o.stderr.contains("dubious ownership") {
        bail!(
            "git verweigert den Zugriff auf das Repository (gehört einem anderen Benutzer): {}",
            o.reason()
        );
    }
    Ok(None)
}

pub async fn state(dir: &Path) -> Result<RepoState> {
    let mut st = RepoState { repo: false, parent_repo: None, branch: None, head: None, changes: vec![], tags: vec![] };
    let Some(top) = toplevel(dir).await? else { return Ok(st) };
    if !same_dir(&top, dir) {
        st.parent_repo = Some(top.display().to_string());
        return Ok(st);
    }
    st.repo = true;
    let b = run(dir, &["symbolic-ref", "--short", "-q", "HEAD"], None).await?;
    st.branch = b.ok.then(|| b.text()).filter(|s| !s.is_empty());
    let h = run(dir, &["rev-parse", "-q", "--verify", "HEAD"], None).await?;
    st.head = h.ok.then(|| h.text()).filter(|s| !s.is_empty());
    st.changes = changes(dir).await?;
    st.tags = tags(dir).await?;
    Ok(st)
}

/// Uncommitted changes (porcelain v1 lines, untracked files included), at most 50.
pub async fn changes(dir: &Path) -> Result<Vec<String>> {
    let o = must(dir, &["status", "--porcelain", "--untracked-files=normal"], None).await?;
    Ok(o.text().lines().filter(|l| !l.trim().is_empty()).take(50).map(String::from).collect())
}

/// Revision tags `v*`, newest first.
pub async fn tags(dir: &Path) -> Result<Vec<Tag>> {
    let o = must(
        dir,
        &[
            "for-each-ref",
            "--sort=-creatordate",
            "--format=%(refname:short)%09%(*objectname)%(objectname)%09%(objecttype)%09%(creatordate:iso-strict)%09%(contents:subject)",
            "refs/tags/v*",
        ],
        None,
    )
    .await?;
    let mut out = Vec::new();
    for l in o.text().lines() {
        let f: Vec<&str> = l.splitn(5, '\t').collect();
        if f.len() < 5 {
            continue;
        }
        // annotated: "%(*objectname)%(objectname)" = commit followed by the tag object's id
        let commit = if f[2] == "tag" { f[1].get(..40).unwrap_or(f[1]) } else { f[1] };
        out.push(Tag { name: f[0].into(), commit: commit.into(), date: f[3].into(), subject: f[4].into() });
    }
    Ok(out)
}

/// Identity for commits and tags when git has none configured.
async fn identity_for(dir: &Path, user: &str, computer: &str) -> Result<Option<(String, String)>> {
    let name = run(dir, &["config", "user.name"], None).await?;
    let mail = run(dir, &["config", "user.email"], None).await?;
    if name.ok && mail.ok && !name.text().is_empty() && !mail.text().is_empty() {
        return Ok(None);
    }
    let user = if user.trim().is_empty() { "ElageR" } else { user.trim() };
    let host = if computer.trim().is_empty() { "localhost" } else { computer.trim() };
    let local: String = user.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' }).collect();
    Ok(Some((user.to_string(), format!("{local}@{host}"))))
}

/// Creates a repository in `dir`: `.gitignore` for KiCad (unless present),
/// all files added, first commit. Refuses a folder inside another repository.
pub async fn init(dir: &Path, user: &str, computer: &str, message: &str) -> Result<String> {
    if !dir.is_dir() {
        bail!("Projektordner {} existiert nicht", dir.display());
    }
    if let Some(top) = toplevel(dir).await? {
        if same_dir(&top, dir) {
            bail!("{} ist bereits ein Git-Repository", dir.display());
        }
        bail!("{} liegt im Repository {}; ein eigenes Repository darin legt ElageR nicht an", dir.display(), top.display());
    }
    must(dir, &["init", "-q", "-b", "main"], None).await?;
    let gi = dir.join(".gitignore");
    if !gi.exists() {
        tokio::fs::write(&gi, KICAD_GITIGNORE).await?;
    }
    must(dir, &["add", "-A"], None).await?;
    let id = identity_for(dir, user, computer).await?;
    must(dir, &["commit", "-q", "--allow-empty", "-m", message], id.as_ref()).await?;
    Ok(must(dir, &["rev-parse", "HEAD"], None).await?.text())
}

/// Tag name for a revision: `v<version>-<revision>`.
pub fn tag_name(version: &str, revision: &str) -> Result<String> {
    let ok = |s: &str| !s.is_empty() && s.len() <= 30 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_');
    let (v, r) = (version.trim(), revision.trim());
    let v = v.strip_prefix(['v', 'V']).filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit())).unwrap_or(v);
    if !ok(v) {
        bail!("Version „{version}“: nur Buchstaben, Ziffern, Punkt und Unterstrich, höchstens 30 Zeichen");
    }
    if !ok(r) {
        bail!("Revision „{revision}“: nur Buchstaben, Ziffern, Punkt und Unterstrich, höchstens 30 Zeichen");
    }
    if v.starts_with('.') || v.ends_with('.') || v.contains("..") || r.starts_with('.') || r.ends_with('.') || r.contains("..") {
        bail!("Version und Revision dürfen nicht mit einem Punkt beginnen oder enden");
    }
    Ok(format!("v{v}-{r}"))
}

/// Tag `name` on HEAD (annotated). The working tree must be clean and the tag new.
/// Returns the commit.
pub async fn create_tag(dir: &Path, name: &str, message: &str, user: &str, computer: &str) -> Result<String> {
    let st = state(dir).await?;
    if !st.repo {
        return Err(match st.parent_repo {
            Some(p) => anyhow!("Der Projektordner liegt im Repository {p}; Revisionen brauchen ein eigenes Repository je Projekt"),
            None => anyhow!("Der Projektordner ist kein Git-Repository – zuerst „Repository anlegen“"),
        });
    }
    let Some(head) = st.head else { bail!("Das Repository hat noch keinen Commit") };
    if !st.changes.is_empty() {
        let n = st.changes.len();
        let list: Vec<&str> = st.changes.iter().take(5).map(|l| l.get(3..).unwrap_or(l)).collect();
        bail!(
            "Projektordner hat {}{} nicht eingecheckte Änderung(en): {}{} – erst committen",
            if n >= 50 { "mindestens " } else { "" },
            n,
            list.join(", "),
            if n > 5 { " …" } else { "" }
        );
    }
    if st.tags.iter().any(|t| t.name == name) || run(dir, &["rev-parse", "-q", "--verify", &format!("refs/tags/{name}")], None).await?.ok {
        bail!("Tag {name} gibt es im Repository schon");
    }
    must(dir, &["check-ref-format", &format!("refs/tags/{name}")], None).await?;
    let id = identity_for(dir, user, computer).await?;
    must(dir, &["tag", "-a", name, "-m", message, &head], id.as_ref()).await?;
    Ok(head)
}

/// Removes a tag again (rollback when the database step fails).
pub async fn delete_tag(dir: &Path, name: &str) -> Result<()> {
    must(dir, &["tag", "-d", name], None).await.map(|_| ())
}

/// Commit a tag points to, if the tag exists.
pub async fn tag_commit(dir: &Path, name: &str) -> Result<Option<String>> {
    let o = run(dir, &["rev-parse", "-q", "--verify", &format!("refs/tags/{name}^{{commit}}")], None).await?;
    Ok(o.ok.then(|| o.text()))
}

/// ZIP of the files of a tag (`git archive`), with the folder `<prefix>/` inside.
pub async fn archive_zip(dir: &Path, tag: &str, prefix: &str) -> Result<Vec<u8>> {
    if tag_commit(dir, tag).await?.is_none() {
        bail!("Tag {tag} gibt es im Repository nicht");
    }
    let pre = format!("--prefix={prefix}/");
    let o = must(dir, &["archive", "--format=zip", &pre, &format!("refs/tags/{tag}")], None).await?;
    Ok(o.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(tag_name("1.0", "A").unwrap(), "v1.0-A");
        assert_eq!(tag_name("v2.1", "B").unwrap(), "v2.1-B");
        assert_eq!(tag_name(" 3 ", " c ").unwrap(), "v3-c");
        assert!(tag_name("1.0", "").is_err());
        assert!(tag_name("1 0", "A").is_err());
        assert!(tag_name("1..0", "A").is_err());
        assert!(tag_name("1.0", "A/B").is_err());
        assert!(tag_name("1.0.", "A").is_err());
    }

    fn git_available() -> bool {
        std::process::Command::new(program()).arg("--version").output().is_ok_and(|o| o.status.success())
    }

    #[tokio::test]
    async fn init_tag_archive() {
        if !git_available() {
            eprintln!("git fehlt – Test übersprungen");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().join("Board");
        std::fs::create_dir(&d).unwrap();
        std::fs::write(d.join("Board.kicad_pro"), "{}").unwrap();
        std::fs::write(d.join("Board.kicad_prl"), "{}").unwrap();
        // isolated from the user's git config
        std::env::set_var("GIT_CONFIG_GLOBAL", tmp.path().join("gitconfig"));
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");

        assert!(!state(&d).await.unwrap().repo);
        let first = init(&d, "Tester", "pc", "Ausgangsstand").await.unwrap();
        assert!(init(&d, "Tester", "pc", "x").await.is_err(), "zweites init");
        let st = state(&d).await.unwrap();
        assert!(st.repo && st.changes.is_empty(), "{st:?}");
        assert_eq!(st.head.as_deref(), Some(first.as_str()));
        // the KiCad local state file is ignored
        let files = must(&d, &["ls-files"], None).await.unwrap().text();
        assert!(files.contains("Board.kicad_pro") && !files.contains("kicad_prl"), "{files}");

        // subfolder of a repository: no own repository, no tag
        let sub = d.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let s = state(&sub).await.unwrap();
        assert!(!s.repo && s.parent_repo.is_some());
        assert!(init(&sub, "T", "pc", "x").await.is_err());

        // dirty tree blocks the tag
        std::fs::write(d.join("neu.txt"), "x").unwrap();
        let e = create_tag(&d, "v1.0-A", "Rev A", "T", "pc").await.unwrap_err().to_string();
        assert!(e.contains("neu.txt"), "{e}");
        std::fs::remove_file(d.join("neu.txt")).unwrap();
        std::fs::remove_dir(&sub).unwrap();

        let c = create_tag(&d, "v1.0-A", "Rev A\n\nDetails", "T", "pc").await.unwrap();
        assert_eq!(c, first);
        assert!(create_tag(&d, "v1.0-A", "nochmal", "T", "pc").await.is_err());
        let t = tags(&d).await.unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!((t[0].name.as_str(), t[0].commit.as_str(), t[0].subject.as_str()), ("v1.0-A", first.as_str(), "Rev A"));
        assert_eq!(tag_commit(&d, "v1.0-A").await.unwrap().as_deref(), Some(first.as_str()));

        let zip = archive_zip(&d, "v1.0-A", "Board-v1.0-A").await.unwrap();
        assert!(zip.starts_with(b"PK"));
        let want: &[u8] = b"Board-v1.0-A/Board.kicad_pro";
        assert!(zip.windows(want.len()).any(|w| w == want));
        assert!(archive_zip(&d, "v9-Z", "x").await.is_err());

        delete_tag(&d, "v1.0-A").await.unwrap();
        assert!(tags(&d).await.unwrap().is_empty());
    }
}
