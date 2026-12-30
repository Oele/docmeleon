//! What a document has of a file, from files made here block by block.

mod made;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_papyrus::{File, is_papyrus, open};
use docmeleon_text::{
    Alignment, Block, Bookmark, Break, CellJoin, Document, FieldKind, Inline, InlineKind, LineSpacing, Lines,
    NumbersAgain, Paragraph, PictureKind, Position, RowHeight, StyleKind, TabKind, TabLeader, Table,
    Underline,
};

use made::{
    AT_SPACE, BODY, BREAK, CELL, END, FOOTER, FREE, HEADER, MAIN, Maker, NEW, NOTES, NOW, PAGE, TEMPLATE,
    WITHIN, bytes, code, letters, number, set,
};

const MAC: Maker = Maker { version: 5010, is_big: true };
const ATARI: Maker = Maker { version: 3550, is_big: true };
const FIRST: Maker = Maker { version: 2001, is_big: true };

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).expect("a file")
}

/// The document of a file of which nothing is lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// What was lost, in the order of its kinds.
fn lost(losses: &Losses) -> Vec<(What, How)> {
    let mut all: Vec<(What, How)> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    all.sort();
    all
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
        Block::Paragraph(_) => panic!("a paragraph"),
    }
}

/// The text of inlines, with a sign for what is no text.
fn said(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::LineBreak => "↵".into(),
        InlineKind::Break(Break::Page) => "⇟".into(),
        InlineKind::Break(Break::Column) => "⇥".into(),
        InlineKind::Note(note) => format!("[{}]", note.0),
        InlineKind::NoteNumber => "[#]".into(),
        InlineKind::Picture(placed) => format!("[picture {}]", placed.picture.0),
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("<{name}>"),
        InlineKind::Bookmark(Bookmark::End(name)) => format!("</{name}>"),
        InlineKind::Field(field) => {
            let kind = match &field.kind {
                FieldKind::Link(to) => format!("to {to}"),
                FieldKind::Word(word) => word.clone(),
                other => format!("{other:?}"),
            };
            format!("{{{kind}: {}}}", said(&field.result))
        }
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    let of = |block: &Block| match block {
        Block::Paragraph(paragraph) => said(&paragraph.inlines),
        Block::Table(table) => {
            let row = |row: &docmeleon_text::Row| {
                row.cells.iter().map(|cell| texts(&cell.blocks).join("/")).collect::<Vec<_>>().join("|")
            };
            table.rows.iter().map(row).collect::<Vec<_>>().join("||")
        }
    };
    blocks.iter().map(of).collect()
}

fn body(document: &Document) -> Vec<String> {
    document.sections.iter().flat_map(|section| texts(&section.blocks)).collect()
}

fn rgb(bytes: [u8; 3]) -> Color {
    Color::Rgb(Rgb::from_bytes(bytes))
}

/// So many dots, of which there are 90 in an inch.
fn dots(count: i64) -> Length {
    Length::points(count).scaled(4, 5)
}

#[test]
fn only_its_own_files() {
    let data = NOW.plain(&[], &[]);
    assert!(is_papyrus(&data));
    let file = File::parse(&data).expect("a file");
    assert_eq!((file.version(), file.to_bytes()), (8027, data.clone()));
    assert_eq!(file.into_owned().version(), 8027);
    for other in
        [&b""[..], b"PAP1", b"PAP1\x1f\x5b\x0f\xa0XX", b"PAP1\0\0\0\0\0\0", b"PAP2\x1f\x5b\x0f\xa0BB"]
    {
        assert!(!is_papyrus(other), "{other:?}");
        assert_eq!(File::parse(other), Err(Error::NotThisFormat));
    }
}

