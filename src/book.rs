//! Loading a book: a single Markdown file (split into chapters at headings)
//! or a folder of chapter files with an optional `book.toml`.

use crate::util::{detect_language, natural_cmp};
use anyhow::{bail, Context, Result};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde::Deserialize;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Book metadata.
#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub title: String,
    pub authors: Vec<String>,
    pub language: String,
    pub description: Option<String>,
    pub cover: Option<PathBuf>,
}

/// One chapter's Markdown source.
#[derive(Debug, Clone)]
pub struct ChapterSource {
    /// Source file name (used to rewrite links between chapter files).
    pub source_name: String,
    pub markdown: String,
    /// Directory that relative image paths are resolved against.
    pub base_dir: PathBuf,
    /// Title used in the TOC when the chapter has no heading.
    pub fallback_title: String,
}

#[derive(Debug, Clone)]
pub struct Book {
    pub meta: Meta,
    pub chapters: Vec<ChapterSource>,
}

/// Options from the command line; they override file metadata.
#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub title: Option<String>,
    pub author: Option<String>,
    pub language: Option<String>,
    pub cover: Option<PathBuf>,
    pub no_cover: bool,
    pub toc_depth: u8,
    pub css: Option<String>,
}

impl Default for BuildOptions {
    fn default() -> Self {
        BuildOptions {
            title: None,
            author: None,
            language: None,
            cover: None,
            no_cover: false,
            toc_depth: 2,
            css: None,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct BookToml {
    title: Option<String>,
    author: Option<String>,
    authors: Option<Vec<String>>,
    language: Option<String>,
    description: Option<String>,
    cover: Option<String>,
    chapters: Option<Vec<String>>,
}

pub(crate) const MD_OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_FOOTNOTES)
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_HEADING_ATTRIBUTES);

/// Load a book from a Markdown file or a folder.
pub fn load_book(input: &Path, opts: &BuildOptions) -> Result<Book> {
    let (mut meta, chapters) = if input.is_dir() {
        load_folder(input)?
    } else {
        let text = std::fs::read_to_string(input)
            .with_context(|| format!("cannot read {}", input.display()))?;
        let base = input.parent().unwrap_or(Path::new(".")).to_path_buf();
        let name = input.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        load_markdown(&text, &base, &name, &stem)
    };
    if chapters.is_empty() {
        bail!("no chapters found in {}", input.display());
    }
    if let Some(t) = &opts.title {
        meta.title = t.clone();
    }
    if let Some(a) = &opts.author {
        meta.authors = split_authors(a);
    }
    if meta.authors.is_empty() {
        meta.authors.push("Unknown".into());
    }
    if let Some(l) = &opts.language {
        meta.language = l.clone();
    }
    if meta.language.is_empty() {
        let all: String = chapters.iter().map(|c| c.markdown.as_str()).collect::<Vec<_>>().join("\n");
        meta.language = detect_language(&all);
    }
    if let Some(c) = &opts.cover {
        meta.cover = Some(c.clone());
    }
    if opts.no_cover {
        meta.cover = None;
    }
    Ok(Book { meta, chapters })
}

fn split_authors(s: &str) -> Vec<String> {
    s.split([',', ';', '&']).map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect()
}

fn load_folder(dir: &Path) -> Result<(Meta, Vec<ChapterSource>)> {
    let toml_path = dir.join("book.toml");
    let cfg: BookToml = if toml_path.exists() {
        let t = std::fs::read_to_string(&toml_path)?;
        toml::from_str(&t).with_context(|| format!("invalid {}", toml_path.display()))?
    } else {
        BookToml::default()
    };
    let files: Vec<PathBuf> = match &cfg.chapters {
        Some(list) => list.iter().map(|c| dir.join(c)).collect(),
        None => {
            let mut v: Vec<PathBuf> = std::fs::read_dir(dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    let n = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    p.is_file() && (ext == "md" || ext == "markdown") && !n.starts_with(['_', '.'])
                })
                .collect();
            v.sort_by(|a, b| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
            v
        }
    };
    let mut chapters = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).with_context(|| format!("cannot read {}", f.display()))?;
        let (_, body) = parse_front_matter(&text);
        let stem = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        chapters.push(ChapterSource {
            source_name: f.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            markdown: body.to_string(),
            base_dir: f.parent().unwrap_or(dir).to_path_buf(),
            fallback_title: stem,
        });
    }
    let folder_name = dir
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "Untitled".into());
    let mut authors = cfg.authors.clone().unwrap_or_default();
    if let Some(a) = &cfg.author {
        authors.extend(split_authors(a));
    }
    let cover = cfg.cover.as_ref().map(|c| dir.join(c)).or_else(|| {
        ["cover.png", "cover.jpg", "cover.jpeg"].iter().map(|n| dir.join(n)).find(|p| p.exists())
    });
    let meta = Meta {
        title: cfg.title.clone().unwrap_or(folder_name),
        authors,
        language: cfg.language.clone().unwrap_or_default(),
        description: cfg.description.clone(),
        cover,
    };
    Ok((meta, chapters))
}

