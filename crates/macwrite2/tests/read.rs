//! Files made by hand, and what is read from them.

mod made;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_macwrite2::{File, Room, is_macwrite2, open};
use docmeleon_text::*;
use made::{Frame, MAIN, Made, look, plain, points, ruler, story};

fn read(made: &Made) -> (Document, Losses) {
    open(&made.bytes(), &Limits::default()).unwrap()
}

/// What is read without any loss.
fn whole(made: &Made) -> Document {
    let (document, losses) = read(made);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    fn paragraph(block: &Block) -> &Paragraph {
        match block {
            Block::Paragraph(paragraph) => paragraph,
            Block::Table(_) => panic!("a table"),
        }
    }
    blocks.iter().map(paragraph).collect()
}

fn main(document: &Document) -> Vec<&Paragraph> {
    paragraphs(&document.sections[0].blocks)
}

/// The text of a paragraph, with signs for what is no text.
fn text(paragraph: &Paragraph) -> String {
    let inline = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::LineBreak => "↵".into(),
        InlineKind::Break(kind) => format!("<{kind:?}>"),
        InlineKind::Note(note) => format!("<note {}>", note.0),
        InlineKind::NoteNumber => "<number>".into(),
        InlineKind::Picture(picture) => format!("<picture {}>", picture.picture.0),
        InlineKind::Field(field) => format!("<{:?}>", field.kind),
        other => panic!("{other:?}"),
    };
    paragraph.inlines.iter().map(inline).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).into_iter().map(text).collect()
}

/// The look of the piece that has this text.
fn props<'d>(document: &'d Document, piece: &str) -> &'d CharProps {
    let inlines = main(document).into_iter().flat_map(|paragraph| &paragraph.inlines);
    let mut found = inlines.filter(|inline| matches!(&inline.kind, InlineKind::Text(text) if text == piece));
    &found.next().unwrap_or_else(|| panic!("no {piece:?}")).props
}

#[test]
fn a_file_is_known_by_its_start() {
    let data = Made::new(story(b"A text")).bytes();
    assert!(is_macwrite2(&data));
    assert_eq!(File::parse(&data).unwrap().to_bytes(), data);
    // Data of games starts in the same way.
    for data in [&data[..600], &[], &[0, 0x2e, 0, 0x2e], &[&[0, 0x2e, 0, 0x2e][..], &[0x2e; 2000]].concat()] {
        assert!(!is_macwrite2(data));
        assert_eq!(File::parse(data), Err(Error::NotThisFormat));
    }
}

#[test]
fn text_in_blocks() {
    let long: Vec<u8> = (0..70_u8).flat_map(|n| [&[b'a' + n % 26; 50][..], b" \x8e\r"].concat()).collect();
    for in_rows in [false, true] {
        let made = Made { in_rows, ..Made::new(story(&long)) };
        let document = whole(&made);
        let lines = texts(&document.sections[0].blocks);
        assert_eq!(lines.len(), 71);
        assert_eq!(lines[27], format!("{} é", "b".repeat(50)));
        assert_eq!(lines[70], "");
    }
}

