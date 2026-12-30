//! Files made here, and the documents that come of them.

use docmeleon_core::{Error, Length, Limits, Losses, Unit, What};
use docmeleon_describe::{File, open};
use docmeleon_text::{
    Alignment, Block, Border, BorderKind, CharProps, Document, FieldKind, Inline, InlineKind, LineSpacing,
    Paragraph, RowHeight, SectionStart, TabKind, TabLeader, TabStop, Table, Underline,
};

mod made;

use made::{Frame, INCH, MAIN, Style, file, frame, numbers, simple, styles};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document in a file of which nothing is lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// A length of a file.
fn units(n: i64) -> Length {
    Length::new(n, Unit::per_inch(INCH as u32))
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    fn one(block: &Block) -> Option<&Paragraph> {
        match block {
            Block::Paragraph(paragraph) => Some(paragraph),
            Block::Table(_) => None,
        }
    }
    blocks.iter().filter_map(one).collect()
}

fn table(block: &Block) -> &Table {
    let Block::Table(table) = block else { panic!("{block:?}") };
    table
}

fn inlines(inlines: &[Inline]) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::LineBreak => "↵".into(),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        InlineKind::Field(field) if field.kind == FieldKind::PageCount => "##".into(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(one).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| inlines(&paragraph.inlines)).collect()
}

#[test]
fn letters_and_paragraphs() {
    let data = simple(&styles(), &[(&[0], b"One\x0btwo\tthree.\nIt\x92s \x82 and \x14\x07.\n\0")]);
    let document = whole(&data);
    assert_eq!(document.info.title.as_deref(), Some("Title"));
    assert_eq!(document.info.author.as_deref(), Some("Author"));
    let section = &document.sections[0];
    // A letter of Windows has a code before it, and what is behind that is of Windows too.
    assert_eq!(texts(&section.blocks), ["One↵two→three.", "It’s ‚ and ¶•."]);
    assert_eq!((section.page.width, section.page.height), (units(61429), units(79497)));
    let margins = section.page.margins;
    assert_eq!((margins.left, margins.right), (units(7227), units(61429) - units(54202)));
    assert_eq!((margins.top, margins.bottom), (units(7227), units(79497) - units(72270)));
    // The letters of OS/2 have codes of their own.
    let document = whole(&simple(&styles(), &[(&[0], b"\x82\n\x0c\0")]));
    assert_eq!(texts(&document.sections[0].blocks), ["é", ""]);
}

#[test]
fn stacks_of_styles() {
    let mut styles = styles();
    styles.push(Style::new("Heading").font("Helvetica", 2400).look(5, 2).number(27, 236, 2));
    styles.push(Style::new("").look(6, 4));
    let runs: [(&[i32], &[u8]); 4] =
        [(&[0, 2], b"Head"), (&[0, 2, 1], b"ing\n"), (&[0], b"plain "), (&[0, 3], b"line\0")];
    let document = whole(&simple(&styles, &runs));
    let names: Vec<(&str, Option<u32>)> =
        document.styles.iter().map(|style| (&*style.name, style.based_on.map(|id| id.0))).collect();
    assert_eq!(names, [("Text", None), ("Heading", Some(0))]);
    let heading = &document.styles[1];
    assert_eq!(heading.chars.font.as_deref(), Some("Helvetica"));
    assert_eq!((heading.chars.size, heading.chars.italic), (Some(Length::points(24)), Some(true)));
    assert_eq!(heading.paras.alignment, Some(Alignment::Center));
    assert_eq!(heading.paras.line_spacing, Some(LineSpacing::Exactly(Length::points(26))));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!([all[0].style, all[1].style].map(|id| id.unwrap().0), [1, 0]);
    assert!(all[0].inlines[0].props.is_empty() && all[0].props.is_empty());
    assert_eq!(all[0].inlines[1].props, CharProps { bold: Some(true), ..CharProps::default() });
    assert_eq!(all[1].inlines[1].props.underline, Some(Underline::Single));
}

