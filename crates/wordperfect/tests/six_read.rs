//! What the codes of a file of WordPerfect 6 become in a document.

mod six;

use docmeleon_core::{Color, Error, How, Length, Limits, Rgb, Unit, What};
use docmeleon_packing::ole;
use docmeleon_text::*;
use docmeleon_wordperfect::six::{File, Packet, is_wordperfect, open};
use six::*;

#[test]
fn letters_and_lines() {
    let text = text![
        letters("One two"),
        SRT,
        b"three",
        [0x84],
        SRT,
        b"four",
        HRT,
        [15, 0xf0, 0x1c, 4, 0xf0, 0x81, 0x82, 0x86],
        HRT,
        HRT,
        b"a",
        end(0x14, &[], &[]),
        b"b",
        end(0x14, &[], &[0x8d]),
        b"c",
        end(0x01, &[], &[]),
        b"d",
        end(0x04, &[], &[]),
        b"e\0\0"
    ];
    assert_eq!(
        texts_of(text),
        ["One two three-four", "é\u{2019}\u{a0}\u{ad}\u{200b}", "", "ab/c d", "e"].map(str::to_owned)
    );
}

#[test]
fn what_is_not_text() {
    // What was taken out, what a code shows, and what the program alone knows.
    let text = text![
        b"a",
        [0xf1, 0, 7, 0, 0xf1],
        b"gone",
        [0xf1, 0, 8, 0, 0xf1, b'x', 0xf1, 1, 8, 0, 0xf1],
        [0xf1, 1, 7, 0, 0xf1],
        b"b",
        [0x8d, b'n', b'o', 0x8e],
        // It has no end.
        [0xf1, 0, 9, 0, 0xf1],
        b"c",
        group(0xe2, 0, &[1, 2, 3]),
        group(0xda, 4, &[0]),
        b"12",
        group(0xda, 5, &[]),
        b"d",
        group(0xd4, 0x20, &[]),
        b"May 5",
        group(0xd4, 0x21, &[]),
    ];
    assert_eq!(texts_of(text), ["abc[PageNumber]d[Date]"]);
}

#[test]
fn looks_of_characters() {
    let mut deleted = group(0xd4, 0x18, &[1, 2, 3]);
    deleted[4] = 0x40;
    let text = text![
        code(0xd4, 0x1a, &[1], &words(&[0, 0, 0, 500]), &[]),
        b"a",
        code(0xd4, 0x1b, &[0], &words(&[900, 0, 0, 898]), &[]),
        on(12),
        b"b",
        group(0xd4, 0x18, &[255, 0, 0]),
        deleted,
        code(0xd4, 0x1a, &[2], &words(&[900, 0, 0, 898]), &[]),
        off(12),
        b"c",
        [0xfb, 0, 255, 0, 100, 0xfb],
        b"d",
        [0xfc, 0, 0, 0, 100, 0xfc],
        on(5),
        on(14),
        b"e",
        off(14),
        off(5),
        group(0xd4, 0x1c, b"NL"),
        b"f"
    ];
    let document = read(vec![font("Arial"), font("Palatino Italic")], text);
    let p = paragraphs(&document.sections[0].blocks)[0];
    let look = |i: usize| p.inlines[i].props.over(&document.default_chars);
    let size = |i: usize| look(i).size.unwrap().in_units(Unit::per_inch(3600));
    assert_eq!(words_of(&p.inlines), "abcdef");
    assert_eq!([0, 1, 2].map(size), [500, 900, 900]);
    assert_eq!([0, 1, 2].map(|i| look(i).font.unwrap().to_string()), ["Arial", "Arial", "Palatino"]);
    assert_eq!(
        [0, 1, 2].map(|i| (look(i).bold, look(i).italic)),
        [(Some(false), Some(false)), (Some(true), Some(false)), (Some(false), Some(true))]
    );
    let rgb = |red, green, blue| Some(Color::Rgb(Rgb::from_bytes([red, green, blue])));
    assert_eq!([look(1).color, look(2).color], [Some(Color::Auto), rgb(255, 0, 0)]);
    assert_eq!([look(2).background, look(3).background], [None, rgb(0, 255, 0)]);
    assert_eq!([look(4).background, look(4).underline.map(|_| Color::Auto)], [None, Some(Color::Auto)]);
    assert_eq!((look(4).underline, look(4).position), (Some(Underline::Single), Some(Position::Super)));
    assert_eq!(look(5).language.as_deref(), Some("nl-NL"));
}

