//! What the parts of a WriteNow file become in a document.

use std::borrow::Cow;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use docmeleon_writenow::{
    Alignment as Along, Cell as Place, Color as Named, File, Font as Face, Item, Look, Pages, Parts, Placed,
    Ruler, Setup, Start, Tab, TabKind as Kind, Text, Version, open, version,
};

fn letters(text: &[u8]) -> Item {
    Item::Letters(text.to_vec())
}

fn text(items: Vec<Item>) -> Text {
    Text { height: 16, items, ..Text::default() }
}

/// Text between margins of an inch.
fn plain() -> Item {
    Item::Ruler(ruler())
}

fn ruler() -> Ruler {
    Ruler { left: 72, right: 72, first: 72, spacing: 16, ..Ruler::default() }
}

fn look() -> Look {
    Look { size: 12, ..Look::default() }
}

fn face(number: u16, name: &str) -> Face {
    Face { number, name: name.to_owned() }
}

fn parts(main: Vec<Text>) -> Parts<'static> {
    Parts {
        main,
        bands: vec![text(vec![letters(b"\r")]), text(vec![letters(b"\r")])],
        fonts: vec![face(3, "Geneva"), face(20, "Times"), face(23, "Symbol")],
        colors: vec![Named::default(), Named { rgb: Rgb::WHITE, name: String::new() }],
        ..Parts::default()
    }
}

fn read(parts: &Parts<'_>) -> (Document, Losses) {
    let file = File::from_parts(parts, Version::New).expect("a file");
    open(&file.to_bytes(), &Limits::default()).expect("a document")
}

fn read_text(items: Vec<Item>) -> (Vec<Paragraph>, Losses) {
    let (document, losses) = read(&parts(vec![text(items)]));
    assert_eq!(document.sections.len(), 1);
    (paragraphs(&document.sections[0].blocks), losses)
}

fn paragraphs(blocks: &[Block]) -> Vec<Paragraph> {
    let paragraph = |block: &Block| match block {
        Block::Paragraph(p) => p.clone(),
        Block::Table(_) => panic!("no table"),
    };
    blocks.iter().map(paragraph).collect()
}

/// The text of a paragraph, with `^` for a tab, `[P]`, `[D]` and `[T]` for fields, `[0]` for a note and so on.
fn words_of(p: &Paragraph) -> String {
    let word = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "^".to_owned(),
        InlineKind::Picture(_) => "*".to_owned(),
        InlineKind::Field(field) => format!("[{}]", &format!("{:?}", field.kind)[..1]),
        InlineKind::Note(id) => format!("[{}]", id.0),
        InlineKind::NoteNumber => "[#]".to_owned(),
        InlineKind::Break(kind) => format!("[{kind:?}]"),
        other => panic!("{other:?}"),
    };
    p.inlines.iter().map(word).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(words_of).collect()
}

