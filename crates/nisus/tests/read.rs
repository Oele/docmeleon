//! What a document has of a file, from files made here part by part.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_nisus::{File, is_nisus, open};
use docmeleon_testing::{mac_binary, resource_fork};
use docmeleon_text::*;

/// Numbers in a row, each of two bytes.
fn words(numbers: &[u16]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_be_bytes()).collect()
}

/// A look: its font, its size, its face and what else it has.
fn look(font: u16, size: u16, face: u16, more: u16) -> Vec<u8> {
    let mut look = vec![0; 98];
    look[2..10].copy_from_slice(&words(&[font, size, face, more]));
    look[70..74].fill(0xff);
    look
}

/// Puts numbers in something at a place.
fn with(mut data: Vec<u8>, at: usize, numbers: &[u16]) -> Vec<u8> {
    let numbers = words(numbers);
    data[at..at + numbers.len()].copy_from_slice(&numbers);
    data
}

/// The look of a sign that is worked out.
fn of_variable(look: Vec<u8>, number: u16) -> Vec<u8> {
    with(look, 70, &[0, number])
}

/// Runs: the paragraph, the word, the letter and the look of each.
fn runs(all: &[[u16; 4]]) -> Vec<u8> {
    all.iter()
        .flat_map(|&[paragraph, word, letter, look]| words(&[0, paragraph, word, letter, look]))
        .collect()
}

/// A ruler from a paragraph on: the kind of spacing, the line, the room above, the alignment, the three edges, the tab stops and the
/// name.
fn ruler(
    paragraph: u16,
    spacing: (u8, u16, u16),
    alignment: u16,
    edges: [u16; 3],
    tabs: &[[u16; 2]],
) -> Vec<u8> {
    named_ruler(paragraph, spacing, alignment, edges, tabs, b"")
}

fn named_ruler(
    paragraph: u16,
    (kind, line, above): (u8, u16, u16),
    alignment: u16,
    [first, left, right]: [u16; 3],
    tabs: &[[u16; 2]],
    name: &[u8],
) -> Vec<u8> {
    let mut ruler =
        words(&[0, paragraph, 0, 0, line, 0, above, 0, alignment, 0, first, 0, left, 0, right, 0]);
    ruler.push(kind);
    ruler.resize(62, 0);
    ruler.extend(words(&[tabs.len() as u16]));
    for &[place, kind] in tabs {
        ruler.extend(words(&[place, 0, kind, 0]));
    }
    ruler.push(name.len() as u8);
    ruler.extend(name);
    ruler.resize(ruler.len().next_multiple_of(2), 0);
    let len = ruler.len() as u16;
    with(ruler, 6, &[len])
}