#[test]
fn the_text_starts_after_the_first_style() {
    let text = text![
        group(0xdd, 0x0a, &[0, 0, 0x21]),
        group(0xd3, 5, &[1]),
        code(0xd4, 0x1b, &[0], &words(&[550, 0, 0, 550]), &[]),
        group(0xdd, 0x0b, &[]),
        b"a",
        HRT,
        group(0xd3, 5, &[2]),
        b"b"
    ];
    let packets = vec![font("Univers"), parent(0x25, &[1], &words(&[700]))];
    let document = read(packets, text);
    assert_eq!(document.default_paras.alignment, Some(Alignment::Justify));
    assert_eq!(document.default_chars.font.as_deref(), Some("Univers"));
    assert_eq!(document.default_chars.size, Some(Length::new(550, Unit::per_inch(3600))));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!([all[0].props.alignment, all[1].props.alignment], [None, Some(Alignment::Center)]);
}

#[test]
fn paragraphs_have_indents_and_room() {
    let signed = |n: i16| n.to_le_bytes();
    let text = text![
        group(0xd3, 0x0c, &signed(600)),
        group(0xd3, 0x0d, &signed(300)),
        group(0xd3, 0x0b, &signed(-600)),
        group(0xd3, 0x0a, &[0, 0x80, 1, 0, 24, 0]),
        group(0xd3, 0x01, &[0, 0x80, 1, 0]),
        group(0xd1, 0x06, &[1]),
        b"a",
        code(0xe0, 0x11, &[], &[], &words(&[1800])),
        b"b",
        HRT,
        group(0xd3, 0x0c, &signed(0)),
        group(0xd3, 0x0d, &signed(0)),
        group(0xd3, 0x0b, &signed(0)),
        group(0xd3, 0x0a, &[0, 0, 1, 0]),
        group(0xd3, 0x01, &[0, 0, 1, 0]),
        group(0xd3, 0x00, &[240, 0]),
        code(0xe0, 0x30, &[], &[], &words(&[1800])),
        b"c",
        HRT,
        group(0xd3, 0x00, &[0, 0, 200, 0]),
        b"d"
    ];
    let document = read(Vec::new(), text);
    let all = paragraphs(&document.sections[0].blocks);
    let props = |i: usize| all[i].props.over(&document.default_paras);
    assert_eq!(words_of(&all[0].inlines), "a^b");
    let first = props(0);
    let lengths = [first.left, first.right, first.first_line].map(|n| n.unwrap_or_default());
    assert_eq!(lengths, [600, 300, -600].map(wpu));
    // Half a line more, and 24 units.
    assert_eq!(first.below, Some(wpu(117 + 24)));
    assert_eq!(first.line_spacing, Some(LineSpacing::Multiple(Lines::new(3, 2))));
    assert_eq!(first.widow_control, Some(true));
    assert_eq!((words_of(&all[1].inlines).as_str(), props(1).left), ("c", Some(wpu(600))));
    assert_eq!(props(1).line_spacing, Some(LineSpacing::Exactly(wpu(240))));
    assert_eq!((props(2).left, props(2).below), (Some(Length::ZERO), Some(Length::ZERO)));
    assert_eq!(props(2).line_spacing, Some(LineSpacing::AtLeast(wpu(200))));
}

#[test]
fn indents_from_both_sides() {
    let tab = |which, to: &[u16]| code(0xe0, which, &[], &[], &words(to));
    // The right edge moves as much as this code moves the left one, also after other codes.
    let text = text![
        tab(0x38, &[1800]),
        b"a",
        HRT,
        tab(0x30, &[1800]),
        tab(0x00, &[1200, 1800]),
        tab(0x38, &[1800]),
        b"b",
        HRT,
        tab(0x30, &[1800]),
        tab(0x38, &[2100]),
        b"c",
    ];
    let document = read(Vec::new(), text);
    let edges = |p: &Paragraph| {
        let props = p.props.over(&document.default_paras);
        [props.left, props.right].map(Option::unwrap)
    };
    let all: Vec<_> = paragraphs(&document.sections[0].blocks).iter().map(|p| edges(p)).collect();
    assert_eq!(all, [[600, 600], [600, 600], [900, 300]].map(|edges| edges.map(wpu)));
}

