// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Knowledge base as a small wiki: the Markdown in `wissen.Beschreibung` is
//! rendered to HTML on the server (EleLa keeps seeing the plain text).
//!
//! Safe by construction: raw HTML of the source is dropped, links and images
//! only keep http, https, mailto and in-app addresses (`#/…`), anything else
//! is shown as plain text. Wiki links point into the app:
//! `[[Title]]` → knowledge entry with that title (case-insensitive; a missing
//! one is marked and offers to create it), `[[bauteil:548]]` → part,
//! `[[kiste:5]]` → box, `[[…|Label]]` keeps its label. Single line breaks
//! stay line breaks, as in the plain texts written in EleLa.

use super::not_found;
use crate::db::{Db, Row, RowExt, Value};
use anyhow::Result;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use pulldown_cmark::{html, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd};
use serde::Serialize;
use std::collections::HashMap;

/// A wiki link of a page, resolved against the database.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WikiLink {
    /// The target as written, e.g. "Löten" or "bauteil:548".
    pub target: String,
    /// seite, bauteil or kiste
    pub art: &'static str,
    /// Id of the page, part or box; None = not found.
    pub id: Option<i64>,
    /// In-app address (`#/knowledge/3`, `#/parts/548`, `#/storage/5`); a missing
    /// page gets the address that creates it, a missing part or box none.
    pub href: Option<String>,
    /// Text shown: the label, else the name of the part or box, else the target.
    pub label: String,
    pub exists: bool,
}

/// Markdown rendered to HTML, with the wiki links found in it.
#[derive(Debug, Serialize)]
pub struct Rendered {
    pub html: String,
    pub links: Vec<WikiLink>,
}

/// A knowledge entry with its text rendered.
#[derive(Debug, Serialize)]
pub struct WikiPage {
    #[serde(flatten)]
    pub row: Row,
    pub html: String,
    pub links: Vec<WikiLink>,
}

enum Target {
    Page(String),
    Part(i64),
    Box(i64),
}

/// The target of a wiki link as the parser gives it. In a table cell the pipe before
/// the label is written `\|`; the parser leaves the backslash on the target.
fn wiki_target(dest: &str, pothole: bool) -> &str {
    if pothole {
        dest.strip_suffix('\\').unwrap_or(dest)
    } else {
        dest
    }
}

fn parse_target(t: &str) -> Target {
    let t = t.trim();
    if let Some((k, v)) = t.split_once(':') {
        if let Ok(n) = v.trim().parse::<i64>() {
            match k.trim().to_lowercase().as_str() {
                "bauteil" | "part" => return Target::Part(n),
                "kiste" | "box" => return Target::Box(n),
                _ => {}
            }
        }
    }
    Target::Page(t.to_string())
}

/// Titles compare trimmed and with Unicode case folding (SQLite's LOWER only folds ASCII).
fn title_key(t: &str) -> String {
    t.trim().to_lowercase()
}

/// What the wiki links of a text point to: knowledge titles, part and box names.
#[derive(Debug, Default)]
pub struct Resolver {
    /// (id, title) of the knowledge entries, by id
    pub pages: Vec<(i64, String)>,
    pub parts: HashMap<i64, String>,
    pub boxes: HashMap<i64, String>,
}

impl Resolver {
    /// Loads only what the wiki links of `md` need.
    pub async fn load(db: &Db, md: &str) -> Result<Resolver> {
        let mut r = Resolver::default();
        let (mut pages, mut parts, mut boxes) = (false, vec![], vec![]);
        for ev in Parser::new_ext(md, options()) {
            if let Event::Start(Tag::Link { link_type: LinkType::WikiLink { has_pothole }, dest_url, .. }) = ev {
                match parse_target(wiki_target(&dest_url, has_pothole)) {
                    Target::Page(_) => pages = true,
                    Target::Part(n) => parts.push(n),
                    Target::Box(n) => boxes.push(n),
                }
            }
        }
        if pages {
            r.pages = all_titles(db).await?;
        }
        r.parts = names(db, "bauteil", parts).await?;
        r.boxes = names(db, "kiste", boxes).await?;
        Ok(r)
    }

    fn page(&self, title: &str) -> Option<i64> {
        let k = title_key(title);
        self.pages.iter().find(|(_, t)| title_key(t) == k).map(|(id, _)| *id)
    }

