//! What a document has of a file, from files made here.

mod made;

use docmeleon_appleworksgs::{File, is_apple_works_gs, open};
use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_text::{
    Alignment, Block, Document, FieldKind, Inline, InlineKind, LineSpacing, Lines, Paragraph, Position,
    TabKind, Underline,
};

use made::{
    DATE, HELVETICA, PAGE, SHASTON, TIME, TIMES, Text, file, first, plain, put, ruler, simple, usual,
};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).expect("a file")
}

/// The document of a file of which nothing is lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn lost(losses: &Losses) -> Vec<(What, How)> {
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let mut all = Vec::new();
    for block in blocks {
        match block {
            Block::Paragraph(paragraph) => all.push(paragraph),
            Block::Table(_) => panic!("a table"),
        }
    }
    all
}

fn said(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::Field(field) => match field.kind {
            FieldKind::PageNumber => "#".into(),
            _ => said(&field.result),
        },
        _ => "?".into(),
    };
    inlines.iter().map(of).collect()
}

fn lines(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| said(&paragraph.inlines)).collect()
}

fn dots(count: i64) -> Length {
    Length::new(count, Unit::per_inch(80))
}

#[test]
fn other_files() {
    let limits = Limits::default();
    let data = simple(&[plain(b"One")]);
    assert!(is_apple_works_gs(&data));
    for other in [&b""[..], b"\x11\x10\x1a\x01", &data[..600], &[0x1a; 900]] {
        assert!(!is_apple_works_gs(other));
        assert_eq!(open(other, &limits).unwrap_err(), Error::NotThisFormat);
    }
    let parsed = File::parse(&data).unwrap();
    assert_eq!(parsed.to_bytes(), data);
    assert_eq!(parsed.clone().into_owned(), parsed);
}

#[test]
fn text_of_a_macintosh() {
    let document = whole(&simple(&[plain(b"One\ttwo"), plain(b"Caf\x8e \xd2x\xd3"), plain(b""), plain(b"")]));
    assert_eq!(lines(&document.sections[0].blocks), ["One»two", "Café “x”", ""]);
    // The program always keeps one more end of a paragraph. A text without it is as it is.
    assert_eq!(lines(&whole(&simple(&[plain(b"One")])).sections[0].blocks), ["One"]);
    assert_eq!(lines(&whole(&simple(&[plain(b"")])).sections[0].blocks), [""]);
}

#[test]
fn looks_of_letters() {
    let text = [
        &first(TIMES, 0, 12, 0)[..],
        b"plain \x02\x01bold \x02\x86all",
        &[1, 21, 0, 3, 24, 2, 0x58, 4, 4],
        b"big\r",
    ]
    .concat();
    let long = plain(b"This is what most of the text looks like.");
    let document = whole(&simple(&[text, long, plain(b"")]));
    let usual = &document.default_chars;
    assert_eq!((usual.font.as_deref(), usual.size), (Some("Times"), Some(Length::points(12))));
    let all = paragraphs(&document.sections[0].blocks);
    let [one, two, three, four] = &all[0].inlines[..] else { panic!("{:?}", all[0]) };
    assert!(one.props.is_empty(), "{:?}", one.props);
    assert_eq!(two.props.bold, Some(true));
    let three = &three.props;
    assert_eq!(
        (three.bold, three.italic, three.underline, three.position),
        (None, Some(true), Some(Underline::Single), Some(Position::Sub))
    );
    let four = &four.props;
    assert_eq!((four.font.as_deref(), four.size), (Some("Helvetica"), Some(Length::points(24))));
    assert_eq!((four.shadow, four.outline, four.position), (Some(true), Some(true), Some(Position::Super)));
    assert_eq!(four.color, Some(Color::Rgb(Rgb::from_bytes([0x88, 0, 0]))));
}

#[test]
fn fonts() {
    let text = |font: u16| [&first(font, 0, 10, 0)[..], b"One\r"].concat();
    let document = whole(&simple(&[text(SHASTON)]));
    assert_eq!(document.default_chars.font.as_deref(), Some("Shaston"));
    assert_eq!(document.fonts[0].other.as_deref(), Some("Helvetica"));
    for (number, name) in [(0, "Shaston"), (1, "Shaston"), (0xfffd, "Chicago"), (3, "Geneva")] {
        assert_eq!(whole(&simple(&[text(number)])).default_chars.font.as_deref(), Some(name));
    }
    let document = whole(&simple(&[text(HELVETICA)]));
    assert_eq!((document.default_chars.font.as_deref(), document.fonts.len()), (Some("Helvetica"), 0));
    // One that somebody made has a number that says nothing, and its letters are those of the others.
    let (document, losses) = read(&simple(&[[&first(0x4711, 0, 10, 0)[..], b"\x8e\r"].concat()]));
    assert_eq!(document.default_chars.font.as_deref(), Some("Geneva"));
    assert_eq!(lines(&document.sections[0].blocks), ["é"]);
    assert_eq!(lost(&losses), [(What::Font, How::Replaced)]);
}

#[test]
fn colors_that_somebody_changed() {
    let mut data = simple(&[[&first(TIMES, 0, 12, 4)[..], b"red\r"].concat()]);
    whole(&data);
    put(&mut data, 58, &[0x123]);
    assert_eq!(lost(&read(&data).1), [(What::CharacterFormat, How::Approximated)]);
}