#[test]
fn tabs_go_to_their_stops() {
    // From the left margin on: one with dots, the next two each 600 further, and one of another kind.
    let mut stops = vec![1, 0xb0, 4, 3];
    stops.extend([0x30, 8, 7, 0x82, 0x58, 2, 2, 0x50, 0x14]);
    let text = text![
        group(0xd3, 4, &stops),
        b"a",
        code(0xe0, 0x11, &[], &[], &words(&[1800])),
        b"b",
        group(0xe0, 0x91, &[]),
        b"c",
        HRT,
        code(0xe0, 0x82, &[], &[], &[]),
        b"d",
        [0x88],
    ];
    let document = read(Vec::new(), text);
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(texts(&document.sections[0].blocks), ["a^b^c", "^d"]);
    let stops = |i: usize| -> Vec<_> {
        let props = all[i].props.over(&document.default_paras);
        props.tabs.iter().flatten().map(|tab| (tab.position, tab.kind, tab.leader)).collect()
    };
    assert_eq!(
        stops(0),
        [
            (wpu(600), TabKind::Left, TabLeader::Dots),
            (wpu(1200), TabKind::Left, TabLeader::Dots),
            (wpu(1800), TabKind::Left, TabLeader::Dots),
            (wpu(4000), TabKind::Right, TabLeader::None)
        ]
    );
    assert_eq!(stops(1).last(), Some(&(wpu(7800), TabKind::Right, TabLeader::Dots)));
}

#[test]
fn stops_before_the_place_where_lines_start() {
    let tab = |which, to: u16| code(0xe0, which, &[], &[], &words(&[to]));
    // Text from the edge to a stop, and to where the other lines start: two stops further, or at the next.
    let text = text![
        b"a",
        tab(0x11, 1800),
        b"b",
        tab(0x30, 3000),
        text![b"c", HRT, b"d"],
        tab(0x30, 1800),
        text![b"e", HRT, tab(0x30, 1800), tab(0x30, 2400), b"f"],
    ];
    let document = read(Vec::new(), text);
    let all = paragraphs(&document.sections[0].blocks);
    let stops = |i: usize| -> Vec<_> {
        all[i].props.over(&document.default_paras).tabs.iter().flatten().map(|tab| tab.position).collect()
    };
    // A program that takes that place for a stop has no usual ones before it.
    assert_eq!(stops(0), [600, 1200, 1800].map(wpu));
    assert_eq!([stops(1), stops(2)], [[], []]);
}

/// The lines below the first one start further in, but there are none: a stop there would be in the way of the dots.
#[test]
fn a_line_of_a_table_of_contents() {
    let line = |text: &[u8]| {
        text![
            code(0xd4, 0x34, &[1, 2], &[1], &[]),
            group(0xd4, 0x35, &[]),
            code(0xe0, 0x30, &[], &[], &words(&[2400])),
            code(0xe0, 0x00, &[], &[], &words(&[1800, 2400])),
            text,
            group(0xd4, 0x36, &[]),
            group(0xd4, 0x37, &[]),
            code(0xe0, 0x82, &[], &[], &[]),
            b"4",
            HRT,
        ]
    };
    let text = [line(b"Head"), line(b"A long head that goes on after where the lines below it would start")]
        .concat();
    let document = read(vec![packet(0x07, wide("other.wpd")), packet(0x17, wide("place"))], text);
    let blocks = &document.sections[0].blocks;
    // A link that starts before the indent is still there.
    assert_eq!(texts(&blocks[..1]), ["[other.wpd#place: Head]^4"]);
    let sides: Vec<_> = paragraphs(blocks)
        .iter()
        .map(|p| p.props.over(&document.default_paras))
        .map(|props| [props.left, props.first_line].map(Option::unwrap))
        .collect();
    assert_eq!(sides[..2], [[600, 0], [1200, -600]].map(|sides| sides.map(wpu)));
}

