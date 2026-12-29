//! Works 5 and later for Windows: files made by hand, byte by byte, after what is known of the format.

mod made;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::{
    Alignment, Block, Border, BorderKind, Break, Capitals, CharProps, Document, FieldKind, InlineKind,
    LineSpacing, Lines, ParaProps, Paragraph, PictureKind, Position, RowHeight, Strike, StyleId, TabKind,
    TabLeader, TabStop, Table, Underline,
};
use docmeleon_works::Kind;
use docmeleon_works::windows::{File, Version, is_works, kind, open};
use made::later::V::{Byte, Bytes, Long, No, Yes};
use made::later::*;
use made::storage::ole;

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

fn text(paragraph: &Paragraph) -> String {
    let mut out = String::new();
    for inline in &paragraph.inlines {
        match &inline.kind {
            InlineKind::Text(text) => out.push_str(text),
            InlineKind::Tab => out.push('\t'),
            InlineKind::LineBreak => out.push('\n'),
            InlineKind::Break(Break::Page) => out.push('^'),
            InlineKind::Break(Break::Column) => out.push('|'),
            InlineKind::Picture(picture) => out.push_str(&format!("[picture {}]", picture.picture.0)),
            InlineKind::Field(field) => out.push_str(&format!("[{:?}]", field.kind)),
            other => panic!("{other:?}"),
        }
    }
    out
}

/// Texts of paragraphs, and those of a table with bars between the cells.
fn texts(blocks: &[Block]) -> Vec<String> {
    let of_cells = |table: &Table| {
        let cells = table.rows.iter().flat_map(|row| &row.cells);
        cells.map(|cell| texts(&cell.blocks).join("/")).collect::<Vec<_>>().join(" | ")
    };
    let of_block = |block: &Block| match block {
        Block::Paragraph(paragraph) => text(paragraph),
        Block::Table(table) => of_cells(table),
    };
    blocks.iter().map(of_block).collect()
}

fn paragraph(document: &Document, number: usize) -> &Paragraph {
    match &document.sections[0].blocks[number] {
        Block::Paragraph(paragraph) => paragraph,
        other => panic!("{other:?}"),
    }
}

