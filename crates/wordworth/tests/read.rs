//! What a document has of a file, from files made here chunk by chunk.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::{
    Alignment, Block, Break, CharProps, Document, FieldKind, Inline, InlineKind, LineSpacing, Lines,
    ParaProps, Paragraph, RowHeight, TabKind, TabLeader, Table, Underline,
};
use docmeleon_wordworth::{File, is_wordworth, open};

fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = [&name[..], &(data.len() as u32).to_be_bytes(), data].concat();
    out.resize(out.len().next_multiple_of(2), 0);
    out
}

fn form(name: &[u8; 4], chunks: &[Vec<u8>]) -> Vec<u8> {
    chunk(b"FORM", &[&name[..], &chunks.concat()].concat())
}

/// Numbers of four bytes.
fn longs(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_be_bytes()).collect()
}

fn font(number: u8, size: u8, name: &str) -> Vec<u8> {
    chunk(b"WFNT", &[&[number, 0, 0, size], name.as_bytes(), &[0]].concat())
}

/// The document: A4 with an inch at each side.
fn doc(first: u8, columns: u8) -> Vec<u8> {
    let places = longs(&[595_440, 843_336, 72_000, 72_000, 72_000, 72_000, 36_000, 36_000]);
    let rest = [1, 0, 0, columns, 0, 0, 2, 1, 0, 1, 3, 9, 0, b'.'];
    chunk(b"WDOC", &[&[0, first, 0, 0], &places[..], &rest, &longs(&[18_000])].concat())
}

/// Eight colours: black, white, red and the rest of them blue.
fn colors() -> Vec<u8> {
    let colors = [&[0, 8, 0, 0, 0, 255, 255, 255, 255, 0, 0][..], &[0, 0, 255].repeat(5)].concat();
    chunk(b"WKCO", &colors)
}

/// What a paragraph is like: its first line, its left and right, and then from byte 16 on.
fn para(places: [u32; 3], from_16: &[u8]) -> Vec<u8> {
    let mut data = [&longs(&places)[..], &longs(&[36_000]), from_16].concat();
    data.resize(36, 0);
    chunk(b"WPAR", &data)
}

const INCH: [u32; 3] = [72_000; 3];

fn plain() -> Vec<u8> {
    para(INCH, &[0, 4, 0, 0, 0, 1])
}

fn latin1(text: &str) -> Vec<u8> {
    text.chars().map(|letter| letter as u8).collect()
}

fn text(text: &str) -> Vec<u8> {
    chunk(b"WTXT", &latin1(text))
}

/// Changes of the look: from which letter on, the font, the style and the colour.
fn looks(changes: &[(u8, u8, u8, u8)]) -> Vec<u8> {
    let of = |&(at, font, style, color): &(u8, u8, u8, u8)| [0, 0, 0, at, font, style, 0, color, 0, 0, 0, 0];
    chunk(b"WFSC", &changes.iter().flat_map(of).collect::<Vec<_>>())
}

/// A file with two fonts and these chunks after what is said of the document.
fn file(version: u8, doc: Vec<u8>, chunks: &[Vec<u8>]) -> Vec<u8> {
    let version = chunk(b"WVRN", &[0, 0, 0, version, 0, 0, 0, 0]);
    let start = vec![version, font(1, 12, "IF_CG Times"), font(2, 24, "IF_Shannon Book"), doc, colors()];
    form(b"WOWO", &[start, chunks.to_vec()].concat())
}

fn read(chunks: &[Vec<u8>]) -> (Document, Losses) {
    open(&file(5, doc(1, 1), chunks), &Limits::default()).expect("a file of Wordworth")
}