fn kinds(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn points(n: i64) -> Option<Length> {
    Some(Length::points(n))
}

#[test]
fn what_is_writenow() {
    let file =
        File::from_parts(&parts(vec![text(vec![plain(), letters(b"Hello\r")])]), Version::New).unwrap();
    let bytes = file.to_bytes();
    assert_eq!(version(&bytes), Some(Version::New));
    assert_eq!(File::parse(&bytes).unwrap().to_bytes(), bytes);
    for other in [&b""[..], &bytes[..4], b"{\\rtf1 }", &[0; 8], &[0; 4000]] {
        assert_eq!(version(other), None);
        assert_eq!(File::parse(other), Err(Error::NotThisFormat));
    }
}

#[test]
fn characters() {
    let of = |font, style, color| Item::Look(Look { font, style, color, ..look() });
    let mut parts = parts(vec![text(vec![
        plain(),
        of(0, 0, 0),
        letters(b"Caf\x8e "),
        of(1, 3, 2),
        letters(b"Times\t"),
        of(2, 0, 0),
        letters(b"a\r"),
        Item::Look(Look { underline: 2, strike: 0x80, shift: 3, size: 9, ..look() }),
        letters(b"up"),
        Item::SoftHyphen,
        Item::Field(0),
        letters(b"\r"),
    ])]);
    parts.colors.push(Named { rgb: Rgb { red: 0xffff, green: 0, blue: 0 }, name: "Red".to_owned() });
    let (document, losses) = read(&parts);
    assert!(losses.is_empty(), "{losses:?}");
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all.iter().map(words_of).collect::<Vec<_>>(), ["Café Times^\u{f061}", "up\u{ad}[P]"]);
    let props: Vec<_> = all[0].inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!(props[0], &CharProps::default());
    let red = Color::Rgb(Rgb { red: 0xffff, green: 0, blue: 0 });
    let times = CharProps {
        font: Some("Times".into()),
        bold: Some(true),
        italic: Some(true),
        color: Some(red),
        ..CharProps::default()
    };
    assert_eq!((props[1], props[2]), (&times, &times));
    assert_eq!(props[3].font.as_deref(), Some("Symbol"));
    let raised = CharProps {
        size: points(9),
        underline: Some(Underline::Double),
        strike: Some(Strike::Single),
        position: Some(Position::Raised(Length::points(3))),
        ..CharProps::default()
    };
    assert_eq!(all[1].inlines[0].props, raised);
}

#[test]
fn what_cannot_be_read_is_told() {
    let (all, losses) = read_text(vec![
        plain(),
        letters(b"a\x01b"),
        Item::Look(Look { font: 9, ..look() }),
        letters(b"c"),
        Item::Note,
        Item::Field(9),
        Item::Picture(Placed::default()),
        Item::Look(Look { underline: 8, ..look() }),
        letters(b"d\r"),
    ]);
    assert_eq!(all.iter().map(words_of).collect::<Vec<_>>(), ["abcd"]);
    let dropped = |what| (what, How::Dropped, 1);
    let mut kinds = kinds(&losses);
    kinds.sort_by_key(|kind| format!("{kind:?}"));
    let expected = [
        dropped(What::Character),
        (What::CharacterFormat, How::Approximated, 1),
        dropped(What::Field),
        (What::Font, How::Replaced, 1),
        dropped(What::Note),
        dropped(What::Picture),
    ];
    assert_eq!(kinds, expected);
}

#[test]
fn rulers() {
    let tab = |position, kind| Tab { position, kind };
    let of = Ruler {
        left: 108,
        right: 90,
        first: 90,
        spacing: 24,
        fixed: true,
        alignment: Along::Justify,
        tabs: vec![tab(300, Kind::Decimal), tab(144, Kind::Left), tab(200, Kind::Center)],
        ..Ruler::default()
    };
    let (all, losses) = read_text(vec![
        plain(),
        letters(b"The most of the text says where the margins are.\r"),
        Item::Ruler(of),
        letters(b"One"),
        Item::Leader(b'.'),
        letters(b"2\r"),
    ]);
    assert!(losses.is_empty(), "{losses:?}");
    let ParaProps { left, right, first_line, alignment, line_spacing, tabs, .. } = &all[1].props;
    assert_eq!((*left, *right, *first_line), (points(36), points(18), points(-18)));
    assert_eq!(*alignment, Some(Alignment::Justify));
    assert_eq!(*line_spacing, Some(LineSpacing::Exactly(Length::points(24))));
    let tabs: Vec<_> = tabs.iter().flatten().map(|tab| (tab.position, tab.kind, tab.leader)).collect();
    // The leader is of the tab that it fills the room of.
    let expected = [
        (Length::points(72), TabKind::Left, TabLeader::Dots),
        (Length::points(128), TabKind::Center, TabLeader::None),
        (Length::points(228), TabKind::Decimal, TabLeader::None),
    ];
    assert_eq!(tabs, expected);
}