fn told(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn points(n: i64) -> Option<Length> {
    Some(Length::points(n))
}

fn rgb(bytes: [u8; 3]) -> Color {
    Color::Rgb(Rgb::from_bytes(bytes))
}

/// A letter with this look, and what is told of it.
fn letter(look: Values<'_>) -> (CharProps, Vec<(What, How, u32)>) {
    let (document, losses) = read(&file(&[(&[], &[("x", look)])], PLAIN));
    (paragraph(&document, 0).inlines[0].props.clone(), told(&losses))
}

/// A paragraph that stands so, and what is told of it.
fn stand(stand: Values<'_>) -> (ParaProps, Vec<(What, How, u32)>) {
    let (document, losses) = read(&file(&[(stand, &[("x", &[])])], PLAIN));
    (paragraph(&document, 0).props.clone(), told(&losses))
}

#[test]
fn what_is_a_file_of_works() {
    for data in all() {
        assert_eq!(kind(&data), Some((Version::Later, Kind::Text)));
        assert_eq!(File::parse(&data).unwrap().to_bytes(), data);
    }
    let plain = stream(&[(&[], &[("x", &[])])], PLAIN);
    let as_first =
        |numbers: [u8; 4]| ole(&[("CONTENTS", [b"CHNKINK ", &numbers[..], &plain[12..]].concat())]);
    let first = as_first([4, 0, 7, 0]);
    assert_eq!(File::parse(&first).unwrap().version(), Version::First);
    assert_eq!(texts(&read(&first).0.sections[0].blocks), ["x"]);
    // Cards of an older program are put together the same way, but say all in another.
    let card = as_first([4, 0, 6, 0]);
    assert!(is_works(&card));
    assert_eq!(open(&card, &Limits::default()).err(), Some(Error::UnsupportedVersion));

    let sheet = ole(&[("WksSSWorkBook", vec![1]), ("Workbook", vec![2])]);
    assert_eq!(kind(&sheet), Some((Version::Later, Kind::Spreadsheet)));
    assert_eq!(File::parse(&sheet), Err(Error::NoText));
    for none in [ole(&[("CONTENTS", b"Quill96 ".to_vec())]), ole(&[("WordDocument", vec![0; 99])]), plain] {
        assert!(!is_works(&none));
        assert_eq!(File::parse(&none), Err(Error::NotThisFormat));
    }
}

#[test]
fn letters_look() {
    let plain = CharProps::default();
    let ok = |look: Values<'_>, expected: CharProps| assert_eq!(letter(look), (expected, vec![]));
    ok(&[], plain.clone());
    ok(
        &[(2, Yes), (3, No), (4, Yes), (5, Yes), (12, Long(9 * POINT)), (15, Byte(2))],
        CharProps {
            bold: Some(true),
            italic: Some(false),
            outline: Some(true),
            shadow: Some(true),
            size: points(9),
            position: Some(Position::Sub),
            ..plain.clone()
        },
    );
    ok(
        &[(16, Yes), (18, Long(0x413)), (20, Yes), (27, Long(POINT)), (30, Byte(11)), (46, Long(0xff_80_00))],
        CharProps {
            strike: Some(Strike::Single),
            language: Some("nl-NL".into()),
            capitals: Some(Capitals::All),
            spacing: points(1),
            underline: Some(Underline::Wave),
            color: Some(rgb([0, 0x80, 0xff])),
            ..plain.clone()
        },
    );
    // A list of fonts without the first one says nothing of Latin letters.
    ok(&[(36, Bytes(b"\x08\x18\x01\0"))], plain.clone());
    ok(
        &[(36, Bytes(b"\0\x18\x01\0")), (46, Long(0x4000_0000))],
        CharProps { font: Some("Arial".into()), color: Some(Color::Auto), ..plain.clone() },
    );
    assert_eq!(letter(&[(22, Yes)]), (plain.clone(), vec![(What::CharacterFormat, How::Dropped, 1)]));
    assert_eq!(letter(&[(36, Bytes(b"\0\x18\x09\0"))]), (plain, vec![(What::Font, How::Replaced, 1)]));
}

#[test]
fn paragraphs_stand() {
    let plain = ParaProps::default();
    let ok = |look: Values<'_>, expected: ParaProps| assert_eq!(stand(look), (expected, vec![]));
    ok(&[], plain.clone());
    ok(
        &[(4, Byte(3)), (12, Long(-POINT)), (13, Long(3 * POINT)), (14, Long(4 * POINT)), (24, Yes)],
        ParaProps {
            alignment: Some(Alignment::Justify),
            first_line: points(-1),
            left: points(3),
            right: points(4),
            keep_with_next: Some(true),
            ..plain.clone()
        },
    );
    ok(
        &[(18, Long(6 * POINT)), (19, Long(0)), (51, Byte(2)), (52, Long(1_828_801))],
        ParaProps {
            above: points(6),
            below: points(0),
            line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))),
            ..plain.clone()
        },
    );
    let stop = |at, kind, leader| TabStop { position: Length::points(at), kind, leader };
    let stops: Values<'_> = &[(0, Long(90 * POINT)), (8, Long(72 * POINT)), (9, Byte(3)), (10, Byte(b'.'))];
    ok(
        &[(50, V::Block(&[(39, Byte(2)), (40, V::Block(stops))]))],
        ParaProps {
            tabs: Some(vec![
                stop(72, TabKind::Decimal, TabLeader::Dots),
                stop(90, TabKind::Left, TabLeader::None),
            ]),
            ..plain.clone()
        },
    );
    // A tenth of black on white; and all of the colour in front.
    ok(
        &[(35, Long(0)), (36, Long(0xff_ff_ff)), (37, Byte(3))],
        ParaProps { background: Some(rgb([230, 230, 230])), ..plain.clone() },
    );
    ok(&[(35, Long(0xff)), (37, Byte(1))], ParaProps { background: Some(rgb([255, 0, 0])), ..plain.clone() });
    let (props, losses) =
        stand(&[(30, Byte(5)), (31, Long(0xff)), (32, Byte(3)), (33, Long(2 * POINT)), (34, Long(POINT))]);
    let line = Border { kind: BorderKind::Double, width: Length::points(2), color: rgb([255, 0, 0]) };
    let borders = props.borders.unwrap();
    assert_eq!((borders.sides.top, borders.sides.left), (Some(line), Some(line)));
    assert_eq!((borders.sides.bottom, borders.room.top, losses), (None, Length::points(1), vec![]));
    assert_eq!(stand(&[(23, Yes)]), (plain, vec![(What::ParagraphFormat, How::Dropped, 1)]));
}

