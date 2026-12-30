//! Files that are made here, and the documents in them.

mod make;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_geowrite::{File, Kind, is_geowrite, open};
use docmeleon_text::{
    Alignment, Block, BorderKind, Break, Capitals, Document, FieldKind, InlineKind, LineSpacing, Lines,
    Paragraph, Position, Strike, StyleId, StyleKind, TabKind, TabLeader, Underline,
};

use make::commodore::{self as disc, Disc};
use make::old::{self, BAND, Object, Old, TEXT};
use make::{
    Beside, Made, Master, Short, bytes, char_look, para_look, picture, rows, section, style, variable, words,
};

fn read(made: &Made) -> (Document, Losses) {
    open(&made.file(), &Limits::default()).unwrap()
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    blocks
        .iter()
        .map(|block| match block {
            Block::Paragraph(paragraph) => paragraph,
            Block::Table(_) => panic!("there are no tables"),
        })
        .collect()
}

/// The text of a paragraph, with other signs for what is not text.
fn text(paragraph: &Paragraph) -> String {
    let inlines = paragraph.inlines.iter().map(|inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "\t".into(),
        InlineKind::Break(Break::Column) => "|".into(),
        InlineKind::Field(field) => match &field.kind {
            FieldKind::Word(word) => format!("{{{word}}}"),
            kind => format!("{{{kind:?}}}"),
        },
        kind => panic!("{kind:?}"),
    });
    inlines.collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).into_iter().map(text).collect()
}

fn count(losses: &Losses, what: What, how: How) -> u32 {
    losses.iter().find(|loss| (loss.what, loss.how) == (what, how)).map_or(0, |loss| loss.count)
}