#[test]
fn lines_become_paragraphs() {
    for maker in [NOW, MAC, ATARI, FIRST] {
        let document = whole(&maker.plain(
            &[
                maker.line(NEW | AT_SPACE, &[letters("one")]),
                maker.line(WITHIN, &[letters("two\u{ad}")]),
                maker.line(BREAK, &[letters("three")]),
                maker.line(END, &[letters("four\t")]),
                maker.text(&[]),
                maker.line(NEW, &[letters("five")]),
            ],
            &[],
        ));
        // A hyphen that may be there has a code of its own; as a letter it is no code.
        assert_eq!(body(&document), ["one two\u{ad}three↵four»", "", "five"], "{maker:?}");
        let section = &document.sections[0];
        assert_eq!((section.page.width, section.page.height), (Length::points(200), Length::points(300)));
        let margins = section.page.margins;
        let expected = [dots(50), dots(20), dots(30), dots(40)];
        assert_eq!([margins.left, margins.top, margins.right, margins.bottom], expected, "{maker:?}");
        assert_eq!((section.first_page, document.even_pages_differ), (None, false));
    }
}

#[test]
fn letters_of_old_files() {
    let maker = ATARI;
    let fonts: Vec<u8> = [&[0b101][..], &[0; 31], &[9, 0x7f], b"SWISS_*Z", &[6], b"Letter"].concat();
    // Fonts 0 and 2 have names.
    let line = [vec![0x0d, 2], vec![0x84, 0, b'b', 0x9e, 0], vec![0x0d, 0], letters("x")];
    let document = whole(&maker.plain(&[maker.text(&line)], &[maker.block(b"EFNT", &fonts)]));
    assert_eq!(body(&document), ["äbßx"]);
    let inlines = &paragraph(&document.sections[0].blocks[0]).inlines;
    assert_eq!(document.default_chars.font.as_deref(), Some("Letter"));
    assert_eq!(inlines[0].props.font, None);
    assert_eq!(inlines[1].props.font.as_deref(), Some("SWISS_*Z"));
}

#[test]
fn looks_of_letters() {
    let lines = [NOW.text(&[
        set(9, 5),
        letters("most letters are plain"),
        set(3, 1 | 4 | 8),
        letters("a"),
        set(4, 4 | 8),
        set(1, 24 * 320),
        letters("b"),
        set(4, 1),
        set(6, 6),
        set(3, 0x40),
        letters("c"),
        set(4, 0x40),
        set(3, 0x200 | 0x400),
        set(6, 0x0101_0203),
        code(0x56, 0x01ff_ff00),
        letters("d"),
        set(4, 0x600),
        code(0x56, 0),
        set(5, 0x4000 - 640),
        letters("e"),
        set(5, 0),
        set(9, 6),
        set(0x14, 4),
        letters("f"),
    ])];
    let fonts = NOW.fonts(&[(5, "Arial"), (6, "Times New RomanRegular"), (7, "°SWISS_*")]);
    let document = whole(&NOW.plain(&lines, &[fonts]));
    assert_eq!(document.default_chars.font.as_deref(), Some("Arial"));
    assert_eq!(document.default_chars.size, Some(Length::points(10)));
    let inlines = &paragraph(&document.sections[0].blocks[0]).inlines;
    let [plain, a, b, c, d, e, f] = inlines.each_ref_of();
    assert!(plain.props.is_empty(), "{:?}", plain.props);
    assert_eq!(
        (a.props.bold, a.props.italic, a.props.underline),
        (Some(true), Some(true), Some(Underline::Single))
    );
    assert_eq!((b.props.bold, b.props.italic, b.props.size), (Some(true), None, Some(Length::points(24))));
    assert_eq!((c.props.color, c.props.position), (Some(rgb([255, 0, 0])), Some(Position::Super)));
    assert_eq!((d.props.color, d.props.background), (Some(rgb([1, 2, 3])), Some(rgb([255, 255, 0]))));
    assert!(d.props.strike.is_some() && d.props.capitals.is_some());
    assert_eq!(e.props.position, Some(Position::Raised(-Length::points(2))));
    assert_eq!(
        (f.props.font.as_deref(), f.props.language.as_deref()),
        (Some("Times New Roman"), Some("en-US"))
    );
    let fonts: Vec<(&str, Option<&str>)> =
        document.fonts.iter().map(|font| (&*font.name, font.other.as_deref())).collect();
    assert_eq!(fonts, [("SWISS", Some("Arial"))]);
}

/// So many inlines and no other number.
trait EachRef {
    fn each_ref_of<const N: usize>(&self) -> [&Inline; N];
}

