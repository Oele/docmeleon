//! What is read of files that are made here.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_tempusword::{File, open};
use docmeleon_text::{
    Alignment, Block, Bookmark, Break, CharProps, Document, FieldKind, InlineKind, LineSpacing, NumberKind,
    Paragraph, Position, SectionStart, TabKind, TabLeader, Underline,
};

mod made;

use made::{
    END, LINE, Made, NEW_PAGE, PAGE, layout, long, page, plain, short, stops, style, turn, within, words,
};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which nothing may be lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn told(losses: &Losses) -> Vec<(What, How)> {
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    blocks.iter().map(of).collect()
}

/// The text of a paragraph, with a line for a tab and with signs for what is no text.
fn text(paragraph: &Paragraph) -> String {
    let label = paragraph.label.iter().flat_map(|label| &label.inlines);
    let one = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        InlineKind::Break(Break::Page) => "\u{b6}".into(),
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("<{name}>"),
        InlineKind::Bookmark(Bookmark::End(_)) => String::new(),
        InlineKind::Field(field) => {
            let shown = field.result.iter().map(|inline| match &inline.kind {
                InlineKind::Text(text) => text.as_str(),
                _ => "?",
            });
            let name = match &field.kind {
                FieldKind::PageNumber => "#",
                FieldKind::PageCount => "##",
                FieldKind::Word(code) => code,
                _ => "?",
            };
            format!("{{{name}={}}}", shown.collect::<String>())
        }
        _ => "?".into(),
    };
    label.chain(&paragraph.inlines).map(|inline| one(&inline.kind)).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).into_iter().map(text).collect()
}

fn body(document: &Document) -> Vec<&Paragraph> {
    paragraphs(&document.sections[0].blocks)
}

fn body_texts(document: &Document) -> Vec<String> {
    texts(&document.sections[0].blocks)
}

/// The looks of the first text that is this.
fn looks(document: &Document, of: &str) -> CharProps {
    let inlines = body(document).into_iter().flat_map(|paragraph| &paragraph.inlines);
    let mut found = inlines.filter(|inline| matches!(&inline.kind, InlineKind::Text(text) if text == of));
    found.next().unwrap_or_else(|| panic!("no {of}")).props.clone()
}

fn dots(count: i64) -> Length {
    Length::new(count, Unit::per_inch(90))
}

#[test]
fn a_letter() {
    let document = whole(&plain(&[b"One\ttwo", END, END, b"gr\x81n \xc2so\xc3", END]));
    assert_eq!(body_texts(&document), ["One|two", "", "grün „so“"]);
    assert_eq!(document.default_chars.font.as_deref(), Some("Times New Roman"));
    assert_eq!(document.default_chars.size, Some(Length::points(10)));
    assert_eq!(document.info.title.as_deref(), Some("A titlü"));
    assert_eq!(document.info.author.as_deref(), Some("A. Writer"));
    assert_eq!(document.info.keywords.as_deref(), Some("some words"));
    assert_eq!(body_texts(&whole(&plain(&[]))), [""]);
    assert!(matches!(File::parse(b"\tT_WORK\t"), Err(Error::NotThisFormat)));
}

#[test]
fn lines_run_on() {
    let lines = [
        &b"The program fills"[..],
        LINE,
        b"lines. It parts wor\x06",
        LINE,
        b"ds, and Druk\x06",
        LINE,
        b"ker as well; well-",
        LINE,
        b"known and this -\x03",
        LINE,
        b"that; may\x05be",
        END,
    ];
    let document = whole(&plain(&lines));
    let text = "The program fills lines. It parts words, and Drucker as well; well-known and this - that; may\u{ad}be";
    assert_eq!(body_texts(&document), [text]);
    // Over the end of a page too, and the line that says what the page is is none.
    let paged = [&page(1, 0, 1, 0, 0), &b"wor\x06"[..], &turn(PAGE), &page(2, 0, 1, 0, 0), b"ds", END];
    assert_eq!(body_texts(&whole(&plain(&paged))), ["words"]);
}