#[test]
fn rulers() {
    let rulers = [
        usual(),
        ruler(0x89, [80, 40, 520], &[(300, 1), (120, 0), (400, -1)]),
        ruler(0x42, [40, 60, 560], &[]),
        ruler(0x24, [40, 40, 560], &[]),
    ];
    let one = plain(b"One");
    let text = Text::new(&rulers, &[(0, &one), (1, &one), (2, &one), (3, &one), (0, &one)]);
    let document = whole(&file(&text, None, None));
    let all = paragraphs(&document.sections[0].blocks);
    assert!(all[0].props.is_empty(), "{:?}", all[0].props);
    let props = &all[1].props;
    assert_eq!((props.alignment, props.keep_together), (Some(Alignment::Justify), Some(true)));
    assert_eq!(
        (props.left, props.first_line, props.right),
        (Some(dots(40)), Some(dots(-40)), Some(dots(40)))
    );
    let tabs: Vec<_> = props.tabs.iter().flatten().map(|stop| (stop.position, stop.kind)).collect();
    assert_eq!(tabs, [(dots(80), TabKind::Left), (dots(260), TabKind::Right), (dots(360), TabKind::Decimal)]);
    let props = &all[2].props;
    assert_eq!((props.alignment, props.first_line), (Some(Alignment::Right), Some(dots(20))));
    assert_eq!(props.line_spacing, Some(LineSpacing::Multiple(Lines::new(3, 2))));
    let props = &all[3].props;
    assert_eq!(props.alignment, Some(Alignment::Center));
    assert_eq!(props.line_spacing, Some(LineSpacing::Multiple(Lines::new(2, 1))));
}

#[test]
fn pages() {
    let one = plain(b"One");
    let mut text = Text::new(&[usual()], &[(0, &one), (0, &one), (0, &one)]);
    text.paragraphs.insert(1, None);
    text.paragraphs.push(None);
    text.paragraphs.push(Some((0, plain(b""))));
    let mut data = file(&text, None, None);
    let document = whole(&data);
    let section = &document.sections[0];
    let breaks: Vec<_> =
        paragraphs(&section.blocks).iter().map(|paragraph| paragraph.props.page_break_before).collect();
    assert_eq!(breaks, [None, Some(true), None, Some(true)]);
    let page = &section.page;
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    assert_eq!((page.margins.left, page.margins.right), (Length::points(72), Length::points(72)));
    assert_eq!((page.margins.top, page.header), (Length::points(34), Length::points(18)));
    assert_eq!(section.first_page, None);
    // Printed with half the dots, lying on its side, and the first page is the tenth.
    put(&mut data, 126, &[36]);
    put(&mut data, 138, &[-9i16 as u16, -20i16 as u16, 297, 860]);
    put(&mut data, 334, &[9]);
    let section = whole(&data).sections.remove(0);
    assert_eq!((section.page.width, section.page.height), (Length::points(792), Length::points(612)));
    assert_eq!(section.page.margins.top, Length::points(68));
    assert_eq!(section.first_page, Some(10));
    // Paper that cannot be.
    put(&mut data, 138, &[0, 0, 1, 1]);
    assert_eq!(whole(&data).sections[0].page.height, Length::points(792));
}

#[test]
fn headers_and_footers() {
    let body = Text::new(&[usual()], &[(0, &plain(b"Text")), (0, &plain(b""))]);
    let number = plain(&[b"Page ", PAGE, b" of ", DATE, b", ", TIME].concat());
    let band = Text::new(&[ruler(0x21, [40, 40, 560], &[])], &[(0, &number), (0, &plain(b""))]);
    let blank = Text::new(&[usual()], &[(0, &plain(b""))]);
    let mut data = file(&body, Some(&blank), Some(&band));
    data[288] = 12;
    data[289..301].copy_from_slice(b"May  2, 1990");
    data[314..323].copy_from_slice(b"\x08 6:44 AM");
    let section = whole(&data).sections.remove(0);
    assert!(section.headers.other.is_none());
    let footer = section.footers.other.unwrap();
    assert_eq!(lines(&footer), ["Page # of May 2, 1990, 6:44 AM"]);
    assert_eq!(paragraphs(&footer)[0].props.alignment, Some(Alignment::Center));
    let fields = paragraphs(&footer)[0].inlines.iter().filter_map(|inline| match &inline.kind {
        InlineKind::Field(field) => Some(field.kind.clone()),
        _ => None,
    });
    assert_eq!(
        fields.collect::<Vec<_>>(),
        [
            FieldKind::PageNumber,
            FieldKind::Word("DATE \\@ \"MMMM d, yyyy\"".into()),
            FieldKind::Word("TIME \\@ \"h:mm AM/PM\"".into())
        ]
    );
    // Without a header the file has nothing in its place.
    let section = whole(&file(&body, None, Some(&band))).sections.remove(0);
    assert!(section.headers.other.is_none() && section.footers.other.is_some());
}

#[test]
fn damage_at_the_end() {
    let data = simple(&[plain(b"One"), plain(b"Two"), plain(b"Three"), plain(b"Four")]);
    let (document, losses) = read(&data[..data.len() - 3]);
    assert_eq!(lines(&document.sections[0].blocks), ["One", "Two"]);
    assert!(losses.iter().all(|loss| loss.what == What::Damage) && !losses.is_empty());
    let (document, losses) = read(&[&data[..], b"more"].concat());
    assert_eq!(document.sections[0].blocks.len(), 4);
    assert_eq!(lost(&losses), [(What::Damage, How::Dropped)]);
}
