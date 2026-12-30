//! Files made here, and the documents that come of them.

use docmeleon_core::{Color, Error, Length, Limits, Losses, Unit, What};
use docmeleon_text::{
    Alignment, Block, BorderKind, Break, CellJoin, Document, FieldKind, Inline, InlineKind, LabelPart,
    LineSpacing, NumberKind, Paragraph, PictureKind, Position, RowHeight, SectionStart, TabKind, TabLeader,
    TabStop, Table, Underline,
};
use docmeleon_wordstarwindows::{File, is_wordstar_windows, open};

mod made;

use made::{
    FIRST_GROUP, FIRST_STYLE, Frame, INCH, METAFILE, Made, Style, cells, drawing, frame_style, grid, level,
    picture, sparse, text,
};

fn read(made: &Made) -> (Document, Losses) {
    open(&made.file(), &Limits::default()).unwrap()
}

/// The document in a file of which nothing is lost.
fn whole(made: &Made) -> Document {
    let (document, losses) = read(made);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// A length of a file.
fn units(n: u16) -> Length {
    Length::new(i64::from(n), Unit::per_inch(720))
}

fn paragraph(block: &Block) -> &Paragraph {
    let Block::Paragraph(paragraph) = block else { panic!("{block:?}") };
    paragraph
}

fn table(block: &Block) -> &Table {
    let Block::Table(table) = block else { panic!("{block:?}") };
    table
}

fn inlines(all: &[Inline]) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::Break(Break::Column) => "|".into(),
        InlineKind::Picture(_) => "▒".into(),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        InlineKind::Field(field) => format!("«{}»", inlines(&field.result)),
        other => panic!("{other:?}"),
    };
    all.iter().map(one).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    let one = |block: &Block| match block {
        Block::Paragraph(own) => inlines(&own.inlines),
        Block::Table(_) => "table".into(),
    };
    blocks.iter().map(one).collect()
}

fn lost(losses: &Losses, what: What) -> u32 {
    losses.iter().filter(|loss| loss.what == what).map(|loss| loss.count).sum()
}

/// The code for a paragraph style.
fn style(id: u16) -> Vec<u8> {
    let [low, high] = id.to_le_bytes();
    vec![0x1c, low, high, 0x1c]
}

/// Text in the first paragraph style.
fn styled(id: u16, text: &[u8]) -> Vec<u8> {
    [&style(id)[..], text].concat()
}

#[test]
fn layers() {
    let data = Made::new(&styled(1, b"One\x10Two")).file();
    let file = File::parse(&data).unwrap();
    let names: Vec<_> = file.groups().map(|group| String::from_utf8_lossy(group.name).into_owned()).collect();
    assert_eq!(names, ["BUFMAN", "MISC", "PAGES", "FONTS", "STYLES", "styinfo", "WORK1006"]);
    let text = file.groups().last().unwrap();
    assert_eq!((text.number, text.count, text.text_len), (FIRST_GROUP, 2, 11));
    assert_eq!(text.items().count(), 1);
    assert!(text.item(1).unwrap().is_whole);
    assert_eq!((text.item(0), text.item(2), text.data()), (None, None, &[][..]));
    assert_eq!(file.clone().into_owned().to_bytes(), data);
    assert!(is_wordstar_windows(&data));
    assert_eq!(File::parse(b"# V").unwrap_err(), Error::NotThisFormat);
}

#[test]
fn a_long_text_is_in_blocks() {
    let words: String = (0..1000).map(|n| format!("{n} ")).collect();
    let document = whole(&Made::new(&styled(1, words.as_bytes())));
    assert_eq!(texts(&document.sections[0].blocks), [words]);
}

