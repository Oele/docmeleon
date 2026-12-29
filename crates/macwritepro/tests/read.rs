//! Files made by hand, and what is read from them.

mod made;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_macwritepro::{File, Room, Shows, is_macwritepro, open};
use docmeleon_text::*;
use made::{
    Frame, Kind, MAIN, Made, Story, first, frame, in_line, later, look, look_with, named_look, plain, points,
    ruler, section, signs, story, style,
};

fn read(made: &Made) -> (Document, Losses) {
    open(&made.bytes(), &Limits::default()).unwrap()
}

/// What is read without any loss.
fn whole(made: &Made) -> Document {
    let (document, losses) = read(made);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// What is lost, how, and how often.
fn lost(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn paragraph(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn main(document: &Document) -> Vec<&Paragraph> {
    document.sections[0].blocks.iter().map(paragraph).collect()
}

/// The text of a block, with signs for what is no text.
fn text(block: &Block) -> String {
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
    match block {
        Block::Paragraph(paragraph) => {
            let page = if paragraph.props.page_break_before == Some(true) { "<Page>" } else { "" };
            page.to_owned() + &paragraph.inlines.iter().map(inline).collect::<String>()
        }
        Block::Table(table) => {
            let cell = |cell: &Cell| texts(&cell.blocks).join("¶");
            let row = |row: &Row| row.cells.iter().map(cell).collect::<Vec<_>>().join("|");
            format!("[{}]", table.rows.iter().map(row).collect::<Vec<_>>().join("/"))
        }
    }
}

fn texts(blocks: &[Block]) -> Vec<String> {
    blocks.iter().map(text).collect()
}

/// The piece that has this text.
fn piece<'d>(document: &'d Document, piece: &str) -> &'d Inline {
    let mut inlines = main(document).into_iter().flat_map(|paragraph| &paragraph.inlines);
    let is_it = |inline: &&Inline| matches!(&inline.kind, InlineKind::Text(text) if text == piece);
    inlines.find(is_it).unwrap_or_else(|| panic!("no {piece:?}"))
}

#[test]
fn a_file_is_known_by_its_start() {
    let data = Made::new(story(b"A text")).bytes();
    assert!(is_macwritepro(&data));
    assert_eq!(File::parse(&data).unwrap().to_bytes(), data);
    // Other files start in the same way.
    for data in [&data[..500], &[], &[0, 4, 0, 4], &[&[0, 4, 0, 4][..], &[4; 2000]].concat()] {
        assert!(!is_macwritepro(data));
        assert_eq!(File::parse(data), Err(Error::NotThisFormat));
    }
}

#[test]
fn text_in_blocks() {
    let long: Vec<u8> = (0..70_u8).flat_map(|n| [&[b'a' + n % 26; 50][..], b" \x8e\r"].concat()).collect();
    for in_rows in [false, true] {
        let made = Made { in_rows, ..Made::new(story(&long)) };
        let lines = texts(&whole(&made).sections[0].blocks);
        assert_eq!(lines.len(), 71);
        assert_eq!(lines[27], format!("{} é", "b".repeat(50)));
        assert_eq!(lines[70], "");
    }
}

#[test]
fn looks_of_characters() {
    let styles = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x0100, 0x0200, 0x0400, 0x0800, 0x1000, 0x2000];
    let mut main = story(b"plain text 0123456789abcVWXYZ");
    main.looks = vec![(0, 11)];
    main.looks.extend((1..=18).map(|number| (number, 1)));
    let mut made = Made::new(main);
    made.looks.extend(styles.map(|style| look(20, 12, style, 1)));
    made.looks.extend([
        look(21, 9, 0, 27),
        look(20, 12, 0, 0),
        look_with(&[(12, &[0, 5])]),
        look_with(&[(16, &[0, 10])]),
        look_with(&[(16, &[0xff, 0xfb])]),
    ]);
    let document = whole(&made);
    let default = &document.default_chars;
    assert_eq!((default.font.as_deref(), default.size), (Some("Times"), Some(Length::points(12))));
    assert_eq!(default.language.as_deref(), Some("en-US"));
    let is = |text: &str, change: &dyn Fn(&mut CharProps)| {
        let mut wanted = CharProps::default();
        change(&mut wanted);
        assert_eq!(piece(&document, text).props, wanted, "{text}");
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
    is("V", &|p| {
        p.font = Some("Helvetica".into());
        p.size = Some(Length::points(9));
        p.color = Some(Color::Rgb(Rgb::from_bytes([0xaa, 0, 0])));
    });
    is("W", &|p| p.color = Some(Color::Rgb(Rgb::from_bytes([0xff; 3]))));
    is("X", &|p| p.language = Some("nl-NL".into()));
    is("Y", &|p| p.spacing = Some(Length::new(12, Unit::per_inch(720))));
    is("Z", &|p| p.spacing = Some(Length::new(-6, Unit::per_inch(720))));
}

#[test]
fn what_a_look_loses() {
    let mut main = story(b"abcdefg");
    main.looks = vec![(0, 2), (1, 1), (2, 1), (3, 1), (4, 1), (5, 1)];
    let mut made = Made::new(main);
    // The last one has the size of the system's font.
    made.looks.extend([
        look(9999, 12, 0, 1),
        look(20, 12, 0x4000, 1),
        look(20, 12, 0, 99),
        look_with(&[(12, &[0, 99])]),
        look(20, 0, 0, 1),
    ]);
    let (document, losses) = read(&made);
    let wanted = [
        (What::CharacterFormat, How::Dropped, 2),
        (What::Font, How::Replaced, 1),
        (What::Language, How::Dropped, 1),
    ];
    assert_eq!(lost(&losses), wanted);
    assert_eq!(piece(&document, "c").props.font.as_deref(), Some("Geneva"));
    assert_eq!(piece(&document, "ab").props, CharProps::default());
    assert_eq!(piece(&document, "defg").props, CharProps::default());
}

#[test]
fn characters() {
    let mut main = story(b"a b-c\x1f\x0a\tab\x11x\x01");
    main.looks = vec![(0, 1), (1, 1), (0, 1), (1, 1), (0, 4), (2, 2), (3, 1), (0, 2)];
    let mut made = Made::new(main);
    made.fonts.extend([(23, "Symbol"), (0, "Chicago")]);
    made.looks.extend([look(20, 12, 0x80, 1), look(23, 12, 0, 1), look(0, 12, 0, 1)]);
    let (document, losses) = read(&made);
    assert_eq!(
        texts(&document.sections[0].blocks),
        ["a\u{a0}b\u{2011}c\u{ad}↵→\u{f061}\u{f062}⌘x"],
        "{losses:?}"
    );
    assert_eq!(lost(&losses), [(What::Character, How::Dropped, 1)]);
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
    let mut text = story(b"a\rb\rc\rd\re");
    text.rulers = (0..5).map(|number| (number, if number < 4 { 2 } else { 1 })).collect();
    let mut made = Made::new(text);
    made.rulers.extend([
        ruler(&[(2, &points(36.0)), (6, &points(-18.5)), (10, &points(9.0)), (29, &[0xc1]), (30, &tabs)]),
        ruler(&[(14, &points(14.0)), (18, &points(6.0)), (22, &points(3.0)), (26, &[0, 0, 0, 2])]),
        ruler(&[(14, &points(0.5)), (29, &[3])]),
        ruler(&[(18, &points(1.0)), (27, &[0xff])]),
    ]);
    let (document, losses) = read(&made);
    let props: Vec<&ParaProps> = main(&document).into_iter().map(|paragraph| &paragraph.props).collect();
    assert_eq!(props[0], &ParaProps::default());
    let stop = |position, kind, leader| TabStop { position, kind, leader };
    let tabs = vec![
        stop(Length::points(50), TabKind::Decimal, TabLeader::Dots),
        stop(Length::points(100), TabKind::Left, TabLeader::None),
        stop(Length::new(301, Unit::HALF_POINT), TabKind::Center, TabLeader::Line),
        stop(Length::points(200), TabKind::Right, TabLeader::Hyphens),
    ];
    let wanted = ParaProps {
        alignment: Some(Alignment::Center),
        left: Some(Length::points(36)),
        first_line: Some(-Length::new(37, Unit::HALF_POINT)),
        right: Some(Length::points(9)),
        keep_together: Some(true),
        keep_with_next: Some(true),
        tabs: Some(tabs),
        ..ParaProps::default()
    };
    assert_eq!(props[1], &wanted);
    let wanted = ParaProps {
        alignment: Some(Alignment::Right),
        line_spacing: Some(LineSpacing::AtLeast(Length::points(14))),
        above: Some(Length::points(6)),
        below: Some(Length::points(3)),
        ..ParaProps::default()
    };
    assert_eq!(props[2], &wanted);
    let line_spacing = Some(LineSpacing::Multiple(Lines::new(3, 2)));
    let wanted = ParaProps { alignment: Some(Alignment::Justify), line_spacing, ..ParaProps::default() };
    assert_eq!(props[3], &wanted);
    // A line of 12 points is some 14.4 points high.
    assert_eq!(props[4].above, Some(Length::new(144, Unit::per_inch(720))));
    assert_eq!(lost(&losses), [(What::ParagraphFormat, How::Approximated, 1)]);
}

/// Text in styles for paragraphs and for characters.
fn with_styles() -> Made {
    let centred = ruler(&[(29, &[1]), (190, &[0, 1])]);
    let mut text = story(b"Title\rText and more\rplain");
    text.rulers = vec![(1, 6), (0, 14), (2, 5)];
    text.looks = vec![(1, 6), (0, 9), (2, 4), (0, 1), (3, 5)];
    let mut made = Made::new(text);
    let head = look(21, 18, 0x01, 1);
    made.styles.push(style("Head", 0, 2, &head, &centred));
    made.styles.push(style("Below", 1, 0xffff, &head, &ruler(&[(2, &points(18.0)), (29, &[1])])));
    let says =
        [(2, &[0xff; 4][..]), (6, &[0, 0, 0, 2]), (10, &[0xff]), (12, &[0xff, 0xfe]), (16, &[0xfc, 0x18])];
    made.named_looks.push(named_look("Emphasis", &look_with(&says)));
    made.looks.extend([head, look_with(&[(9, &[2]), (14, &[0, 0])]), look(20, 12, 0x04, 1)]);
    made.rulers.extend([centred, ruler(&[(190, &[0xff, 0xff])])]);
    made
}

#[test]
fn styles() {
    let document = whole(&with_styles());
    let names: Vec<_> = document.styles.iter().map(|style| (&style.name[..], style.kind)).collect();
    let [paragraph, character] = [StyleKind::Paragraph, StyleKind::Character];
    assert_eq!(
        names,
        [("Default", paragraph), ("Head", paragraph), ("Below", paragraph), ("Emphasis", character)]
    );
    let [default, head, below, emphasis] = &document.styles[..] else { panic!() };
    assert_eq!((&default.chars, &default.paras), (&CharProps::default(), &ParaProps::default()));
    assert_eq!((head.based_on, head.next, below.next), (Some(StyleId(0)), Some(StyleId(2)), None));
    assert_eq!(head.chars.font.as_deref(), Some("Helvetica"));
    assert_eq!((head.chars.size, head.chars.bold), (Some(Length::points(18)), Some(true)));
    assert_eq!(head.paras, ParaProps { alignment: Some(Alignment::Center), ..ParaProps::default() });
    // Only what differs from the style that it was made from.
    assert_eq!((below.based_on, &below.chars), (Some(StyleId(1)), &CharProps::default()));
    assert_eq!(below.paras, ParaProps { left: Some(Length::points(18)), ..ParaProps::default() });
    let bits = (emphasis.chars.bold, emphasis.chars.italic, emphasis.chars.underline);
    assert_eq!(bits, (Some(false), Some(true), Some(Underline::None)));
    let unsaid = (&emphasis.chars.font, emphasis.chars.size, &emphasis.chars.language, emphasis.chars.color);
    assert_eq!(unsaid, (&None, None, &None, None));

    let main = main(&document);
    let styles: Vec<_> = main.iter().map(|paragraph| paragraph.style.map(|style| style.0)).collect();
    assert_eq!(styles, [Some(1), Some(0), None]);
    for paragraph in &main {
        assert_eq!(paragraph.props, ParaProps::default());
    }
    assert_eq!(piece(&document, "Title"), &Inline::text("Title"));
    assert_eq!(piece(&document, "more"), &Inline { style: Some(StyleId(3)), ..Inline::text("more") });
    let props = CharProps { underline: Some(Underline::Single), ..CharProps::default() };
    assert_eq!(piece(&document, "plain"), &Inline { props, ..Inline::text("plain") });
}

#[test]
fn styles_that_go_round_in_circles() {
    let mut made = with_styles();
    made.styles[0] = style("Default", 2, 0, &look(20, 12, 0, 1), &plain());
    made.styles.push(style("Lost", 77, 77, &look(20, 12, 0, 1), &plain()));
    let document = whole(&made);
    assert!(document.styles.iter().all(|style| style.based_on.is_none()));
    // Without styles all is said where it is.
    made.styles.clear();
    made.named_looks.clear();
    let document = whole(&made);
    assert_eq!((document.styles.len(), &document.default_chars), (0, &CharProps::default()));
    assert_eq!(main(&document)[0].props.alignment, Some(Alignment::Center));
    assert_eq!(piece(&document, "Title").props.font.as_deref(), Some("Helvetica"));
}

#[test]
fn breaks() {
    let mut made = Made::new(story(b"a\x0cb\r\x0cc\x0bd\x0c\x0ce"));
    // A line with only a break is no paragraph, but a page without text has one.
    let wanted = ["a", "<Page>b", "<Page>c", "<Page>d", "<Page>", "<Page>e"];
    assert_eq!(texts(&whole(&made).sections[0].blocks), wanted);
    made.sections = vec![section(10, &[(0x14, &[0, 2])])];
    let document = whole(&made);
    assert_eq!(texts(&document.sections[0].blocks)[3], "<Column>d");
    let columns = &document.sections[0].columns;
    assert_eq!((columns.count, columns.gap), (2, Length::points(12)));
}

#[test]
fn sections() {
    let mut made = Made::new(story(b"one\r\x0etwo\x0ethree\x0e\x0efive"));
    let widths = [points(0.0), points(100.0), points(110.0), points(400.0)].concat();
    made.sections = vec![
        section(5, &[(8, &[0, 4]), (0x0a, &[0, 3]), (0x0c, &[1, 0, 0, 1])]),
        section(4, &[(8, &[0, 1]), (0x0c, &[1, 0, 0, 9]), (0x12, &[0, 0, 0, 2]), (0x1a, &widths)]),
        section(6, &[(8, &[0, 3])]),
        section(1, &[(8, &[0, 4]), (0x0a, &[0, 2])]),
        section(4, &[]),
    ];
    let (document, losses) = read(&made);
    let sections: Vec<_> = document.sections.iter().map(|section| texts(&section.blocks).join("¶")).collect();
    assert_eq!(sections, ["one", "two", "three", "", "five"]);
    let starts: Vec<_> = document.sections.iter().map(|section| section.start).collect();
    let page = SectionStart::Page;
    let wanted = [page, SectionStart::Continuous, SectionStart::EvenPage, SectionStart::OddPage, page];
    assert_eq!(starts, wanted);
    let numbers: Vec<_> = document.sections.iter().map(|s| (s.first_page, s.page_numbers)).collect();
    let decimal = (None, NumberKind::Decimal);
    let wanted = [(None, NumberKind::LowerRoman), (Some(9), NumberKind::Decimal), decimal, decimal, decimal];
    assert_eq!(numbers, wanted);
    let columns = &document.sections[1].columns;
    let column = |width, gap| Column { width: Length::points(width), gap: Length::points(gap) };
    assert_eq!((columns.count, &columns.uneven), (2, &vec![column(100, 10), column(290, 0)]));
    assert_eq!(lost(&losses), [(What::Section, How::Dropped, 1), (What::Section, How::Approximated, 1)]);

    // Sections that do not go with the text.
    made.sections.truncate(2);
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[1].blocks), ["two", "three", "", "five"]);
    assert_eq!(losses.count(What::Damage), 1);
}

