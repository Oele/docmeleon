//! What is read of files that are made here.

use docmeleon_clearlook::{File, is_clearlook, open};
use docmeleon_core::{Budget, Color, Error, Length, Limits, Losses, Rgb, What};
use docmeleon_text::{
    Alignment, Block, BorderKind, Document, FieldKind, InlineKind, LineSpacing, Paragraph, Position,
    SectionStart, StyleKind, TabKind, TabLeader, Table, Underline,
};

mod made;

use made::{Area, Cell, Clearlook, bitmap, file};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which nothing may be lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// What is lost of a file, and how often.
fn lost(data: &[u8]) -> Vec<(What, u64)> {
    read(data).1.iter().map(|loss| (loss.what, u64::from(loss.count))).collect()
}

fn paragraph(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn table(block: &Block) -> &Table {
    match block {
        Block::Table(table) => table,
        Block::Paragraph(paragraph) => panic!("{paragraph:?}"),
    }
}

/// The text of blocks: `|` is a tab, `?` something else, and tables stand between brackets.
fn text(blocks: &[Block]) -> Vec<String> {
    let of = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        _ => "?".into(),
    };
    let one = |block: &Block| match block {
        Block::Paragraph(paragraph) => paragraph.inlines.iter().map(|inline| of(&inline.kind)).collect(),
        Block::Table(table) => {
            let cells = table.rows.iter().flat_map(|row| &row.cells);
            format!("[{}]", cells.map(|cell| text(&cell.blocks).join("/")).collect::<Vec<_>>().join("+"))
        }
    };
    blocks.iter().map(one).collect()
}

fn blocks(document: &Document) -> &[Block] {
    &document.sections[0].blocks
}

fn only(data: &[u8]) -> Paragraph {
    paragraph(&blocks(&whole(data))[0]).clone()
}

const fn twips(n: i64) -> Length {
    Length::twips(n)
}

fn gray(part: u8) -> Color {
    Color::Rgb(Rgb::from_bytes([part; 3]))
}