    pub fn resolve(&self, target: &str, label: Option<&str>) -> WikiLink {
        let label = label.map(str::trim).filter(|l| !l.is_empty());
        let target = target.trim().to_string();
        match parse_target(&target) {
            Target::Page(t) => match self.page(&t) {
                Some(id) => WikiLink { label: label.unwrap_or(&t).to_string(), art: "seite", id: Some(id), href: Some(format!("#/knowledge/{id}")), exists: true, target },
                None => WikiLink {
                    label: label.unwrap_or(&t).to_string(),
                    art: "seite",
                    id: None,
                    href: Some(format!("#/knowledge?new={}", utf8_percent_encode(&t, NON_ALPHANUMERIC))),
                    exists: false,
                    target,
                },
            },
            Target::Part(n) => self.named("bauteil", n, self.parts.get(&n), "parts", label, target),
            Target::Box(n) => self.named("kiste", n, self.boxes.get(&n), "storage", label, target),
        }
    }

    fn named(&self, art: &'static str, n: i64, name: Option<&String>, view: &str, label: Option<&str>, target: String) -> WikiLink {
        let exists = name.is_some();
        let label = label.map(str::to_string).or_else(|| name.filter(|s| !s.trim().is_empty()).cloned()).unwrap_or_else(|| target.clone());
        WikiLink { art, id: exists.then_some(n), href: exists.then(|| format!("#/{view}/{n}")), label, exists, target }
    }
}

async fn all_titles(db: &Db) -> Result<Vec<(i64, String)>> {
    let rows = db.query("SELECT ID, Bezeichnung FROM wissen ORDER BY ID", &[]).await?;
    Ok(rows.iter().filter_map(|r| Some((r.int("id")?, r.text("bezeichnung").unwrap_or_default()))).collect())
}

/// Names (`Bezeichnung`) of the rows with these ids; only called with "bauteil" and "kiste".
async fn names(db: &Db, table: &str, mut ids: Vec<i64>) -> Result<HashMap<i64, String>> {
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let marks = vec!["?"; ids.len()].join(", ");
    let params: Vec<Value> = ids.iter().map(|i| Value::Int(*i)).collect();
    let rows = db.query(&format!("SELECT ID, Bezeichnung FROM {table} WHERE ID IN ({marks})"), &params).await?;
    Ok(rows.iter().filter_map(|r| Some((r.int("id")?, r.text("bezeichnung").unwrap_or_default()))).collect())
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_WIKILINKS
}

/// Only these link targets stay links; anything else (javascript:, data:, file: …) becomes text.
fn safe_url(link_type: LinkType, url: &str) -> bool {
    if link_type == LinkType::Email {
        // `<name@example.org>`: checked by the parser, written out as mailto:
        return true;
    }
    let u = url.trim_start().to_ascii_lowercase();
    ["http://", "https://", "mailto:", "#/"].iter().any(|p| u.starts_with(p))
}

