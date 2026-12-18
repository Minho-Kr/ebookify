//! Assemble the EPUB 3 package and write it as a ZIP (OCF) container.

use crate::book::{Book, BuildOptions};
use crate::cover::svg_cover;
use crate::render::{render_chapter, Images, RenderCtx};
use crate::util::{esc, media_type, now_iso, stable_uuid};
use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::io::{Seek, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub const OEBPS: &str = "OEBPS";

/// The finished package: files (path inside the ZIP, bytes) in write order.
pub struct Package {
    pub files: Vec<(String, Vec<u8>)>,
    pub warnings: Vec<String>,
    pub chapters: usize,
    pub images: usize,
}

struct TocEntry {
    depth: usize,
    text: String,
    href: String,
}

struct TocNode {
    text: String,
    href: String,
    children: Vec<TocNode>,
}

fn build_tree(entries: &[TocEntry]) -> Vec<TocNode> {
    fn go(entries: &[TocEntry], i: &mut usize, depth: usize) -> Vec<TocNode> {
        let mut nodes = Vec::new();
        while *i < entries.len() && entries[*i].depth >= depth {
            if entries[*i].depth > depth && !nodes.is_empty() {
                let last: &mut TocNode = nodes.last_mut().unwrap();
                last.children = go(entries, i, depth + 1);
                continue;
            }
            let e = &entries[*i];
            nodes.push(TocNode { text: e.text.clone(), href: e.href.clone(), children: vec![] });
            *i += 1;
        }
        nodes
    }
    let mut i = 0;
    go(entries, &mut i, 0)
}

fn nav_ol(nodes: &[TocNode], out: &mut String) {
    out.push_str("<ol>\n");
    for n in nodes {
        out.push_str(&format!("<li><a href=\"{}\">{}</a>", esc(&n.href), esc(&n.text)));
        if !n.children.is_empty() {
            out.push('\n');
            nav_ol(&n.children, out);
        }
        out.push_str("</li>\n");
    }
    out.push_str("</ol>\n");
}

fn ncx_points(nodes: &[TocNode], order: &mut usize, out: &mut String) {
    for n in nodes {
        *order += 1;
        out.push_str(&format!(
            "<navPoint id=\"np{o}\" playOrder=\"{o}\"><navLabel><text>{}</text></navLabel><content src=\"{}\"/>\n",
            esc(&n.text),
            esc(&n.href),
            o = *order
        ));
        ncx_points(&n.children, order, out);
        out.push_str("</navPoint>\n");
    }
}

fn xhtml_page(title: &str, lang: &str, body: &str, epub_type: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"{l}\" lang=\"{l}\">\n<head>\n<meta charset=\"UTF-8\"/>\n<title>{t}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n</head>\n<body>\n{open}{body}{close}</body>\n</html>\n",
        l = esc(lang),
        t = esc(title),
        open = if epub_type.is_empty() { String::new() } else { format!("<section epub:type=\"{epub_type}\">\n") },
        close = if epub_type.is_empty() { "" } else { "</section>\n" },
    )
}

/// Point `href="#id"` at the chapter that defines `id` when it is not local.
fn fix_anchors(body: &str, own: &HashSet<String>, all: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(i) = rest.find("href=\"#") {
        out.push_str(&rest[..i + 6]);
        rest = &rest[i + 6..];
        let end = rest[1..].find('"').map(|e| e + 1).unwrap_or(rest.len());
        let id = &rest[1..end];
        if !own.contains(id) {
            if let Some(file) = all.get(id) {
                out.push_str(file);
            }
        }
    }
    out.push_str(rest);
    out
}

