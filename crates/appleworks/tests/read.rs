//! What a document has of a file, from files made here record by record.

mod made;

use docmeleon_appleworks::{File, is_appleworks, open};
use docmeleon_core::{Error, How, Length, Limit, Limits, Losses, What};
use docmeleon_text::{
    Alignment, Block, Bookmark, Document, FieldKind, Inline, InlineKind, LineSpacing, Paragraph, Position,
    Section, TabKind, TabStop, Underline,
};
use made::Part::{Open, Option, Return, Ruler};
use made::{Part, file_with, line, option, tabs};

const JUSTIFY: u8 = 0xdf;
const UNJUSTIFY: u8 = 0xe0;
const CENTER: u8 = 0xe1;
const NEW_PAGE: u8 = 0xe9;
const HEADER: u8 = 0xec;
const FOOTER: u8 = 0xed;

fn read(parts: &[Part]) -> (Document, Losses) {
    open(&file_with(&tabs(b'|'), false, 10, parts), &Limits::default()).expect("a file of AppleWorks")
}

fn read_new(parts: &[Part]) -> (Document, Losses) {
    open(&file_with(&tabs(b'<'), true, 10, parts), &Limits::default()).expect("a file of AppleWorks 3")
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let mut all = Vec::new();
    for block in blocks {
        let Block::Paragraph(paragraph) = block else { panic!("a table") };
        all.push(paragraph);
    }
    all
}

/// The text of inlines: `»` is a tab, `#` the number of the page, `%` the date or the time.
fn text(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        InlineKind::Field(field) if matches!(field.kind, FieldKind::Date | FieldKind::Time) => "%".into(),
        InlineKind::Bookmark(_) => String::new(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| text(&paragraph.inlines)).collect()
}

fn band(blocks: &std::option::Option<Vec<Block>>) -> Vec<String> {
    blocks.as_deref().map(texts).unwrap_or_default()
}

fn tenths(count: i64) -> Length {
    Length::points(72).scaled(count, 10)
}

