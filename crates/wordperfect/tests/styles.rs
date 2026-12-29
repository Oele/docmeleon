//! Styles and lists of versions 5.0 and 5.1.

mod any;
mod build;

use any::check_items;
use build::*;
use docmeleon_core::{How, Limits, Losses, What};
use docmeleon_text::*;
use docmeleon_wordperfect::{Packet, Version, open};

fn read(packets: Vec<Packet<'static>>, text: Vec<u8>) -> (Document, Losses) {
    let (document, losses) =
        open(&file(packets, &[], text, Version::V51), &Limits::default()).expect("a document");
    check_items(&document);
    (document, losses)
}

fn kinds(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.filter_map(|block| if let Block::Paragraph(p) = block { Some(p) } else { None }).collect()
}

fn words_of(inlines: &[Inline]) -> String {
    let word = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "^".to_owned(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(word).collect()
}

/// The list, the level and the number that an item says.
type Place = (u32, u8, Option<u32>);

/// The label of each paragraph with its place, and its text.
fn items(document: &Document) -> Vec<(String, Option<Place>, String)> {
    let of = |p: &Paragraph| {
        let item = p.label.as_ref().and_then(|label| label.item);
        let item = item.map(|item| (item.list.0, item.level, item.start));
        (words_of(p.typed_label()), item, words_of(&p.inlines))
    };
    paragraphs(document).into_iter().map(of).collect()
}

/// A style that a code names by its number, with the codes before its text.
fn style(number: u8, name: &[u8], codes: &[u8]) -> Packet<'static> {
    let mut data = name.to_vec();
    data.resize(77, 0);
    data[21] = 1;
    data.push(number);
    data.extend(words(&[codes.len() as u16, 0, 0, 0, 0]));
    data.extend(codes);
    packet(0x100 + u16::from(number), data)
}

fn starts(number: u8, name: &[u8], codes: &[u8]) -> Vec<u8> {
    text![group(0xdb, 0, &text![[0; 8], [0x81, number, 0, 0], name, [0]]), codes, group(0xdb, 3, &[0])]
}

fn ends(codes: &[u8]) -> Vec<u8> {
    text![group(0xdb, 1, &[0; 20]), codes, group(0xdb, 3, &[0])]
}

/// The number of a paragraph, with those that all levels had before it.
fn number(level: u8, before: [u16; 8], shown: &[u8]) -> Vec<u8> {
    group(0xd8, 1, &text![[level], words(&before), shown])
}

/// What the numbers of each level look like, and which have that of the level around them before them.
fn define(levels: &[u8; 24], attached: u8) -> Vec<u8> {
    let mut data = vec![0; 132];
    data[40..64].copy_from_slice(levels);
    data[100] = attached;
    group(0xd2, 2, &data)
}

#[test]
fn styles_hold_for_a_part_of_the_text() {
    let packets = vec![
        style(3, b"Term", &text![on(BOLD), margins(2400, 1200)]),
        style(5, b"\x7fa2Point \xc0\x17\x01\xc0", &on(ITALIC)),
    ];
    let text = text![
        "a",
        starts(3, b"Term", &on(BOLD)),
        "b",
        text![starts(5, b"Point", &on(ITALIC)), "c", ends(&off(ITALIC)), "d", HRT, "e"],
        ends(&off(BOLD)),
        "f",
        // One of which the file has only the name, and none.
        text![starts(9, b"Other", b""), "g", ends(b""), ends(b""), "h"],
    ];
    let (document, losses) = read(packets, text);
    assert!(losses.is_empty(), "{losses:?}");
    let styles = document.styles.iter().map(|style| (style.name.as_str(), style.kind));
    let letter =
        docmeleon_packing::wordperfect::text_of(1, 0x17, docmeleon_packing::wordperfect::Version::Five1);
    let point = format!("Point {} 2", letter.unwrap());
    let kind = StyleKind::Character;
    assert_eq!(styles.collect::<Vec<_>>(), [("Term", kind), (&point, kind), ("Other", kind)]);
    let (bold, italic) = (document.styles[0].chars.clone(), document.styles[1].chars.clone());
    assert_eq!(bold, CharProps { bold: Some(true), ..CharProps::default() });
    assert_eq!(italic, CharProps { italic: Some(true), ..CharProps::default() });
    // Styles for characters say nothing of paragraphs.
    assert!(document.styles.iter().all(|style| style.paras.is_empty()));
    let inlines = paragraphs(&document).into_iter().flat_map(|p| &p.inlines);
    let said = inlines.map(|inline| {
        (words_of(std::slice::from_ref(inline)), inline.style.map(|id| id.0), inline.props.bold)
    });
    let expected = [
        ("a", None, None),
        ("b", Some(0), None),
        ("c", Some(1), Some(true)),
        ("d", Some(0), None),
        ("e", Some(0), None),
        ("f", None, None),
        ("g", Some(2), None),
        ("h", None, None),
    ];
    assert_eq!(said.collect::<Vec<_>>(), expected.map(|(text, style, bold)| (text.to_owned(), style, bold)));
}