/// The values of a record, each with its number.
type Values<'a> = &'a [(u16, &'a [u8])];

/// A list of records with their numbers, each with values.
fn list(records: &[(u16, Values<'_>)]) -> Vec<u8> {
    let mut list = words(&[1, 16, 0, 0, 0x7fff, 0xfedf, 0, records.len() as u16]);
    for (number, values) in records {
        list.extend(words(&[2, 16, 0, 0, 0, *number, 0, 1]));
        for (number, value) in *values {
            list.extend(words(&[3, 12, 0, value.len() as u16, 0, *number]));
            list.extend(*value);
            list.resize(list.len() + 2 - value.len() % 2, 0);
        }
    }
    list
}

/// A header or a footer: the paragraph it hangs on, the end of its text, its kind and its height.
fn band(paragraph: u16, end: u16, kind: u16, height: u16) -> Vec<u8> {
    let mut band = words(&[0, paragraph, 0, end, kind, height]);
    band.resize(32, 0);
    band
}

/// A picture that says no more than how high and how wide it is.
fn picture(height: u16, width: u16) -> Vec<u8> {
    words(&[13, 10, 20, 10 + height, 20 + width, 0x1101, 0xff00])
}

/// The page of a file: letter, an inch around the text, in two columns.
fn layout() -> Vec<u8> {
    let page = with(vec![0; 162], 14, &[72, 72, 720, 540]);
    let page = with(page, 22, &[72, 72, 720, 297]);
    with(with(page, 36, &[1, 9]), 88, &[0, 0, 792, 612])
}

type Resources<'a> = &'a [(&'a [u8; 4], Vec<u8>)];

fn file(text: &[u8], resources: Resources<'_>) -> Vec<u8> {
    let number = |kind: &[u8; 4]| match kind {
        b"PGLY" | b"odLN" => 128,
        b"PICT" => 3000,
        _ => 1003,
    };
    let all: Vec<_> = resources.iter().map(|(kind, data)| (*kind, number(kind), &data[..])).collect();
    let fork = if all.is_empty() { Vec::new() } else { resource_fork(&all) };
    mac_binary(b"TEXTNISI", text, &fork)
}

fn read(text: &[u8], resources: Resources<'_>) -> (Document, Losses) {
    open(&file(text, resources), &Limits::default()).expect("a document")
}

/// The same without anything lost.
fn whole(text: &[u8], resources: Resources<'_>) -> Document {
    let (document, losses) = read(text, resources);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    fn paragraph(block: &Block) -> &Paragraph {
        if let Block::Paragraph(paragraph) = block { paragraph } else { panic!("a table") }
    }
    blocks.iter().map(paragraph).collect()
}

/// The text of inlines, with a sign or a word for what is no text.
fn text(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Break(Break::Page) => "¶".into(),
        InlineKind::Picture(_) => "*".into(),
        InlineKind::Note(note) => format!("[{}]", note.0),
        InlineKind::NoteNumber => "#".into(),
        InlineKind::Field(Field { kind: FieldKind::Word(word), .. }) => format!("{{{word}}}"),
        InlineKind::Field(field) => format!("{{{:?}}}", field.kind),
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("<{name}>"),
        InlineKind::Bookmark(Bookmark::End(name)) => format!("</{name}>"),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| text(&paragraph.inlines)).collect()
}

fn body(document: &Document) -> Vec<String> {
    document.sections.iter().flat_map(|section| texts(&section.blocks)).collect()
}

#[test]
fn only_its_own_files() {
    let limits = Limits::default();
    for (types, is) in [(b"TEXTNISI", true), (b"STATNISI", true), (b"TEXTttxt", false), (b"APPLNISI", false)]
    {
        let data = mac_binary(types, b"Some text", b"");
        assert_eq!(is_nisus(&data), is);
        assert_eq!(open(&data, &limits).map(|_| ()), if is { Ok(()) } else { Err(Error::NotThisFormat) });
    }
    assert_eq!(File::parse(b"Some text"), Err(Error::NotThisFormat));
    // One that has something else where the text is to be.
    let odd: Vec<u8> = (0..200).map(|n| n % 32).collect();
    assert_eq!(open(&file(&odd, &[]), &limits), Err(Error::NotThisFormat));
}

#[test]
fn text_and_its_signs() {
    let document = whole(b"A l\x8ene\tof\x0btext\r\rlast\x0cone\r", &[]);
    assert_eq!(body(&document), ["A léne»of/text", "", "last¶one"]);
    assert_eq!(document.default_chars.font.as_deref(), Some("Geneva"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(body(&whole(b"", &[])), [""]);
    // Behind the text a file can have what is of another program.
    let (document, losses) = read(b"text\rand more", &[(b"odLN", words(&[0, 5]))]);
    assert_eq!((body(&document), losses.count(What::Object)), (vec!["text".into()], 1));
    // Dates, times and the name of the document. The number of a page is one that nothing is said of.
    let document = whole(b"\x0f \x10 \x11 \x12\r", &[]);
    assert_eq!(body(&document), ["{Date} {Time} {FILENAME} {PageNumber}"]);
    let looks = [of_variable(look(20, 12, 0, 0), 8), of_variable(look(20, 12, 0, 0), 3)].concat();
    let dates = list(&[(5, &[(4, &[0, 1])]), (5, &[(4, &[0, 0x81])])]);
    let resources = [(b"FRMT", runs(&[[0, 0, 0, 0], [0, 1, 0, 1]])), (b"FTAB", looks), (b"VARI", dates)];
    let document = whole(b"\x0f \x0f\r", &resources);
    assert_eq!(body(&document), [r#"{DATE \@ "MMMM d, yyyy"} {DATE \@ "dddd, MMMM d, yyyy"}"#]);
    let (document, losses) = read(b"a sign that is none\x02, a series\x1d\r", &[]);
    assert_eq!(body(&document), ["a sign that is none, a series"]);
    assert_eq!((losses.count(What::Character), losses.count(What::Field)), (1, 1));
}

#[test]
fn looks_of_letters() {
    let text = b"plain text of which most is so, then one two three four five six\rand more\r";
    let looks = [
        look(20, 12, 0, 0),
        look(20, 12, 1 | 2 | 4, 0),
        look(3, 14, 8 | 0x10 | 0x20, 0x20 | 0x80),
        with(look(20, 12, 0, 8 | 0x02), 14, &[1]),
        with(look(20, 12, 0, 0x10 | 0x100 | 0x400), 14, &[0xffff]),
        look(20, 12, 0x40, 0x4000),
        look(20, 12, 0, 0x240),
        with(look(20, 12, 4, 4), 66, &[0xffff, 0x8000]),
    ];
    let mut own = vec![0; 8 * 12];
    own[4 * 12..5 * 12].copy_from_slice(&words(&[0, 0x1111, 0x2222, 0x3333, 0, 0]));
    let places = [
        [0, 0, 0, 0],
        [0, 8, 0, 1],
        [0, 9, 0, 2],
        [0, 10, 0, 3],
        [0, 11, 0, 4],
        [0, 12, 0, 5],
        [0, 13, 1, 6],
    ];
    let mut places = runs(&places);
    places.extend(runs(&[[1, 0, 0, 7]]));
    let (document, losses) = read(text, &[(b"FRMT", places), (b"FTAB", looks.concat()), (b"FTA2", own)]);
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::CharacterFormat, How::Dropped)]
    );
    assert_eq!(document.default_chars.font.as_deref(), Some("Times"));
    let all = paragraphs(&document.sections[0].blocks);
    let of = |at: usize| (text_of(&all[0].inlines[at]), all[0].inlines[at].props.clone());
    fn text_of(inline: &Inline) -> &str {
        let InlineKind::Text(text) = &inline.kind else { panic!("no text") };
        text
    }
    let none = CharProps::default();
    let half_a_point = Some(Length::new(-1, Unit::HALF_POINT));
    let words_only = CharProps { underline: Some(Underline::Words), spacing: half_a_point, ..none.clone() };
    assert_eq!(all[1].inlines[0].props, words_only);
    assert_eq!(of(0), ("plain text of which most is so, then ", none.clone()));
    let (bold, underline) = (Some(true), Some(Underline::Single));
    assert_eq!(of(1), ("one ", CharProps { bold, italic: bold, underline, ..none.clone() }));
    let two = CharProps {
        font: Some("Geneva".into()),
        size: Some(Length::points(14)),
        outline: bold,
        shadow: bold,
        spacing: Some(Length::points(-1)),
        strike: Some(Strike::Single),
        capitals: Some(Capitals::Small),
        ..none.clone()
    };
    assert_eq!(of(2), ("two ", two));
    let red = Some(Color::Rgb(Rgb { red: 0xffff, green: 0, blue: 0 }));
    let (position, underline) = (Some(Position::Super), Some(Underline::Dotted));
    assert_eq!(of(3), ("three ", CharProps { position, underline, color: red, ..none.clone() }));
    let four = CharProps {
        position: Some(Position::Sub),
        capitals: Some(Capitals::All),
        hidden: bold,
        color: Some(Color::Rgb(Rgb { red: 0x1111, green: 0x2222, blue: 0x3333 })),
        ..none.clone()
    };
    assert_eq!(of(4), ("four ", four));
    let (white, black) = (Some(Color::Rgb(Rgb::WHITE)), Some(Color::Rgb(Rgb::BLACK)));
    let five =
        CharProps { spacing: Some(Length::points(1)), color: white, background: black, ..none.clone() };
    assert_eq!(of(5), ("five s", five));
    assert_eq!(of(6), ("ix", none.clone()));
    assert_eq!(all[0].mark, none);
}

/// Fonts say which set of characters their text is in.
#[test]
fn scripts() {
    let looks = [20, 0x4000, 0x4800, 0x5658, 0xfefb, 1, 23].map(|font| look(font, 12, 0, 0)).concat();
    let mut places = Vec::new();
    for at in 0..7 {
        places.push([at, 0, 0, at]);
    }
    let fonts = b"\x40\x00\x05\x82\xb1\x82\xcc1\x48\x00\x01G\x56\x58\x04Code\0".to_vec();
    let text = b"\x8e and more\r\x82\xb1\r\xe0\r\x8e\r\xe0\r\x8e\ra \r";
    let resources = [(b"FRMT", runs(&places)), (b"FTAB", looks), (b"FLST", fonts)];
    let document = whole(text, &resources);
    assert_eq!(body(&document), ["é and more", "こ", "א", "é", "א", "é", "\u{f061} "]);
    let all = paragraphs(&document.sections[0].blocks);
    let fonts: Vec<_> = all.iter().map(|paragraph| paragraph.inlines[0].props.font.as_deref()).collect();
    assert_eq!(fonts, [None, Some("この1"), Some("G"), Some("Code"), None, Some("Geneva"), Some("Symbol")]);
}

#[test]
fn rulers() {
    let rulers = [
        ruler(0, (0, 14, 6), 0, [18, 0, 468], &[[36, 0x0100], [72, 0x022e], [144, 0x035f], [200, 0x042d]]),
        ruler(2, (1, 13, 0), 3, [0, 36, 400], &[]),
        ruler(3, (2, 2, 1), 1, [0, 0, 0], &[]),
        ruler(4, (0, 0, 0), 2, [0, 0, 468], &[]),
        ruler(0x7fff, (0, 0, 0), 0, [0; 3], &[]),
    ];
    let page = with(layout(), 36, &[0]);
    let page = with(page, 28, &[540]);
    let document = whole(b"a\rb\rc\rd\re", &[(b"RULE", rulers.concat()), (b"PGLY", page)]);
    let all = paragraphs(&document.sections[0].blocks);
    let none = ParaProps::default();
    let tab = |place, kind, leader| TabStop { position: Length::points(place), kind, leader };
    let first = ParaProps {
        first_line: Some(Length::points(18)),
        above: Some(Length::points(6)),
        line_spacing: Some(LineSpacing::AtLeast(Length::points(14))),
        tabs: Some(vec![
            tab(36, TabKind::Left, TabLeader::None),
            tab(72, TabKind::Center, TabLeader::Dots),
            tab(144, TabKind::Right, TabLeader::Line),
            tab(200, TabKind::Decimal, TabLeader::Hyphens),
        ]),
        ..none.clone()
    };
    assert_eq!((&all[0].props, &all[1].props), (&first, &first));
    let third = ParaProps {
        alignment: Some(Alignment::Justify),
        left: Some(Length::points(36)),
        first_line: Some(Length::points(-36)),
        right: Some(Length::points(68)),
        line_spacing: Some(LineSpacing::Exactly(Length::points(13))),
        ..none.clone()
    };
    assert_eq!(all[2].props, third);
    let fourth = ParaProps {
        alignment: Some(Alignment::Center),
        above: Some(Length::points(12)),
        line_spacing: Some(LineSpacing::Multiple(Lines::new(2, 1))),
        ..none.clone()
    };
    assert_eq!(all[3].props, fourth);
    assert_eq!(all[4].props, ParaProps { alignment: Some(Alignment::Right), ..none });
}

/// The first versions have them in another form.
#[test]
fn rulers_of_the_first_versions() {
    let mut rulers = words(&[0, 0, 0x0018, 0x0001]);
    rulers.extend(words(&[0, 0, 0x4000, 36, 0, 0, 0x4100, 18, 0, 0, 0x4200, 400, 0, 0, 0x0300, 90]));
    rulers.extend(words(&[0, 1, 0, 0]));
    let document = whole(b"a\rb\r", &[(b"RLRS", rulers)]);
    let all = paragraphs(&document.sections[0].blocks);
    let right = TabStop { position: Length::points(90), kind: TabKind::Right, leader: TabLeader::None };
    let props = ParaProps {
        alignment: Some(Alignment::Center),
        first_line: Some(Length::points(18)),
        left: Some(Length::points(18)),
        right: Some(Length::points(68)),
        line_spacing: Some(LineSpacing::AtLeast(Length::points(24))),
        tabs: Some(vec![right]),
        ..ParaProps::default()
    };
    assert_eq!((&all[0].props, &all[1].props), (&props, &ParaProps::default()));
}

#[test]
fn styles() {
    let mut named = with(vec![0; 58], 0, &[3, 0xff00, 1]);
    named = with(named, 26, &[0xff00]);
    named.extend(with(vec![0; 58], 12, &[1]));
    let of_style = |look: Vec<u8>, style: u16| with(look, 26, &[1, style]);
    let looks = [
        look(20, 12, 0, 0),
        of_style(look(3, 12, 1, 0), 0),
        of_style(look(3, 12, 2, 0), 0),
        of_style(look(20, 12, 0, 0), 1),
    ];
    let resources = resource_fork(&[
        (b"FTAB", 1003, &looks.concat()),
        (b"FRMT", 1003, &runs(&[[0, 0, 0, 0], [0, 5, 0, 1], [0, 6, 0, 2], [0, 7, 0, 3]])),
        (b"STYL", 1003, &named),
        (b"STNM", 1003, b"\0\x05\x04Term\0\0\0"),
        (b"RULE", 1003, &named_ruler(0, (0, 0, 6), 0, [0; 3], &[], b"Body")),
        (b"RULE", 1004, &named_ruler(0, (0, 0, 6), 1, [0; 3], &[], b"Body")),
    ]);
    let data = mac_binary(b"TEXTNISI", b"some text that is plain, bold italic listed\r", &resources);
    let (document, losses) = open(&data, &Limits::default()).unwrap();
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Own]);
    let [term, body] = &document.styles[..] else { panic!("{:?}", document.styles) };
    assert_eq!((&term.name[..], term.kind, term.chars.bold), ("Term", StyleKind::Character, Some(true)));
    assert_eq!((term.chars.font.as_deref(), term.chars.size), (Some("Geneva"), None));
    assert_eq!((&body.name[..], body.kind), ("Body", StyleKind::Paragraph));
    let line = paragraphs(&document.sections[0].blocks)[0];
    // It says what is not as in its style.
    assert_eq!(
        (line.style, line.props.alignment, line.props.above),
        (Some(StyleId(1)), Some(Alignment::Left), None)
    );
    let of = |at: usize| (line.inlines[at].style, line.inlines[at].props.clone());
    let none = CharProps::default();
    assert_eq!(of(1), (Some(StyleId(0)), none.clone()));
    assert_eq!(
        of(2),
        (Some(StyleId(0)), CharProps { bold: Some(false), italic: Some(true), ..none.clone() })
    );
    assert_eq!(of(3), (None, none));
}

#[test]
fn pages_headers_and_numbers() {
    let text = b"one\rtwo\x0cthree\rfour\r\x0cfive\r";
    let bands = b"first \x12\rodd\reven\rfoot\x1d\r";
    let looks = [look(20, 12, 0, 0), of_variable(look(20, 12, 0, 0), 4), of_variable(look(20, 12, 0, 0), 7)];
    let resources = [
        (b"PGLY", layout()),
        (b"HFTX", bands.to_vec()),
        (b"HFRM", runs(&[[0, 0, 0, 0], [0, 1, 0, 1], [1, 0, 0, 0], [3, 0, 4, 2]])),
        (b"FTAB", looks.concat()),
        (b"HVAR", list(&[(2, &[(9, &[0, 14]), (5, &[0, 0])]), (1, &[(9, &[0, 15]), (2, b"\x04 of ")])])),
        (b"HF  ", [band(0, 1, 7, 20), band(1, 2, 5, 30), band(1, 3, 6, 24), band(1, 4, 11, 15)].concat()),
        (b"CNTR", words(&[0, 2, 0, 5, 0, 0, 0, 0, 0, 14, 0, 3, 0, 0])),
        (b"VRS ", list(&[(3, &[]), (4, &[(5, &[0, 2]), (6, &[0, 9])])])),
    ];
    let document = whole(text, &resources);
    let all: Vec<_> = document.sections.iter().map(|section| texts(&section.blocks)).collect();
    // The page that a paragraph ends on starts in the middle of it.
    assert_eq!(all, [vec!["one", "two"], vec!["three", "four"], vec!["five"]]);
    assert!(document.even_pages_differ);
    let [one, two, three] = &document.sections[..] else { panic!() };
    let of = |band: &Option<Vec<Block>>| band.as_deref().map(|blocks| texts(blocks).concat());
    assert_eq!(
        (of(&one.headers.other), of(&one.headers.even)),
        (Some("first {PageNumber}".into()), Some("first {PageNumber}".into()))
    );
    assert_eq!((of(&two.headers.other), of(&two.headers.even)), (Some("odd".into()), Some("even".into())));
    assert_eq!((of(&two.footers.other), of(&one.footers.other)), (Some("foot of {PageCount}".into()), None));
    assert_eq!(
        (&three.headers, one.start, two.start),
        (&Bands::default(), SectionStart::Page, SectionStart::Page)
    );
    let points =
        |section: &Section| [section.page.margins.top, section.page.margins.bottom, section.page.header];
    assert_eq!(points(one), [92, 72, 72].map(Length::points));
    assert_eq!(points(two), [102, 87, 72].map(Length::points));
    assert_eq!(points(three), points(two));
    assert_eq!(
        (one.columns.count, one.columns.gap, one.page.width),
        (2, Length::points(9), Length::points(612))
    );
    let numbers = |section: &Section| (section.page_numbers, section.first_page);
    assert_eq!(
        (numbers(two), numbers(three)),
        ((NumberKind::Decimal, None), (NumberKind::UpperRoman, Some(9)))
    );
}

/// Numbers of chapters and of what is in them are worked out here.
#[test]
fn series() {
    let text = b"\x1d \x1d \x1d \x1d \x1d \x1d \x12\r";
    let looks: Vec<_> = (1..8).map(|number| of_variable(look(20, 12, 0, 0), number)).collect();
    let places: Vec<_> = (0..7).map(|word| [0, word, 0, word]).collect();
    let chapter: &[(u16, &[u8])] = &[(9, &[0, 1]), (2, b"\x08Chapter ")];
    let section: &[(u16, &[u8])] = &[(9, &[0, 2]), (5, &[0, 4]), (10, b"\x03\x01.\x02")];
    let figure: &[(u16, &[u8])] = &[(9, &[0, 7]), (10, b"\x03\x01-\x07")];
    let page: &[(u16, &[u8])] = &[(9, &[0, 14]), (5, &[0, 2])];
    let mut looks = looks.concat();
    let of_mark = with(looks[6 * 98..].to_vec(), 26, &[1, 0]);
    looks.truncate(6 * 98);
    looks.extend(of_mark);
    let resources = [
        (b"FRMT", runs(&places)),
        (b"FTAB", looks),
        (b"DSPL", list(&[(1, &[(9, &[0, 1]), (5, &[0, 2])])])),
        (
            b"VARI",
            list(&[
                (1, chapter),
                (1, section),
                (1, section),
                (1, chapter),
                (1, section),
                (1, figure),
                (2, page),
            ]),
        ),
        (b"STYL", with(vec![0; 58], 12, &[2])),
        (b"STNM", b"\0\x06\x05a \"b\"".to_vec()),
    ];
    let (document, losses) = read(text, &resources);
    assert_eq!(body(&document), ["Chapter 1 I.a I.b Chapter 2 II.a II-1 {PAGEREF \"a b\" \\h}"]);
    assert_eq!((losses.count(What::Field), losses.iter().count()), (6, 1));
}

#[test]
fn notes_and_marks() {
    let text = b"a\x1c b\x1c c\x1c\rd";
    let mut notes = Vec::new();
    for end in [1, 3] {
        let mut note = words(&[0, 0, 0, 0, 0, end]);
        note.resize(36, 0);
        notes.extend(note);
    }
    let marks = [
        words(&[0, 0, 1, 0, 0]),
        b"\x04here\0".to_vec(),
        words(&[0, 1, 0, 1, 0xffff]),
        b"\x04here\0".to_vec(),
    ];
    let resources =
        [(b"FNTX", b"\x1c\tone\r\x1c\ttwo\rlines\r".to_vec()), (b"FOOT", notes), (b"MARK", marks.concat())];
    let (document, losses) = read(text, &resources);
    assert_eq!(body(&document), ["a[0] <here>b[1] c", "d</here>"]);
    assert_eq!(
        document.notes.iter().map(|note| texts(&note.blocks)).collect::<Vec<_>>(),
        [vec!["#»one"], vec!["#»two", "lines"]]
    );
    assert_eq!((losses.count(What::Note), losses.iter().count()), (1, 1));
    // The newer form of marks.
    let places = words(&[0, 5, 0, 6]);
    let marks = list(&[(1, &[]), (1, &[(1, &[0, 1]), (100, b"\x03new")])]);
    let head = words(&[2, 16, 0, 0, 0x7fff, 0xffff, 0, 1, 3, 12, 0, 8, 0x7fff, 0xffff]);
    let marks = [&marks[..16], &head, &places, &[0, 0], &marks[32..]].concat();
    assert_eq!(body(&whole(b"some words", &[(b"MRK7", marks)])), ["some <new>w</new>ords"]);
}

#[test]
fn pictures() {
    let text = b"a \x01 b\rc\r";
    let shown = with(look(0xff01, 0, 0, 0), 0, &[3000]);
    let shown = with(shown, 90, &[5, 6, 45, 66]);
    let placed = words(&[0, 1, 0, 30, 50, 90, 3000]);
    let resources = [
        (b"FRMT", runs(&[[0, 0, 0, 0], [0, 1, 0, 1], [0, 1, 1, 0]])),
        (b"FTAB", [look(20, 12, 0, 0), shown].concat()),
        (b"PICT", picture(80, 120)),
        (b"PICD", placed),
    ];
    let (document, losses) = read(text, &resources);
    assert_eq!(body(&document), ["a * b", "*", "c"]);
    assert_eq!((losses.count(What::Picture), losses.iter().count()), (1, 1));
    assert_eq!((document.pictures.len(), document.pictures[0].kind), (1, PictureKind::Pict));
    let all = paragraphs(&document.sections[0].blocks);
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Picture(picture) => (picture.width, picture.height),
        other => panic!("{other:?}"),
    };
    let points = |a, b| (Some(Length::points(a)), Some(Length::points(b)));
    assert_eq!(of(&all[0].inlines[1]), points(60, 40));
    assert_eq!((of(&all[1].inlines[0]), all[1].props.left), (points(60, 50), Some(Length::points(30))));
    // One that is not there.
    let losses = read(b"a \x01 b", &resources[..2]).1;
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::Picture, How::Dropped)]
    );
}
