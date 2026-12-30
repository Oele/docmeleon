//! What is read of files that are made here.

use docmeleon_core::{Error, How, Length, Limits, Losses, Unit, What};
use docmeleon_framework::{File, is_framework, open};
use docmeleon_text::{
    Alignment, Block, Break, Document, FieldKind, InlineKind, Paragraph, Position, Strike, Table, Underline,
};

mod made;

use made::{
    EARLY, FRAMES, Frame, GRAPH, LATER, amount, file, number, outline, ruler, sheet, string, text, words,
};

/// Bits of a ruler: left, and a first line that begins where the others do.
const LEFT: u8 = 0x81;
/// What a line has more than its letters need.
const ROOM: Length = Length::points(1);

fn read(version: u16, root: &Frame) -> (Document, Losses) {
    open(&file(version, root), &Limits::default()).unwrap()
}

/// The document of a file of each layout, which have to be the same, and of which nothing may be lost.
fn whole(root: &Frame) -> Document {
    let [early, later] = [EARLY, LATER].map(|version| {
        let (document, losses) = read(version, root);
        assert!(losses.is_empty(), "{losses:?}");
        document
    });
    assert_eq!(early, later);
    early
}

/// The document of a frame with text, of which the codes are those of later versions.
fn later(text: &[u8]) -> (Document, Losses) {
    read(LATER, &made::text(b"", &usual(), text))
}

fn usual() -> Vec<u8> {
    ruler(LATER, 1, 65, LEFT, 5)
}

fn blocks(document: &Document) -> &[Block] {
    &document.sections[0].blocks
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn table(block: &Block) -> &Table {
    match block {
        Block::Paragraph(_) => panic!("a paragraph"),
        Block::Table(table) => table,
    }
}

/// The text of a paragraph, with a line for a tab.
fn text_of(paragraph: &Paragraph) -> String {
    let one = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Break(Break::Page) => "=".into(),
        InlineKind::Field(field) => format!("{:?}", field.kind),
        _ => "?".into(),
    };
    paragraph.inlines.iter().map(|inline| one(&inline.kind)).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    let one = |block: &Block| match block {
        Block::Paragraph(paragraph) => text_of(paragraph),
        Block::Table(table) => {
            let cells = |row: &docmeleon_text::Row| {
                row.cells.iter().map(|cell| texts(&cell.blocks).join("/")).collect::<Vec<_>>().join("|")
            };
            table.rows.iter().map(cells).collect::<Vec<_>>().join("; ")
        }
    };
    blocks.iter().map(one).collect()
}

/// So many letters, of which ten are an inch.
fn letters(count: i64) -> Length {
    Length::points(72).scaled(count, 10)
}

#[test]
fn an_outline() {
    let inner = outline(b"Second", vec![text(b"Deep", b"", b"three"), text(b"", b"", b"four")]);
    let root = outline(b"The book", vec![text(b"First", b"", b"one\rtwo"), inner, text(b"Last", b"", b"")]);
    let document = whole(&root);
    assert_eq!(document.info.title.as_deref(), Some("The book"));
    assert_eq!(texts(blocks(&document)), ["First", "one two", "Second", "Deep", "three", "four", "Last"]);
    let levels: Vec<_> = blocks(&document)
        .iter()
        .map(|block| document.paras_of_style(of(block).style).outline_level)
        .collect();
    assert_eq!(levels, [Some(1), None, Some(1), Some(2), None, None, Some(1)]);
    assert_eq!(
        document.styles.iter().map(|style| &style.name[..]).collect::<Vec<_>>(),
        ["Heading 1", "Heading 2"]
    );
    // Trays are outlines too.
    let tray = Frame { kind: FRAMES, ..root };
    assert_eq!(blocks(&whole(&tray)), blocks(&document));
}