#[test]
fn letters() {
    let mut own = styled(1, b"a\x03\x02\x03b\x04\xbc\x02\x04c\x10");
    // The looks go on in the next paragraph.
    own.extend(b"d\x03\x00\x03\x04\xff\xff\x04e\x02\xc8\x00\x02f\x02\x00\x00\x02");
    own.extend(b"\x06\x03\x06g\x06\x00\x06\x15\x01\x02\x03\x00\x15h\x15\x00\x00\x00\x01\x15");
    own.extend(
        b"\x05\x00\x052\x05\x81\x05\x01\x01\x01\x61\x01\x02\x01\x9c\x01\xff\x01\x93x\x09y\x0az\x0b\x10",
    );
    let document = whole(&Made::new(&own));
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["abc", "defgh2\u{f061}£“x\u{2011}y\u{ad}z\u{ad}"]);
    let [first, second] = [0, 1].map(|at| &paragraph(&blocks[at]).inlines);
    let look = |inline: &Inline| (inline.props.italic, inline.props.bold);
    assert_eq!(look(&first[0]), (None, None));
    assert_eq!(look(&first[1]), (Some(true), None));
    assert_eq!(look(&first[2]), (Some(true), Some(true)));
    assert_eq!(look(&second[0]), (Some(true), Some(true)));
    assert_eq!(look(&second[1]), (None, None));
    assert_eq!(second[2].props.size, Some(units(200)));
    assert_eq!(second[3].props.underline, Some(Underline::Double));
    assert!(matches!(second[4].props.color, Some(Color::Rgb(_))));
    assert_eq!(second[5].props.position, Some(Position::Super));
    assert_eq!(second[6].props.font.as_deref(), Some("Symbol"));
    assert_eq!(second[7].props.font.as_deref(), Some("Terminal"));
    assert_eq!(second[8].props, Default::default());
    assert_eq!(document.fonts.len(), 3);
}

#[test]
fn what_is_not_known_is_counted() {
    let (document, losses) = read(&Made::new(&styled(1, b"a\x1d\x05\x06\x1db\x08\x05\x00\x08c")));
    assert_eq!(texts(&document.sections[0].blocks).len(), 1);
    assert_eq!((lost(&losses, What::Unknown), lost(&losses, What::CharacterFormat)), (1, 1));
}

#[test]
fn styles() {
    let mut own = styled(1, b"One\x10");
    own.extend(styled(2, b"Two\x10"));
    own.extend(styled(3, b"Three\x17\x03\x17\x10"));
    own.extend(styled(4, b"Four"));
    let mut made = Made::new(&own);
    let head = Style::new(1, 2).of(1).word(0x18, 240).word(0x1a, 240).word(0x1c, 700).byte(0x1e, 0x12);
    // A line above of 2 points with room, a double one below, and what the menu calls the length of the column.
    let head = head.word(0x51, 20).word(0x53, 30).byte(0x57, 0x20).word(0x5e, 40).word(0x62, 20);
    made.styles.push(head.word(0x3c, 100).word(0x3e, 50).byte(0x38, 0x3a));
    // A change of the first one.
    let change = Style::new(0, 3).of(1).word(0x40, 144).word(0x42, 72).word(0x44, 288);
    made.styles.push(change.tabs(&[(500, 0x12), (900, 4), (1000, 3)]));
    // One without a record is as the one with its name.
    made.styles.push(Style { name: 1, record: Vec::new() });
    let document = whole(&made);
    let names: Vec<_> =
        document.styles.iter().map(|style| (&style.name[..], style.based_on.map(|id| id.0))).collect();
    assert_eq!(names, [("Body", None), ("Head", Some(0))]);
    let head = &document.styles[1];
    assert_eq!((head.chars.bold, head.chars.italic), (Some(true), Some(true)));
    assert_eq!(head.chars.underline, Some(Underline::Single));
    assert_eq!(head.paras.alignment, Some(Alignment::Center));
    assert_eq!((head.paras.above, head.paras.below), (Some(units(100)), Some(units(50))));
    assert_eq!(head.paras.line_spacing, Some(LineSpacing::Exactly(units(240))));
    assert_eq!((head.paras.keep_with_next, head.paras.keep_together), (Some(true), None));
    let borders = head.paras.borders.as_ref().unwrap();
    let (top, bottom) = (borders.sides.top.unwrap(), borders.sides.bottom.unwrap());
    assert_eq!((top.kind, top.width, borders.room.top), (BorderKind::Single, units(20), units(30)));
    assert_eq!((bottom.kind, bottom.width), (BorderKind::Double, units(60)));
    let changed = paragraph(&document.sections[0].blocks[2]);
    assert_eq!(changed.style, paragraph(&document.sections[0].blocks[0]).style);
    assert_eq!(changed.props.alignment, Some(Alignment::Center));
    assert_eq!((changed.props.left, changed.props.first_line), (Some(units(144)), Some(units(144))));
    let stop = |place, kind, leader| TabStop { position: units(place), kind, leader };
    let expected = vec![
        stop(500, TabKind::Right, TabLeader::Dots),
        stop(900, TabKind::Decimal, TabLeader::None),
        stop(1000, TabKind::Center, TabLeader::None),
    ];
    assert_eq!(changed.props.tabs, Some(expected));
}

