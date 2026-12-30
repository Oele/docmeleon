//! What a document has of a file, from files made here chunk by chunk.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_prowrite::{File, is_prowrite, open};
use docmeleon_text::{
    Alignment, Block, Document, FieldKind, FontFamily, Inline, InlineKind, LineSpacing, Lines, NumberKind,
    ParaProps, Paragraph, Position, TabKind, Underline,
};

fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = [&name[..], &(data.len() as u32).to_be_bytes(), data].concat();
    out.resize(out.len().next_multiple_of(2), 0);
    out
}

fn form(chunks: &[Vec<u8>]) -> Vec<u8> {
    chunk(b"FORM", &[&b"WORD"[..], &chunks.concat()].concat())
}

fn font(number: u8, size: u8, name: &str) -> Vec<u8> {
    chunk(b"FONT", &[&[number, 0, 0, size], name.as_bytes(), &[0]].concat())
}

/// Paragraphs that are half an inch from both sides, with a look.
fn para(rest: [u8; 6]) -> Vec<u8> {
    place([360, 360, 360], rest, 0)
}

fn place(places: [u16; 3], rest: [u8; 6], size: u8) -> Vec<u8> {
    let places: Vec<u8> = places.iter().flat_map(|place| place.to_be_bytes()).collect();
    chunk(b"PARA", &[&places[..], &rest, &[0, 0, 0, size]].concat())
}

fn text(text: &str) -> Vec<u8> {
    chunk(b"TEXT", &text.chars().map(|letter| letter as u8).collect::<Vec<_>>())
}

const PLAIN: [u8; 6] = [0, 0, 1, 0, 0, 6];

fn doc() -> Vec<u8> {
    chunk(b"DOC ", &[0, 1, 0, 0, 0, 0, 0, 0])
}

/// A file with a font, and with these chunks in its document.
fn file(chunks: &[Vec<u8>]) -> Vec<u8> {
    form(&[vec![font(1, 11, "topaz"), font(2, 24, "Times"), doc()], chunks.to_vec()].concat())
}

fn read(chunks: &[Vec<u8>]) -> (Document, Losses) {
    open(&file(chunks), &Limits::default()).expect("a file of ProWrite")
}

/// The document of chunks of which nothing is lost.
fn whole(chunks: &[Vec<u8>]) -> Document {
    let (document, losses) = read(chunks);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    fn of(block: &Block) -> &Paragraph {
        match block {
            Block::Paragraph(paragraph) => paragraph,
            Block::Table(_) => panic!("a table"),
        }
    }
    blocks.iter().map(of).collect()
}

/// The text of inlines: `»` is a tab, `#`, `@` and `:` are the number of a page, the date and the time.
fn said(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::Field(field) => match field.kind {
            FieldKind::PageNumber => "#".into(),
            FieldKind::Date => "@".into(),
            FieldKind::Time => ":".into(),
            _ => panic!("{field:?}"),
        },
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| said(&paragraph.inlines)).collect()
}

/// So many tenths of a point.
fn tenths(count: i64) -> Option<Length> {
    Some(Length::points(count).scaled(1, 10))
}

#[test]
fn only_its_own_files() {
    let data = file(&[para(PLAIN), text("text")]);
    assert!(is_prowrite(&data));
    assert_eq!(File::parse(&data).expect("a file").to_bytes(), data);
    let other = chunk(b"FORM", b"WOWOTEXT\0\0\0\0");
    for other in [&b""[..], b"FORM", b"FORM\0\0\0\x04WOR", b"LIST\0\0\0\x04WORD", &other] {
        assert!(!is_prowrite(other), "{other:?}");
        assert_eq!(File::parse(other), Err(Error::NotThisFormat));
    }
}

#[test]
fn each_text_is_a_paragraph() {
    let document = whole(&[para(PLAIN), text("One\ttwo"), text(""), text("caf\u{e9}\u{a0}\u{bd}")]);
    let [section] = &document.sections[..] else { panic!("one section") };
    assert_eq!(texts(&section.blocks), ["One»two", "", "café\u{a0}½"]);
    assert_eq!(document.default_chars.font.as_deref(), Some("topaz"));
    assert_eq!(document.default_chars.size, Some(Length::points(11)));
    assert_eq!(document.default_tab, Some(Length::points(36)));
    // Letter, with a quarter of an inch that every page has at its sides, and the half that this text has.
    let page = section.page;
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    assert_eq!((page.margins.left, page.margins.right), (Length::points(54), Length::points(54)));
    assert_eq!(
        (page.margins.top, page.header, page.footer),
        (Length::points(36), page.margins.top, page.margins.bottom)
    );
    assert_eq!((section.first_page, section.page_numbers), (None, NumberKind::Decimal));
    // The font of the system is like that of a typewriter.
    let [font] = &document.fonts[..] else { panic!("{:?}", document.fonts) };
    assert_eq!((&*font.name, font.family, font.is_fixed), ("topaz", FontFamily::Modern, Some(true)));
    assert_eq!(font.other.as_deref(), Some("Courier New"));
}