#[test]
fn a_letter() {
    let document = whole(&file(b"Sch\x94ne Gr\x81\xe1e,\r\r\x07 one\x14\r", &[]));
    assert_eq!(text(blocks(&document)), ["Schöne Grüße,", "", "• one¶", ""]);
    let page = &document.sections[0].page;
    assert_eq!([page.width, page.height], [twips(12_240), twips(15_840)]);
    // The text starts a little to the right of the margin, by the room in its cell.
    assert_eq!([page.margins.left, page.margins.right], [twips(1500), twips(1500)]);
    assert_eq!([page.margins.top, page.margins.bottom], [twips(1440), twips(1440)]);
    assert_eq!(paragraph(&blocks(&document)[0]).props.left, None);
    assert_eq!(document.default_chars.font.as_deref(), Some("Times New Roman"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(document.default_chars.language, None);
    let german = Clearlook { is_german: true, first_page: 7, ..Clearlook::new(&[Area::text(&[])]) };
    let document = whole(&german.bytes());
    assert_eq!(document.default_chars.language.as_deref(), Some("de-DE"));
    assert_eq!(document.sections[0].first_page, Some(7));
}

#[test]
fn how_letters_look() {
    let marks = [
        (1, 0x04, 0x57),
        (2, 0x04, 0x155),
        (3, 0x04, 0x55),
        (3, 0x06, 1),
        (4, 0x06, 8),
        (5, 0x06, 0),
        (5, 0x05, 7),
        (6, 0x05, 1),
        (7, 0x05, 0),
        (7, 0x00, 1),
        (7, 0x03, 950),
        (8, 0x02, 0xff_ffff),
    ];
    let paragraph = only(&file(b"abcdefghi", &marks));
    let props: Vec<_> = paragraph.inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!(props.len(), 9);
    assert!(props[0].is_empty());
    assert_eq!((props[1].bold, props[1].italic), (Some(true), None));
    assert_eq!((props[2].bold, props[2].italic), (None, Some(true)));
    assert_eq!(props[3].underline, Some(Underline::Single));
    assert_eq!((props[4].underline, props[4].hidden), (None, Some(true)));
    assert_eq!(props[5].position, Some(Position::Super));
    assert_eq!(props[6].size, Some(Length::points(12).scaled(4, 5)));
    assert_eq!(
        (props[7].font.as_deref(), props[7].size),
        (Some("Helvetica"), Some(Length::points(19).scaled(1, 2)))
    );
    assert_eq!(props[8].color, Some(gray(255)));
    // Half bold and narrow, and a line that is not known; both have what is near.
    let marks = [(1, 0x04, 0x36), (2, 0x04, 0x55), (2, 0x06, 0x11)];
    assert_eq!(lost(&file(b"abc", &marks)), [(What::CharacterFormat, 2)]);
}

#[test]
fn what_a_style_says_wins() {
    let area = Area::text(&[Cell::new(
        b"Title\rin the text\r",
        &[(0, 0x81, 9), (6, 0x81, 0), (6, 0x0a, 4), (7, 0x81, 9), (9, 0x81, 0)],
    )]);
    let title = (9, "Title", vec![(0, 18), (4, 2), (0x22, 2)]);
    let silent = (3, "Title", vec![]);
    let made = Clearlook { styles: vec![title, silent], ..Clearlook::new(&[area]) };
    let document = whole(&made.bytes());
    let names: Vec<_> = document.styles.iter().map(|style| (&*style.name, style.kind)).collect();
    let wanted = [
        ("Title", StyleKind::Paragraph),
        ("Title 2", StyleKind::Paragraph),
        ("Title (letters)", StyleKind::Character),
    ];
    assert_eq!(names, wanted);
    let style = &document.styles[0];
    assert_eq!((style.chars.size, style.chars.bold), (Some(Length::points(18)), Some(true)));
    assert_eq!(
        (style.paras.alignment, style.chars.underline),
        (Some(Alignment::Center), Some(Underline::None))
    );
    assert_eq!(document.styles[1].chars.size, None);
    let first = paragraph(&blocks(&document)[0]);
    assert_eq!((first.style.map(|id| id.0), first.props.alignment), (Some(0), None));
    assert!(first.inlines[0].props.is_empty(), "{first:?}");
    let second = paragraph(&blocks(&document)[1]);
    assert_eq!((second.style, second.props.alignment), (None, Some(Alignment::Justify)));
    let styles: Vec<_> = second.inlines.iter().map(|inline| inline.style.map(|id| id.0)).collect();
    assert_eq!(styles, [None, Some(2), None]);
    // An entry of the list of lines that no file explains.
    let unknown = Clearlook { styles: vec![(1, "S", vec![(0x1e, 5)])], ..Clearlook::new(&[Area::text(&[])]) };
    assert_eq!(lost(&unknown.bytes()), [(What::Style, 1)]);
}

#[test]
fn lines() {
    let marks =
        [(0, 0x0a, 2), (0, 0x08, 480), (2, 0x08, 0), (2, 0x0a, 0), (4, 0x50, 1), (6, 0x50, 2), (8, 0x50, 1)];
    let document = whole(&file(b"a\rb\rc\rd\rxy", &marks));
    let props: Vec<_> = blocks(&document).iter().map(|block| &paragraph(block).props).collect();
    assert_eq!(props[0].alignment, Some(Alignment::Right));
    assert_eq!(props[0].line_spacing, Some(LineSpacing::Exactly(twips(480))));
    assert_eq!((props[1].alignment, props[1].line_spacing), (None, None));
    // One page was asked for, the next is where the program was at the end of one.
    let begins: Vec<_> = props.iter().map(|props| props.page_break_before).collect();
    assert_eq!(begins, [None, None, Some(true), None, Some(true)]);
    let inside = whole(&file(b"ab", &[(1, 0x50, 1)]));
    assert_eq!(text(blocks(&inside)), ["a?b"]);
    assert_eq!(lost(&file(b"a", &[(0, 0x09, 100)])), [(What::ParagraphFormat, 1)]);
}

#[test]
fn tabs_and_indents() {
    let marks = [(2, 0x51, 3000), (6, 0x51, 9500), (6, 0x52, 200)];
    let paragraph = only(&file(b"ab cde.12", &marks));
    let tabs = paragraph.props.tabs.unwrap();
    // The right one is at the edge, as no text goes past that.
    let stops: Vec<_> = tabs.iter().map(|tab| (tab.position, tab.kind, tab.leader)).collect();
    let wanted =
        [(twips(3000), TabKind::Left, TabLeader::None), (twips(9000), TabKind::Right, TabLeader::Dots)];
    assert_eq!(stops, wanted);

    let indents = |text: &[u8], way: u32| {
        let paragraph = only(&file(text, &[(0, 0x51, 500), (0, 0x53, 500), (0, 0x54, way)]));
        let count = paragraph.inlines.iter().filter(|inline| inline.kind == InlineKind::Tab).count();
        let props = paragraph.props;
        [props.left, props.first_line, props.right]
            .map(|side| side.unwrap_or_default())
            .into_iter()
            .chain([twips(count as i64)])
            .collect::<Vec<_>>()
    };
    assert_eq!(indents(b" one", 0), [500, 0, 0, 0].map(twips));
    assert_eq!(indents(b" one", 2), [500, 0, 500, 0].map(twips));
    assert_eq!(indents(b" one", 4), [500, -500, 0, 0].map(twips));
    assert_eq!(indents(b"\x07one", 1), [500, -500, 0, 1].map(twips));
    // A tab that the text went past keeps words apart, but has no room.
    let past = whole(&file(b"MMMMMM one", &[(6, 0x51, 100)]));
    assert_eq!(text(blocks(&past)), ["MMMMMM one"]);
}

#[test]
fn how_words_divide() {
    let marks = [(3, 0x20, 1), (7, 0x20, 2), (9, 0x20, 2)];
    assert_eq!(text(blocks(&whole(&file(b"divided x-y", &marks)))), ["div\u{ad}ided\u{a0}x\u{2011}y"]);
}

#[test]
fn a_line_of_blanks() {
    // It shows, and does not go on below.
    let document = whole(&file(&[b' '; 300], &[(0, 0x06, 1)]));
    assert_eq!(text(blocks(&document)), ["\u{a0}".repeat(150)]);
}

fn fields(marks: &[made::Mark]) -> Vec<String> {
    let (document, _) = read(&file(b"\xff", marks));
    let of = |kind: &InlineKind| match kind {
        InlineKind::Field(field) => field.kind.to_word(),
        InlineKind::Text(text) => text.clone(),
        other => panic!("{other:?}"),
    };
    paragraph(&blocks(&document)[0]).inlines.iter().map(|inline| of(&inline.kind)).collect()
}

#[test]
fn what_stands_for_something_else() {
    assert_eq!(fields(&[(0, 0x35, 0x10), (0, 0x39, 0)]), ["PAGE"]);
    assert_eq!(fields(&[(0, 0x35, 0x10), (0, 0x39, 0x10)]), ["PAGE \\* roman"]);
    assert_eq!(fields(&[(0, 0x35, 0x10), (0, 0x39, 3)]), ["FILENAME"]);
    assert_eq!(
        fields(&[(0, 0x35, 0x10), (0, 0x39, 0x3f_4e11), (0, 0x32, 0x114)]),
        ["DATE \\@ \"MMMM d, yyyy\""]
    );
    assert_eq!(fields(&[(0, 0x35, 0x10), (0, 0x39, 0x1f_4e11), (0, 0x32, 0x104)]), ["August 29, 1994"]);
    assert_eq!(fields(&[(0, 0x31, 300)]), ["MERGEFIELD \"address\""]);
    let (document, losses) = read(&file(b"\xff", &[(0, 0x31, 12)]));
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Field]);
    let InlineKind::Field(field) = &paragraph(&blocks(&document)[0]).inlines[0].kind else { panic!() };
    assert_eq!(field.kind, FieldKind::Word("MERGEFIELD \"field 12\"".into()));
    assert_eq!(field.result[0].kind, InlineKind::Text("«field 12»".into()));
    // Nothing says what it is.
    assert_eq!(lost(&file(b"\xff", &[])), [(What::Object, 1)]);
}