#[test]
fn marks() {
    let mut own = styled(2, b"a\x10b\x10");
    own.extend(styled(3, b"c\x10"));
    own.extend(styled(4, b"d\x10"));
    own.extend(styled(3, b"e\x10"));
    own.extend(styled(1, b"\x1a\x01\x00\x07\x80\x1af"));
    let mut made = Made::new(&own);
    let hangs = |id| Style::new(1, id).word(0x40, 360).word(0x44, 360);
    made.styles.push(hangs(2).byte(0x4b, 1));
    made.styles.push(hangs(3).word(0x30, 1).byte(0x3b, 0x12));
    made.styles.push(hangs(4).word(0x30, 1).byte(0x3b, 0x22));
    made.numbers = vec![[level(1, 0, "", "."), level(0, 4, "(", ")")].concat()];
    let (document, losses) = read(&made);
    // The number in the text is no more than text now.
    assert_eq!((lost(&losses, What::List), losses.iter().count()), (1, 1));
    let blocks = &document.sections[0].blocks;
    let labels: Vec<_> = blocks
        .iter()
        .map(|block| paragraph(block).label.as_ref().map(|label| inlines(&label.inlines)))
        .collect();
    let some = |text: &str| Some(text.to_owned());
    // The second one has not said its style itself.
    assert_eq!(labels, [some("•→"), None, some("I.→"), some("(I.1)→"), some("II.→"), None]);
    assert_eq!(texts(blocks).last().unwrap(), "VII.f");
    assert_eq!(document.lists.len(), 3);
    assert_eq!(document.lists[1].levels[1].label.last(), Some(&LabelPart::Text(")".into())));
    let first = paragraph(&blocks[0]);
    assert_eq!(document.paras_of_style(first.style).first_line, Some(-units(360)));
}

#[test]
fn fields_of_other_files() {
    let document = whole(&Made::new(&styled(1, b"Dear \x19ww\x00\x19NA\x0bME\x19ww\x01\x19,")));
    let own = paragraph(&document.sections[0].blocks[0]);
    assert_eq!(inlines(&own.inlines), "Dear «NAME»,");
    let InlineKind::Field(field) = &own.inlines[1].kind else { panic!() };
    assert_eq!(field.kind, FieldKind::Word("MERGEFIELD \"NAME\"".into()));
}

#[test]
fn pages_and_columns() {
    let first = styled(1, b"One\x11Two\x12");
    let mut own = first.clone();
    own.extend(b"Three");
    let mut made = Made::new(&own);
    made.frame_styles[0] = frame_style([INCH, 500, 600, 700], 2, 180);
    made.pages.push(vec![Frame::page(FIRST_GROUP, 2, first.len())]);
    let document = whole(&made);
    let [section] = &document.sections[..] else { panic!("{document:?}") };
    assert_eq!(texts(&section.blocks), ["One", "|Two", "Three"]);
    assert_eq!((section.page.width, section.page.height), (units(6120), units(7920)));
    let margins = &section.page.margins;
    let expected = [INCH, 500, 600, 700].map(units);
    assert_eq!([margins.left, margins.top, margins.right, margins.bottom], expected);
    assert_eq!((section.columns.count, section.columns.gap), (2, units(180)));
    assert_eq!(paragraph(&section.blocks[2]).props.page_break_before, Some(true));
}

