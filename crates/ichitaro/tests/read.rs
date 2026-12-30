//! Files made here, and the documents that come of them.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_ichitaro::{File, Version, is_ichitaro, open};
use docmeleon_packing::ole::Writer;
use docmeleon_text::{
    Alignment, Block, BorderKind, Break, CellJoin, Document, FieldKind, Inline, InlineKind, LineSpacing,
    Paragraph, PictureKind, Position, Strike, Table, Underline,
};

mod made;

use made::old::{DRAWING, END, FRAMES, LOOKS, MACROS, ROW, RUNS, SETTINGS, TEXT};
use made::{new, old, words};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document in a file of which nothing is lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// The document in a file, and what is lost of it.
fn lossy(data: &[u8]) -> (Document, Vec<(What, How, usize)>) {
    let (document, losses) = read(data);
    let mut lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count as usize)).collect();
    lost.sort_by_key(|loss| format!("{loss:?}"));
    (document, lost)
}

/// Lengths of the older files, and of the newer ones.
fn fortieths(n: i64) -> Length {
    Length::new(n, Unit::per_inch(1016))
}

fn hundredths(n: i64) -> Length {
    Length::new(n, Unit::per_inch(2540))
}

fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color::Rgb(Rgb::from_bytes([red, green, blue]))
}

fn paragraph(block: &Block) -> &Paragraph {
    let Block::Paragraph(paragraph) = block else { panic!("{block:?}") };
    paragraph
}

fn table(block: &Block) -> &Table {
    let Block::Table(table) = block else { panic!("{block:?}") };
    table
}

fn inlines(inlines: &[Inline]) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::Break(Break::Page) => "[page]".into(),
        InlineKind::Note(id) => format!("[note {}]", id.0),
        InlineKind::Picture(placed) => format!("[picture {}]", placed.picture.0),
        InlineKind::Field(field) => match &field.kind {
            FieldKind::PageNumber => "#".into(),
            FieldKind::Link(to) => format!("<{to}|{}>", self::inlines(&field.result)),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    inlines.iter().map(one).collect()
}

/// A text for each paragraph; a table with its cells between bars.
fn texts(blocks: &[Block]) -> Vec<String> {
    let one = |block: &Block| match block {
        Block::Paragraph(paragraph) => inlines(&paragraph.inlines),
        Block::Table(table) => {
            let cells = |row: &docmeleon_text::Row| {
                row.cells.iter().map(|cell| texts(&cell.blocks).join("/")).collect::<Vec<_>>().join("|")
            };
            format!("[{}]", table.rows.iter().map(cells).collect::<Vec<_>>().join("||"))
        }
    };
    blocks.iter().map(one).collect()
}

fn blocks(document: &Document) -> &[Block] {
    let [section] = &document.sections[..] else { panic!("{} sections", document.sections.len()) };
    &section.blocks
}

fn main_text(document: &Document) -> Vec<String> {
    texts(blocks(document))
}

/// The one paragraph of a document.
fn only(document: &Document) -> &Paragraph {
    let [block] = blocks(document) else { panic!("{:?}", main_text(document)) };
    paragraph(block)
}

/// Lines of an older file, each with its end.
fn lines(all: &[&[u8]]) -> Vec<u8> {
    all.iter().flat_map(|line| [line, END].concat()).collect()
}

#[test]
fn what_is_opened_and_what_not() {
    for (number, version) in [(1, Version::Four), (2, Version::Five), (3, Version::Six)] {
        let data = old::file(number, b"", &[(SETTINGS, vec![0; 80]), (TEXT, b"a".to_vec())]);
        assert!(is_ichitaro(&data));
        let file = File::parse(&data).unwrap();
        assert_eq!(file.version(), version);
        assert_eq!(file.clone().into_owned().to_bytes(), data);
    }
    let data = new::plain(&new::units("a\n"));
    assert!(is_ichitaro(&data));
    assert_eq!(File::parse(&data).unwrap().version(), Version::Eight);
    assert_eq!(main_text(&whole(&data)), ["a"]);

    let mut other = Writer::new([0; 16]);
    other.add("WordDocument", vec![0; 10]);
    let later = old::file(4, b"", &[(TEXT, b"a".to_vec())]);
    for data in [&b"DOC\0"[..], b"{\\rtf1}", b"", &other.finish().unwrap(), &later] {
        assert!(!is_ichitaro(data));
        assert!(matches!(open(data, &Limits::default()), Err(Error::NotThisFormat)));
    }
    // Documents without any text are documents.
    assert_eq!(main_text(&whole(&new::file(&[]))), [""]);
    assert_eq!(main_text(&whole(&old::file(2, b"", &[(SETTINGS, old::settings())]))), [""]);
}

