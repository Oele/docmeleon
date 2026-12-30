//! What is read of files that are made here.

use docmeleon_core::{Color, Error, Length, Limits, Losses, Rgb, What};
use docmeleon_pocketword::{File, Part, is_pocket_word, open};
use docmeleon_text::{Alignment, Block, Document, InlineKind, Page, Paragraph, Underline};

mod made;

use made::{END, LETTER, START, block, file, kept, on, paragraph, plain};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which nothing may be lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// What is lost of a file, and how often.
fn lost(data: &[u8]) -> Vec<(What, u64)> {
    read(data).1.iter().map(|loss| (loss.what, u64::from(loss.count))).collect()
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    document.sections[0].blocks.iter().map(of).collect()
}

/// The text of paragraphs, with a line for a tab.
fn texts(document: &Document) -> Vec<String> {
    let one = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        _ => "?".into(),
    };
    let text = |paragraph: &Paragraph| paragraph.inlines.iter().map(|inline| one(&inline.kind)).collect();
    paragraphs(document).into_iter().map(text).collect()
}

fn twips(page: &Page) -> [i64; 6] {
    let margins = &page.margins;
    [page.width, page.height, margins.left, margins.right, margins.top, margins.bottom]
        .map(|length| length.smallest() / Length::twips(1).smallest())
}

#[test]
fn a_letter() {
    let document = whole(&file(&[plain(b"Dear Ann,"), plain(b""), plain(b"one\xc4\x04two")]));
    assert_eq!(texts(&document), ["Dear Ann,", "", "one|two"]);
    assert_eq!(twips(&document.sections[0].page), LETTER.map(i64::from));
    assert_eq!(document.default_chars.language.as_deref(), Some("nl-NL"));
    let first = paragraphs(&document)[0];
    assert_eq!(first.inlines[0].props.font.as_deref(), Some("Tahoma"));
    assert_eq!((first.inlines[0].props.size, &first.props), (Some(Length::points(10)), &Default::default()));
    // Without any paragraph there is still a document.
    assert_eq!(texts(&whole(&file(&[]))), [""]);
}

#[test]
fn letters() {
    // First the way for all letters, then that for those of Windows: "е", "…", "ο", "©", "–".
    let text = b"\xb5\x10\xa6\x80\xbf\x0e\xc1\xa9\xc1\x96";
    assert_eq!(texts(&whole(&file(&[plain(text)]))), ["е…ο©–"]);
    // No letters are at these places.
    assert_eq!(lost(&file(&[plain(b"a\x81\x02b\xc1\x81c")])), [(What::Character, 2)]);
}

#[test]
fn looks_of_letters() {
    let text =
        b"a\xe8\x07\0b\xe8\x04\0\xe9\x01c\xe9\x00\xea\x01\xe7\x06\0d\xea\0\xe7\0\0\xe5\x02\0\xe6\x0e\0e";
    let document = whole(&file(&[plain(text), plain(b"f")]));
    let [first, second] = paragraphs(&document)[..] else { panic!() };
    let props: Vec<_> = first.inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!((props[0].bold, props[1].bold, props[2].bold), (None, Some(true), None));
    assert_eq!((props[1].italic, props[2].italic, props[3].italic), (None, Some(true), None));
    assert_eq!((props[3].underline, props[4].underline), (Some(Underline::Single), None));
    assert_eq!((props[3].color, props[4].color), (Some(Color::Rgb(Rgb::from_bytes([0, 0, 255]))), None));
    assert_eq!(
        (props[4].font.as_deref(), props[4].size),
        (Some("Times New Roman"), Some(Length::points(14)))
    );
    assert_eq!((props[4], &second.inlines[0].props), (&first.mark, props[0]));
    // A colour of which it is not known which one it is, a font without a name, and letters of another weight.
    let told = lost(&file(&[plain(b"\xe7\x04\0a\xe5\x03\0b\xe8\x05\0c")]));
    assert_eq!(told, [(What::CharacterFormat, 1), (What::CharacterFormat, 1), (What::Font, 1)]);
}

#[test]
fn how_paragraphs_stand() {
    let text = |rest: &[u8]| [START, rest, END].concat();
    let from_word = |is_old| {
        let codes =
            [kept(0x374, Some(0), is_old), kept(0x372, Some(220), is_old), kept(0x2cd, Some(720), is_old)];
        paragraph(39, (-108, 150, false, 0), &text(&[codes.concat(), b"1.\xc4\x04a".to_vec()].concat()))
    };
    let aligned = [1, 2, 3].map(|n| paragraph(42, (0, 216, false, n), &text(b"b")));
    let document = whole(&file(&[vec![from_word(false), from_word(true)], aligned.to_vec()].concat()));
    let all = paragraphs(&document);
    let half = Length::points(36);
    assert_eq!((all[0].props.left, all[0].props.first_line), (Some(half), Some(Length::points(-18))));
    let tabs = all[0].props.tabs.as_ref().unwrap();
    assert_eq!((tabs.len(), tabs[0].position, &all[1].props), (1, half, &all[0].props));
    let alignments: Vec<_> = all[2..].iter().map(|paragraph| paragraph.props.alignment.unwrap()).collect();
    assert_eq!(alignments, [Alignment::Right, Alignment::Center, Alignment::Justify]);
    assert_eq!((all[2].props.left, all[2].props.first_line), (Some(half), None));
    assert_eq!(lost(&file(&[paragraph(35, (0, 0, false, 4), &text(b"b"))])), [(What::ParagraphFormat, 1)]);
}

