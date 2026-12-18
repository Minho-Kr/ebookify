[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# ebookify — Markdown to EPUB in one command

ebookify turns a Markdown file, or a folder of chapter files, into a clean, valid EPUB 3 e-book. No Pandoc, no LaTeX, no Calibre: one small binary that builds the book, draws a cover if you don't have one, and checks its own output before it says "done".

## Killer features

- **A real cover, even without artwork.** Pass `--cover image.png`, drop a `cover.png` in the book folder, or let ebookify generate a typographic SVG cover from the title and author (colour scheme picked from the title, CJK-aware line wrapping).
- **Built-in EPUB checker.** `ebookify check book.epub` validates the container (mimetype first and stored), `container.xml`, the package document metadata, manifest ↔ spine consistency, the navigation document, internal links and XHTML well-formedness. Every build runs it automatically.
- **Books that look right in any language.** Auto TOC from headings, EPUB 3 pop-up footnotes, embedded local images, labelled and styled code blocks, and CJK text with the correct `xml:lang` (auto-detected Korean / Japanese / Chinese) plus fonts and line-breaking rules (`word-break: keep-all` for Korean).

## Features

- One file: splits into chapters at `#` headings (or at `##` when a single `#` is the book title); headings inside code blocks are ignored.
- Folder: every `.md` file in natural order (`ch2` before `ch10`), or the order in `book.toml`.
- Metadata from `book.toml`, a `---` front-matter block, or command-line options.
- Footnotes referenced in a chapter travel with that chapter when a file is split.
- Links between chapter files (`[next](02-setup.md)`) and to headings in other chapters (`#getting-started`) are rewritten.
- Raw HTML is kept when it is valid XHTML; otherwise it is escaped so the book stays valid.
- EPUB 3 navigation document plus `toc.ncx` for older readers.
- Reproducible output with `SOURCE_DATE_EPOCH`.

## Install

```sh
cargo build --release
# binary: target/release/ebookify  (ebookify.exe on Windows)
```

## Usage

```sh
ebookify book.md                        # writes book.epub next to book.md
ebookify examples/korean-book -o ko.epub
ebookify guide.md --title "My Guide" --author "Minho" --lang en --cover art.jpg
ebookify guide.md --no-cover --toc-depth 3 --css extra.css
ebookify check ko.epub
```

```text
$ ebookify examples/guide/guide.md -o guide.epub
Wrote guide.epub — "A Small Guide to Rust Errors" by Minho [en], 3 chapter(s), 1 image(s), 6.3 KB
check: OK (12 files, 5 spine items)

$ ebookify check broken.epub
ERROR   OEBPS/chap001.xhtml is not well-formed XML: ill-formed document: expected `</p>`, but `</body>` was found (byte 19)
broken.epub: INVALID — 1 error(s), 0 warning(s), 12 files, 5 spine items
```

`book.toml` (all keys optional):

```toml
title = "러스트로 만드는 작은 도구들"
author = "민호"
language = "ko"
description = "An example book"
cover = "cover.png"
chapters = ["01-시작하기.md", "02-파일-다루기.md", "10-마무리.md"]
```

Front matter at the top of a single file:

```markdown
---
title: A Small Guide to Rust Errors
author: Minho
lang: en
---
```

`ebookify check` exits with code 1 when it finds errors, so it can run in CI. It checks structure; it is not a full replacement for the official EPUBCheck.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. Unless you explicitly state otherwise, any contribution you submit for inclusion in this project, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
