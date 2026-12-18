//! Markdown → XHTML body rendering with heading ids, EPUB footnotes,
//! embedded local images, labelled code blocks and safe raw HTML.

use crate::book::MD_OPTIONS;
use crate::check::well_formed;
use crate::util::{esc, media_type, slugify};
use pulldown_cmark::{html, CodeBlockKind, CowStr, Event, Parser, Tag, TagEnd};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Rendered {
    pub body: String,
    pub headings: Vec<Heading>,
}

/// Local images found while rendering, deduplicated by path.
#[derive(Debug, Default)]
pub struct Images {
    by_path: HashMap<PathBuf, String>,
    /// (href inside OEBPS, source file)
    pub files: Vec<(String, PathBuf)>,
}

impl Images {
    /// Register an image and return its href (e.g. `images/001-fig.png`).
    pub fn add(&mut self, path: &Path) -> Option<String> {
        let canon = path.canonicalize().ok()?;
        if let Some(h) = self.by_path.get(&canon) {
            return Some(h.clone());
        }
        let name = canon.file_name()?.to_string_lossy().to_string();
        media_type(&name)?;
        let safe: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' })
            .collect();
        let href = format!("images/{:03}-{}", self.files.len() + 1, safe);
        self.by_path.insert(canon.clone(), href.clone());
        self.files.push((href.clone(), canon));
        Some(href)
    }
}

/// Context shared by all chapters of one book.
pub struct RenderCtx<'a> {
    pub base_dir: &'a Path,
    pub images: &'a mut Images,
    /// Markdown file name → XHTML file name, for cross-chapter links.
    pub links: &'a HashMap<String, String>,
    pub warnings: &'a mut Vec<String>,
}