#[test]
fn looks_of_characters() {
    let styles = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x0100, 0x0200, 0x0400, 0x0800, 0x1000, 0x2000];
    let mut main = story(b"plain text 0123456789abcXY");
    main.looks = vec![(0, 11)];
    main.looks.extend((1..=15).map(|number| (number, 1)));
    let mut made = Made::new(main);
    made.looks.extend(styles.map(|style| look(20, 12, style, 1)));
    made.looks.extend([look(21, 9, 0, 2), look(20, 12, 0, 0)]);
    let document = whole(&made);
    assert_eq!(document.default_chars.font.as_deref(), Some("Times"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    let is = |piece: &str, change: &dyn Fn(&mut CharProps)| {
        let mut wanted = CharProps::default();
        change(&mut wanted);
        assert_eq!(props(&document, piece), &wanted, "{piece}");
    };
    is("plain text ", &|_| {});
    is("0", &|p| p.bold = Some(true));
    is("1", &|p| p.italic = Some(true));
    is("2", &|p| p.underline = Some(Underline::Single));
    is("3", &|p| p.outline = Some(true));
    is("4", &|p| p.shadow = Some(true));
    is("5", &|p| p.position = Some(Position::Raised(Length::points(4))));
    is("6", &|p| p.position = Some(Position::Raised(Length::points(-4))));
    is("7", &|p| p.position = Some(Position::Super));
    is("8", &|p| p.strike = Some(Strike::Single));
    is("9", &|p| p.capitals = Some(Capitals::All));
    is("a", &|p| p.capitals = Some(Capitals::Small));
    is("b", &|p| p.underline = Some(Underline::Words));
    is("c", &|p| p.underline = Some(Underline::Double));
    is("X", &|p| {
        p.font = Some("Helvetica".into());
        p.size = Some(Length::points(9));
        p.color = Some(Color::Rgb(Rgb::from_bytes([0xdd, 0x08, 0x06])));
    });
    is("Y", &|p| p.color = Some(Color::Rgb(Rgb::from_bytes([0xff; 3]))));
}

#[test]
fn what_a_look_loses() {
    let mut main = story(b"abcdef");
    main.looks = vec![(0, 2), (1, 1), (2, 1), (3, 1), (4, 1)];
    let mut made = Made::new(main);
    // The last one has the size of the system's font.
    made.looks.extend([
        look(9999, 12, 0, 1),
        look(20, 12, 0x4000, 1),
        look(20, 12, 0, 77),
        look(20, 0, 0, 1),
    ]);
    let (document, losses) = read(&made);
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(lost, [(What::CharacterFormat, How::Dropped, 2), (What::Font, How::Replaced, 1)]);
    assert_eq!(props(&document, "c").font.as_deref(), Some("Geneva"));
    assert_eq!(props(&document, "ab"), &CharProps::default());
    assert_eq!(props(&document, "def"), &CharProps::default());
}

#[test]
fn characters() {
    let mut main = story(b"a b-c\x1f\x07\tab\x11x\x01");
    main.looks = vec![(0, 1), (1, 1), (0, 1), (1, 1), (0, 4), (2, 2), (3, 1), (0, 2)];
    let mut made = Made::new(main);
    made.fonts.push((23, "Symbol"));
    made.fonts.push((0, "Chicago"));
    made.looks.extend([look(20, 12, 0x80, 1), look(23, 12, 0, 1), look(0, 12, 0, 1)]);
    let (document, losses) = read(&made);
    let mut text = text(main_paragraph(&document));
    assert_eq!(text.pop(), Some('x'));
    let command = text.pop().unwrap();
    assert_eq!(text, "a\u{a0}b\u{2011}c\u{ad}↵→\u{f061}\u{f062}");
    assert!(!command.is_ascii() && !command.is_control());
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(lost, [(What::Character, How::Dropped, 1)]);
}

fn main_paragraph(document: &Document) -> &Paragraph {
    let paragraphs = main(document);
    assert_eq!(paragraphs.len(), 1);
    paragraphs[0]
}

#[test]
fn looks_of_paragraphs() {
    let tabs = [
        &[0, 0x20][..],
        &points(100.0),
        &[0, 0, 3, b'.'],
        &points(50.0),
        b"..",
        &[2, b'-'],
        &points(200.0),
        &[0, 0, 1, b'_'],
        &points(150.5),
        &[0, 0, 0, 0],
        &[0xff; 4],
        &[9; 6],
    ]
    .concat();
    let mut main = story(b"a\rb\rc\rd\re");
    main.rulers = (0..5).map(|number| (number, if number < 4 { 2 } else { 1 })).collect();
    let mut made = Made::new(main);
    made.rulers.extend([
        ruler(&[
            (2, &[0, 1, 1, 1]),
            (6, &points(36.0)),
            (10, &points(-18.5)),
            (14, &points(9.0)),
            (42, &tabs),
        ]),
        ruler(&[(2, &[0, 2]), (18, &points(14.0)), (22, &points(6.0)), (26, &points(3.0)), (30, &[0; 4])]),
        ruler(&[(2, &[0, 3]), (18, &points(0.5))]),
        ruler(&[(22, &points(1.0)), (34, &[0xff; 4])]),
    ]);
    let (document, losses) = read(&made);
    let paragraphs = main_props(&document);
    assert_eq!(paragraphs[0], ParaProps::default());
    let stop = |position, kind, leader| TabStop { position, kind, leader };
    assert_eq!(
        paragraphs[1],
        ParaProps {
            alignment: Some(Alignment::Center),
            left: Some(Length::points(36)),
            first_line: Some(-Length::new(37, Unit::HALF_POINT)),
            right: Some(Length::points(9)),
            keep_together: Some(true),
            keep_with_next: Some(true),
            tabs: Some(vec![
                stop(Length::points(50), TabKind::Decimal, TabLeader::Dots),
                stop(Length::points(100), TabKind::Left, TabLeader::None),
                stop(Length::new(301, Unit::HALF_POINT), TabKind::Center, TabLeader::Line),
                stop(Length::points(200), TabKind::Right, TabLeader::Hyphens),
            ]),
            ..ParaProps::default()
        }
    );
    assert_eq!(
        paragraphs[2],
        ParaProps {
            alignment: Some(Alignment::Right),
            line_spacing: Some(LineSpacing::Exactly(Length::points(14))),
            above: Some(Length::points(6)),
            below: Some(Length::points(3)),
            ..ParaProps::default()
        }
    );
    assert_eq!(
        paragraphs[3],
        ParaProps {
            alignment: Some(Alignment::Justify),
            line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))),
            ..ParaProps::default()
        }
    );
    // A line of 12 points is some 14.4 points high.
    assert_eq!(paragraphs[4].above, Some(Length::new(144, Unit::per_inch(720))));
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(lost, [(What::ParagraphFormat, How::Approximated, 1)]);
}

