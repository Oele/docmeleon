//! What a document has of a file of the Series 3, from files made here record by record.

mod records;

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_psion::{Edition, File, is_psion, open};
use docmeleon_text::{
    Alignment, Block, Document, FieldKind, Inline, InlineKind, LineSpacing, NumberKind, Paragraph, Position,
    StyleKind, TabKind, Underline,
};
use records::*;

fn read(records: &[Vec<u8>]) -> (Document, Losses) {
    open(&file(records), &Limits::default()).expect("a file")
}

/// The document of records of which nothing is lost.
fn whole(records: &[Vec<u8>]) -> Document {
    let (document, losses) = read(records);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    fn of(block: &Block) -> &Paragraph {
        match block {
            Block::Paragraph(paragraph) => paragraph,
            Block::Table(_) => panic!("a table"),
        }
    }
    blocks.iter().map(of).collect()
}

/// The text of inlines: `»` is a tab, `/` a new line, and fields have a letter each between `#`.
fn said(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Field(field) => match &field.kind {
            FieldKind::PageNumber => "#p#".into(),
            FieldKind::PageCount => "#n#".into(),
            FieldKind::Date => "#d#".into(),
            FieldKind::Time => "#t#".into(),
            FieldKind::Word(word) => format!("#{word}#"),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| said(&paragraph.inlines)).collect()
}

const fn twips(n: i64) -> Length {
    Length::twips(n)
}

#[test]
fn only_its_own_files() {
    let data = file(&plain(b"text", &[run(5, b"BT", b"NN")]));
    assert!(is_psion(&data));
    let parsed = File::parse(&data).expect("a file");
    assert_eq!((parsed.edition(), parsed.to_bytes()), (Edition::Series3, data));
    assert!(!is_psion(b"PSIONWPDATAFILES"));
}

#[test]
fn one_with_a_password_or_of_another_version() {
    let mut data = file(&plain(b"text", &[run(5, b"BT", b"NN")]));
    data[16..20].copy_from_slice(&[0, 1, 1, 0]);
    assert_eq!(open(&data, &Limits::default()).unwrap_err(), Error::Protected);
    data[16..18].copy_from_slice(&[2, 0]);
    assert_eq!(open(&data, &Limits::default()).unwrap_err(), Error::UnsupportedVersion);
}

#[test]
fn letters_and_signs() {
    let text = b"one\x09two\x0athree\x00\x00a\x07b\x0ec\x0fd \x81\xe1\x9c\x00";
    let len = text.len() as u16;
    let runs = [run(14, b"BT", b"NN"), run(1, b"BT", b"NN"), run(len - 14, b"BT", b"NN")];
    let document = whole(&plain(text, &runs));
    let expected = ["one»two/three", "", "a\u{2011}b\u{ad}c\u{a0}d üß£", ""];
    assert_eq!(texts(&document.sections[0].blocks), expected);
    let (document, losses) = read(&plain(b"a\x1ab", &[run(4, b"BT", b"NN")]));
    assert_eq!(texts(&document.sections[0].blocks), ["ab"]);
    assert_eq!((losses.count(What::Character), losses.iter().count()), (1, 1));
}

#[test]
fn styles_and_emphases() {
    let stand = Stand {
        edges: [720, 100, 360],
        alignment: 3,
        rooms: [240, 60, 120],
        bits: 5,
        level: 2,
        tabs: &[[2880, 1], [720, 0], [4000, 2]],
    };
    let mut records = plain(
        b"one two\x00three",
        &[run(4, b"HB", b"NN"), run(4, b"HB", b"BB"), run(5, b"BT", b"XX"), run(1, b"BT", b"NN")],
    );
    // Its font is that of the usual one, and so is what is said to be left to it.
    records.insert(6, style(b"HB", "Heading B", 0, (0xffff, 2, 480, 1), stand));
    records.insert(8, emphasis(b"XX", "Mixed", 0, (3, 17, 200, 0)));
    let document = whole(&records);
    let names: Vec<_> = document.styles.iter().map(|style| (&style.name[..], style.kind)).collect();
    let (paragraph, letters) = (StyleKind::Paragraph, StyleKind::Character);
    let expected =
        [("Body text", paragraph), ("Heading B", paragraph), ("Mixed", letters), ("Bold", letters)];
    assert_eq!(names, expected);
    let heading = &document.styles[1];
    assert_eq!((heading.chars.font.as_deref(), heading.chars.size), (Some("Times Roman"), Some(twips(480))));
    assert_eq!((heading.chars.bold, heading.chars.underline), (Some(true), Some(Underline::None)));
    let paras = &heading.paras;
    // The file has the first line from the edge of the text.
    assert_eq!(
        (paras.left, paras.right, paras.first_line),
        (Some(twips(720)), Some(twips(100)), Some(twips(-360)))
    );
    assert_eq!((paras.alignment, paras.outline_level), (Some(Alignment::Justify), Some(2)));
    assert_eq!((paras.above, paras.below), (Some(twips(60)), Some(twips(120))));
    assert_eq!(paras.line_spacing, Some(LineSpacing::AtLeast(twips(240))));
    assert_eq!((paras.keep_with_next, paras.keep_together), (Some(true), Some(false)));
    assert_eq!(paras.page_break_before, Some(true));
    let stops: Vec<_> = paras.tabs.iter().flatten().map(|stop| (stop.position, stop.kind)).collect();
    let expected =
        [(twips(720), TabKind::Left), (twips(2880), TabKind::Right), (twips(4000), TabKind::Center)];
    assert_eq!(stops, expected);
    // The ninth level is text.
    assert_eq!(document.styles[0].paras.outline_level, None);

    let mixed = &document.styles[2].chars;
    assert_eq!((mixed.font.as_deref(), mixed.position), (Some("Prestige"), Some(Position::Sub)));
    assert_eq!((mixed.bold, mixed.underline), (Some(false), Some(Underline::Single)));
    assert_eq!(document.known_fonts().get("Prestige").is_fixed, Some(true));
    let bold = &document.styles[3].chars;
    assert_eq!((bold.bold, bold.italic, bold.position, &bold.font), (Some(true), None, None, &None));

    let blocks = paragraphs(&document.sections[0].blocks);
    let used = |at: usize| blocks[at].style.map(|id| id.0);
    assert_eq!((used(0), used(1)), (Some(1), Some(0)));
    let inlines: Vec<_> = blocks[0].inlines.iter().map(|inline| inline.style.map(|id| id.0)).collect();
    assert_eq!(inlines, [None, Some(3)]);
    assert_eq!((blocks[0].mark.bold, blocks[1].mark.bold), (Some(true), None));
}