/// Three pages with a header and a footer.
fn with_bands() -> Made {
    let mut made = Made::new(story(b"a\x0cb\x0cc"));
    made.stories.push(story(b"Head"));
    made.stories.push(signs(b"Page \0", &[(1, 0)]));
    made.bands = vec![
        frame(Kind::Band, 2, [72.0, 72.0, 92.0, 540.0], Some(1)),
        frame(Kind::Band, 3, [700.0, 72.0, 720.0, 540.0], Some(2)),
    ];
    made.pages.extend([vec![later(2)], vec![later(4)]]);
    made.sections = vec![section(5, &[(0xc8, &[0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 2, 0, 0, 0, 3])])];
    made
}

#[test]
fn pages() {
    let mut made = with_bands();
    let document = whole(&made);
    let section = &document.sections[0];
    let page = &section.page;
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    let margins = Sides { top: 92, right: 72, bottom: 92, left: 72 };
    assert_eq!(page.margins, margins.map(Length::points));
    assert_eq!((page.header, page.footer), (Length::points(72), Length::points(72)));
    assert_eq!(texts(section.headers.other.as_ref().unwrap()), ["Head"]);
    assert_eq!(texts(section.footers.other.as_ref().unwrap()), ["Page <PageNumber>"]);
    assert_eq!((&section.headers.even, document.even_pages_differ), (&None, false));
    assert_eq!((section.first_page, section.first_page_differs), (None, false));

    made.sections[0][0x11] = 1;
    let document = whole(&made);
    let section = &document.sections[0];
    assert!(section.first_page_differs);
    assert_eq!((&section.headers.first, &section.footers.first), (&None, &None));
}

