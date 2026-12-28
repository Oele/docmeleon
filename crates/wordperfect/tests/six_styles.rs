//! Styles and lists of version 6: what the codes in the text and the packets of a file become.

mod any;
mod six;

use any::check_items;
use docmeleon_core::{How, What};
use docmeleon_text::*;
use docmeleon_wordperfect::six::Packet;
use six::*;

const BOLD: u8 = 12;
const ITALIC: u8 = 8;
const NONE: [&[u16]; 8] = [&[]; 8];

/// A tab, and an indent, that go so far.
fn tab(to: u16) -> Vec<u8> {
    code(0xe0, 0x11, &[], &[], &words(&[to]))
}

fn indent(to: u16) -> Vec<u8> {
    code(0xe0, 0x30, &[], &[], &words(&[to]))
}

/// The style that a document starts with, without codes: those after it are of the text.
fn first() -> Vec<u8> {
    text![group(0xdd, 0x0a, &[0, 0, 0x21]), group(0xdd, 0x0b, &[])]
}

/// Text in a style for characters.
fn dressed(style: u16, codes: &[u8], text: &[u8], end: &[u8]) -> Vec<u8> {
    let packets = &[style][..];
    text![
        code(0xdd, 0, packets, &[0x34, 0x12], &[]),
        codes,
        group(0xdd, 1, &[]),
        text,
        code(0xdd, 2, packets, &[0x34, 0x12], &[]),
        end,
        group(0xdd, 3, &[]),
    ]
}

fn names(document: &Document) -> Vec<(&str, StyleKind)> {
    document.styles.iter().map(|style| (style.name.as_str(), style.kind)).collect()
}

fn ids(document: &Document) -> Vec<Option<u32>> {
    paragraphs(&document.sections[0].blocks).iter().map(|p| p.style.map(|id| id.0)).collect()
}

#[test]
fn text_says_only_what_its_style_does_not() {
    let (center, justify) = (group(0xd3, 5, &[2]), group(0xd3, 5, &[1]));
    let codes = text![center, on(BOLD)];
    // The second heading of WordPerfect's own, that has only a number for a name.
    let packets = vec![style(3, 2, &[0xc5], [&codes, b""])];
    let text = text![
        first(),
        styled(1, &codes, b"", b"One"),
        off(BOLD),
        justify,
        b"Two",
        HRT,
        styled(1, &codes, b"", &text![b"Th", on(ITALIC), b"r", off(BOLD), b"ee"]),
    ];
    let document = read(packets, text);
    let heading = &document.styles[0];
    assert_eq!((names(&document), heading.item), (vec![("Heading 2", StyleKind::Paragraph)], None));
    assert_eq!(heading.chars, CharProps { bold: Some(true), ..CharProps::default() });
    let center =
        ParaProps { alignment: Some(Alignment::Center), outline_level: Some(2), ..ParaProps::default() };
    assert_eq!(heading.paras, center);
    // The hard return at the end of a paragraph is in its style too.
    assert_eq!(ids(&document), [Some(0), None, Some(0), None]);
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!((&all[0].props, &all[0].mark), (&ParaProps::default(), &CharProps::default()));
    assert_eq!(all[0].inlines, [Inline::text("One")]);
    assert_eq!(all[1].props.alignment, Some(Alignment::Justify));
    let own = all[2].inlines.iter().map(|inline| (inline.props.bold, inline.props.italic));
    assert_eq!(own.collect::<Vec<_>>(), [(None, None), (None, Some(true)), (Some(false), Some(true))]);
    assert_eq!(all[2].props, ParaProps::default());
}

#[test]
fn styles_for_characters_are_in_each_other() {
    let bold = on(BOLD);
    let packets = vec![
        style(2, 0, &[b'L'.into(), b'o'.into()], [&bold, b""]),
        // The same name, another packet; and a name that is no text.
        style(2, 0, &[b'l'.into(), b'O'.into()], [&on(ITALIC), b""]),
        style(2, 0, &[0xf9f9], [b"", b""]),
        style(2, 2, &[0x97], [b"", b""]),
    ];
    let inner = dressed(2, &on(ITALIC), b"c", &off(ITALIC));
    let text = text![
        b"a",
        dressed(1, &bold, &text![b"b", inner, b"d"], &off(BOLD)),
        b"e",
        dressed(3, b"", b"f", b""),
        dressed(4, b"", b"g", b""),
        // There is no such one.
        dressed(9, b"", b"h", b""),
    ];
    let (document, losses) = read_file(&file(packets, text));
    assert_eq!(kinds(&losses), [(What::Style, How::Replaced, 1)]);
    let known = names(&document).iter().map(|style| style.0).collect::<Vec<_>>();
    assert_eq!(known, ["Lo", "lO (2)", "Style", "Hyperlink"]);
    let p = paragraphs(&document.sections[0].blocks)[0];
    let said = |inline: &Inline| {
        let InlineKind::Text(text) = &inline.kind else { panic!("{inline:?}") };
        (text.clone(), inline.style.map(|id| id.0), inline.props.bold)
    };
    let said: Vec<_> = p.inlines.iter().map(said).collect();
    let text = |text: &str, style, bold| (text.to_owned(), style, bold);
    // The inner one says nothing of bold letters, so its text does.
    let expected = [
        text("a", None, None),
        text("b", Some(0), None),
        text("c", Some(1), Some(true)),
        text("d", Some(0), None),
        text("e", None, None),
        text("f", Some(2), None),
        text("g", Some(3), None),
        text("h", None, None),
    ];
    assert_eq!(said, expected);
}