impl EachRef for Vec<Inline> {
    fn each_ref_of<const N: usize>(&self) -> [&Inline; N] {
        let all: Vec<&Inline> = self.iter().collect();
        all.try_into().unwrap_or_else(|all: Vec<&Inline>| panic!("{all:#?}"))
    }
}

#[test]
fn what_nobody_knows_of_letters() {
    let (document, losses) = read(&NOW.plain(
        &[NOW.text(&[
            set(6, 12),
            letters("a"),
            set(6, 1),
            set(3, 2),
            letters("b"),
            vec![0x1f],
            bytes(0xbb, &[1]),
        ])],
        &[],
    ));
    assert_eq!(body(&document), ["ab"]);
    assert_eq!(
        lost(&losses),
        [
            (What::Character, How::Dropped),
            (What::CharacterFormat, How::Dropped),
            (What::Unknown, How::Dropped)
        ]
    );
}

#[test]
fn looks_of_paragraphs() {
    let place = |bits: u32, points: u32| number((bits << 21) | (points * 320));
    let tabs = [
        vec![4],
        place(0, 50),
        place(0x10, 100),
        [place(0x40, 120), vec![b',']].concat(),
        [place(0x110, 90), vec![0x31, 0, 0]].concat(),
    ]
    .concat();
    let looks = [
        code(0x21, 2),
        code(0x41, 640),
        code(0x42, 3200),
        code(0x43, 320),
        code(0x45, 960),
        code(0x46, 1600),
    ];
    let document = whole(&NOW.plain(
        &[
            NOW.text(&[letters("plain")]),
            NOW.text(&[looks.concat(), bytes(0x60, &tabs), code(0x40, 736), letters("other")]),
            // All of it goes on, but for what is said again.
            NOW.text(&[code(0x21, 1), code(0x20, 1), code(0x40, 12 * 320), letters("next")]),
        ],
        &[],
    ));
    let [plain, other, next] = [0, 1, 2].map(|at| &paragraph(&document.sections[0].blocks[at]).props);
    assert!(plain.is_empty(), "{plain:?}");
    assert_eq!(other.alignment, Some(Alignment::Center));
    assert_eq!((other.left, other.first_line), (Some(Length::points(10)), Some(-Length::points(8))));
    assert_eq!(
        (other.right, other.above, other.below),
        (Some(Length::points(1)), Some(Length::points(3)), Some(Length::points(5)))
    );
    assert_eq!(other.line_spacing, Some(LineSpacing::Multiple(Lines::new(2, 1))));
    let stops: Vec<(Length, TabKind, TabLeader)> =
        other.tabs.iter().flatten().map(|stop| (stop.position, stop.kind, stop.leader)).collect();
    assert_eq!(
        stops,
        [
            (Length::points(50), TabKind::Left, TabLeader::None),
            (Length::points(90), TabKind::Right, TabLeader::Dots),
            (Length::points(100), TabKind::Right, TabLeader::None),
            (Length::points(120), TabKind::Decimal, TabLeader::None),
        ]
    );
    assert_eq!((next.alignment, next.left), (Some(Alignment::Justify), Some(Length::points(10))));
    assert_eq!(next.line_spacing, Some(LineSpacing::Exactly(Length::points(12))));
    assert_eq!(document.default_paras.line_spacing, Some(LineSpacing::Multiple(Lines::new(448, 368))));
}