#[test]
fn headers_of_later_sections() {
    let mut made = with_bands();
    let bands = made.sections[0][0xc8..0xd8].to_vec();
    made.stories[0] = story(b"a\x0eb\x0ec");
    made.sections = vec![section(2, &[(0xc8, &bands)]), section(2, &[]), section(1, &[(0xc8, &bands)])];
    let document = whole(&made);
    let heads: Vec<_> =
        document.sections.iter().map(|section| texts(section.headers.other.as_ref().unwrap())).collect();
    // An empty one ends the one before.
    assert_eq!(heads, [["Head"], [""], ["Head"]]);
    assert_eq!(document.sections[1].page.margins.top, Length::points(72));
    // One that is not there.
    made.sections[2][0xd3] = 99;
    let (document, losses) = read(&made);
    assert_eq!(document.sections[2].headers.other, None);
    assert_eq!(lost(&losses), [(What::Damage, How::Dropped, 1)]);
}

#[test]
fn left_and_right_pages() {
    let mut made = with_bands();
    made.facing = true;
    made.paper[4..].copy_from_slice(&[80.0, 60.0]);
    made.stories.push(story(b"Left"));
    made.bands.push(frame(Kind::Band, 4, [72.0, 72.0, 92.0, 540.0], Some(3)));
    made.sections[0][0xcb] = 4;
    let bands = |document: &Document| {
        let section = &document.sections[0];
        assert!(document.even_pages_differ && document.mirrored_margins);
        [&section.headers, &section.footers]
            .map(|bands| [&bands.other, &bands.even].map(|band| texts(band.as_ref().unwrap())[0].clone()))
    };
    let foot = "Page <PageNumber>";
    let document = whole(&made);
    assert_eq!(bands(&document), [["Head", "Left"], [foot, foot]]);
    let page = document.sections[0].page;
    assert_eq!((page.margins.left, page.margins.right), (Length::points(80), Length::points(60)));
    // The second page has the odd number here.
    made.sections[0][0x0c..0x10].copy_from_slice(&[1, 0, 0, 40]);
    assert_eq!(bands(&whole(&made)), [["Left", "Head"], [foot, foot]]);
    // Two pages beside each other on one sheet.
    made.paper = [612.0, 1008.0, 72.0, 72.0, 576.0, 60.0];
    let page = whole(&made).sections[0].page;
    let sides = (page.width, page.margins.left, page.margins.right);
    assert_eq!(sides, (Length::points(504), Length::points(72), Length::points(60)));
}