#[test]
fn a_style_that_starts_in_a_paragraph() {
    let packets = || vec![style(3, 0, &[b'A'.into()], [b"", b""])];
    // Only a tab is before it.
    let document = read(packets(), text![tab(1800), styled(1, b"", b"", b"one")]);
    assert_eq!(
        (ids(&document), texts(&document.sections[0].blocks)),
        (vec![Some(0), None], vec!["^one".to_owned(), String::new()])
    );
    // It is that of the next paragraph all the same.
    let text = text![b"one\x80", styled(1, b"", b"", &text![b"two", HRT, b"three"])];
    let (document, losses) = read_file(&file(packets(), text));
    assert_eq!(kinds(&losses), [(What::Style, How::Replaced, 1)]);
    assert_eq!(ids(&document), [None, Some(0), None]);
}

#[test]
fn what_no_text_can_take_back_is_not_in_a_style() {
    // A language: text without one cannot say so.
    let codes = text![group(0xd4, 0x1c, b"NL"), on(BOLD), [0xfb, 0, 255, 0, 100, 0xfb]];
    let packets = vec![style(3, 0, &[b'A'.into()], [&codes, b""])];
    let document = read(packets.clone(), text![first(), styled(1, &codes, b"", b"one")]);
    let of_style = document.styles[0].chars.clone();
    assert_eq!((of_style.language.as_deref(), of_style.bold), (Some("nl-NL"), Some(true)));
    let inline = |document: &Document| paragraphs(&document.sections[0].blocks)[0].inlines[0].clone();
    assert_eq!(inline(&document), Inline::text("one"));
    let document = read(packets, text![first(), styled(1, &on(BOLD), b"", b"one")]);
    assert_eq!(
        (document.styles[0].chars.language.as_deref(), document.styles[0].chars.bold),
        (None, Some(true))
    );
    // There is a word for no colour.
    let plain = CharProps { background: Some(docmeleon_core::Color::Auto), ..CharProps::default() };
    assert_eq!(inline(&document).props, plain);
}

fn one_dot() -> [&'static [u16]; 8] {
    const LETTER: &[u16] = &[b'(' as u16, b'a' as u16, b')' as u16];
    const NUMBER: &[u16] = &[b'1' as u16, b'.' as u16];
    [NUMBER, LETTER, NUMBER, &[], &[], &[], &[], &[]]
}

fn text_of(text: &str) -> LabelPart {
    LabelPart::Text(text.to_owned())
}