/// Pictures load in every reader's browser (and the preview on every key): only
/// ElageR's own (`/api/photos/…`, `#/…`), never another server (tracking, or a GET
/// against a device in the intranet). "//host" and "/\\host" lead to other servers.
fn own_image(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("#/") || (u.starts_with('/') && !u.starts_with("//") && !u.contains('\\'))
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

/// `data-target` is the target as written and `data-label` the label, only when one was
/// given (`[[Ziel|Beschriftung]]`): the visual editor turns the element back into the
/// same wiki link.
fn link_html(l: &WikiLink, explicit_label: bool) -> String {
    let label = esc(&l.label);
    let mut data = format!("data-wiki=\"{}\" data-target=\"{}\"", l.art, esc(&l.target));
    if explicit_label {
        data.push_str(&format!(" data-label=\"{label}\""));
    }
    match (&l.href, l.exists) {
        (Some(h), true) => format!("<a class=\"wiki\" {data} href=\"{}\">{label}</a>", esc(h)),
        (Some(h), false) => format!("<a class=\"wiki missing\" {data} data-new=\"{}\" href=\"{}\">{label}</a>", esc(&l.target), esc(h)),
        (None, _) => format!("<span class=\"wiki missing\" {data}>{label}</span>"),
    }
}

/// An open link or image of the source and what becomes of it.
enum Open {
    Keep,
    Drop,
    /// a picture from another server: a link to it, the alt text as link text
    ImageLink,
    /// `depth`: links opened inside the label (an autolink), closed before the wiki link
    Wiki { target: String, pothole: bool, label: String, depth: usize },
}

/// Renders Markdown to safe HTML with the wiki links resolved by `r`.
pub fn render(md: &str, r: &Resolver) -> Rendered {
    let mut out: Vec<Event> = vec![];
    let mut links = vec![];
    let mut open: Vec<Open> = vec![];
    for ev in Parser::new_ext(md, options()) {
        // text inside a wiki link is its label
        if let Some(Open::Wiki { label, depth, .. }) = open.last_mut() {
            match &ev {
                Event::Text(t) | Event::Code(t) => {
                    label.push_str(t);
                    continue;
                }
                Event::Start(Tag::Link { .. }) | Event::Start(Tag::Image { .. }) => {
                    *depth += 1;
                    continue;
                }
                Event::End(TagEnd::Link) | Event::End(TagEnd::Image) if *depth > 0 => {
                    *depth -= 1;
                    continue;
                }
                Event::End(TagEnd::Link) => {}
                _ => continue,
            }
        }
        match ev {
            // raw HTML of the source never reaches the page
            Event::Html(_) | Event::InlineHtml(_) => {}
            // EleLa's texts are plain text: a line break stays a line break
            Event::SoftBreak => out.push(Event::HardBreak),
            Event::Start(Tag::Link { link_type: LinkType::WikiLink { has_pothole }, dest_url, .. }) => {
                open.push(Open::Wiki { target: wiki_target(&dest_url, has_pothole).to_string(), pothole: has_pothole, label: String::new(), depth: 0 });
            }
            Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
                if own_image(&dest_url) {
                    open.push(Open::Keep);
                    out.push(Event::Start(Tag::Image { link_type, dest_url, title, id }));
                } else if safe_url(link_type, &dest_url) {
                    open.push(Open::ImageLink);
                    out.push(Event::Start(Tag::Link { link_type: LinkType::Inline, dest_url, title, id }));
                } else {
                    // the alt text stays as plain text
                    open.push(Open::Drop);
                }
            }
            Event::Start(Tag::Link { link_type, ref dest_url, .. }) => {
                if safe_url(link_type, dest_url) {
                    open.push(Open::Keep);
                    out.push(ev);
                } else {
                    // the link text stays as plain text
                    open.push(Open::Drop);
                }
            }
            Event::End(TagEnd::Link) | Event::End(TagEnd::Image) => match open.pop() {
                Some(Open::Keep) | None => out.push(ev),
                Some(Open::Drop) => {}
                Some(Open::ImageLink) => out.push(Event::End(TagEnd::Link)),
                // `[[ ]]`: no page to link to, the text stays as written
                Some(Open::Wiki { target, pothole, label, .. }) if target.trim().is_empty() => {
                    out.push(Event::Text(CowStr::from(if pothole { label } else { format!("[[{target}]]") })));
                }
                Some(Open::Wiki { target, pothole, label, .. }) => {
                    let explicit = pothole && !label.trim().is_empty();
                    let l = r.resolve(&target, pothole.then_some(label.as_str()));
                    out.push(Event::InlineHtml(CowStr::from(link_html(&l, explicit))));
                    links.push(l);
                }
            },
            ev => out.push(ev),
        }
    }
    let mut html = String::with_capacity(md.len() * 3 / 2);
    html::push_html(&mut html, out.into_iter());
    Rendered { html, links }
}

/// Renders Markdown, resolving its wiki links against the database.
pub async fn render_markdown(db: &Db, md: &str) -> Result<Rendered> {
    let r = Resolver::load(db, md).await?;
    Ok(render(md, &r))
}