#[test]
fn bullets() {
    let text = [START, b"a", END].concat();
    let document = whole(&file(&[
        paragraph(35, (0, 0, true, 0), &text),
        paragraph(37, (-108, 216, true, 0), &text),
        plain(b"c"),
    ]));
    let [first, second, third] = paragraphs(&document)[..] else { panic!() };
    assert_eq!((document.lists.len(), third.label.is_none()), (1, true));
    assert_eq!(first.label, second.label);
    let label = first.label.as_ref().unwrap();
    assert_eq!((&label.inlines[0].kind, label.inlines.len()), (&InlineKind::Text("•".into()), 2));
    // One that says nothing of its indent gets that of the bullet.
    assert_eq!(
        (first.props.left, first.props.first_line),
        (Some(Length::points(18)), Some(Length::points(-18)))
    );
    assert_eq!(
        (second.props.left, second.props.first_line),
        (Some(Length::points(36)), Some(Length::points(-18)))
    );
}

#[test]
fn what_came_from_word() {
    let sizes =
        [(0xfe1, 11_906), (0xfe0, 16_838), (0xfd3, 1152), (0xfd4, 1100), (0xfd5, 1417), (0xfd6, 1134)];
    let more = [(0xfd7, 0), (0xfda, 720), (0xfdb, 600), (0xfd8, 125), (0xbef, 0)];
    let codes: Vec<u8> =
        sizes.iter().chain(&more).flat_map(|&(what, value)| kept(what, Some(value), false)).collect();
    // The paper itself is as wide as the screen.
    let screen = [3405, 15_840, 1440, 1440, 1440, 1440];
    let document = whole(&on(screen, &[plain(&[&codes, &b"a"[..]].concat())]));
    let page = &document.sections[0].page;
    assert_eq!(twips(page), [11_906, 16_838, 1152, 1100, 1417, 1134]);
    assert_eq!((page.header, page.footer), (Length::twips(720), Length::twips(600)));
    assert_eq!(twips(&whole(&on(screen, &[])).sections[0].page), LETTER.map(i64::from));
    // Two of which it is not known what they are, and paper that is none.
    let odd = [kept(0xc16, None, true), kept(0xc03, Some(20), true), kept(0xfe1, Some(70), true)].concat();
    let (document, losses) = read(&file(&[plain(&odd)]));
    let told: Vec<_> = losses.iter().map(|loss| (loss.what, loss.count)).collect();
    assert_eq!(told, [(What::Section, 1), (What::Own, 2)]);
    assert_eq!(document.sections[0].page, Page::default());
    assert_eq!(lost(&on([0, u32::MAX, 0, 0, 0, 0], &[])), [(What::Section, 1)]);
}

#[test]
fn what_is_drawn() {
    let drawing = block(0x54, 49, &[1; 40]);
    let (document, losses) = read(&file(&[plain(b"\xc5\x31\0a"), drawing]));
    assert_eq!((texts(&document), losses.iter().count()), (vec!["a".into()], 1));
    assert_eq!(losses.iter().next().unwrap().what, What::Object);
}

#[test]
fn damage() {
    let good = file(&[plain(b"one"), plain(b"two")]);
    let end = |rest: usize| read(&good[..good.len() - rest]);
    // Behind the last block nothing matters.
    assert!(end(8).1.is_empty());
    let (document, losses) = end(90);
    assert_eq!((texts(&document), losses.iter().next().unwrap().what), (vec!["one".into()], What::Damage));
    assert_eq!(lost(&file(&[block(0x77, 60, b"what")])), [(What::Unknown, 1)]);
    assert_eq!(
        lost(&file(&[paragraph(35, (0, 0, false, 0), b"\x01no end")])),
        [(What::Damage, 1), (What::Unknown, 1)]
    );
    let parsed = File::parse(&good).unwrap();
    assert_eq!(parsed.to_bytes(), good);
    assert_eq!(parsed.clone().into_owned(), parsed);
    assert!(matches!(parsed.parts().next(), Some((14, Some(Part::Fonts(fonts)))) if fonts.len() == 3));
    assert!(!is_pocket_word(b"{\\pwd2\\ansi a\\par}") && is_pocket_word(&good));
    assert_eq!(File::parse(b"{\\rtf1 a}").unwrap_err(), Error::NotThisFormat);
}
