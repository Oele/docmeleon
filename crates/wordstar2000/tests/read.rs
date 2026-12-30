//! What a document has of a file, from files made here.

mod made;

use docmeleon_core::{Error, How, Length, Limits, Losses, Unit, What};
use docmeleon_text::{
    Alignment, Block, Break, Document, FieldKind, Inline, InlineKind, Paragraph, Position, SectionStart,
    Strike, TabKind, Underline,
};
use docmeleon_wordstar2000::{File, is_wordstar_2000, open};

use made::{BOLD, CENTER, OVER, RIGHT, SOFT, STOPS, UNDERLINE, code, file, ruler};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).expect("a file")
}

/// The document of a file of which nothing is lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn lost(losses: &Losses) -> Vec<(What, How)> {
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

fn columns(count: i64) -> Length {
    Length::new(count, Unit::per_inch(10))
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let all = blocks.iter().map(|block| match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    });
    all.collect()
}

/// What is in a paragraph, as text: what is no letter stands between brackets.
fn shown(paragraph: &Paragraph) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "[tab]".into(),
        InlineKind::LineBreak => "[line]".into(),
        InlineKind::Break(Break::Page) => "[page]".into(),
        InlineKind::Break(Break::Column) => "[column]".into(),
        InlineKind::Field(field) => match &field.kind {
            FieldKind::PageNumber => "[page number]".into(),
            FieldKind::Date => "[date]".into(),
            FieldKind::Word(word) => format!("[{word}]"),
            kind => format!("[{kind:?}]"),
        },
        kind => format!("[{kind:?}]"),
    };
    paragraph.inlines.iter().map(one).collect()
}

fn text(blocks: &[Block]) -> String {
    paragraphs(blocks).into_iter().map(shown).collect::<Vec<_>>().join("¶")
}

/// The text of a document of one section, of which nothing is lost.
fn simple(text_of_file: &[u8]) -> String {
    let document = whole(&file(b"", text_of_file));
    assert_eq!(document.sections.len(), 1);
    text(&document.sections[0].blocks)
}

/// How high a header or a footer is, as it is said at its end.
const HEIGHT: &[u8] = b"0     0   2    12   648";
const USUAL: &[u8] = b"0     0   2    12   999";

fn band(kind: u8, text: &[u8], height: &[u8]) -> Vec<u8> {
    [&code(kind, b"0     0   0     0     0"), text, &code(kind, height)].concat()
}

#[test]
fn which_files() {
    let data = file(b"", b"one\n");
    assert!(is_wordstar_2000(&data));
    let file = File::parse(&data).unwrap();
    assert_eq!(file.to_bytes(), data);
    assert_eq!(file.clone().into_owned(), file);
    assert_eq!(File::parse(b"\x7f WordStar").unwrap_err(), Error::NotThisFormat);
    // The least that there is.
    assert_eq!(read(b"\x7f WS2000\xff").0.sections.len(), 1);
}

#[test]
fn lines() {
    let data = [
        b"a line \x7f\x03\x7fgoes on, well-\x7f\x03\x7fknown, par\x7f\x1f\x7f",
        SOFT,
        b"ted\n\nthe \x7f\x1e\x7fword\x7f\x1e\x7fs\n",
    ]
    .concat();
    assert_eq!(simple(&data), "a line goes on, well-known, par\u{ad}ted¶¶the word\u{ad}s");
    // A last line without an end is one too, and a carriage return is nothing.
    assert_eq!(simple(b"a\r\nb\x7f\x10\x7fc\x82\xc4"), "a¶b\u{a0}cé─");
}