#[test]
fn headings_have_nine_levels() {
    let deep = (0..11).fold(text(b"in", b"", b""), |inner, _| outline(b"out", vec![inner]));
    let document = whole(&deep);
    assert_eq!(blocks(&document).len(), 11);
    assert_eq!(document.styles.len(), 9);
    let limits = Limits { depth: 5, ..Limits::default() };
    assert!(matches!(open(&file(EARLY, &deep), &limits), Err(Error::Limit(_))));
}

#[test]
fn letters_and_looks() {
    let (document, losses) = later(
        b"a \x00\x05\x01\x00bold\x00\x85\x01\x00 \x00\x45\x06\x00both\x00\x05\x10\x00up\x00\x05\x20\x00down\x00\x05\x40\x00out\x00\xc5\x01\x00.",
    );
    assert!(losses.is_empty(), "{losses:?}");
    let paragraph = of(&blocks(&document)[0]);
    let looks: Vec<_> = paragraph.inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!(text_of(paragraph), "a bold bothupdownout.");
    assert_eq!((looks[1].bold, looks[1].italic), (Some(true), None));
    assert_eq!((looks[3].italic, looks[3].underline), (Some(true), Some(Underline::Single)));
    assert_eq!((looks[4].position, looks[5].position), (Some(Position::Super), Some(Position::Sub)));
    assert_eq!(looks[6].strike, Some(Strike::Single));
    assert!([0, 2, 7].iter().all(|&at| looks[at].is_empty()));
    assert_eq!(document.default_chars.font.as_deref(), Some("Courier New"));
    // Letters of the PC, a space at which no line ends, and room that the program added.
    let (document, _) = later(b"\x81\xfe\xff\xffb\x18\x7f\xe0");
    assert_eq!(texts(blocks(&document)), ["ü\u{a0}b↑⌂α"]);
}

#[test]
fn looks_end_with_the_paragraph() {
    let text = [&b"\x00\x05\x01\x00one"[..], &usual(), b"two"].concat();
    let (document, _) = later(&text);
    assert_eq!(texts(blocks(&document)), ["one", "two"]);
    assert_eq!(of(&blocks(&document)[1]).inlines[0].props.bold, None);
}

#[test]
fn ends_of_lines_are_spaces() {
    let text =
        [&b"one\r\x00\x05\x01\x00two\r\x00\x85\x01\x00"[..], &usual(), b"\rthree\r\rfour\x0c\rfive"].concat();
    let (document, _) = later(&text);
    assert_eq!(texts(blocks(&document)), ["one two", "/three/four=/five"]);
    // The space looks like the line before it.
    let inlines = &of(&blocks(&document)[0]).inlines;
    assert_eq!(inlines[0].kind, InlineKind::Text("one ".into()));
    assert_eq!(inlines[1].props.bold, Some(true));
}

#[test]
fn a_text_that_begins_with_a_code_has_an_empty_paragraph_first() {
    let (document, _) = later(&[&usual()[..], b"one", &usual()].concat());
    assert_eq!(texts(blocks(&document)), ["", "one", ""]);
}

#[test]
fn paragraphs() {
    for version in [EARLY, LATER] {
        let ruler = |left, right, bits| ruler(version, left, right, bits, 5);
        let all = [
            &b"plain"[..],
            // In from both sides, along both edges.
            &ruler(0x85, 60, 0x82),
            b"both",
            // The first line three letters further out, and centered.
            &ruler(4, 65, 0xf7),
            b"middle",
            // A first line cannot begin before the edge.
            &ruler(1, 1, 0xe1),
            b"out",
            &ruler(1, 255, 0x94),
            b"right",
            &ruler(1, 70, 0x81),
            b"wide",
        ];
        let (document, losses) = read(version, &text(b"", &ruler(1, 65, LEFT), &all.concat()));
        assert!(losses.is_empty(), "{losses:?}");
        assert_eq!(texts(blocks(&document)), ["plain", "both", "middle", "out", "right", "wide"]);
        let props: Vec<_> = blocks(&document).iter().map(|block| of(block).props.clone()).collect();
        let told = |at: usize| (props[at].alignment, props[at].left, props[at].right, props[at].first_line);
        assert!(props[0].is_empty());
        assert_eq!(told(1), (Some(Alignment::Justify), Some(letters(4)), Some(letters(5)), None));
        assert_eq!(told(2), (Some(Alignment::Center), Some(letters(3)), None, Some(-letters(3))));
        assert_eq!(told(3), (None, Some(letters(8)), None, Some(-letters(8))));
        assert_eq!(told(4), (Some(Alignment::Right), None, None, Some(letters(5))));
        assert_eq!(told(5), (None, None, Some(-letters(5)), None));
    }
}