#[test]
fn pages_with_headers_and_numbers() {
    let mut form = vec![0, 0, 0];
    form.extend(words(&[14032, 9921]));
    let texts_at = |text: &[u8]| Packet::of_text(text);
    let packets = vec![texts_at(b"head"), texts_at(b"even"), packet(0x62, wide("- "))];
    let text = text![
        group(0xd1, 0x11, &form),
        group(0xd1, 0, &words(&[900])),
        group(0xd2, 0, &words(&[1000])),
        group(0xd2, 1, &words(&[1100])),
        code(0xd6, 0, &[1], &[1], &[]),
        code(0xd6, 1, &[2], &[2], &[]),
        group(0xd8, 2, &[1, 0, 5, 0]),
        group(0xd9, 2, &[0, 3]),
        group(0xd1, 2, &[4]),
        b"a",
        HPG,
        group(0xd1, 5, &[1]),
        b"b"
    ];
    let document = read(packets, text);
    assert_eq!(document.sections.len(), 2);
    let [first, second] = &document.sections[..] else { panic!() };
    assert_eq!([first.page.width, first.page.height], [9921, 14032].map(wpu));
    assert_eq!([first.page.margins.left, first.page.margins.right], [1000, 1100].map(wpu));
    assert_eq!((first.first_page, first.page_numbers), (Some(5), NumberKind::LowerRoman));
    assert!(document.even_pages_differ && first.first_page_differs);
    assert_eq!(first.headers.other.as_deref().map(texts), Some(vec!["head".to_owned()]));
    assert_eq!(first.headers.even.as_deref().map(texts), Some(vec!["even".to_owned()]));
    assert_eq!([first.align, second.align], [VerticalAlign::Top, VerticalAlign::Middle]);
}

#[test]
fn columns_are_as_wide_as_the_file_says() {
    let three = [0, 0, 0, 1, 0, 3, 1, 0xd0, 7, 1, 44, 1, 0, 0, 0x80, 1, 44, 1, 0, 0, 0x80];
    let text = text![
        b"a",
        HRT,
        group(0xd2, 2, &three),
        b"b",
        HCOL,
        b"c",
        HRT,
        group(0xd2, 2, &[0, 0, 0, 1, 0, 1]),
        b"d"
    ];
    let document = read(Vec::new(), text);
    let columns = |i: usize| &document.sections[i].columns;
    assert_eq!([0, 1, 2].map(|i| columns(i).count), [1, 3, 1]);
    // The first is 2000 wide, there are 300 between two, and the others have half of what is left.
    let widths: Vec<_> = columns(1).uneven.iter().map(|column| column.width).collect();
    assert_eq!(widths, [2000, 2600, 2600].map(wpu));
    assert_eq!(texts(&document.sections[1].blocks), ["b", "[Column]c"]);
}

#[test]
fn a_column_with_only_room() {
    let two = [0, 0, 0, 1, 0, 2, 0, 0, 0x80, 1, 44, 1, 0, 0, 0x80];
    let text = text![b"a", HRT, group(0xd2, 2, &two), code(0xd4, 5, &[], &[0, 60, 0], &[]), HCOL, b"b"];
    let document = read(Vec::new(), text);
    let blocks = &document.sections[1].blocks;
    assert_eq!(texts(blocks), ["", "[Column]b"]);
    assert_eq!(paragraphs(blocks)[0].props.above, Some(wpu(60)));
}

