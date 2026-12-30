//! What is read of files that are made here.

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_ibmworks::{File, open};
use docmeleon_text::{
    Alignment, Block, Document, FieldKind, InlineKind, LineSpacing, Lines, Paragraph, PictureKind, RowHeight,
    TabKind, Underline,
};

mod made;

use made::{BODY, FOOTER, HEADER, USUAL, bitmap, file, font, fonts, object, paragraph, sized, stops, table};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of these records, of which nothing may be lost.
fn whole(records: &[Vec<u8>]) -> Document {
    let (document, losses) = read(&file(records, &fonts(), 1));
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn body(text: &[u8]) -> Vec<u8> {
    paragraph(BODY, USUAL, text)
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn blocks(document: &Document) -> &[Block] {
    &document.sections[0].blocks
}

/// The text of a paragraph, with a line for a tab.
fn text(paragraph: &Paragraph) -> String {
    let one = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Field(_) => "#".into(),
        InlineKind::Picture(_) => "@".into(),
        _ => "?".into(),
    };
    paragraph.inlines.iter().map(|inline| one(&inline.kind)).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    let one = |block: &Block| match block {
        Block::Paragraph(paragraph) => text(paragraph),
        Block::Table(_) => "table".into(),
    };
    blocks.iter().map(one).collect()
}

fn twips(twips: i64) -> Length {
    Length::twips(twips)
}

#[test]
fn a_letter() {
    let document = whole(&[body(b"One\ttwo"), body(b""), body(b"three")]);
    assert_eq!(texts(blocks(&document)), ["One|two", "", "three"]);
    assert_eq!(document.info.title.as_deref(), Some("A title"));
    let page = &document.sections[0].page;
    assert_eq!((page.width, page.height), (twips(12240), twips(15840)));
    let margins = page.margins;
    assert_eq!(
        [margins.left, margins.top, margins.right, margins.bottom],
        [1800, 1440, 1440, 720].map(twips)
    );
    assert_eq!(document.default_chars.font.as_deref(), Some("Helvetica"));
    assert_eq!(document.default_chars.size, Some(Length::points(10)));
}

#[test]
fn fonts_go_on_in_the_next_paragraph() {
    let document =
        whole(&[body(b"\x06\x03\x06Bold"), body(b"too\x06\x04\x06under\x06\x05\x06a\x06\x01\x06plain")]);
    let blocks = blocks(&document);
    let looks = |at: usize| of(&blocks[at]).inlines.iter().map(|inline| &inline.props).collect::<Vec<_>>();
    assert_eq!(looks(0)[0].bold, Some(true));
    assert_eq!(looks(0)[0].size, Some(Length::points(14)));
    let second = looks(1);
    assert_eq!(second[0].bold, Some(true));
    assert_eq!((second[1].font.as_deref(), second[1].italic), (Some("Times New Roman"), Some(true)));
    assert_eq!(second[1].underline, Some(Underline::Single));
    // The letters of a font with signs are not letters.
    assert_eq!(second[2].font.as_deref(), Some("ZapfDingbats"));
    assert_eq!(text(of(&blocks[1])), "toounder\u{f061}plain");
    assert_eq!(*second[3], Default::default());
}

#[test]
fn colors_and_unknown_looks_are_told() {
    let fonts = [font(1, "Helvetica", 10, 0x0400), font(3, "Helvetica", 10, 0x0100)];
    let records = [
        body(b"\x05\x05\x05one\x05\x00\x05 two"),
        body(b"\x08\x02\x08x\x08\x00\x08\x06\x03\x06y\x06\x01\x06z"),
    ];
    let (document, losses) = read(&file(&records, &fonts, 1));
    assert_eq!(texts(blocks(&document)), ["one two", "xyz"]);
    assert_eq!(losses.count(What::CharacterFormat), 3);
}

#[test]
fn paragraphs() {
    let heads = [
        [0, 100, 360, 720, 0, 3, 0],
        [-1, -1, 9, 9, 0, 2, 1],
        [-1, 300, 0, 0, 5, 1, 2],
        [0, -1, 0, 1440, 0, 0, 0],
    ];
    let mut records = heads.map(|head| paragraph(BODY, head, b"x")).to_vec();
    records[2].extend(stops(&[(0, -360), (1, 720), (2, 1440), (3, 2880), (0, 2880)]));
    let document = whole(&records);
    let props: Vec<_> = blocks(&document).iter().map(|block| &of(block).props).collect();
    assert_eq!((props[0].left, props[0].first_line), (Some(twips(720)), Some(twips(-360))));
    assert_eq!((props[0].right, props[0].alignment), (Some(twips(100)), Some(Alignment::Justify)));
    // Without margins of its own the numbers for them are nothing.
    assert_eq!((props[1].left, props[1].first_line, props[1].right), (None, None, None));
    assert_eq!(props[1].alignment, Some(Alignment::Center));
    assert_eq!(props[1].line_spacing, Some(LineSpacing::Multiple(Lines::new(3, 2))));
    assert_eq!((props[2].right, props[2].alignment), (Some(twips(300)), Some(Alignment::Right)));
    assert_eq!(props[2].line_spacing, Some(LineSpacing::Multiple(Lines::new(2, 1))));
    let tabs: Vec<_> = props[2].tabs.iter().flatten().map(|tab| (tab.kind, tab.position)).collect();
    let kinds =
        [(TabKind::Left, -360), (TabKind::Right, 720), (TabKind::Center, 1440), (TabKind::Decimal, 2880)];
    assert_eq!(tabs, kinds.map(|(kind, place)| (kind, twips(place))));
    assert_eq!((props[3].left, props[3].first_line), (Some(twips(1440)), Some(twips(-1440))));
}

#[test]
fn ends_of_pages() {
    let document = whole(&[
        body(b"one\n"),
        body(b"two"),
        body(b"\x06\x01\x06\n"),
        body(b"three"),
        body(b"\n"),
        body(b"\n"),
    ]);
    let blocks = blocks(&document);
    assert_eq!(texts(blocks), ["one", "two", "three", ""]);
    let is_new = blocks.iter().map(|block| of(block).props.page_break_before == Some(true));
    assert_eq!(is_new.collect::<Vec<_>>(), [false, true, true, true]);
}

#[test]
fn headers_and_footers() {
    let first = paragraph(HEADER, USUAL, b"\x06\x03\x06Top");
    let footer = paragraph(FOOTER, [-1, -1, 0, 0, 0, 1, 0], b"Page \x10");
    let document = whole(&[body(b"x"), first, paragraph(HEADER, USUAL, b"second"), footer]);
    let section = &document.sections[0];
    let header = section.headers.other.as_deref().unwrap();
    assert_eq!(texts(header), ["Top", "second"]);
    assert_eq!(of(&header[1]).inlines[0].props.bold, Some(true));
    let footer = of(&section.footers.other.as_deref().unwrap()[0]);
    let InlineKind::Field(field) = &footer.inlines[1].kind else { panic!("no field") };
    assert_eq!(field.kind, FieldKind::PageNumber);
    // It does not begin in the font in which the header ended.
    assert_eq!(footer.inlines[0].props.bold, None);
    let empty = whole(&[body(b"x"), paragraph(HEADER, USUAL, b""), paragraph(FOOTER, USUAL, b"")]);
    assert!(empty.sections[0].headers.other.is_none() && empty.sections[0].footers.other.is_none());
}

#[test]
fn letters() {
    let west = whole(&[body(b"d\x82j\x85 vu 20\xf8 \x9c15 gar\x87on co\x0eop")]);
    assert_eq!(texts(blocks(&west)), ["déjà vu 20° £15 garçon co\u{ad}op"]);
    let middle =
        whole(&[body(b"p\xfd\xa1li\xe7 \xa7lu\x9cou\x9fk\xec k\x85\xe5"), body(b"b\xd8hem v\xfdele")]);
    assert_eq!(texts(blocks(&middle)), ["příliš žluťoučký kůň", "během vřele"]);
}

#[test]
fn a_picture_in_the_text() {
    let picture = object(12, true, 0, [100, 200, 820, 560], &sized(&bitmap()));
    let document = whole(&[body(b"see \x0bLN\xb8\x00\x0b here"), picture, body(b"next")]);
    assert_eq!(texts(blocks(&document)), ["see @ here", "next"]);
    let InlineKind::Picture(placed) = &of(&blocks(&document)[0]).inlines[1].kind else {
        panic!("no picture")
    };
    assert_eq!((placed.width, placed.height), (Some(twips(720)), Some(twips(360))));
    assert_eq!(document.pictures[0].kind, PictureKind::Dib);
    assert_eq!(document.pictures[0].data[..], bitmap()[14..]);
    // One that is not there.
    let (document, losses) = read(&file(&[body(b"see \x0bLN\xb8\x00\x0b")], &fonts(), 1));
    assert_eq!((texts(blocks(&document)), losses.count(What::Picture)), (vec!["see ".to_owned()], 1));
}

#[test]
fn things_on_a_page() {
    let edges = [720, 0, 1440, 100];
    let text = [font(9, "Courier Bold", 16, 0), sized(b"IN A BOX\0")].concat();
    let records = [
        body(b"one\n"),
        body(b"two"),
        body(b"three"),
        body(b"four"),
        object(12, false, 0, edges, &sized(&bitmap())),
        object(14, false, 1, edges, &text),
        object(1, false, 1, edges, &[]),
        object(13, false, 0, edges, &sized(b"\0\x20\xd3\xa8\xa8")),
    ];
    let (document, losses) = read(&file(&records, &fonts(), 2));
    assert_eq!(texts(blocks(&document)), ["@", "one", "two", "IN A BOX", "three", "four"]);
    let own = of(&blocks(&document)[3]);
    assert_eq!((own.props.left, own.inlines[0].props.bold), (Some(twips(720)), Some(true)));
    // Two stand elsewhere, a line is not drawn, and the other picture is not read.
    let count = |what: What, how: How| {
        losses.iter().find(|loss| (loss.what, loss.how) == (what, how)).map(|loss| loss.count)
    };
    assert_eq!(count(What::Object, How::Approximated), Some(2));
    assert_eq!(count(What::Object, How::Dropped), Some(1));
    assert_eq!(count(What::Picture, How::Dropped), Some(1));
}

#[test]
fn a_table() {
    let rows: [(i32, &[&[u8]]); 2] =
        [(344, &[b"Name", b"What"]), (600, &[b"n", b"first\rsecond \x06\x03\x06bold"])];
    let table = table(0, [36, 0, 9000, 944], &[1722, 6252], &rows, 4);
    let (document, losses) = read(&file(&[body(b"x"), table], &fonts(), 1));
    assert_eq!(losses.count(What::Table), 1);
    assert_eq!(texts(blocks(&document)), ["table", "x"]);
    let Block::Table(table) = &blocks(&document)[0] else { panic!("no table") };
    assert_eq!(table.rows.len(), 2);
    assert_eq!((table.rows[0].left, table.rows[1].height), (twips(36), RowHeight::AtLeast(twips(600))));
    let cells = &table.rows[1].cells;
    assert_eq!([cells[0].width, cells[1].width], [twips(1722), twips(6252)]);
    assert!(cells[0].borders.left.is_some());
    assert_eq!(texts(&cells[1].blocks), ["first/second bold"]);
    let first = &of(&cells[0].blocks[0]).inlines[0].props;
    assert_eq!((first.font.as_deref(), first.underline), (Some("Times New Roman"), None));
}

#[test]
fn a_file_that_is_cut_off() {
    let whole = file(&[body(b"one"), body(b"two"), body(b"three")], &fonts(), 1);
    let (document, losses) = read(&whole[..made::RECORDS + 21 + 21 + 20]);
    assert_eq!(texts(blocks(&document)), ["one", "two"]);
    assert_eq!(losses.count(What::Damage), 1);
    assert_eq!(texts(blocks(&read(&whole[..18]).0)), [""]);
}

#[test]
fn other_files() {
    for data in [&b""[..], b"IBM Works OS/2\0\0SS", b"IBM Works"] {
        assert_eq!(File::parse(data).err(), Some(Error::NotThisFormat));
    }
    let data = file(&[body(b"x")], &fonts(), 1);
    let owned = File::parse(&data).unwrap().into_owned();
    assert_eq!(owned.to_bytes(), data);
}