#[test]
fn styles() {
    let (document, _) = read(&parts(vec![text(vec![plain(), letters(b"a\r")])]));
    let names: Vec<_> = document.styles.iter().map(|style| style.name.as_str()).collect();
    assert_eq!(names, docmeleon_writenow::STYLES);
    let kinds: Vec<_> = document.styles.iter().map(|style| style.kind).collect();
    use StyleKind::*;
    assert_eq!(kinds, [Paragraph, Paragraph, Paragraph, Paragraph, Character, Character, Paragraph]);
    assert_eq!(document.styles[0].based_on, None);
    assert_eq!(document.styles[1].based_on, Some(StyleId(0)));
    // The header's style says that it is in the middle, and nothing else.
    let centred = ParaProps { alignment: Some(Alignment::Center), ..ParaProps::default() };
    assert_eq!((&document.styles[1].paras, &document.styles[1].chars), (&centred, &CharProps::default()));
    let blocks = &document.sections[0].blocks;
    assert_eq!(paragraphs(blocks)[0].style, Some(StyleId(0)));
}

#[test]
fn the_page() {
    let mut parts = parts(vec![text(vec![plain(), letters(b"a\r")])]);
    parts.setup = Setup { binding: [36, 0], alternate: true, first_page: 5, ..Setup::default() };
    parts.setup.width -= 36;
    let (document, losses) = read(&parts);
    assert!(losses.is_empty(), "{losses:?}");
    assert!(document.mirrored_margins);
    let Section { page, first_page, columns, .. } = &document.sections[0];
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    // Half of the wrap factor and 7 are above the text and half are below it.
    let room = Length::points(65) + Length::twips(310);
    let inch = Length::points(72);
    assert_eq!(page.margins, Sides { top: room, right: inch, bottom: room, left: inch });
    assert_eq!((page.gutter, *first_page, columns.count), (Length::points(36), Some(5), 1));
}

#[test]
fn headers_come_and_go() {
    let of_page = |start, items| Text { start, ..text(items) };
    let mut parts = parts(vec![
        text(vec![plain(), letters(b"one\r")]),
        of_page(Start::Page, vec![letters(b"two"), Item::Header, letters(b"\r")]),
        of_page(Start::Page, vec![Item::Header, letters(b"three\r")]),
        of_page(Start::Page, vec![Item::Footer, letters(b"four\r")]),
    ]);
    parts.bands = vec![
        text(vec![letters(b"first "), Item::Field(0), letters(b"\r")]),
        text(vec![letters(b"\r")]),
        text(vec![letters(b"second\r")]),
        text(vec![letters(b"even\r")]),
        text(vec![letters(b"foot\r")]),
    ];
    parts.band_pages = vec![Pages::All, Pages::Even, Pages::All];
    let (document, losses) = read(&parts);
    assert!(losses.is_empty(), "{losses:?}");
    assert!(document.even_pages_differ);
    let of = |band: &Option<Vec<Block>>| band.as_ref().map(|blocks| texts(blocks).concat());
    let bands: Vec<_> = document
        .sections
        .iter()
        .map(|s| [&s.headers, &s.footers].map(|b| [of(&b.other), of(&b.even)]))
        .collect();
    let some = |text: &str| Some(text.to_owned());
    let expected = [
        [[some("first [P]"), some("first [P]")], [None, None]],
        [[some("second"), some("second")], [None, None]],
        [[None, some("even")], [None, None]],
        [[None, None], [some("foot"), some("foot")]],
    ];
    assert_eq!(bands, expected);
    let starts: Vec<_> = document.sections.iter().map(|s| (s.start, texts(&s.blocks).concat())).collect();
    let expected = ["one", "two", "three", "four"].map(|text| (SectionStart::Page, text.to_owned()));
    assert_eq!(starts[1..], expected[1..]);
}