#[test]
fn notes_marks_and_links() {
    let note = text![group(0xda, 0x0e, &[0]), b"1", group(0xda, 0x0f, &[]), b"below"];
    let packets = vec![
        Packet::of_text(&note),
        packet(0x09, [&[0, 0, 0x10, 0][..], &wide("here")].concat()),
        packet(0x09, [&[0, 0, 0, 0][..], &wide("point")].concat()),
        packet(0x07, wide("other.wpd")),
        packet(0x17, wide("place")),
    ];
    let text = text![
        code(0xd4, 0x25, &[2], &[], &[]),
        b"a",
        code(0xd4, 0x25, &[2], &[], &[]),
        code(0xd4, 0x25, &[3], &[], &[]),
        code(0xd7, 0, &[1], &[], &[]),
        b"1",
        group(0xd7, 1, &[]),
        code(0xd7, 2, &[1], &[], &[]),
        b"1",
        group(0xd7, 3, &[]),
        code(0xd4, 0x34, &[4, 5], &[1], &[]),
        group(0xd4, 0x35, &[]),
        b"b",
        HRT,
        b"c",
        group(0xd4, 0x36, &[]),
        group(0xd4, 0x37, &[]),
        b"d",
    ];
    let document = read(packets, text);
    let blocks = &document.sections[0].blocks;
    assert_eq!(
        texts(blocks),
        [
            "{Start(\"here\")}a{End(\"here\")}{Start(\"point\")}{End(\"point\")}[0][1][other.wpd#place: b]",
            "[other.wpd#place: c]d"
        ]
    );
    let notes: Vec<_> = document.notes.iter().map(|note| (note.kind, texts(&note.blocks).concat())).collect();
    assert_eq!(
        notes,
        [(NoteKind::Footnote, "[#]below".to_owned()), (NoteKind::Endnote, "[#]below".to_owned())]
    );
}

#[test]
fn tables() {
    let text = text![
        table_on(2, &[], &[1200, 2400, 1200]),
        // One line as a heading, 300 high. The first cell is two columns wide and two rows high.
        end(0x0b, &[], &[0x80, 6, 44, 1, 0x80, 0x85, 2, 2, 0x85]),
        b"a",
        end(0x0a, &[], &[0x84, 3, 2, 2, 0, 0x10, 0, 0, 0x84, 0x86, 0, 0, 0, 0, 0, 0, 255, 100, 0x86]),
        b"b",
        end(0x0b, &[], &[0x85, 0x82, 0x81, 0x85]),
        end(0x0a, &[1], &[0x8b, 3, 0x8b]),
        b"c",
        [0xc5],
        b"d",
        [0xc6],
        b"e",
        HRT,
        b"f",
        [0xc6, 0xbf],
        b"g"
    ];
    let document = read(vec![line(48)], text);
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["|a|b|", "||c|", "|d|e/f||", "g"]);
    let Block::Table(table) = &blocks[0] else { panic!("no table") };
    let [first, second, third] = &table.rows[..] else { panic!("other rows") };
    assert_eq!(
        (first.alignment, first.heading, first.height),
        (Alignment::Center, true, RowHeight::Exactly(wpu(300)))
    );
    assert_eq!([&first.cells[0], &first.cells[1]].map(|cell| cell.width), [3600, 1200].map(wpu));
    assert_eq!(
        [first, second, third].map(|row| row.cells[0].join),
        [CellJoin::First, CellJoin::WithAbove, CellJoin::None]
    );
    assert_eq!(first.cells[1].align, VerticalAlign::Bottom);
    let b = paragraphs(&first.cells[1].blocks)[0];
    assert_eq!(b.props.over(&document.default_paras).alignment, Some(Alignment::Center));
    assert_eq!(b.inlines[0].props.bold, Some(true));

    // Nothing is said of most lines, so they are WordPerfect's single ones. Nothing is within the cell of two rows.
    let single = |border: Option<Border>| border.map(|border| border.width);
    let sides = |cell: &Cell| {
        let Sides { top, right, bottom, left } = cell.borders;
        [top, left, bottom, right].map(single)
    };
    let usual = Some(wpu(16));
    assert_eq!(sides(&first.cells[0]), [usual, usual, None, usual]);
    // The line above a cell counts, not the one below the other cell.
    let thick = Some(wpu(48));
    assert_eq!(sides(&first.cells[1]), [usual, usual, thick, usual]);
    assert_eq!(sides(&second.cells[0]), [None, usual, usual, None]);
    assert_eq!(sides(&second.cells[1]), [thick, None, usual, None]);
    assert_eq!(sides(&third.cells[2]), [usual; 4]);
}