fn main_props(document: &Document) -> Vec<ParaProps> {
    main(document).into_iter().map(|paragraph| paragraph.props.clone()).collect()
}

#[test]
fn breaks() {
    let mut made = Made::new(story(b"a\x0cb\r\x0cc\x0bd\x0c\x0ce"));
    let document = whole(&made);
    let breaks = |document: &Document| -> Vec<(String, bool)> {
        let main = main(document).into_iter();
        main.map(|p| (text(p), p.props.page_break_before == Some(true))).collect()
    };
    let is = |text: &str, starts_page: bool| (text.to_string(), starts_page);
    // A line with only a break is no paragraph, but a page without text has one.
    let wanted = [is("a", false), is("b", true), is("c", true), is("d", true), is("", true), is("e", true)];
    assert_eq!(breaks(&document), wanted);
    made.columns = 2;
    let document = whole(&made);
    assert_eq!(breaks(&document)[3], is("<Column>d", false));
    let columns = &document.sections[0].columns;
    assert_eq!((columns.count, columns.gap), (2, Length::points(12)));
}

/// Three pages with a header and a footer.
fn with_bands() -> Made {
    let mut made = Made::new(story(b"a\x0cb\x0cc"));
    made.stories.extend([story(b"Head"), story(b"Page \x02, \x15 \x17 \x1a")]);
    made.pages[0] = vec![
        Frame([92, 72, 700, 540], None),
        Frame([72, 72, 92, 540], Some(1)),
        Frame([700, 72, 720, 540], Some(2)),
    ];
    made
}

#[test]
fn pages() {
    let mut made = with_bands();
    let document = whole(&made);
    let section = &document.sections[0];
    let half = |halves: i64| Length::new(halves, Unit::HALF_POINT);
    assert_eq!((section.page.width, section.page.height), (Length::points(612), Length::points(792)));
    let margins = Sides { top: half(184), right: half(144), bottom: half(184), left: half(144) };
    assert_eq!(section.page.margins, margins);
    assert_eq!((section.page.header, section.page.footer), (half(144), half(144)));
    assert_eq!(texts(section.headers.other.as_ref().unwrap()), ["Head"]);
    let footer = ["Page <PageNumber>, <Date> <Date> <Time>"];
    assert_eq!(texts(section.footers.other.as_ref().unwrap()), footer);
    assert_eq!((section.headers.even.as_ref(), document.even_pages_differ), (None, false));
    assert_eq!((section.first_page, section.first_page_differs), (None, false));

    made.flags |= 0x0400;
    made.first_page = 7;
    let document = whole(&made);
    let section = &document.sections[0];
    assert_eq!((section.first_page, section.first_page_differs), (Some(7), true));
    assert_eq!((&section.headers.first, &section.footers.first), (&None, &None));
}