#[test]
fn signs_in_the_text() {
    let kinds = [(1, 0), (1, 1), (6, 0x0200_012f), (7, 0), (8, 0), (9, 0), (10, 0), (3, 0), (77, 0)];
    let text = b"\0 \0 \0 \0 \0 \0 \0 \0\0 \0";
    let (document, losses) = read(&Made::new(signs(text, &kinds)));
    let wanted = "<PageNumber> <PageNumber> <Date> <Time> <Word(\"FILENAME\")> 7 <SectionNumber>  ";
    assert_eq!(texts(&document.sections[0].blocks), [wanted]);
    let wanted = [
        (What::Damage, How::Dropped, 1),
        (What::Note, How::Dropped, 1),
        (What::Field, How::Dropped, 1),
        (What::Field, How::Replaced, 1),
        (What::Field, How::Approximated, 4),
    ];
    assert_eq!(lost(&losses), wanted);
}

#[test]
fn notes() {
    let mut made = Made::new(signs(b"a\0b\0", &[(2, 12), (2, 11)]));
    made.stories.extend([signs(b"\0 one\rmore", &[(3, 0)]), signs(b"\0 two", &[(3, 0)])]);
    let note =
        |number, story| Frame { depth: 2, ..frame(Kind::Note, number, [700.0, 72.0, 720.0, 540.0], story) };
    made.pages[0].extend([note(11, Some(2)), note(12, Some(1))]);
    let document = whole(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["a<note 0>b<note 1>"]);
    let notes: Vec<_> = document.notes.iter().map(|note| texts(&note.blocks)).collect();
    assert_eq!(notes, [vec!["<number> one", "more"], vec!["<number> two"]]);
    // Marks and texts that do not go together.
    made.stories[0] = signs(b"a\0b\0", &[(2, 12), (2, 13)]);
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["a<note 0>b"]);
    assert_eq!(lost(&losses), [(What::Note, How::Dropped, 2)]);
}

