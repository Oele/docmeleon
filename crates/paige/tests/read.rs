//! Files made here, and the documents that come of them.

use docmeleon_core::{Color, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_paige::{File, open};
use docmeleon_text::{
    Alignment, Block, Break, Capitals, CharProps, Document, FieldKind, Inline, InlineKind, LineSpacing,
    Lines, ParaProps, Paragraph, PictureKind, Position, Strike, TabKind, TabLeader, TabStop, Underline,
};

mod made;

use made::{N, Text, end, font, format, look, numbers, object, place_of, raw, text};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document in a file of which nothing is lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    blocks
        .iter()
        .map(|block| match block {
            Block::Paragraph(paragraph) => paragraph,
            other => panic!("{other:?}"),
        })
        .collect()
}

fn inlines(inlines: &[Inline]) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::LineBreak => "↵".into(),
        InlineKind::Break(Break::Page) => "⏏".into(),
        InlineKind::Note(note) => format!("<note {}>", note.0),
        InlineKind::NoteNumber => "<number>".into(),
        InlineKind::Picture(_) => "<picture>".into(),
        InlineKind::Field(field) => match field.kind {
            FieldKind::PageNumber => "<page>".into(),
            FieldKind::PageCount => "<pages>".into(),
            _ => panic!("{field:?}"),
        },
        other => panic!("{other:?}"),
    };
    inlines.iter().map(one).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| inlines(&paragraph.inlines)).collect()
}

/// The looks of the pieces of the first paragraph.
fn chars(document: &Document) -> Vec<(String, CharProps)> {
    let piece = |inline: &Inline| (inlines(std::slice::from_ref(inline)), inline.props.clone());
    paragraphs(&document.sections[0].blocks)[0].inlines.iter().map(piece).collect()
}