#[test]
fn pictures() {
    let marks = |number| [(0, 0x35, 1), (0, 0x80, number), (0, 0x30, 800), (0, 0x36, 200), (1, 0x35, 0)];
    let several = [&b"BA"[..], &40_u32.to_le_bytes(), &[0; 8], &bitmap(14)].concat();
    let made = Clearlook {
        pictures: vec![(5, bitmap(0)), (9, several)],
        ..Clearlook::new(&[Area::text(&[Cell::new(b"\xff", &marks(5)), Cell::new(b"\xff", &marks(9))])])
    };
    let document = whole(&made.bytes());
    // The head, the colours and the dots, without what is between.
    let plain = bitmap(0);
    let wanted = [&plain[14..32], &plain[34..]].concat();
    assert_eq!(document.pictures.len(), 2);
    assert!(document.pictures.iter().all(|picture| *picture.data == *wanted));
    // Both headers precede both sets of pixels in a multi-image OS/2 bitmap array.
    let header = |next: u32| [&b"BA"[..], &[0; 4], &next.to_le_bytes(), &[0; 4]].concat();
    let mut first = plain[..34].to_vec();
    let mut second = first.clone();
    first[10..14].copy_from_slice(&96_u32.to_le_bytes());
    second[10..14].copy_from_slice(&104_u32.to_le_bytes());
    let array = [header(48), first, header(0), second, plain[34..].to_vec(), vec![0x77; 8]].concat();
    let made = Clearlook {
        pictures: vec![(5, array)],
        ..Clearlook::new(&[Area::text(&[Cell::new(b"\xff", &marks(5))])])
    };
    assert_eq!(&*whole(&made.bytes()).pictures[0].data, wanted.as_slice());
    let InlineKind::Picture(placed) = &paragraph(&blocks(&document)[1]).inlines[0].kind else { panic!() };
    assert_eq!((placed.picture.0, placed.width, placed.height), (1, Some(twips(800)), Some(twips(200))));
    // One is not in the file, the other not in the text.
    let made = Clearlook {
        pictures: vec![(6, bitmap(0))],
        ..Clearlook::new(&[Area::text(&[Cell::new(b"\xff", &marks(5))])])
    };
    assert_eq!(lost(&made.bytes()), [(What::Picture, 2)]);
}