#[test]
fn looks() {
    let data = [
        BOLD,
        b"a",
        BOLD,
        b"b",
        UNDERLINE,
        b"c\x7f\x04\x7fd",
        UNDERLINE,
        b"\x7f\x04\x7f\x7f\x0a\x7fe\x7f\x0a\x7f\x7f\x08\x7ff\x7f\x08\x7f\x7f\x09\x7fg\x7f\x09\x7f\n",
        BOLD,
        b"\n",
    ]
    .concat();
    let document = whole(&file(b"", &data));
    let all = paragraphs(&document.sections[0].blocks);
    let props: Vec<_> = all[0].inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!(shown(all[0]), "abcdefg");
    assert_eq!((props[0].bold, props[1].is_empty()), (Some(true), true));
    assert_eq!((props[2].underline, props[2].italic), (Some(Underline::Single), None));
    assert_eq!((props[3].underline, props[3].italic), (Some(Underline::Single), Some(true)));
    assert_eq!(props[4].strike, Some(Strike::Single));
    assert_eq!((props[5].position, props[6].position), (Some(Position::Sub), Some(Position::Super)));
    assert_eq!(all[1].mark.bold, Some(true));
}

#[test]
fn rulers() {
    let data = [
        &b"\ta\n"[..],
        &ruler(11, 55, &[(1, 21), (2, 41)]),
        b"\tb\t1.5\n",
        &ruler(1, 65, &STOPS),
        b"\x7f(\x7f1.\tc\n\x7f\x17\x7f\x7f)\x7fd\x7f\x17\x7f\n\x7f\x14\x7f\x7f\x14\x7fe\x7f\x17\x7f\n",
        &code(b'b', b"01"),
        b"f\n",
    ]
    .concat();
    let document = whole(&file(b"", &data));
    let stops = document.default_paras.tabs.as_ref().unwrap();
    assert_eq!((stops.len(), stops[0].position), (6, columns(5)));
    let all = paragraphs(&document.sections[0].blocks);
    let place = |at: usize| (all[at].props.left, all[at].props.first_line, all[at].props.right);
    assert!(all[0].props.is_empty());
    assert_eq!(place(1), (Some(columns(10)), None, Some(columns(10))));
    let tabs: Vec<_> =
        all[1].props.tabs.as_ref().unwrap().iter().map(|tab| (tab.position, tab.kind)).collect();
    assert_eq!(tabs, [(columns(20), TabKind::Left), (columns(40), TabKind::Decimal)]);
    assert_eq!(place(2), (Some(columns(5)), Some(columns(-5)), None));
    assert_eq!(place(3), (None, Some(columns(5)), None));
    assert_eq!(place(4), (Some(columns(10)), None, None));
    assert_eq!((all[4].props.alignment, all[5].props.alignment), (None, Some(Alignment::Justify)));
}

#[test]
fn middle_and_right() {
    let data = [CENTER, b"a\n", RIGHT, b"b\nc", OVER, CENTER, b"d", OVER, RIGHT, b"e\n"].concat();
    // A stop at the same place, but of another kind.
    let document = whole(&file(&ruler(1, 65, &[(1, 6), (1, 66)]), &data));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!([0, 1].map(|at| all[at].props.alignment), [Some(Alignment::Center), Some(Alignment::Right)]);
    assert_eq!((shown(all[2]).as_str(), all[2].props.alignment), ("c[tab]d[tab]e", None));
    // Only the stops that the line needs: others would catch its tabs.
    let tabs: Vec<_> =
        all[2].props.tabs.as_ref().unwrap().iter().map(|tab| (tab.position, tab.kind)).collect();
    assert_eq!(tabs, [(columns(32), TabKind::Center), (columns(65), TabKind::Right)]);
}

#[test]
fn lines_over_each_other() {
    // What is in the middle comes before what stood further on already.
    let data = [b"a\t\t\t\t\t\tb", OVER, CENTER, b"c\nd\te", OVER, b"\t\t\tf\n"].concat();
    let document = whole(&file(&ruler(1, 65, &[(1, 6), (1, 11), (1, 16), (1, 51)]), &data));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(shown(all[1]), "d[tab]e[tab][tab]f");
    assert!(all[1].props.tabs.is_none());
    let (document, losses) = read(&file(b"", &[b"one", OVER, b"two\n"].concat()));
    assert_eq!(text(&document.sections[0].blocks), "one[line]two");
    assert_eq!(lost(&losses), [(What::ParagraphFormat, How::Approximated)]);
}