#[test]
fn tabs() {
    let ruler = |tab| ruler(LATER, 1, 65, LEFT, tab);
    let all = [&b"\ta\tb"[..], &ruler(20), b"\tc", &ruler(9), b"none"].concat();
    let (document, _) = read(LATER, &text(b"", &ruler(8), &all));
    assert_eq!(document.default_tab, Some(letters(8)));
    let tabs: Vec<_> = blocks(&document).iter().map(|block| of(block).props.tabs.clone()).collect();
    let places = tabs[1].iter().flatten().map(|stop| stop.position).collect::<Vec<_>>();
    assert_eq!(places, [20, 40, 60].map(letters));
    assert_eq!((&tabs[0], &tabs[2]), (&None, &None));
}

#[test]
fn a_code_of_an_early_version_in_a_later_file() {
    let (document, losses) = later(&[b"one", &ruler(EARLY, 3, 65, LEFT, 0)[..], b"two"].concat());
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(texts(blocks(&document)), ["one", "two"]);
    assert_eq!(of(&blocks(&document)[1]).props.left, Some(letters(2)));
}

#[test]
fn pages() {
    // Where a page began when it was printed is left out, and an end that somebody put there is not.
    let (document, losses) = later(b"a\x00\x44\x02\x01\x00b\x00\x43\x03\x01\x00c\x00\x08\x01\x00");
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(texts(blocks(&document)), ["ab=c"]);
    // A frame can say that it begins on a new page.
    let new = |frame: Frame| frame.options(&[number(52, 1)]);
    let table = sheet(b"", &[], false, vec![words(&["x"])]);
    let root = outline(b"", vec![new(text(b"A", b"", b"a")), new(text(b"B", b"", b"b")), new(table)]);
    let document = whole(&root);
    let breaks: Vec<_> =
        blocks(&document)[..5].iter().map(|block| of(block).props.page_break_before).collect();
    assert_eq!(breaks, [None, None, Some(true), None, Some(true)]);
    assert_eq!(texts(blocks(&document)), ["A", "a", "B", "b", "", "x"]);
}

#[test]
fn paper_and_bands() {
    let options = [
        number(0, 5),
        number(2, 8),
        number(4, 60),
        number(6, 4),
        number(8, 72),
        number(10, 2),
        number(12, 1),
        string(14, b"The report<return>of <DATE1> at <time1>"),
        string(18, b"a < b"),
        string(22, b"- <page> -"),
    ];
    let document = whole(&text(b"", b"", b"x").options(&options));
    let section = &document.sections[0];
    let (page, margins) = (&section.page, &section.page.margins);
    let lines = |count: i64| Length::points(12 * count);
    assert_eq!((page.width, page.height), (Length::points(612), lines(72)));
    assert_eq!((margins.top, margins.bottom, margins.left), (lines(5), lines(4), letters(8)));
    assert_eq!(page.width - margins.left - margins.right, letters(60) + ROOM);
    assert_eq!((page.header, page.footer), (lines(2), lines(1)));
    let header = section.headers.other.as_deref().unwrap();
    assert_eq!(texts(header), ["The report||a < b", "of Date at Time"]);
    let stops = of(&header[0]).props.tabs.as_deref().unwrap();
    assert_eq!([stops[0].position, stops[1].position], [letters(30), letters(60)]);
    let footer = section.footers.other.as_deref().unwrap();
    assert_eq!(texts(footer), ["- PageNumber -"]);
    assert_eq!(of(&footer[0]).props.alignment, Some(Alignment::Center));
    assert!(of(&footer[0]).inlines.iter().any(
        |inline| matches!(&inline.kind, InlineKind::Field(field) if field.kind == FieldKind::PageNumber)
    ));
}

