[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# ebookify — 一条命令把 Markdown 变成 EPUB

ebookify 可以把一个 Markdown 文件，或一个装有各章文件的文件夹，转换成整洁、有效的 EPUB 3 电子书。不需要 Pandoc、LaTeX 或 Calibre：一个小小的可执行文件就能生成整本书，没有封面时自动绘制封面，并在宣布“完成”之前检查自己的输出。

## 杀手级功能

- **没有图片也有像样的封面。** 可以用 `--cover image.png` 指定，或在书的文件夹里放一个 `cover.png`，也可以让 ebookify 根据书名和作者自动生成排版式 SVG 封面（配色由书名决定，换行支持中日韩文字）。
- **内置 EPUB 检查器。** `ebookify check book.epub` 会检查容器（mimetype 是否位于最前且未压缩）、`container.xml`、包文档元数据、manifest 与 spine 的一致性、导航文档、内部链接以及 XHTML 是否格式良好。每次构建都会自动运行。
- **任何语言都排版得体。** 根据标题自动生成目录，支持 EPUB 3 弹出式脚注、嵌入本地图片、带语言标签的代码块样式。中日韩文本会使用正确的 `xml:lang`（自动识别韩文、日文、中文）以及相应的字体和断行规则（韩文使用 `word-break: keep-all`）。

## 功能

- 单个文件：在 `#` 标题处分章（如果只有一个 `#` 且它是书名，则在 `##` 处分章）；代码块中的标题会被忽略。
- 文件夹：按自然顺序（`ch2` 在 `ch10` 之前）读取所有 `.md` 文件，或按 `book.toml` 中的顺序。
- 元数据可以来自 `book.toml`、`---` 前置元数据块或命令行选项。
- 拆分文件时，某章引用的脚注会随该章一起移动。
- 会改写章节文件之间的链接（`[下一章](02-setup.md)`）以及指向其他章节标题的链接（`#getting-started`）。
- 原始 HTML 如果是有效的 XHTML 就保留，否则进行转义，确保书始终有效。
- 除 EPUB 3 导航文档外，还为旧式阅读器提供 `toc.ncx`。
- 设置 `SOURCE_DATE_EPOCH` 可获得可复现的输出。

## 安装

```sh
cargo build --release
# 可执行文件：target/release/ebookify（Windows 上为 ebookify.exe）
```

## 用法

```sh
ebookify book.md                        # 在 book.md 旁边生成 book.epub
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

`book.toml`（所有键都是可选的）：

```toml
title = "러스트로 만드는 작은 도구들"
author = "민호"
language = "ko"
description = "示例书"
cover = "cover.png"
chapters = ["01-시작하기.md", "02-파일-다루기.md", "10-마무리.md"]
```

单个文件的开头可以写前置元数据：

```markdown
---
title: A Small Guide to Rust Errors
author: Minho
lang: en
---
```

`ebookify check` 发现错误时返回退出码 1，因此可以用于 CI。它检查的是结构，并不能完全替代官方的 EPUBCheck。

## 许可证

可任选 [Apache License 2.0](LICENSE-APACHE) 或 [MIT License](LICENSE-MIT) 使用。
