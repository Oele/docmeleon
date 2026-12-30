//! What is read of files that are made here.

use docmeleon_core::{Error, Length, Limits, Losses, What};
use docmeleon_kindwords::{File, open};
use docmeleon_text::{
    Alignment, Block, Document, FieldKind, InlineKind, LineSpacing, Lines, Paragraph, PictureKind, TabKind,
    Underline,
};

mod made;

use made::{PLAIN, chunk, file, form, page, picture, plain, ruler, text, version};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which nothing may be lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    blocks.iter().map(of).collect()
}

/// The text of paragraphs, with a line for a tab.
fn texts(blocks: &[Block]) -> Vec<String> {
    let one = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        InlineKind::Picture(placed) => format!("[{}]", placed.picture.0),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        _ => "?".into(),
    };
    let text = |paragraph: &Paragraph| paragraph.inlines.iter().map(|inline| one(&inline.kind)).collect();
    paragraphs(blocks).into_iter().map(text).collect()
}

fn body(document: &Document) -> &[Block] {
    &document.sections[0].blocks
}

/// So many columns.
fn columns(count: i64) -> Length {
    Length::points(72).scaled(count, 10)
}

#[test]
fn a_letter() {
    let document = whole(&plain(b"\x9b\x10One\ttwo\n\n\x9b\x10gr\xfcn\n\x9b\x10"));
    assert_eq!(texts(body(&document)), ["One|two", "", "grün"]);
    let page = &document.sections[0].page;
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    let margins = [page.margins.left, page.margins.right, page.margins.top, page.margins.bottom];
    assert_eq!(margins, [36, 72, 36, 36].map(Length::points));
    assert_eq!(document.default_chars.font.as_deref(), Some("Courier"));
    assert!(paragraphs(body(&document)).iter().all(|paragraph| paragraph.props == Default::default()));
    assert_eq!(texts(body(&whole(&plain(b"")))), [""]);
}

#[test]
fn looks_of_letters() {
    let document = whole(&plain(b"a\x9bDb\x9bHc\x9bPd\x9b\x5ce\x9b@f\x9b\x12g\x9b\x11h\x9b\x10i"));
    let [paragraph] = paragraphs(body(&document))[..] else { panic!() };
    let props: Vec<_> = paragraph.inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!(props[1].underline, Some(Underline::Single));
    assert_eq!((props[2].bold, props[2].underline, props[3].italic), (Some(true), None, Some(true)));
    assert_eq!((props[4].bold, props[4].italic), (Some(true), Some(true)));
    assert_eq!((props[0], props[5], props[8]), (&Default::default(), props[0], props[0]));
    // Large and small ones are as wide as the others.
    let sizes = [6, 7].map(|at| (props[at].size.unwrap(), props[at].spacing.unwrap()));
    let tenth = |tenths: i64| Length::points(1).scaled(tenths, 10);
    assert_eq!(sizes, [(Length::points(14), tenth(-12)), (Length::points(8), tenth(24))]);
}

#[test]
fn fonts_with_signs() {
    let letters = b"\x9b\x181XX2x3\x9b\x10 KindWords\x9b\x18t";
    let shown = "┌──┬─┐ KindWords™";
    assert_eq!(texts(body(&whole(&plain(letters)))), [shown]);
    // Older versions have fewer fonts, and the oldest other numbers.
    for symbols in [0x15, 0x86] {
        let letters: Vec<u8> = letters.iter().map(|&b| if b == 0x18 { symbols } else { b }).collect();
        let data = file(&[form(&[page([66, 3, 3]), text(PLAIN, &letters)])]);
        assert_eq!(texts(body(&whole(&data))), [shown]);
    }
    let (document, losses) = read(&plain(b"\x9b\x19abc\x9b\x18~ \x9b\x418"));
    assert_eq!(texts(body(&document)), ["abc\u{fffd} \u{fffd}"]);
    let counts = [What::Font, What::Character, What::CharacterFormat].map(|what| losses.count(what));
    assert_eq!(counts, [1, 2, 1]);
}

