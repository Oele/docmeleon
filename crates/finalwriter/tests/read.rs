//! What a document has of a file, from files made here chunk by chunk.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_finalwriter::{File, is_final_writer, open};
use docmeleon_text::{
    Alignment, Block, Document, FieldKind, Inline, InlineKind, LineSpacing, Lines, Paragraph, PictureId,
    PictureKind, Position, TabKind, Underline,
};

fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = [&name[..], &(data.len() as u32).to_be_bytes(), data].concat();
    out.resize(out.len().next_multiple_of(2), 0);
    out
}

fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

fn form(chunks: &[Vec<u8>]) -> Vec<u8> {
    chunk(b"FORM", &[&b"SWRT"[..], &chunks.concat()].concat())
}

/// Bytes with something at some places.
fn filled(len: usize, parts: &[(usize, &[u8])]) -> Vec<u8> {
    let mut out = vec![0; len];
    for (at, part) in parts {
        out[*at..at + part.len()].copy_from_slice(part);
    }
    out
}

fn font(number: u8, name: &str) -> Vec<u8> {
    chunk(b"FDTA", &filled(144, &[(0, name.as_bytes()), (46, &[0, number])]))
}

const LEFT: u16 = 0x8201;

/// A paragraph begins: where its lines are from the left and from the right, where the first one is, its bits and its style.
fn rule(places: [u16; 3], bits: u16, style: u16) -> Vec<u8> {
    let [left, right, first] = places;
    chunk(b"RULE", &words(&[left, right, first, 180, bits, style, 0, 0, 0, 22, 0, 0]))
}

/// Letters: their font, size, colour with style, what they are, how much higher they are, how wide, and what they say.
fn run(look: [u16; 6], says: &str) -> Vec<u8> {
    let letters: Vec<u8> = says.chars().map(|letter| letter as u8).collect();
    let [font, size, style, kind, raised, width] = look;
    let attr = words(&[0, letters.len() as u16, font, size, style, kind, 0, 0, raised, width, 14]);
    [chunk(b"ATTR", &attr), chunk(b"CHRS", &letters)].concat()
}

const PLAIN: [u16; 6] = [0, 12, 0, 0, 0, 100];

/// A paragraph with nothing special.
fn text(says: &str) -> Vec<u8> {
    [rule([0; 3], LEFT, 0), run(PLAIN, says)].concat()
}

fn body() -> Vec<u8> {
    chunk(b"TBDY", &[0, 0])
}

/// What every file has at its start.
fn start() -> Vec<u8> {
    [font(0, "SoftSans"), font(3, "SoftSerif_Bold"), font(200, "CENTURY-BOOK.PFB")].concat()
}