/// A knowledge entry by id or title (case-insensitive), with its text rendered.
pub async fn page(db: &Db, id: Option<i64>, title: Option<&str>) -> Result<WikiPage> {
    let id = match (id, title.map(str::trim).filter(|t| !t.is_empty())) {
        (Some(id), _) => id,
        (None, Some(t)) => {
            let k = title_key(t);
            all_titles(db)
                .await?
                .into_iter()
                .find(|(_, x)| title_key(x) == k)
                .map(|(id, _)| id)
                .ok_or_else(|| not_found(format!("Wissenseintrag '{t}' nicht gefunden")))?
        }
        (None, None) => return Err(super::invalid("Id oder Titel des Wissenseintrags fehlt")),
    };
    let row = db
        .query_one("SELECT ID, Bezeichnung, Thema, Beschreibung, Status, Handbuch, AendDatum FROM wissen WHERE ID = ?", &[Value::Int(id)])
        .await?
        .ok_or_else(|| not_found(format!("Wissenseintrag #{id} nicht gefunden")))?;
    let md = row.text("beschreibung").unwrap_or_default();
    let Rendered { html, links } = render_markdown(db, &md).await?;
    Ok(WikiPage { row, html, links })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolver() -> Resolver {
        Resolver {
            pages: vec![(3, "Löten".into()), (7, "ESD-Schutz".into())],
            parts: HashMap::from([(548, "NE555".to_string())]),
            boxes: HashMap::from([(5, "Kiste 5".to_string())]),
        }
    }
    fn html(md: &str) -> String {
        render(md, &resolver()).html
    }

    #[test]
    fn markdown_basics() {
        let h = html("# Titel\n\n**fett** ~~weg~~\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] erledigt\n");
        assert!(h.contains("<h1>Titel</h1>"), "{h}");
        assert!(h.contains("<strong>fett</strong>") && h.contains("<del>weg</del>"), "{h}");
        assert!(h.contains("<table>") && h.contains("<td>2</td>"), "{h}");
        assert!(h.contains("type=\"checkbox\""), "{h}");
        // plain text from EleLa keeps its lines
        assert_eq!(html("Zeile 1\r\nZeile 2").trim(), "<p>Zeile 1<br />\nZeile 2</p>");
    }

    #[test]
    fn raw_html_dropped() {
        let h = html("vor <script>alert(1)</script> nach\n\n<div onclick=\"x()\">block</div>\n\n<img src=x onerror=alert(1)>");
        assert!(!h.contains("<script") && !h.contains("<div") && !h.contains("<img") && !h.contains("onerror"), "{h}");
        assert!(h.contains("vor") && h.contains("nach"), "{h}");
        // text that looks like HTML in code stays visible, escaped
        assert!(html("`<b>`").contains("<code>&lt;b&gt;</code>"));
    }

    #[test]
    fn unsafe_links_become_text() {
        let h = html("[klick](javascript:alert(1)) [Daten](data:text/html;base64,xx) [ok](https://example.org/a) [mail](mailto:a@example.org) [app](#/parts/1) <https://example.org/auto>");
        assert!(!h.contains("javascript") && !h.contains("data:"), "{h}");
        assert!(h.contains("klick") && h.contains("Daten"), "{h}");
        assert!(h.contains("<a href=\"https://example.org/a\">ok</a>"), "{h}");
        assert!(h.contains("href=\"mailto:a@example.org\""), "{h}");
        assert!(h.contains("href=\"#/parts/1\""), "{h}");
        assert!(h.contains("href=\"https://example.org/auto\""), "{h}");
        let h = html("[x]( JaVaScRiPt:alert(1)) ![bild](javascript:x) ![foto](https://example.org/f.png) [rel](foo.html)");
        assert!(!h.to_lowercase().contains("javascript") && !h.contains("foo.html"), "{h}");
        assert!(h.contains("bild") && h.contains("<a href=\"https://example.org/f.png\">foto</a>"), "{h}");
    }

    #[test]
    fn only_own_images_load() {
        // no request from the reader's browser to other servers (tracking, GET against intranet devices)
        let h = html("![neu starten](http://192.168.1.1/cgi?action=reboot) ![[https://example.org/x.png]] ![p](//example.org/a.png) ![q](/\\example.org/b.png)");
        assert!(!h.contains("<img"), "{h}");
        assert!(h.contains("<a href=\"http://192.168.1.1/cgi?action=reboot\">neu starten</a>"), "{h}");
        assert!(h.contains("<a href=\"https://example.org/x.png\">"), "{h}");
        assert!(!h.contains("//example.org/a.png") && !h.contains("example.org/b.png"), "{h}");
        // ElageR's own pictures stay pictures
        let h = html("![Foto](/api/photos/12)");
        assert!(h.contains("<img src=\"/api/photos/12\" alt=\"Foto\""), "{h}");
    }

    #[test]
    fn autolink_in_wiki_label_closes_once() {
        let r = render("[[foo|<https://x.org>]] danach", &resolver());
        assert_eq!(r.html.matches("</a>").count(), 1, "{}", r.html);
        assert!(r.html.contains(">https://x.org</a> danach"), "{}", r.html);
        assert_eq!(r.links.len(), 1);
    }

    #[test]
    fn empty_wiki_link_is_text() {
        let r = render("leer [[ ]] und [[ |Text]]", &resolver());
        assert!(!r.html.contains("<a") && !r.html.contains("new="), "{}", r.html);
        assert!(r.html.contains("[[ ]]") && r.html.contains("Text"), "{}", r.html);
        assert!(r.links.is_empty());
    }

    #[test]
    fn wiki_links_resolved() {
        let r = render("Siehe [[löten]], [[bauteil:548]], [[kiste:5|die Kiste]] und [[Kiste:5]].", &resolver());
        assert!(r.html.contains("<a class=\"wiki\" data-wiki=\"seite\" data-target=\"löten\" href=\"#/knowledge/3\">löten</a>"), "{}", r.html);
        assert!(r.html.contains("href=\"#/parts/548\">NE555</a>"), "{}", r.html);
        assert!(r.html.contains("href=\"#/storage/5\">die Kiste</a>"), "{}", r.html);
        assert!(r.html.contains("href=\"#/storage/5\">Kiste 5</a>"), "{}", r.html);
        assert_eq!(r.links.len(), 4);
        assert_eq!(r.links[0], WikiLink { target: "löten".into(), art: "seite", id: Some(3), href: Some("#/knowledge/3".into()), label: "löten".into(), exists: true });
        // a label is kept for pages too
        assert!(html("[[ESD-SCHUTZ|ESD]]").contains("href=\"#/knowledge/7\">ESD</a>"));
    }

    #[test]
    fn missing_targets_marked() {
        let r = render("[[Neue Seite]] [[bauteil:9]] [[<b>x</b>]]", &resolver());
        assert!(r.html.contains("class=\"wiki missing\" data-wiki=\"seite\" data-target=\"Neue Seite\" data-new=\"Neue Seite\" href=\"#/knowledge?new=Neue%20Seite\">Neue Seite</a>"), "{}", r.html);
        assert!(r.html.contains("<span class=\"wiki missing\" data-wiki=\"bauteil\" data-target=\"bauteil:9\">bauteil:9</span>"), "{}", r.html);
        assert!(!r.html.contains("<b>"), "{}", r.html);
        assert!(r.links.iter().all(|l| !l.exists));
    }

    #[test]
    fn wiki_links_carry_target_and_label() {
        // the visual editor rebuilds the wiki link from these attributes
        let h = html("[[ Löten ]] [[bauteil:548|Timer]] [[kiste:9|a & \"b\"]] [[Neu|]]");
        assert!(h.contains("data-wiki=\"seite\" data-target=\"Löten\" href=\"#/knowledge/3\">Löten</a>"), "{h}");
        assert!(h.contains("data-wiki=\"bauteil\" data-target=\"bauteil:548\" data-label=\"Timer\" href=\"#/parts/548\">Timer</a>"), "{h}");
        assert!(h.contains("<span class=\"wiki missing\" data-wiki=\"kiste\" data-target=\"kiste:9\" data-label=\"a &amp; &quot;b&quot;\">a &amp; &quot;b&quot;</span>"), "{h}");
        // an empty label is no label: the default text, no data-label
        assert!(h.contains("data-target=\"Neu\" data-new=\"Neu\""), "{h}");
        assert_eq!(h.matches("data-label").count(), 2, "{h}");
        // in a table the editor writes the pipe of a labelled wiki link escaped
        let h = html("| a |\n|---|\n| [[Löten\\|Lötkolben]] |");
        assert!(h.contains("<td><a class=\"wiki\" data-wiki=\"seite\" data-target=\"Löten\" data-label=\"Lötkolben\""), "{h}");
    }

    #[tokio::test]
    async fn page_by_id_or_title() {
        use crate::data;
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::test_db(dir.path()).await;
        let mut tx = db.begin("t").await.unwrap();
        let p = crate::db::crud::insert(&mut tx, "bauteil", &data! {"tree_typ_id" => 0, "bezeichnung" => "LM317"}).await.unwrap();
        let w = crate::db::crud::insert(&mut tx, "wissen", &data! {"bezeichnung" => "Spannungsregler", "beschreibung" => format!("Mit [[bauteil:{p}]], siehe [[Kühlung]].")}).await.unwrap();
        crate::db::crud::insert(&mut tx, "wissen", &data! {"bezeichnung" => "Kühlung", "beschreibung" => "*kalt*"}).await.unwrap();
        tx.commit().await.unwrap();
        let pg = page(&db, Some(w), None).await.unwrap();
        assert!(pg.html.contains(&format!("href=\"#/parts/{p}\">LM317</a>")), "{}", pg.html);
        assert!(pg.links[1].exists, "{:?}", pg.links);
        let pg = page(&db, None, Some(" kühlung ")).await.unwrap();
        assert_eq!(pg.html.trim(), "<p><em>kalt</em></p>");
        assert_eq!(page(&db, None, Some("Gibtsnicht")).await.unwrap_err().to_string(), "Wissenseintrag 'Gibtsnicht' nicht gefunden");
        assert!(page(&db, Some(99_999), None).await.is_err());
        assert!(page(&db, None, None).await.is_err());
    }
}
