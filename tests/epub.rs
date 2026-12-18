use ebookify::book::load_markdown;
use ebookify::{check_bytes, load_book, write_epub, BuildOptions};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ebookify-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn build(input: &Path, opts: &BuildOptions) -> Vec<u8> {
    let book = load_book(input, opts).unwrap();
    let mut cur = Cursor::new(Vec::new());
    write_epub(&book, opts, &mut cur).unwrap();
    cur.into_inner()
}

fn entry(data: &[u8], name: &str) -> String {
    let mut z = ZipArchive::new(Cursor::new(data)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

const SAMPLE: &str = "---\ntitle: Test Book\nauthor: Ann, Bob\n---\n# One\n\nHello[^n] ![pic](pic.png)\n\n## Sub\n\n```python\nprint(1 < 2)\n```\n\n# Two\n\nBack to [one](#one).\n\n[^n]: A note.\n";

fn sample_dir() -> PathBuf {
    let d = tmpdir("sample");
    std::fs::write(d.join("book.md"), SAMPLE).unwrap();
    // 1x1 PNG
    let png: [u8; 67] = [
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0,
        0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4,
        0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    std::fs::write(d.join("pic.png"), png).unwrap();
    d
}

#[test]
fn zip_layout_mimetype_first_and_stored() {
    let d = sample_dir();
    let data = build(&d.join("book.md"), &BuildOptions::default());
    let mut z = ZipArchive::new(Cursor::new(&data)).unwrap();
    let first = z.by_index(0).unwrap();
    assert_eq!(first.name(), "mimetype");
    assert_eq!(first.compression(), CompressionMethod::Stored);
    drop(first);
    assert_eq!(&data[30..38], b"mimetype");
    assert_eq!(&data[38..58], b"application/epub+zip");
    for f in ["META-INF/container.xml", "OEBPS/content.opf", "OEBPS/nav.xhtml", "OEBPS/toc.ncx", "OEBPS/style.css",
        "OEBPS/chap001.xhtml", "OEBPS/chap002.xhtml", "OEBPS/images/cover.svg", "OEBPS/images/001-pic.png"] {
        assert!(z.by_name(f).is_ok(), "missing {f}");
    }
    let rep = check_bytes(&data);
    assert!(rep.ok(), "{:?}", rep.errors);
    assert!(rep.warnings.is_empty(), "{:?}", rep.warnings);
}

#[test]
fn opf_and_nav_contents() {
    let d = sample_dir();
    let data = build(&d.join("book.md"), &BuildOptions::default());
    let opf = entry(&data, "OEBPS/content.opf");
    assert!(opf.contains("<dc:title>Test Book</dc:title>"));
    assert!(opf.contains(">Ann</dc:creator>") && opf.contains(">Bob</dc:creator>"));
    assert!(opf.contains("<dc:language>en</dc:language>"));
    assert!(opf.contains("properties=\"cover-image\""));
    assert!(opf.contains("properties=\"nav\""));
    let a = opf.find("idref=\"chap001\"").unwrap();
    let b = opf.find("idref=\"chap002\"").unwrap();
    assert!(a < b);
    let nav = entry(&data, "OEBPS/nav.xhtml");
    assert!(nav.contains("<a href=\"chap001.xhtml\">One</a>"));
    assert!(nav.contains("<a href=\"chap001.xhtml#sub\">Sub</a>"));
    assert!(nav.contains("<a href=\"chap002.xhtml\">Two</a>"));
    let ch1 = entry(&data, "OEBPS/chap001.xhtml");
    assert!(ch1.contains("src=\"images/001-pic.png\""));
    assert!(ch1.contains("epub:type=\"footnote\""), "footnote moved into chapter 1");
    assert!(ch1.contains("data-lang=\"python\"") && ch1.contains("print(1 &lt; 2)"));
    let ch2 = entry(&data, "OEBPS/chap002.xhtml");
    assert!(ch2.contains("href=\"chap001.xhtml#one\""), "cross-chapter anchor fixed");
}

#[test]
fn cjk_language_and_options() {
    let d = tmpdir("cjk");
    std::fs::write(d.join("책.md"), "# 첫 번째 장\n\n안녕하세요. 이 책은 한국어로 쓰였어요. 전자책 변환을 시험해요.\n").unwrap();
    let opts = BuildOptions { author: Some("민호".into()), ..Default::default() };
    let data = build(&d.join("책.md"), &opts);
    let opf = entry(&data, "OEBPS/content.opf");
    assert!(opf.contains("<dc:language>ko</dc:language>"));
    assert!(opf.contains("<dc:title>첫 번째 장</dc:title>"));
    let ch = entry(&data, "OEBPS/chap001.xhtml");
    assert!(ch.contains("xml:lang=\"ko\" lang=\"ko\""));
    let cover = entry(&data, "OEBPS/images/cover.svg");
    assert!(cover.contains("민호"));
    assert!(check_bytes(&data).ok());
    // --no-cover removes the cover; --lang overrides detection
    let opts = BuildOptions { no_cover: true, language: Some("ja".into()), ..Default::default() };
    let data = build(&d.join("책.md"), &opts);
    let opf = entry(&data, "OEBPS/content.opf");
    assert!(!opf.contains("cover-image") && opf.contains("<dc:language>ja</dc:language>"));
    assert!(check_bytes(&data).ok());
}

#[test]
fn folder_with_book_toml_and_natural_order() {
    let d = tmpdir("folder");
    std::fs::write(d.join("ch10.md"), "# Ten\n").unwrap();
    std::fs::write(d.join("ch2.md"), "# Two\n\nSee [ten](ch10.md).\n").unwrap();
    std::fs::write(d.join("ch1.md"), "# One\n").unwrap();
    let book = load_book(&d, &BuildOptions::default()).unwrap();
    let titles: Vec<_> = book.chapters.iter().map(|c| c.source_name.as_str()).collect();
    assert_eq!(titles, ["ch1.md", "ch2.md", "ch10.md"]);
    std::fs::write(d.join("book.toml"), "title = \"Configured\"\nauthor = \"Zed\"\nchapters = [\"ch10.md\", \"ch1.md\"]\n").unwrap();
    let book = load_book(&d, &BuildOptions::default()).unwrap();
    assert_eq!(book.meta.title, "Configured");
    assert_eq!(book.chapters.len(), 2);
    assert_eq!(book.chapters[0].source_name, "ch10.md");
    std::fs::remove_file(d.join("book.toml")).unwrap();
    let data = build(&d, &BuildOptions::default());
    assert!(entry(&data, "OEBPS/chap002.xhtml").contains("href=\"chap003.xhtml\""));
    assert!(check_bytes(&data).ok());
}

#[test]
fn single_h1_title_splits_at_h2() {
    let (meta, ch) = load_markdown("# My Book\n\n## A\n\ntext\n\n```\n## not a heading\n```\n\n## B\n\nmore\n", Path::new("."), "x.md", "x");
    assert_eq!(meta.title, "My Book");
    assert_eq!(ch.len(), 2);
    assert!(ch[0].markdown.contains("## not a heading"));
    let (_, one) = load_markdown("Just text.\n", Path::new("."), "x.md", "x");
    assert_eq!(one.len(), 1);
}

fn make_zip(entries: &[(&str, &str, CompressionMethod)]) -> Vec<u8> {
    let mut zw = ZipWriter::new(Cursor::new(Vec::new()));
    for (n, d, m) in entries {
        zw.start_file(*n, SimpleFileOptions::default().compression_method(*m)).unwrap();
        zw.write_all(d.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
const OPF: &str = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language><meta property="dcterms:modified">2026-01-01T00:00:00Z</meta></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/><itemref idref="ghost"/></spine></package>"#;
const NAV: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol><li><a href="c1.xhtml">c</a></li></ol></nav></body></html>"#;

#[test]
fn checker_catches_broken_files() {
    use CompressionMethod::{Deflated, Stored};
    // Deflated mimetype, broken XHTML, spine idref not in manifest, link to missing image.
    let bad = make_zip(&[
        ("mimetype", "application/epub+zip", Deflated),
        ("META-INF/container.xml", CONTAINER, Deflated),
        ("content.opf", OPF, Deflated),
        ("nav.xhtml", NAV, Deflated),
        ("c1.xhtml", "<html><body><p>open<img src=\"gone.png\"/></body></html>", Deflated),
    ]);
    let rep = check_bytes(&bad);
    let all = rep.errors.join("\n");
    assert!(all.contains("stored without compression"), "{all}");
    assert!(all.contains("'ghost' is not in the manifest"), "{all}");
    assert!(all.contains("c1.xhtml is not well-formed"), "{all}");

    // Fixed version passes except the missing image link.
    let opf_ok = OPF.replace("<itemref idref=\"ghost\"/>", "");
    let good = make_zip(&[
        ("mimetype", "application/epub+zip", Stored),
        ("META-INF/container.xml", CONTAINER, Deflated),
        ("content.opf", &opf_ok, Deflated),
        ("nav.xhtml", NAV, Deflated),
        ("c1.xhtml", "<html><body><p>ok<img src=\"gone.png\"/></p></body></html>", Deflated),
    ]);
    let rep = check_bytes(&good);
    assert_eq!(rep.errors.len(), 1, "{:?}", rep.errors);
    assert!(rep.errors[0].contains("missing resource 'gone.png'"));

    // Wrong first entry and missing container.
    let rep = check_bytes(&make_zip(&[("readme.txt", "hi", Stored)]));
    assert!(rep.errors.iter().any(|e| e.contains("first ZIP entry must be 'mimetype'")));
    assert!(rep.errors.iter().any(|e| e.contains("missing META-INF/container.xml")));
    assert!(!check_bytes(b"not a zip at all").ok());
}
