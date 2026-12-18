//! A structural EPUB checker: OCF container rules, package document,
//! manifest/spine consistency, navigation, links and XML well-formedness.

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::Path;

#[derive(Debug, Default)]
pub struct Report {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub files: usize,
    pub spine_items: usize,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
    fn err(&mut self, s: impl Into<String>) {
        self.errors.push(s.into());
    }
    fn warn(&mut self, s: impl Into<String>) {
        self.warnings.push(s.into());
    }
}

/// Check that a document is well-formed XML with exactly one root element.
pub fn well_formed(xml: &[u8]) -> Result<(), String> {
    let mut r = Reader::from_reader(xml);
    r.config_mut().check_end_names = true;
    let mut buf = Vec::new();
    let (mut depth, mut roots) = (0i64, 0usize);
    let check_attrs = |e: &BytesStart| -> Result<(), String> {
        for a in e.attributes() {
            let a = a.map_err(|e| format!("bad attribute: {e}"))?;
            a.unescape_value().map_err(|e| format!("bad attribute value: {e}"))?;
        }
        Ok(())
    };
    loop {
        let pos = r.buffer_position();
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                if depth == 0 {
                    roots += 1;
                }
                depth += 1;
                check_attrs(&e).map_err(|m| format!("{m} (byte {pos})"))?;
            }
            Ok(Event::Empty(e)) => {
                if depth == 0 {
                    roots += 1;
                }
                check_attrs(&e).map_err(|m| format!("{m} (byte {pos})"))?;
            }
            Ok(Event::End(_)) => depth -= 1,
            Ok(Event::Text(t)) => {
                let s = t.unescape().map_err(|e| format!("bad text or entity: {e} (byte {pos})"))?;
                if depth == 0 && !s.trim().is_empty() {
                    return Err(format!("text outside the root element (byte {pos})"));
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("{e} (byte {})", r.error_position())),
            _ => {}
        }
        buf.clear();
    }
    if depth != 0 {
        return Err("unclosed element at end of document".into());
    }
    if roots != 1 {
        return Err(format!("expected exactly one root element, found {roots}"));
    }
    Ok(())
}

fn local(name: &[u8]) -> String {
    let s = String::from_utf8_lossy(name);
    s.rsplit(':').next().unwrap_or("").to_string()
}

fn attrs(e: &BytesStart) -> HashMap<String, String> {
    e.attributes()
        .flatten()
        .map(|a| {
            (
                String::from_utf8_lossy(a.key.as_ref()).to_string(),
                a.unescape_value().map(|v| v.to_string()).unwrap_or_default(),
            )
        })
        .collect()
}