#[test]
fn cells_beside_each_other_are_a_table() {
    let area = |rows: Vec<Vec<Cell>>| Area { rows, ..Area::text(&[]) };
    let [left, right] = [Cell::new(b"a\rb", &[]).wide(0, 2000), Cell::new(b"c", &[]).wide(500, 3000)];
    let framed = Cell { line: 40, outside: 1 | 2 | 4, shade: 5, ..left.clone() };
    let open = vec![left, right.clone()];
    let rows = vec![open.clone(), vec![framed, right], vec![Cell::new(b"below", &[])], open];
    let document = whole(&Clearlook::new(&[area(rows)]).bytes());
    assert_eq!(text(blocks(&document)), ["[a/b+c+a/b++c]", "below", "[a/b+c]", ""]);
    let rows = &table(&blocks(&document)[0]).rows;
    let widths = |n: usize| rows[n].cells.iter().map(|cell| cell.width).collect::<Vec<_>>();
    // The room between two cells is in the first, unless one sees where that ends.
    assert_eq!(widths(0), [2620, 3120].map(twips));
    assert_eq!(widths(1), [2160, 500, 3120].map(twips));
    let cell = &rows[1].cells[0];
    let lines = [cell.borders.top, cell.borders.right].map(|line| line.unwrap().width);
    assert_eq!((lines, cell.fill), ([twips(40), twips(10)], gray(127)));
    assert_eq!(rows[0].left, twips(-60));
}