#[test]
fn headers_and_footers() {
    let header = band(b'B', &[&ruler(1, 65, &[(1, 31)])[..], b"a\t", BOLD, b"b\nc\n"].concat(), HEIGHT);
    let footer = band(b'E', &[CENTER, b"&%PAGE&\n"].concat(), USUAL);
    let document = whole(&file(&footer, &[&header[..], b"\td\n"].concat()));
    let section = &document.sections[0];
    assert_eq!(section.headers.other.as_deref().map(text).as_deref(), Some("a[tab]b¶c"));
    assert_eq!(section.footers.other.as_deref().map(text).as_deref(), Some("[page number]"));
    // What holds in a header does not hold in the text.
    let d = paragraphs(&section.blocks)[0];
    assert_eq!(
        (shown(d).as_str(), d.props.is_empty(), d.inlines[1].props.is_empty()),
        ("[tab]d", true, true)
    );
    // Two lines for the header come from the text, and the usual footer stands in the margin.
    let page = section.page;
    assert_eq!((page.margins.top, page.header), (Length::points(96), Length::points(72)));
    assert_eq!((page.margins.bottom, page.footer), (Length::points(72), Length::points(30)));
    assert_eq!(
        (page.margins.left, page.width, page.height),
        (columns(10), Length::points(612), Length::points(792))
    );
}

#[test]
fn numbers_of_pages() {
    let footer = |data: &[u8]| whole(data).sections[0].footers.other.as_deref().map(text);
    assert_eq!(footer(&file(b"", b"a\n")), None);
    assert_eq!(footer(&file(&code(b'g', b"1"), b"a\n")).as_deref(), Some("[page number]"));
    let empty = band(b'E', b"\n", HEIGHT);
    assert_eq!(footer(&file(&code(b'g', b"1"), &[&empty[..], b"a\n"].concat())).as_deref(), Some(""));
}

#[test]
fn a_header_for_the_next_page() {
    let next = band(b'B', b"new\n", HEIGHT);
    let break_page = code(b'I', b"255");
    let first = band(b'B', b"old\n", HEIGHT);
    let document = whole(&file(&first, &[b"a\n", &next[..], b"b\n", &break_page, b"c\n"].concat()));
    let headers: Vec<_> =
        document.sections.iter().map(|one| text(one.headers.other.as_ref().unwrap())).collect();
    assert_eq!(headers, ["old", "new"]);
    assert_eq!(text(&document.sections[0].blocks), "a¶b");
    assert_eq!(document.sections[1].start, SectionStart::Page);
    // There is no next page.
    let (document, losses) = read(&file(b"", &[b"a\n", &next[..], b"b\n"].concat()));
    assert_eq!(document.sections[0].headers.other.as_deref().map(text).as_deref(), Some("new"));
    assert_eq!(lost(&losses), [(What::Header, How::Approximated)]);
}

#[test]
fn breaks() {
    let page = code(b'I', b"255");
    let end_of_page = code(b'H', b" 55   54   54  0     0     0     0   1 1     0");
    let data = [b"a\n", &page[..], &end_of_page, b"b", &page, b"c\n", &end_of_page].concat();
    let document = whole(&file(b"", &data));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!((shown(all[1]).as_str(), all[1].props.page_break_before), ("b[page]c", Some(true)));
    assert_eq!(all.len(), 2);
}

#[test]
fn newspaper_columns() {
    let start = code(b'Z', b"1 2   324  28     0     0   1 1 1");
    let next = [&code(b'I', b"254")[..], &code(b'X', b" 32  372  648  0")].concat();
    let end = code(b'Z', b"2 1   384  33    48   324  28 2 0");
    let data = [b"a\n", &start[..], b"b\n", &next, b"c\n", &end, b"d\n"].concat();
    let document = whole(&file(b"", &data));
    let all: Vec<_> =
        document.sections.iter().map(|one| (one.start, one.columns.count, text(&one.blocks))).collect();
    let expected = [
        (SectionStart::Page, 1, "a".to_owned()),
        (SectionStart::Continuous, 2, "b¶[column]c".into()),
        (SectionStart::Continuous, 1, "d".into()),
    ];
    assert_eq!(all, expected);
}