#[test]
fn dates() {
    let (document, losses) = read(&Made::new(story(b"\x15 \x16 \x17 \x18 \x19 \x1a")));
    let dates = "<Date> 1991-09-17 <Date> <Date> <Date> <Time>";
    assert_eq!(texts(&document.sections[0].blocks), [dates]);
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(lost, [(What::Field, How::Replaced, 1)]);
}

#[test]
fn left_and_right_pages() {
    let mut made = with_bands();
    made.stories.push(story(b"Left"));
    made.pages[1] = vec![Frame([92, 72, 700, 540], None), Frame([72, 72, 92, 540], Some(3))];
    let bands = |document: &Document| {
        let section = &document.sections[0];
        assert!(document.even_pages_differ);
        [&section.headers, &section.footers]
            .map(|bands| [&bands.other, &bands.even].map(|band| texts(band.as_ref().unwrap())[0].clone()))
    };
    let foot = "Page <PageNumber>, <Date> <Date> <Time>";
    assert_eq!(bands(&whole(&made)), [["Head", "Left"], [foot, foot]]);
    // The second page has the odd number here.
    made.first_page = 40;
    assert_eq!(bands(&whole(&made)), [["Left", "Head"], [foot, foot]]);
}

#[test]
fn notes() {
    let mut made = Made::new(story(b"a\x05b\x05\x0cc\x05"));
    made.stories.extend([story(b"\x03 one\rmore\r\x03 two"), story(b"\x03 three")]);
    made.pages[2].push(Frame([700, 72, 720, 540], Some(1)));
    made.pages.push(vec![Frame(MAIN, Some(99)), Frame([700, 72, 720, 540], Some(2))]);
    let document = whole(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["a<note 0>b<note 1>", "c<note 2>"]);
    let notes: Vec<_> = document.notes.iter().map(|note| texts(&note.blocks)).collect();
    assert_eq!(notes, [vec!["<number> one", "more"], vec!["<number> two"], vec!["<number> three"]]);

    // Marks and texts that do not go together.
    made.stories[0] = story(b"a\x05");
    let (document, losses) = read(&made);
    assert_eq!(document.notes.len(), 1);
    assert_eq!(losses.iter().map(|loss| (loss.what, loss.count)).collect::<Vec<_>>(), [(What::Note, 2)]);
    made.pages.truncate(3);
    made.pages[2].truncate(1);
    let (document, losses) = read(&made);
    assert_eq!((document.notes.len(), texts(&document.sections[0].blocks)), (0, vec!["a".into()]));
    assert_eq!(losses.iter().map(|loss| (loss.what, loss.count)).collect::<Vec<_>>(), [(What::Note, 1)]);
}

#[test]
fn pictures() {
    let mut main = story(b"\x04 and \x04\r\x04");
    main.rulers = vec![(1, 8), (0, 1)];
    main.pictures = vec![([30, 40], vec![1; 700]), ([10, 20], vec![2; 5]), ([0, 0], vec![3; 5])];
    for in_rows in [false, true] {
        let mut made = Made { in_rows, ..Made::new(main.clone()) };
        made.rulers.push(ruler(&[(18, &points(10.0)), (30, &[0; 4])]));
        let (document, losses) = read(&made);
        assert_eq!(texts(&document.sections[0].blocks), ["<picture 0> and <picture 1>", ""]);
        let sizes = main_paragraph_pictures(&document);
        assert_eq!(sizes, [(40, 30, vec![1; 700]), (20, 10, vec![2; 5])]);
        // So that the pictures show.
        let spacing = main_props(&document)[0].line_spacing;
        assert_eq!(spacing, Some(LineSpacing::AtLeast(Length::points(10))));
        let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
        assert_eq!(lost, [(What::Picture, How::Dropped, 1)]);
    }
}