#[test]
fn text_of_all_older_versions() {
    // Longer than a block, so that these follow each other.
    let long = "あいうえお".repeat(300);
    let bytes = b"\x82\xa0\x82\xa2\x82\xa4\x82\xa6\x82\xa8".repeat(300);
    for version in 1..=3 {
        let settings = if version == 1 { row_of_numbers() } else { old::settings() };
        let text = lines(&[b"First\t2", b"", &bytes, b"\x88\xea\x91\xbe\x98Y \xb1\xb2"]);
        let parts = [(SETTINGS, settings), (LOOKS, vec![0; 6]), (TEXT, text)];
        let document = whole(&old::file(version, b"\x93\xfa\x8bL  \0rest", &parts));
        assert_eq!(main_text(&document), ["First→2", "", &long, "一太郎 ｱｲ"]);
        assert_eq!(document.info.title.as_deref(), Some("日記"));
    }
}

/// The settings of versions 3 and 4, with the page of the others.
fn row_of_numbers() -> Vec<u8> {
    let mut numbers = [0; 40];
    numbers[21..23].copy_from_slice(&[11_880, 8400]);
    numbers[24..32].copy_from_slice(&[5, 0, 1000, 1000, 1000, 1000, 80, 40]);
    words(&numbers)
}

#[test]
fn the_page_and_the_letters() {
    let parts = [(SETTINGS, row_of_numbers()), (LOOKS, vec![0; 2]), (TEXT, lines(&[b"a"]))];
    let four = whole(&old::file(1, b"", &parts));
    let five = whole(&old::plain(&lines(&[b"a"])));
    let eight = whole(&new::plain(&new::units("a\n")));
    for document in [&four, &five, &eight] {
        let page = &document.sections[0].page;
        assert_eq!([page.width, page.height], [fortieths(8400), fortieths(11_880)]);
        let margins = &page.margins;
        assert_eq!([margins.left, margins.right, margins.top, margins.bottom], [fortieths(1000); 4]);
        assert_eq!(document.default_tab, Some(fortieths(640)));
        assert_eq!(document.default_chars.font.as_deref(), Some("ＭＳ 明朝"));
    }
    assert_eq!(four.sections[0].first_page, Some(5));
    assert_eq!(five.sections[0].first_page, None);
    let looks = |document: &Document| {
        (document.default_chars.size.unwrap(), document.default_paras.line_spacing.unwrap())
    };
    assert_eq!(looks(&four), (Length::points(19).scaled(1, 2), LineSpacing::AtLeast(fortieths(247))));
    let half = Length::points(21).scaled(1, 2);
    assert_eq!(looks(&five), (half, LineSpacing::AtLeast(fortieths(222))));
    assert_eq!(looks(&eight), (half, LineSpacing::AtLeast(hundredths(555))));

    // Nothing said: A4, with the margins of a new document.
    let document = whole(&old::file(3, b"", &[(TEXT, lines(&[b"a"]))]));
    let page = &document.sections[0].page;
    assert_eq!([page.width, page.margins.top, page.margins.bottom], [8400, 1080, 1280].map(fortieths));
    let document = whole(&new::file(&[("DocumentViewStyles", Vec::new())]));
    let page = &document.sections[0].page;
    assert_eq!([page.width, page.height, page.margins.top], [21_000, 29_700, 3000].map(hundredths));
}