#[test]
fn text_that_came_in_line_by_line() {
    let lines = [&b"  a list"[..], LINE, b"  ", LINE, b"  1", LINE, b"  2", LINE, &turn(PAGE), b"  3", END];
    assert_eq!(body_texts(&whole(&plain(&lines))), ["  a list", "  ", "  1", "  2", "  3"]);
}

#[test]
fn looks_of_letters() {
    let text = [
        within(&[0x40, 0x44], b"bold", &[0x41, 0x45]),
        within(&[0x54], b"line", &[0x55]),
        within(&[], b"two", &[0x56, 0x5a]),
        within(&[], b"up", &[0x5c, 0x5d, 0x5d]),
        within(&[], b"dots", &[0x5e, 0x5e, 0x48]),
        within(&[], b"white", &[0x49, 0x42, 0x57]),
        within(&[], b"large", &[0x43, 0x59, 0x21]),
        b"other".to_vec(),
        END.to_vec(),
        b"plain".to_vec(),
        END.to_vec(),
    ];
    let made = Made { fonts: vec![b"TIMES10.TWF", b"SWISS14B.TWF"], text: text.concat(), ..Made::default() };
    let document = whole(&made.file());
    let of = |text| looks(&document, text);
    assert_eq!((of("bold").bold, of("bold").italic), (Some(true), Some(true)));
    assert_eq!((of("line").underline, of("line").bold), (Some(Underline::Single), None));
    assert_eq!(of("two").underline, Some(Underline::Double));
    assert_eq!(of("up").position, Some(Position::Super));
    assert_eq!(of("dots").position, Some(Position::Raised(dots(2))));
    let white = of("white");
    assert_eq!(white.color, Some(Color::Rgb(Rgb::from_bytes([0xff; 3]))));
    assert_eq!(white.background, Some(Color::Rgb(Rgb::from_bytes([0; 3]))));
    assert_eq!(of("large").size, Some(Length::points(20)));
    let other = of("other");
    assert_eq!((other.font.as_deref(), other.size), (Some("Arial"), Some(Length::points(14))));
    assert_eq!(other.bold, Some(true));
    assert_eq!(of("plain"), CharProps::default());
}

#[test]
fn looks_that_are_told() {
    let (_, losses) =
        read(&plain(&[&within(&[0x42], b"wide", &[0x43, 0x50]), b" ", &short(&[0x51, 0x5f]), END]));
    let expected = [
        (What::CharacterFormat, How::Dropped),
        (What::CharacterFormat, How::Approximated),
        (What::ParagraphFormat, How::Dropped),
    ];
    let told = told(&losses);
    assert!(expected.iter().all(|loss| told.contains(loss)) && told.len() == 3, "{losses:?}");
}

#[test]
fn letters_over_others_and_gaps() {
    let document = whole(&plain(&[b"^\x08e a^\x0f\x0f\x0fb", END]));
    assert_eq!(body_texts(&document), ["ê a^b"]);
    assert_eq!(looks(&document, "^").spacing, Some(dots(3)));
    let (document, losses) = read(&plain(&[b"x\x08y", END]));
    assert_eq!(
        (body_texts(&document)[0].len(), told(&losses)),
        (2, vec![(What::Character, How::Approximated)])
    );
}