/// The document of chunks of which nothing is lost.
fn whole(chunks: &[Vec<u8>]) -> Document {
    let (document, losses) = read(chunks);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn lost(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn paragraph(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

/// The text of inlines: `»` is a tab, `#`, `@`, `:` and `%` are the number of a page, the date, the time and the number of pages.
fn said(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::Break(Break::Column) => "|".into(),
        InlineKind::Field(field) => match field.kind {
            FieldKind::PageNumber => "#".into(),
            FieldKind::PageCount => "%".into(),
            FieldKind::Date => "@".into(),
            FieldKind::Time => ":".into(),
            _ => panic!("{field:?}"),
        },
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    let of = |block: &Block| match block {
        Block::Paragraph(paragraph) => said(&paragraph.inlines),
        Block::Table(table) => {
            let cell = |cell: &docmeleon_text::Cell| texts(&cell.blocks).join("/");
            let row = |row: &docmeleon_text::Row| row.cells.iter().map(cell).collect::<Vec<_>>().join(",");
            format!("[{}]", table.rows.iter().map(row).collect::<Vec<_>>().join(";"))
        }
    };
    blocks.iter().map(of).collect()
}

fn points(count: i64) -> Option<Length> {
    Some(Length::points(count))
}

#[test]
fn text_and_looks() {
    let document = whole(&[
        plain(),
        text("caf\u{e9} \x0fred, \tbig\x0f"),
        // The second one is said twice, the second time from the first letter on.
        looks(&[(6, 1, 3, 2), (0, 1, 3, 2), (9, 1, 0, 0), (12, 2, 4, 0)]),
        text("The \x01st of \x04 on \x02 at \x03\x0f"),
        text(""),
    ]);
    let blocks = &document.sections[0].blocks;
    // Where the program ended a line nothing is left.
    assert_eq!(texts(blocks), ["caf\u{e9} red, »big", "The #st of % on @ at :", ""]);
    let first = &paragraph(&blocks[0]).inlines;
    let looks: Vec<_> =
        first.iter().map(|inline| (said(std::slice::from_ref(inline)), &inline.props)).collect();
    let red = CharProps {
        bold: Some(true),
        underline: Some(Underline::Single),
        color: Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))),
        ..CharProps::default()
    };
    let big = CharProps {
        font: Some("Shannon Book".into()),
        size: points(24),
        italic: Some(true),
        ..CharProps::default()
    };
    let nothing = CharProps::default();
    let expected =
        [("caf\u{e9} ", &nothing), ("red", &red), (", ", &nothing), ("»", &nothing), ("big", &big)];
    assert_eq!(looks, expected.map(|(text, props)| (text.to_string(), props)));
    assert_eq!(document.default_chars.font.as_deref(), Some("CG Times"));
    assert_eq!(document.default_chars.size, points(12));
    let other =
        document.fonts.iter().find(|font| &*font.name == "CG Times").and_then(|font| font.other.as_deref());
    assert_eq!(other, Some("Times New Roman"));
}

#[test]
fn paragraphs_and_tabs() {
    let stops = |stops: &[(u32, u8)]| {
        chunk(
            b"WTAB",
            &stops
                .iter()
                .flat_map(|&(at, kind)| [&at.to_be_bytes()[..], &[kind, 0]].concat())
                .collect::<Vec<_>>(),
        )
    };
    let document = whole(&[
        // An inch further to the right, the first line half of that, six points above and twelve below, filled with dots.
        para([108_000, 144_000, 90_000], &[0, 4, 3, 6, 12, 1, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, b'.']),
        stops(&[(172_000, 2), (122_000, 1), (272_000, 3), (372_000, 4)]),
        text("one"),
        para(INCH, &[14, 3, 1, 0, 0, 1]),
        text("two"),
        para(INCH, &[0, 1, 2, 0, 0, 1]),
        text("three"),
        para(INCH, &[0, 2, 0, 0, 0, 1]),
        text("four"),
        para(INCH, &[0, 0, 0, 0, 0, 1]),
        text("five"),
    ]);
    let blocks = &document.sections[0].blocks;
    let props = |number: usize| &paragraph(&blocks[number]).props;
    let ParaProps { tabs, .. } = props(0).clone();
    let expected = ParaProps {
        alignment: Some(Alignment::Justify),
        left: points(72),
        right: points(18),
        first_line: points(-36),
        above: points(6),
        below: points(12),
        keep_together: Some(true),
        hyphenation: Some(true),
        tabs: tabs.clone(),
        ..ParaProps::default()
    };
    assert_eq!(*props(0), expected);
    let tabs: Vec<_> =
        tabs.expect("tabs").iter().map(|stop| (Some(stop.position), stop.kind, stop.leader)).collect();
    let dots = TabLeader::Dots;
    let expected = [
        (points(50), TabKind::Left, dots),
        (points(100), TabKind::Right, dots),
        (points(200), TabKind::Center, dots),
        (points(300), TabKind::Decimal, dots),
    ];
    assert_eq!(tabs, expected);
    let spaced = |alignment, high| ParaProps {
        alignment,
        line_spacing: Some(LineSpacing::Exactly(Length::points(high))),
        ..ParaProps::default()
    };
    assert_eq!(*props(1), spaced(Some(Alignment::Center), 14));
    assert_eq!(*props(2), spaced(Some(Alignment::Right), 12));
    assert_eq!(*props(3), spaced(None, 9));
    assert_eq!(props(4).line_spacing, Some(LineSpacing::Multiple(Lines::new(7, 6))));
    assert_eq!(document.default_tab, points(36));
}

