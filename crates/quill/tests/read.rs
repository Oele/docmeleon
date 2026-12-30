//! What a document has of a file, from files made here table by table.

mod tables;

use docmeleon_core::{Error, Length, Limits, Losses, Unit, What};
use docmeleon_quill::{File, is_quill, open};
use docmeleon_text::{
    Alignment, Block, Break, CharProps, Document, FieldKind, Inline, InlineKind, LineSpacing, ParaProps,
    Paragraph, Position, TabKind, Underline,
};
use tables::{Made, SHAPE};

fn read(made: &Made<'_>) -> (Document, Losses) {
    open(&made.bytes(), &Limits::default()).expect("a file")
}

/// The document of a file of which nothing is lost.
fn whole(made: &Made<'_>) -> Document {
    let (document, losses) = read(made);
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

/// The text of inlines: `»` is a tab, `^` a new page, and numbers of pages are between `#`.
fn said(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::Break(Break::Page) => "^".into(),
        InlineKind::Field(field) => match &field.kind {
            FieldKind::PageNumber => "#1#".into(),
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

fn columns(count: i64) -> Length {
    Length::new(count, Unit::per_inch(10))
}

fn lines(count: i64) -> Length {
    Length::points(12 * count)
}

#[test]
fn only_its_own_files() {
    let data = Made::with(&[b"text"]).bytes();
    assert!(is_quill(&data));
    let file = File::parse(&data).expect("a file");
    assert_eq!((file.to_bytes(), file.is_ql()), (data.clone(), true));
    let dos = Made { is_ql: false, ..Made::with(&[b"text"]) }.bytes();
    assert!(!File::parse(&dos).expect("a file").is_ql());
    // A database of the same maker has another name there.
    for other in [&b""[..], b"\0\x14vrm1dbf0", b"\0\x15vrm1qdf0", b"vrm1qdf0"] {
        assert!(!is_quill(other));
        assert_eq!(open(other, &Limits::default()).unwrap_err(), Error::NotThisFormat);
    }
}

#[test]
fn letters_of_both_computers() {
    let line = &b"`5 \x80\x84\x87\x9c \xbc\xbd\xbe\xbf \x7f a\x1eb"[..];
    let document = whole(&Made::with(&[line, b"", b"last"]));
    assert_eq!(texts(&document.sections[0].blocks), ["£5 äöüß ←→↑↓ © a\u{ad}b", "", "last"]);
    let dos = Made { is_ql: false, ..Made::with(&[b"`5 \x84\x94\x81\xe1"]) };
    assert_eq!(texts(&whole(&dos).sections[0].blocks), ["`5 äöüß"]);
    // What is no letter on either.
    let (document, losses) = read(&Made::with(&[b"a\x13b\xc0"]));
    assert_eq!(texts(&document.sections[0].blocks), ["ab"]);
    assert_eq!(losses.count(What::Character), 2);
}

#[test]
fn looks_go_on_and_off() {
    let line = b"a\x0fb\x10c\x0f\x10d\x11e\x11\x12f\x12\x0fg";
    let document = whole(&Made::with(&[line, b"plain"]));
    let blocks = paragraphs(&document.sections[0].blocks);
    let props: Vec<_> = blocks[0].inlines.iter().map(|inline| inline.props.clone()).collect();
    let bold = CharProps { bold: Some(true), ..CharProps::default() };
    let on = |position| CharProps { position: Some(position), ..CharProps::default() };
    let expected = [
        CharProps::default(),
        bold.clone(),
        CharProps { underline: Some(Underline::Single), ..bold.clone() },
        CharProps::default(),
        on(Position::Sub),
        on(Position::Super),
        bold,
    ];
    assert_eq!((said(&blocks[0].inlines), props), ("abcdefg".into(), expected.to_vec()));
    // All of them end with the paragraph.
    assert!(blocks[1].inlines[0].props.is_empty());
}

#[test]
fn how_paragraphs_stand() {
    let mut made = Made::with(&[b"one\x09two", b"three\x09", b"four", b"five", b"six"]);
    made.shapes = vec![SHAPE, SHAPE, SHAPE, [20, 15, 60, 0, 2], [9, 9, 79, 1, 1], SHAPE, SHAPE];
    made.tabs = vec![(1, vec![[9, 0], [19, 0], [29, 1]]), (2, vec![[39, 2], [49, 3]])];
    let document = whole(&made);
    let paras = &document.default_paras;
    // The most of them stand so, and the pages have their margins there.
    assert_eq!((paras.alignment, paras.left), (Some(Alignment::Justify), Some(Length::ZERO)));
    assert_eq!((paras.right, paras.first_line), (Some(Length::ZERO), Some(columns(5))));
    assert_eq!(paras.line_spacing, Some(LineSpacing::Exactly(lines(1))));
    let stops = |tabs: &Option<Vec<docmeleon_text::TabStop>>| -> Vec<_> {
        tabs.iter().flatten().map(|stop| (stop.position, stop.kind)).collect()
    };
    let blocks = paragraphs(&document.sections[0].blocks);
    // Only what has a tab says where it goes.
    let first = &blocks[0].props;
    assert_eq!(stops(&first.tabs), [(columns(10), TabKind::Left), (columns(20), TabKind::Center)]);
    assert_eq!(*first, ParaProps { tabs: first.tabs.clone(), ..ParaProps::default() });
    let other = &blocks[1].props;
    assert_eq!(
        (other.left, other.right, other.first_line),
        (Some(columns(11)), Some(columns(9)), Some(columns(-5)))
    );
    assert_eq!(other.alignment, Some(Alignment::Left));
    assert_eq!(stops(&other.tabs), [(columns(30), TabKind::Right), (columns(40), TabKind::Decimal)]);
    let centered = &blocks[2].props;
    // One that goes on into the margin.
    assert_eq!((centered.alignment, centered.right), (Some(Alignment::Center), Some(columns(-10))));
}

/// Where the most of the text is indented there are tab stops before its edge, and a header does not begin there.
#[test]
fn tabs_before_the_edge_of_the_most() {
    let mut made = Made::with(&[b"\x09\x09one", b"\x09\x09two", b"three"]);
    made.shapes = vec![SHAPE, SHAPE, [29, 9, 69, 0, 1], [29, 9, 69, 0, 1], [9, 9, 69, 0, 1]];
    made.tabs = vec![(1, vec![[9, 0], [19, 0], [29, 0]])];
    (made.bands, made.places) = ([&b"header"[..], b"footer"], [[1, 0, 0], [3, 0, 0]]);
    let document = whole(&made);
    let paras = &document.default_paras;
    assert_eq!((paras.left, paras.first_line), (Some(columns(20)), Some(columns(-20))));
    let first = &paragraphs(&document.sections[0].blocks)[0].props;
    let stops: Vec<_> = first.tabs.iter().flatten().map(|stop| stop.position).collect();
    assert_eq!(stops, [columns(10), columns(20)]);
    let section = &document.sections[0];
    assert_eq!(section.page.margins.left, columns(9));
    let header = &paragraphs(section.headers.other.as_ref().expect("a header"))[0].props;
    assert_eq!((header.left, header.first_line), (Some(Length::ZERO), Some(Length::ZERO)));

    // One that is longer than the lines of the text stays one line: the text has 61 columns.
    let long = [b'x'; 67];
    made.bands = [&long; 2];
    let mut edges = |place: u8| {
        made.places[0][0] = place;
        let document = whole(&made);
        let header =
            document.sections[0].headers.other.as_ref().map(|header| paragraphs(header)[0].props.clone());
        let props = header.expect("a header");
        (props.left, props.right)
    };
    let sides = [1, 2, 3].map(&mut edges);
    // What is as in the most of the text is not said again.
    let both = |left, right| (Some(columns(left)), Some(columns(right)));
    assert_eq!(sides, [both(0, -6), both(-3, -3), (Some(columns(-6)), None)]);
}

#[test]
fn new_pages() {
    let document =
        whole(&Made::with(&[b"one", b"\x0c", b"two", b"three \x0c ", b"four\x0cfive", b"\x0f\x0c"]));
    let blocks = paragraphs(&document.sections[0].blocks);
    let found: Vec<_> =
        blocks.iter().map(|p| (said(&p.inlines), p.props.page_break_before.is_some())).collect();
    let expected = [("one", false), ("two", true), ("three ", false), ("four^five", true), ("", true)];
    assert_eq!(found, expected.map(|(text, starts)| (text.to_owned(), starts)));
}

#[test]
fn pages_with_a_header_and_a_footer() {
    let mut made = Made::with(&[b"text"]);
    made.bands = [&b"Title\x09NNN of 9"[..], b"- rrr or aaa -"];
    // The margins, the gap, the length, the first page, and the header and the footer: where, how far and whether bold.
    (made.lines, made.places) = ([4, 3, 1, 66, 7], [[1, 2, 0], [2, 1, 1]]);
    let document = whole(&made);
    let section = &document.sections[0];
    assert_eq!(section.first_page, Some(7));
    assert_eq!(document.default_paras.line_spacing, Some(LineSpacing::Exactly(lines(2))));
    // On the sheet: four empty lines, the header, two more, and then the text.
    let page = &section.page;
    assert_eq!((page.header, page.margins.top), (lines(4), lines(7)));
    let a4 = page.height - lines(66);
    assert_eq!((page.footer, page.margins.bottom), (a4 + lines(3), a4 + lines(5) - Length::points(6)));
    assert_eq!(page.margins.left, columns(9));
    let header = section.headers.other.as_ref().expect("a header");
    assert_eq!(texts(header), ["Title»#1# of 9"]);
    let line = paragraphs(header)[0];
    assert_eq!((line.props.alignment, line.props.first_line), (Some(Alignment::Left), Some(Length::ZERO)));
    assert_eq!(line.props.line_spacing, Some(LineSpacing::Exactly(lines(1))));
    let footer = section.footers.other.as_ref().expect("a footer");
    assert_eq!(texts(footer), ["- #PAGE \\* ROMAN# or #PAGE \\* ALPHABETIC# -"]);
    let line = paragraphs(footer)[0];
    assert_eq!(line.props.alignment, Some(Alignment::Center));
    assert!(line.inlines.iter().all(|inline| inline.props.bold == Some(true)));

    // The text of one that is not shown stays in the file.
    made.places = [[0, 2, 0], [3, 1, 0]];
    let document = whole(&made);
    let section = &document.sections[0];
    assert_eq!((&section.headers.other, section.page.margins.top), (&None, lines(4)));
    let footer = paragraphs(section.footers.other.as_ref().expect("a footer"))[0];
    assert_eq!(footer.props.alignment, Some(Alignment::Right));
    // The same from the other computer, which has it in another order.
    made.is_ql = false;
    assert_eq!(whole(&made).sections[0].page, section.page);
}

#[test]
fn a_file_that_ends_too_soon() {
    let made = Made::with(&[b"one", b"two", b"three"]);
    let data = made.bytes();
    let end = 20 + b"\0\0one\0two\0three\0".len();
    for len in 10..data.len() - 2 {
        let (document, losses) = open(&data[..len], &Limits::default()).expect("a file");
        assert!(losses.count(What::Damage) > 0, "{len}");
        if len >= end {
            assert_eq!(texts(&document.sections[0].blocks), ["one", "two", "three"], "{len}");
        }
    }
}