#[test]
fn columns_are_a_section() {
    let cells =
        [Cell::new(b"wide", &[]), Cell { columns: 3, gap: 300, width: 2800, ..Cell::new(b"narrow", &[]) }];
    let document = whole(&Clearlook::new(&[Area::text(&cells)]).bytes());
    let sections: Vec<_> =
        document.sections.iter().map(|section| (section.start, section.columns.count)).collect();
    assert_eq!(sections, [(SectionStart::Page, 1), (SectionStart::Continuous, 3)]);
    assert_eq!(document.sections[1].columns.gap, twips(300));
    assert_eq!(text(&document.sections[1].blocks), ["narrow"]);
}

#[test]
fn headers_and_footers() {
    let cell = |text: &[u8]| Cell::new(text, &[]);
    let mut area = Area::text(&[cell(b"text")]);
    area.areas = vec![
        Area::inner([0, 0, 9120, 600], (1, 0, 9999), &[cell(b"head")]),
        Area::inner([0, 12_400, 9120, 600], (2, 0, 9998), &[cell(b"odd")]),
        Area::inner([0, 12_400, 9120, 600], (2, 1, 9999), &[cell(b"even")]),
    ];
    let document = whole(&Clearlook::new(&[area.clone()]).bytes());
    let section = &document.sections[0];
    assert!(document.even_pages_differ && !section.first_page_differs);
    let of = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(text);
    let some = |text: &str| Some(vec![text.to_owned()]);
    assert_eq!((of(&section.headers.other), of(&section.headers.even)), (some("head"), some("head")));
    assert_eq!((of(&section.footers.other), of(&section.footers.even)), (some("odd"), some("even")));
    assert_eq!(text(&section.blocks), ["text"]);
    // The text keeps clear of them.
    assert_eq!((section.page.margins.top, section.page.margins.bottom), (twips(2040), twips(2040)));
    assert_eq!((section.page.header, section.page.footer), (twips(1440), twips(1440)));

    // Where the first page has none, it differs.
    area.areas = vec![Area::inner([0, 0, 9120, 600], (1, 1, 9999), &[cell(b"head")])];
    let document = whole(&Clearlook::new(&[area]).bytes());
    let section = &document.sections[0];
    assert!(section.first_page_differs && !document.even_pages_differ);
    assert_eq!((of(&section.headers.first), of(&section.headers.other)), (some(""), some("head")));
}

#[test]
fn areas_beside_the_text() {
    let cell = |text: &[u8]| Cell::new(text, &[]).wide(0, 3000);
    let frame = |y, page, text: &[u8]| Area {
        border: (30, 1, 30),
        ..Area::inner([5000, y, 3000, 900], (1, page, page), &[cell(text)])
    };
    let mut area = Area::text(&[Cell::new(b"one\rtwo", &[(4, 0x50, 1)])]);
    area.areas = vec![
        frame(100, 0, b"above"),
        frame(100, 1, b"second"),
        frame(9000, 0, b"below"),
        frame(0, -2, b"none"),
    ];
    let (document, losses) = read(&Clearlook::new(&[area]).bytes());
    let of: Vec<_> =
        blocks(&document).iter().map(|block| text(std::slice::from_ref(block)).remove(0)).collect();
    assert_eq!(of, ["[above]", "one", "[below]", "", "[second]", "two"]);
    assert_eq!(paragraph(&blocks(&document)[3]).props.page_break_before, Some(true));
    assert_eq!(paragraph(&blocks(&document)[5]).props.page_break_before, None);
    let cell = &table(&blocks(&document)[0]).rows[0].cells[0];
    assert_eq!(cell.borders.left.map(|line| (line.kind, line.width)), Some((BorderKind::Single, twips(30))));
    // They are no longer where they were, and one was on no page.
    assert!(losses.iter().all(|loss| loss.what == What::Object));
    assert_eq!(losses.iter().map(|loss| loss.count).sum::<u32>(), 2);
}