#[test]
fn sections() {
    let first = styled(1, b"One\x12");
    let mut own = first.clone();
    own.extend(b"Two\x12");
    let second = own.len();
    own.extend(b"Three");
    let mut made = Made::new(&own);
    // A wide page, and one with another number.
    made.pages.push(vec![Frame::page(FIRST_GROUP, 2, first.len()).with(3, 11 * INCH - 1)]);
    made.pages.push(vec![Frame::page(FIRST_GROUP, 9, second)]);
    let document = whole(&made);
    let all: Vec<_> = document.sections.iter().map(|own| (texts(&own.blocks), own.first_page)).collect();
    let one = |text: &str| vec![text.to_owned()];
    assert_eq!(all, [(one("One"), None), (one("Two"), None), (one("Three"), Some(9))]);
    assert_eq!(document.sections[1].page.width, units(7920));
    assert_eq!(document.sections[1].start, SectionStart::Page);
}

#[test]
fn headers() {
    let own = styled(1, b"One\x12Two\x12Three");
    let mut made = Made::new(&own);
    made.numbers = vec![level(2, 8, "- ", " -")];
    let odd = made.add(text(&styled(1, b"Odd \x1a\x01\x00\x01\x00\x1a\x10")));
    let even = made.add(text(&styled(1, b"Even")));
    let header = |group| Frame::new(8, 1, [0, 100, 6119, 600], group).with(33, 3);
    made.frame_styles.push(frame_style([INCH, 44, INCH, 0], 1, 0));
    made.pages = vec![
        vec![Frame::page(FIRST_GROUP, 1, 0), header(odd)],
        vec![Frame::page(FIRST_GROUP, 2, 8), header(even)],
        vec![Frame::page(FIRST_GROUP, 3, 12), header(odd)],
    ];
    // The third page has the same text in a group of its own, as files have it.
    let third = made.add(text(&styled(1, b"Odd \x1a\x01\x00\x03\x00\x1a\x10")));
    made.pages[2][1].0[34] = third;
    let document = whole(&made);
    let [section] = &document.sections[..] else { panic!("{document:?}") };
    assert!(document.even_pages_differ);
    assert_eq!(section.page.header, units(144));
    assert_eq!(section.page_numbers, NumberKind::LowerRoman);
    let said = |blocks: &Option<Vec<Block>>| blocks.as_ref().map(|blocks| texts(blocks));
    assert_eq!(said(&section.headers.other), Some(vec!["Odd - # -".into()]));
    assert_eq!(said(&section.headers.even), Some(vec!["Even".into()]));
    assert_eq!((said(&section.headers.first), said(&section.footers.other)), (None, None));
}

#[test]
fn frames() {
    let mut made = Made::new(&styled(1, b"Text"));
    let [upper, inner, caption, lower, gone] =
        [&b"Upper"[..], b"Inner", b"Caption", b"Lower", b"Gone"].map(|own| made.add(text(&styled(1, own))));
    let at = |kind, top, group| Frame::new(kind, 0, [1000, top, 3000, top + 500], group);
    made.pages[0].extend([
        at(2, 7000, lower),
        at(2, 1000, upper),
        at(2, 1100, inner).with(16, 1).with(17, 2),
        at(4, 1600, caption).with(18, 1).with(19, 2),
        at(0, 1000, gone),
    ]);
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["Upper", "Inner", "Caption", "Text", "Lower"]);
    assert_eq!((lost(&losses, What::Object), losses.iter().count()), (4, 1));
    // Two that say to be in each other are read all the same, once.
    let own = &mut made.pages[0];
    (own[2].0[16], own[2].0[17]) = (1, 3);
    let mut all = texts(&read(&made).0.sections[0].blocks);
    all.sort();
    assert_eq!(all, ["Caption", "Inner", "Lower", "Text", "Upper"]);
}

/// The columns of a table: which one is around each, its width and how many are in it.
fn columns(all: &[(u16, u16, u16)], first: u16) -> Vec<Vec<u8>> {
    let one = |(at, &(parent, width, inner)): (usize, &(u16, u16, u16))| {
        let next = if at + 1 < all.len() { first + at as u16 + 1 } else { 0 };
        let places = [(1, 2), (2, next), (4, parent), (5, width), (9, inner), (10, at as u16 + 1)];
        sparse(45, &[&places[..], &[(14, 0xffff), (15, 0xff), (28, 10)]].concat())
    };
    all.iter().enumerate().map(one).collect()
}