/// Parse a simple `---` front matter block with `key: value` lines.
pub fn parse_front_matter(text: &str) -> (Vec<(String, String)>, &str) {
    let t = text.trim_start_matches('\u{feff}');
    if !t.starts_with("---") {
        return (vec![], t);
    }
    let after = match t.find('\n') {
        Some(i) => i + 1,
        None => return (vec![], t),
    };
    let mut pairs = Vec::new();
    let mut pos = after;
    for line in t[after..].split_inclusive('\n') {
        pos += line.len();
        let l = line.trim();
        if l == "---" || l == "..." {
            return (pairs, &t[pos..]);
        }
        match l.split_once(':') {
            Some((k, v)) => pairs.push((
                k.trim().to_lowercase(),
                v.trim().trim_matches('"').trim_matches('\'').to_string(),
            )),
            None if l.is_empty() => {}
            None => return (vec![], t),
        }
    }
    (vec![], t)
}

fn heading_text(events: &[(Event, Range<usize>)], start: usize) -> String {
    let mut s = String::new();
    for (ev, _) in &events[start + 1..] {
        match ev {
            Event::End(TagEnd::Heading(_)) => break,
            Event::Text(t) | Event::Code(t) => s.push_str(t),
            _ => {}
        }
    }
    s.trim().to_string()
}

/// Turn one Markdown document into metadata and chapters, splitting at
/// top-level headings.
pub fn load_markdown(text: &str, base: &Path, name: &str, stem: &str) -> (Meta, Vec<ChapterSource>) {
    let (fm, body) = parse_front_matter(text);
    let mut meta = Meta::default();
    for (k, v) in &fm {
        match k.as_str() {
            "title" => meta.title = v.clone(),
            "author" | "authors" => meta.authors = split_authors(v),
            "lang" | "language" => meta.language = v.clone(),
            "description" => meta.description = Some(v.clone()),
            "cover" => meta.cover = Some(base.join(v)),
            _ => {}
        }
    }
    let events: Vec<(Event, Range<usize>)> = Parser::new_ext(body, MD_OPTIONS).into_offset_iter().collect();
    let mut h1 = Vec::new();
    let mut h2 = Vec::new();
    let mut defs: Vec<(String, Range<usize>)> = Vec::new();
    for (i, (ev, r)) in events.iter().enumerate() {
        match ev {
            Event::Start(Tag::Heading { level: HeadingLevel::H1, .. }) => h1.push((r.clone(), heading_text(&events, i))),
            Event::Start(Tag::Heading { level: HeadingLevel::H2, .. }) => h2.push((r.clone(), heading_text(&events, i))),
            Event::Start(Tag::FootnoteDefinition(l)) => defs.push((l.to_string(), r.clone())),
            _ => {}
        }
    }
    let mut removed: Vec<Range<usize>> = Vec::new();
    let cuts: Vec<usize> = if h1.len() >= 2 {
        h1.iter().map(|(r, _)| r.start).collect()
    } else if h1.len() == 1 && h2.len() >= 2 && h1[0].0.start < h2[0].0.start {
        // A single H1 is the book title; chapters are the H2 sections.
        if meta.title.is_empty() {
            meta.title = h1[0].1.clone();
        }
        removed.push(h1[0].0.clone());
        h2.iter().map(|(r, _)| r.start).collect()
    } else {
        if meta.title.is_empty() {
            if let Some((_, t)) = h1.first() {
                meta.title = t.clone();
            }
        }
        vec![]
    };
    if meta.title.is_empty() {
        meta.title = stem.to_string();
    }
    let make = |md: String, n: usize| ChapterSource {
        source_name: name.to_string(),
        markdown: md,
        base_dir: base.to_path_buf(),
        fallback_title: if n == 0 { meta.title.clone() } else { format!("Chapter {n}") },
    };
    if cuts.is_empty() {
        let mut md = String::new();
        let mut pos = 0;
        for r in &removed {
            md.push_str(&body[pos..r.start]);
            pos = r.end;
        }
        md.push_str(&body[pos..]);
        return (meta.clone(), vec![make(md, 0)]);
    }
    // Footnote definitions are moved into every chapter that references them.
    removed.extend(defs.iter().map(|(_, r)| r.clone()));
    removed.sort_by_key(|r| r.start);
    let mut bounds = vec![0];
    bounds.extend(cuts.iter().copied());
    bounds.push(body.len());
    let mut chapters = Vec::new();
    for w in bounds.windows(2) {
        let (s, e) = (w[0], w[1]);
        let mut md = String::new();
        let mut pos = s;
        for r in removed.iter().filter(|r| r.start >= s && r.start < e) {
            md.push_str(&body[pos..r.start]);
            pos = r.end.min(e);
        }
        if pos < e {
            md.push_str(&body[pos..e]);
        }
        if md.trim().is_empty() {
            continue;
        }
        for (label, r) in &defs {
            if md.contains(&format!("[^{label}]")) {
                md.push_str("\n\n");
                md.push_str(body[r.clone()].trim_end());
                md.push('\n');
            }
        }
        let n = chapters.len();
        chapters.push(make(md, n));
    }
    (meta, chapters)
}