#[test]
fn looks_change_within_a_text() {
    let changes = [
        [0, 4, 1, 2, 0, 6, 0, 0],
        [0, 8, 1, 1 | 4, 1, 7, 0, 0],
        [0, 10, 2, 0, 2, 0, 0, 0],
        [0, 12, 1, 0, 0, 6, 0, 0],
    ];
    let document =
        whole(&[para(PLAIN), text("one two three"), chunk(b"FSCC", &changes.concat()), text("plain")]);
    let all = paragraphs(&document.sections[0].blocks);
    let runs: Vec<_> = all[0].inlines.iter().map(|inline| said(std::slice::from_ref(inline))).collect();
    assert_eq!(runs, ["one ", "two ", "th", "re", "e"]);
    let props = |at: usize| &all[0].inlines[at].props;
    assert!(props(0).is_empty() && props(4).is_empty() && all[1].inlines[0].props.is_empty());
    assert_eq!((props(1).bold, props(1).color), (Some(true), None));
    assert_eq!((props(2).italic, props(2).underline), (Some(true), Some(Underline::Single)));
    assert_eq!(
        (props(2).position, props(2).color),
        (Some(Position::Super), Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))))
    );
    assert_eq!((props(3).font.as_deref(), props(3).size), (Some("Times"), Some(Length::points(24))));
    assert_eq!((props(3).position, props(3).color), (Some(Position::Sub), Some(Color::Rgb(Rgb::WHITE))));
}

/// Later versions have fonts of which the size stands beside the look.
#[test]
fn fonts_without_a_size() {
    let look = [0, 0, 1, 0, 0, 0];
    let colors = chunk(b"COLR", &[30, 37, 31, 36, 32, 35, 34, 33]);
    let change = chunk(b"FSCC", &[0, 2, 1, 0, 0, 6, 0, 24]);
    let chunks =
        [place([0; 3], look, 12), text("one two"), place([0; 3], look, 10), text("ab"), text("cd"), change];
    let file = form(&[vec![font(1, 0, "CG Times"), colors, doc()], chunks.to_vec()].concat());
    let (document, losses) = open(&file, &Limits::default()).expect("a file");
    assert!(losses.is_empty());
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(document.fonts[0].other.as_deref(), Some("Times New Roman"));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all[1].inlines[0].props.size, Some(Length::points(10)));
    assert_eq!(all[2].mark.size, Some(Length::points(24)));
    assert_eq!(all[2].mark.color, Some(Color::Rgb(Rgb::from_bytes([0, 0, 255]))));
}

#[test]
fn how_paragraphs_stand() {
    let of = |spacing: u8, alignment: u8| [spacing, alignment, 1, 0, 0, 6];
    let stops = chunk(b"TABS", &[0x0b, 0x40, 1, 0, 2, 0xd0, 0, 0, 0x15, 0x18, 2, 0, 5, 0, 3, 0]);
    let document = whole(&[
        para(PLAIN),
        text("the text that most of the document looks like"),
        place([360, 720, 540], of(0, 3), 0),
        stops,
        text("1.\thanging"),
        chunk(b"TABS", b""),
        place([720, 360, 360], of(8, 1), 0),
        text("half more"),
        place([0, 0, 0], of(16, 2), 0),
        text("double"),
    ]);
    let props = |at: usize| -> ParaProps { paragraphs(&document.sections[0].blocks)[at].props.clone() };
    assert!(props(0).is_empty());
    assert_eq!(
        (props(1).left, props(1).first_line, props(1).right),
        (tenths(360), tenths(-360), tenths(180))
    );
    assert_eq!(props(1).alignment, Some(Alignment::Justify));
    let stops: Vec<_> = props(1).tabs.expect("stops").iter().map(|stop| (stop.position, stop.kind)).collect();
    let stop = |place: i64, kind| (tenths(place - 360).expect("a place"), kind);
    let expected = [
        stop(720, TabKind::Left),
        stop(1280, TabKind::Decimal),
        stop(2880, TabKind::Center),
        stop(5400, TabKind::Right),
    ];
    assert_eq!(stops, expected);
    assert_eq!((props(2).first_line, props(2).left, props(2).tabs), (tenths(360), None, None));
    let spacing = |halves| Some(LineSpacing::Multiple(Lines::new(halves, 2)));
    assert_eq!((props(2).line_spacing, props(2).alignment), (spacing(3), Some(Alignment::Center)));
    assert_eq!((props(3).line_spacing, props(3).alignment), (spacing(4), Some(Alignment::Right)));
    assert_eq!((props(3).left, props(3).right), (tenths(-360), tenths(-360)));
}