/// The rows, each with its height and its cells: the height and the number of each.
fn rows(all: &[(u16, &[(u16, u16)])], first: u16) -> Vec<Vec<u8>> {
    let mut items = Vec::new();
    for (at, &(height, own)) in all.iter().enumerate() {
        let item = first + 2 * at as u16;
        let next = if at + 1 < all.len() { item + 2 } else { 0 };
        let places = [(1, 3), (2, next), (4, item + 1), (5, height), (6, 30), (7, 40)];
        items.push(sparse(20, &[&places[..], &[(10, 0xffff), (11, 0xff), (14, 20)]].concat()));
        let cells = own.iter().enumerate();
        let cells = cells.flat_map(|(at, &(height, cell))| [(7 + 5 * at, height), (11 + 5 * at, cell)]);
        items.push(sparse(7 + 5 * own.len(), &cells.collect::<Vec<_>>()));
    }
    items
}

fn with_table(columns_of: &[(u16, u16, u16)], rows_of: &[(u16, &[(u16, u16)])], own: &[&[u8]]) -> Made {
    let mut made = Made::new(&styled(1, b""));
    let first_row = 2 + columns_of.len() as u16;
    let places =
        [(1, 1), (14, first_row), (16, 2), (18, 1), (28, 40), (33, 40), (38, 40), (39, 20), (43, 40)];
    let mut all = vec![sparse(53, &places)];
    all.extend(columns(columns_of, 2));
    all.extend(rows(rows_of, first_row));
    let (own, list) = cells(1, own);
    made.cells = vec![list];
    let own = made.add(own);
    let grid = made.add(grid(all));
    let frame = Frame::new(2, 0, [INCH, INCH, 4000, 3000], 3).with(33, 2).with(35, own).with(43, grid);
    made.pages[0].push(frame);
    made
}

#[test]
fn tables() {
    let cell = |text: &[u8]| styled(1, text);
    let own = [&cell(b"a")[..], &cell(b"b"), &cell(b"c"), &cell(b"d"), &cell(b"hidden"), &cell(b"")];
    let made = with_table(
        &[(0, 1000, 0), (0, 2000, 0)],
        &[(300, &[(300, 1), (300, 2)]), (0, &[(0, 5), (0, 6)]), (400, &[(400, 3), (400, 4)])],
        &own,
    );
    let (document, losses) = read(&made);
    assert_eq!((lost(&losses, What::Table), losses.iter().count()), (2, 2));
    let [Block::Table(table)] = &document.sections[0].blocks[..] else { panic!("{document:?}") };
    let all: Vec<Vec<_>> = table
        .rows
        .iter()
        .map(|row| row.cells.iter().map(|cell| texts(&cell.blocks).concat()).collect())
        .collect();
    assert_eq!(all, [["a", "b"], ["c", "d"]]);
    let [first, last] = &table.rows[..] else { panic!() };
    assert_eq!((first.heading, last.heading), (true, false));
    assert_eq!((first.height, first.left), (RowHeight::AtLeast(units(300)), units(INCH)));
    assert_eq!((first.padding.top, first.padding.bottom), (units(30), units(40)));
    assert_eq!([0, 1].map(|at| first.cells[at].width), [units(1000), units(2000)]);
    let width = |cell: usize| {
        let sides = &first.cells[cell].borders;
        [sides.left, sides.top, sides.right, sides.bottom].map(|line| line.map(|line| line.width))
    };
    assert_eq!(width(0), [Some(units(40)), Some(units(60)), Some(units(10)), Some(units(20))]);
    assert_eq!(width(1), [Some(units(10)), Some(units(60)), Some(units(40)), Some(units(20))]);
    assert_eq!(first.cells[0].fill, Color::Auto);
    assert_eq!(last.cells[0].borders.bottom.unwrap().width, units(40));
}