#[test]
fn a_page_of_labels() {
    let label =
        |x, y, text: &[u8]| Area::inner([x, y, 3000, 1000], (1, 0, 0), &[Cell::new(text, &[]).wide(0, 2800)]);
    let mut area = Area::text(&[Cell::new(b"", &[])]);
    area.areas = vec![label(3500, 2000, b"d"), label(0, 0, b"a"), label(3500, 0, b"b"), label(0, 2000, b"c")];
    let (document, _) = read(&Clearlook::new(&[area]).bytes());
    assert_eq!(text(blocks(&document)), ["[a++b]", "", "[c++d]", ""]);
    let between = paragraph(&blocks(&document)[1]).props.line_spacing;
    assert_eq!(between, Some(LineSpacing::Exactly(twips(1000))));
}

#[test]
fn notes() {
    let number = |note| [(1, 0x35, 0x10), (1, 0x39, 15), (1, 0x3a, note)];
    let own = [(0, 0x35, 0x10), (0, 0x39, 15), (0, 0x3a, 3), (1, 0x35, 0)];
    let areas = [
        Area::text(&[Cell::new(b"a\xffb", &number(3))]),
        Area::text(&[Cell::new(b"\xff said so.", &own), Cell::new(b" \r", &[])]),
    ];
    let document = whole(&Clearlook::new(&areas).bytes());
    assert_eq!(text(blocks(&document)), ["a?b"]);
    assert_eq!(text(&document.notes[0].blocks), ["? said so."]);
    // One without a place in the text is told.
    let areas = [Area::text(&[Cell::new(b"a", &[])]), areas[1].clone()];
    assert_eq!(lost(&Clearlook::new(&areas).bytes()), [(What::Note, 1)]);
}

#[test]
fn the_oldest_files() {
    let mut area = Area::text(&[Cell::new(b"one", &[(0, 0x00, 1)])]);
    area.areas = vec![Area::inner([0, 0, 9120, 600], (1, 0, 9999), &[Cell::new(b"head", &[])])];
    let data = Clearlook::new(&[area]).old_bytes();
    let document = whole(&data);
    assert_eq!(text(blocks(&document)), ["one"]);
    assert_eq!(document.default_chars.font.as_deref(), Some("Helvetica"));
    assert_eq!(document.sections[0].headers.other.as_deref().map(text), Some(vec!["head".to_owned()]));
}

#[test]
fn template_sort_orders_are_reported() {
    for (long_orders, size) in [(0, 61), (1, 96)] {
        let mut data = file(b"Sorted addresses", &[]);
        data[0x3e] = long_orders;
        data[0x3f] = 2;
        data.splice(0x176..0x176, vec![0; 2 * size]);
        let (document, losses) = read(&data);
        assert_eq!(text(blocks(&document)), ["Sorted addresses"]);
        assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Own]);
    }
}

#[test]
fn a_file_that_breaks_off() {
    let data = Clearlook::new(&[Area::text(&[Cell::new(b"whole", &[]), Cell::new(b"broken", &[])])]).bytes();
    let (document, losses) = read(&data[..data.len() - 20]);
    assert_eq!(text(blocks(&document)), ["whole"]);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Damage]);
    // Without any text there is still a page.
    let (document, _) = read(&data[..0x180]);
    assert_eq!(text(blocks(&document)), [""]);
}

#[test]
fn the_bytes_stay() {
    let data = file(b"a", &[]);
    assert!(is_clearlook(&data));
    let file = File::parse(&data).unwrap();
    assert_eq!(file.to_bytes(), data);
    let owned = file.clone().into_owned();
    assert_eq!(owned, file);
    let mut budget = Budget::new(&Limits::default());
    let contents = owned.contents(&mut budget).unwrap();
    assert_eq!((contents.fonts.len(), contents.areas.len(), contents.broken), (2, 1, None));
    assert_eq!(File::parse(b"\xce\xce something else").unwrap_err(), Error::NotThisFormat);
    let small = Limits { memory: 1000, ..Limits::default() };
    assert!(matches!(open(&data, &small), Err(Error::Limit(_))));
}