#[test]
fn how_a_paragraph_stands() {
    let mut styles = styles();
    let hanging = Style::new("Item").number(10, 76, 1000).number(11, 80, 500).number(14, 92, 1807);
    let hanging = hanging.number(16, 100, 600).below(300);
    styles.push(hanging.tabs(&[(5000, 0, b'.'), (3000, 1, b'_'), (9000, 2, 0)]).number(27, 236, 3));
    styles.push(Style::new("First").number(12, 84, 1445).number(27, 236, 1));
    let document = whole(&simple(&styles, &[(&[0, 2], b"a\n"), (&[0, 3], b"b\0")]));
    let props = document.paras_of_style(paragraphs(&document.sections[0].blocks)[0].style);
    assert_eq!((props.left, props.first_line), (Some(units(1000) + units(1807)), Some(-units(1807))));
    assert_eq!((props.right, props.alignment), (Some(units(500)), Some(Alignment::Justify)));
    assert_eq!((props.above, props.below), (Some(units(600)), Some(units(300))));
    // Tab stops count from the edge of the paragraph.
    let tab = |place, kind, leader| TabStop { position: units(place) + units(1000), kind, leader };
    let tabs = [
        tab(3000, TabKind::Right, TabLeader::Line),
        tab(5000, TabKind::Left, TabLeader::Dots),
        tab(9000, TabKind::Center, TabLeader::None),
    ];
    assert_eq!(props.tabs.as_deref(), Some(&tabs[..]));
    let props = document.paras_of_style(paragraphs(&document.sections[0].blocks)[1].style);
    assert_eq!((props.left, props.first_line), (None, Some(units(1445))));
    assert_eq!(props.alignment, Some(Alignment::Right));
}

#[test]
fn the_highest_letters_say_how_high_a_line_is() {
    let mut styles = styles();
    styles.push(Style::new("").font("Courier", 3000));
    let document = whole(&simple(&styles, &[(&[0], b"a"), (&[0, 2], b"b"), (&[0], b"\0")]));
    let props = &paragraphs(&document.sections[0].blocks)[0].props;
    assert_eq!(props.line_spacing, Some(LineSpacing::Exactly(Length::points(32))));
}

#[test]
fn pages_and_columns() {
    let mut styles = styles();
    styles.push(Style::new("Two").columns(2, 1200));
    let runs: [(&[i32], &[u8]); 4] =
        [(&[0], b"one\x0c"), (&[0], b"two\n"), (&[0, 2], b"three\nfour\x0c"), (&[0], b"five\0")];
    let document = whole(&simple(&styles, &runs));
    let sections: Vec<_> =
        document.sections.iter().map(|s| (s.start, s.columns.count, texts(&s.blocks))).collect();
    let text = |texts: &[&str]| texts.iter().map(|&text| text.to_owned()).collect::<Vec<_>>();
    assert_eq!(sections[0], (SectionStart::Page, 1, text(&["one", "two"])));
    assert_eq!(sections[1], (SectionStart::Continuous, 2, text(&["three", "four"])));
    assert_eq!(sections[2], (SectionStart::Page, 1, text(&["five"])));
    assert_eq!(document.sections[1].columns.gap, units(1200));
    let breaks = |section: usize| {
        let all = paragraphs(&document.sections[section].blocks);
        all.iter().map(|paragraph| paragraph.props.page_break_before).collect::<Vec<_>>()
    };
    assert_eq!((breaks(0), breaks(2)), (vec![None, Some(true)], vec![None]));
}

#[test]
fn headers_and_footers() {
    let mut styles = styles();
    styles.push(Style::new("").look(9, 0x20));
    let above =
        |number, text: &[u8]| frame(number, &[(&[0], text)], &[[INCH, INCH / 2, 54202, INCH - 100]; 1]);
    let numbers: [(&[i32], &[u8]); 10] = [
        (&[0], b"Page "),
        (&[0, 2], b"1"),
        (&[0], b" of "),
        (&[0, 2], b"3"),
        (&[0], b"\0Page "),
        (&[0, 2], b"2"),
        (&[0], b" of "),
        (&[0, 2], b"3"),
        (&[0], b"\0"),
        (&[0], b""),
    ];
    let main = frame(0, &[(&[0], b"one\x0ctwo\x0cthree\0")], &[MAIN; 3]);
    let frames = [
        main,
        above(1, b"first\0"),
        above(2, b"even\0"),
        frame(3, &numbers, &[[INCH, 73000, 54202, 75000]; 3]),
        above(4, b"\0"),
    ];
    let document = whole(&file(&styles, &frames, &[&[0, 1, 3], &[0, 2, 3], &[0, 3, 4]]));
    let section = &document.sections[0];
    let text = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(texts);
    assert_eq!(text(&section.headers.first), Some(vec!["first".to_owned()]));
    assert_eq!(text(&section.headers.even), Some(vec!["even".to_owned()]));
    assert_eq!(text(&section.headers.other), None);
    assert_eq!(text(&section.footers.other), Some(vec!["Page # of ##".to_owned()]));
    assert!(section.first_page_differs && document.even_pages_differ);
    assert_eq!(section.page.header, units(i64::from(INCH) / 2));
    assert_eq!(section.page.footer, units(79497) - units(75000));
}