#[test]
fn numbers_as_the_file_defines_them() {
    let line = |level: u8, before: [u16; 8], shown: &str, text: &str| {
        text![number(level, before, shown.as_bytes()), indent(1800, None), text, HRT]
    };
    // "1", "1.1" and "A.", after a word that was typed.
    let text = text![
        define(b" 1 .1  A. 1. a. 1) a) i.", 2),
        text!["PART ", line(0x80, [0; 8], "1", "one")],
        line(0x81, [1, 0, 0, 0, 0, 0, 0, 0], "1.1", "two"),
        line(0x82, [1, 1, 0, 0, 0, 0, 0, 0], "A.", "three"),
        line(0x82, [1, 1, 1, 0, 0, 0, 0, 0], "B.", "four"),
        text!["PART ", line(0x80, [1, 1, 2, 0, 0, 0, 0, 0], "2", "five")],
        line(0x81, [2, 0, 0, 0, 0, 0, 0, 0], "2.1", "six"),
        // It goes on elsewhere.
        line(0x81, [2, 6, 0, 0, 0, 0, 0, 0], "2.7", "seven"),
    ];
    let (document, losses) = read(Vec::new(), text);
    assert!(losses.is_empty(), "{losses:?}");
    let item =
        |label: &str, level, start, text: &str| (label.to_owned(), Some((0, level, start)), text.to_owned());
    let expected = [
        item("PART 1^", 0, None, "one"),
        item("1.1^", 1, None, "two"),
        item("A.^", 2, None, "three"),
        item("B.^", 2, None, "four"),
        item("PART 2^", 0, None, "five"),
        item("2.1^", 1, None, "six"),
        item("2.7^", 1, Some(7), "seven"),
        (String::new(), None, String::new()),
    ];
    assert_eq!(items(&document), expected);
    let labels: Vec<_> = document.lists[0].levels.iter().map(|level| level.label.clone()).collect();
    let (text, own) = (|text: &str| LabelPart::Text(text.to_owned()), LabelPart::Number);
    assert_eq!(labels[..2], [vec![text("PART "), own(0)], vec![own(0), text("."), own(1)]]);
    // The first number of the level around it can come after one of a level in it. The document would have 2 there.
    let odd = text![
        define(b" 1 .1  A. 1. a. 1) a) i.", 2),
        line(0x81, [1, 0, 0, 0, 0, 0, 0, 0], "1.1", "one"),
        line(0x80, [0; 8], "1", "two"),
        line(0x80, [1, 0, 0, 0, 0, 0, 0, 0], "2", "three"),
    ];
    let expected = [
        item("1.1^", 1, None, "one"),
        item("1^", 0, Some(1), "two"),
        item("2^", 0, None, "three"),
        (String::new(), None, String::new()),
    ];
    assert_eq!(items(&read(Vec::new(), odd).0), expected);
    // A level without items has what the file says of it.
    assert_eq!((&labels[3], &labels[5]), (&vec![own(3), text(".")], &vec![own(5), text(")")]));
    assert_eq!(document.lists[0].levels[7].kind, NumberKind::LowerRoman);
}

#[test]
fn numbers_without_a_definition() {
    // As WordPerfect has them of itself.
    let text = text![
        text![number(0, [0; 8], b"I."), "a", HRT],
        text![number(1, [1, 0, 0, 0, 0, 0, 0, 0], b"A."), "b", HRT],
        text![number(4, [1, 1, 0, 0, 0, 0, 0, 0], b"(1)"), "c", HRT],
        // This is no number of its kind, and stays text.
        text![number(0, [1, 1, 0, 0, 1, 0, 0, 0], b"2."), "d"],
    ];
    let (document, losses) = read(Vec::new(), text);
    assert_eq!(kinds(&losses), [(What::List, How::Replaced, 1)]);
    let item = |label: &str, level, text: &str| (label.to_owned(), Some((0, level, None)), text.to_owned());
    let expected = [
        item("I.", 0, "a"),
        item("A.", 1, "b"),
        item("(1)", 4, "c"),
        (String::new(), None, "2.d".to_owned()),
    ];
    assert_eq!(items(&document), expected);
    assert_eq!(document.lists[0].levels[0].after, LabelEnd::Nothing);
}

#[test]
fn signs_as_the_file_defines_them() {
    // The first level has a character for a sign: its number and its set.
    let mut levels = *b" 1  1  1  1  1  1  1  1 ";
    levels[..3].copy_from_slice(&[0, 0, 4]);
    let sign = fixed(0xc0, &[0, 4]);
    let text = text![
        define(&levels, 0),
        text![tab(1500), number(0x80, [0; 8], &sign), indent(1800, None), "a", HRT],
        text![tab(1500), number(0x80, [1, 0, 0, 0, 0, 0, 0, 0], &sign), indent(1800, None), "b", HRT],
        // The file shows something else than it defines.
        text![number(0x80, [2, 0, 0, 0, 0, 0, 0, 0], b"3"), indent(1800, None), "c"],
    ];
    let (document, losses) = read(Vec::new(), text);
    assert_eq!(kinds(&losses), [(What::List, How::Replaced, 1)]);
    let all = items(&document);
    assert_eq!(all[..2].iter().map(|item| item.1).collect::<Vec<_>>(), [Some((0, 0, None)); 2]);
    assert_eq!(all[2], (String::new(), None, "3^c".to_owned()));
    let edges = |p: &Paragraph| [p.props.left, p.props.first_line];
    assert_eq!(edges(paragraphs(&document)[0]), [Some(wpu(600)), Some(wpu(-300))]);
}

#[test]
fn a_number_in_a_style() {
    let codes = text![on(BOLD), number(0x80, [0; 8], b"I."), indent(1800, None)];
    let text = text![starts(3, b"Head", &codes), "a", ends(&text![off(BOLD), HRT]), "b"];
    let (document, losses) = read(vec![style(3, b"Head", &codes)], text);
    assert!(losses.is_empty(), "{losses:?}");
    let first = paragraphs(&document)[0];
    assert_eq!(items(&document)[0], ("I.^".to_owned(), Some((0, 0, None)), "a".to_owned()));
    assert_eq!(first.typed_label()[0].style, Some(StyleId(0)));
    // The label is as bold as its style says, where the end of the paragraph is not.
    assert_eq!(document.lists[0].levels[0].chars.bold, Some(true));
}