/// Visit every start/empty element; `f(local_name, attributes, text_following)`.
fn elements(xml: &[u8], mut f: impl FnMut(&str, &HashMap<String, String>)) {
    let mut r = Reader::from_reader(xml);
    let mut buf = Vec::new();
    while let Ok(ev) = r.read_event_into(&mut buf) {
        match ev {
            Event::Start(e) | Event::Empty(e) => f(&local(e.name().as_ref()), &attrs(&e)),
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
}

/// Text content of elements by local name.
fn texts(xml: &[u8], name: &str) -> Vec<(HashMap<String, String>, String)> {
    let mut r = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    let mut cur: Option<(HashMap<String, String>, String)> = None;
    while let Ok(ev) = r.read_event_into(&mut buf) {
        match ev {
            Event::Start(e) if local(e.name().as_ref()) == name => cur = Some((attrs(&e), String::new())),
            Event::Text(t) => {
                if let Some(c) = cur.as_mut() {
                    c.1.push_str(&t.unescape().unwrap_or_default());
                }
            }
            Event::End(e) if local(e.name().as_ref()) == name => {
                if let Some(c) = cur.take() {
                    out.push(c);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
            out.push(u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("0"), 16).unwrap_or(0));
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Resolve `rel` against directory `dir` inside the ZIP.
fn resolve(dir: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    let decoded = percent_decode(rel);
    for p in decoded.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.iter().map(|s| s.to_string()).collect::<Vec<_>>().join("/")
}

fn dir_of(path: &str) -> &str {
    path.rfind('/').map(|i| &path[..i]).unwrap_or("")
}

fn has_scheme(url: &str) -> bool {
    match url.find(':') {
        Some(i) => url[..i].chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && i > 0,
        None => false,
    }
}

/// Check the raw local header of the first ZIP entry.
fn check_mimetype_header(data: &[u8], rep: &mut Report) {
    if data.len() < 30 || data[0..4] != [0x50, 0x4b, 0x03, 0x04] {
        rep.err("not a ZIP file (missing local file header at offset 0)");
        return;
    }
    let method = u16::from_le_bytes([data[8], data[9]]);
    let name_len = u16::from_le_bytes([data[26], data[27]]) as usize;
    let extra_len = u16::from_le_bytes([data[28], data[29]]) as usize;
    let name = data.get(30..30 + name_len).map(String::from_utf8_lossy).unwrap_or_default();
    if name != "mimetype" {
        rep.err(format!("first ZIP entry must be 'mimetype', found '{name}'"));
        return;
    }
    if method != 0 {
        rep.err("'mimetype' must be stored without compression");
        return;
    }
    if extra_len != 0 {
        rep.warn("'mimetype' entry has a ZIP extra field; some readers reject this");
    }
    let start = 30 + name_len + extra_len;
    if data.get(start..start + 20) != Some(b"application/epub+zip".as_slice())
        || u32::from_le_bytes([data[18], data[19], data[20], data[21]]) != 20
    {
        rep.err("'mimetype' must contain exactly 'application/epub+zip'");
    }
}

/// Check an EPUB file on disk.
pub fn check_file(path: &Path) -> anyhow::Result<Report> {
    Ok(check_bytes(&std::fs::read(path)?))
}

/// Check an EPUB held in memory.
pub fn check_bytes(data: &[u8]) -> Report {
    let mut rep = Report::default();
    check_mimetype_header(data, &mut rep);
    let mut zip = match zip::ZipArchive::new(Cursor::new(data)) {
        Ok(z) => z,
        Err(e) => {
            rep.err(format!("cannot open ZIP: {e}"));
            return rep;
        }
    };
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for i in 0..zip.len() {
        let mut f = match zip.by_index(i) {
            Ok(f) => f,
            Err(e) => {
                rep.err(format!("cannot read ZIP entry {i}: {e}"));
                continue;
            }
        };
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        let mut buf = Vec::new();
        if let Err(e) = f.read_to_end(&mut buf) {
            rep.err(format!("cannot decompress {name}: {e}"));
        }
        if files.insert(name.clone(), buf).is_some() {
            rep.err(format!("duplicate ZIP entry: {name}"));
        }
    }
    rep.files = files.len();

    // container.xml
    let Some(container) = files.get("META-INF/container.xml") else {
        rep.err("missing META-INF/container.xml");
        return rep;
    };
    if let Err(e) = well_formed(container) {
        rep.err(format!("META-INF/container.xml is not well-formed: {e}"));
        return rep;
    }
    let mut opf_path = None;
    elements(container, |n, a| {
        if n == "rootfile" && opf_path.is_none() {
            opf_path = a.get("full-path").cloned();
        }
    });
    let Some(opf_path) = opf_path else {
        rep.err("container.xml has no rootfile full-path");
        return rep;
    };
    let Some(opf) = files.get(&opf_path) else {
        rep.err(format!("package document '{opf_path}' named in container.xml is missing"));
        return rep;
    };
    if let Err(e) = well_formed(opf) {
        rep.err(format!("{opf_path} is not well-formed: {e}"));
        return rep;
    }
    let opf_dir = dir_of(&opf_path).to_string();

    // Package document
    let mut unique_id = None;
    let mut version = None;
    let mut items: Vec<HashMap<String, String>> = Vec::new();
    let mut spine: Vec<HashMap<String, String>> = Vec::new();
    let mut spine_toc = None;
    elements(opf, |n, a| match n {
        "package" => {
            unique_id = a.get("unique-identifier").cloned();
            version = a.get("version").cloned();
        }
        "item" => items.push(a.clone()),
        "itemref" => spine.push(a.clone()),
        "spine" => spine_toc = a.get("toc").cloned(),
        _ => {}
    });
    if !version.as_deref().unwrap_or("").starts_with('3') {
        rep.warn(format!("package version is {:?}, expected 3.0", version.unwrap_or_default()));
    }
    let ids = texts(opf, "identifier");
    if ids.is_empty() {
        rep.err("metadata has no dc:identifier");
    } else if let Some(u) = &unique_id {
        if !ids.iter().any(|(a, _)| a.get("id") == Some(u)) {
            rep.err(format!("unique-identifier '{u}' does not match any dc:identifier id"));
        }
    } else {
        rep.err("package element has no unique-identifier attribute");
    }
    if texts(opf, "title").iter().all(|(_, t)| t.trim().is_empty()) {
        rep.err("metadata has no dc:title");
    }
    if texts(opf, "language").iter().all(|(_, t)| t.trim().is_empty()) {
        rep.err("metadata has no dc:language");
    }
    if !texts(opf, "meta").iter().any(|(a, t)| a.get("property").map(String::as_str) == Some("dcterms:modified") && !t.trim().is_empty()) {
        rep.err("metadata has no meta property=\"dcterms:modified\"");
    }

    let mut by_id: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut manifest_paths: HashSet<String> = HashSet::new();
    let mut nav_count = 0;
    for it in &items {
        let (Some(id), Some(href), Some(mt)) = (it.get("id"), it.get("href"), it.get("media-type")) else {
            rep.err("manifest item missing id, href or media-type");
            continue;
        };
        if by_id.insert(id.clone(), it.clone()).is_some() {
            rep.err(format!("duplicate manifest id '{id}'"));
        }
        let full = resolve(&opf_dir, href);
        if !files.contains_key(&full) {
            rep.err(format!("manifest item '{id}' points to missing file '{full}'"));
        }
        if !manifest_paths.insert(full.clone()) {
            rep.err(format!("file '{full}' listed twice in the manifest"));
        }
        let props = it.get("properties").map(String::as_str).unwrap_or("");
        if props.split_whitespace().any(|p| p == "nav") {
            nav_count += 1;
            if let Some(d) = files.get(&full) {
                if !String::from_utf8_lossy(d).contains("epub:type=\"toc\"") {
                    rep.err("navigation document has no nav epub:type=\"toc\"");
                }
            }
        }
        if mt == "application/xhtml+xml" || mt == "image/svg+xml" || mt == "application/x-dtbncx+xml" {
            if let Some(d) = files.get(&full) {
                if let Err(e) = well_formed(d) {
                    rep.err(format!("{full} is not well-formed XML: {e}"));
                } else if mt == "application/xhtml+xml" {
                    check_links(d, &full, &files, &manifest_paths_all(&items, &opf_dir), &mut rep);
                }
            }
        }
    }
    if nav_count != 1 {
        rep.err(format!("expected exactly one manifest item with properties=\"nav\", found {nav_count}"));
    }
    if spine.is_empty() {
        rep.err("spine is empty");
    }
    rep.spine_items = spine.len();
    let mut seen = HashSet::new();
    for s in &spine {
        let Some(idref) = s.get("idref") else {
            rep.err("spine itemref without idref");
            continue;
        };
        if !seen.insert(idref.clone()) {
            rep.err(format!("spine references '{idref}' more than once"));
        }
        match by_id.get(idref) {
            None => rep.err(format!("spine itemref '{idref}' is not in the manifest")),
            Some(it) => {
                let mt = it.get("media-type").map(String::as_str).unwrap_or("");
                if mt != "application/xhtml+xml" && mt != "image/svg+xml" && !it.contains_key("fallback") {
                    rep.err(format!("spine item '{idref}' has media-type {mt} without a fallback"));
                }
            }
        }
    }
    if let Some(t) = spine_toc {
        if !by_id.contains_key(&t) {
            rep.err(format!("spine toc='{t}' is not in the manifest"));
        }
    }
    let mut extra: Vec<&String> = files
        .keys()
        .filter(|f| *f != "mimetype" && !f.starts_with("META-INF/") && **f != opf_path && !manifest_paths.contains(*f))
        .collect();
    extra.sort();
    for f in extra {
        rep.warn(format!("file '{f}' is in the ZIP but not in the manifest"));
    }
    rep
}

fn manifest_paths_all(items: &[HashMap<String, String>], opf_dir: &str) -> HashSet<String> {
    items.iter().filter_map(|i| i.get("href")).map(|h| resolve(opf_dir, h)).collect()
}

fn check_links(doc: &[u8], path: &str, files: &HashMap<String, Vec<u8>>, manifest: &HashSet<String>, rep: &mut Report) {
    let dir = dir_of(path).to_string();
    let mut problems = Vec::new();
    elements(doc, |_, a| {
        for key in ["href", "src", "xlink:href"] {
            let Some(url) = a.get(key) else { continue };
            if url.starts_with('#') || url.is_empty() || has_scheme(url) {
                continue;
            }
            let target = resolve(&dir, url.split('#').next().unwrap_or(""));
            if !files.contains_key(&target) {
                problems.push((true, format!("{path}: link to missing resource '{url}'")));
            } else if !manifest.contains(&target) {
                problems.push((false, format!("{path}: '{url}' is not declared in the manifest")));
            }
        }
    });
    for (is_err, m) in problems {
        if is_err {
            rep.err(m)
        } else {
            rep.warn(m)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_formedness() {
        assert!(well_formed(b"<a><b/>text &amp; more</a>").is_ok());
        assert!(well_formed(b"<a><b></a>").is_err());
        assert!(well_formed(b"<a>&nbsp;</a>").is_err());
        assert!(well_formed(b"<a></a><b></b>").is_err());
        assert!(well_formed(b"<a x=\"1\" x=\"2\"/>").is_err());
        assert!(well_formed(b"<a>").is_err());
        assert_eq!(resolve("OEBPS", "../images/a%20b.png"), "images/a b.png");
    }
}