#[test]
fn pages_headers_and_footers() {
    let band = |name: &[u8; 4], pages: u8, on_first: u8| chunk(name, &[pages, on_first, 0, 0, 0, 0]);
    let chunks = [
        plain(),
        text("one"),
        chunk(b"WPAG", b""),
        text("two"),
        chunk(b"WCBK", b""),
        text("three"),
        band(b"WHED", 3, 0),
        plain(),
        text("page \x01"),
        band(b"WFOT", 1, 1),
        plain(),
        text("left"),
        band(b"WFOT", 2, 0),
        plain(),
        text("right"),
        band(b"WHED", 3, 0),
    ];
    let (document, losses) = open(&file(5, doc(17, 2), &chunks), &Limits::default()).expect("a file");
    assert!(losses.is_empty(), "{losses:?}");
    let section = &document.sections[0];
    assert_eq!(texts(&section.blocks), ["one", "two", "|three"]);
    assert_eq!(paragraph(&section.blocks[1]).props.page_break_before, Some(true));
    assert_eq!(
        (Some(section.page.width), section.first_page),
        (Some(Length::new(595_440, docmeleon_core::Unit::per_inch(72_000))), Some(17))
    );
    assert_eq!((Some(section.page.margins.left), Some(section.page.header)), (points(72), points(36)));
    assert_eq!((section.columns.count, Some(section.columns.gap)), (2, points(18)));
    let said = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(texts).unwrap_or_default().concat();
    let (headers, footers) = (&section.headers, &section.footers);
    assert_eq!([&headers.other, &headers.even, &headers.first].map(said), ["page #", "page #", ""]);
    assert_eq!([&footers.other, &footers.even, &footers.first].map(said), ["right", "left", "left"]);
    assert!(document.even_pages_differ && section.first_page_differs);
}

#[test]
fn headers_that_are_off() {
    let mut doc = doc(1, 1);
    doc[8 + 36] = 0;
    let chunks = [plain(), text("one"), chunk(b"WHED", &[3, 1, 0, 0, 0, 0]), plain(), text("no")];
    let (document, losses) = open(&file(5, doc, &chunks), &Limits::default()).expect("a file");
    assert_eq!(document.sections[0].headers, Default::default());
    assert_eq!(lost(&losses), [(What::Header, How::Dropped, 1)]);
}

/// A style with a number, in the middle, with letters of a size.
fn style(name: &str, number: u8, size: u8, bits: u8, is_turned: bool) -> Vec<u8> {
    let mut data = vec![0; 130];
    data[..name.len()].copy_from_slice(name.as_bytes());
    data[51..63].copy_from_slice(b"Shannon Book");
    let high = usize::from(!is_turned);
    data[20 + high] = number;
    data[22 + high] = 1;
    (data[43], data[44], data[45]) = (4, 1, 6);
    let left = 9000_u32;
    for at in [26, 30] {
        data[at..at + 4].copy_from_slice(&if is_turned { left.to_le_bytes() } else { left.to_be_bytes() });
    }
    data[112 + high] = size;
    data[118] = bits;
    chunk(b"WSTY", &data)
}