#[test]
fn looks_of_letters_in_an_older_file() {
    let names: [(u16, &[u8]); 2] =
        [(1, b"\x82l\x82r \x83S\x83V\x83b\x83N"), (2, b"\xbc\xbd\xc3\xd1\xba\xde\xbc\xaf\xb8")];
    let settings = [old::settings(), old::fonts(&names, 1)].concat();
    let looks: [[u8; 4]; 10] = [
        [0; 4],
        [0x10, 0, 0, 0],
        [0x40, 0, 0, 0],
        [0x80, 0, 0, 0],
        [0x20, 0, 0, 0],
        [0, 0, 5, 0],
        [0, 0, 0x40, 0],
        [0, 0, 0, 1],
        [0, 0, 0, 0x10],
        [0, 0, 0x30, 0x17],
    ];
    // Then the font, the size, and the forms of letters.
    let text = [
        b"abcdefghij",
        &b"\x11\x01\x00K\x11\x02\x00K\x12\xc8\x80L\x12\x22\x00M\x12\x11\x00N\x12\x11\x01O"[..],
        END,
    ];
    let mut parts = vec![(SETTINGS, settings), (TEXT, text.concat())];
    parts.extend(old::looks(&looks.map(|look| (look, 1))));
    let document = whole(&old::file(2, b"", &parts));
    let paragraph = only(&document);
    assert_eq!(inlines(&paragraph.inlines), "abcdefghijKKLMNO");
    let props: Vec<_> = paragraph.inlines.iter().map(|inline| &inline.props).collect();
    assert!(props[0].is_empty());
    assert_eq!(props[1].bold, Some(true));
    assert_eq!(props[2].italic, Some(true));
    assert_eq!(props[3].outline, Some(true));
    assert_eq!([props[4].color, props[4].background], [Some(rgb(255, 255, 255)), Some(rgb(0, 0, 0))]);
    assert_eq!(props[5].color, Some(rgb(255, 0, 0)));
    assert_eq!(props[6].strike, Some(Strike::Single));
    assert_eq!(props[7].underline, Some(Underline::Single));
    assert_eq!(props[8].background, Some(rgb(0xd9, 0xd9, 0xd9)));
    assert_eq!([props[9].background, props[9].color], [Some(rgb(0, 0, 255)), None]);
    assert_eq!(props[9].underline, Some(Underline::Double));
    // The second is one that only the program had.
    assert_eq!(props[10].font.as_deref(), Some("ＭＳ ゴシック"));
    assert_eq!(props[11].font.as_deref(), Some("ＭＳ ゴシック"));
    assert_eq!(props[12].size, Some(fortieths(200)));
    assert_eq!(props[13].size, Some(Length::points(21)));
    assert_eq!([props[14].position, props[15].position], [Some(Position::Sub), Some(Position::Super)]);
    assert_eq!(document.default_chars.font.as_deref(), Some("ＭＳ ゴシック"));
}

#[test]
fn forms_of_letters_in_versions_3_and_4() {
    let text = lines(&[b"a\x1d\x0aB\x1d\x14C\x1d\x15D"]);
    let parts = [(SETTINGS, row_of_numbers()), (LOOKS, vec![0; 2]), (TEXT, text)];
    let document = whole(&old::file(1, b"", &parts));
    let paragraph = only(&document);
    assert_eq!(inlines(&paragraph.inlines), "aBCD");
    let props: Vec<_> = paragraph.inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!(props[1].size, Some(Length::points(19)));
    assert_eq!([props[2].position, props[3].position], [Some(Position::Sub), Some(Position::Super)]);
}

#[test]
fn signs_that_other_programs_do_not_have() {
    let text = lines(&[b"\x1c\xf5\x4b\x1c\xf6\x6d\x1c\xf8\xb0", b"a\x86\xae\x86\xa2\x86\xb2b"]);
    assert_eq!(main_text(&whole(&old::plain(&text))), ["㊞✓Ⓒ", "a┌─┐b"]);
    let (document, lost) = lossy(&old::plain(&lines(&[b"\x1c\xf5\x60"])));
    assert_eq!(main_text(&document), ["\u{fffd}"]);
    assert_eq!(lost, [(What::Character, How::Replaced, 1)]);
}