#[test]
fn how_paragraphs_stand() {
    let line = |left, right, alignment| {
        [words(0x21, &[left, right]), long(0x22, &[alignment]), long(0x20, &[20])].concat()
    };
    let text = [
        &words(0x2a, &[50, 25, 10])[..],
        &line(50, 10, 1),
        b"one",
        LINE,
        &line(25, 10, 1),
        b"two",
        END,
        &line(0, 0, 3),
        b"middle",
        END,
        &line(0, 0, 2),
        b"right",
        END,
    ];
    let document = whole(&plain(&text));
    let [first, middle, right] = body(&document)[..] else { panic!() };
    assert_eq!((first.props.left, first.props.first_line), (Some(dots(25)), Some(dots(25))));
    assert_eq!((first.props.right, first.props.alignment), (Some(dots(10)), Some(Alignment::Justify)));
    assert_eq!(first.props.line_spacing, Some(LineSpacing::Exactly(dots(20))));
    assert_eq!(middle.props.alignment, Some(Alignment::Center));
    assert_eq!(right.props.alignment, Some(Alignment::Right));
}

#[test]
fn styles_and_numbers() {
    let heading =
        style(b"Heading", &[56, 71], &[(10, 1), (75, 0), (83, 20), (85, 30), (86, b'S'), (87, b'W')]);
    let text = style(b"Text", &[], &[(75, 20), (77, 10), (79, 5), (100, 1)]);
    let of = |n: u8, level: u8| [long(0xdd, &[0x20 + n]), long(0x24, &[level])].concat();
    let number = |shown| within(&[0x40, 0x72], shown, &[0x73]);
    let made = Made {
        fonts: vec![b"TIMES10.TWF"],
        styles: vec![heading, text],
        text: [
            &of(0, 0)[..],
            &number(b"1. "),
            b"First",
            END,
            &long(0xdd, &[0x21]),
            &words(0x2a, &[25, 12, 6]),
            &long(0x22, &[1]),
            b"Text",
            END,
            &of(0, 1),
            &number(b"1.1. "),
            b"Inner",
            END,
            &of(0, 1),
            &number(b"1.2. "),
            b"Inner",
            END,
            &of(0, 0),
            &number(b"2. "),
            b"Second",
            END,
        ]
        .concat(),
        ..Made::default()
    };
    let document = whole(&made.file());
    let names: Vec<_> = document.styles.iter().map(|style| style.name.as_str()).collect();
    assert_eq!(names, ["Heading", "Text"]);
    assert_eq!(document.styles[0].chars.bold, Some(true));
    assert_eq!(document.styles[1].paras.left, Some(Length::points(10)));
    assert_eq!(document.styles[1].paras.first_line, Some(Length::points(10)));
    assert_eq!(document.styles[1].paras.right, Some(Length::points(5)));
    let body = body(&document);
    assert_eq!(body_texts(&document), ["1. First", "Text", "1.1. Inner", "1.2. Inner", "2. Second"]);
    // What is as the style has it is not said again.
    assert_eq!((body[1].style.map(|id| id.0), &body[1].props), (Some(1), &Default::default()));
    let items: Vec<_> = body.iter().filter_map(|paragraph| paragraph.label.as_ref()?.item).collect();
    assert_eq!(
        items.iter().map(|item| (item.level, item.start)).collect::<Vec<_>>(),
        [(0, None), (1, None), (1, None), (0, None)]
    );
    assert_eq!(document.lists[0].levels[1].kind, NumberKind::Decimal);
    // A style in a file outside.
    let (_, losses) = read(&plain(&[&long(0xdd, &[3]), b"a", END, &long(0xdd, &[3]), b"b", END]));
    assert_eq!(told(&losses), [(What::Style, How::Dropped)]);
}

#[test]
fn tab_stops() {
    let made = Made {
        fonts: vec![b"TIMES10.TWF"],
        tabs: [stops(&[(9, 100)]), stops(&[(9, 60), (17, 120), (11, 300 | 0x4000)])].concat(),
        text: [&page(1, 1, 1, 0, 0), &b"a\tb\x0bc"[..], END, &long(0x25, &[1, 0, 0]), b"a\tb", END].concat(),
        ..Made::default()
    };
    let document = whole(&made.file());
    let stops = |n: usize| -> Vec<_> {
        let tabs = body(&document)[n].props.tabs.as_ref().unwrap();
        tabs.iter().map(|stop| (stop.position, stop.kind, stop.leader)).collect()
    };
    let left = |points| (Length::points(points), TabKind::Left, TabLeader::None);
    // The one in the middle is passed.
    assert_eq!(stops(0), [left(60), (Length::points(300), TabKind::Right, TabLeader::Dots)]);
    assert_eq!(stops(1), [left(100)]);
}