#[test]
fn styles() {
    let of_style = |places, more: &[u8]| {
        let mut rest = more.to_vec();
        rest.resize(20, 0);
        rest[19] = 2;
        para(places, &rest)
    };
    for is_turned in [false, true] {
        let document = whole(&[
            style("Normal", 1, 12, 0, is_turned),
            chunk(b"WSTT", b""),
            style("Title", 2, 24, 2, is_turned),
            chunk(b"WSTT", &[0, 0, 0x8c, 0xa0, 2, 0]),
            of_style([81_000, 81_000, 72_000], &[0, 4, 1, 6, 0, 2, 2]),
            chunk(b"WTAB", &[0, 1, 0xa5, 0xe0, 2, 0]),
            text("as the style"),
            of_style([72_000; 3], &[0, 4, 0, 6, 0, 1, 0]),
            text("without that style"),
        ]);
        let names: Vec<_> =
            document.styles.iter().map(|style| (&style.name[..], style.next.map(|id| id.0))).collect();
        assert_eq!(names, [("Normal", None), ("Title", Some(0))]);
        let title = &document.styles[1];
        assert_eq!((title.chars.size, title.chars.bold), (points(24), Some(true)));
        assert_eq!((title.paras.left, title.paras.above), (points(9), points(6)));
        let [first, second] = [0, 1].map(|n| paragraph(&document.sections[0].blocks[n]));
        assert_eq!(first.style.map(|id| id.0), Some(1));
        assert!(first.props.is_empty() && first.inlines[0].props.is_empty(), "{first:?}");
        // What the style has and the paragraph has not is said.
        let expected = ParaProps {
            alignment: Some(Alignment::Left),
            left: Some(Length::ZERO),
            tabs: Some(Vec::new()),
            ..ParaProps::default()
        };
        assert_eq!(second.props, expected);
        let chars = CharProps {
            font: Some("CG Times".into()),
            size: points(12),
            bold: Some(false),
            ..CharProps::default()
        };
        assert_eq!(second.inlines[0].props, chars);
    }
}

/// The head of something on a page, by its left side, its top, its width and its height in points.
fn head(places: [u32; 4], len: usize) -> Vec<u8> {
    let mut data = vec![0; len];
    for (at, place) in [2, 7, 12, 17].into_iter().zip(places) {
        data[at..at + 4].copy_from_slice(&(place * 1000).to_be_bytes());
    }
    data
}

fn boxed(places: [u32; 4], fill: u32, letters: &str) -> Vec<u8> {
    let mut data = head(places, 81);
    data[44..48].copy_from_slice(&fill.to_be_bytes());
    let story = [chunk(b"WLNK", &[0; 32]), para([0; 3], &[0, 4, 0, 0, 0, 1]), text(letters)];
    [chunk(b"WOWO", &data), form(b"WOWO", &story)].concat()
}

const NO_FILL: u32 = 0xffff_fffe;

#[test]
fn boxes() {
    let line = text("a line\x0f");
    let pages = form(
        b"GTID",
        &[
            form(b"GTMP", &[]),
            form(
                b"GTIP",
                &[
                    boxed([300, 80, 100, 50], NO_FILL, "right\x0f"),
                    // Beside the third line, a fifth of an inch higher than the one before.
                    boxed([90, 104, 200, 50], 0x8000_0002, "left\x0f"),
                    boxed([90, 104, 200, 50], NO_FILL, "\x0f"),
                    chunk(b"LINE", &head([90, 104, 200, 50], 84)),
                    chunk(b"PICT", &head([90, 104, 200, 50], 84)),
                ],
            ),
            form(
                b"GTIP",
                &[
                    chunk(b"GROU", &[0; 40]),
                    form(b"OBJF", &[form(b"GROU", &[boxed([10, 10, 580, 20], NO_FILL, "wide")])]),
                ],
            ),
        ],
    );
    let (document, losses) = read(&[
        plain(),
        line.clone(),
        line.clone(),
        line.clone(),
        chunk(b"WPAG", b""),
        line.clone(),
        line,
        pages,
    ]);
    let blocks = &document.sections[0].blocks;
    let expected = ["a line", "right", "a line", "a line", "left", "a line", "wide", "a line"];
    assert_eq!(texts(blocks), expected);
    let props = |number: usize| &paragraph(&blocks[number]).props;
    assert_eq!(props(1).left, points(228));
    assert_eq!(
        (props(4).left, props(4).background),
        (points(18), Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))))
    );
    // A box that is wider than the text is as wide as that.
    assert!(props(6).is_empty());
    let expected = [
        (What::Picture, How::Dropped, 1),
        (What::Object, How::Dropped, 1),
        (What::Object, How::Approximated, 3),
    ];
    let mut lost = lost(&losses);
    lost.sort();
    assert_eq!(lost, expected);
}