#[test]
fn notes() {
    let mut parts = parts(vec![text(vec![
        plain(),
        letters(b"One"),
        Item::Note,
        letters(b" and two"),
        Item::Note,
        letters(b"\r"),
    ])]);
    parts.notes =
        vec![text(vec![Item::Field(3), letters(b" a\r")]), text(vec![Item::Field(3), letters(b" b\rc\r")])];
    let (document, losses) = read(&parts);
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(texts(&document.sections[0].blocks), ["One[0] and two[1]"]);
    let notes: Vec<_> = document.notes.iter().map(|note| (note.kind, texts(&note.blocks))).collect();
    let words = |all: &[&str]| all.iter().map(|&text| text.to_owned()).collect::<Vec<_>>();
    let expected = [(NoteKind::Footnote, words(&["[#] a"])), (NoteKind::Footnote, words(&["[#] b", "c"]))];
    assert_eq!(notes, expected);
}

#[test]
fn tables() {
    let cell = |place, lines| Place { place, lines, fill: 1, ..Place::default() };
    let line = [1; 4];
    let main = Text {
        keep: true,
        ..text(vec![
            plain(),
            Item::Table(Place::default()),
            Item::Cell(cell([0, 0, 21, 101], line)),
            letters(b"a\r"),
            Item::Cell(cell([0, 100, 41, 201], line)),
            letters(b"b\r"),
            Item::Cell(cell([20, 0, 41, 101], line)),
            letters(b"c\r"),
            Item::EndTable,
            letters(b"\rafter\r"),
        ])
    };
    let (document, losses) = read(&parts(vec![main]));
    assert!(losses.is_empty(), "{losses:?}");
    let blocks = &document.sections[0].blocks;
    let [Block::Table(table), Block::Paragraph(_), ..] = &blocks[..] else { panic!("{blocks:?}") };
    let rows: Vec<Vec<_>> = table
        .rows
        .iter()
        .map(|row| {
            row.cells.iter().map(|cell| (cell.width, cell.join, texts(&cell.blocks).concat())).collect()
        })
        .collect();
    let is = |width, join, text: &str| (Length::points(width), join, text.to_owned());
    let expected = [
        [is(100, CellJoin::None, "a"), is(100, CellJoin::First, "b")],
        [is(100, CellJoin::None, "c"), is(100, CellJoin::WithAbove, "")],
    ];
    assert_eq!(rows, expected);
    let heights: Vec<_> = table.rows.iter().map(|row| row.height).collect();
    assert_eq!(heights, [RowHeight::AtLeast(Length::points(20)); 2]);
    let border = Some(Border { kind: BorderKind::Single, width: Length::points(1), color: Color::Auto });
    assert_eq!(
        table.rows[0].cells[0].borders,
        Sides { top: border, right: border, bottom: border, left: border }
    );
    // White is what a cell without a colour has.
    assert_eq!(table.rows[0].cells[0].fill, Color::Auto);
}

#[test]
fn text_on_one_page() {
    let kept = |start, words: &[u8]| Text { start, keep: true, ..text(vec![letters(words)]) };
    let (document, losses) = read(&parts(vec![
        text(vec![plain(), letters(b"a\r")]),
        kept(Start::Below, b"b\rc\r"),
        kept(Start::Page, b"d\r"),
        Text { start: Start::Column, ..text(vec![letters(b"e\r")]) },
    ]));
    assert!(losses.is_empty(), "{losses:?}");
    let all = paragraphs(&document.sections[0].blocks);
    let keeps: Vec<_> = all
        .iter()
        .map(|p| (words_of(p), p.props.keep_together, p.props.keep_with_next, p.props.page_break_before))
        .collect();
    let (yes, is) = (Some(true), |text: &str| text.to_owned());
    let expected = [
        (is("a"), None, None, None),
        (is("b"), yes, yes, None),
        (is("c"), yes, None, None),
        (is("d"), yes, None, yes),
        (is("[Column]e"), None, None, None),
    ];
    assert_eq!(keeps, expected);
}