#[test]
fn frames_beside_the_text() {
    let beside = frame(1, &[(&[0], b"beside\0")], &[[INCH, 20000, 20000, 30000]]);
    let picture = Frame { more: vec![(11, 0, vec![3; 40])], ..frame(2, &[(&[0], b"\0")], &[MAIN]) };
    let main = frame(0, &[(&[0], b"All the text.\0")], &[MAIN]);
    let (document, losses) = read(&file(&styles(), &[main, beside, picture], &[&[0, 1, 2]]));
    assert_eq!(texts(&document.sections[0].blocks), ["All the text.", "beside"]);
    assert_eq!((losses.count(What::Object), losses.count(What::Picture)), (1, 1));
}

/// A frame with a table of two columns, in one of the two ways that there are.
fn with_table(is_new: bool, stack: &[i32]) -> Frame {
    let text: &[u8] = b"before\na\nb\nc\nd\ne\nafter\0";
    let mut table = vec![0; 60];
    let rows = if is_new { 18 } else { 0 };
    table[rows..rows + 4].copy_from_slice(&[2, 0, 2, 0]);
    let (line, edges) = if is_new { (26, 60) } else { (8, 30) };
    table[line..line + 12].copy_from_slice(&numbers(&[100, 600, 200]));
    if !is_new {
        table[4..8].copy_from_slice(&numbers(&[2891]));
        table[26..30].copy_from_slice(&numbers(&[1000]));
    }
    table.resize(edges + 16, 0);
    table[edges..edges + 8].copy_from_slice(&numbers(&[3000, 8000]));
    // The first cell has two paragraphs.
    let cells = [(4, 15), (2, 0), (2, 9), (2, 6)].iter();
    let cells = cells.flat_map(|&(len, edges)| [len, 0, 0, 0, edges, 0]).collect();
    let spans = numbers(&[7, 0, 10, 4, 6, 0]);
    let kinds = if is_new { [19, 20, 21] } else { [14, 15, 16] };
    let each = if is_new { 0 } else { table.len() as i32 };
    let more = vec![(kinds[0], each, table), (kinds[1], 8, spans), (kinds[2], 6, cells)];
    Frame { more, ..frame(0, &[(stack, text)], &[MAIN]) }
}

#[test]
fn tables() {
    for is_new in [false, true] {
        let document = whole(&file(&styles(), &[with_table(is_new, &[0])], &[&[0]]));
        let blocks = &document.sections[0].blocks;
        assert_eq!(texts(blocks), ["before", "after"]);
        let table = table(&blocks[1]);
        let cells: Vec<_> = table
            .rows
            .iter()
            .map(|row| row.cells.iter().map(|cell| texts(&cell.blocks)).collect::<Vec<_>>())
            .collect();
        assert_eq!(cells, [[vec!["a", "b"], vec!["c"]], [vec!["d"], vec!["e"]]]);
        let left = if is_new { Length::ZERO } else { units(1000) };
        assert_eq!(table.rows[0].left, left);
        let widths: Vec<_> = table.rows[0].cells.iter().map(|cell| cell.width).collect();
        assert_eq!(widths, [units(3000) - left, units(8000) - units(3000)]);
        let height = if is_new { RowHeight::Auto } else { RowHeight::AtLeast(units(2891)) };
        assert_eq!(table.rows[1].height, height);
        assert_eq!(table.rows[0].padding.left, (units(600) + units(100)).scaled(1, 2));
        let lines = |row: usize, cell: usize| {
            let sides = table.rows[row].cells[cell].borders;
            [sides.left, sides.right, sides.top, sides.bottom].map(|side| side.is_some())
        };
        assert_eq!([lines(0, 0), lines(0, 1)], [[true; 4], [false; 4]]);
        assert_eq!([lines(1, 0), lines(1, 1)], [[true, false, false, true], [false, true, true, false]]);
    }
}