#[test]
fn how_paragraphs_stand() {
    let all = [
        page([72, 3, 3]),
        version(),
        text(PLAIN, b"the most of all text\n"),
        text(ruler([1, 25, 55, 25], &[0, 5], 1), b"a\n"),
        text(ruler([3, 8, 75, 5], &[0, 5, 8, 40], 2), b"1)\tb\n"),
        text(ruler([2, 5, 130, 5], &[0, 5], 1), b"c"),
    ];
    let document = whole(&file(&[form(&all)]));
    assert_eq!(texts(body(&document)), ["the most of all text", "a", "1)|b", "c"]);
    let props: Vec<_> = paragraphs(body(&document)).into_iter().map(|paragraph| &paragraph.props).collect();
    assert_eq!((props[1].left, props[1].right), (Some(columns(20)), Some(columns(20))));
    assert_eq!(props[1].alignment, Some(Alignment::Center));
    assert_eq!((props[2].left, props[2].first_line), (Some(columns(3)), Some(columns(-3))));
    assert_eq!(props[2].alignment, Some(Alignment::Justify));
    assert_eq!(props[2].line_spacing, Some(LineSpacing::Multiple(Lines::new(2, 1))));
    let stops: Vec<_> = props[2].tabs.iter().flatten().map(|stop| (stop.position, stop.kind)).collect();
    assert_eq!(stops, [3, 35].map(|stop| (columns(stop), TabKind::Left)));
    assert_eq!((props[3].alignment, props[3].right), (Some(Alignment::Right), Some(columns(-55))));
    // The paper is as wide as the widest text needs it.
    let page = &document.sections[0].page;
    assert_eq!((page.width, page.height), (columns(135), Length::points(864)));
    let odd = [page_of(7), text(ruler([9, 75, 5, 75], &[], 0), b"x")];
    let (document, losses) = read(&file(&[form(&odd)]));
    assert_eq!(document.sections[0].page.height, Length::points(792));
    assert_eq!([What::ParagraphFormat, What::Section].map(|what| losses.count(what)), [3, 1]);
}

fn page_of(lines: u16) -> Vec<u8> {
    page([lines, 3, 3])
}

#[test]
fn headers_and_footers() {
    let forms = [
        form(&[page_of(66), text(PLAIN, b"text\n")]),
        form(&[chunk(b"TCHF", &[]), page([0; 3]), text(ruler([0, 5, 75, 5], &[63], 1), b"One\ttwo\n")]),
        form(&[chunk(b"TCFF", &[]), page([0; 3]), text(ruler([1, 5, 75, 5], &[], 1), b"\nPage \x0c")]),
    ];
    let document = whole(&file(&forms));
    let section = &document.sections[0];
    assert_eq!(section.page.height, Length::points(792));
    assert_eq!(texts(&section.blocks), ["text"]);
    assert_eq!(texts(section.headers.other.as_ref().unwrap()), ["One|two"]);
    assert_eq!(texts(section.footers.other.as_ref().unwrap()), ["", "Page #"]);
}

#[test]
fn pictures_between_the_text() {
    let forms = [
        form(&[page_of(66), text(PLAIN, b"one"), chunk(b"TCPH", &ruler([0xff, 15, 57, 15], &[], 17))]),
        picture(),
        form(&[text(PLAIN, b"two\n")]),
    ];
    let document = whole(&file(&forms));
    assert_eq!(texts(body(&document)), ["one", "[0]", "two"]);
    assert_eq!(paragraphs(body(&document))[1].props.left, Some(columns(10)));
    assert_eq!(document.pictures[0].kind, PictureKind::Ilbm);
    assert_eq!(document.pictures[0].data[..], picture());
}

#[test]
fn broken_and_other_files() {
    let data = plain(b"one\ntwo\nthree\n");
    let (document, losses) = read(&data[..data.len() - 4]);
    assert_eq!(
        (texts(body(&document)), losses.count(What::Damage)),
        (vec!["one".into(), "two".into(), "th".to_owned()], 1)
    );
    let more = file(&[
        form(&[page_of(66), chunk(b"WHAT", b"?"), text(PLAIN, b"a\x01\x9b\x99\x0c")]),
        chunk(b"ELSE", b""),
    ]);
    let (document, losses) = read(&more);
    assert_eq!((texts(body(&document)), losses.count(What::Unknown)), (vec!["a".to_owned()], 5));
    // A form by itself, one of another program, and one whose lengths were changed on the way.
    let mut changed = data.clone();
    changed[28..32].copy_from_slice(b"????");
    for data in [&b""[..], &form(&[page_of(66)]), &file(&[form(&[text(PLAIN, b"x")])]), &changed] {
        assert_eq!(File::parse(data).err(), Some(Error::NotThisFormat));
    }
    let owned = File::parse(&data).unwrap().into_owned();
    assert_eq!(owned.to_bytes(), data);
}