#[test]
fn styles_and_labels() {
    let styles = NOW.styles(&[
        NOW.style(true, 2, "Title 1", &[set(1, 6400), code(0x21, 2)]),
        vec![0],
        NOW.style(true, 0x4000, "List", &[]),
        NOW.style(false, 0, "Strong", &[set(3, 1)]),
    ]);
    let label = |bits: u32, looks: &[u8], text: &str| {
        bytes(0xa9, &[&[0; 4][..], &number(bits), looks, &letters(text)].concat())
    };
    let document = whole(&NOW.plain(
        &[
            NOW.text(&[code(0x24, 1), set(1, 6400), code(0x21, 2), label(2, &[0], "1. "), letters("Start")]),
            NOW.text(&[
                code(0x24, 3),
                set(1, 3200),
                code(0x21, 0),
                label(0x4000, &[1, 3, 2, 7, 0], "•\t"),
                letters("a very long line "),
                set(3, 1),
                set(0x13, 4),
                letters("strong"),
                set(4, 1),
                set(0x13, 0),
            ]),
            // A heading by its number only.
            NOW.text(&[label(6, &[0], "1.1 "), letters("no style of one")]),
        ],
        &[styles],
    ));
    let names: Vec<(&str, StyleKind)> =
        document.styles.iter().map(|style| (&*style.name, style.kind)).collect();
    assert_eq!(
        names,
        [("Title 1", StyleKind::Paragraph), ("List", StyleKind::Paragraph), ("Strong", StyleKind::Character)]
    );
    assert_eq!(document.styles[0].paras.outline_level, Some(1));
    assert_eq!(document.styles[0].chars.size, Some(Length::points(20)));
    assert_eq!(document.styles[2].chars.bold, Some(true));
    let all: Vec<&Paragraph> = document.sections[0].blocks.iter().map(paragraph).collect();
    // What a paragraph has of its style it does not say itself.
    assert!(all[0].props.is_empty() && all[0].inlines[0].props.is_empty(), "{:?}", all[0]);
    let labels = all.iter().map(|paragraph| paragraph.label.as_ref().map(|label| said(&label.inlines)));
    assert_eq!(labels.collect::<Vec<_>>(), [Some("1. ".into()), Some("•»".into()), Some("1.1 ".into())]);
    assert_eq!(all[1].inlines[1].style.map(|style| style.0), Some(2));
    assert!(all[1].inlines[1].props.is_empty(), "{:?}", all[1].inlines[1]);
    assert_eq!([0, 1, 2].map(|at| all[at].props.outline_level), [None, None, Some(2)]);
}

#[test]
fn pages_with_other_master_pages() {
    let text = |text: &str| vec![NOW.text(&[letters(text)])];
    let page_number = bytes(0xa0, &[0]);
    let narrow = [60, 20, 220, 335];
    // The first page has nothing but a frame, those on the left a header, and those on the right a header and a footer.
    let masters = [
        vec![NOW.frame(TEMPLATE, 1, narrow, false, &[])],
        vec![NOW.template(), NOW.frame(HEADER, 2, [50, 5, 220, 15], false, &text("left"))],
        vec![
            NOW.template(),
            NOW.frame(HEADER, 3, [50, 5, 220, 15], false, &text("right")),
            NOW.frame(FOOTER, 4, [50, 340, 220, 355], false, &[NOW.text(&[page_number])]),
        ],
    ];
    let page = |id: u32, lines: &[Vec<u8>]| NOW.frame(BODY, id, MAIN, id > 10, lines);
    let long = [
        NOW.text(&[letters("one")]),
        NOW.line(NEW | AT_SPACE, &[letters("goes")]),
        NOW.line(AT_SPACE, &[letters("on")]),
        NOW.line(END, &[letters("here")]),
    ];
    let pages = [
        ([1, 1], vec![page(10, &long[..2])]),
        ([2, 3], vec![page(11, &long[2..3])]),
        ([2, 3], vec![page(12, &long[3..]), page(13, &text("last"))]),
    ];
    let (document, losses) = read(&NOW.file(1, &masters, &pages, &[NOW.paper(false)]));
    // The first page has a margin of its own, which no document can say.
    assert_eq!(lost(&losses), [(What::Section, How::Approximated)]);
    assert_eq!(body(&document), ["one", "goes on here", "last"]);
    assert_eq!((document.sections.len(), document.even_pages_differ), (1, true));
    let section = &document.sections[0];
    assert!(section.first_page_differs && !document.mirrored_margins);
    let bands = |bands: &docmeleon_text::Bands| {
        [&bands.first, &bands.other, &bands.even]
            .map(|blocks| blocks.as_deref().map(|blocks| texts(blocks).join("/")))
    };
    assert_eq!(bands(&section.headers), [None, Some("right".into()), Some("left".into())]);
    assert_eq!(bands(&section.footers), [None, Some("{PageNumber: }".into()), None]);
    assert_eq!((section.page.header, section.page.footer), (dots(5), dots(20)));

    // If a new paragraph begins on the new page, it is a new section. This one has paper on its side, and numbers from another one on.
    let pages = [([1, 1], vec![page(10, &text("one"))]), ([3, 3], vec![page(11, &text("two"))])];
    let document = whole(&NOW.file(7, &masters, &pages, &[NOW.paper(true)]));
    let sections: Vec<(Vec<String>, Length)> =
        document.sections.iter().map(|section| (texts(&section.blocks), section.page.margins.left)).collect();
    assert_eq!(sections, [(vec!["one".into()], dots(60)), (vec!["two".into()], dots(50))]);
    assert_eq!(document.sections[0].page.width, Length::points(300));
    assert_eq!([0, 1].map(|at| document.sections[at].first_page), [Some(7), None]);
}