const PLACE: [f64; 4] = [100.0, 100.0, 160.0, 200.0];

fn picture(edges: [f64; 4], data: &[u8]) -> Kind {
    Kind::Picture(edges, data.to_vec())
}

#[test]
fn pictures() {
    let text = signs(b"\0 and \0\r\0\0", &[(4, 5), (4, 6), (4, 7), (4, 8)]);
    for in_rows in [false, true] {
        let mut made = Made { in_rows, ..Made::new(text.clone()) };
        made.pages[0].extend([
            in_line(picture([0.0, 0.0, 60.0, 100.0], &[1; 700]), 5, PLACE, None),
            // More of it than its frame shows at the top and at the right, and less at the bottom.
            in_line(picture([-10.0, 5.0, 30.0, 130.0], &[2; 5]), 6, PLACE, None),
            in_line(picture([0.0, 0.0, 60.0, 100.0], &[]), 7, PLACE, None),
            Frame {
                flags: 7,
                line: [1, 2, 3, 1],
                ..in_line(picture([0.0, 0.0, 9.0, 9.0], &[3; 5]), 8, PLACE, None)
            },
        ]);
        let (document, losses) = read(&made);
        assert_eq!(texts(&document.sections[0].blocks), ["<picture 0> and <picture 1>", "<picture 2>"]);
        let placed: Vec<_> = main(&document)
            .into_iter()
            .flat_map(|paragraph| &paragraph.inlines)
            .filter_map(|inline| match &inline.kind {
                InlineKind::Picture(placed) => Some(placed),
                _ => None,
            })
            .collect();
        let size =
            |n: usize| [placed[n].width, placed[n].height].map(|side| side.unwrap().in_units(Unit::POINT));
        assert_eq!([size(0), size(1), size(2)], [[100, 60], [95, 30], [9, 9]]);
        assert_eq!(placed[0].crop, Sides::default());
        assert_eq!(placed[1].crop, Sides { top: 10, right: 30, bottom: 0, left: 0 }.map(Length::points));
        assert_eq!(document.pictures[0].kind, PictureKind::Pict);
        assert_eq!(document.pictures.iter().map(|p| p.data.len()).collect::<Vec<_>>(), [700, 5, 5]);
        // An empty frame, and one with a line around it that does not stand in the line of its sign.
        assert_eq!(lost(&losses), [(What::Picture, How::Approximated, 2), (What::Object, How::Dropped, 1)]);
    }
}