#[test]
fn lines_become_paragraphs() {
    let (document, losses) = read(&[
        line(b"Title"),
        Return,
        Open(b"A paragraph of ".to_vec()),
        Option(0xf6, 2),
        Open(b"three lines ".to_vec()),
        line(b"with a page break in it."),
        // The last line is full, so its end is on a line of its own.
        Open(b"Another".to_vec()),
        Return,
        Open(b"and one without an end".to_vec()),
    ]);
    assert!(losses.is_empty());
    let [section] = &document.sections[..] else { panic!("more sections") };
    assert_eq!(
        texts(&section.blocks),
        [
            "Title",
            "",
            "A paragraph of three lines with a page break in it.",
            "Another",
            "and one without an end"
        ]
    );
    assert_eq!(document.default_chars.font.as_deref(), Some("Courier"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(document.default_paras.line_spacing, Some(LineSpacing::Exactly(Length::points(12))));
    assert!(paragraphs(&section.blocks).iter().all(|paragraph| paragraph.props.is_empty()));
    // The usual page: text of 6 by 9 inches, in the middle.
    let page = &section.page;
    assert_eq!((page.width, page.height), (tenths(85), tenths(110)));
    let margins = page.margins;
    assert_eq!((margins.left, margins.right), (tenths(25).scaled(1, 2), tenths(25).scaled(1, 2)));
    assert_eq!((margins.top, margins.bottom), (tenths(10), tenths(10)));
    // Nothing at all.
    assert_eq!(texts(&read(&[]).0.sections[0].blocks), [""]);
}

#[test]
fn looks_end_with_their_paragraph_or_line() {
    let (document, losses) = read(&[
        line(b"\x01bold\x02 plain \x07line\x08"),
        Open(b"\x01bold and x\x032 ".to_vec()),
        line(b"on, \x05low\x06"),
        line(b"plain"),
    ]);
    assert!(losses.is_empty());
    let all = paragraphs(&document.sections[0].blocks);
    let looks = |at: usize| {
        let of = |inline: &Inline| {
            let props = &inline.props;
            let look = (props.bold == Some(true), props.underline, props.position);
            (text(std::slice::from_ref(inline)), look)
        };
        all[at].inlines.iter().map(of).collect::<Vec<_>>()
    };
    let bold = (true, None, None);
    assert_eq!(
        looks(0),
        [
            ("bold".into(), bold),
            (" plain ".into(), (false, None, None)),
            ("line".into(), (false, Some(Underline::Single), None))
        ]
    );
    assert_eq!(
        looks(1),
        [
            ("bold and x".into(), bold),
            ("2 ".into(), (true, None, Some(Position::Super))),
            ("on, ".into(), bold),
            ("low".into(), (true, None, Some(Position::Sub)))
        ]
    );
    assert_eq!(looks(2), [("plain".into(), (false, None, None))]);
}

#[test]
fn signs_and_fields() {
    let (document, losses) = read(&[
        line(b"Page\x0b\x09 of \x0e, \x0f"),
        line(b"\xd3\xd5 \xc7\xc1"),
        line(b"Dear \x0c<NAME>,"),
        line(b"\x0a\x10\x7f"),
        line(b"\x81\xb1\xe1"),
    ]);
    assert_eq!(
        texts(&document.sections[0].blocks),
        ["Page\u{a0}# of %, %", "\u{2500}\u{2192} \u{1fb81}\u{f8ff}", "Dear <NAME>,", "", "A1a"]
    );
    assert_eq!((losses.count(What::Field), losses.count(What::Character)), (2, 1));
    assert_eq!(losses.count(What::CharacterFormat), 4);
}

#[test]
fn letters_of_the_french_program() {
    let text = b"d{j}, [un] #2: @ \\a, o|";
    let of = |kind| {
        let data = file_with(&tabs(kind), false, 10, &[line(text)]);
        texts(&open(&data, &Limits::default()).unwrap().0.sections[0].blocks)
    };
    assert_eq!(of(b'!'), ["d\u{e9}j\u{e8}, [un] #2: \u{e0} \u{e7}a, o\u{f9}"]);
    assert_eq!(of(b'|'), [String::from_utf8_lossy(text)]);
}

#[test]
fn margins_indents_and_alignment() {
    let (document, losses) = read(&[
        line(b"The first of five"),
        line(b"with the usual margins"),
        line(b"and"),
        Return,
        line(b"these two"),
        Option(0xd9, 20),
        Option(0xda, 5),
        Option(0xde, 4),
        option(JUSTIFY),
        line(b"* hangs"),
        option(CENTER),
        line(b"centred"),
        option(0xd7),
        line(b"right"),
        Option(0xde, 0),
        option(UNJUSTIFY),
        line(b"left"),
    ]);
    assert!(losses.is_empty());
    let all = paragraphs(&document.sections[0].blocks);
    let of = |at: usize| {
        let props = &all[at].props;
        (props.left, props.first_line, props.right, props.alignment)
    };
    assert_eq!(of(0), (None, None, None, None));
    let right = Some(tenths(-5));
    assert_eq!(of(5), (Some(tenths(14)), Some(tenths(-4)), right, Some(Alignment::Justify)));
    assert_eq!(of(6), (Some(tenths(10)), None, right, Some(Alignment::Center)));
    assert_eq!(of(7), (Some(tenths(10)), None, right, Some(Alignment::Right)));
    assert_eq!(of(8), (Some(tenths(10)), None, right, None));
}

#[test]
fn letters_and_lines_of_other_sizes() {
    let (document, losses) = read(&[
        line(b"Ten to an inch"),
        line(b"is what most have"),
        Option(0xdb, 12),
        option(0xe7),
        line(b"twelve, with double spacing"),
        Option(0xdb, 5),
        Option(0xe5, 8),
        option(0xe8),
        line(b"five"),
        Return,
        Option(0xdb, 10),
        Option(0xe5, 6),
        option(0xe6),
        Option(0xee, 3),
        line(b"ten again, three lines further"),
        option(0xdd),
    ]);
    let all = paragraphs(&document.sections[0].blocks);
    let of = |at: usize| (all[at].inlines[0].props.size, all[at].inlines[0].props.spacing);
    let exactly = |points: i64| Some(LineSpacing::Exactly(Length::points(points)));
    assert_eq!(of(0), (None, None));
    assert_eq!((of(2), all[2].props.line_spacing), ((Some(Length::points(10)), None), exactly(24)));
    assert_eq!((of(3), all[3].props.line_spacing), ((None, Some(Length::twips(144))), exactly(27)));
    assert_eq!(all[4].mark.spacing, Some(Length::twips(144)));
    assert_eq!((of(5), all[5].props.line_spacing), ((None, None), None));
    assert_eq!(all[5].props.above, Some(Length::points(36)));
    let all: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    assert_eq!(all, [(What::Font, How::Approximated)]);
}

#[test]
fn tabs_of_version_3() {
    let mut ruler = vec![b'='; 79];
    (ruler[8], ruler[20], ruler[30], ruler[40]) = (b'<', b'^', b'>', b'.');
    let (document, losses) = read_new(&[
        line(b"\x16\x17\x17\x17\x17one\x16\x17two"),
        Ruler(ruler),
        line(b"\x16\x17\x17a\x16b\x16c\x16d"),
        Option(0xd9, 15),
        line(b"\x16a"),
        line(b"none"),
    ]);
    assert!(losses.is_empty());
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(text(&all[0].inlines), "»one»two");
    let stops = |at: usize| all[at].props.tabs.clone().unwrap_or_default();
    let stop = |place: i64, kind| TabStop { position: tenths(place), kind, ..TabStop::default() };
    assert_eq!(stops(0).len(), 15);
    assert_eq!(stops(0)[1], stop(10, TabKind::Left));
    let four = |further: i64| {
        [(8, TabKind::Left), (20, TabKind::Center), (31, TabKind::Right), (40, TabKind::Decimal)]
            .map(|(place, kind)| stop(place + further, kind))
    };
    assert_eq!(stops(1), four(0));
    // The places are those of the screen, whatever the margin is.
    assert_eq!(stops(2), four(0));
    assert_eq!(all[3].props.tabs, None);
}

#[test]
fn pages() {
    let (document, losses) = read(&[
        Option(0xe3, 5),
        Option(0xe4, 10),
        Option(0xd8, 90),
        Option(0xef, 7),
        option(NEW_PAGE),
        line(b"one"),
        option(NEW_PAGE),
        line(b"two"),
        option(NEW_PAGE),
        option(NEW_PAGE),
        line(b"four"),
        option(NEW_PAGE),
        Option(0xe2, 60),
        Option(0xf3, 4),
        line(b"five"),
        option(NEW_PAGE),
    ]);
    assert!(losses.is_empty());
    let [first, second] = &document.sections[..] else { panic!("not two sections") };
    assert_eq!(
        (texts(&first.blocks), first.first_page),
        (vec!["one", "two", "", "four"].into_iter().map(String::from).collect(), Some(7))
    );
    let breaks: Vec<_> =
        paragraphs(&first.blocks).iter().map(|paragraph| paragraph.props.page_break_before).collect();
    assert_eq!(breaks, [None, Some(true), Some(true), Some(true)]);
    let page = &first.page;
    assert_eq!((page.width, page.height), (tenths(90), tenths(110)));
    assert_eq!(
        (page.margins.top, page.margins.bottom, page.margins.left),
        (tenths(5), tenths(10), tenths(10))
    );
    assert_eq!((texts(&second.blocks), second.first_page), (vec!["five".to_string()], Some(260)));
    assert_eq!(second.page.height, tenths(60));
}

#[test]
fn a_header_and_a_footer_of_one_line() {
    let (document, losses) = read(&[
        option(HEADER),
        option(CENTER),
        line(b"Report - \x09"),
        option(UNJUSTIFY),
        line(b"Text"),
        option(FOOTER),
        line(b"Foot"),
        line(b"more"),
        option(NEW_PAGE),
        // Without text it ends the one before it.
        option(HEADER),
        Return,
        line(b"without"),
    ]);
    assert!(losses.is_empty());
    let [first, second] = &document.sections[..] else { panic!("not two sections") };
    let said = |section: &Section| (band(&section.headers.other), band(&section.footers.other));
    assert_eq!(said(first), (vec!["Report - #".into()], vec!["Foot".into()]));
    assert_eq!(texts(&first.blocks), ["Text", "more"]);
    assert!(!first.first_page_differs);
    // The line of the header and two more are above the text.
    assert_eq!((first.page.header, first.page.margins.top), (tenths(10), tenths(15)));
    assert_eq!((first.page.footer, first.page.margins.bottom), (tenths(10), tenths(15)));
    assert_eq!(said(second), (vec![], vec!["Foot".into()]));
    assert_eq!(second.page.margins.top, tenths(10));
    let header = first.headers.other.as_deref().map(paragraphs).unwrap();
    assert_eq!(header[0].props.alignment, Some(Alignment::Center));
}

#[test]
fn a_header_from_the_second_page_on() {
    let (document, losses) = read_new(&[
        option(FOOTER),
        line(b"Foot"),
        option(0xd6),
        line(b"Title"),
        option(HEADER),
        line(b"One"),
        Return,
        line(b"three"),
        option(0xd5),
        line(b"Text"),
    ]);
    assert!(losses.is_empty());
    let [section] = &document.sections[..] else { panic!("more sections") };
    assert!(section.first_page_differs);
    assert_eq!(
        (band(&section.headers.first), band(&section.headers.other)),
        (vec![], vec!["One".into(), String::new(), "three".into()])
    );
    assert_eq!(
        (band(&section.footers.first), band(&section.footers.other)),
        (vec!["Foot".into()], vec!["Foot".into()])
    );
    assert_eq!(texts(&section.blocks), ["Title", "Text"]);
    // Version 3 has all lines of a header itself.
    assert_eq!((section.page.header, section.page.margins.top), (tenths(10), tenths(15)));
}

#[test]
fn what_comes_too_late_is_told() {
    let long = vec![Return; 60];
    let late =
        [&long[..], &[option(HEADER), line(b"Late"), line(b"Text"), Option(0xef, 3), line(b"End")]].concat();
    let (document, losses) = read(&late);
    assert_eq!(band(&document.sections[0].headers.other), Vec::<String>::new());
    assert_eq!(losses.count(What::Section), 2);
    // If a new page follows, it is for that one.
    let (document, losses) = read(&[&late[..], &[option(NEW_PAGE), line(b"New")]].concat());
    assert_eq!(band(&document.sections[1].headers.other), ["Late"]);
    assert_eq!(losses.count(What::Section), 1);
}

#[test]
fn groups_and_markers() {
    let (document, losses) = read(&[
        option(0xea),
        line(b"one"),
        line(b"two"),
        option(0xeb),
        Option(0xf2, 12),
        line(b"three"),
        Option(0xf2, 12),
        line(b"four"),
        option(0xf0),
        option(0xf1),
        option(0xfa),
    ]);
    let all = paragraphs(&document.sections[0].blocks);
    let kept = |at: usize| (all[at].props.keep_together, all[at].props.keep_with_next);
    assert_eq!([kept(0), kept(1), kept(2)], [(Some(true), Some(true)), (Some(true), None), (None, None)]);
    let name = |at: usize| match &all[at].inlines[0].kind {
        InlineKind::Bookmark(Bookmark::Start(name)) => name.to_string(),
        other => panic!("{other:?}"),
    };
    assert_eq!([name(2), name(3)], ["Marker_12", "Marker_12_2"]);
    let all: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    assert_eq!(all, [(What::Unknown, How::Dropped)]);
}

#[test]
fn what_a_file_is() {
    let limits = Limits::default();
    let data = file_with(&tabs(b'|'), false, 10, &[line(b"some text")]);
    assert!(is_appleworks(&data));
    assert_eq!(File::parse(&data).map(|file| file.into_owned().to_bytes()), Ok(data.clone()));
    // What stands behind the end is of other programs.
    assert!(open(&[&data[..], b"\xff\x01\x02"].concat(), &limits).unwrap().1.is_empty());
    for (at, byte) in [(4, b'P'), (40, b'x'), (301, 7)] {
        let mut other = data.clone();
        other[at] = byte;
        assert_eq!(open(&other, &limits), Err(Error::NotThisFormat));
    }
    assert_eq!(open(&data[..301], &limits), Err(Error::NotThisFormat));
    // A file that stops too early, in a line and behind it.
    for (len, text) in [(309, "some "), (data.len() - 2, "some text")] {
        let (document, losses) = open(&data[..len], &limits).unwrap();
        assert_eq!((texts(&document.sections[0].blocks), losses.count(What::Damage)), (vec![text.into()], 1));
    }
    // Something that is no record.
    let mut wrong = data[..data.len() - 2].to_vec();
    wrong.extend([1, 2, 3, 4]);
    let (document, losses) = open(&wrong, &limits).unwrap();
    assert_eq!(
        (texts(&document.sections[0].blocks), losses.count(What::Damage)),
        (vec!["some text".into()], 1)
    );
    // The next line that is right is read again.
    wrong.extend(&data[300..]);
    let (document, losses) = open(&wrong, &limits).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["some text", "some text"]);
    assert_eq!(losses.count(What::Damage), 1);
    // A page without room gets some.
    let parts = [
        Option(0xe2, 20),
        Option(0xe3, 90),
        Option(0xe4, 90),
        Option(0xd9, 90),
        Option(0xda, 90),
        line(b"x"),
    ];
    let page = read(&parts).0.sections[0].page;
    assert!(page.height - page.margins.top - page.margins.bottom >= tenths(10));
    assert!(page.width - page.margins.left - page.margins.right >= tenths(10));
    let many = file_with(&tabs(b'|'), false, 10, &vec![Return; 500]);
    assert_eq!(open(&many, &Limits { memory: 5000, ..limits }), Err(Error::Limit(Limit::Memory)));
}