#[test]
fn other_paper() {
    let paper = |options: &[_]| whole(&text(b"", b"", b"x").options(options)).sections[0].page;
    // A4, with room on both sides.
    let page = paper(&[number(8, 70), number(4, 80)]);
    assert_eq!(page.width, Length::new(2100, Unit::per_inch(254)));
    assert!(page.margins.left < Length::points(36) && page.margins.left > Length::ZERO);
    // Narrow letters.
    let page = paper(&[number(4, 132), number(40, 1)]);
    assert_eq!(page.width, Length::points(612));
    // Long lines need wide paper, and labels are not pages.
    let page = paper(&[number(4, 132), number(8, 6)]);
    assert!(page.width > letters(132));
    assert_eq!(page.height, Length::points(792));
    // Without options lines are as long as most of the text says.
    let (document, _) = read(LATER, &text(b"", &ruler(LATER, 1, 78, LEFT, 5), b"text"));
    assert!(blocks(&document).iter().all(|block| of(block).props.is_empty()));
    let page = document.sections[0].page;
    assert_eq!(page.width - page.margins.left - page.margins.right, letters(78) + ROOM);
}

#[test]
fn a_spreadsheet() {
    let rows = vec![
        words(&["", "Jan", "Feb"]),
        Vec::new(),
        vec![words(&["Cost"]).remove(0), amount("$12.50 ", "", 0), None, amount("7 ", "", 1)],
        vec![words(&["Sum"]).remove(0), amount("#TRUE", "", 0), amount("8 ", "", 2)],
        vec![None, None],
        Vec::new(),
    ];
    let document = whole(&outline(b"", vec![sheet(b"Budget", &[12, 9, 0], false, rows)]));
    let blocks = blocks(&document);
    assert_eq!(texts(blocks), ["Budget", "|Jan|Feb|; |||; Cost|$12.50||7; Sum|#TRUE|8|"]);
    let table = table(&blocks[1]);
    assert_eq!(
        table.rows[0].cells.iter().map(|cell| cell.width).collect::<Vec<_>>(),
        [12, 9, 9, 9].map(|count| letters(count) + ROOM)
    );
    assert!(table.rows.iter().all(|row| !row.heading));
    let edge = |row: usize, cell: usize| of(&table.rows[row].cells[cell].blocks[0]).props.alignment;
    assert_eq!([edge(0, 1), edge(2, 1), edge(2, 3)], [None, Some(Alignment::Right), None]);
    assert_eq!([edge(3, 1), edge(3, 2)], [None, Some(Alignment::Center)]);
}

#[test]
fn a_database() {
    let rows = vec![words(&["Name", "Town"]), words(&["Ann", "York"])];
    for version in [EARLY, LATER] {
        let root = outline(
            b"",
            vec![sheet(b"", &[9, 0, 0], true, rows.clone()), sheet(b"", &[], false, rows.clone())],
        );
        let (document, losses) = read(version, &root);
        // There is something between two tables, and the forms are left out.
        assert_eq!(texts(blocks(&document)), ["Name|Town; Ann|York", "", "Name|Town; Ann|York"]);
        assert!(table(&blocks(&document)[0]).rows[0].heading);
        assert!(!table(&blocks(&document)[2]).rows[0].heading);
        assert_eq!(losses.count(What::Object), 1);
        assert_eq!(losses.iter().count(), 1);
    }
}