#[test]
fn frames_beside_the_text() {
    let mut made = Made::new(story(b"one\rtwo\x0cthree\rfour"));
    let texts_beside = [&b"left"[..], b"right", b"foot", b"\r\r", b"second", b"last"];
    made.stories.extend(texts_beside.map(story));
    let at = |number: u16, top: f64, left: f64, story: usize| {
        frame(Kind::Text, number, [top, left, top + 50.0, left + 50.0], Some(story))
    };
    made.pages[0].extend([
        at(11, 700.0, 72.0, 3),
        at(12, 100.0, 300.0, 2),
        at(13, 100.0, 72.0, 1),
        at(14, 300.0, 72.0, 4),
        frame(Kind::Comment, 15, PLACE, Some(1)),
        frame(Kind::Other(1), 16, PLACE, Some(1)),
    ]);
    made.pages.push(vec![
        later(8),
        at(17, 80.0, 72.0, 5),
        frame(picture([0.0, 0.0, 60.0, 100.0], &[1; 7]), 18, [90.0, 72.0, 150.0, 172.0], None),
        at(19, 700.0, 72.0, 6),
    ]);
    let (document, losses) = read(&made);
    let wanted =
        ["left", "right", "one", "two", "foot", "<Page>three", "second", "<picture 0>", "four", "last"];
    assert_eq!(texts(&document.sections[0].blocks), wanted);
    let wanted = [
        (What::Picture, How::Approximated, 1),
        (What::Object, How::Dropped, 2),
        (What::Object, How::Approximated, 5),
        (What::Comment, How::Dropped, 1),
    ];
    assert_eq!(lost(&losses), wanted);
}