#[test]
fn numbers_become_items() {
    let packets = || vec![outline(7, [0, 1, 3, 0, 0, 0, 0, 0], one_dot())];
    let item = |level: u8, shown: &str, text: &str| {
        let (before, number_, after) = match level {
            0 => ("", shown, "."),
            _ => ("(", shown, ")"),
        };
        let shown = [(None, before), (Some(level), number_), (None, after)];
        let edge = 1200 + 600 * u16::from(level);
        let before = if level > 0 { indent(edge) } else { Vec::new() };
        text![before, number(7, level, &shown), indent(edge + 600), text, HRT]
    };
    let text = text![
        text![item(0, "1", "one"), item(1, "a", "two"), item(1, "b", "three"), item(0, "2", "four")],
        // The letters begin again, and a number is not the next one.
        text![item(1, "a", "five"), item(0, "7", "six"), item(0, "8", "seven"), "end"],
    ];
    let document = read(packets(), text);
    check_items(&document);
    let blocks = &document.sections[0].blocks;
    let says = |text: &str, level, start| (text.to_owned(), Some((0, level, start)));
    let expected = [
        says("1.^", 0, None),
        says("(a)^", 1, None),
        says("(b)^", 1, None),
        says("2.^", 0, None),
        says("(a)^", 1, None),
        says("7.^", 0, Some(7)),
        says("8.^", 0, None),
        (String::new(), None),
    ];
    assert_eq!(labels(blocks), expected);
    assert_eq!(texts(blocks), ["one", "two", "three", "four", "five", "six", "seven", "end"]);
    let [list] = &document.lists[..] else { panic!("{:?}", document.lists) };
    let level = |i: usize| (list.levels[i].kind, list.levels[i].label.clone(), list.levels[i].after);
    let (number, tab) = (LabelPart::Number, LabelEnd::Tab);
    assert_eq!(level(0), (NumberKind::Decimal, vec![number(0), text_of(".")], tab));
    assert_eq!(level(1), (NumberKind::LowerLetter, vec![text_of("("), number(1), text_of(")")], tab));
    // Of a level without items the packet says what stands before them.
    assert_eq!(level(2), (NumberKind::LowerRoman, vec![number(2), text_of(".")], tab));
    let edges = |props: &ParaProps| [props.left, props.first_line];
    assert_eq!(edges(&list.levels[1].paras), [1200, -600].map(|n| Some(wpu(n))));
    assert_eq!(edges(&paragraphs(blocks)[1].props), [1200, -600].map(|n| Some(wpu(n))));
}

#[test]
fn a_style_and_a_list_together() {
    let packets = vec![
        outline(7, [0; 8], one_dot()),
        style(3, 2, &[0xb4], [b"", &text![number(7, 0, &[(Some(0), "1"), (None, ".")]), indent(1800)]]),
    ];
    let item = |shown: &str, text: &str| {
        let before = text![number(7, 0, &[(Some(0), shown), (None, ".")]), indent(1800)];
        styled(2, b"", &before, text.as_bytes())
    };
    let document = read(packets, text![item("1", "one"), item("2", "two")]);
    check_items(&document);
    let style = &document.styles[0];
    let item = Item { list: ListId(0), level: 0, start: None };
    assert_eq!((style.name.as_str(), style.item), ("Level 1", Some(item)));
    assert_eq!(ids(&document), [Some(0), Some(0), None]);
    assert_eq!(labels(&document.sections[0].blocks)[1], ("2.^".to_owned(), Some((0, 0, None))));
}

#[test]
fn numbers_with_those_around_them() {
    let packets = vec![outline(7, [0, 1, 0, 0, 0, 0, 0, 0], NONE)];
    let two = |first: &str, second: &str| {
        text![number(7, 1, &[(Some(0), first), (None, "."), (Some(1), second)]), b"\x80x", HRT]
    };
    let one = |shown: &str| text![number(7, 0, &[(Some(0), shown)]), b"\x80x", HRT];
    let text = text![
        two("1", "a"),
        one("1"),
        two("1", "a"),
        two("1", "b"),
        one("5"),
        two("5", "a"),
        two("4", "b"),
        two("5", "b")
    ];
    let (document, losses) = read_file(&file(packets, text));
    check_items(&document);
    let items: Vec<_> = labels(&document.sections[0].blocks).into_iter().map(|(text, _)| text).collect();
    assert_eq!(items, ["1.a", "1", "1.a", "1.b", "5", "5.a", "", "5.b", ""]);
    // One is under a number that the list has not come to.
    assert_eq!(kinds(&losses), [(What::List, How::Replaced, 1)]);
    assert_eq!(texts(&document.sections[0].blocks)[6], "4.b x");
}

#[test]
fn signs_become_items() {
    let sign: &[u16] = &[0x0304];
    let packets = vec![
        outline(7, [5; 8], [sign, &[], &[], &[], &[], &[], &[], &[]]),
        style(3, 0, &[0x0600], [b"", b""]),
    ];
    let dot = [0xf0, 3, 4, 0xf0];
    let item = |text: &str| {
        // Tabs before it only say where it starts.
        let sign = text![group(0xd4, 0x32, &[7, 0, 0, 1]), dot, group(0xd4, 0x33, &[])];
        text![tab(1800), sign, indent(2400), text, HRT]
    };
    // A sign that a style puts there says the same without a code for a number.
    let of_style = styled(2, b"", &text![dot, indent(1800)], b"three");
    let document = read(packets, text![item("one"), item("two"), of_style.clone(), of_style]);
    check_items(&document);
    let blocks = &document.sections[0].blocks;
    let sign =
        docmeleon_packing::wordperfect::text_of(4, 3, docmeleon_packing::wordperfect::Version::Six).unwrap();
    let says = |list| (format!("{sign}^"), Some((list, 0, None)));
    assert_eq!(labels(blocks)[..4], [says(0), says(0), says(1), says(1)]);
    assert_eq!(texts(blocks), ["one", "two", "three", "three", ""]);
    let edges = |i: usize| {
        let props = paragraphs(blocks)[i].props.over(&document.default_paras);
        [props.left, props.first_line].map(Option::unwrap)
    };
    assert_eq!([edges(0), edges(2)], [[1200, -600], [600, -600]].map(|edges| edges.map(wpu)));
    assert_eq!(
        document.lists.iter().map(|list| list.levels[0].label.clone()).collect::<Vec<_>>(),
        [[text_of(sign)], [text_of(sign)]]
    );
}