/// A file of WriteNow 2.2 with these texts: the main text, the header and the footer, and the footnotes.
fn old_file(lists: [&[(u8, &[u8])]; 3]) -> Vec<u8> {
    let mut out = vec![0; 0x200];
    let mut block = |data: &[u8]| {
        let at = out.len() as u32;
        out.extend((data.len() as u16).to_be_bytes());
        out.extend(data);
        at.to_be_bytes()
    };
    let mut places = Vec::new();
    for list in lists {
        let mut entries = Vec::new();
        for &(flags, text) in list {
            let at = block(text);
            entries.extend([flags, at[1], at[2], at[3], 0, 16]);
        }
        places.extend(block(&entries));
    }
    for head in [0x008, 0x104] {
        out[head..head + 12].copy_from_slice(&places);
        // One column on a page of 612 by 792 points, and numbers with the notes.
        for (at, value) in [(0x6e, 0x0100_u16), (0x7c, 792), (0x7e, 612), (0x62, 0x0100), (0x78, 1)] {
            out[head + at..head + at + 2].copy_from_slice(&value.to_be_bytes());
        }
    }
    out
}

#[test]
fn old_versions() {
    // Times 14 bold, a ruler of 90, 540 from the left and 108 with a stop at 300, raised by 3, a tab filled with dots, and a note.
    let main = [
        &b"\xff\x00\x14\x0e\x01\xf7\xfc\x00\x5a\x02\x1c\x00\x6c\x02\x12\x04\xb0\xf7Old"[..],
        b"\xf9\x03\xf7up\xf9\x00\xf7\xfa.\xf7end\xf4\r",
    ]
    .concat();
    let bytes = old_file([
        &[(0, &main), (0x10, b"next page\r")],
        &[(0, b"head \xfd\x00\xf7\r"), (0, b"\r")],
        &[(0, b"\xfd\x03\xf7 note\r")],
    ]);
    assert_eq!(version(&bytes), Some(Version::Old));
    let (document, losses) = open(&bytes, &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    let section = &document.sections[0];
    let all = paragraphs(&section.blocks);
    assert_eq!(all.iter().map(words_of).collect::<Vec<_>>(), ["Oldup^end[0]", "next page"]);
    assert_eq!(all[1].props.page_break_before, Some(true));
    let defaults = &document.default_chars;
    assert_eq!((defaults.font.as_deref(), defaults.size), (Some("Times"), points(14)));
    let first = &all[0];
    assert_eq!(first.inlines[0].props.bold, Some(true));
    assert_eq!(first.inlines[1].props.position, Some(Position::Raised(Length::points(3))));
    assert_eq!((first.props.first_line, first.props.alignment), (points(18), Some(Alignment::Center)));
    assert_eq!(
        (section.page.margins.left, section.page.margins.right),
        (Length::points(90), Length::points(72))
    );
    assert_eq!(texts(section.headers.other.as_ref().unwrap()), ["head [P]"]);
    assert_eq!(texts(&document.notes[0].blocks), ["[#] note"]);
    assert_eq!(document.styles, []);
}

#[test]
fn old_records_that_are_not_known() {
    let bytes = old_file([&[(0, b"a\xf8\x01\xf7b\r")], &[], &[]]);
    let (document, losses) = open(&bytes, &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["ab"]);
    assert_eq!(kinds(&losses), [(What::Unknown, How::Dropped, 1)]);
}

#[test]
fn a_picture() {
    let mut parts = parts(vec![text(vec![
        plain(),
        Item::Picture(Placed {
            picture: 0,
            size: [50, 100],
            drawn: [-50, 0, 0, 100],
            shown: [-50, 10, -5, 100],
            scale: [1 << 16; 2],
        }),
        letters(b"\r"),
    ])]);
    parts.pictures = vec![Cow::Borrowed(b"\0\x0a\0\0\0\0\0\x32\0\x64\x11\x01\xff")];
    let (document, losses) = read(&parts);
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!((document.pictures[0].kind, document.pictures[0].data.len()), (PictureKind::Pict, 13));
    let all = paragraphs(&document.sections[0].blocks);
    let InlineKind::Picture(placed) = &all[0].inlines[0].kind else { panic!("a picture") };
    assert_eq!((placed.height, placed.width), (points(45), points(90)));
    let [top, right, bottom, left] = [0, 0, 5, 10].map(Length::points);
    assert_eq!(placed.crop, Sides { top, right, bottom, left });
}