pub const DEFAULT_CSS: &str = r#"body { margin: 0 4%; line-height: 1.6; font-family: Georgia, "Times New Roman", serif; }
:lang(ko) body, body:lang(ko) { font-family: "Noto Serif CJK KR", "Nanum Myeongjo", "Apple SD Gothic Neo", serif; word-break: keep-all; line-break: strict; }
:lang(ja) body, body:lang(ja) { font-family: "Noto Serif CJK JP", "Hiragino Mincho ProN", "Yu Mincho", serif; line-break: strict; }
:lang(zh) body, body:lang(zh) { font-family: "Noto Serif CJK SC", "Songti SC", "SimSun", serif; line-break: strict; }
h1, h2, h3, h4 { line-height: 1.3; page-break-after: avoid; break-after: avoid; }
h1 { font-size: 1.8em; margin: 1.5em 0 0.8em; }
h2 { font-size: 1.4em; margin: 1.4em 0 0.6em; }
p { margin: 0 0 0.8em; text-align: justify; }
img { max-width: 100%; height: auto; }
blockquote { margin: 1em 1.5em; padding-left: 1em; border-left: 3px solid #bbb; color: #444; }
code { font-family: "Source Code Pro", Menlo, Consolas, monospace; font-size: 0.9em; background: #f2f2f2; padding: 0 0.2em; border-radius: 3px; }
pre.code { background: #f6f8fa; border: 1px solid #dde1e6; border-radius: 6px; padding: 0.8em 1em; white-space: pre-wrap; word-wrap: break-word; font-size: 0.85em; line-height: 1.45; page-break-inside: avoid; }
pre.code code { background: none; padding: 0; font-size: 1em; }
pre.code[data-lang]::before { content: attr(data-lang); display: block; font-family: sans-serif; font-size: 0.75em; color: #6a737d; text-transform: uppercase; letter-spacing: 0.05em; margin-bottom: 0.4em; }
table { border-collapse: collapse; margin: 1em 0; }
th, td { border: 1px solid #ccc; padding: 0.3em 0.6em; }
th { background: #f0f0f0; }
sup a.noteref { text-decoration: none; font-size: 0.8em; }
aside.footnote { font-size: 0.85em; border-top: 1px solid #ccc; margin-top: 1.5em; padding-top: 0.4em; }
.fn-back { font-weight: bold; text-decoration: none; }
.missing-image { color: #888; font-style: italic; }
.cover { margin: 0; padding: 0; text-align: center; }
.cover img { height: 100%; max-height: 100vh; }
nav#toc ol { list-style: none; padding-left: 1.2em; }
"#;

/// Render every chapter and produce all package files.
pub fn build_package(book: &Book, opts: &BuildOptions) -> Result<Package> {
    let meta = &book.meta;
    let lang = if meta.language.is_empty() { "en" } else { meta.language.as_str() };
    let mut warnings = Vec::new();
    let mut images = Images::default();
    let names: Vec<String> = (1..=book.chapters.len()).map(|i| format!("chap{i:03}.xhtml")).collect();
    let mut links = HashMap::new();
    for (c, n) in book.chapters.iter().zip(&names) {
        links.entry(c.source_name.clone()).or_insert_with(|| n.clone());
    }
    let mut toc = Vec::new();
    let mut rendered = Vec::new();
    let mut anchors: HashMap<String, String> = HashMap::new();
    for (ch, name) in book.chapters.iter().zip(&names) {
        let mut ctx = RenderCtx { base_dir: &ch.base_dir, images: &mut images, links: &links, warnings: &mut warnings };
        let r = render_chapter(&ch.markdown, &mut ctx);
        let depth = opts.toc_depth.max(1);
        let shown: Vec<_> = r.headings.iter().filter(|h| h.level <= depth).collect();
        let min = shown.iter().map(|h| h.level).min().unwrap_or(1);
        let title = r.headings.first().map(|h| h.text.clone()).unwrap_or_else(|| ch.fallback_title.clone());
        // The chapter gets its own entry unless it opens with its top heading.
        let opens_with_top = r.body.trim_start().starts_with("<h") && shown.first().is_some_and(|h| h.level == min);
        let extra = usize::from(!opens_with_top);
        if !opens_with_top {
            toc.push(TocEntry { depth: 0, text: title.clone(), href: name.clone() });
        }
        for (k, h) in shown.iter().enumerate() {
            let href = if k == 0 && opens_with_top { name.clone() } else { format!("{name}#{}", h.id) };
            let text = if h.text.is_empty() { title.clone() } else { h.text.clone() };
            toc.push(TocEntry { depth: (h.level - min) as usize + extra, text, href });
        }
        let ids: HashSet<String> = r.headings.iter().map(|h| h.id.clone()).collect();
        for id in &ids {
            anchors.entry(id.clone()).or_insert_with(|| name.clone());
        }
        rendered.push((name.clone(), title, r.body, ids));
    }
    let chapter_files: Vec<(String, String)> = rendered
        .into_iter()
        .map(|(name, title, body, ids)| {
            let body = fix_anchors(&body, &ids, &anchors);
            (name, xhtml_page(&title, lang, &body, "chapter"))
        })
        .collect();
    // Clamp jumps so each entry is at most one level deeper than the previous.
    let mut prev = 0usize;
    for (i, e) in toc.iter_mut().enumerate() {
        if i == 0 {
            e.depth = 0;
        } else if e.depth > prev + 1 {
            e.depth = prev + 1;
        }
        prev = e.depth;
    }
    let tree = build_tree(&toc);

    let uuid = stable_uuid(&format!("{}|{}|{}", meta.title, meta.authors.join(","), lang));
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut manifest = String::new();
    let mut spine = String::new();
    let add = |files: &mut Vec<(String, Vec<u8>)>, manifest: &mut String, id: &str, href: &str, data: Vec<u8>, props: &str| {
        let mt = media_type(href).unwrap_or("application/octet-stream");
        let p = if props.is_empty() { String::new() } else { format!(" properties=\"{props}\"") };
        manifest.push_str(&format!("<item id=\"{id}\" href=\"{}\" media-type=\"{mt}\"{p}/>\n", esc(href)));
        files.push((format!("{OEBPS}/{href}"), data));
    };

    // Cover
    let mut has_cover = false;
    let cover_href = match &meta.cover {
        Some(path) if !opts.no_cover => {
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let href = format!("images/cover.{ext}");
            media_type(&href).with_context(|| format!("unsupported cover image type: {}", path.display()))?;
            let data = std::fs::read(path).with_context(|| format!("cannot read cover {}", path.display()))?;
            add(&mut files, &mut manifest, "cover-image", &href, data, "cover-image");
            Some(href)
        }
        _ if !opts.no_cover => {
            let svg = svg_cover(&meta.title, &meta.authors, lang);
            add(&mut files, &mut manifest, "cover-image", "images/cover.svg", svg.into_bytes(), "cover-image");
            Some("images/cover.svg".to_string())
        }
        _ => None,
    };
    if let Some(href) = &cover_href {
        has_cover = true;
        let body = format!("<div class=\"cover\"><img src=\"{}\" alt=\"{}\"/></div>\n", esc(href), esc(&meta.title));
        let page = xhtml_page(&meta.title, lang, &body, "cover");
        add(&mut files, &mut manifest, "cover", "cover.xhtml", page.into_bytes(), "");
        spine.push_str("<itemref idref=\"cover\" linear=\"yes\"/>\n");
    }

    // Navigation document and NCX
    let mut nav_body = String::from("<nav epub:type=\"toc\" id=\"toc\" role=\"doc-toc\">\n<h1>Contents</h1>\n");
    nav_ol(&tree, &mut nav_body);
    nav_body.push_str("</nav>\n<nav epub:type=\"landmarks\" hidden=\"hidden\">\n<ol>\n");
    if has_cover {
        nav_body.push_str("<li><a epub:type=\"cover\" href=\"cover.xhtml\">Cover</a></li>\n");
    }
    nav_body.push_str(&format!("<li><a epub:type=\"bodymatter\" href=\"{}\">Start</a></li>\n</ol>\n</nav>\n", names[0]));
    let nav = xhtml_page("Contents", lang, &nav_body, "");
    add(&mut files, &mut manifest, "nav", "nav.xhtml", nav.into_bytes(), "nav");
    spine.push_str("<itemref idref=\"nav\" linear=\"yes\"/>\n");

    let mut points = String::new();
    ncx_points(&tree, &mut 0, &mut points);
    let ncx = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n<head><meta name=\"dtb:uid\" content=\"urn:uuid:{uuid}\"/><meta name=\"dtb:depth\" content=\"{}\"/><meta name=\"dtb:totalPageCount\" content=\"0\"/><meta name=\"dtb:maxPageNumber\" content=\"0\"/></head>\n<docTitle><text>{}</text></docTitle>\n<navMap>\n{points}</navMap>\n</ncx>\n",
        opts.toc_depth.max(1),
        esc(&meta.title)
    );
    add(&mut files, &mut manifest, "ncx", "toc.ncx", ncx.into_bytes(), "");

    let mut css = DEFAULT_CSS.to_string();
    if let Some(extra) = &opts.css {
        css.push_str("\n/* custom */\n");
        css.push_str(extra);
    }
    add(&mut files, &mut manifest, "css", "style.css", css.into_bytes(), "");

    for (i, (name, page)) in chapter_files.into_iter().enumerate() {
        let id = format!("chap{:03}", i + 1);
        add(&mut files, &mut manifest, &id, &name, page.into_bytes(), "");
        spine.push_str(&format!("<itemref idref=\"{id}\"/>\n"));
    }
    let n_images = images.files.len();
    for (i, (href, src)) in images.files.iter().enumerate() {
        let data = std::fs::read(src).with_context(|| format!("cannot read image {}", src.display()))?;
        add(&mut files, &mut manifest, &format!("img{:03}", i + 1), href, data, "");
    }

    let mut md = String::new();
    md.push_str(&format!("<dc:identifier id=\"bookid\">urn:uuid:{uuid}</dc:identifier>\n"));
    md.push_str(&format!("<dc:title>{}</dc:title>\n", esc(&meta.title)));
    for (i, a) in meta.authors.iter().enumerate() {
        md.push_str(&format!("<dc:creator id=\"creator{}\">{}</dc:creator>\n", i + 1, esc(a)));
    }
    md.push_str(&format!("<dc:language>{}</dc:language>\n", esc(lang)));
    if let Some(d) = &meta.description {
        md.push_str(&format!("<dc:description>{}</dc:description>\n", esc(d)));
    }
    md.push_str(&format!("<meta property=\"dcterms:modified\">{}</meta>\n", now_iso()));
    if has_cover {
        md.push_str("<meta name=\"cover\" content=\"cover-image\"/>\n");
    }
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"bookid\" xml:lang=\"{l}\">\n<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n{md}</metadata>\n<manifest>\n{manifest}</manifest>\n<spine toc=\"ncx\">\n{spine}</spine>\n</package>\n",
        l = esc(lang)
    );
    let container = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n<rootfiles>\n<rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n</rootfiles>\n</container>\n";
    let mut all = vec![
        ("mimetype".to_string(), b"application/epub+zip".to_vec()),
        ("META-INF/container.xml".to_string(), container.as_bytes().to_vec()),
        (format!("{OEBPS}/content.opf"), opf.into_bytes()),
    ];
    all.extend(files);
    Ok(Package { files: all, warnings, chapters: book.chapters.len(), images: n_images })
}

/// Write the package as an EPUB. `mimetype` goes first and uncompressed.
pub fn write_zip<W: Write + Seek>(pkg: &Package, w: W) -> Result<()> {
    let mut zw = ZipWriter::new(w);
    for (path, data) in &pkg.files {
        let method = if path == "mimetype" || path.ends_with(".png") || path.ends_with(".jpg") || path.ends_with(".jpeg") {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        zw.start_file(path.as_str(), SimpleFileOptions::default().compression_method(method))?;
        zw.write_all(data)?;
    }
    zw.finish()?;
    Ok(())
}

/// Convenience: build a book and write the EPUB to `w`.
pub fn write_epub<W: Write + Seek>(book: &Book, opts: &BuildOptions, w: W) -> Result<Package> {
    let pkg = build_package(book, opts)?;
    write_zip(&pkg, w)?;
    Ok(pkg)
}
