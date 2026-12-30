//! What is read of files that are made here.

use docmeleon_atariworks::{File, open};
use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_text::{
    Alignment, Block, Document, FieldKind, InlineKind, LineSpacing, Lines, Paragraph, Position, TabKind,
    Underline,
};

mod made;

use made::{Made, PLAIN, band, file, look, note, object, text};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which nothing may be lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    document.sections[0].blocks.iter().map(of).collect()
}

/// The text of a paragraph, with a line for a tab.
fn shown(paragraph: &Paragraph) -> String {
    let one = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        InlineKind::Picture(picture) => format!("({})", picture.picture.0),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        InlineKind::Field(field) => match &field.kind {
            FieldKind::Word(code) => format!("<{code}>"),
            _ => "?".into(),
        },
        _ => "?".into(),
    };
    paragraph.inlines.iter().map(|inline| one(&inline.kind)).collect()
}

fn texts(document: &Document) -> Vec<String> {
    paragraphs(document).into_iter().map(shown).collect()
}

/// Dots of the screen.
fn dots(dots: i64) -> Length {
    Length::points(504).scaled(dots, 640)
}

#[test]
fn a_letter() {
    let document = whole(&file(&[text(b"One\ttwo"), text(b""), text(b"gr\x81n \xbd 1993")]));
    assert_eq!(texts(&document), ["One|two", "", "grün © 1993"]);
    let section = &document.sections[0];
    assert_eq!((section.page.width, section.page.height), (Length::points(612), Length::points(792)));
    let margins = section.page.margins;
    let sides = [margins.left, margins.right, margins.top, margins.bottom];
    assert_eq!(sides, [72, 72, 90, 54].map(Length::points));
    assert_eq!([section.page.header, section.page.footer], [36; 2].map(Length::points));
    assert_eq!(section.first_page, None);
    assert_eq!(document.default_chars.font.as_deref(), Some("Bitstream Charter"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(texts(&whole(&file(&[]))), [""]);
}

#[test]
fn looks_of_letters() {
    let mut data = b"Plain ".to_vec();
    for (at, face) in [1, 4, 8, 0x10, 0x20, 0x40, 0x80].into_iter().enumerate() {
        data.extend(look([0x288, 12, face]));
        data.push(b'a' + at as u8);
    }
    data.extend(look([4, 9, 0]));
    data.extend(b"small");
    data.extend(look([9, 12, 0]));
    data.extend(b"a b");
    let more = made::Paragraph { look: [4, 24, 0], ..text(b"Large") };
    let document = whole(&file(&[text(&data), more, text(b"many plain letters")]));
    let first = paragraphs(&document)[0];
    let props: Vec<_> = first.inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!(*props[0], Default::default());
    assert_eq!((props[1].bold, props[2].italic), (Some(true), Some(true)));
    assert_eq!(props[3].underline, Some(Underline::Single));
    assert_eq!((props[4].outline, props[5].shadow), (Some(true), Some(true)));
    assert_eq!((props[6].position, props[7].position), (Some(Position::Super), Some(Position::Sub)));
    assert_eq!((props[8].font.as_deref(), props[8].size), (Some("Swiss 721"), Some(Length::points(9))));
    assert_eq!((props[8].bold, props[8].italic), (Some(true), Some(true)));
    assert_eq!(first.inlines[9].kind, InlineKind::Text("\u{f061} \u{f062}".into()));
    assert_eq!(paragraphs(&document)[1].inlines[0].props.size, Some(Length::points(24)));
    let light = [look([0x288, 12, 2]), b"light".into()].concat();
    let (document, losses) = read(&file(&[text(&light)]));
    assert_eq!((texts(&document), losses.count(What::CharacterFormat)), (vec!["light".to_owned()], 1));
}

#[test]
fn how_paragraphs_stand() {
    let all = [
        made::Paragraph { edges: [0, 46, 540], stops: vec![46, 0x40ff, 0x8120, 0xc200], ..text(b"1.\ta") },
        made::Paragraph { format: 0x12, ..text(b"b") },
        made::Paragraph { format: 0x24, ..text(b"c") },
        made::Paragraph { format: 0x18, leading: 3, lines: vec![[0, 24]; 2], ..text(b"d") },
        made::Paragraph { leading: -2, lines: vec![[3, 17], [1, 17]], ..text(b"e") },
    ];
    let document = whole(&file(&all));
    let props: Vec<_> = paragraphs(&document).into_iter().map(|paragraph| &paragraph.props).collect();
    assert_eq!((props[0].left, props[0].first_line), (Some(dots(46)), Some(-dots(46))));
    assert_eq!(props[0].right, Some(Length::points(468) - dots(540)));
    let kinds = [TabKind::Left, TabKind::Right, TabKind::Center, TabKind::Decimal];
    let stops: Vec<_> = props[0].tabs.iter().flatten().map(|stop| (stop.position, stop.kind)).collect();
    assert_eq!(stops, [46, 255, 288, 512].map(dots).into_iter().zip(kinds).collect::<Vec<_>>());
    assert_eq!((props[1].alignment, props[1].right), (Some(Alignment::Right), None));
    assert_eq!(props[2].alignment, Some(Alignment::Center));
    assert_eq!(props[2].line_spacing, Some(LineSpacing::Multiple(Lines::new(3, 2))));
    assert_eq!(props[3].alignment, Some(Alignment::Justify));
    assert_eq!(props[3].line_spacing, Some(LineSpacing::AtLeast(dots(24))));
    assert_eq!(props[4].line_spacing, Some(LineSpacing::Exactly(dots(17))));
    assert_eq!([props[3].page_break_before, props[4].page_break_before], [None, Some(true)]);
    // One page that begins in the middle of a paragraph, and room that nobody knows.
    let odd = made::Paragraph { format: 0x33, lines: vec![[0, 19], [3, 19]], ..text(b"x") };
    assert_eq!(read(&file(&[odd])).1.count(What::ParagraphFormat), 3);
}

#[test]
fn headers_and_footers() {
    let made = Made {
        bands: [
            band(b"#LChapter #5  #R Windows", b"Swiss 721 Bold", [11, 10, 4], 1.0),
            band(b"#CPage #P of 9", b"", PLAIN, 3.0),
        ],
        first_page: 17,
        paragraphs: vec![text(b"x")],
        ..Made::default()
    };
    let document = whole(&made.bytes());
    let section = &document.sections[0];
    assert_eq!(section.first_page, Some(17));
    assert_eq!([section.page.header, section.page.footer], [18, 54].map(Length::points));
    let [header, footer] =
        [&section.headers, &section.footers].map(|band| of(&band.other.as_deref().unwrap()[0]));
    assert_eq!(shown(header), "Chapter #5  || Windows");
    assert_eq!(shown(footer), "|Page # of 9");
    let stops: Vec<_> = header.props.tabs.iter().flatten().map(|stop| (stop.position, stop.kind)).collect();
    assert_eq!(stops, [(Length::points(234), TabKind::Center), (Length::points(468), TabKind::Right)]);
    let props = &header.inlines[0].props;
    assert_eq!(
        (props.font.as_deref(), props.bold, props.italic),
        (Some("Swiss 721"), Some(true), Some(true))
    );
    assert_eq!(footer.inlines[0].props, Default::default());
    let plain = Made { bands: [band(b"All #", b"", PLAIN, 1.0), band(b"", b"", PLAIN, 1.0)], ..made };
    let section = &whole(&plain.bytes()).sections[0];
    assert_eq!(shown(of(&section.headers.other.as_deref().unwrap()[0])), "All #");
    assert!(section.footers.other.is_none());
}

#[test]
fn fields_of_a_database() {
    let made = made::Paragraph { fields: vec![(5, "First Name"), (7, "")], ..text(b"Dear \x01\t\x01\x01") };
    let (document, losses) = read(&file(&[made]));
    assert_eq!(texts(&document), ["Dear <MERGEFIELD \"First Name\">|<MERGEFIELD \"\">"]);
    let InlineKind::Field(field) = &paragraphs(&document)[0].inlines[1].kind else { panic!("no field") };
    assert_eq!(field.result[0].kind, InlineKind::Text("«First Name»".into()));
    assert_eq!(losses.count(What::Field), 1);
}

#[test]
fn a_file_that_is_cut_off() {
    let whole = file(&[text(b"one"), text(b"two"), text(b"three")]);
    let end = whole.len() - 3 * 36;
    let (document, losses) = read(&whole[..end - 3]);
    assert_eq!(
        (texts(&document), losses.count(What::Damage)),
        (vec!["one".into(), "two".into(), String::new()], 1)
    );
    for len in made::LISTS..whole.len() {
        assert_eq!(read(&whole[..len]).1.count(What::Damage), 1, "{len}");
    }
}

#[test]
fn other_files() {
    let data = file(&[text(b"x")]);
    // A spreadsheet, a file with settings, and one without a head.
    let mut sheet = data.clone();
    sheet[3] = 2;
    for data in [&b""[..], &sheet, b"10\0\x01\xff\x03\x06\0\\ALONE-2", &data[..made::LISTS - 1]] {
        assert_eq!(File::parse(data).err(), Some(Error::NotThisFormat));
    }
    let owned = File::parse(&data).unwrap().into_owned();
    assert_eq!(owned.to_bytes(), data);
}

#[test]
fn what_stands_beside_the_text() {
    let made = Made {
        paragraphs: vec![text(b"one"), text(b"two")],
        objects: vec![object(1, [0, 30, 594, 1], None), object(6, [10, 25, 50, 60], Some(&[0, 1, 0, 8]))],
        notes: vec![note(b"Remember"), note(b"")],
        ..Made::default()
    };
    let (document, losses) = read(&made.bytes());
    assert_eq!(texts(&document), ["one", "two"]);
    let counts = [What::Object, What::Picture, What::Comment, What::Damage].map(|what| losses.count(what));
    assert_eq!(counts, [1, 1, 2, 0]);
}

#[test]
fn pictures_stand_where_they_were() {
    let lines = |count: usize, says: &[u8]| made::Paragraph { lines: vec![[0, 20]; count], ..text(says) };
    let picture = |edges: [i32; 4], says: &[u8]| object(5, edges, Some(says));
    let objects = vec![
        // Behind all text; over the last empty paragraph and the text before it; two that are side by side in empty ones; a line.
        picture([-4, 900, 60, 60], b"last"),
        picture([30, 110, 100, 25], b"over"),
        picture([200, 45, 40, 30], b"right"),
        picture([10, 41, 100, 35], b"left"),
        picture([10, 41, 500, 2], b"line"),
    ];
    let new_page = made::Paragraph { lines: vec![[3, 20]], ..text(b"") };
    let made = Made {
        paragraphs: vec![
            lines(2, b"one"),
            lines(1, b""),
            lines(1, b""),
            lines(1, b""),
            lines(1, b"two"),
            lines(1, b""),
            new_page,
        ],
        objects,
        ..Made::default()
    };
    let (document, losses) = read(&made.bytes());
    assert_eq!(texts(&document), ["one", "(0)(1)", "", "two", "(2)", "", "(3)"]);
    let found: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(found, [(What::Picture, How::Approximated, 4), (What::Object, How::Dropped, 1)]);
    let data: Vec<_> = document.pictures.iter().map(|picture| &*picture.data).collect();
    assert_eq!(data, [&b"left"[..], b"right", b"over", b"last"]);
    let paragraphs = paragraphs(&document);
    let left = [1, 4, 6].map(|at| paragraphs[at].props.left);
    assert_eq!(left, [Some(dots(10)), Some(dots(30)), None]);
    assert_eq!(paragraphs[5].props.page_break_before, Some(true));
    let InlineKind::Picture(first) = &paragraphs[1].inlines[0].kind else { panic!() };
    assert_eq!((first.width, first.height), (Some(dots(100)), Some(dots(35))));
}