fn lost(losses: &Losses) -> Vec<(What, How)> {
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

#[test]
fn which_files() {
    let file = text(b"a").bytes();
    assert!(File::parse(&file).is_ok());
    assert!(File::parse(&file[..19]).is_err());
    assert!(File::parse(b"FFFF0000FFFF0000FFFF").is_err());
    assert_eq!(File::parse(&file).unwrap().into_owned().to_bytes(), file);
}

#[test]
fn lines_and_letters() {
    let document = whole(&[text(b"caf\x8e\tb\nc\rd\r\nsoft\x1fly \x0cnew\r\r").bytes(), end()].concat());
    let expected = ["café→b↵c", "d", "soft\u{ad}ly ⏏new", ""];
    assert_eq!(texts(&document.sections[0].blocks), expected);
    assert_eq!(document.default_chars.font.as_deref(), Some("Geneva"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(document.default_tab, Some(Length::points(24)));

    let windows =
        Text { is_windows: true, dots: 96, fonts: vec![font(b"Arial", 0)], ..text(b"\x93caf\xe9\x94") };
    let document = whole(&windows.bytes());
    assert_eq!(texts(&document.sections[0].blocks), ["“café”"]);
    assert_eq!(document.default_tab, Some(Length::points(18)));

    let japanese = Text { fonts: vec![font(b"Osaka", 0x4000)], ..text(b"\x93\xfa\x96{") };
    assert_eq!(texts(&whole(&japanese.bytes()).sections[0].blocks), ["日本"]);

    let signs = Text { fonts: vec![font(b"Symbol", 23)], ..text(b"a b") };
    assert_eq!(texts(&whole(&signs.bytes()).sections[0].blocks), ["\u{f061} \u{f062}"]);
    let menus = Text { fonts: vec![font(b"Chicago", 0)], ..text(b"\x11Q") };
    assert_eq!(texts(&whole(&menus.bytes()).sections[0].blocks), ["⌘Q"]);
    // Nothing at all is one empty paragraph.
    assert_eq!(texts(&whole(&text(b"").bytes()).sections[0].blocks), [""]);
}

#[test]
fn looks_of_letters() {
    let on = |effect: usize| look(0, 12, &[(40 + effect, -1)]);
    let props = CharProps::default;
    let red = Color::Rgb(Rgb { red: 0xffff, green: 0, blue: 0 });
    let all = [
        (look(0, 12, &[]), props()),
        (look(0, 12, &[(40, 1), (24, -0x1_0000)]), CharProps { bold: Some(true), ..props() }),
        (on(1), CharProps { italic: Some(true), ..props() }),
        (on(2), CharProps { underline: Some(Underline::Single), ..props() }),
        (on(3), CharProps { outline: Some(true), ..props() }),
        (on(4), CharProps { shadow: Some(true), ..props() }),
        (on(5), CharProps { spacing: Some(Length::points(-1)), ..props() }),
        (on(6), CharProps { spacing: Some(Length::points(1)), ..props() }),
        (on(7), CharProps { underline: Some(Underline::Double), ..props() }),
        (on(8), CharProps { underline: Some(Underline::Words), ..props() }),
        (on(9), CharProps { underline: Some(Underline::Dotted), ..props() }),
        (on(10), CharProps { hidden: Some(true), ..props() }),
        (on(11), CharProps { strike: Some(Strike::Single), ..props() }),
        (
            look(0, 12, &[(52, 25)]),
            CharProps { position: Some(Position::Raised(Length::points(3))), ..props() },
        ),
        (
            look(0, 12, &[(53, 50)]),
            CharProps { position: Some(Position::Raised(Length::points(-6))), ..props() },
        ),
        (on(15), CharProps { capitals: Some(Capitals::All), ..props() }),
        (look(0, 12, &[(57, 75)]), CharProps { capitals: Some(Capitals::Small), ..props() }),
        (look(1, 12, &[]), CharProps { font: Some("Times".into()), ..props() }),
        (look(0, 9, &[]), CharProps { size: Some(Length::points(9)), ..props() }),
        (look(0, 12, &[(10, 0xffff)]), CharProps { color: Some(red), ..props() }),
        (look(0, 12, &[(15, 0), (16, 0)]), CharProps { background: Some(red), ..props() }),
    ];
    let mut file = text(&b"ab".repeat(all.len()));
    file.runs = (0..all.len()).map(|at| (2 * at, at)).collect();
    file.looks = all.iter().map(|look| look.0.clone()).collect();
    file.fonts.push(font(b"Times", 20));
    let expected = all.into_iter().map(|look| ("ab".to_owned(), look.1)).collect::<Vec<_>>();
    assert_eq!(chars(&whole(&file.bytes())), expected);
}

/// The first versions have fewer numbers.
#[test]
fn versions() {
    for (version, look, count, format) in [
        (0x1_0005, [(1, 0), (20, 14 << 16), (41, -1)], 73, 29),
        (0x1_000e, [(1, 0), (19, 14 << 16), (39, -1)], 71, 31),
        (0x1_0011, [(1, 0), (19, 14 << 16), (40, -1)], 76, 36),
        (0x1_0017, [(1, 0), (19, 14 << 16), (40, -1)], 77, 40),
        (0x1_001d, [(1, 0), (19, 14 << 16), (40, -1)], 77, 68),
        (0x2_0001, [(1, 0), (19, 14 << 16), (40, -1)], 77, 36),
        (0x3_0002, [(1, 0), (19, 14 << 16), (40, -1)], 77, 51),
        (0x4_0000, [(1, 0), (19, 14 << 16), (40, -1)], 78, 54),
    ] {
        let mut file = text(b"one\rtwo");
        file.version = version;
        file.paras = vec![(0, 0), (4, 1)];
        file.looks = vec![numbers(count, &[&look[..], &[(14, 0xffff), (15, 0xffff), (16, 0xffff)]].concat())];
        file.formats = vec![numbers(format, &[]), numbers(format, &[(0, 1)])];
        let document = whole(&file.bytes());
        let blocks = paragraphs(&document.sections[0].blocks);
        assert_eq!(document.default_chars.size, Some(Length::points(14)), "{version:x}");
        assert_eq!(blocks[0].inlines[0].props, CharProps { bold: Some(true), ..CharProps::default() });
        assert_eq!(blocks[0].props, ParaProps::default());
        assert_eq!(blocks[1].props.alignment, Some(Alignment::Center), "{version:x}");
    }
}

#[test]
fn formats_of_paragraphs() {
    let mut file = text(b"a\rb\rc\rd\re\r");
    file.dots = 96;
    file.paras = (0..5).map(|at| (2 * at, at)).collect();
    file.formats = vec![
        format(&[(0, 2)], &[]),
        format(&[(3, 48), (4, 96), (5, -48)], &[]),
        format(&[(6, 0x1_8000)], &[]),
        format(&[(0, 4)], &[[4, 192, 0], [3, 96, 46], [2, 48, 0], [1, 24, 0]]),
        // The first line cannot hang out over the edge.
        format(&[(5, -48)], &[]),
    ];
    let document = whole(&file.bytes());
    let inch = Length::points(72);
    let tab =
        |parts: i64, kind, leader| TabStop { position: Length::new(parts, Unit::per_inch(4)), kind, leader };
    let expected = [
        ParaProps { alignment: Some(Alignment::Right), ..ParaProps::default() },
        ParaProps {
            left: Some(Length::points(36)),
            right: Some(inch),
            first_line: Some(Length::points(-36)),
            ..ParaProps::default()
        },
        ParaProps { line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))), ..ParaProps::default() },
        ParaProps {
            alignment: Some(Alignment::Justify),
            tabs: Some(vec![
                tab(1, TabKind::Left, TabLeader::None),
                tab(2, TabKind::Center, TabLeader::None),
                tab(4, TabKind::Right, TabLeader::Dots),
                tab(8, TabKind::Decimal, TabLeader::None),
            ]),
            ..ParaProps::default()
        },
        ParaProps::default(),
    ];
    let blocks = paragraphs(&document.sections[0].blocks);
    assert_eq!(blocks.iter().map(|paragraph| paragraph.props.clone()).collect::<Vec<_>>(), expected);
}