#[test]
fn lines_of_an_older_file() {
    let before = |kind, data: &[u8]| old::before(&[(kind, data)]);
    let text = lines(&[
        &[before(12, &[2]), b"middle".to_vec()].concat(),
        &[before(12, &[3]), b"right".to_vec()].concat(),
        &[before(5, &[4, 2]), b"in".to_vec()].concat(),
        // Two thirds of the usual, and a measure of its own.
        &[before(4, &[0, 7, 5, 0]), b"close".to_vec()].concat(),
        &[before(4, &[0, 7, 0x90, 0x81]), b"far".to_vec()].concat(),
    ]);
    let text = [&text[..], b"end\xfe\x42next", END].concat();
    let document = whole(&old::plain(&text));
    assert_eq!(main_text(&document), ["middle", "right", "in", "close", "far", "end", "next"]);
    let props: Vec<_> = blocks(&document).iter().map(|block| &paragraph(block).props).collect();
    assert_eq!([props[0].alignment, props[1].alignment], [Some(Alignment::Center), Some(Alignment::Right)]);
    assert_eq!([props[2].left, props[2].first_line], [Some(fortieths(160)); 2]);
    assert_eq!(props[3].line_spacing, Some(LineSpacing::Exactly(fortieths(148))));
    assert_eq!(props[4].line_spacing, Some(LineSpacing::Exactly(fortieths(400))));
    assert_eq!([props[5].page_break_before, props[6].page_break_before], [None, Some(true)]);

    let (document, lost) = lossy(&old::plain(&lines(&[&[before(10, &[1]), b"a remark".to_vec()].concat()])));
    assert_eq!(main_text(&document), ["a remark"]);
    assert_eq!(lost, [(What::Comment, How::Replaced, 1)]);
}

/// Rules as signs: each letter is one half letter wide.
fn drawn(line: &str) -> Vec<u8> {
    let sign = |letter| match letter {
        '┌' => 0x25,
        '─' => 0x2c,
        '┬' => 0x2d,
        '┐' => 0x29,
        '│' => 0x23,
        '├' => 0x27,
        '┤' => 0x2b,
        '┴' => 0x2e,
        '└' => 0x26,
        '┘' => 0x2a,
        _ => 0,
    };
    let one = |letter: char| match sign(letter) {
        0 => vec![letter as u8],
        sign => vec![0xfd, sign],
    };
    [line.chars().flat_map(one).collect(), ROW.to_vec()].concat()
}

#[test]
fn tables_of_rules() {
    let rows = [
        "┌───┬───┐",
        "│ab │   │",
        "│c  │  d│",
        "├───┤   │",
        "│e  │f  │",
        "├───┴───┤",
        "│   g   │",
        "└───────┘",
    ];
    let text: Vec<u8> = rows.iter().flat_map(|row| drawn(row)).collect();
    let text = [&lines(&[b"before"])[..], &text, &lines(&[b"after"])].concat();
    let document = whole(&old::plain(&text));
    assert_eq!(main_text(&document), ["before", "[ab/c|/  d/f||e|||   g]", "after"]);
    let table = table(&blocks(&document)[1]);
    let cells = |row: usize| table.rows[row].cells.iter();
    assert_eq!(cells(0).map(|cell| cell.width).collect::<Vec<_>>(), [fortieths(320); 2]);
    assert_eq!(cells(2).map(|cell| cell.width).collect::<Vec<_>>(), [fortieths(640)]);
    assert_eq!(cells(0).map(|cell| cell.join).collect::<Vec<_>>(), [CellJoin::None, CellJoin::First]);
    assert_eq!(cells(1).map(|cell| cell.join).collect::<Vec<_>>(), [CellJoin::None, CellJoin::WithAbove]);
    let border = table.rows[0].cells[0].borders.top.unwrap();
    assert_eq!((border.kind, border.color), (BorderKind::Single, Color::Auto));
    assert!(cells(0).all(|cell| cell.borders.left.is_some() && cell.borders.right.is_some()));
}

#[test]
fn rules_with_looks() {
    // Down, up, right and left: a thick red one goes down, and double ones across.
    let looks = [([0x53, 0, 0x07, 0x07], 18), ([0x53, 0x53, 0, 0], 2), ([0; 4], 6), ([0x53, 0x53, 0, 0], 2)];
    let text = [drawn("┌──────┐"), drawn("│  ab  │")].concat();
    let mut parts = vec![(SETTINGS, old::settings()), (TEXT, text)];
    parts.extend(old::looks(&looks));
    let document = whole(&old::file(3, b"", &parts));
    let cell = &table(&blocks(&document)[0]).rows[0].cells[0];
    let [top, left] = [cell.borders.top.unwrap(), cell.borders.left.unwrap()];
    assert_eq!((top.kind, top.color), (BorderKind::Double, Color::Auto));
    assert_eq!((left.kind, left.color), (BorderKind::Single, rgb(255, 0, 0)));
    assert!(left.width > top.width && cell.borders.bottom.is_none());
}

