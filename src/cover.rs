//! Generated typographic SVG covers.

use crate::util::{char_width, esc, hash64};

const PALETTES: [(&str, &str, &str); 6] = [
    ("#1f3a5f", "#f4efe6", "#e0b04a"),
    ("#2d2a32", "#f5f1e8", "#d4674a"),
    ("#174d3f", "#f2efe4", "#c9b458"),
    ("#5a1f2b", "#f7efe5", "#e3a857"),
    ("#f1ece2", "#1d1d1f", "#b8432f"),
    ("#26355d", "#eef1f7", "#7fb7be"),
];

fn width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

/// Greedy word wrap; CJK runs may break between any two characters.
pub fn wrap(text: &str, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let pieces: Vec<String> = if width(word) > max {
            let mut v = vec![String::new()];
            for c in word.chars() {
                if width(v.last().unwrap()) + char_width(c) > max {
                    v.push(String::new());
                }
                v.last_mut().unwrap().push(c);
            }
            v
        } else {
            vec![word.to_string()]
        };
        for p in pieces {
            let sep = usize::from(!cur.is_empty());
            if !cur.is_empty() && width(&cur) + sep + width(&p) > max {
                lines.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(&p);
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Build a 1600×2560 SVG cover with the title and author(s).
pub fn svg_cover(title: &str, authors: &[String], lang: &str) -> String {
    let (bg, fg, accent) = PALETTES[(hash64(title) % PALETTES.len() as u64) as usize];
    let lines = wrap(title, 16);
    let longest = lines.iter().map(|l| width(l)).max().unwrap_or(1).max(1);
    let fs = (1300.0 / (longest as f64 * 0.56)).clamp(80.0, 190.0).round();
    let lh = fs * 1.2;
    let block = lh * lines.len() as f64;
    let top = 1150.0 - block / 2.0 + fs;
    let mut t = String::new();
    for (i, l) in lines.iter().enumerate() {
        t.push_str(&format!(
            "<text x=\"800\" y=\"{:.0}\" class=\"t\">{}</text>\n",
            top + i as f64 * lh,
            esc(l)
        ));
    }
    let author = authors.join(", ");
    let fonts = "'Noto Serif CJK KR','Noto Serif CJK JP','Noto Serif CJK SC','Source Han Serif',Georgia,'Times New Roman',serif";
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" version="1.1" width="1600" height="2560" viewBox="0 0 1600 2560" xml:lang="{lang}">
<title>{title_e}</title>
<style>text {{ font-family: {fonts}; fill: {fg}; text-anchor: middle; }} .t {{ font-size: {fs}px; font-weight: 700; }} .a {{ font-size: 72px; letter-spacing: 4px; }}</style>
<rect width="1600" height="2560" fill="{bg}"/>
<rect x="80" y="80" width="1440" height="2400" fill="none" stroke="{accent}" stroke-width="6"/>
<rect x="110" y="110" width="1380" height="2340" fill="none" stroke="{accent}" stroke-width="2"/>
<line x1="600" y1="{l1:.0}" x2="1000" y2="{l1:.0}" stroke="{accent}" stroke-width="8"/>
{t}<line x1="600" y1="{l2:.0}" x2="1000" y2="{l2:.0}" stroke="{accent}" stroke-width="8"/>
<text x="800" y="2150" class="a">{author_e}</text>
</svg>
"#,
        title_e = esc(title),
        author_e = esc(&author),
        l1 = top - fs - 120.0,
        l2 = top + block - fs + 140.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_latin_and_cjk() {
        assert_eq!(wrap("The Quick Brown Fox Jumps", 10), ["The Quick", "Brown Fox", "Jumps"]);
        let l = wrap("러스트로배우는전자책만들기", 8);
        assert!(l.iter().all(|x| width(x) <= 8));
        assert_eq!(l.concat(), "러스트로배우는전자책만들기");
    }

    #[test]
    fn cover_is_valid_xml() {
        let s = svg_cover("Tom & Jerry <Notes>", &["A. Writer".into()], "en");
        assert!(s.contains("Tom &amp; Jerry &lt;Notes&gt;"));
        crate::check::well_formed(s.as_bytes()).unwrap();
    }
}
