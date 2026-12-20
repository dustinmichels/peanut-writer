use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use regex::Regex;

use super::images::{decode_pic, jpeg_orientation, upright};
use super::inline::FOOTNOTE_MARK;
use super::{Draw, NoDraw, blocks::bookmark_name, write};
use crate::doc::{self, Block};
use crate::style::DocxStyle;

const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const NS_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Covers every block and inline type.
const SAMPLE: &str = r#"---
title: A Test Document
subtitle: Covering everything
author: Ada Lovelace
date: 10 November 2026
abstract: A short abstract & summary.
---

[TOC]

# Introduction

As @fig:plot and @tbl:sales show (and @fig:vector, unlike @fig:nowhere), text can be **bold *and italic* or ~~struck~~**, `code`,
a [link](https://example.com/a?b=1&c=2), mail <ada@example.com>, a line  
break, an inline ![](dot.png) image, an unsized ![](blank.svg) one, ![](gone.png) a missing one, and a note.[^note]

[^note]: The note, with [a link](https://example.org) and an image ![](dot.png).

    Its second paragraph.

A second note holds blocks.[^blocks]

[^blocks]: - a list
    - in a note

    > A quote in a note.

## Lists

- one
- two
  - nested
    1. deep

3. three
4. four

1. loose

   with a second paragraph

2. items

> A quote with *emphasis*.
>
> - and a list

~~~go
func main() {
<TAB>fmt.Println("tab<TAB>inside")
}
~~~

![A plot of things](dot.png){#fig:plot width=50%}

![A vector drawing](drawing.svg){#fig:vector align=left wrap=true}

![Not there](nope.png){#fig:gone}

![](dot.png)

![Dots](dot.png) ![](drawing.svg)
![](nope.png)
Figure: A grid of pictures {#fig:grid columns=2 width=80% align=right wrap=true}

![](dot.png)
![](dot.png)
Figure:

| Year | Sales | Note |
|:-----|------:|:----:|
| 2024 | 10 | up |
| 2025 | 20 | *more* |

Table: Sales by year {#tbl:sales}

| A | B |
|---|---|
| 1 | 2 |

Math: $\frac{a}{b}$ in a line, $$\int f$$ displayed in one, and @eq:energy.

$$ E = mc^2 $$ {#eq:energy}

$$
a + b
$$

---

\pagebreak

### Third level

#### Fourth level

##### Fifth level

###### Sixth level

Unicode passes: 日本語, “quotes”, é, emoji 🥜, and a control<CTRL>char.
"#;

fn sample() -> String {
    SAMPLE.replace("<TAB>", "\t").replace("<CTRL>", "\u{1}")
}

/// A fresh folder for a test's pictures.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pw-docx-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes dot.png (40×20), drawing.svg (200×100) and blank.svg (no size)
/// into dir; returns the PNG's bytes.
fn write_fixtures(dir: &Path) -> Vec<u8> {
    let img = image::RgbaImage::from_fn(40, 20, |x, y| {
        image::Rgba([(x * 6) as u8, 120, (y * 12) as u8, 255])
    });
    let mut png = Vec::new();
    img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    std::fs::write(dir.join("dot.png"), &png).unwrap();
    std::fs::write(
        dir.join("drawing.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100"><circle cx="50" cy="50" r="40"/></svg>"#,
    )
    .unwrap();
    // No size, so an inline one is drawn at a guessed width, then again.
    std::fs::write(
        dir.join("blank.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#,
    )
    .unwrap();
    png
}

/// Draws every SVG and formula as the same PNG, counting the calls.
struct Stub {
    png: Vec<u8>,
    rasterized: usize,
    drawn: usize,
}

impl Draw for Stub {
    fn rasterize(&mut self, path: &str, _: f64) -> Option<Vec<u8>> {
        if !path.ends_with(".svg") {
            return None;
        }
        self.rasterized += 1;
        Some(self.png.clone())
    }
    fn equations(&mut self, ms: &[(String, bool)], _: f64) -> Vec<Option<Vec<u8>>> {
        self.drawn += ms.len();
        vec![Some(self.png.clone()); ms.len()]
    }
}

fn style(id: &str) -> DocxStyle {
    crate::docx_style(id)
}

/// The files of a zip archive, by name.
fn unzip(data: &[u8]) -> HashMap<String, Vec<u8>> {
    let u16_at = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]) as usize;
    let u32_at = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
    let end = data.len() - 22;
    assert_eq!(u32_at(end), 0x06054b50, "no end of central directory");
    let (count, mut at) = (u16_at(end + 10), u32_at(end + 16));
    let mut files = HashMap::new();
    for _ in 0..count {
        assert_eq!(u32_at(at), 0x02014b50, "bad central directory entry");
        let (method, size, name_len) = (u16_at(at + 10), u32_at(at + 20), u16_at(at + 28));
        let extra = u16_at(at + 30) + u16_at(at + 32);
        let local = u32_at(at + 42);
        let name = String::from_utf8(data[at + 46..at + 46 + name_len].to_vec()).unwrap();
        at += 46 + name_len + extra;
        assert_eq!(u32_at(local), 0x04034b50, "{name}: bad local header");
        let start = local + 30 + u16_at(local + 26) + u16_at(local + 28);
        let packed = &data[start..start + size];
        let body = match method {
            0 => packed.to_vec(),
            8 => {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(packed)
                    .read_to_end(&mut out)
                    .unwrap();
                out
            }
            m => panic!("{name}: method {m}"),
        };
        files.insert(name, body);
    }
    files
}

fn part(data: &[u8], name: &str) -> String {
    String::from_utf8(
        unzip(data)
            .remove(name)
            .unwrap_or_else(|| panic!("no {name}")),
    )
    .unwrap()
}

fn part_xml(src: &str, dir: Option<&Path>, name: &str, st: &DocxStyle) -> String {
    part(&write(&doc::parse(src, dir), dir, st, &mut NoDraw), name)
}

fn count_footnotes(blocks: &[Block]) -> usize {
    let mut n = 0;
    doc::walk(&mut blocks.to_vec(), &mut |_| {}, &mut |x| {
        if x.ty == doc::FOOTNOTE {
            n += 1;
        }
    });
    n
}

/// What the checks need from one XML part.
#[derive(Default)]
struct PartInfo {
    /// r:id and r:embed values.
    rel_ids: Vec<String>,
    bookmarks: HashSet<String>,
    /// REF field targets.
    refs: Vec<String>,
    /// w:footnoteReference
    note_refs: usize,
    /// w:footnote with an id > 0
    notes: usize,
}

/// Parses an XML part, collecting what the checks need.
fn scan(text: &str) -> Result<PartInfo, roxmltree::Error> {
    let doc = roxmltree::Document::parse(text)?;
    let mut info = PartInfo::default();
    for n in doc.descendants().filter(|n| n.is_element()) {
        for a in n.attributes() {
            if a.namespace() == Some(NS_REL) && (a.name() == "id" || a.name() == "embed") {
                info.rel_ids.push(a.value().to_string());
            }
        }
        if n.tag_name().namespace() != Some(NS_W) {
            continue;
        }
        let attr = |local: &str| n.attribute((NS_W, local)).unwrap_or_default();
        match n.tag_name().name() {
            "bookmarkStart" => {
                info.bookmarks.insert(attr("name").to_string());
            }
            "instrText" => {
                let f: Vec<&str> = n.text().unwrap_or_default().split_whitespace().collect();
                if f.len() >= 2 && f[0] == "REF" {
                    info.refs.push(f[1].to_string());
                }
            }
            "footnoteReference" => info.note_refs += 1,
            "footnote" => {
                let id = attr("id");
                if attr("type").is_empty() && !id.is_empty() && !id.starts_with('-') && id != "0" {
                    info.notes += 1;
                }
            }
            _ => {}
        }
    }
    Ok(info)
}

fn check_package(id: &str, data: &[u8], want_notes: usize) {
    let files = unzip(data);
    for name in [
        "[Content_Types].xml",
        "_rels/.rels",
        "docProps/core.xml",
        "word/document.xml",
        "word/styles.xml",
        "word/numbering.xml",
        "word/settings.xml",
        "word/footnotes.xml",
        "word/_rels/document.xml.rels",
    ] {
        assert!(files.contains_key(name), "{id}: missing part {name}");
    }
    let mut infos = HashMap::new();
    for (name, b) in &files {
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let text = std::str::from_utf8(b).unwrap();
            let info =
                scan(text).unwrap_or_else(|e| panic!("{id}: {name} is not well-formed: {e}"));
            infos.insert(name.clone(), info);
        }
    }

    // Every REF points at a bookmark.
    let body = &infos["word/document.xml"];
    for r in &body.refs {
        assert!(body.bookmarks.contains(r), "{id}: REF {r} has no bookmark");
    }
    assert!(!body.refs.is_empty(), "{id}: no REF fields");

    // Relationship ids exist, internal targets are in the package, and
    // every media file is a target.
    let mut targets = HashSet::new();
    for p in [
        "word/document.xml",
        "word/footnotes.xml",
        "word/footer1.xml",
    ] {
        if !files.contains_key(p) {
            continue;
        }
        let file = p.strip_prefix("word/").unwrap();
        let rels_name = format!("word/_rels/{file}.rels");
        let mut rels = HashSet::new();
        if let Some(b) = files.get(&rels_name) {
            let text = std::str::from_utf8(b).unwrap();
            let x = roxmltree::Document::parse(text).unwrap();
            for r in x.descendants().filter(|n| n.has_tag_name("Relationship")) {
                rels.insert(r.attribute("Id").unwrap().to_string());
                let target = r.attribute("Target").unwrap();
                if r.attribute("TargetMode") != Some("External") {
                    let t = format!("word/{target}");
                    assert!(
                        files.contains_key(&t),
                        "{id}: {rels_name} points at missing {target}"
                    );
                    targets.insert(t);
                }
            }
        }
        for rid in &infos[p].rel_ids {
            assert!(
                rels.contains(rid),
                "{id}: {p} uses {rid}, not in {rels_name}"
            );
        }
    }
    for name in files.keys() {
        if name.starts_with("word/media/") {
            assert!(targets.contains(name), "{id}: {name} is not used");
        }
    }

    let notes = &infos["word/footnotes.xml"];
    assert!(
        body.note_refs == want_notes && notes.notes == want_notes,
        "{id}: {} footnote references and {} footnotes, want {want_notes}",
        body.note_refs,
        notes.notes
    );
}

#[test]
fn docx_writes_every_template() {
    let dir = temp_dir("write");
    let png = write_fixtures(&dir);
    let d = doc::parse(&sample(), Some(&dir));
    let want_notes = count_footnotes(&d.blocks);
    assert!(want_notes > 0, "sample has no footnotes");
    let mut stub = Stub {
        png,
        rasterized: 0,
        drawn: 0,
    };
    let templates = crate::templates();
    assert!(!templates.is_empty());
    for t in &templates {
        let st = style(&t.id);
        check_package(&t.id, &write(&d, Some(&dir), &st, &mut stub), want_notes);
        check_package(&t.id, &write(&d, Some(&dir), &st, &mut NoDraw), want_notes);
    }
    assert!(
        stub.rasterized > 0,
        "rasterize was never called for the SVG"
    );
    assert!(stub.drawn > 0, "equations was never called");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn docx_entry_tabs() {
    let src = "# Work\n\n## Planner | 2024\n\n*City Hall* | Providence\n\nLeave this | alone.";
    let mut st = style("classic");
    st.entry_tabs = true;
    let xml = part_xml(src, None, "word/document.xml", &st);
    assert!(
        xml.matches(r#"<w:tab w:val="right""#).count() == 2
            && xml.matches(r#"w:leader="dot""#).count() == 1
            && xml.contains("Leave this | alone.")
            && xml.contains("Providence"),
        "expected a dotted date, plain location tab and unchanged prose: {xml}"
    );
}

/// A hand-edited template.json's odd values still make a file Word opens:
/// font sizes 1–1638pt, spacing 0–1584pt, the text inside the page.
#[test]
fn docx_odd_styles_stay_in_words_limits() {
    let dir = temp_dir("odd");
    write_fixtures(&dir);
    let d = doc::parse(&sample(), Some(&dir));
    let sizes = Regex::new(r#"<w:sz w:val="(\d+)""#).unwrap();
    let spacing =
        Regex::new(r#"w:(?:before|after|line|firstLine|top|left|right|bottom)="(-?\d+)""#).unwrap();
    let styles = [
        DocxStyle {
            font_size: 0.1,
            space_after: -6.0,
            heading_sizes: vec![-1.0],
            columns: -2,
            ..Default::default()
        },
        DocxStyle {
            font_size: 1e9,
            title_size: 5000.0,
            line_spacing: 1e9,
            space_after: 1e9,
            first_line_indent: 1e9,
            margin: 1e9,
            columns: 1_000_000_000,
            heading_sizes: vec![1e9],
            ..Default::default()
        },
        DocxStyle {
            margin: 5.0,
            columns: 50,
            ..Default::default()
        },
    ];
    for st in &styles {
        let out = write(&d, Some(&dir), st, &mut NoDraw);
        check_package("odd", &out, count_footnotes(&d.blocks));
        for (name, b) in unzip(&out) {
            let Ok(text) = String::from_utf8(b) else {
                continue;
            };
            for m in sizes.captures_iter(&text) {
                let n: i64 = m[1].parse().unwrap();
                assert!((2..=3276).contains(&n), "{st:?}: {name}: {}", &m[0]);
            }
            for m in spacing.captures_iter(&text) {
                let n: i64 = m[1].parse().unwrap();
                assert!((0..=31680).contains(&n), "{st:?}: {name}: {}", &m[0]);
            }
            assert!(
                !text.contains(r#"cx="-"#) && !text.contains(r#"cy="-"#),
                "{st:?}: {name}: negative picture size"
            );
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn docx_bookmark_name() {
    let mut used = HashSet::new();
    let long = "x".repeat(60);
    for label in ["fig:a", "fig-a", "tbl:é", &long, &long] {
        let name = bookmark_name(label, &mut used);
        assert!(
            name.len() <= 40 && name.starts_with('_'),
            "{label:?} → {name:?}"
        );
        assert!(
            name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric()),
            "{label:?} → {name:?}"
        );
    }
    assert_eq!(used.len(), 5, "names not unique: {used:?}");
}

/// A note's figures and tables are counted in Word's numbering where its
/// mark is, not in the note (a separate story), and a note starting with a
/// table has its mark before the table, not in the first cell.
#[test]
fn docx_numbered_items_in_footnotes() {
    let dir = temp_dir("notes");
    write_fixtures(&dir);
    let src = "Text.[^n] Then:\n\n![B](dot.png){#fig:b}\n\n[^n]: | A | B |\n    |---|---|\n    | 1 | 2 |\n\n    ![N](dot.png){#fig:n}\n";
    let out = write(
        &doc::parse(src, Some(&dir)),
        Some(&dir),
        &style("classic"),
        &mut NoDraw,
    );
    let (body, notes) = (
        part(&out, "word/document.xml"),
        part(&out, "word/footnotes.xml"),
    );
    assert_eq!(
        body.matches("SEQ Figure").count(),
        2,
        "the note's, hidden, and B's"
    );
    assert_eq!(body.matches("SEQ Table").count(), 1, "the note's, hidden");
    assert!(!notes.contains("SEQ "), "footnotes have SEQ fields");
    let (mark, tbl) = (notes.find("<w:footnoteRef/>"), notes.find("<w:tbl>"));
    assert!(
        mark.is_some() && tbl.is_some() && mark < tbl,
        "note mark at {mark:?}, table at {tbl:?}: the mark should come first"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// A note starting with a quote holding a table or a list has its mark
/// before them too, not in the first cell or item.
#[test]
fn docx_footnote_mark_before_quoted_blocks() {
    for note in ["> | A |\n    > |---|\n    > | 1 |\n", "> - item\n"] {
        let xml = part_xml(
            &format!("Text.[^n]\n\n[^n]: {note}"),
            None,
            "word/footnotes.xml",
            &style("classic"),
        );
        let first = xml.split_once(r#"<w:footnote w:id="1">"#).unwrap().1;
        let want =
            format!(r#"<w:p><w:pPr><w:pStyle w:val="FootnoteText"/></w:pPr>{FOOTNOTE_MARK}</w:p>"#);
        assert!(
            first.starts_with(&want),
            "{note:?}: the note doesn't start with its mark on its own: {}",
            &first[..first.len().min(300)]
        );
    }
}

/// A note within a note keeps all its text, in brackets: its list items,
/// code and quotes too, not just its paragraphs, and a figure's picture. Its
/// numbered figure is counted where the outer note's mark is, so Word
/// doesn't renumber the figures after it.
#[test]
fn docx_note_within_note() {
    let dir = temp_dir("inner");
    write_fixtures(&dir);
    let src = "Text.[^a]\n\n![Body](dot.png)\n\n[^a]: See.[^b]\n\n[^b]: - one\n\n    ```\n    two\n    ```\n\n    > three\n\n    ![Inner](dot.png)\n";
    let st = style("classic");
    let notes = part_xml(src, Some(&dir), "word/footnotes.xml", &st);
    for want in [
        ">one<",
        ">two<",
        ">three<",
        "<w:drawing>",
        ">Figure <",
        ">Inner<",
    ] {
        assert!(
            notes.contains(want),
            "the note within a note lost {want}: {notes}"
        );
    }
    let body = part_xml(src, Some(&dir), "word/document.xml", &st);
    assert_eq!(
        body.matches("SEQ Figure").count(),
        2,
        "the inner note's, hidden, and Body's"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// With a first-line indent (Academic), only a paragraph after a paragraph
/// is indented, as in the PDF: not the first, nor one after a heading or list.
#[test]
fn docx_first_line_indent_only_after_paragraph() {
    let xml = part_xml(
        "One.\n\nTwo.\n\n# H\n\nThree.\n\n- item\n\nFour.\n",
        None,
        "word/document.xml",
        &style("academic"),
    );
    let first = r#"<w:pPr><w:pStyle w:val="FirstParagraph"/></w:pPr>"#;
    for (text, want) in [
        ("One.", true),
        ("Two.", false),
        ("Three.", true),
        ("Four.", true),
    ] {
        let before = xml
            .split_once(&format!(r#"<w:t xml:space="preserve">{text}"#))
            .unwrap()
            .0;
        let p = &before[before.rfind("<w:p>").unwrap()..];
        assert_eq!(p.contains(first), want, "{text}: {p}");
    }
}

/// JPEG data with an EXIF block saying orientation o.
fn with_orientation(data: &[u8], o: u8) -> Vec<u8> {
    // APP1: Exif, big-endian TIFF, one directory entry: Orientation = o.
    let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01".to_vec();
    exif.extend_from_slice(&0x0112u16.to_be_bytes());
    exif.extend_from_slice(&3u16.to_be_bytes()); // SHORT
    exif.extend_from_slice(&1u32.to_be_bytes());
    exif.extend_from_slice(&[0, o, 0, 0, 0, 0, 0, 0]);
    let mut out = data[..2].to_vec();
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&exif);
    out.extend_from_slice(&data[2..]);
    out
}

/// A photo stored on its side (EXIF orientation 6, as phones write it) is
/// turned so Word lays it out upright: 16×8 stored, red left and blue right,
/// becomes 8×16 with red on top.
#[test]
fn docx_upright() {
    let img = image::RgbImage::from_fn(16, 8, |x, _| {
        if x < 8 {
            image::Rgb([255, 0, 0])
        } else {
            image::Rgb([0, 0, 255])
        }
    });
    let mut stored = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut stored, 100)
        .encode_image(&img)
        .unwrap();
    assert_eq!(
        upright(stored.clone()),
        stored,
        "a JPEG without EXIF was re-encoded"
    );

    let p = decode_pic(upright(with_orientation(&stored, 6))).expect("a picture");
    assert_eq!((p.px, p.py), (8, 16));
    assert_eq!(
        jpeg_orientation(&p.data),
        1,
        "the turned copy still says to turn it"
    );
    let out = image::load_from_memory(&p.data).unwrap().to_rgb8();
    for (y, red, name) in [(2, true, "top"), (13, false, "bottom")] {
        let px = out.get_pixel(4, y);
        assert_eq!(px[0] > px[2], red, "{name}: {px:?}");
    }
}

/// Word shows citations and the reference list as the style writes them.
#[test]
fn docx_engine_formats_citations() {
    let dir = temp_dir("cite");
    let bib = dir.join("Doc.bib");
    std::fs::write(
        &bib,
        "@book{lee2019, title={Shells}, author={Lee, Ann}, date={2019}, publisher={Acme}}\n",
    )
    .unwrap();
    let req = crate::Request {
        markdown: "As shown [@lee2019, p. 4]. Lost [@nope].\n".into(),
        bibliography: Some(bib),
        ..Default::default()
    };
    let path = dir.join("cite.docx");
    crate::Engine::new()
        .export_docx(&req, &path)
        .unwrap_or_else(|e| panic!("{e}"));
    let body = part(&std::fs::read(&path).unwrap(), "word/document.xml");
    for want in [
        "(Lee, 2019, p. 4)",
        "[nope?]",
        r#"<w:pStyle w:val="Bibliography"/>"#,
        "Shells",
    ] {
        assert!(body.contains(want), "no {want}: {body}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// The Engine writes the welcome document as a package Word reads, with its
/// math drawn as pictures.
#[test]
fn docx_engine_exports_welcome() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let req = crate::Request {
        markdown: std::fs::read_to_string(fixtures.join("welcome.md")).unwrap(),
        base_dir: Some(fixtures),
        ..Default::default()
    };
    let dir = temp_dir("engine");
    let path = dir.join("welcome.docx");
    crate::Engine::new()
        .export_docx(&req, &path)
        .unwrap_or_else(|e| panic!("{e}"));
    let files = unzip(&std::fs::read(&path).unwrap());
    let body = String::from_utf8(files["word/document.xml"].clone()).unwrap();
    scan(&body).expect("word/document.xml is well-formed");
    assert!(body.contains("<w:drawing>"));
    assert!(files.keys().any(|n| n.starts_with("word/media/")));
    std::fs::remove_dir_all(&dir).ok();
}