#[test]
fn what_is_lost_is_told() {
    let graph = Frame { kind: GRAPH, ..text(b"Graph", b"", b"\x01\x02\x03") };
    let program = Frame { program: b"@beep".to_vec(), ..text(b"Program", b"", b"") };
    let coded = text(b"", b"", b"\x00\x05\x80\x00a\x00\x0eprinter\x00b\x00\x0f\x03\x00c\x00\x3e");
    let sums = sheet(b"", &[], false, vec![vec![amount("3 ", "1+2", 0), amount("", "@beep", 0)]]);
    let other = text(b"", b"", b"").options(&[
        number(4, 80),
        string(14, b"other"),
        number(62, 1),
        string(56, b"{esc}"),
    ]);
    let root = outline(b"", vec![graph, program, coded, sums, other]).options(&[number(4, 65)]);
    for version in [EARLY, LATER] {
        let (document, losses) = read(version, &root);
        assert_eq!(texts(blocks(&document)), ["Graph", "Program", "abc>", "3|"]);
        let told: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
        assert_eq!(
            told,
            [
                (What::CharacterFormat, How::Dropped, 3),
                (What::Section, How::Dropped, 2),
                (What::Header, How::Dropped, 1),
                (What::Picture, How::Dropped, 1),
                (What::Field, How::Dropped, 3),
                (What::Field, How::Replaced, 1),
                (What::Unknown, How::Dropped, 1),
            ]
        );
    }
}

#[test]
fn damage_is_told() {
    let root = outline(b"", vec![text(b"", b"", b"one"), text(b"", b"", b"two")]);
    for version in [EARLY, LATER] {
        let whole = file(version, &root);
        let damaged = |data: &[u8]| {
            let (document, losses) = open(data, &Limits::default()).unwrap();
            assert!(losses.count(What::Damage) > 0);
            texts(document.sections.first().map_or(&[], |section| &section.blocks))
        };
        // The end is not there, or all of the last frame.
        assert_eq!(damaged(&whole[..whole.len() - 16]), ["one"]);
        let last = if version == EARLY { 0x60 } else { 0x70 };
        assert_eq!(damaged(&whole[..whole.len() - last]), ["one"]);
        assert_eq!(damaged(&whole[..0x40]), [""; 0]);
        // Both have the same number, and then the first one is not there.
        let second = whole.windows(4).rposition(|bytes| bytes == [6, 0, 0, 0]).unwrap();
        let mut twins = whole.clone();
        twins[second] = 4;
        assert_eq!(damaged(&twins), ["one"]);
    }
}

#[test]
fn a_circle_ends() {
    let mut data = file(LATER, &outline(b"", vec![outline(b"in", vec![text(b"", b"", b"x")])]));
    // The frame in the second one becomes the first one.
    let at = data.windows(2).rposition(|bytes| bytes == [8, 0]).unwrap();
    let list = data.windows(4).position(|bytes| bytes == [8, 0, 0, 0]).unwrap();
    assert!(list <= at);
    data[list] = 2;
    let (document, losses) = open(&data, &Limits::default()).unwrap();
    assert_eq!(texts(blocks(&document)), ["in"]);
    assert_eq!(losses.count(What::Damage), 1);
    assert_eq!(losses.count(What::Object), 1);
}

#[test]
fn other_files() {
    let whole = file(LATER, &text(b"", b"", b"x"));
    assert!(is_framework(&whole));
    for data in [&b""[..], b"\x03\0", &whole[..0x30], &[0; 100]] {
        assert!(!is_framework(data));
        assert_eq!(open(data, &Limits::default()).unwrap_err(), Error::NotThisFormat);
    }
    let parsed = File::parse(&whole).unwrap().into_owned();
    assert_eq!((parsed.version(), parsed.to_bytes()), (LATER, &whole[..]));
    assert_eq!(parsed.blocks().count(), 1);
}