fn is_remote(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    l.starts_with("http:") || l.starts_with("https:") || l.starts_with("data:") || l.starts_with("//")
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("00");
            out.push(u8::from_str_radix(hex, 16).unwrap_or(0));
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn normalize_raw_html(s: &str) -> String {
    s.replace("<br>", "<br/>").replace("<hr>", "<hr/>").replace("&nbsp;", "&#160;")
}

/// Render one chapter. Raw HTML that is not well-formed XML is escaped.
pub fn render_chapter(md: &str, ctx: &mut RenderCtx) -> Rendered {
    let r = render_inner(md, ctx, false);
    let wrapped = format!("<div xmlns:epub=\"http://www.idpf.org/2007/ops\">{}</div>", r.body);
    if well_formed(wrapped.as_bytes()).is_ok() {
        return r;
    }
    ctx.warnings.push("raw HTML in a chapter is not well-formed XHTML; it was escaped as text".into());
    render_inner(md, ctx, true)
}

fn render_inner(md: &str, ctx: &mut RenderCtx, escape_html: bool) -> Rendered {
    let events: Vec<Event> = Parser::new_ext(md, MD_OPTIONS).collect();
    let mut out: Vec<Event> = Vec::with_capacity(events.len());
    let mut headings = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    let mut fn_num: HashMap<String, usize> = HashMap::new();
    let mut fn_ref_seen: HashSet<usize> = HashSet::new();
    let mut pending_backlink: Option<usize> = None;
    let number_of = |label: &str, map: &mut HashMap<String, usize>| -> usize {
        let n = map.len() + 1;
        *map.entry(label.to_string()).or_insert(n)
    };
    let mut i = 0;
    while i < events.len() {
        let ev = &events[i];
        match ev {
            Event::Start(Tag::Heading { level, id, .. }) => {
                let mut text = String::new();
                let mut j = i + 1;
                while j < events.len() && !matches!(events[j], Event::End(TagEnd::Heading(_))) {
                    if let Event::Text(t) | Event::Code(t) = &events[j] {
                        text.push_str(t);
                    }
                    j += 1;
                }
                let base = id.as_ref().map(|s| slugify(s)).unwrap_or_else(|| slugify(&text));
                let mut uid = base.clone();
                let mut k = 2;
                while !used.insert(uid.clone()) {
                    uid = format!("{base}-{k}");
                    k += 1;
                }
                headings.push(Heading { level: *level as u8, id: uid.clone(), text: text.trim().to_string() });
                out.push(Event::Start(Tag::Heading {
                    level: *level,
                    id: Some(CowStr::from(uid)),
                    classes: vec![],
                    attrs: vec![],
                }));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(l) => l.split_whitespace().next().unwrap_or("").to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let mut code = String::new();
                i += 1;
                while i < events.len() && !matches!(events[i], Event::End(TagEnd::CodeBlock)) {
                    if let Event::Text(t) = &events[i] {
                        code.push_str(t);
                    }
                    i += 1;
                }
                let html = if lang.is_empty() {
                    format!("<pre class=\"code\"><code>{}</code></pre>\n", esc(&code))
                } else {
                    let l = esc(&lang);
                    format!(
                        "<pre class=\"code\" data-lang=\"{l}\"><code class=\"language-{l}\">{}</code></pre>\n",
                        esc(&code)
                    )
                };
                out.push(Event::Html(CowStr::from(html)));
            }
            Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
                let url = dest_url.to_string();
                let local = (!is_remote(&url)).then(|| ctx.base_dir.join(percent_decode(&url)));
                let href = local.as_ref().and_then(|p| ctx.images.add(p));
                match href {
                    Some(h) => out.push(Event::Start(Tag::Image {
                        link_type: *link_type,
                        dest_url: CowStr::from(h),
                        title: title.clone(),
                        id: id.clone(),
                    })),
                    None => {
                        ctx.warnings.push(format!("image not embedded (missing, remote or unsupported): {url}"));
                        let mut alt = String::new();
                        i += 1;
                        while i < events.len() && !matches!(events[i], Event::End(TagEnd::Image)) {
                            if let Event::Text(t) = &events[i] {
                                alt.push_str(t);
                            }
                            i += 1;
                        }
                        let label = if alt.is_empty() { "image".to_string() } else { alt };
                        out.push(Event::InlineHtml(CowStr::from(format!(
                            "<span class=\"missing-image\">[{}]</span>",
                            esc(&label)
                        ))));
                    }
                }
            }
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
                let url = dest_url.to_string();
                let (path, frag) = url.split_once('#').unwrap_or((&url, ""));
                let file = path.rsplit('/').next().unwrap_or(path);
                let new = match ctx.links.get(file) {
                    Some(x) if !is_remote(&url) && !path.is_empty() => {
                        if frag.is_empty() { x.clone() } else { format!("{x}#{}", slugify(frag)) }
                    }
                    _ => url.clone(),
                };
                out.push(Event::Start(Tag::Link {
                    link_type: *link_type,
                    dest_url: CowStr::from(new),
                    title: title.clone(),
                    id: id.clone(),
                }));
            }
            Event::FootnoteReference(label) => {
                let n = number_of(label, &mut fn_num);
                let idattr = if fn_ref_seen.insert(n) { format!(" id=\"fnref-{n}\"") } else { String::new() };
                out.push(Event::InlineHtml(CowStr::from(format!(
                    "<sup><a epub:type=\"noteref\" class=\"noteref\" href=\"#fn-{n}\"{idattr}>{n}</a></sup>"
                ))));
            }
            Event::Start(Tag::FootnoteDefinition(label)) => {
                let n = number_of(label, &mut fn_num);
                pending_backlink = Some(n);
                out.push(Event::Html(CowStr::from(format!(
                    "<aside epub:type=\"footnote\" class=\"footnote\" id=\"fn-{n}\">\n"
                ))));
            }
            Event::End(TagEnd::FootnoteDefinition) => {
                pending_backlink = None;
                out.push(Event::Html(CowStr::from("</aside>\n")));
            }
            Event::Start(Tag::Paragraph) => {
                out.push(ev.clone());
                if let Some(n) = pending_backlink.take() {
                    let back = if fn_ref_seen.contains(&n) {
                        format!("<a class=\"fn-back\" href=\"#fnref-{n}\">{n}.</a> ")
                    } else {
                        format!("<span class=\"fn-back\">{n}.</span> ")
                    };
                    out.push(Event::InlineHtml(CowStr::from(back)));
                }
            }
            Event::Html(h) | Event::InlineHtml(h) => {
                if escape_html {
                    out.push(Event::Text(h.clone()));
                } else {
                    let n = normalize_raw_html(h);
                    out.push(match ev {
                        Event::Html(_) => Event::Html(CowStr::from(n)),
                        _ => Event::InlineHtml(CowStr::from(n)),
                    });
                }
            }
            _ => out.push(ev.clone()),
        }
        i += 1;
    }
    let mut body = String::new();
    html::push_html(&mut body, out.into_iter());
    Rendered { body, headings }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(md: &str) -> (Rendered, Vec<String>) {
        let mut images = Images::default();
        let links = HashMap::new();
        let mut warnings = vec![];
        let mut ctx = RenderCtx { base_dir: Path::new("."), images: &mut images, links: &links, warnings: &mut warnings };
        let r = render_chapter(md, &mut ctx);
        (r, warnings)
    }

    #[test]
    fn headings_footnotes_code() {
        let (r, _) = render("# Intro\n\nText[^a].\n\n## Intro\n\n```rust\nfn main() {}\n```\n\n[^a]: The note.\n");
        assert_eq!(r.headings.len(), 2);
        assert_eq!(r.headings[1].id, "intro-2");
        assert!(r.body.contains("epub:type=\"noteref\""));
        assert!(r.body.contains("<aside epub:type=\"footnote\" class=\"footnote\" id=\"fn-1\">"));
        assert!(r.body.contains("href=\"#fnref-1\""));
        assert!(r.body.contains("data-lang=\"rust\""));
        assert!(r.body.contains("fn main() {}"));
    }

    #[test]
    fn bad_raw_html_is_escaped() {
        let (r, w) = render("Hello <b>world\n\nline<br>break\n");
        assert!(!w.is_empty());
        assert!(r.body.contains("&lt;b&gt;"));
        let (r2, w2) = render("A<br>B and <em>ok</em>\n");
        assert!(w2.is_empty(), "{w2:?}");
        assert!(r2.body.contains("<br/>"));
    }
}