#[test]
fn pages() {
    let label = [code(b'a', b"6"), code(b'^', b"0"), code(b'_', b"0"), code(b']', b"0")].concat();
    let document = whole(&file(&label, b"a\n"));
    let page = document.sections[0].page;
    assert_eq!(
        (page.height, page.margins.top, page.margins.left),
        (columns(10), Length::ZERO, Length::points(18))
    );
    // A laser printer leaves two lines free above and below.
    let laser = [code(b'a', b"62"), code(b'^', b"  1"), code(b'_', b"  3")].concat();
    let page = whole(&file(&laser, b"a\n")).sections[0].page;
    assert_eq!(
        (page.height, page.margins.top, page.margins.bottom),
        (Length::points(792), Length::points(36), Length::points(60))
    );
    // A wide ruler takes wide paper.
    let page = whole(&file(&ruler(1, 120, &STOPS), b"a\n")).sections[0].page;
    assert!(page.width > columns(130) && page.width < columns(135));
    // Other margins further on hold from a new page.
    let document = whole(&file(b"", &[b"a\n", &code(b'z', b"  6   2")[..], b"b\n"].concat()));
    let tops: Vec<_> = document.sections.iter().map(|one| one.page.margins.top).collect();
    assert_eq!(tops, [Length::points(72), Length::points(24)]);
}

#[test]
fn letters_to_many() {
    let order = code(b'K', b"name,\xfffirst-name,\xffcity ");
    let ask = code(b'O', b"day What\xffday? 40");
    let data = [&order[..], &ask, b"Dear &First-Name& & co, &DAY&, &x& &%date&\n"].concat();
    let (document, losses) = read(&file(b"", &data));
    let expected = "Dear [MERGEFIELD \"first-name\"] & co, [MERGEFIELD \"day\"], &x& [date]";
    assert_eq!(text(&document.sections[0].blocks), expected);
    assert_eq!(lost(&losses), [(What::Field, How::Dropped)]);
}

#[test]
fn fonts() {
    let default = |line: &[u8]| {
        let data = [line, SOFT].concat().repeat(5);
        let chars = whole(&file(b"", &data)).default_chars;
        (chars.font.unwrap().to_string(), chars.size.unwrap())
    };
    assert_eq!(default(&[b'a'; 62]), ("Courier New".into(), Length::points(12)));
    assert_eq!(default(&[b'a'; 78]), ("Courier New".into(), Length::points(10)));
    assert_eq!(default(&[b'a'; 92]), ("Times New Roman".into(), Length::points(12)));
    // A list that is wider than the ruler has smaller letters.
    let list = [&[b'a'; 130][..], b"\nb\n"].concat();
    assert_eq!(whole(&file(b"", &list)).default_chars.size, Some(Length::points(6)));
}

#[test]
fn what_is_told() {
    let data = [
        &code(0x1c, b" 0  3")[..],
        b"a",
        &code(0x1c, b" 3  0"),
        &code(0x1d, b" 0  2"),
        b"o\x08^",
        &code(b'I', b"14"),
        b"\n",
        &band(b'F', b"a remark\n", HEIGHT),
        &code(b'3', b"  2 "),
        b"\x7fQ\x7f\n",
    ]
    .concat();
    let (document, losses) = read(&file(b"", &data));
    assert_eq!(text(&document.sections[0].blocks), "ao^¶");
    let expected = [
        (What::Font, How::Dropped),
        (What::CharacterFormat, How::Dropped),
        (What::Character, How::Approximated),
        (What::ParagraphFormat, How::Dropped),
        (What::Comment, How::Dropped),
        (What::Own, How::Dropped),
        (What::Unknown, How::Dropped),
    ];
    let lost = lost(&losses);
    assert_eq!(lost.len(), expected.len(), "{lost:?}");
    assert!(expected.iter().all(|one| lost.contains(one)), "{lost:?}");
}