#[test]
fn how_most_labels_look() {
    let packets = || vec![outline(7, [0; 8], NONE)];
    let item = |shown: &str, bold: bool| {
        let number = number(7, 0, &[(Some(0), shown), (None, ".")]);
        let number = if bold { text![on(BOLD), number, off(BOLD)] } else { number };
        text![number, indent(1800), "text", HRT]
    };
    // Bold numbers before plain text: the level says so.
    let document = read(packets(), text![item("1", true), item("2", true)]);
    check_items(&document);
    assert_eq!(document.lists[0].levels[0].chars, CharProps { bold: Some(true), ..CharProps::default() });
    // The one that looks otherwise is text, and the list goes on after it.
    let text = text![item("1", true), item("2", false), item("3", false)];
    let (document, losses) = read_file(&file(packets(), text));
    check_items(&document);
    assert_eq!(kinds(&losses), [(What::List, How::Replaced, 1)]);
    assert!(document.lists[0].levels[0].chars.is_empty());
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["1.^text", "text", "text", ""]);
    assert_eq!(labels(blocks)[1..3], [2, 3].map(|n| (format!("{n}.^"), Some((0, 0, (n == 2).then_some(2))))));
}

#[test]
fn numbers_that_stay_text() {
    let packets = vec![outline(7, [0, 7, 0, 0, 0, 0, 0, 0], NONE)];
    let one = |level: u8| number(7, level, &[(Some(level), "1"), (None, ".")]);
    let all: [(Vec<u8>, &str); 10] = [
        // In the middle of a line, after a tab in one that is centred, after a tab to the middle, and after another number.
        (text![letters("see also "), one(0)], "see also 1."),
        (text![group(0xd3, 5, &[2]), tab(1800), one(0)], "1."),
        (text![group(0xe0, 0x40, &[]), one(0)], "1."),
        (text![one(0), number(7, 0, &[(Some(0), "2")])], ".2"),
        // Of a kind that the document does not have, of an outline that is not there, and of a level that is not.
        (one(1), "1."),
        (number(8, 0, &[(Some(0), "1"), (None, ".")]), "1."),
        (one(9), "1."),
        // Another number than its kind can show, and one of a level in it alone.
        (number(7, 0, &[(Some(0), "ii")]), "ii"),
        (number(7, 0, &[(Some(1), "1")]), "1"),
        // The number of a paragraph without the code for one.
        (text![group(0xda, 0x0c, &[0]), "3", group(0xda, 0x0d, &[])], "3"),
    ];
    for (codes, shown) in all {
        let (document, losses) = read_file(&file(packets.clone(), text![codes, b"\x80x"]));
        check_items(&document);
        assert_eq!(kinds(&losses), [(What::List, How::Replaced, 1)], "{shown}");
        let text = texts(&document.sections[0].blocks).concat();
        assert!(
            text.trim_start_matches('^').ends_with(&format!("{shown} x")) || shown == ".2",
            "{text} {shown}"
        );
    }
}

#[test]
fn each_header_and_note_counts_for_itself() {
    let item = text![number(7, 0, &[(Some(0), "1"), (None, ".")]), indent(1800), b"text"];
    let packets = vec![outline(7, [0; 8], NONE), Packet::of_text(&item)];
    let note = text![code(0xd7, 0, &[2], &[], &[]), b"1", group(0xd7, 1, &[])];
    let header = code(0xd6, 0, &[2], &[3], &[]);
    let document = read(packets, text![header, item, note, note, HRT]);
    check_items(&document);
    let of = |blocks: &[Block]| labels(blocks)[0].1;
    let header = document.sections[0].headers.other.as_deref().unwrap();
    assert_eq!((of(header), of(&document.sections[0].blocks)), (Some((0, 0, None)), Some((0, 0, None))));
    assert_eq!(
        document.notes.iter().map(|note| of(&note.blocks)).collect::<Vec<_>>(),
        [Some((0, 0, None)); 2]
    );
}