/// Where something else stands there are two letters, with a look that says what.
#[test]
fn pictures() {
    let picture = [0, 0, 0, 0, 0, 0, 0, 36, 0, 72, 0x11, 1, 0xff];
    let mut file = text(b"see [] there");
    file.runs = vec![(0, 0), (4, 1), (6, 0)];
    file.looks.push(place_of(77));
    file.more = vec![object(77, 20, [72, 36], b"", &picture)];
    let document = whole(&file.bytes());
    assert_eq!(texts(&document.sections[0].blocks), ["see <picture> there"]);
    assert_eq!((document.pictures[0].kind, &*document.pictures[0].data), (PictureKind::Pict, &picture[..]));
    let InlineKind::Picture(placed) = &chars_kinds(&document)[1] else { panic!() };
    assert_eq!((placed.width, placed.height), (Some(Length::points(72)), Some(Length::points(36))));

    file.more = vec![object(77, 14, [72, 36], b"", &picture)];
    assert_eq!(lost(&read(&file.bytes()).1), [(What::Picture, How::Dropped)]);
    file.more = vec![object(77, 0x19_0013, [72, 0], b"", b"http")];
    assert_eq!(lost(&read(&file.bytes()).1), [(What::Object, How::Dropped)]);
}

fn chars_kinds(document: &Document) -> Vec<InlineKind> {
    paragraphs(&document.sections[0].blocks)[0].inlines.iter().map(|inline| inline.kind.clone()).collect()
}