#[test]
fn pages_and_their_breaks() {
    let page = || chunk(b"PAGE", b"");
    let paper = chunk(b"PSET", &[3, 0, 0, 0, 0x17, 0x41, 0, 0, 0x20, 0xe3, 0, 0, 0, 0]);
    let section =
        [&[0, 4, 1, 0, 0, 0x2e, 2, 0, 2, 0xd0, 1, 0x68, 0, 0x5a, 0, 0xb4, 0, 90, 0, 0xb4][..], &[0; 100]]
            .concat();
    let chunks = [
        paper,
        chunk(b"SECT", &section),
        para(PLAIN),
        text("one"),
        page(),
        text("two"),
        page(),
        page(),
        text("four"),
    ];
    let document = whole(&chunks);
    let [section] = &document.sections[..] else { panic!("one section") };
    assert_eq!(texts(&section.blocks), ["one", "two", "", "four"]);
    let starts: Vec<_> = paragraphs(&section.blocks).iter().map(|p| p.props.page_break_before).collect();
    assert_eq!(starts, [None, Some(true), Some(true), Some(true)]);
    assert_eq!((section.first_page, section.page_numbers), (Some(4), NumberKind::UpperRoman));
    assert_eq!((section.columns.count, Some(section.columns.gap)), (2, tenths(180)));
    let page = section.page;
    assert_eq!((Some(page.width), Some(page.height)), (tenths(0x1741), tenths(0x20e3)));
    assert_eq!((Some(page.margins.top), Some(page.margins.bottom)), (tenths(720), tenths(360)));
    assert_eq!((Some(page.margins.left), Some(page.margins.right)), (tenths(450), tenths(540)));
    assert_eq!((Some(page.gutter), document.mirrored_margins), (tenths(90), true));
}

fn band(name: &[u8; 4], pages: u8, is_on_first: bool, says: &str) -> Vec<u8> {
    [chunk(name, &[pages, is_on_first.into(), 0, 0, 0, 0]), para(PLAIN), text(says)].concat()
}

fn bands(bands: &[Vec<u8>]) -> Document {
    whole(&[vec![para(PLAIN), text("text")], bands.to_vec()].concat())
}

#[test]
fn headers_and_footers() {
    let said = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(|blocks| texts(blocks).concat());
    // On all pages.
    let document = bands(&[band(b"HEAD", 3, true, "\u{81}\t\u{80}"), band(b"FOOT", 0, true, "")]);
    let section = &document.sections[0];
    assert_eq!(said(&section.headers.other).as_deref(), Some("@»#"));
    assert_eq!((said(&section.headers.first), said(&section.footers.other)), (None, None));
    assert!(!section.first_page_differs && !document.even_pages_differ);
    // On all but the first; one that is on no page is not shown.
    let document = bands(&[band(b"HEAD", 0, true, "unseen"), band(b"FOOT", 3, false, "\u{82} foot")]);
    let section = &document.sections[0];
    assert!(section.first_page_differs && !document.even_pages_differ);
    assert_eq!(said(&section.headers.other), None);
    assert_eq!((said(&section.footers.other).as_deref(), &section.footers.first), (Some(": foot"), &None));
    // On left pages and on right ones.
    let document = bands(&[
        band(b"HEAD", 1, false, "left"),
        band(b"HEAD", 2, true, "right"),
        band(b"FOOT", 3, true, "foot"),
    ]);
    let section = &document.sections[0];
    assert!(!section.first_page_differs && document.even_pages_differ);
    assert_eq!(said(&section.headers.other).as_deref(), Some("right"));
    assert_eq!(said(&section.headers.even).as_deref(), Some("left"));
    assert_eq!(said(&section.footers.even).as_deref(), Some("foot"));
}

/// Numbers of two bytes.
fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