#[test]
fn frames_in_the_text() {
    let mut made = Made::new(signs(b"a\0b\r\0\rc\0", &[(4, 5), (4, 6), (4, 5)]));
    // The second one has the first in it, which cannot be.
    made.stories.extend([story(b"in\rframe"), signs(b"\0 other", &[(4, 6)])]);
    made.pages[0].extend([in_line(Kind::Text, 5, PLACE, Some(1)), in_line(Kind::Text, 6, PLACE, Some(2))]);
    // One that no sign names.
    made.pages[0].push(in_line(Kind::Text, 7, PLACE, Some(1)));
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["ab", "in", "frame", " other", "c"]);
    assert_eq!(lost(&losses), [(What::Object, How::Dropped, 3), (What::Object, How::Approximated, 2)]);
}

/// A table of three rows and three columns in which one cell goes over two rows, and one over two columns.
fn with_table() -> Made {
    let mut made = Made::new(signs(b"before\0after\r\0\rend", &[(4, 5), (4, 6)]));
    made.stories.extend([b"A", b"B", b"C", b"D", b"E"].map(|text| story(text)));
    let cell = |[top, left, bottom, right]: [u16; 4], height, story| {
        let edges = [100 + 20 * (top - 1), 50 * left, 100 + 20 * bottom, 50 * (right + 1)].map(f64::from);
        let kind = Kind::Cell([top, bottom, left, right], height);
        Frame { depth: 3, room: [1.0, 2.0, 3.0, 4.0], ..in_line(kind, 0, edges, story) }
    };
    let table = |number| in_line(Kind::Table(3, 3), number, PLACE, None);
    made.pages[0].extend([
        table(5),
        cell([1, 1, 2, 1], None, Some(1)),
        cell([1, 2, 1, 3], Some(30.0), Some(2)),
        cell([2, 2, 2, 2], None, Some(3)),
        Frame { fill: [27, 2], ..cell([2, 3, 2, 3], None, Some(4)) },
        cell([3, 1, 3, 1], None, Some(5)),
        cell([3, 2, 3, 2], None, None),
        Frame { fill: [27, 1], ..cell([3, 3, 3, 3], None, None) },
        table(6),
    ]);
    made
}

#[test]
fn tables() {
    let (document, losses) = read(&with_table());
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["before", "[A|B/|C|D/E||]", "after", "end"]);
    let Block::Table(table) = &blocks[1] else { panic!() };
    let joins: Vec<Vec<_>> =
        table.rows.iter().map(|row| row.cells.iter().map(|c| c.join).collect()).collect();
    let one = CellJoin::None;
    assert_eq!(joins, [vec![CellJoin::First, one], vec![CellJoin::WithAbove, one, one], vec![one; 3]]);
    let widths = |row: usize| -> Vec<_> { table.rows[row].cells.iter().map(|c| c.width).collect() };
    assert_eq!(widths(0), [50, 100].map(Length::points));
    assert_eq!(widths(1), [50, 50, 50].map(Length::points));
    assert_eq!(table.rows[0].height, RowHeight::AtLeast(Length::points(30)));
    assert_eq!(table.rows[1].height, RowHeight::Auto);
    assert_eq!(table.rows[0].padding, Sides { top: 1, right: 4, bottom: 3, left: 2 }.map(Length::points));
    let red = Color::Rgb(Rgb::from_bytes([0xaa, 0, 0]));
    let fills: Vec<_> = table.rows.iter().flat_map(|row| &row.cells).map(|cell| cell.fill).collect();
    assert_eq!(fills.iter().filter(|&&fill| fill == red).count(), 1);
    assert_eq!(table.rows[1].cells[2].fill, red);
    let line = |kind, quarters, color| {
        Some(Border { kind, width: Length::new(quarters, Unit::QUARTER_POINT), color })
    };
    let wanted = Sides {
        top: line(BorderKind::Single, 4, Color::Auto),
        right: line(BorderKind::Double, 8, red),
        bottom: line(BorderKind::Single, 1, Color::Auto),
        left: None,
    };
    assert_eq!(table.rows[0].cells[0].borders, wanted);
    // The other table has no cells.
    assert_eq!(lost(&losses), [(What::Table, How::Dropped, 1)]);
}