fn main_paragraph_pictures(document: &Document) -> Vec<(i64, i64, Vec<u8>)> {
    let inlines = main(document)[0].inlines.iter();
    let pictures = inlines.filter_map(|inline| match &inline.kind {
        InlineKind::Picture(placed) => {
            let points = |length: Option<Length>| length.unwrap().in_units(Unit::POINT);
            let picture = &document.pictures[placed.picture.0 as usize];
            assert_eq!(picture.kind, PictureKind::Pict);
            Some((points(placed.width), points(placed.height), picture.data.to_vec()))
        }
        _ => None,
    });
    pictures.collect()
}

#[test]
fn looks_with_a_name() {
    let mut made = Made::new(story(b"a"));
    made.styles = vec![("Palatino 14", look(16, 14, 0x01, 1)), ("Plain", look(20, 12, 0, 1))];
    let document = whole(&made);
    let styles = &document.styles;
    assert_eq!(styles.iter().map(|style| &style.name[..]).collect::<Vec<_>>(), ["Palatino 14", "Plain"]);
    assert_eq!(styles[0].kind, StyleKind::Character);
    let chars = &styles[0].chars;
    // The file has no such font, but its number is one that every Macintosh has.
    assert_eq!(
        (chars.font.as_deref(), chars.size, chars.bold),
        (Some("Palatino"), Some(Length::points(14)), Some(true))
    );
}

#[test]
fn the_first_layer() {
    let mut made = with_bands();
    made.rulers.push(ruler(&[(22, &points(2.0)), (34, &[0xff; 4])]));
    let data = made.bytes();
    let file = File::parse(&data).unwrap();
    let parts = file.parts(&Limits::default()).unwrap();
    assert_eq!(parts.damaged, 0);
    assert_eq!(parts.record, [0x55; 120]);
    assert_eq!(parts.fonts[1].name, "Helvetica");
    assert_eq!(parts.rulers[1].above, Room::Lines(2 << 16));
    assert_eq!(parts.pages.iter().map(|page| page.frames.len()).collect::<Vec<_>>(), [3, 1, 1]);
    assert_eq!(parts.pages[0].frames[1].edges, [72, 72, 92, 540].map(Length::points));
    let main = parts.pages[2].frames[0].story.unwrap();
    assert_eq!(file.story(main, &Limits::default()).unwrap().text, b"a\x0cb\x0cc");
}

#[test]
fn what_is_left_of_a_damaged_file() {
    let made = with_bands();
    // Its pages cannot be read, but the text is found.
    let mut data = made.bytes();
    let at = data.windows(12).position(|bytes| bytes == [0, 0, 0, 0, 0, 1, 0xff, 0x77, 0, 0, 0, 1]).unwrap();
    data[at] = 9;
    let (document, losses) = open(&data, &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks).len(), 1, "the footer is the longest text");
    assert!(losses.iter().any(|loss| loss.what == What::Damage));
    // A chain that goes round in circles.
    let mut data = made.bytes();
    data[3 * 256 - 2..3 * 256].copy_from_slice(&[0, 3]);
    assert!(open(&data, &Limits::default()).unwrap().1.iter().any(|loss| loss.what == What::Damage));
    // A file that is cut off keeps what is there.
    let long = made::story(&b"word ".repeat(2000));
    let data = Made::new(long).bytes();
    let (document, losses) = open(&data[..data.len() - 256], &Limits::default()).unwrap();
    assert!(losses.iter().any(|loss| loss.what == What::Damage));
    assert_eq!(document.sections.len(), 1);
}

#[test]
fn a_look_and_a_ruler_that_are_not_there() {
    let mut main = story(b"abcd\r");
    main.looks = vec![(0, 2), (9, 1)];
    main.rulers = vec![(0, 5), (7, 0)];
    let (document, losses) = read(&Made::new(main));
    assert_eq!(texts(&document.sections[0].blocks), ["abcd", ""]);
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(lost, [(What::Damage, How::Dropped, 2)]);
}

#[test]
fn paper_that_cannot_be() {
    let mut made = Made::new(story(b"a"));
    made.paper = [792.0, 612.0, 72.0, 72.0, 400.0, 400.0];
    made.rulers = vec![plain()];
    let (document, losses) = read(&made);
    assert_eq!(document.sections[0].page, Page::default());
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Section]);
}