#[test]
fn rules_between_lines_and_below_a_paragraph() {
    // The lines are close to each other, and the rules are said with the line above them.
    let below = |signs: &str| {
        let signs: Vec<u8> =
            drawn(signs)[..].chunks(2).map(|pair| if pair[0] == 0xfd { pair[1] } else { b' ' }).collect();
        old::before(&[(0, &[1]), (1, &[6]), (2, &signs[..signs.len() - 1])])
    };
    let text = [
        [below("┌──────┐"), b"above".to_vec(), ROW.to_vec()].concat(),
        [below("└──────┘"), drawn("│ab    │")].concat(),
    ];
    let document = whole(&old::plain(&text.concat()));
    assert_eq!(main_text(&document), ["[above||ab]", ""]);
    let cell = &table(&blocks(&document)[0]).rows[1].cells[0];
    assert!(cell.borders.top.is_some() && cell.borders.bottom.is_some());

    // Without any up or down it is a border of the paragraph.
    let document = whole(&old::plain(&drawn("────")));
    let props = &only(&document).props;
    assert!(props.borders.as_ref().unwrap().sides.bottom.is_some());
    assert_eq!([props.left, props.right], [Some(Length::ZERO), Some(fortieths(6400 - 320))]);
}

#[test]
fn fields_of_an_older_file() {
    let button =
        [&[34, 0][..], &[0; 18], &[0xff, 0xff, 6, 0, 2, 0], b"Mac\0", &old::shown(6, b"[Go]  ")].concat();
    let note = |number: u8| old::field(5, 2, &[&[14, 0][..], &[0; 18], &[number, 0, 0, 0], &[0; 4]].concat());
    let spread = [&[7, 0, 8, 7, 0, 0][..], &old::shown(10, b"wide")].concat();
    let text = [
        &old::field(4, 10, &spread)[..],
        b"a",
        &note(3),
        b"b",
        END,
        &old::field(7, 6, &button),
        &old::field(1, 0, &[0; 24]),
        &old::field(0, 0, &[0; 6]),
        b"c",
        END,
    ];
    let notes = [&[0; 4][..], &note(3), b"The note", END, b"more\xfe\x49"].concat();
    let mut parts =
        vec![(SETTINGS, old::settings()), (TEXT, text.concat()), (FRAMES, old::record(0x4022, &notes))];
    let (document, lost) = lossy(&old::file(2, b"", &parts));
    assert_eq!(main_text(&document), ["widea[note 0]b", "[Go]  c"]);
    assert_eq!(texts(&document.notes[0].blocks), ["The note", "more"]);
    let expected = [
        (What::CharacterFormat, How::Dropped, 1),
        (What::Object, How::Dropped, 1),
        (What::Object, How::Replaced, 1),
        (What::Own, How::Dropped, 1),
    ];
    assert_eq!(lost, expected);

    parts = vec![(SETTINGS, old::settings()), (TEXT, lines(&[b"a"])), (DRAWING, vec![1]), (MACROS, vec![1])];
    parts.push((RUNS, Vec::new()));
    let (_, lost) = lossy(&old::file(2, b"", &parts));
    assert_eq!(lost, [(What::Object, How::Dropped, 1), (What::Own, How::Dropped, 1)]);
}

#[test]
fn a_file_that_ends_too_soon() {
    let long = b"word ".repeat(400);
    let data = old::plain(&[&long[..], END].concat());
    // The last blocks are the first of the text.
    let (_, lost) = lossy(&data[..data.len() - 512]);
    assert_eq!(lost, [(What::Damage, How::Dropped, 1)]);
}