#[test]
fn letters_that_are_drawn() {
    let mut data = head([100, 100, 200, 30], 40);
    data[39] = 4;
    data.extend(b"Logo\0CG Times\0");
    let pages = form(b"GTID", &[form(b"GTIP", &[chunk(b"PTXT", &data)])]);
    let (document, losses) = read(&[plain(), text("one"), pages]);
    assert_eq!(texts(&document.sections[0].blocks), ["one", "Logo"]);
    assert_eq!(lost(&losses), [(What::Object, How::Approximated, 1)]);
}

#[test]
fn tables() {
    let cell = |row: u32, column: u32, letters: &str| {
        let story = form(b"WOWO", &[para([3600; 3], &[0, 4, 0, 0, 0, 1]), text(letters)]);
        form(b"CELL", &[chunk(b"CLDA", &longs(&[row, column])), form(b"WRDY", &[story])])
    };
    let axis = |name: &[u8; 4], sizes: &[u32]| {
        form(
            name,
            &[chunk(b"SIZE", &longs(sizes)), chunk(b"LARG", &longs(&vec![i32::MAX as u32; sizes.len()]))],
        )
    };
    let mut data = head([100, 100, 150, 40], 75);
    for (at, number) in
        [(34, 1 << 31), (39, 2000), (52, 50), (56, 3), (61, 0x8000_0001), (66, 0x8000_0002), (71, 500)]
    {
        data[at..at + 4].copy_from_slice(&u32::to_be_bytes(number));
    }
    let axes =
        form(b"AXES", &[axis(b"RHED", &[20_000; 51]), axis(b"CHED", &[100_000, 60_000, 60_000, 90_000])]);
    let cells = form(
        b"CELS",
        &[cell(0, 0, "a\x0f"), cell(0, 1, "b\x0f"), cell(2, 1, "c\x0f"), cell(70, 9, "far\x0f")],
    );
    let pages = form(b"GTID", &[form(b"GTIP", &[chunk(b"TABL", &data), form(b"OA09", &[axes, cells])])]);
    let (document, losses) = read(&[plain(), text("one"), pages]);
    // Two rows have room in the box, and the third has text.
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["one", "[a,b;,;,c]"]);
    let Block::Table(Table { rows }) = &blocks[1] else { panic!("no table") };
    assert_eq!((Some(rows[0].left), rows[0].height), (points(28), RowHeight::AtLeast(Length::points(20))));
    let first = &rows[0].cells[0];
    let width = |line: Option<docmeleon_text::Border>| line.map(|line| (line.width, line.color));
    let around = Some((Length::points(2), Color::Rgb(Rgb::from_bytes([0; 3]))));
    let between = Some((Length::points(1).scaled(1, 2), Color::Rgb(Rgb::from_bytes([255, 0, 0]))));
    assert_eq!([first.borders.top, first.borders.left].map(width), [around, around]);
    assert_eq!([first.borders.right, first.borders.bottom].map(width), [between, between]);
    assert_eq!((Some(first.width), first.fill), (points(100), Color::Auto));
    assert_eq!(lost(&losses), [(What::Object, How::Approximated, 1)]);
}

/// The first two versions have the pens of the screen for colours, and the first one shorter paragraphs.
#[test]
fn old_versions() {
    let mut short =
        [&longs(&[72_000, 72_000, 72_000, 36_000])[..], &[0, 0, 0, 0, 0, 1, 0, 0, 1, 2, 0, 0xd4]].concat();
    assert_eq!(short.len(), 28);
    let chunks = [chunk(b"WPAR", &short), text("one"), looks(&[(1, 1, 4, 1)])];
    let (document, losses) = open(&file(1, doc(1, 0), &chunks), &Limits::default()).expect("a file");
    assert!(losses.is_empty(), "{losses:?}");
    let first = paragraph(&document.sections[0].blocks[0]);
    assert_eq!((first.inlines[1].props.italic, first.inlines[1].props.color), (Some(true), None));
    short[24] = 3;
    let chunks = [chunk(b"WPAR", &short), text("one"), chunk(b"WPIC", &[0; 170]), chunk(b"BODY", b"abc")];
    let (_, losses) = open(&file(2, doc(1, 1), &chunks), &Limits::default()).expect("a file");
    assert_eq!(lost(&losses), [(What::CharacterFormat, How::Dropped, 1), (What::Picture, How::Dropped, 1)]);
}