#[test]
fn margins_that_change_places() {
    let masters = [
        vec![NOW.frame(TEMPLATE, 1, [30, 20, 200, 335], false, &[])],
        vec![NOW.frame(TEMPLATE, 2, MAIN, false, &[])],
    ];
    let page = |id: u32, text: &str| {
        ([1, 2], vec![NOW.frame(BODY, id, MAIN, id > 3, &[NOW.text(&[letters(text)])])])
    };
    let document = whole(&NOW.file(1, &masters, &[page(3, "a"), page(4, "b")], &[NOW.paper(false)]));
    assert!(document.mirrored_margins && document.sections.len() == 1);
    assert_eq!(document.sections[0].page.margins.left, dots(50));
}

#[test]
fn columns_and_breaks() {
    let sides = [[20, 20, 100, 335], [120, 20, 230, 335]];
    let master =
        vec![NOW.frame(TEMPLATE, 1, sides[0], false, &[]), NOW.frame(TEMPLATE, 2, sides[1], false, &[])];
    let frame = |id: u32, side: usize, lines: &[Vec<u8>]| NOW.frame(BODY, id, sides[side], id > 3, lines);
    let pages = [
        (
            [1, 1],
            vec![
                frame(3, 0, &[NOW.line(NEW | PAGE, &[letters("a")])]),
                frame(4, 1, &[NOW.line(NEW | PAGE, &[letters("b")])]),
            ],
        ),
        (
            [1, 1],
            vec![
                frame(5, 0, &[NOW.line(NEW | PAGE, &[letters("c")])]),
                frame(6, 1, &[NOW.line(END, &[letters("d")])]),
            ],
        ),
    ];
    let document = whole(&NOW.file(1, &[master], &pages, &[NOW.paper(false)]));
    assert_eq!(body(&document), ["a", "⇥b", "c⇥d"]);
    let section = &document.sections[0];
    let starts = section.blocks.iter().map(|block| paragraph(block).props.page_break_before);
    assert_eq!(starts.collect::<Vec<_>>(), [None, None, Some(true)]);
    assert_eq!((section.columns.count, section.columns.gap), (2, dots(20)));
    let widths: Vec<Length> = section.columns.uneven.iter().map(|column| column.width).collect();
    assert_eq!(widths, [dots(80), dots(110)]);
}

#[test]
fn tables() {
    let cell = |id: u32, more: [u16; 2], fill: u32, borders: [u16; 4], text: &str| {
        NOW.cell(
            id,
            [50, 40, 50 + 40 * (more[0] + 1), 60],
            more,
            fill,
            borders,
            &[NOW.text(&[letters(text)])],
        )
    };
    let lines = [
        NOW.text(&[letters("before")]),
        NOW.row(0, &[Some(20), Some(21), None]),
        NOW.row(1, &[None, Some(22), Some(23)]),
        // Another one.
        NOW.row(0, &[Some(24)]),
        NOW.text(&[letters("behind")]),
    ];
    let page = vec![
        NOW.frame(BODY, 10, MAIN, false, &lines),
        cell(20, [0, 1], 1, [320, 0, 0, 0], "high"),
        cell(21, [1, 0], 0x01ff_ffc0, [0, 160, 0, 160], "wide"),
        cell(22, [0, 0], 1, [0; 4], "a"),
        cell(23, [0, 0], 1, [0; 4], "b"),
        cell(24, [0, 0], 1, [0; 4], "c"),
    ];
    let document = whole(&NOW.file(1, &[vec![NOW.template()]], &[([1, 1], page)], &[NOW.paper(false)]));
    assert_eq!(body(&document), ["before", "high|wide|||a|b", "c", "behind"]);
    let first = table(&document.sections[0].blocks[1]);
    let row = &first.rows[0];
    assert_eq!((row.left, row.height), (Length::points(10), RowHeight::AtLeast(Length::points(20))));
    assert_eq!((row.padding.left, row.padding.top), (Length::points(2), Length::points(1)));
    let joins: Vec<Vec<CellJoin>> =
        first.rows.iter().map(|row| row.cells.iter().map(|cell| cell.join).collect()).collect();
    assert_eq!(
        joins,
        [vec![CellJoin::First, CellJoin::None], vec![CellJoin::WithAbove, CellJoin::None, CellJoin::None]]
    );
    let widths: Vec<Length> = row.cells.iter().map(|cell| cell.width).collect();
    assert_eq!(widths, [dots(40), dots(80)]);
    let [high, wide] = [0, 1].map(|at| &row.cells[at]);
    assert_eq!((high.fill, wide.fill), (Color::Auto, rgb([255, 255, 192])));
    let line = high.borders.right.as_ref().expect("a line");
    assert_eq!((line.width, line.color), (Length::points(1), rgb([255, 0, 0])));
    assert!(high.borders.left.is_none() && wide.borders.right.is_none());
    assert!(wide.borders.top.is_some() && wide.borders.bottom.is_some());
}