#[test]
fn looks_of_letters_in_a_newer_file() {
    let fonts = new::fonts(&[(7, "ＭＳ ゴシック", 400, false), (8, "Arial", 700, true)]);
    let changes: [new::Change<'_>; 7] = [
        (1, &[(3, &[0, 8])]),
        (0, &[(3, &[0, 7]), (2, &[2, 0xc2])]),
        (0, &[(2, &[1, 0x72]), (0x14, &[0x84, 0, 0, 0])]),
        (0, &[(0x14, &[0x80, 0, 0, 0x10]), (0x0d, &[0, 1])]),
        (0, &[(0x14, &[0x80, 0, 0, 0]), (0x0f, &[0, 0, 0x80, 0xff])]),
        (0, &[(0x0f, &[0xff; 4]), (0x14, &[0x80, 0, 0x0c, 0]), (4, &[50]), (5, &[50])]),
        (0, &[(0x14, &[0x80, 0, 0, 0]), (4, &[200]), (5, &[200])]),
    ];
    let text = new::text(&new::units("abcdefgh\n"), &changes);
    let document = whole(&new::file(&[("Font", fonts), ("DocumentText", new::blocks(&[(0, text)]))]));
    assert_eq!(document.default_chars.font.as_deref(), Some("ＭＳ ゴシック"));
    let paragraph = only(&document);
    let props: Vec<_> = paragraph.inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!(props.len(), 8);
    assert_eq!(
        (props[1].font.as_deref(), props[1].bold, props[1].italic),
        (Some("Arial"), Some(true), Some(true))
    );
    assert_eq!((props[2].bold, props[2].size), (None, Some(Length::points(20))));
    assert_eq!(props[3].bold, Some(true));
    assert_eq!(props[4].underline, Some(Underline::Single));
    assert_eq!(props[5].color, Some(rgb(255, 128, 0)));
    assert_eq!((props[6].position, props[6].size.is_some()), (Some(Position::Super), true));
    assert_eq!((props[7].position, props[7].size), (None, Some(Length::points(21))));
}

#[test]
fn paragraphs_of_a_newer_file() {
    let own = [
        [new::before(&[(0x24, &[1, 0])]), new::units("middle\n")].concat(),
        [new::before(&[(0x24, &[2, 0]), (0x26, &[0, 2, 0, 4, 0])]), new::units("right\n")].concat(),
        [new::before(&[(0x20, &[0, 0, 0x8000 + 1000, 0])]), new::units("far\u{c}")].concat(),
        new::units("\u{29e3d}\t.\u{8d}\n"),
    ];
    let document = whole(&new::plain(&own.concat()));
    assert_eq!(main_text(&document), ["middle", "right", "far", "\u{29e3d}→.ℓ"]);
    let props: Vec<_> = blocks(&document).iter().map(|block| &paragraph(block).props).collect();
    assert_eq!([props[0].alignment, props[1].alignment], [Some(Alignment::Center), Some(Alignment::Right)]);
    assert_eq!([props[1].left, props[1].first_line], [Some(hundredths(400)); 2]);
    assert_eq!(props[2].line_spacing, Some(LineSpacing::Exactly(hundredths(1000))));
    assert_eq!(props[3].page_break_before, Some(true));

    let own = [new::before(&[(0x2a, &[1]), (0x50, &[1])]), new::mark(9, &[0], false), new::units("a\n")];
    let (document, lost) = lossy(&new::plain(&own.concat()));
    assert_eq!(main_text(&document), ["a"]);
    let expected = [
        (What::ParagraphFormat, How::Dropped, 1),
        (What::Style, How::Dropped, 1),
        (What::Unknown, How::Dropped, 1),
    ];
    assert_eq!(lost, expected);
}

#[test]
fn tables_of_a_newer_file() {
    /// Up and down, and the line below.
    const UP: u16 = 3;
    const BELOW: u16 = 8;
    let stretch = |from: u16, to: u16, text: &str| {
        [new::mark(0x30, &[0, from, to], false), new::units(text), vec![0x0a]].concat()
    };
    let own = [
        new::units("before\n"),
        [new::before(&[(0x8f, &[17, BELOW, 15])]), vec![0x0a, 0x0e]].concat(),
        [
            new::before(&[(0x8f, &[17, UP | BELOW, 0, BELOW, 6, UP | BELOW, 0, BELOW, 6, UP, 0])]),
            stretch(1, 8, "a"),
            stretch(9, 16, "b"),
            vec![0x0e],
        ]
        .concat(),
        new::units("after\n"),
    ];
    let document = whole(&new::plain(&own.concat()));
    assert_eq!(main_text(&document)[0], "before");
    let table = table(&blocks(&document)[1]);
    let row = table.rows.last().unwrap();
    assert_eq!(texts(&row.cells[0].blocks), ["a"]);
    assert_eq!(texts(&row.cells[1].blocks), ["b"]);
    for cell in &row.cells {
        let sides = &cell.borders;
        assert!([sides.top, sides.right, sides.bottom, sides.left].iter().all(Option::is_some));
        assert_eq!(cell.width, hundredths(800));
    }
}