#[test]
fn a_whole_document() {
    let (document, losses) = read(&all()[0]);
    let section = &document.sections[0];
    assert_eq!(
        texts(&section.blocks),
        [
            "[picture 1]",
            "One two\tthree",
            "A number",
            "The next",
            "\u{f061}\u{f0b7}^more",
            "[picture 0]",
            "a cell | ",
            "end",
            "a box",
        ]
    );
    assert_eq!(
        told(&losses),
        [
            (What::Picture, How::Approximated, 1),
            (What::Object, How::Approximated, 1),
            (What::Bookmark, How::Dropped, 1)
        ]
    );
    let page = &section.page;
    assert_eq!(
        (page.width, page.height, page.margins.left),
        (Length::points(595), Length::points(842), Length::points(50))
    );
    assert_eq!(
        (page.margins.right, page.header, page.footer),
        (Length::points(72), Length::points(30), Length::points(40))
    );
    assert_eq!(section.columns.count, 2);
    assert_eq!(texts(section.headers.other.as_ref().unwrap()), ["Page [PageNumber]"]);
    assert_eq!(texts(section.footers.other.as_ref().unwrap()), ["foot"]);

    let names: Vec<&str> = document.styles.iter().map(|style| &style.name[..]).collect();
    assert_eq!(names, ["Normal", "Heading 1", "My own"]);
    assert_eq!(document.styles[1].based_on, Some(StyleId(0)));
    assert_eq!(
        (document.styles[1].paras.outline_level, document.styles[1].chars.bold),
        (Some(1), Some(true))
    );
    assert_eq!(document.styles[0].chars.font.as_deref(), Some("Times New Roman"));
    assert_eq!(
        (paragraph(&document, 1).style, paragraph(&document, 2).style),
        (Some(StyleId(1)), Some(StyleId(0)))
    );

    let label = |number| {
        let label = paragraph(&document, number).label.as_ref().unwrap();
        let inlines = label.inlines.iter().map(|inline| match &inline.kind {
            InlineKind::Text(text) => &text[..],
            _ => "",
        });
        (inlines.collect::<String>(), label.item.unwrap().start)
    };
    assert_eq!((label(2), label(3)), (("1.".into(), Some(1)), ("2.".into(), None)));
    assert_eq!(label(4), ("\u{f0a7}".into(), None));

    let [in_text, on_page] = &document.pictures[..] else { panic!("{}", document.pictures.len()) };
    assert_eq!((on_page.kind, in_text.kind), (PictureKind::Wmf, PictureKind::Wmf));
    let InlineKind::Picture(placed) = &paragraph(&document, 5).inlines[0].kind else { panic!("no picture") };
    assert_eq!((placed.width, placed.height), (points(72), points(36)));

    let Block::Table(table) = &section.blocks[6] else { panic!("no table") };
    let row = &table.rows[0];
    assert_eq!((row.height, row.padding.left), (RowHeight::AtLeast(Length::points(20)), Length::points(5)));
    assert_eq!(
        row.cells.iter().map(|cell| cell.width).collect::<Vec<_>>(),
        [Length::points(144), Length::points(72)]
    );
    let line = Border { kind: BorderKind::Single, width: Length::points(1), color: rgb([255, 0, 0]) };
    assert_eq!((row.cells[0].borders.top, row.cells[0].borders.left), (Some(line), None));
    assert_eq!((row.cells[0].fill, row.cells[1].fill), (rgb([0, 0, 0]), Color::Auto));
}