/// A file with a layout of two columns, and headers and footers.
fn paged(text: &[&[u8]]) -> Vec<u8> {
    let columns = [[50, 60, 240, 640], [260, 60, 450, 640]];
    let one = layout([50, 30, 450, 50], &[[50, 60, 450, 640]], [50, 650, 450, 670]);
    let made = Made {
        fonts: vec![b"TIMES10.TWF"],
        layouts: [END, &one, &layout([0; 4], &columns, [0; 4])].concat(),
        headers: [&b"Header"[..], END, NEW_PAGE].concat(),
        footers: [&b"odd `## of `#X"[..], END, PAGE, b"even", END, NEW_PAGE].concat(),
        text: text.concat(),
        ..Made::default()
    };
    made.file()
}

#[test]
fn pages() {
    let document = whole(&paged(&[
        &page(5, 0, 1, 1, 1),
        b"one",
        END,
        &turn(PAGE),
        &page(6, 0, 1, 1, 1),
        b"still",
        END,
        &turn(NEW_PAGE),
        &page(7, 0, 1, 1, 1),
        b"new",
        END,
        &turn(PAGE),
        &page(8, 0, 2, 0, 0),
        b"left",
        END,
        b"\x0c\x0f",
        b"right",
        END,
    ]));
    let [one, two] = &document.sections[..] else { panic!("{}", document.sections.len()) };
    assert_eq!(
        (texts(&one.blocks), texts(&two.blocks)),
        (vec!["one".into(), "still".into(), "new".into()], vec!["left".into(), "right".into()])
    );
    assert_eq!((one.first_page, two.first_page, two.start), (Some(5), None, SectionStart::Page));
    assert_eq!(paragraphs(&one.blocks)[2].props.page_break_before, Some(true));
    assert_eq!((one.page.width, one.page.height), (Length::points(500), Length::points(700)));
    let margins = &one.page.margins;
    assert_eq!(
        [margins.left, margins.right, margins.top, margins.bottom],
        [50, 50, 60, 60].map(Length::points)
    );
    assert_eq!([one.page.header, one.page.footer], [30, 30].map(Length::points));
    assert_eq!((one.columns.count, two.columns.count, two.columns.gap), (1, 2, Length::points(20)));
    assert!(document.even_pages_differ);
    let of = |blocks: &Option<Vec<Block>>| texts(blocks.as_ref().unwrap());
    assert_eq!(
        (of(&one.headers.other), of(&one.headers.even)),
        (vec!["Header".into()], vec!["Header".into()])
    );
    assert_eq!(of(&one.footers.other), ["odd {#=} of {##=}"]);
    assert_eq!(of(&one.footers.even), ["even"]);
    assert_eq!((of(&two.headers.other), of(&two.footers.even)), (vec![String::new()], vec![String::new()]));
}

#[test]
fn a_file_of_before_there_were_layouts() {
    let made = Made {
        fonts: vec![b"TIMES10.TWF"],
        layouts: END.to_vec(),
        text: [b"a", END].concat(),
        ..Made::default()
    };
    let (document, losses) = read(&made.file());
    assert_eq!(
        (body_texts(&document), told(&losses)),
        (vec!["a".into()], vec![(What::Section, How::Approximated)])
    );
    assert_eq!(document.sections[0].page.width, Length::points(595));
}

#[test]
fn a_header_that_no_page_has() {
    let (_, losses) = read(&paged(&[&page(1, 0, 1, 1, 0), b"one", END]));
    assert_eq!(told(&losses), [(What::Header, How::Dropped)]);
}