#[test]
fn notes() {
    let note = |code: u8, id: u32, shown: u32| {
        bytes(code, &[NOW.long(id), NOW.long(shown), NOW.long(shown)].concat())
    };
    let page = |id: u32, note_id: u32, text: &str| {
        let lines = [NOW.text(&[letters(text), note(0xa1, note_id, 1)])];
        let below = [NOW.text(&[note(0xa2, note_id, 1), letters("\tnote ")]), NOW.text(&[letters(text)])];
        (
            [1, 1],
            vec![
                NOW.frame(BODY, id, MAIN, id > 10, &lines),
                NOW.frame(NOTES, id + 100, [50, 300, 220, 335], false, &below),
            ],
        )
    };
    let pages = [page(10, 7, "a"), page(11, 8, "b")];
    let document = whole(&NOW.file(1, &[vec![NOW.template()]], &pages, &[NOW.paper(false)]));
    assert_eq!(body(&document), ["a[0]", "b[1]"]);
    let notes: Vec<Vec<String>> = document.notes.iter().map(|note| texts(&note.blocks)).collect();
    assert_eq!(notes, [["[#]»note ", "a"], ["[#]»note ", "b"]]);
    assert_eq!((document.footnotes.start, document.footnotes.again), (1, NumbersAgain::Page));
}

#[test]
fn fields_links_and_bookmarks() {
    let link = |kind: u8, file: &str, target: &str| {
        let names = [letters(file), vec![1], letters(target), vec![0]].concat();
        bytes(0x84, &[&[kind, 0, 0, 0][..], &names].concat())
    };
    let target = |name: &str| bytes(0x85, &[&[0; 4][..], &letters(name), &[0]].concat());
    let (document, losses) = read(&NOW.plain(
        &[
            NOW.text(&[
                set(0x0c, 1),
                target("Here"),
                letters("place"),
                set(0x0c, 0),
                letters(" "),
                set(0x0c, 2),
                link(0, "", "Here"),
                letters("there "),
                set(3, 1),
                letters("too"),
                set(0x0c, 0),
                link(2, "http://a.example/", ""),
                letters("web"),
            ]),
            NOW.text(&[
                bytes(0xaa, &[0]),
                bytes(0xa4, &[3, 0x2e]),
                bytes(0xa8, &[0]),
                bytes(0x82, &[&[2, 0][..], &letters("sub"), &[0], &letters("Main"), &[0]].concat()),
                bytes(0xa3, &[&[0, 1, 0, 0][..], &letters("Name"), &[0]].concat()),
            ]),
            NOW.text(&[
                set(0x0d, 1),
                bytes(0x87, &letters("PAGEREF(x)")),
                letters("12"),
                set(0x0d, 0),
                bytes(0x88, &letters("mind")),
                bytes(0x89, &letters("gone")),
            ]),
        ],
        &[],
    ));
    assert_eq!(
        body(&document),
        [
            "<Here>place</Here> {to #Here: there too}{to http://a.example/: web}",
            "{PageCount: }{Date: }{FILENAME: }{XE \"Main:sub\": }{MERGEFIELD \"Name\": «Name»}",
            "12"
        ]
    );
    assert_eq!(
        lost(&losses),
        [
            (What::Field, How::Replaced),
            (What::Field, How::Approximated),
            (What::Comment, How::Dropped),
            (What::Revision, How::Dropped)
        ]
    );
}