#[test]
fn pictures_and_boxes() {
    let picture = b"\xffWPC\x10\0\0\0\x01\x16\x02\0\0\0\0\0rest".to_vec();
    let packets = vec![
        packet(0x6f, picture),
        parent(0x40, &[1], &[]),
        Packet::of_text(b"below"),
        Packet::of_text(b"inside"),
    ];
    let a_box = |kind: u8, content: u8, packets: &[u16]| {
        let mut data = vec![0; 18];
        // Where it stands, and what is in it. The width and the height are of the box itself.
        data.extend(words(&[0x6000]));
        data.extend(words(&[8, 0x0c00]));
        data.extend([0, 0x58, 2, 0, 0x2c, 1]);
        data.extend(words(&[3, 0x4000]));
        data.push(content);
        code(0xdf, kind, packets, &data, &[])
    };
    let text = text![b"a", a_box(0, 3, &[0, 2]), b"b", HRT, b"c", a_box(1, 1, &[0, 4, 3]), b"d"];
    let (document, losses) = read_file(&file(packets, text));
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["a*b", "cd", "inside", "below"]);
    let InlineKind::Picture(placed) = &paragraphs(&blocks[..1])[0].inlines[1].kind else { panic!() };
    assert_eq!([placed.width, placed.height], [Some(wpu(600)), Some(wpu(300))]);
    assert_eq!(document.pictures[0].kind, PictureKind::Wpg);
    assert_eq!(kinds(&losses), [(What::Object, How::Replaced, 1)]);
}

#[test]
fn a_picture_lies_in_its_box() {
    let one = 1_i32 << 16;
    let longs = |all: &[i32]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
    // What a code says of a box of 600 by 300 and the picture in it, after flags.
    let of = |inside: Vec<u8>, sides: &[u8]| {
        let packets = vec![
            packet(0x6f, b"\xffWPC\x10\0\0\0\x01\x16\x02\0\0\0\0\0rest".to_vec()),
            parent(0x40, &[1], &[]),
        ];
        let mut data = vec![0; 18];
        data.extend(words(&[0x6000]));
        data.extend(words(&[8, 0x0c00]));
        data.extend([0, 0x58, 2, 0, 0x2c, 1]);
        let content = [&words(&[0x7000])[..], &[3], &words(&[inside.len() as u16]), &inside, sides].concat();
        data.extend(words(&[content.len() as u16]));
        data.extend(content);
        let (document, losses) = read_file(&file(packets, code(0xdf, 0, &[0, 2], &data, &[])));
        let InlineKind::Picture(placed) = &paragraphs(&document.sections[0].blocks)[0].inlines[0].kind else {
            panic!()
        };
        assert_eq!([placed.width, placed.height], [Some(wpu(600)), Some(wpu(300))]);
        let Sides { left, right, top, bottom } = placed.crop;
        ([left, right, top, bottom], kinds(&losses))
    };
    let own = words(&[100, 100]);
    let cut = |sides: [i64; 4]| (sides.map(wpu), Vec::new());
    let plain = [&words(&[0x4000])[..], &own].concat();
    // In the middle, at the left, and as large as the box.
    assert_eq!(of(plain.clone(), &[0, 0]), cut([-150, -150, 0, 0]));
    assert_eq!(of(plain.clone(), &[3, 0]), cut([0, -300, 0, 0]));
    assert_eq!(of(plain, &[0x10, 0x10]), cut([0; 4]));
    // Twice as large, and a tenth of its height up.
    let larger = [&words(&[0x5800])[..], &own, &longs(&[2 * one, 2 * one, 0, one / 10])].concat();
    assert_eq!(of(larger, &[0, 0]), cut([0, 0, 180, 120]));
    // Turned over, or turned.
    let other = vec![(What::Picture, How::Approximated, 1)];
    assert_eq!(of([&words(&[0x6000])[..], &own, &[0x40, 0x40]].concat(), &[0, 0]).1, other);
    assert_eq!(of([&words(&[0x4400])[..], &own, &longs(&[90 * one])].concat(), &[0, 0]).1, other);
}