#[test]
fn pictures_of_old_versions() {
    // 20 by 10 dots of two bits, on the first page.
    let picture = |left: u32, top: u32, says: &[u8]| {
        let mut head = [&[0, 20, 0, 10, 0, 2, 0, 0][..], &longs(&[left, top]), &[1, 1, 0, 2, 1, 4]].concat();
        head.extend([0x0f, 0xff, 0, 0, 0x0b, 0x01, 0x07, 0x54]);
        head.resize(170, 0);
        [chunk(b"WPIC", &head), chunk(b"BODY", says)].concat()
    };
    let lines = |letter: &str| text(&format!("{letter}\u{f}").repeat(20));
    let chunks = [
        plain(),
        lines("a"),
        lines("b"),
        picture(90_000, 300_000, b"middle"),
        picture(72_000, 80_000, b"top"),
        // One without its dots.
        chunk(b"WPIC", &[1; 170]),
    ];
    let (document, losses) = read(&chunks);
    assert_eq!(lost(&losses), [(What::Picture, How::Dropped, 1), (What::Picture, How::Approximated, 2)]);
    let blocks = &document.sections[0].blocks;
    let left = |block: &Block| match &paragraph(block).inlines[0].kind {
        InlineKind::Picture(picture) => Some((picture.picture.0, paragraph(block).props.left)),
        _ => None,
    };
    let found: Vec<_> = blocks.iter().map(left).collect();
    assert_eq!(found, [None, Some((1, None)), Some((0, points(18))), None]);
    let file = &document.pictures[0].data;
    assert_eq!(file[20..40], [0, 20, 0, 10, 0, 0, 0, 0, 2, 0, 1, 0, 0, 0, 1, 1, 0, 0, 0, 0]);
    let colors = [255, 255, 255, 0, 0, 0, 187, 0, 17, 119, 85, 68];
    assert_eq!(file[48..60], colors);
    assert!(file.ends_with(b"BODY\0\0\0\x06middle"));
}

#[test]
fn title_and_author() {
    let mut info = vec![0; 184];
    info[..13].copy_from_slice(b"A title\0rests");
    info[124..133].copy_from_slice(b"Somebody\0");
    let document = whole(&[chunk(b"WINF", &info), plain(), text("one")]);
    assert_eq!(
        (document.info.title.as_deref(), document.info.author.as_deref()),
        (Some("A title"), Some("Somebody"))
    );
}

#[test]
fn what_is_told() {
    let chunks = [
        // Something more in the look, and in the paragraph.
        para(INCH, &[0, 4, 0, 0, 0, 1, 0x80, 4, 0, 0, 1]),
        text("a\x05b\x06"),
        looks(&[(200, 1, 0, 0)]),
        chunk(b"WHAT", b"?"),
        b"rest".to_vec(),
    ];
    let (document, losses) = read(&chunks);
    assert_eq!(texts(&document.sections[0].blocks), ["ab"]);
    let mut lost: Vec<_> = lost(&losses).into_iter().map(|(what, how, _)| (what, how)).collect();
    lost.sort();
    let expected = [
        (What::Damage, How::Dropped),
        (What::Character, How::Dropped),
        (What::CharacterFormat, How::Dropped),
        (What::ParagraphFormat, How::Dropped),
        (What::Bookmark, How::Dropped),
        (What::Unknown, How::Dropped),
    ];
    assert_eq!(lost, expected);
}

#[test]
fn other_files() {
    let good = file(5, doc(1, 1), &[plain(), text("one")]);
    assert!(is_wordworth(&good));
    assert_eq!(File::parse(&good).expect("a file").into_owned().to_bytes(), good);
    for other in [&b""[..], b"FORM", b"FORM\0\0\0\x04WORD", b"WOWO"] {
        assert!(!is_wordworth(other));
        assert_eq!(open(other, &Limits::default()).err(), Some(Error::NotThisFormat));
    }
    // An empty form is an empty document.
    let (document, _) = open(b"FORM\0\0\0\x04WOWO", &Limits::default()).expect("a file");
    assert_eq!(texts(&document.sections[0].blocks), [""]);
}