#[test]
fn headings_over_columns() {
    let cell = |text: &[u8]| styled(1, text);
    let own = [&cell(b"Over")[..], &cell(b"a"), &cell(b"b"), &cell(b"c"), &cell(b""), &cell(b"d")];
    let columns = [(0, 3000, 2), (2, 1000, 0), (2, 2000, 0), (0, 500, 0)];
    // The heading over two columns has a height in the first row only. Style 70 is a letter where no code is looked for.
    let rows: [(u16, &[(u16, u16)]); 2] =
        [(500, &[(200, 1), (300, 2), (300, 3), (500, 4)]), (300, &[(0, 5), (300, 6), (300, 5), (300, 5)])];
    let document = read(&with_table(&columns, &rows, &own)).0;
    let table = table(&document.sections[0].blocks[0]);
    let shape: Vec<Vec<_>> = table
        .rows
        .iter()
        .map(|row| {
            row.cells.iter().map(|cell| (texts(&cell.blocks).concat(), cell.width, cell.join)).collect()
        })
        .collect();
    let one = |text: &str, width, join| (text.to_owned(), units(width), join);
    let (none, first, above) = (CellJoin::None, CellJoin::First, CellJoin::WithAbove);
    assert_eq!(shape[0], [one("Over", 3000, none), one("c", 500, first)]);
    assert_eq!(shape[1], [one("a", 1000, none), one("b", 2000, none), one("", 500, above)]);
    assert_eq!(shape[2], [one("d", 1000, none), one("", 2000, none), one("", 500, none)]);
    let heights: Vec<_> = table.rows.iter().map(|row| row.height).collect();
    assert_eq!(heights, [200, 300, 300].map(|high| RowHeight::AtLeast(units(high))));
}

#[test]
fn a_table_without_its_grid_is_text() {
    let mut made = with_table(&[(0, 1000, 0)], &[(300, &[(300, 1)])], &[b"a", b"b"]);
    made.pages[0][1].0[43] = 0;
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["a", "b"]);
    assert_eq!(lost(&losses, What::Table), 2);
}

#[test]
fn pictures() {
    let mut made = Made::new(&styled(1, b"Text"));
    let window = [0, 0, 300, 200];
    let one = made.add(picture(drawing(&[(Some(&METAFILE), window)])));
    let other = made.add(picture(drawing(&[(None, window)])));
    let empty = made.add(picture(Vec::new()));
    let at = |top, group| Frame::new(2, 1, [1000, top, 2000, top + 500], group).with(33, 1);
    made.frame_styles.push(frame_style([10, 20, 30, 40], 1, 0));
    made.pages[0].extend([at(1000, one), at(2000, other), at(3000, empty), at(3100, 0)]);
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["▒", "Text"]);
    assert_eq!((lost(&losses, What::Picture), losses.iter().count()), (2, 2));
    let InlineKind::Picture(placed) = &paragraph(&document.sections[0].blocks[0]).inlines[0].kind else {
        panic!()
    };
    assert_eq!((placed.width, placed.height), (Some(units(960)), Some(units(440))));
    let [picture] = &document.pictures[..] else { panic!() };
    // It says its size itself now.
    assert_eq!((picture.kind, picture.data.len()), (PictureKind::Wmf, METAFILE.len() + 20));
}

#[test]
fn files_that_are_cut_off() {
    let mut own = styled(1, b"One\x10");
    own.extend([b'x'; 3000]);
    let mut made = Made::new(&own);
    made.pages[0].push(Frame::new(2, 0, [0, 0, 100, 100], FIRST_GROUP + 9));
    let data = made.file();
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks)[0], "One");
    // A frame whose text is not there.
    assert_eq!(lost(&losses, What::Damage), 1);
    for len in (0..data.len()).step_by(7) {
        match open(&data[..len], &Limits::default()) {
            Ok((_, losses)) => assert!(!losses.is_empty() || len + 1008 > data.len(), "{len}"),
            Err(error) => assert_eq!((error, len < 7), (Error::NotThisFormat, true)),
        }
    }
}

#[test]
fn without_pages_the_texts_are_read() {
    let mut made = Made::new(&styled(1, b"One"));
    made.add(text(b"Two"));
    made.pages.clear();
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["One", "Two"]);
    assert!(!losses.is_empty());
}

#[test]
fn limits_are_kept() {
    let data = Made::new(&styled(FIRST_STYLE, &[b'x'; 5000])).file();
    for limits in [Limits { memory: 4000, ..Limits::default() }, Limits { work: 4000, ..Limits::default() }] {
        assert!(matches!(open(&data, &limits), Err(Error::Limit(_))));
    }
}