#[test]
fn words_and_letters() {
    let mut made = Made::new(b"Gr\x9f\xa7e\tan \xd2alle\xd3\ra\x1bb\x1cc\x1dd\x1ee\x1ff\x19g\xf0\xde\xdf\r");
    // The text goes over blocks.
    made.in_each = 7;
    let (document, losses) = read(&made);
    let expected = ["Grüße\tan “alle”", "a\u{2009}b\u{2002}c\u{2003}d\u{2011}e\u{ad}fg\u{fffd}ýÝ", ""];
    assert_eq!(texts(&document.sections[0].blocks), expected);
    assert_eq!(document.info.title.as_deref(), Some("Test•"));
    assert_eq!(document.default_chars.font.as_deref(), Some("Times New Roman"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(document.default_tab, Some(Length::points(36)));
    assert_eq!(count(&losses, What::Character, How::Replaced), 1);
    assert_eq!(count(&losses, What::Font, How::Replaced), 2);
}

#[test]
fn looks_of_letters() {
    let mut made = Made::new(b"plain bold colored x");
    made.chars = vec![(0, 0), (6, 1), (11, 2), (19, 3)];
    let mut colored = char_look(0, 0x1235, 10, 0x08);
    colored[7] = 0x80;
    // Red, spread by 64 of 256 parts, in capitals, on yellow of which the half is paper.
    colored[11..13].copy_from_slice(&[12, 0]);
    colored[15] = 64;
    colored[19..21].copy_from_slice(&0x1100_u16.to_le_bytes());
    colored[24..29].copy_from_slice(&[255, 0x80, 255, 0, 57]);
    let mut wide = char_look(0, 0x1802, 12, 0x02);
    wide[18] = 150;
    made.char_looks.extend([char_look(0, 0x1200, 12, 0x71), colored, wide]);
    let (document, losses) = read(&made);
    let paragraph = paragraphs(&document.sections[0].blocks)[0];
    let [plain, bold, colored, sign] = &paragraph.inlines[..] else { panic!("{paragraph:?}") };
    assert!(plain.props.is_empty());
    assert_eq!(
        (bold.props.bold, bold.props.italic, bold.props.outline),
        (Some(true), Some(true), Some(true))
    );
    assert_eq!((bold.props.underline, bold.props.font.as_deref()), (Some(Underline::Single), Some("Arial")));
    assert_eq!(bold.props.size, None);
    let props = &colored.props;
    assert_eq!((props.position, props.capitals), (Some(Position::Super), Some(Capitals::All)));
    assert_eq!((props.font.as_deref(), props.size), (Some("Stone Sans"), Some(Length::twips(210))));
    assert_eq!(props.spacing, Some(Length::twips(210).scaled(1, 4)));
    assert_eq!(props.color, Some(Color::Rgb(Rgb::from_bytes([255, 85, 85]))));
    assert_eq!(props.background, Some(Color::Rgb(Rgb::from_bytes([255, 255, 128]))));
    assert_eq!(sign.kind, InlineKind::Text("\u{f078}".into()));
    assert_eq!(
        (sign.props.strike, sign.props.font.as_deref()),
        (Some(Strike::Single), Some("Zapf Dingbats"))
    );
    assert_eq!(count(&losses, What::CharacterFormat, How::Dropped), 1);
    let names: Vec<&str> = document.fonts.iter().map(|font| &*font.name).collect();
    assert_eq!(names, ["Stone Sans"]);
}

#[test]
fn looks_of_paragraphs() {
    let mut made = Made::new(b"a\tb\r1\t2\r3\t4,5\rc");
    made.paras = vec![(0, 1), (4, 2), (8, 2), (14, 3)];
    let inch = 72 * 8_u16;
    let tab = |at: u16, bits: u8, line: u8, anchor: u8| {
        let [low, high] = at.to_le_bytes();
        [low, high, bits, 25, line, 8, anchor, 0]
    };
    let tabs = [tab(inch, 2 | 1 << 2, 0, b'.'), tab(2 * inch, 1, 8, b'.')];
    let mut first = para_look(0, 0xf810, &tabs);
    // Edges, a color for them, and the margins.
    first[5..11].copy_from_slice(&[0, 0xd8, 4, 0, 0, 0]);
    first[13..27].copy_from_slice(&words(&[inch, 8, inch / 2, 0x0180, 0, 24, 40]));
    first[27..31].copy_from_slice(&[14, 0, 0, 0]);
    first[36] = 25;
    let numbers = para_look(0, 0x4000, &[tab(inch, 3, 0, b',')]);
    let mut last = para_look(0, 0x8020, &[]);
    last[21..23].copy_from_slice(&words(&[100]));
    made.para_looks.extend([first, numbers, last]);
    let (document, losses) = read(&made);
    let all = paragraphs(&document.sections[0].blocks);
    let props = &all[0].props;
    assert_eq!(props.alignment, Some(Alignment::Justify));
    assert_eq!((props.left, props.first_line), (Some(Length::points(72)), Some(Length::points(-36))));
    assert_eq!((props.right, props.above), (Some(Length::points(1)), Some(Length::points(3))));
    assert_eq!(props.below, Some(Length::points(5)));
    assert_eq!(props.line_spacing, Some(LineSpacing::Multiple(Lines::new(3, 2))));
    assert_eq!((props.keep_with_next, props.keep_together), (Some(true), Some(true)));
    assert_eq!((props.hyphenation, props.widow_control), (Some(true), Some(true)));
    assert_eq!(props.background, Some(Color::Rgb(Rgb::from_bytes([255, 255, 85]))));
    let borders = props.borders.unwrap();
    let left = borders.sides.left.unwrap();
    assert_eq!((left.kind, left.width), (BorderKind::Double, Length::points(1)));
    assert_eq!(left.color, Color::Rgb(Rgb::from_bytes([170, 0, 0])));
    assert_eq!(
        (borders.sides.right, borders.sides.top, borders.sides.bottom),
        (None, Some(left), Some(left))
    );
    assert_eq!((borders.between, borders.room.left), (None, Length::points(2)));
    let tabs: Vec<_> = props
        .tabs
        .iter()
        .flatten()
        .map(|tab| (tab.position.in_units(docmeleon_core::Unit::POINT), tab.kind))
        .collect();
    assert_eq!(tabs, [(72, TabKind::Right), (143, TabKind::Bar), (144, TabKind::Center)]);
    assert_eq!(props.tabs.as_ref().unwrap()[0].leader, TabLeader::Dots);
    // A number without the letter that is to stand at the stop ends there.
    let kind = |n: usize| all[n].props.tabs.as_ref().unwrap()[0].kind;
    assert_eq!((kind(1), kind(2)), (TabKind::Right, TabKind::Decimal));
    assert_eq!(all[3].props.alignment, Some(Alignment::Center));
    assert_eq!(all[3].props.line_spacing, Some(LineSpacing::Exactly(Length::twips(250))));
    assert_eq!(count(&losses, What::ParagraphFormat, How::Dropped), 1);
}

#[test]
fn tab_stops_that_are_further_apart() {
    let mut made = Made::new(b"a\tb\rc");
    made.paras = vec![(0, 1)];
    let mut far = para_look(0, 0, &[]);
    far[41..43].copy_from_slice(&words(&[200 * 8]));
    made.para_looks.push(far);
    let (document, _) = read(&made);
    let all = paragraphs(&document.sections[0].blocks);
    let places: Vec<Length> = all[0].props.tabs.iter().flatten().map(|tab| tab.position).collect();
    assert_eq!(places, [200, 400, 600].map(Length::points));
    assert_eq!(all[1].props.tabs, None);
}

#[test]
fn styles_and_what_differs_from_them() {
    let mut made = Made::new(b"Head\rtext with code");
    made.chars = vec![(0, 1), (4, 0), (15, 2)];
    made.paras = vec![(0, 1), (5, 0)];
    made.char_looks.extend([char_look(1, 0x1000, 18, 0x20), char_look(3, 0x1a00, 10, 0)]);
    made.para_looks.push(para_look(1, 0x8000, &[]));
    made.styles.extend([
        style(0, 0, 1, 1, b"Head"),
        // A place that is free.
        bytes(40, &[(0, &[2, 0, 0xff])]),
        style(0, 0x8000, 2, 0, b"Code"),
    ]);
    let (document, _) = read(&made);
    let names: Vec<_> =
        document.styles.iter().map(|style| (&style.name[..], style.kind, style.based_on)).collect();
    let expected = [
        ("Normal", StyleKind::Paragraph, None),
        ("Head", StyleKind::Paragraph, Some(StyleId(0))),
        ("Code", StyleKind::Character, None),
    ];
    assert_eq!(names, expected);
    assert!(document.styles[0].chars.is_empty() && document.styles[0].paras.is_empty());
    assert_eq!(document.styles[1].chars.size, Some(Length::points(18)));
    assert_eq!(document.styles[1].paras.alignment, Some(Alignment::Center));
    assert_eq!(document.styles[2].chars.font.as_deref(), Some("Courier New"));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!((all[0].style, all[1].style), (Some(StyleId(1)), Some(StyleId(0))));
    assert!(all[0].props.is_empty() && all[0].inlines[0].props.is_empty());
    // The mark at the end of the first one is as in plain text.
    assert_eq!((all[0].mark.size, all[0].mark.bold), (Some(Length::points(12)), Some(false)));
    assert_eq!(all[1].inlines[1].style, Some(StyleId(2)));
    assert!(all[1].inlines[1].props.is_empty());
}

#[test]
fn pages_columns_and_sections() {
    let mut made = Made::new(b"one\r\x0ctwo\x0cthree\r\x0bfour\x0cfive\x0b");
    made.sections = [(0, 1, 1), (0x8000, 1, 2), (0, 7, 1)]
        .map(|(flags, first, columns)| (section(flags, first, columns), vec![Master::default()]))
        .into();
    // The second section of the file has no letters.
    made.parts = vec![(5, 0, 18), (4, 0, 810), (7, 0, 1602), (10, 2, 2394), (1, 1, 3186)];
    let (document, _) = read(&made);
    let all: Vec<_> = document.sections.iter().map(|section| texts(&section.blocks)).collect();
    assert_eq!(all, [vec!["one", "two", "three"], vec!["four", "five"], vec![""]]);
    let breaks = |n: usize| -> Vec<bool> {
        let all = paragraphs(&document.sections[n].blocks);
        all.into_iter().map(|paragraph| paragraph.props.page_break_before == Some(true)).collect()
    };
    assert_eq!((breaks(0), breaks(1)), (vec![false, true, true], vec![false, true]));
    let firsts: Vec<_> = document.sections.iter().map(|section| section.first_page).collect();
    assert_eq!(firsts, [None, Some(7), None]);
    let counts: Vec<_> = document.sections.iter().map(|section| section.columns.count).collect();
    assert_eq!(counts, [1, 1, 2]);
    let page = document.sections[0].page;
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    let sides = [page.margins.left, page.margins.top, page.margins.right, page.margins.bottom];
    assert_eq!(sides, [72, 73, 74, 75].map(Length::points));
    assert_eq!(document.sections[0].columns.gap, Length::points(9));
}

#[test]
fn columns_that_were_moved() {
    let mut made = Made::new(b"one\r\x0ctwo\x0cthree\x0cfour");
    made.sections = vec![(section(0, 1, 2), vec![Master::default()])];
    made.parts = vec![(5, 0, 73), (4, 0, 73), (6, 0, 865), (5, 0, 865)];
    let look = |columns: &[[u16; 2]]| {
        let section = &read(&Made { columns: columns.to_vec(), ..made_again(&made) }).0.sections[0];
        let wide: Vec<_> = section.columns.uneven.iter().map(|column| (column.width, column.gap)).collect();
        (section.page.margins.left, section.page.margins.right, section.columns.gap, wide)
    };
    let points = Length::points;
    // As the section says it: 466 points wide with 9 between the columns.
    let usual = (points(72), points(74), points(9), vec![]);
    assert_eq!(look(&[[72, 229], [309, 229], [72, 229], [310, 228]]), usual);
    // A narrow one and a wide one on each page.
    let uneven = vec![(points(100), points(20)), (points(300), Length::ZERO)];
    let moved = (points(50), points(142), points(20), uneven);
    assert_eq!(look(&[[50, 100], [170, 300], [51, 100], [170, 299]]), moved);
    // Both as wide, further apart.
    let further = (points(72), points(140), points(40), vec![]);
    assert_eq!(look(&[[72, 180], [292, 180], [72, 180], [292, 180]]), further);
    // Put away in a corner, not on each page the same, or below each other.
    assert_eq!(look(&[[10, 40], [60, 90], [10, 40], [60, 90]]), usual);
    assert_eq!(look(&[[50, 100], [170, 300], [72, 229], [309, 229]]), usual);
    assert_eq!(look(&[[50, 229], [50, 229], [50, 229], [50, 229]]), usual);
    // Put anywhere, and wider than columns can be: one column, with new pages only where there was one.
    let columns = vec![[50, 400], [60, 440], [50, 400], [60, 440]];
    let (document, losses) = read(&Made { columns, ..made_again(&made) });
    let section = &document.sections[0];
    assert_eq!((section.columns.count, section.page.margins.left), (1, points(50)));
    assert_eq!(section.page.margins.right, points(112));
    assert_eq!(texts(&section.blocks), ["one", "two", "three", "four"]);
    let new_page = paragraphs(&section.blocks).into_iter().map(|own| own.props.page_break_before);
    assert_eq!(new_page.collect::<Vec<_>>(), [None, None, Some(true), None]);
    assert_eq!(count(&losses, What::Object, How::Approximated), 1);
}

/// The same once more, without what stands on its master pages.
fn made_again(made: &Made) -> Made {
    let sections =
        made.sections.iter().map(|(section, _)| (section.clone(), vec![Master::default()])).collect();
    Made { sections, parts: made.parts.clone(), ..Made::new(&made.text) }
}

#[test]
fn a_break_in_columns() {
    let mut made = Made::new(b"\x0c\x0cone\r\x0ctwo");
    made.sections = vec![(section(0, 1, 3), vec![Master::default()])];
    let (document, _) = read(&made);
    // Columns that are left empty stay so.
    assert_eq!(texts(&document.sections[0].blocks), ["", "|", "|one", "|two"]);
}

#[test]
fn fields_and_pictures() {
    let mut made = Made::new(b"\x1a\x1a\x1a\x1a\x1a\x1a\x1a\x1a\x1a\x1a\x1a");
    let mut stored = variable(9, 4);
    stored[24..28].copy_from_slice(&words(&[14 << 9 | 5 << 5 | 6, 0]));
    made.graphic_looks = vec![
        variable(0, 0),
        variable(0, 3),
        variable(1, 0),
        variable(2, 0),
        variable(4, 0),
        variable(5, 0),
        variable(6, 0),
        variable(7, 20),
        variable(8, 4),
        stored,
        // A picture.
        bytes(50, &[(0, &[1])]),
    ];
    made.graphics = (0..11).map(|n| (n, n as u16)).collect();
    let (document, losses) = read(&made);
    let paragraph = paragraphs(&document.sections[0].blocks)[0];
    let expected = "{PageNumber}{PAGE \\* ROMAN}{PageNumber}{PageCount}{SectionNumber}1\
        {CREATEDATE \\@ \"dddd, MMMM d, yyyy\"}{SAVEDATE \\@ \"HH:mm\"}{DATE \\@ \"M/d/yy\"}5/6/94";
    assert_eq!(text(paragraph), expected);
    let results: Vec<_> = paragraph
        .inlines
        .iter()
        .filter_map(|inline| match &inline.kind {
            InlineKind::Field(field) => field.result.first().map(|inline| inline.kind.clone()),
            _ => None,
        })
        .collect();
    let expected = ["Thursday, May 5, 1994", "09:30"].map(|text| InlineKind::Text(text.into()));
    assert_eq!(results, expected);
    assert_eq!(count(&losses, What::Picture, How::Dropped), 1);
    assert_eq!(count(&losses, What::Field, How::Approximated), 1);
}

#[test]
fn bitmaps_in_the_text() {
    let mut made = Made::new(b"\x1a\x1a\x1a\x1a\x1a\x1a");
    made.graphics = vec![(0, 0), (1, 1), (2, 2), (3, 3), (4, 0), (5, 4)];
    made.graphic_looks = [9, 8, 7, 6, 5].map(|width| picture(width, 20)).to_vec();
    let set = vec![0x12, 0, 0, 1, 0, 0, 0, 1, 0];
    made.drawn = vec![
        // Nine dots of black and white on two rows, packed, the second one in an element of its own.
        (
            0,
            vec![
                set,
                rows(true, [9, 2, 0, 0, 0, 20, 0, 72, 72], [1, 8], &[], &[]),
                rows(false, [9, 2, 0, 1, 0, 20, 0, 72, 72], [1, 8], &[], &[0, 0x81, 0, 0x80]),
                rows(false, [9, 2, 1, 1, 0, 20, 0, 72, 72], [1, 8], &[], &[0xff, 0xff]),
                vec![0],
            ],
        ),
        // Three dots with a mask that leaves out the second one, in 16 colors, of which the first two are its own.
        (
            1,
            vec![rows(
                true,
                [3, 1, 0, 1, 0, 28, 20, 72, 72],
                [0, 0x59],
                &[2, 0, 1, 2, 3, 4, 5, 6],
                &[0b1010_0000, 0x01, 0xc0],
            )],
        ),
        // In all colors, without what most have in their heads.
        (2, vec![[&[0x50, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 3][..], &[10, 20, 30]].concat()]),
        // Something is drawn beside it.
        (
            3,
            vec![
                vec![0x2c, 0, 0, 0, 0, 1, 0, 1, 0],
                rows(true, [1, 1, 0, 1, 0, 20, 0, 72, 72], [0, 8], &[], &[0]),
            ],
        ),
        // Packed in a way that is not known.
        (4, vec![rows(true, [1, 1, 0, 1, 0, 20, 0, 72, 72], [2, 8], &[], &[0])]),
    ];
    let (document, losses) = read(&made);
    let placed =
        paragraphs(&document.sections[0].blocks)[0].inlines.iter().map(|inline| match &inline.kind {
            InlineKind::Picture(placed) => (placed.picture.0, placed.width.unwrap(), placed.height.unwrap()),
            kind => panic!("{kind:?}"),
        });
    let expected = [(0, 9), (1, 8), (2, 7), (0, 9)];
    let expected = expected.map(|(n, width)| (n, Length::points(width), Length::points(20)));
    assert_eq!(placed.collect::<Vec<_>>(), expected);
    assert_eq!(count(&losses, What::Picture, How::Dropped), 2);

    let data: Vec<&[u8]> = document.pictures.iter().map(|picture| &picture.data[..]).collect();
    assert_eq!(data.len(), 3);
    assert_eq!(data[0][..16], [40, 0, 0, 0, 9, 0, 0, 0, 2, 0, 0, 0, 1, 0, 1, 0]);
    // White and black, and the rows from below.
    assert_eq!(data[0][40..], [255, 255, 255, 0, 0, 0, 0, 0, 0xff, 0xff, 0, 0, 0x81, 0x80, 0, 0]);
    assert_eq!(data[1][14], 4);
    assert_eq!(data[1][40..52], [3, 2, 1, 0, 6, 5, 4, 0, 0, 170, 0, 0]);
    assert_eq!(data[1][40 + 64..], [0x0f, 0xc0, 0xff, 0xff]);
    assert_eq!(data[2][40..], [30, 20, 10, 255]);
}

#[test]
fn links_are_told() {
    let mut made = Made::new(b"here and there");
    made.links = vec![(0, 1), (4, 0), (9, 2)];
    let link = |at: usize| bytes(10, &[(0, &[1]), (3, &[0xff; 6]), (at, &[1, 0])]);
    made.link_looks.extend([link(3), link(7)]);
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["here and there"]);
    assert_eq!(count(&losses, What::Field, How::Dropped), 1);
    assert_eq!(count(&losses, What::Bookmark, How::Dropped), 1);
}

#[test]
fn headers_and_footers() {
    let mut made = Made::new(b"text\x0bmore");
    let band = |text: &[u8]| Some(Short::new(text));
    let mut numbered = Short::new(b"Page \x1a");
    numbered.graphics = vec![(5, 0)];
    made.graphic_looks = vec![variable(0, 0)];
    let left = Master { bands: [band(b"left"), Some(numbered)], beside: Vec::new() };
    let right = Master { bands: [band(b"right\tend"), None], beside: Vec::new() };
    // Two master pages take turns, from the first page on: here the first page has an even number.
    made.sections =
        vec![(section(0, 2, 1), vec![left, right]), (section(0x8000, 1, 1), vec![Master::default()])];
    made.parts = vec![(5, 0, 18), (5, 1, 810)];
    let (document, _) = read(&made);
    assert!(document.even_pages_differ);
    let [first, second] = &document.sections[..] else { panic!("{document:?}") };
    let said = |band: &Option<Vec<Block>>| band.as_ref().map(|blocks| texts(blocks));
    assert_eq!(said(&first.headers.other), Some(vec!["right\tend".into()]));
    assert_eq!(said(&first.headers.even), Some(vec!["left".into()]));
    assert_eq!(said(&first.footers.other), None);
    assert_eq!(said(&first.footers.even), Some(vec!["Page {PageNumber}".into()]));
    // What the section before had ends there.
    assert_eq!(said(&second.headers.other), Some(Vec::new()));
    assert_eq!(said(&second.footers.other), None);
    assert_eq!(said(&second.footers.even), Some(Vec::new()));

    // The box is 400 points wide around 300 points from the edge, and its text a point less at each side.
    assert_eq!((first.page.header, second.page.header), (Length::points(21), Length::points(18)));
    let header = paragraphs(first.headers.other.as_ref().unwrap())[0];
    assert_eq!(header.props.left, Some(Length::points(101 - 72)));
    assert_eq!(header.props.right, Some(Length::points(612 - 499 - 74)));
    assert_eq!(header.props.tabs.as_ref().unwrap()[0].position, Length::points(36 + 101 - 72));
}

#[test]
fn boxes_come_after_the_text_of_their_page() {
    let mut made = Made::new(b"one\r\x0ctwo\rthree");
    made.parts = vec![(5, 0, 18), (10, 0, 810)];
    let short = |text: &[u8]| Short::new(text);
    made.beside = vec![
        Beside::Text(short(b"last"), [300, 1000], [100, 20]),
        Beside::Other(0x0c, [100, 100], [50, 50]),
        Beside::Group(
            [300, 400],
            vec![
                Beside::Text(short(b"lower\rin a group"), [0, 100], [100, 20]),
                Beside::Text(short(b"upper"), [0, -100], [100, 20]),
                Beside::Other(0x07, [0, 0], [50, 50]),
            ],
        ),
        Beside::Text(short(b""), [300, 100], [100, 20]),
    ];
    let (document, losses) = read(&made);
    let expected = ["one", "upper", "lower", "in a group", "two", "three", "last"];
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(texts(&document.sections[0].blocks), expected);
    assert_eq!(all[4].props.page_break_before, Some(true));
    assert_eq!(all[1].props.page_break_before, None);
    assert_eq!(count(&losses, What::Picture, How::Dropped), 1);
    assert_eq!(count(&losses, What::Object, How::Dropped), 1);
    assert_eq!(count(&losses, What::Object, How::Approximated), 3);
}

#[test]
fn damage_is_told() {
    let mut made = Made::new(b"text");
    made.styles = vec![style(0xffff, 0, 0, 0, b"Special")];
    let mut file = made.file();
    // The list of chunks in the block with the styles is not where it says.
    let name = file.windows(7).position(|bytes| bytes == b"Special").unwrap();
    let head = name - 21 - 2 - 12 - 2 - 2 - 16;
    file[head + 2..head + 4].copy_from_slice(&[0x20, 0x30]);
    let (document, losses) = open(&file, &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["text"]);
    assert!(document.styles.is_empty());
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(count(&losses, What::Damage, How::Dropped), 1);
}

#[test]
fn documents_of_the_first_version() {
    let mut made = Old::new(b"one\rtwo \x0c");
    made.paper = [792, 612];
    made.margins = [72, 36, 90, 18];
    made.char_looks.push(old::char_look(14, 0x30, [4, 0x61, 0, 0]));
    // Half of a color that is told by its parts.
    made.char_looks.push(old::char_look(9, 0x01, [200, 0xa1, 100, 0]));
    made.para_looks.push(old::para_look(
        7,
        &[
            // A line of two points above and below, three points from the text; its color.
            (6, &(0x5000_u16 | 1 << 7 | 3 << 4).to_le_bytes()),
            (8, &[1, 0x61]),
            // In the middle, tab stops at each inch.
            (12, &[0xa0]),
            (13, &[36, 0, 18, 0, 20, 0]),
            (19, &[0x80, 1]),
            (23, &[0x80, 6, 0, 2]),
            (27, &[14, 0x61]),
        ],
        &[[100, 0, 0x06, 0], [200, 0, 0x63, b'.']],
    ));
    let first = &mut made.pages[0][0];
    first.chars = vec![(0, 6), (4, 24)];
    first.paras = vec![(0, 1), (4, 7)];
    made.pages.push(vec![Object {
        class: TEXT,
        edges: [108, 72, 738, 594],
        text: b"three\x1a\x1a".to_vec(),
        chars: vec![(0, 42)],
        paras: vec![(0, 1)],
        graphics: vec![(5, 6), (6, 64)],
    }]);
    made.graphic_looks = vec![old::graphic_look(3, 0x4007), old::graphic_look(2, 0)];
    let (document, losses) = open(&made.file(), &Limits::default()).unwrap();
    let info = &document.info;
    assert_eq!([&info.title, &info.comment], [&Some("Old".to_string()), &Some("A note".to_string())]);

    let points = Length::points;
    let section = &document.sections[0];
    let page = &section.page;
    assert_eq!([page.width, page.height], [points(792), points(612)]);
    let margins = &page.margins;
    let expected = [72, 36, 90, 18].map(points);
    assert_eq!([margins.left, margins.top, margins.right, margins.bottom], expected);
    assert_eq!(texts(&section.blocks), ["one", "two ", "three{PageNumber}"]);
    assert_eq!(count(&losses, What::Picture, How::Dropped), 1);

    let all = paragraphs(&section.blocks);
    assert!(all[0].inlines[0].props.is_empty());
    let props = &all[1].inlines[0].props;
    assert_eq!((props.size, props.bold, props.italic), (Some(points(14)), Some(true), Some(true)));
    assert_eq!(props.color, Some(Color::Rgb(Rgb::from_bytes([170, 0, 0]))));
    let props = &all[2].inlines[0].props;
    assert_eq!((props.size, props.underline), (Some(points(9)), Some(Underline::Single)));
    assert_eq!(props.color, Some(Color::Rgb(Rgb::from_bytes([228, 178, 128]))));

    let props = &all[1].props;
    assert_eq!(props.alignment, Some(Alignment::Center));
    let sides = [props.left, props.right, props.first_line, props.below];
    assert_eq!(sides, [36, 18, -16, 2].map(|side| Some(points(side))));
    assert_eq!(props.above, Some(Length::twips(130)));
    assert_eq!(props.line_spacing, Some(LineSpacing::Multiple(Lines::new(3, 2))));
    assert_eq!(props.background, Some(Color::Rgb(Rgb::from_bytes([255, 255, 85]))));
    let borders = props.borders.unwrap();
    let line = borders.sides.top.unwrap();
    assert_eq!((line.width, line.color), (points(2), Color::Rgb(Rgb::from_bytes([0, 0, 170]))));
    assert_eq!((borders.sides.left, borders.sides.bottom), (None, Some(line)));
    assert_eq!(borders.room.top, points(3));
    let tabs: Vec<_> = props.tabs.iter().flatten().map(|tab| (tab.position, tab.kind)).collect();
    let expected = [(100, TabKind::Right), (198, TabKind::Bar), (200, TabKind::Right)];
    assert_eq!(tabs, expected.map(|(at, kind)| (points(at), kind)));
    assert_eq!(props.tabs.as_ref().unwrap()[0].leader, TabLeader::Dots);
    assert_eq!(document.default_tab, Some(points(72)));
    assert_eq!([props.page_break_before, all[2].props.page_break_before], [None, Some(true)]);
}

#[test]
fn headers_of_the_first_version() {
    let band = |text: &[u8], top: u16| Object {
        class: BAND,
        edges: [54, top, 630, top + 30],
        text: text.to_vec(),
        chars: vec![(0, 6)],
        paras: vec![(0, 1)],
        ..Object::default()
    };
    let mut made = Old::new(b"one goes ");
    made.pages[0].splice(0..0, [band(b"Title", 54), band(b"", 780)]);
    let text = Object { text: b"on".to_vec(), ..Old::new(b"").pages.remove(0).remove(0) };
    made.pages.push(vec![band(b"Above", 60), band(b"Below", 760), text]);
    let look = |made: &Old| {
        let section = open(&made.file(), &Limits::default()).unwrap().0.sections.remove(0);
        let said = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(texts).unwrap_or_default().join("|");
        let [headers, footers] = [&section.headers, &section.footers];
        let all = [&headers.first, &headers.other, &footers.first, &footers.other].map(said);
        (section, all)
    };
    let (section, all) = look(&made);
    assert_eq!(texts(&section.blocks), ["one goes on"]);
    assert_eq!(all, ["", "Title", "", ""]);
    assert!(!section.first_page_differs);

    made.has_title = true;
    let (section, all) = look(&made);
    assert_eq!(all, ["Title", "Above", "", "Below"]);
    assert!(section.first_page_differs);
    assert_eq!([section.page.header, section.page.footer], [24, 38].map(Length::points));
    // They are wider than the text: the edges of the paper are at 36 in the file, and the margins are 72 wide.
    let header = paragraphs(section.headers.other.as_ref().unwrap())[0];
    assert_eq!([header.props.left, header.props.right], [-54, -54].map(|side| Some(Length::points(side))));
}

/// A page of these parts.
fn page(parts: &[&[u8]]) -> Vec<u8> {
    [&parts.concat()[..], &[0]].concat()
}

#[test]
fn documents_of_the_commodore() {
    let first = page(&[
        &disc::ruler(40, 600, 80, 0x10, &[100, 0x8000 | 300]),
        &disc::look(2, 12, 0),
        b"one\ttwo ",
        &disc::look(2, 14, 0x80 | 0x40 | 0x10),
        b"three",
        &disc::look(300, 12, 0x20 | 0x04),
        b"four\r",
        &disc::ruler(80, 560, 80, 0x10 | 4 | 3, &[]),
        &disc::look(0, 9, 0x08 | 0x02),
        b"goes on ",
    ]);
    let second = page(&[&disc::ruler(80, 560, 80, 0x10 | 4 | 3, &[]), &disc::look(0, 9, 0), b"here\r\x0c"]);
    let third = page(&[&disc::ruler(80, 560, 80, 0x10 | 8 | 1, &[]), b"last\x01"]);
    let mut disc = Disc::new(&[&first, &second, &third]);
    disc.facts = [5, 0x80, 24, 12, 736];
    let edge = disc::ruler(40, 600, 40, 0x10, &[]);
    disc.records.push((61, page(&[&edge, b"Page PAGE of DATE"])));
    disc.records.push((62, page(&[&edge, b"\r"])));
    let file = disc.file();
    assert!(is_geowrite(&file));

    let (document, losses) = open(&file, &Limits::default()).unwrap();
    assert_eq!(document.info.title.as_deref(), Some("A letter"));
    assert_eq!(document.info.comment.as_deref(), Some("To nobody"));
    assert_eq!(losses.count(What::Font), 1);
    assert_eq!(losses.count(What::Character), 1);
    let [section] = &document.sections[..] else { panic!("{:?}", document.sections) };
    assert_eq!(texts(&section.blocks), ["one\ttwo threefour", "goes on here", "last\u{fffd}"]);
    assert_eq!((section.first_page, section.first_page_differs), (Some(5), true));
    let page = section.page;
    let expected = [18 + 36, 612 - 18 - 540, 28 + 24, 28 + 12].map(Length::points);
    assert_eq!([page.margins.left, page.margins.right, page.margins.top, page.margins.bottom], expected);
    assert!(section.headers.first.is_none() && section.footers.other.is_none());

    let all = paragraphs(&section.blocks);
    let points = |count| Some(Length::points(count));
    assert_eq!([all[0].props.left, all[0].props.right, all[0].props.first_line], [None, None, points(36)]);
    let tabs: Vec<_> = all[0].props.tabs.iter().flatten().map(|tab| (tab.position, tab.kind)).collect();
    assert_eq!(tabs, [(Length::points(54), TabKind::Left), (Length::points(234), TabKind::Decimal)]);
    assert_eq!(
        [all[1].props.left, all[1].props.right, all[1].props.first_line],
        [points(36), points(36), None]
    );
    let looks = |n: usize| (all[n].props.alignment, all[n].props.line_spacing);
    let lines = |n, per_line| Some(LineSpacing::Multiple(Lines::new(n, per_line)));
    assert_eq!(looks(1), (Some(Alignment::Justify), lines(3, 2)));
    assert_eq!(looks(2), (Some(Alignment::Center), lines(2, 1)));
    let breaks = [0, 1, 2].map(|n| all[n].props.page_break_before);
    assert_eq!(breaks, [None, None, Some(true)]);

    let props = |n: usize, m: usize| &all[n].inlines[m].props;
    assert_eq!((props(0, 0).font.as_deref(), props(0, 0).size), (Some("California"), points(12)));
    let of = props(0, 3);
    assert_eq!((of.bold, of.italic, of.underline), (Some(true), Some(true), Some(Underline::Single)));
    let of = props(0, 4);
    assert_eq!((of.font.as_deref(), of.position), (None, Some(Position::Super)));
    assert_eq!(of.background, Some(Color::Rgb(Rgb::from_bytes([0; 3]))));
    let of = props(1, 0);
    assert_eq!((of.outline, of.position), (Some(true), Some(Position::Sub)));

    let header = paragraphs(section.headers.other.as_ref().unwrap());
    let kinds: Vec<_> = header[0].inlines.iter().map(|inline| inline.kind.clone()).collect();
    let [InlineKind::Text(a), InlineKind::Field(b), InlineKind::Text(c), InlineKind::Field(d)] = &kinds[..]
    else {
        panic!("{kinds:?}")
    };
    assert_eq!(
        (a.as_str(), &b.kind, c.as_str(), &d.kind),
        ("Page ", &FieldKind::PageNumber, " of ", &FieldKind::Date)
    );
}

#[test]
fn other_letters_and_versions_of_the_commodore() {
    let read = |disc: &Disc| open(&disc.file(), &Limits::default()).unwrap();
    let edge = disc::ruler(0, 639, 0, 0x10, &[]);
    let said = |text: &[u8]| {
        let (document, losses) = read(&Disc::new(&[&page(&[&edge, text])]));
        (texts(&document.sections[0].blocks).join("|"), losses)
    };
    // Those of a German system, and the same bytes in English.
    assert_eq!(said(b"[rger }ber Stra~en").0, "Ärger über Straßen");
    assert_eq!(said(b"a[1] = {b|~c}").0, "a[1] = {b|~c}");
    // Two letters are gone, and what comes after the end is nothing.
    let (text, losses) = said(b"of cou\t\0e it is");
    assert_eq!((text.as_str(), losses.count(What::Damage)), ("of cou\te it is", 1));
    let (text, losses) = said(b"the end\0\x83\x05rest");
    assert_eq!((text.as_str(), losses.count(What::Damage)), ("the end", 0));

    // Version 1 has one ruler on each page, at its begin, and more pages.
    let mut old = Disc::new(&[]);
    old.class = b"Write Image V1.1".to_vec();
    let ruler = disc::ruler(80, 400, 0, 0, &[120]);
    old.records = vec![(0, page(&[&ruler[1..21], b"\ttext "])), (61, page(&[&ruler[1..21], b"more"]))];
    let (document, _) = read(&old);
    let section = &document.sections[0];
    assert_eq!(texts(&section.blocks), ["\ttext more"]);
    assert_eq!(section.page.margins.left, Length::points(90 + 72));
    assert_eq!(section.page.margins.right, Length::points(612 - 90 - 360));
    let props = &paragraphs(&section.blocks)[0].props;
    assert_eq!((props.first_line, props.tabs.as_ref().unwrap()[0].position), (None, Length::points(36)));
}

#[test]
fn pictures_of_the_commodore() {
    let picture = |number: u8| [16, 2, 8, 0, number];
    let text = page(&[
        &disc::ruler(0, 639, 0, 0, &[]),
        b"a",
        &picture(70),
        &picture(70),
        &picture(71),
        &picture(72),
    ]);
    let mut disc = Disc::new(&[&text]);
    // Two bytes that are there three times as a part, two that are the same, eight as they are, and two colors.
    let packed =
        [&[2, 8, 0, 224, 3, 1, 0xaa, 1, 0x55, 2, 0xff, 136][..], &[1, 2, 3, 4, 5, 6, 7, 8, 2, 0xbf]].concat();
    disc.records.push((70, packed.clone()));
    disc.records.push((71, [&packed[..20], &[2, 0x12]].concat()));
    disc.records.push((72, packed[..12].to_vec()));
    let (document, losses) = open(&disc.file(), &Limits::default()).unwrap();
    let placed: Vec<_> = paragraphs(&document.sections[0].blocks)[0]
        .inlines
        .iter()
        .filter_map(|inline| match &inline.kind {
            InlineKind::Picture(placed) => Some((placed.picture.0, placed.width, placed.height)),
            _ => None,
        })
        .collect();
    let size = |id| (id, Some(Length::twips(16 * 18)), Some(Length::points(8)));
    assert_eq!(placed, [size(0), size(0), size(1)]);
    let data = &document.pictures[0].data;
    assert_eq!(data[..16], [40, 0, 0, 0, 16, 0, 0, 0, 8, 0, 0, 0, 1, 0, 1, 0]);
    let rows: Vec<&[u8]> = data[48..].chunks(4).map(|row| &row[..2]).collect();
    let expected: [&[u8]; 8] =
        [&[7, 8], &[5, 6], &[3, 4], &[1, 2], &[255, 255], &[0xaa, 0x55], &[0xaa, 0x55], &[0xaa, 0x55]];
    assert_eq!(rows, expected);
    assert_eq!(losses.count(What::Picture), 2);
}

#[test]
fn other_files_of_the_commodore() {
    let mut disc = Disc::new(&[b"\0"]);
    let refused = |file: &[u8]| open(file, &Limits::default()).unwrap_err();
    disc.class = b"Paint Image V1.1".to_vec();
    assert!(is_geowrite(&disc.file()));
    assert_eq!(refused(&disc.file()), Error::NoText);
    let mut program = disc.file();
    program[22] = 6;
    assert!(!is_geowrite(&program));
    assert_eq!(refused(&program), Error::NotThisFormat);
    disc.class = b"Write Image V2.0".to_vec();
    assert_eq!(refused(&disc.file()[..600]), Error::NotThisFormat);
    let (document, _) = open(&disc.file(), &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), [""]);
}

