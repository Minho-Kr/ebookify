[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# ebookify — コマンドひとつで Markdown を EPUB に

ebookify は、Markdown ファイル 1 つ、または章ごとのファイルを入れたフォルダーを、きれいで正しい EPUB 3 の電子書籍に変換します。Pandoc も LaTeX も Calibre も不要です。小さなバイナリひとつで本を組み立て、表紙がなければ描き、「完了」と言う前に自分の出力を検査します。

## キラー機能

- **画像がなくても本物の表紙。** `--cover image.png` を指定するか、本のフォルダーに `cover.png` を置くか、タイトルと著者からタイポグラフィの SVG 表紙を自動生成できます（配色はタイトルから選び、CJK に対応した改行を行います）。
- **EPUB チェッカー内蔵。** `ebookify check book.epub` は、コンテナ（mimetype が先頭にあり無圧縮か）、`container.xml`、パッケージ文書のメタデータ、manifest と spine の整合性、ナビゲーション文書、内部リンク、XHTML の整形式を検査します。ビルドのたびに自動で実行されます。
- **どの言語でも見栄えのよい本。** 見出しからの目次自動生成、EPUB 3 のポップアップ脚注、ローカル画像の埋め込み、言語ラベル付きのスタイル済みコードブロックに対応。CJK テキストには正しい `xml:lang`（韓国語・日本語・中国語を自動判定）、フォント、改行ルール（韓国語は `word-break: keep-all`）を適用します。

## 機能

- 単一ファイル：`#` 見出しで章に分割します（`#` が 1 つだけで本のタイトルの場合は `##` で分割）。コードブロック内の見出しは無視します。
- フォルダー：すべての `.md` ファイルを自然順（`ch2` は `ch10` より前）、または `book.toml` の順序で読み込みます。
- メタデータは `book.toml`、`---` のフロントマター、コマンドラインオプションから取得します。
- ファイルを分割するとき、各章で参照された脚注はその章と一緒に移動します。
- 章ファイル間のリンク（`[次へ](02-setup.md)`）や、別の章の見出しへのリンク（`#getting-started`）を書き換えます。
- 生の HTML は正しい XHTML ならそのまま残し、そうでなければエスケープして本の正しさを保ちます。
- EPUB 3 のナビゲーション文書に加えて、古いリーダー向けの `toc.ncx` も含めます。
- `SOURCE_DATE_EPOCH` で再現可能な出力を作れます。

## インストール

```sh
cargo build --release
# バイナリ: target/release/ebookify  （Windows では ebookify.exe）
```

## 使い方

```sh
ebookify book.md                        # book.md の隣に book.epub を書き出します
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

`book.toml`（キーはすべて省略可能）：

```toml
title = "러스트로 만드는 작은 도구들"
author = "민호"
language = "ko"
description = "サンプルの本"
cover = "cover.png"
chapters = ["01-시작하기.md", "02-파일-다루기.md", "10-마무리.md"]
```

単一ファイルの先頭にはフロントマターを書けます：

```markdown
---
title: A Small Guide to Rust Errors
author: Minho
lang: en
---
```

`ebookify check` はエラーを見つけると終了コード 1 を返すので、CI でも使えます。構造を検査するツールであり、公式の EPUBCheck を完全に置き換えるものではありません。

## ライセンス

[Apache License 2.0](LICENSE-APACHE) または [MIT License](LICENSE-MIT) のいずれかを選んで利用できます。