#[test]
fn what_is_not_known() {
    let mut styles = styles();
    styles.push(Style::new("").look(8, 0x40));
    styles.push(Style::new("").look(9, 0x20));
    let runs: [(&[i32], &[u8]); 4] = [(&[0, 2], b"a"), (&[0, 3], b"July 4"), (&[0, 9], b"b"), (&[0], b"\0")];
    let (document, losses) = read(&simple(&styles, &runs));
    assert_eq!(texts(&document.sections[0].blocks), ["aJuly 4b"]);
    assert_eq!([What::CharacterFormat, What::Field, What::Style].map(|what| losses.count(what)), [1; 3]);
}

#[test]
fn a_file_that_is_cut_off() {
    let data = simple(&styles(), &[(&[0], b"some text\0")]);
    assert_eq!(File::parse(&data[..10]), Err(Error::NotThisFormat));
    let (_, losses) = read(&data[..data.len() - 60]);
    assert!(losses.count(What::Damage) > 0);
    // Without its parts there is nothing.
    let (document, _) = read(&data[..0x50]);
    assert_eq!(document.sections.len(), 1);
}

#[test]
fn lines_around_paragraphs() {
    let mut styles = styles();
    let four = |numbers: [i32; 4]| made::numbers(&numbers);
    // Bits: kinds from 2 on, widths from 6 on, room from 10 on; here of the left side, and of those above and below.
    let style = Style::new("Lines").at(370, &0b11_0111_0111_0100_u16.to_le_bytes());
    let style =
        style.at(316, &[0, 1, 1, 3]).at(320, &four([200, 0, 100, 50])).at(340, &four([723, 0, 0, 300]));
    styles.push(style.at(372, &four([0, 0, 400, 500])));
    styles.push(
        Style::new("Shadow").at(370, &0x44_u16.to_le_bytes()).at(316, &[2]).at(320, &four([200, 0, 0, 0])),
    );
    let runs: [(&[i32], &[u8]); 3] = [(&[0], b"a\n"), (&[0, 2], b"b\nc\n"), (&[0, 3], b"d\0")];
    let (document, losses) = read(&simple(&styles, &runs));
    assert_eq!(losses.count(What::ParagraphFormat), 1);
    let all = paragraphs(&document.sections[0].blocks);
    let props: Vec<_> = all.iter().map(|p| document.paras_at(&p.props, p.style)).collect();
    let borders = props[1].borders.as_ref().unwrap();
    let line = |kind, width| Some(Border { kind, width: units(width), ..Border::default() });
    assert_eq!(borders.sides.left, line(BorderKind::Single, 200));
    assert_eq!(borders.sides.right, None);
    assert_eq!(borders.sides.top, line(BorderKind::Double, 100));
    assert_eq!(borders.sides.bottom, line(BorderKind::Dashed, 50));
    assert_eq!((borders.room.left, borders.room.bottom), (units(723), units(300)));
    // They are around both, and so is the room outside.
    assert_eq!((props[1].above, props[1].below), (Some(units(400)), None));
    assert_eq!((props[2].above, props[2].below), (None, Some(units(500))));
    assert_eq!(props[0].borders, None);
    assert!(props[3].borders.is_some());
}

#[test]
fn margins_are_around_a_table() {
    let mut styles = styles();
    styles.push(Style::new("In").number(10, 76, 2000).number(11, 80, 700));
    let document = whole(&file(&styles, &[with_table(false, &[0, 2])], &[&[0]]));
    let blocks = &document.sections[0].blocks;
    let table = table(&blocks[1]);
    assert_eq!(table.rows[0].left, units(1000) + units(2000));
    let cell = paragraphs(&table.rows[0].cells[0].blocks)[0];
    let props = document.paras_at(&cell.props, cell.style);
    assert_eq!((props.left, props.right), (Some(Length::ZERO), Some(Length::ZERO)));
    let behind = paragraphs(blocks)[1];
    assert_eq!(document.paras_at(&behind.props, behind.style).left, Some(units(2000)));
}