/// Mariner Write has more texts in a file.
#[test]
fn notes_and_feet() {
    let with = |letters: &[u8], at: usize, kind: i64, shown: &[u8]| {
        let mut file = text(letters);
        file.version = 0x1_0012;
        file.runs = vec![(0, 0), (at, 1), (at + 2, 0)];
        file.looks.push(place_of(5));
        file.more = vec![object(5, kind, [7, 0], shown, &[])];
        file.bytes()
    };
    let body = with(b"text[] more", 4, 0x9_001e, b"3");
    let foot = with(b"page []", 5, 0x1_0019, b"2/4");
    let first = text(b"only the first").bytes();
    let note = with(b"[] says", 0, 0x1_001f, b"3");
    let (document, losses) = read(&[&body[..], &foot, &first, &note, &end()].concat());
    assert_eq!(lost(&losses), [(What::Header, How::Approximated)]);
    let section = &document.sections[0];
    assert_eq!(texts(&section.blocks), ["text<note 0> more"]);
    assert_eq!(texts(&document.notes[0].blocks), ["<number> says"]);
    assert_eq!(texts(section.footers.other.as_ref().unwrap()), ["page <page>/<pages>"]);
    assert_eq!(texts(section.footers.first.as_ref().unwrap()), ["only the first"]);
    assert!(section.first_page_differs);

    // One alone is on every page.
    let section = read(&[body, first].concat()).0.sections.remove(0);
    assert_eq!(texts(section.footers.other.as_ref().unwrap()), ["only the first"]);
    assert!(!section.first_page_differs && section.footers.first.is_none());
}

#[test]
fn paper() {
    let mut print = vec![0; 120];
    for (at, number) in [(0, 3i16), (4, 72), (6, 72), (16, -31), (18, -18), (20, 811), (22, 577)] {
        print[at..at + 2].copy_from_slice(&number.to_be_bytes());
    }
    let mut file = text(b"a");
    file.more = vec![raw(30, 0, &print)];
    let page = &whole(&file.bytes()).sections[0].page;
    assert_eq!((page.width, page.height), (Length::points(595), Length::points(842)));
}

#[test]
fn what_is_told() {
    let losses = |file: Text| lost(&read(&file.bytes()).1);
    let looks = |some: &[(usize, i64)]| Text { looks: vec![look(0, 12, some)], ..text(b"a") };
    assert_eq!(losses(looks(&[(58, -1)])), [(What::CharacterFormat, How::Dropped)]);
    assert_eq!(losses(looks(&[(56, -1)])), [(What::CharacterFormat, How::Dropped)]);
    assert_eq!(losses(looks(&[(24, 0x1_0000)])), [(What::CharacterFormat, How::Dropped)]);
    assert_eq!(losses(looks(&[(47, -1), (48, -1)])), [(What::CharacterFormat, How::Approximated)]);
    let more = Text { formats: vec![format(&[(7, 3)], &[])], ..text(b"a") };
    assert_eq!(losses(more), [(What::ParagraphFormat, How::Dropped)]);
    assert_eq!(losses(text(b"a\x01")), [(What::Character, How::Dropped)]);
    let (document, table) = read(&text(b"a\x07b\x07\x06c").bytes());
    assert_eq!(texts(&document.sections[0].blocks), ["a→b", "c"]);
    assert_eq!(lost(&table), [(What::Table, How::Approximated)]);
}

#[test]
fn damage() {
    // Formats that are not as they should be do no harm to the text.
    let mut file = text(b"a\rb");
    file.formats = vec![numbers(29, &[(0, 1)]), vec![N(-1)]];
    let (document, losses) = read(&file.bytes());
    assert_eq!(texts(&document.sections[0].blocks), ["a", "b"]);
    assert_eq!(lost(&losses), [(What::Damage, How::Dropped)]);
    // A file that is cut off in its text.
    let file = text(b"some words that are long enough").bytes();
    let at = file.windows(8).position(|part| part == b"long eno").unwrap();
    let (document, losses) = read(&file[..at + 4]);
    assert_eq!(texts(&document.sections[0].blocks), ["some words that are long"]);
    assert!(lost(&losses).contains(&(What::Damage, How::Dropped)));
    assert_eq!(texts(&read(&file[..26]).0.sections[0].blocks), [""]);
}