#[test]
fn a_paragraph_over_a_page_with_another_header() {
    let document = whole(&paged(&[
        &page(1, 0, 1, 1, 0),
        b"one",
        END,
        b"runs",
        LINE,
        &turn(PAGE),
        &page(2, 0, 1, 1, 1),
        b"on",
        END,
        b"two",
        END,
    ]));
    let sections: Vec<_> =
        document.sections.iter().map(|section| (texts(&section.blocks), section.start)).collect();
    // Of a section that begins amid a page the headers are for the next one.
    assert_eq!(sections[0].0, ["one"]);
    assert_eq!(sections[1], (vec!["runs on".into(), "two".into()], SectionStart::Continuous));
}

#[test]
fn what_the_program_fills_in() {
    // The digits of numbers are short codes.
    let digits =
        |digits: &[u8]| -> Vec<u8> { short(&digits.iter().map(|digit| 0xe1 + digit).collect::<Vec<_>>()) };
    let target = [short(&[0x78]), digits(&[0, 0, 0, 1, 2, 0, 0, 0, 0]), short(&[0x79])].concat();
    let reference = [short(&[0x7a]), digits(&[0, 1, 0, 0, 1, 2]), b"3".to_vec(), short(&[0x7b])].concat();
    let field =
        |kind: u8| [short(&[0x74]), digits(&[kind, 0, 4]), b"x".to_vec(), short(&[0xe0, 0x75])].concat();
    let document = whole(&plain(&[
        &within(&[0x60], b"var1=Miss", &[]),
        END,
        b"Dear `var1, `t.`mo.`jhr",
        END,
        b"See ",
        &reference,
        b" and ",
        &field(2),
        END,
        &target,
        b"here ",
        &within(&[0x62], b"an entry", &[0x61]),
        END,
    ]));
    let expected = [
        "var1=Miss",
        "Dear Miss, {DATE \\@ \"d\"=7}.{DATE \\@ \"M\"=3}.{DATE \\@ \"yyyy\"=1992}",
        "See {PAGEREF place_18 \\h=3} and {MERGEFIELD \"Feld4\"=x}",
        "<place_18>here {XE \"an entry\"=}an entry",
    ];
    assert_eq!(body_texts(&document), expected);
    assert_eq!(looks(&document, "var1=Miss").hidden, Some(true));
    let (document, losses) = read(&plain(&[&field(1), END]));
    assert_eq!(
        (body_texts(&document), told(&losses)),
        (vec!["x".into()], vec![(What::Field, How::Replaced)])
    );
}

#[test]
fn a_rule_of_blanks() {
    let document = whole(&plain(&[&within(&[0x54], b"   ", &[]), END, &within(&[0x54], b"a b", &[]), END]));
    assert_eq!(body_texts(&document), ["\u{a0}\u{a0}\u{a0}", "a b"]);
}

#[test]
fn pictures_and_damage() {
    let picture = [&[0; 26][..], b"PICTURE.IMG\0"].concat();
    let (document, losses) = read(&plain(&[&long(0x28, &picture), &long(0x29, &[0; 20]), b"a", END]));
    assert_eq!(body_texts(&document), ["a"]);
    assert_eq!(told(&losses), [(What::Picture, How::Dropped), (What::Object, How::Dropped)]);
    let file = plain(&[b"some text", END, b"more"]);
    let (document, _) = read(&file[..file.len() - 2]);
    assert_eq!(body_texts(&document), ["some text", "mo"]);
    let (document, losses) = read(&file[..0x400]);
    assert_eq!(
        (body_texts(&document), told(&losses)),
        (vec![String::new()], vec![(What::Damage, How::Dropped)])
    );
}

#[test]
fn files_stay_as_they_are() {
    let data = plain(&[b"a", END]);
    let file = File::parse(&data).unwrap();
    assert_eq!(file.to_bytes(), data);
    assert_eq!(file.into_owned().to_bytes(), data);
}