#[test]
fn fields_of_a_newer_file() {
    let own = [
        new::field(0x48, &[(0, "here"), (2, "http://example.com/")]),
        new::units(" "),
        new::field(0x48, &[(0, "me@example.com")]),
        new::units(" "),
        new::field(0x35, &[(0, "1"), (1, "%P")]),
        new::units("\n"),
    ];
    let document = whole(&new::plain(&own.concat()));
    let expected = "<http://example.com/|here> <mailto:me@example.com|me@example.com> #";
    assert_eq!(main_text(&document), [expected]);

    let own = [
        new::field(0x0a, &[(0, "1.")]),
        new::field(0x22, &[(0, "Go")]),
        new::field(0x07, &[(0, "wide")]),
        new::field(0x30, &[(0, "\u{2}")]),
        new::units("\n"),
    ];
    let (document, lost) = lossy(&new::plain(&own.concat()));
    assert_eq!(main_text(&document), ["1.Gowide"]);
    let expected = [
        (What::CharacterFormat, How::Dropped, 1),
        (What::Field, How::Replaced, 1),
        (What::Object, How::Dropped, 1),
        (What::Object, How::Replaced, 1),
    ];
    assert_eq!(lost, expected);
}

#[test]
fn what_stands_in_other_streams() {
    let text = |text: &str| new::text(&new::units(text), &[]);
    let gif = [&b"GIF89a\x10\0\x08\0"[..], &[0; 30]].concat();
    let info: [(u32, &[u8]); 3] =
        [(2, b"\x93\xfa\x8bL"), (4, b"Me"), (6, b"\x88\xea\x91\xbe\x98Y\x95\xb6\x8f\x91")];
    let streams = [
        ("DocumentText", new::blocks(&[(0, text("main\n"))])),
        ("Header", new::blocks(&[(0, text("- ? -")), (1, text("top\n"))])),
        ("LayoutBoxText", new::blocks(&[(0, text("in a frame\n")), (1, text("\n"))])),
        ("\u{5}SummaryInformation", new::info(&info)),
        ("EmbedItems/Embedding 2/Contents", new::picture(b"C:\\A.GIF", &gif)),
        ("EmbedItems/EmbeddingInfo", new::sizes(&[(1, [100, 100]), (2, [2000, 1000])])),
    ];
    let (document, lost) = lossy(&new::file(&streams));
    assert_eq!(main_text(&document), ["main", "in a frame", "[picture 0]"]);
    assert_eq!(texts(document.sections[0].headers.other.as_ref().unwrap()), ["top"]);
    assert_eq!([document.info.title.as_deref(), document.info.author.as_deref()], [Some("日記"), Some("Me")]);
    assert_eq!(document.info.comment, None);
    assert_eq!((document.pictures[0].kind, &document.pictures[0].data[..]), (PictureKind::Gif, &gif[..]));
    let InlineKind::Picture(placed) = &paragraph(&blocks(&document)[2]).inlines[0].kind else { panic!() };
    assert_eq!([placed.width, placed.height], [Some(hundredths(2000)), Some(hundredths(1000))]);
    assert_eq!(lost, [(What::Object, How::Approximated, 2)]);
}

#[test]
fn a_long_text_in_pieces() {
    let units = |text: &str| new::units(text).into_iter().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    let long = |all: &[u32]| all.iter().flat_map(|n| n.to_be_bytes()).collect::<Vec<u8>>();
    let list = [&b"QLSTV.01"[..], &long(&[2, 4, 1, 4, 2])].concat();
    let pieces = [(0, list), (1, units("one ")), (2, units("two\n"))];
    let document = whole(&new::file(&[("DocumentText", new::blocks(&pieces))]));
    assert_eq!(main_text(&document), ["one two"]);
}

#[test]
fn limits_hold() {
    let data = old::plain(&lines(&[&b"word ".repeat(300)]));
    let limits = Limits { memory: 2000, ..Limits::default() };
    assert!(matches!(open(&data, &limits), Err(Error::Limit(_))));
    let data = new::plain(&new::units(&"word ".repeat(3000)));
    let limits = Limits { work: 2000, ..Limits::default() };
    assert!(matches!(open(&data, &limits), Err(Error::Limit(_))));
}