#[test]
fn pictures_stand_behind_the_text() {
    // How large it is, its page, and where it is there; it has a mask, and is packed.
    let head = |page, left, top| words(&[16, 2, page, left, top, 0x0101, 0x0100]);
    let old = |page, left, top, rows: &[u8]| {
        [chunk(b"PINF", &head(page, left, top)), chunk(b"BODY", rows)].concat()
    };
    // One of 8 by 2 dots that is twice as large on the page, with two colours.
    let mut new = [&head(0, 720, 900)[..12], &words(&[8, 2, 1])].concat();
    new.resize(62, 0);
    new[..4].copy_from_slice(&[0, 16, 0, 4]);
    new.extend([0x0f, 0xff, 0x0f, 0x80]);
    // First the dots of both rows, then where they are.
    new.extend(b"\x03r1r2\x03m1m2");
    let colors = chunk(b"COLR", &[0x25, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24]);
    let pictures = [
        chunk(b"PCTS", &[3, 0]),
        old(1, 1080, 720, b"last"),
        old(0, 100, 720, b"first"),
        chunk(b"BMAP", &new),
        // One that has no dots, and one without a size.
        chunk(b"PINF", &head(0, 0, 0)),
        old(0, 0, 0, b"none"),
    ];
    let mut pictures = pictures.concat();
    let nothing = pictures.len() - 4 - 8 - 14;
    pictures[nothing..nothing + 2].fill(0);
    let (document, losses) = read(&[colors, para(PLAIN), text("a"), pictures]);
    let found: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(found, [(What::Picture, How::Dropped, 2), (What::Picture, How::Approximated, 3)]);
    let blocks = paragraphs(&document.sections[0].blocks);
    assert_eq!(blocks.len(), 4);
    let mut placed = Vec::new();
    for paragraph in &blocks[1..] {
        let InlineKind::Picture(picture) = &paragraph.inlines[0].kind else { panic!() };
        placed.push((picture.picture.0, picture.width, picture.height));
    }
    let dots = |count: i64| tenths(9 * count);
    assert_eq!(placed, [(1, None, None), (2, dots(16), dots(4)), (0, None, None)]);
    let file = &document.pictures[0].data;
    assert_eq!(file[20..40], [&words(&[16, 2, 0, 0])[..], &[3, 1, 1, 0, 0, 1, 1, 1, 0, 0, 0, 0]].concat());
    assert_eq!(file[40..57], *b"CMAP\0\0\0\x18\xff\xff\xff\0\0\0\xff\0\0");
    assert!(file.ends_with(b"BODY\0\0\0\x04last"));
    let file = &document.pictures[2].data;
    assert_eq!(file[20..40], [&words(&[8, 2, 0, 0])[..], &[1, 1, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0]].concat());
    assert!(file.ends_with(b"CMAP\0\0\0\x06\xff\xff\xff\xff\x88\0BODY\0\0\0\x08r1m1r2m2"));
}

#[test]
fn what_is_lost_is_told() {
    let lost = |chunks: &[Vec<u8>]| {
        let (document, losses) = read(chunks);
        (
            texts(&document.sections[0].blocks),
            losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        )
    };
    let one = |what| vec![(what, How::Dropped)];
    let picture = [chunk(b"PCTS", &[3, 0]), chunk(b"PINF", &[0; 14]), chunk(b"BODY", b"dots")].concat();
    assert_eq!(lost(&[para(PLAIN), text("a"), picture]), (vec!["a".into()], one(What::Picture)));
    assert_eq!(
        lost(&[para([0, 0, 1, 8, 0, 6]), text("wide")]),
        (vec!["wide".into()], one(What::CharacterFormat))
    );
    assert_eq!(lost(&[para(PLAIN), text("a\u{1}\u{85}b")]), (vec!["ab".into()], one(What::Character)));
    assert_eq!(lost(&[para(PLAIN), text("a"), chunk(b"NEWS", b"?")]), (vec!["a".into()], one(What::Unknown)));
    // A change that goes back, and one behind the text.
    let change = chunk(b"FSCC", &[0, 2, 1, 2, 0, 6, 0, 0, 0, 1, 1, 0, 0, 6, 0, 0, 0, 9, 1, 0, 0, 6, 0, 0]);
    assert_eq!(lost(&[para(PLAIN), text("abc"), change]), (vec!["abc".into()], one(What::Damage)));
    // A file that is cut off.
    let whole = file(&[para(PLAIN), text("some text"), text("more")]);
    let (document, losses) = open(&whole[..whole.len() - 14], &Limits::default()).expect("a file");
    assert_eq!(texts(&document.sections[0].blocks), ["some tex"]);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Damage]);
}