fn read(chunks: &[Vec<u8>]) -> (Document, Losses) {
    open(&form(&[vec![start()], chunks.to_vec()].concat()), &Limits::default()).expect("a file")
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

/// The text of inlines: `»` is a tab, and what fields showed is between `#` or `@`.
fn said(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::Field(field) => match field.kind {
            FieldKind::PageNumber => format!("#{}#", said(&field.result)),
            FieldKind::Date => format!("@{}@", said(&field.result)),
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
fn tenths(count: i64) -> Length {
    Length::points(count).scaled(1, 10)
}

#[test]
fn only_its_own_files() {
    let data = form(&[body(), text("text")]);
    assert!(is_final_writer(&data));
    assert_eq!(File::parse(&data).expect("a file").to_bytes(), data);
    for other in [&b""[..], b"FORM", b"FORM\0\0\0\x04SWR", b"LIST\0\0\0\x04SWRT", b"FORM\0\0\0\x04WORD"] {
        assert!(!is_final_writer(other), "{other:?}");
        assert_eq!(File::parse(other), Err(Error::NotThisFormat));
    }
}

#[test]
fn paragraphs_and_looks() {
    let runs = [
        run(PLAIN, "one"),
        run([0, 12, 0, 1, 0, 100], "\t"),
        run([3, 24, 0x0221, 0, 0, 100], "two"),
        run([200, 12, 0x12, 0x200, 0, 100], "x"),
        run([0, 12, 0, 0, 0xfe00, 100], "low"),
    ];
    let colors: Vec<u8> = [[0, 0, 0], [255, 255, 255], [255, 0, 0]]
        .iter()
        .flat_map(|color: &[u8; 3]| [&[0], &color[..], b"Name\0", &[0; 11]].concat())
        .collect();
    let document = whole(&[
        chunk(b"SWCL", &colors),
        body(),
        [vec![rule([0; 3], LEFT, 0)], runs.to_vec()].concat().concat(),
        text(""),
        text("caf\u{e9} is what most letters look like"),
    ]);
    assert_eq!(
        texts(&document.sections[0].blocks),
        ["one»twoxlow", "", "café is what most letters look like"]
    );
    assert_eq!(document.default_chars.font.as_deref(), Some("SoftSans"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    let all = paragraphs(&document.sections[0].blocks);
    assert!(all[0].props.is_empty() && all[0].inlines[0].props.is_empty() && all[2].mark.is_empty());
    let two = &all[0].inlines[2].props;
    assert_eq!((two.font.as_deref(), two.size), (Some("SoftSerif"), Some(Length::points(24))));
    assert_eq!((two.bold, two.italic, two.underline), (Some(true), Some(true), Some(Underline::Single)));
    assert_eq!(two.color, Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))));
    let x = &all[0].inlines[3].props;
    assert_eq!((x.font.as_deref(), x.position), (Some("CENTURY-BOOK"), Some(Position::Super)));
    assert_eq!((x.bold, x.underline), (Some(true), Some(Underline::Double)));
    assert_eq!(all[0].inlines[4].props.position, Some(Position::Raised(Length::points(-2))));
    // The fonts that come with the program are like those that everybody has.
    let like: Vec<_> = document.fonts.iter().map(|font| (&*font.name, font.other.as_deref())).collect();
    assert_eq!(like, [("SoftSans", Some("Arial")), ("SoftSerif", Some("Times New Roman"))]);
}

#[test]
fn how_paragraphs_stand() {
    let stop = |kind: u16, place: u16| chunk(b"TABS", &words(&[kind, 1, 0, place]));
    let lines = chunk(b"RULE", &words(&[0, 0, 0, 1180, LEFT, 0, 0, 0, 0, 22, 0, 0]));
    let fixed = |line: u16| {
        let attr = words(&[0, 5, 0, 12, 0, 0, 0, 0, 0, 100, line]);
        [rule([0; 3], 0x41, 0), chunk(b"ATTR", &attr), chunk(b"CHRS", b"fixed")].concat()
    };
    let document = whole(&[
        body(),
        rule([720, 360, 0], 0x8208, 0),
        [stop(1, 720), stop(8, 4000), stop(2, 3000), stop(4, 2000)].concat(),
        run(PLAIN, "hanging"),
        rule([360, 0, 360], 0x2224, 0),
        run(PLAIN, "centred"),
        [lines, run(PLAIN, "twice as high")].concat(),
        rule([0; 3], 0x202, 0),
        run(PLAIN, "right"),
        fixed(255),
    ]);
    let all = paragraphs(&document.sections[0].blocks);
    let props = |at: usize| &all[at].props;
    assert_eq!((props(0).left, props(0).right), (Some(tenths(720)), Some(tenths(360))));
    assert_eq!((props(0).first_line, props(0).alignment), (Some(tenths(-720)), Some(Alignment::Justify)));
    let stops: Vec<_> = props(0).tabs.iter().flatten().map(|stop| (stop.position, stop.kind)).collect();
    let expected = [
        (tenths(720), TabKind::Left),
        (tenths(2000), TabKind::Center),
        (tenths(3000), TabKind::Right),
        (tenths(4000), TabKind::Decimal),
    ];
    assert_eq!(stops, expected);
    assert_eq!((props(1).first_line, props(1).alignment), (None, Some(Alignment::Center)));
    assert_eq!((props(1).page_break_before, props(1).keep_with_next), (Some(true), Some(true)));
    assert_eq!(props(2).line_spacing, Some(LineSpacing::Multiple(Lines::new(2180, 1180))));
    assert_eq!((props(3).alignment, props(3).line_spacing), (Some(Alignment::Right), None));
    assert_eq!(props(4).line_spacing, Some(LineSpacing::Exactly(Length::points(255))));
}

/// A style with its number, a font of a size, and paragraphs that are so far from the left.
fn style(number: u8, name: &str, size: u8, left: u16) -> Vec<u8> {
    let parts: [(usize, &[u8]); 6] = [
        (0, b"SoftSerif_Bold"),
        (144, &[0, size]),
        (166, &left.to_be_bytes()),
        (170, &left.to_be_bytes()),
        (246, name.as_bytes()),
        (266, &[number]),
    ];
    chunk(b"PASD", &filled(278, &parts))
}

#[test]
fn styles() {
    let document = whole(&[
        [chunk(b"PASH", &[0, 2]), style(2, "Section Name", 20, 0), style(7, "Indented Body", 14, 1080)]
            .concat(),
        body(),
        [rule([0; 3], LEFT, 2), run([3, 20, 0, 0, 0, 100], "a heading")].concat(),
        [rule([0, 0, 1080], LEFT, 7), run([0, 14, 0, 0, 0, 100], "less indented")].concat(),
        [rule([0; 3], LEFT, 5), run(PLAIN, "without a style that there is, and long")].concat(),
    ]);
    let names: Vec<_> = document.styles.iter().map(|style| style.name.as_str()).collect();
    assert_eq!(names, ["Section Name", "Indented Body"]);
    let first = &document.styles[0];
    assert_eq!((first.chars.font.as_deref(), first.chars.bold), (Some("SoftSerif"), Some(true)));
    assert_eq!((first.chars.size, first.paras.left), (Some(Length::points(20)), None));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all[0].style.map(|id| id.0), Some(0));
    assert!(all[0].props.is_empty() && all[0].inlines[0].props.is_empty());
    // What is otherwise than in the style is said.
    let second = all[1];
    assert_eq!(second.props.left, Some(Length::ZERO));
    assert_eq!(second.props.first_line, Some(tenths(1080)));
    let look = &second.inlines[0].props;
    assert_eq!((look.font.as_deref(), look.bold, look.size), (Some("SoftSans"), Some(false), None));
    assert_eq!(all[2].style, None);
}

/// What a part of the document has: four margins, the room for headers and footers, columns, the room between them, the first page.
fn zone(zone: [u16; 9]) -> Vec<u8> {
    chunk(b"SHD1", &[&[5, 0][..], &[0; 14], &words(&zone), &[0; 46]].concat())
}

#[test]
fn parts_of_a_document() {
    let paper = chunk(b"PAG3", &words(&[2, 5953, 8419, 180, 468, 90, 270, 4, 0, 0]));
    let document = whole(&[
        paper,
        zone([720, 720, 720, 720, 0, 0, 1, 135, 1]),
        [body(), text("the contents")].concat(),
        zone([100, 200, 300, 400, 50, 60, 2, 180, 60]),
        [body(), text("the text")].concat(),
    ]);
    let [first, second] = &document.sections[..] else { panic!("two sections") };
    assert_eq!(
        (texts(&first.blocks), texts(&second.blocks)),
        (vec!["the contents".into()], vec!["the text".into()])
    );
    assert_eq!((first.first_page, second.first_page), (None, Some(60)));
    assert_eq!((first.columns.count, second.columns.count, second.columns.gap), (1, 2, tenths(180)));
    let page = second.page;
    assert_eq!((page.width, page.height), (tenths(5953), tenths(8419)));
    assert_eq!((page.margins.top, page.margins.bottom), (tenths(150), tenths(260)));
    assert_eq!((page.margins.left, page.margins.right), (tenths(300), tenths(400)));
    assert_eq!((page.header, page.footer), (tenths(100), tenths(200)));
    // Final Copy has one part, and says all in one chunk.
    let page = [0, 6120, 7920, 450, 450, 180, 180, 720, 700, 680, 660, 0, 40, 256, 3, 90, 2];
    let document = whole(&[chunk(b"PAGE", &words(&page)), body(), text("text")]);
    let [section] = &document.sections[..] else { panic!("one section") };
    assert_eq!((section.columns.count, section.columns.gap), (3, tenths(90)));
    assert_eq!(section.first_page, Some(2));
    let margins = section.page.margins;
    assert_eq!((margins.top, margins.bottom), (tenths(720), tenths(740)));
    assert_eq!((margins.left, margins.right), (tenths(680), tenths(660)));
}

#[test]
fn master_pages() {
    let right = || chunk(b"RMST", &[0, 1]);
    let left = || chunk(b"LMST", &[0, 2]);
    let number = |says: &str| [rule([0; 3], LEFT, 0), run([0, 12, 0, 4, 0, 100], says)].concat();
    let empty = |count: usize| text("").repeat(count);
    let said = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(texts);
    let some = |texts: &[&str]| Some(texts.iter().map(|text| text.to_string()).collect::<Vec<_>>());
    // A page of text, with much room in its middle. The left one has nothing, and so pages are alike.
    let master = [right(), text("a title"), empty(9), number("Page 26"), empty(1), left(), empty(1)];
    let document = whole(&[vec![body(), text("text")], master.to_vec()].concat());
    let section = &document.sections[0];
    assert!(!document.even_pages_differ);
    assert_eq!(said(&section.headers.other), some(&["a title"]));
    assert_eq!(said(&section.footers.other), some(&["Page #26#", ""]));
    assert_eq!((&section.headers.even, &section.footers.even), (&None, &None));
    // The program fills the middle itself.
    let fill =
        [rule([0; 3], 0x41, 0), chunk(b"ATTR", &words(&[0, 0, 0, 12, 0, 0, 0, 0, 0, 100, 255]))].concat();
    let fill = [fill, chunk(b"CHRS", b"")].concat();
    let master = [right(), text("a"), text(""), text("b"), fill, text("c"), text(""), text("d")];
    let document = whole(&[vec![body(), text("text")], master.to_vec()].concat());
    assert_eq!(said(&document.sections[0].headers.other), some(&["a", "", "b"]));
    assert_eq!(said(&document.sections[0].footers.other), some(&["c", "", "d"]));
    // Both, and the second part of the document has only one.
    let master = [right(), number("#"), empty(1), text("more"), left(), empty(2), text("left")];
    let part = zone([720, 720, 720, 720, 0, 0, 1, 135, 1]);
    let again = [part, body(), text("more text"), right(), text("same")];
    let document = whole(&[vec![body(), text("text")], master.to_vec(), again.to_vec()].concat());
    let [first, second] = &document.sections[..] else { panic!("two sections") };
    assert!(document.even_pages_differ);
    assert_eq!((said(&first.headers.other), said(&first.footers.other)), (some(&["##", "", "more"]), None));
    assert_eq!((said(&first.headers.even), said(&first.footers.even)), (None, some(&["left"])));
    assert_eq!((said(&second.headers.other), said(&second.headers.even)), (some(&["same"]), some(&["same"])));
}

#[test]
fn dates() {
    let date = run([0, 12, 0, 2, 0, 100], "June\u{a0}2,\u{a0}1997");
    let document = whole(&[body(), [rule([0; 3], LEFT, 0), run(PLAIN, "on "), date].concat()]);
    assert_eq!(texts(&document.sections[0].blocks), ["on @June\u{a0}2,\u{a0}1997@"]);
}

/// Some files have a wrong length at their letters. The right one is in the chunk before that.
#[test]
fn lengths_that_are_wrong() {
    let mut first = text("odd");
    let at = first.len() - 4 - 2;
    first[at] = 0x75;
    let mut last = text("");
    let at = last.len() - 2;
    last[at] = 0x75;
    let document = whole(&[body(), first, text("next"), last]);
    assert_eq!(texts(&document.sections[0].blocks), ["odd", "next", ""]);
}

fn object(kind: u8, place: [i32; 4]) -> Vec<u8> {
    let place: Vec<u8> = place.iter().flat_map(|place| place.to_be_bytes()).collect();
    chunk(b"GINF", &filled(422, &[(4, &[0, 0, 0, kind]), (300, &place)]))
}

#[test]
fn what_is_lost_is_told() {
    let lost = |chunks: &[Vec<u8>]| {
        let (document, losses) = read(&[vec![body()], chunks.to_vec()].concat());
        let losses: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
        (texts(&document.sections[0].blocks), losses)
    };
    let one = |what, how| vec![(what, how, 1)];
    let with = |look: [u16; 6]| [text("a"), rule([0; 3], LEFT, 0), run(look, "b")].concat();
    let ab = || vec!["a".to_string(), "b".to_string()];
    let expected = (ab(), one(What::CharacterFormat, How::Dropped));
    assert_eq!(lost(&[with([0, 12, 0, 0, 0, 61])]), expected);
    assert_eq!(lost(&[with([0, 12, 0x40, 0, 0, 100])]), expected);
    // A colour that the file does not have.
    assert_eq!(lost(&[with([0, 12, 0x500, 0, 0, 100])]), expected);
    let lines = [text("a"), rule([0; 3], 0x81, 0), run(PLAIN, "b")];
    assert_eq!(lost(&lines), (ab(), one(What::ParagraphFormat, How::Approximated)));
    assert_eq!(lost(&[text("a"), text("\u{90}b")]), (ab(), one(What::Character, How::Dropped)));
    assert_eq!(lost(&[text("a"), text("b"), chunk(b"NEWS", b"?")]), (ab(), one(What::Unknown, How::Dropped)));
    let letters = |says: &str| {
        let len = (says.len() as u16).to_be_bytes();
        let parts: [(usize, &[u8]); 4] =
            [(4, b"SoftSerif_Bold"), (157, &[0x20]), (176, &len), (178, says.as_bytes())];
        chunk(b"TXOB", &filled(178 + says.len(), &parts))
    };
    let objects = [
        object(9, [0, 0, 1, 1]),
        [object(5, [1720, 9000, 300, 240]), letters("second")].concat(),
        [object(5, [100, 80, 300, 180]), letters("first")].concat(),
        object(0x80, [0, 0, 100, 100]),
        [object(2, [0, 0, 100, 100]), object(1, [0, 0, 100, 0])].concat(),
    ];
    let (document, losses) = read(&[objects.to_vec(), vec![body(), text("a")]].concat());
    let found: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    let expected = [
        (What::Picture, How::Dropped, 1),
        (What::Object, How::Dropped, 2),
        (What::Object, How::Approximated, 2),
    ];
    assert_eq!(found, expected);
    // Letters that were drawn are behind the text, from the top to the bottom.
    let section = &document.sections[0];
    assert_eq!(texts(&section.blocks), ["a", "first", "second"]);
    let second = paragraphs(&section.blocks)[2];
    assert_eq!(second.props.left, Some(tenths(1000)));
    let look = &second.inlines[0].props;
    assert_eq!((look.size, look.bold, look.italic), (Some(Length::points(24)), Some(true), Some(true)));
}

#[test]
fn pictures_stand_behind_the_text() {
    let picture = |says: &[u8]| chunk(b"FORM", &[b"ILBMBODY\0\0\0\x02", says].concat());
    let chunks = [
        body(),
        [object(0x80, [1720, 9000, 300, 240]), picture(b"no")].concat(),
        // One that has none, and one that nothing said.
        object(0x80, [0, 0, 100, 100]),
        [object(0x80, [100, 80, 0, 180]), picture(b"yo"), picture(b"??")].concat(),
        text("a"),
    ];
    let (document, losses) = read(&chunks);
    let found: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(found, [(What::Picture, How::Dropped, 1), (What::Picture, How::Approximated, 2)]);
    let blocks = paragraphs(&document.sections[0].blocks);
    assert_eq!(blocks.len(), 3);
    let placed = blocks[1..].iter().map(|paragraph| match &paragraph.inlines[0].kind {
        InlineKind::Picture(placed) => (placed.picture, placed.width, placed.height, paragraph.props.left),
        other => panic!("{other:?}"),
    });
    let expected = [
        (PictureId(1), None, Some(tenths(180)), None),
        (PictureId(0), Some(tenths(300)), Some(tenths(240)), Some(tenths(1000))),
    ];
    assert_eq!(placed.collect::<Vec<_>>(), expected);
    assert_eq!(document.pictures[0].kind, PictureKind::Ilbm);
    assert_eq!(*document.pictures[0].data, *picture(b"no"));
}

#[test]
fn a_file_that_is_cut_off() {
    let whole = form(&[body(), text("some text"), text("more")]);
    let (document, losses) = open(&whole[..whole.len() - 70], &Limits::default()).expect("a file");
    assert_eq!(texts(&document.sections[0].blocks).len(), 1);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Damage]);
}