#[test]
fn pictures_and_other_objects() {
    let anchor = |id: u32| bytes(0x80, &[&NOW.long(id)[..], &[0, 0]].concat());
    let png = b"\x89PNG\r\n\x1a\nrest";
    let page = vec![
        NOW.frame(
            BODY,
            10,
            MAIN,
            false,
            &[
                NOW.text(&[letters("a"), anchor(20), letters("b"), anchor(21), anchor(22)]),
                NOW.text(&[letters("c")]),
            ],
        ),
        // A part of it: the right half without the lowest quarter.
        NOW.picture(20, [60, 30, 80, 45], 1, [50, 0, 49, 29]),
        NOW.picture(21, [60, 30, 80, 230], 2, [0; 4]),
        NOW.frame(FREE, 22, [60, 30, 80, 230], false, &[NOW.text(&[letters("aside")])]),
        // These have no place in the text.
        NOW.picture(23, [60, 30, 80, 230], 1, [0; 4]),
        NOW.drawing(24),
    ];
    let pictures = NOW.pictures(&[(png, [100, 40], "A.PNG"), (b"", [10, 10], "B.GIF")]);
    let (document, losses) =
        read(&NOW.file(1, &[vec![NOW.template()]], &[([1, 1], page)], &[NOW.paper(false), pictures]));
    assert_eq!(body(&document), ["a[picture 0]b", "aside", "c", "[picture 0]"]);
    assert_eq!(document.pictures.len(), 1);
    assert_eq!(document.pictures[0].kind, PictureKind::Png);
    let inlines = &paragraph(&document.sections[0].blocks[0]).inlines;
    let InlineKind::Picture(placed) = &inlines[1].kind else { panic!("{inlines:?}") };
    assert_eq!((placed.width, placed.height), (Some(dots(20)), Some(dots(15))));
    assert_eq!((placed.crop.left, placed.crop.right), (dots(20), Length::ZERO));
    assert_eq!((placed.crop.top, placed.crop.bottom), (Length::ZERO, dots(5)));
    assert_eq!(
        lost(&losses),
        [(What::Picture, How::Dropped), (What::Object, How::Dropped), (What::Object, How::Approximated)]
    );
}

#[test]
fn a_frame_with_its_own_place_in_it() {
    let anchor = bytes(0x80, &[&NOW.long(30)[..], &[0, 0]].concat());
    let page = vec![
        NOW.frame(BODY, 10, MAIN, false, &[NOW.text(&[letters("text")])]),
        NOW.frame(FREE, 30, [60, 30, 80, 230], false, &[NOW.text(&[anchor, letters("aside")])]),
    ];
    let (document, _) = read(&NOW.file(1, &[vec![NOW.template()]], &[([1, 1], page)], &[NOW.paper(false)]));
    assert_eq!(body(&document), ["text", "aside"]);
}

#[test]
fn a_file_without_an_end() {
    let data = NOW.plain(&[NOW.text(&[letters("one")]), NOW.text(&[letters("two")])], &[]);
    let at = data.windows(3).position(|part| part == b"two").expect("the text");
    let (document, losses) = read(&data[..at + 1]);
    assert_eq!(body(&document), ["one"]);
    assert!(lost(&losses).contains(&(What::Damage, How::Dropped)));
    // Nothing at all but its first bytes.
    let (document, losses) = read(&data[..10]);
    assert_eq!((body(&document), losses.is_empty()), (vec![String::new()], false));
    // A cell that nobody has.
    let (document, losses) = read(&NOW.plain(&[NOW.row(0, &[Some(99)])], &[]));
    assert_eq!((document.sections[0].blocks.len(), lost(&losses)), (1, vec![(What::Damage, How::Dropped)]));
    let _ = CELL;
}
