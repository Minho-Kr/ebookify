[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# ebookify — 명령 하나로 Markdown을 EPUB으로

ebookify는 Markdown 파일 하나, 또는 장(chapter) 파일이 담긴 폴더를 깔끔하고 유효한 EPUB 3 전자책으로 바꿔 줘요. Pandoc도, LaTeX도, Calibre도 필요 없어요. 작은 실행 파일 하나가 책을 만들고, 표지가 없으면 그려 주고, "완료"라고 말하기 전에 결과물을 직접 검사해요.

## 핵심 기능

- **그림이 없어도 제대로 된 표지.** `--cover image.png`를 주거나, 책 폴더에 `cover.png`를 넣거나, 제목과 저자로 타이포그래피 SVG 표지를 자동으로 만들 수 있어요(제목에 따라 색 조합을 고르고, 한중일 문자에 맞게 줄을 바꿔요).
- **내장 EPUB 검사기.** `ebookify check book.epub`은 컨테이너(mimetype이 맨 앞에, 압축 없이 저장됐는지), `container.xml`, 패키지 문서 메타데이터, manifest와 spine의 일치, 목차 문서, 내부 링크, XHTML 형식(well-formedness)을 검사해요. 빌드할 때마다 자동으로 실행돼요.
- **어떤 언어로 써도 보기 좋은 책.** 제목(heading)으로 목차를 자동으로 만들고, EPUB 3 팝업 각주, 로컬 이미지 포함, 언어 라벨이 붙은 코드 블록 스타일을 지원해요. 한중일 텍스트에는 올바른 `xml:lang`(한국어/일본어/중국어 자동 감지)과 글꼴, 줄바꿈 규칙(한국어는 `word-break: keep-all`)을 적용해요.

## 기능

- 파일 하나: `#` 제목에서 장을 나눠요(`#`가 하나뿐이고 책 제목이면 `##`에서 나눠요). 코드 블록 안의 제목은 무시해요.
- 폴더: 모든 `.md` 파일을 자연 정렬 순서(`ch2`가 `ch10`보다 앞)로, 또는 `book.toml`에 적은 순서로 읽어요.
- 메타데이터는 `book.toml`, `---` 프런트 매터, 명령줄 옵션에서 가져와요.
- 파일을 나눌 때 각 장에서 참조한 각주는 그 장과 함께 옮겨져요.
- 장 파일 사이 링크(`[다음](02-setup.md)`)와 다른 장의 제목으로 가는 링크(`#getting-started`)를 알맞게 고쳐요.
- 원시 HTML은 유효한 XHTML이면 그대로 두고, 아니면 이스케이프해서 책이 계속 유효하도록 해요.
- EPUB 3 목차 문서와 함께, 오래된 리더기를 위한 `toc.ncx`도 넣어요.
- `SOURCE_DATE_EPOCH`로 재현 가능한 결과물을 만들 수 있어요.

## 설치

```sh
cargo build --release
# 실행 파일: target/release/ebookify  (Windows에서는 ebookify.exe)
```

## 사용법

```sh
ebookify book.md                        # book.md 옆에 book.epub을 만들어요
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

`book.toml` (모든 키는 선택 사항이에요):

```toml
title = "러스트로 만드는 작은 도구들"
author = "민호"
language = "ko"
description = "예제 책"
cover = "cover.png"
chapters = ["01-시작하기.md", "02-파일-다루기.md", "10-마무리.md"]
```

파일 하나를 쓸 때는 맨 위에 프런트 매터를 둘 수 있어요:

```markdown
---
title: A Small Guide to Rust Errors
author: Minho
lang: en
---
```

`ebookify check`는 오류를 찾으면 종료 코드 1을 돌려주기 때문에 CI에서도 쓸 수 있어요. 구조를 검사하는 도구이고, 공식 EPUBCheck를 완전히 대신하지는 않아요.

## 라이선스

[Apache License 2.0](LICENSE-APACHE)과 [MIT 라이선스](LICENSE-MIT) 중 원하는 쪽을 골라 쓸 수 있어요.