#[test]
fn drawn_lines() {
    // Across: 0x0d is from margin to margin, 0x09 in the middle, 0 at a place. Down: 2 is on the line of the text.
    let rule = |flags: u8, across: u8, down: u8, last: &[u8]| {
        let place =
            [&[flags, across][..], &words(&[1500]), &[1, down], &words(&[1200, 40, 600, 0, 0])].concat();
        let data = [&[0; 14][..], &words(&[place.len() as u16]), &place, &words(&[5]), last].concat();
        code(0xdf, 3, &[0, 0], &data, &[])
    };
    let red = [1, 255, 0, 0, 100];
    let text = text![
        rule(0, 0x0d, 2, &[0; 5]),
        HRT,
        rule(2, 0x09, 2, &red),
        HRT,
        rule(2, 0, 2, &red),
        HRT,
        rule(0, 0x0d, 2, &[0; 5]),
        b"text",
        HRT,
        // At a place on the page, and an upright one.
        rule(0, 0x0d, 0, &[0; 5]),
        rule(1, 0x0d, 2, &[0; 5]),
        b"end"
    ];
    let (document, losses) = read_file(&file(Vec::new(), text));
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["", "", "", "text", "end"]);
    let all: Vec<_> = paragraphs(blocks)
        .iter()
        .map(|p| {
            let props = p.props.over(&document.default_paras);
            let line = props.borders.and_then(|borders| borders.sides.bottom);
            (line.map(|line| (line.width, line.color)), props.left.unwrap(), props.right.unwrap())
        })
        .collect();
    let red = Color::Rgb(Rgb::from_bytes([255, 0, 0]));
    assert_eq!(all[0], (Some((wpu(16), Color::Auto)), wpu(0), wpu(0)));
    assert_eq!(all[1], (Some((wpu(40), red)), wpu(3600), wpu(3600)));
    assert_eq!(all[2], (Some((wpu(40), red)), wpu(300), wpu(6900)));
    // One with text is as wide as the text can be.
    assert_eq!(all[3], (Some((wpu(16), Color::Auto)), wpu(0), wpu(0)));
    assert_eq!(all[4].0, None);
    assert_eq!(kinds(&losses), [(What::Object, How::Dropped, 2), (What::Object, How::Approximated, 4)]);
}

#[test]
fn codes_before_the_first_letter() {
    let packets = vec![packet(0x09, [&[0, 0, 0, 0][..], &wide("point")].concat())];
    let centred = group(0xd3, 5, &[2]);
    // They hold for the paragraph if only a mark is before them, and for the next one after a letter.
    let text = text![
        code(0xd4, 0x25, &[1], &[], &[]),
        centred,
        b"a",
        HRT,
        group(0xd3, 5, &[0]),
        b"b",
        centred,
        HRT,
        b"c"
    ];
    let document = read(packets, text);
    let alignment = |p: &Paragraph| p.props.over(&document.default_paras).alignment;
    let all: Vec<_> = paragraphs(&document.sections[0].blocks).iter().map(|p| alignment(p)).collect();
    assert_eq!(all, [Alignment::Center, Alignment::Left, Alignment::Center].map(Some));
}

#[test]
fn text_that_is_further_down() {
    let down = |by: i16| {
        let [low, high] = by.to_le_bytes();
        code(0xd4, 5, &[], &[0, low, high], &[])
    };
    let text = text![
        down(60),
        b"a",
        HRT,
        // Below the paragraph before it, where all room between two is.
        down(100),
        b"b",
        down(40),
        HRT,
        // Up into the room above it, and then further than that.
        down(-30),
        b"c",
        HRT,
        down(-20),
        b"d",
        down(20),
        HRT,
        // In one line all is as high, but where it ends counts.
        b"e",
        down(-40),
        b"2",
        down(40),
        b"f",
        down(-40),
        b"2",
        down(50),
        HRT,
        b"g",
        HPG,
        down(50),
        b"h"
    ];
    let (document, losses) = read_file(&file(Vec::new(), text));
    let all = document.sections.iter().flat_map(|section| paragraphs(&section.blocks));
    let room = |p: &Paragraph| [p.props.above, p.props.below].map(Option::unwrap_or_default);
    let room: Vec<_> = all.map(room).collect();
    let expected = [[60, 100], [0, 10], [0, 0], [0, 0], [0, 10], [0, 0], [50, 0]];
    assert_eq!(room, expected.map(|both| both.map(wpu)));
    assert_eq!(kinds(&losses), [(What::ParagraphFormat, How::Dropped, 3)]);
}