#[test]
fn a_style_that_is_not_there() {
    let (document, losses) = read(&plain(b"one\x00two", &[run(4, b"QQ", b"NN"), run(4, b"\0\0", b"\0\0")]));
    let blocks = paragraphs(&document.sections[0].blocks);
    assert_eq!([blocks[0].style, blocks[1].style].map(|id| id.map(|id| id.0)), [Some(0); 2]);
    assert_eq!((losses.count(What::Style), losses.iter().count()), (1, 1));
}

#[test]
fn pages_and_what_is_on_all_of_them() {
    let header = [8, 0, 2, 0, 200, 0, 5, 0];
    let footer = [24, 0, 0, 0, 240, 0, 2, 1];
    let mut records = plain(b"text", &[run(5, b"BT", b"NN")]);
    records[1] = pages(A4, 0, [header, footer], [4, 9, 2], 1);
    records[3] = record(4, b"Name\x09%F\x09%d %T\0");
    records[4] = record(5, b"100% %P of %M\0");
    let document = whole(&records);
    let section = &document.sections[0];
    let page = &section.page;
    assert_eq!((page.width, page.height), (twips(11906), twips(16838)));
    let margins = page.margins;
    assert_eq!(
        [margins.left, margins.right, margins.top, margins.bottom],
        [1800, 1800, 1700, 1900].map(twips)
    );
    // Its lower edge is 720 above the text, and the lower one of the footer 700 below it.
    assert_eq!((page.header, page.footer), (twips(1700 - 720 - 200), twips(1900 - 700)));
    assert_eq!((section.first_page, section.page_numbers), (Some(5), NumberKind::LowerRoman));
    assert_eq!(document.default_paras.widow_control, Some(false));
    let header = section.headers.other.as_ref().expect("a header");
    assert_eq!(texts(header), ["Name»#FILENAME#»#d# #t#"]);
    let line = paragraphs(header)[0];
    let stops: Vec<_> = line.props.tabs.iter().flatten().map(|stop| (stop.position, stop.kind)).collect();
    assert_eq!(stops, [(twips(4153), TabKind::Center), (twips(8306), TabKind::Right)]);
    let look = &line.inlines[0].props;
    assert_eq!(
        (look.font.as_deref(), look.bold, look.size),
        (Some("Helvetica"), Some(true), Some(twips(200)))
    );
    // Only the footer is on the first page.
    assert_eq!((section.first_page_differs, &section.headers.first), (true, &None));
    let footer = section.footers.first.as_ref().expect("a footer");
    assert_eq!(texts(footer), ["100% #p# of #n#"]);
    assert_eq!(paragraphs(footer)[0].props.alignment, Some(Alignment::Center));
}

#[test]
fn paper_on_its_side() {
    let mut records = plain(b"text", &[run(5, b"BT", b"NN")]);
    records[1] = pages([11907, 16839, 1134, 1134, 14571, 9639, 720, 720], 1, [BAND; 2], [0; 3], 0);
    let page = whole(&records).sections[0].page;
    assert_eq!((page.width, page.height, page.margins.right), (twips(16839), twips(11907), twips(1134)));
}

#[test]
fn what_is_left_out_is_told() {
    let runs = [run(5, b"BT", b"NN")];
    let mut records = plain(b"text", &runs);
    records.push(record(6682, b"left on the disk"));
    let (document, losses) = read(&records);
    assert_eq!(texts(&document.sections[0].blocks), ["text"]);
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    assert_eq!(lost, [(What::Unknown, How::Dropped)]);
    // Filled up by what sent it over a line, or with a text without runs.
    let mut data = file(&plain(b"text", &runs));
    data.extend([0x1a; 70]);
    assert!(open(&data, &Limits::default()).expect("a file").1.is_empty());
    let bare = whole(&[record(1, &[0; 10]), record(8, b"one\0two")]);
    assert_eq!(texts(&bare.sections[0].blocks), ["one", "two"]);
    // Runs that do not come to the length of the text.
    let (document, losses) = read(&plain(b"text", &[run(2, b"BT", b"BB")]));
    assert_eq!(texts(&document.sections[0].blocks), ["text"]);
    assert_eq!(losses.count(What::Damage), 1);
    // A file that ends too soon.
    let data = file(&plain(b"some text", &runs));
    for len in 41..data.len() {
        let (_, losses) = open(&data[..len], &Limits::default()).expect("a file");
        assert!(losses.count(What::Damage) > 0, "{len}");
    }
}