/// The text of one piece with this look, as the document has it, and what is told of it.
fn piece(text: &str, look: Values<'_>) -> (String, Vec<(What, How, u32)>) {
    let (document, losses) = read(&file(&[(&[], &[(text, look)])], PLAIN));
    (texts(&document.sections[0].blocks).remove(0), told(&losses))
}

#[test]
fn characters_and_fields() {
    let all = "a\tb\nc\u{b}d\u{c}e\u{e}f\u{1e}g\u{1f}h €\u{1f600}";
    assert_eq!(piece(all, &[]), ("a\tb\nc\nd^e|f\u{2011}g\u{ad}h €\u{1f600}".to_owned(), vec![]));
    assert_eq!(piece("a\u{7f}\u{1}", &[]), ("a".to_owned(), vec![(What::Character, How::Dropped, 2)]));
    let field = |kind: i32| piece("*", &[(0, Byte(5)), (34, Long(kind))]);
    assert_eq!(field(-1), ("[PageNumber]".to_owned(), vec![]));
    assert_eq!(field(-4), ("[Date]".to_owned(), vec![]));
    assert_eq!(field(-5), (format!("[{:?}]", FieldKind::Time), vec![]));
    let with_form = piece("*", &[(0, Byte(5)), (34, Long(-4)), (35, Byte(0x87))]);
    assert_eq!(with_form, ("[Date]".to_owned(), vec![(What::Field, How::Approximated, 1)]));
    assert_eq!(field(-9), (String::new(), vec![(What::Field, How::Dropped, 1)]));
}

#[test]
fn what_points_at_nothing_is_told() {
    // The same text, without the parts that say what stands in it: only the letters are left.
    let (document, losses) = read(&all()[1]);
    let blocks = texts(&document.sections[0].blocks);
    assert_eq!((blocks.len(), &blocks[4][..]), (10, "end"));
    assert_eq!(told(&losses), [(What::Object, How::Dropped, 2)]);
    // And the parts without their texts.
    let (document, losses) = read(&all()[2]);
    assert_eq!(texts(&document.sections[0].blocks), ["[picture 0]", "One two\tthree"]);
    let told = told(&losses);
    assert!(told.contains(&(What::Table, How::Dropped, 1)), "{told:?}");
}

#[test]
fn words_that_are_drawn_become_text() {
    let drawn = b"\x08\0WordArt \x02\x08\0Get\r\nweH\x05\0Arial\0\0".to_vec();
    let objects = places(&[3, 4], &[&[(0, Byte(2)), (3, Long(5))]]);
    let one = |drawn: Vec<u8>| {
        let extra = Extra {
            parts: &[(b"EOBJ", 0, objects.clone())],
            streams: &[("Object 5/UWAOleObjData", drawn)],
            ..PLAIN
        };
        let (document, losses) =
            read(&file(&[(&[], &[("abc", &[]), ("*", &[(0, Byte(2))]), ("d", &[])])], extra));
        let fonts = paragraph(&document, 0).inlines.iter().map(|inline| inline.props.font.clone());
        (texts(&document.sections[0].blocks).remove(0), fonts.collect::<Vec<_>>(), told(&losses))
    };
    let arial = || Some("Arial".into());
    assert_eq!(
        one(drawn.clone()),
        (
            "abcGet\nweHd".to_owned(),
            vec![None, arial(), arial(), arial(), None],
            vec![(What::Object, How::Approximated, 1)]
        )
    );
    let cut = drawn[..17].to_vec();
    assert_eq!(one(cut), ("abcd".to_owned(), vec![None], vec![(What::Object, How::Dropped, 1)]));
}