#[test]
fn what_is_refused() {
    let file = Made::new(b"text").file();
    assert!(is_geowrite(&file) && File::parse(&file).is_ok());
    let error = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut file = file.clone();
        change(&mut file);
        (Kind::of(&file), open(&file, &Limits::default()).unwrap_err())
    };
    let is = Some(Kind::GeoWrite);
    assert_eq!(error(&|file| file[205] = 7), (is, Error::Protected));
    assert_eq!(error(&|file| file[43] = 4), (is, Error::UnsupportedVersion));
    assert_eq!(error(&|file| file[40] = 1), (None, Error::NotThisFormat));
    assert_eq!(error(&|file| file[256] = 0), (is, Error::NotThisFormat));
    assert_eq!(error(&|file| file.truncate(300)), (is, Error::NotThisFormat));
    // A drawing of GeoDraw.
    let drawing = |file: &mut Vec<u8>| file[56..68].copy_from_slice(b"DDAT\0\0DP00\0\0");
    assert_eq!(error(&drawing), (Some(Kind::Other), Error::NoText));
    // The first version of the system: a drawing, and a file that is not whole.
    let old = Old::new(b"text").file();
    assert_eq!(Kind::of(&old), Some(Kind::Old));
    assert_eq!(open(&old[..old.len() / 2], &Limits::default()).unwrap_err(), Error::NotThisFormat);
    let drawing = bytes(300, &[(0, &[0xc7, 0x45, 0xcf, 0x53, 1]), (20, b"DDAT\0\0DP00")]);
    assert_eq!(open(&drawing, &Limits::default()).unwrap_err(), Error::NoText);
    assert_eq!(open(b"", &Limits::default()).unwrap_err(), Error::NotThisFormat);
}