#[test]
fn cells_that_cannot_be() {
    let mut made = with_table();
    let place = |frame: &mut Frame, place| {
        let Kind::Cell(at, _) = &mut frame.kind else { panic!() };
        *at = place;
    };
    // Before the first row, beyond the last column, and where another one is.
    place(&mut made.pages[0][3], [0, 1, 1, 1]);
    place(&mut made.pages[0][4], [2, 2, 2, 4]);
    place(&mut made.pages[0][5], [1, 2, 1, 1]);
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks)[1], "[A//E||]");
    assert_eq!(losses.count(What::Damage), 3);
}

#[test]
fn the_first_layer() {
    let mut made = with_bands();
    made.names = ["Somebody", ""];
    made.rulers.push(ruler(&[(18, &points(2.0)), (27, &[0xff]), (190, &[0xff, 0xff])]));
    made.pages[2].push(frame(Kind::Other(99), 9, PLACE, None));
    let data = made.bytes();
    let file = File::parse(&data).unwrap();
    let limits = Limits::default();
    let parts = file.parts(&limits).unwrap();
    assert_eq!(parts.damaged, 0);
    assert_eq!(parts.record, [0x55; 120]);
    assert_eq!(parts.fonts[1].name, "Helvetica");
    assert_eq!((parts.names[0].as_str(), parts.revision), ("Somebody", 7));
    assert_eq!((parts.rulers[1].above, parts.rulers[1].style), (Room::Lines(2 << 16), None));
    assert_eq!(parts.pages.iter().map(|page| page.start).collect::<Vec<_>>(), [0, 2, 4]);
    assert_eq!(parts.bands[0].edges, [72, 72, 92, 540].map(Length::points));
    assert_eq!(parts.pages[2].frames[1].shows, Shows::Other(99));
    let main = parts.pages[0].frames[0].block.unwrap();
    assert_eq!(file.story(main, &limits).unwrap().text, b"a\x0cb\x0cc");
    // Whose the names are, is not known.
    assert_eq!(lost(&read(&made).1), [(What::Info, How::Dropped, 1), (What::Object, How::Dropped, 1)]);
}

#[test]
fn what_is_left_of_a_damaged_file() {
    let made = with_bands();
    // Its pages cannot be read, but the longest text is found.
    let mut data = made.bytes();
    let at = data.windows(8).position(|bytes| bytes == [0x7f, 0xff, 0, 1, 0, 0, 0, 86]).unwrap();
    data[at + 2] = 9;
    let (document, losses) = open(&data, &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["Page <PageNumber>"], "that of the footer");
    assert!(losses.count(What::Damage) > 0);
    // A chain that goes round in circles.
    let mut data = made.bytes();
    data[3 * 256 - 4..3 * 256].copy_from_slice(&[0, 0, 0, 3]);
    assert!(open(&data, &Limits::default()).unwrap().1.count(What::Damage) > 0);
    // A file that is cut off keeps what is there.
    let data = Made::new(story(&b"word ".repeat(2000))).bytes();
    let (document, losses) = open(&data[..data.len() - 256], &Limits::default()).unwrap();
    assert!(losses.count(What::Damage) > 0);
    assert_eq!(document.sections.len(), 1);
}

#[test]
fn a_look_and_a_ruler_that_are_not_there() {
    let text = Story { looks: vec![(0, 2), (9, 3)], rulers: vec![(0, 5), (7, 0)], ..story(b"abcd\r") };
    let (document, losses) = read(&Made::new(text));
    assert_eq!(texts(&document.sections[0].blocks), ["abcd", ""]);
    assert_eq!(lost(&losses), [(What::Damage, How::Dropped, 2)]);
}

#[test]
fn a_document_without_text_of_its_own() {
    let mut made = Made::new(Story::default());
    made.stories.push(story(b"beside"));
    made.pages = vec![vec![frame(Kind::Main(0), 1, MAIN, None), frame(Kind::Text, 2, PLACE, Some(1))]];
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["beside", ""]);
    assert_eq!(lost(&losses), [(What::Object, How::Approximated, 1)]);
}

#[test]
fn paper_that_cannot_be() {
    let mut made = Made::new(story(b"a"));
    made.paper = [792.0, 612.0, 72.0, 72.0, 400.0, 400.0];
    let (document, losses) = read(&made);
    assert_eq!(document.sections[0].page, Page::default());
    assert_eq!(lost(&losses), [(What::Section, How::Replaced, 1)]);
    assert_eq!(first().number, 1);
}