#[test]
fn a_table_that_is_further_down() {
    let table = text![code(0xd4, 5, &[], &[0, 60, 0], &[]), table_on(0, &[], &[1200]), [0xc5], b"in", [0xbf]];
    // The room is below the paragraph before it, if there is one. There is no line without text above it.
    for (before, room, lost) in [(text![b"a", HRT], Some(wpu(60)), 0), (Vec::new(), None, 1)] {
        let (document, losses) = read_file(&file(Vec::new(), text![before, table, b"b"]));
        let blocks = &document.sections[0].blocks;
        assert_eq!(texts(blocks).last().unwrap(), "b");
        let first = match &blocks[0] {
            Block::Paragraph(first) => first.props.below,
            Block::Table(_) => None,
        };
        assert_eq!((first, losses.iter().count(), blocks.len()), (room, lost, 3 - lost));
    }
}

#[test]
fn places_in_a_box() {
    // A table that stands 225 from the edge of the box, wherever that is.
    let inside = text![
        group(0xd4, 0x2a, &[0, 4, 225, 0, 0, 0, 0, 100, 2, 0, 0, 0]),
        group(0xd4, 0x2c, &[&[0][..], &words(&[1200, 100, 100, 0, 0, 0])].concat()),
        group(0xd4, 0x2b, &[]),
        end(0x0b, &[], &[]),
        b"in",
        [0xbf]
    ];
    // Like a letter, with a text in it.
    let data = [&[0; 18][..], &words(&[0x6000, 4, 0x4000]), &[7, 2], &words(&[3, 0x4000]), &[1]].concat();
    let text = text![b"a", HRT, code(0xdf, 0, &[0, 1], &data, &[]), HRT, b"b"];
    let document = read(vec![Packet::of_text(&inside)], text);
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["a", "|in|", "b"]);
    let Block::Table(table) = &blocks[1] else { panic!("no table") };
    assert_eq!(table.rows[0].left, wpu(225));
}

#[test]
fn what_the_document_says_of_itself() {
    let field = |tag: u16, kind: u16, data: &[u8]| {
        let data = [&words(&[tag, kind])[..], &wide("Name"), data].concat();
        [words(&[data.len() as u16 + 2]), data].concat()
    };
    let summary = [
        field(17, 1, &wide("Title")),
        field(5, 1, &wide("Someone")),
        field(46, 1, &wide("")),
        field(14, 4, &[0xcf, 7, 1, 2]),
        field(99, 1, &wide("Other")),
    ];
    let (document, losses) = read_file(&file(vec![packet(0x12, summary.concat())], b"a".to_vec()));
    assert_eq!(
        document.info,
        Info { title: Some("Title".to_owned()), author: Some("Someone".to_owned()), ..Info::default() }
    );
    assert_eq!(kinds(&losses), [(What::Info, How::Dropped, 2)]);
}

#[test]
fn files_that_are_not_these() {
    let good = file(Vec::new(), b"a".to_vec());
    let with = |at: usize, byte: u8| {
        let mut data = good.clone();
        data[at] = byte;
        open(&data, &Limits::default()).err()
    };
    assert_eq!(with(0, 0), Some(Error::NotThisFormat));
    assert_eq!(with(9, 22), Some(Error::NotThisFormat));
    assert_eq!(with(10, 0), Some(Error::UnsupportedVersion));
    assert_eq!(with(12, 1), Some(Error::Protected));
    assert_eq!(open(&good[..12], &Limits::default()).err(), Some(Error::NotThisFormat));
}

#[test]
fn a_document_in_an_ole_file() {
    let around = |name: &str| {
        let mut writer = ole::Writer::new([0; 16]);
        writer.add("Other", vec![1; 5000]);
        writer.add(name, file(Vec::new(), b"a".to_vec()));
        writer.finish().expect("a file")
    };
    let data = around("PerfectOffice_MAIN");
    assert_eq!(File::parse(&data).map(|file| file.to_bytes()), Ok(data.clone()));
    let (document, losses) = read_file(&data);
    assert_eq!((texts(&document.sections[0].blocks), losses.is_empty()), (vec!["a".to_owned()], true));
    assert!(is_wordperfect(&data) && !is_wordperfect(&around("WordDocument")));
}
