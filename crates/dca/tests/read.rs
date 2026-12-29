//! What a document has of a file, from files made here field by field.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_dca::{File, is_dca, open};
use docmeleon_text::{
    Alignment, Block, Break, Document, FieldKind, Inline, InlineKind, LineSpacing, NumberKind, Paragraph,
    Position, Section, SectionStart, Strike, TabKind, Underline,
};

/// The byte of a letter in code page 500.
fn letter(letter: char) -> u8 {
    const ROWS: [(u8, &str); 13] = [
        (0x40, " "),
        (0x4a, "[.<(+!&"),
        (0x5a, "]$*);^-/"),
        (0x6b, ",%_>?"),
        (0x7a, ":#@'=\""),
        (0x81, "abcdefghi"),
        (0x91, "jklmnopqr"),
        (0xa2, "stuvwxyz"),
        (0xc1, "ABCDEFGHI"),
        (0xd1, "JKLMNOPQR"),
        (0xe0, "\\"),
        (0xe2, "STUVWXYZ"),
        (0xf0, "0123456789"),
    ];
    ROWS.iter().find_map(|(first, row)| Some(first + row.find(letter)? as u8)).expect("a letter of the test")
}

/// The bytes that hexadecimal figures stand for.
fn hex(figures: &str) -> Vec<u8> {
    let figures: Vec<_> = figures.chars().filter(|c| !c.is_whitespace()).collect();
    let pairs = figures.chunks(2).map(|pair| pair.iter().collect::<String>());
    pairs.map(|pair| u8::from_str_radix(&pair, 16).expect("figures")).collect()
}

/// A text: `|` is the end of a line that a program may move, a new line one that it may not, `»` a tab. Between `{` and `}` are
/// bytes, and between `‹` and `›` those of a longer code but for its length: its class, its type and more.
fn text(from: &str) -> Vec<u8> {
    let mut to = Vec::new();
    let mut rest = from.chars();
    while let Some(next) = rest.next() {
        match next {
            '|' => to.push(0x15),
            '\n' => to.push(0x06),
            '»' => to.push(0x05),
            '{' => to.extend(hex(&rest.by_ref().take_while(|&c| c != '}').collect::<String>())),
            '‹' => {
                let code = hex(&rest.by_ref().take_while(|&c| c != '›').collect::<String>());
                to.extend([0x2b, code[0], code.len() as u8]);
                to.extend(&code[1..]);
            }
            _ => to.push(letter(next)),
        }
    }
    to
}

fn field(kind: u16, content: &[u8]) -> Vec<u8> {
    let length = (content.len() + 5) as u16;
    [&length.to_be_bytes()[..], &kind.to_be_bytes(), &[0], content].concat()
}

/// Lines of thirty letters of a tenth of an inch, an inch from the left of the paper.
const LINES: &str = "0000 000b 0090 01 0151 01f4 05a0 1680 00f0 02 01 00 04 00 64 01 04";
/// Tabs to the letters 6, 11 (its point), 21 (the middle) and 31 (the end).
const TABS: &str = "0000 000006 01000b 030015 04001f";
/// The paper is of 8.5 by 11 inches. The first line is line 7 or, on later pages, line 5; the last is line 60.
const PAGE: &str = "0000 0000 2fd0 3de0 0690 04b0 3840";

fn format(kind: u16, more: &[u8]) -> Vec<u8> {
    let parts =
        [field(0xe507, &hex(PAGE)), field(0xe601, &hex(LINES)), field(0xe602, &hex(TABS)), more.to_vec()];
    field(kind, &parts.concat())
}

/// The start of a file: its table of letters, the first number of the units for notes and the first format.
fn head() -> Vec<u8> {
    let about = hex("0151 01f4 0000000000000000000000000000 02ffff f9f0f0f0f0f0 00");
    [field(0xe103, b""), field(0xe205, &about), field(0xe103, b""), format(0xe201, b"")].concat()
}

/// A unit of text, with a name of six figures.
fn unit(name: u32, from: &str) -> Vec<u8> {
    let name: Vec<u8> = format!("{name:06}").chars().map(letter).collect();
    [field(0xe104, &name), field(0xe807, &text(from))].concat()
}

fn end() -> Vec<u8> {
    [field(0xe106, b""), field(0xe807, &[0x0c])].concat()
}

fn read(from: &[u8]) -> (Document, Losses) {
    open(from, &Limits::default()).expect("a file")
}

fn of(from: &str) -> (Document, Losses) {
    read(&[head(), unit(100, from), end()].concat())
}

/// The document of a text of which nothing is lost.
fn whole(from: &str) -> Document {
    let (document, losses) = of(from);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// What is lost of a text.
fn lost(from: &str) -> Vec<(What, How)> {
    of(from).1.iter().map(|loss| (loss.what, loss.how)).collect()
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let mut all = Vec::new();
    for block in blocks {
        let Block::Paragraph(paragraph) = block else { panic!("a table") };
        all.push(paragraph);
    }
    all
}

/// The text of inlines: `»` is a tab, `/` the end of a line, `^` a note or its number, and a field stands between brackets.
fn shown(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Break(Break::Column) => "‖".into(),
        InlineKind::Note(_) | InlineKind::NoteNumber => "^".into(),
        InlineKind::Field(field) => {
            let kind = match &field.kind {
                FieldKind::Word(word) => word.clone(),
                kind => format!("{kind:?}"),
            };
            format!("[{kind}{}{}]", if field.result.is_empty() { "" } else { "=" }, shown(&field.result))
        }
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| shown(&paragraph.inlines)).collect()
}

/// The texts of the paragraphs of a text of which nothing is lost.
fn made(from: &str) -> Vec<String> {
    texts(&whole(from).sections[0].blocks)
}

/// The only paragraph of a text.
fn one(from: &str) -> Paragraph {
    let document = whole(from);
    let all = paragraphs(&document.sections[0].blocks);
    let [one] = all.as_slice() else { panic!("{} paragraphs", all.len()) };
    (*one).clone()
}

/// The width of so many letters.
fn letters(count: i64) -> Length {
    Length::twips(144 * count)
}

fn band(band: &Option<Vec<Block>>) -> Option<Vec<String>> {
    band.as_deref().map(texts)
}

#[test]
fn only_its_own_files() {
    let file = [head(), unit(100, "text"), end()].concat();
    assert!(is_dca(&file));
    let parsed = File::parse(&file).expect("a file");
    assert_eq!(parsed.to_bytes(), file);
    assert!(!parsed.is_damaged());
    let kinds: Vec<_> = parsed.fields().map(|field| u16::from_be_bytes(field.kind)).collect();
    assert_eq!(kinds, [0xe103, 0xe205, 0xe103, 0xe201, 0xe104, 0xe807, 0xe106, 0xe807]);
    // A last block can be filled up.
    assert!(!File::parse(&[&file[..], &[0; 90]].concat()).expect("a file").is_damaged());
    for other in [&b""[..], b"\x00\x05\xe1\x03", b"\x00\x05\xe1\x03\x00", &file[5..], b"text"] {
        assert!(!is_dca(other), "{other:?}");
        assert_eq!(open(other, &Limits::default()).err(), Some(Error::NotThisFormat));
    }
    // One that stops too soon has the text up to there.
    let (document, losses) = read(&file[..file.len() - 12]);
    assert_eq!(texts(&document.sections[0].blocks), ["tex"]);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Damage]);
}

#[test]
fn lines_that_a_program_ended_go_on() {
    let lines = "The first line of a paragraph |goes on in the next one, and so|does this.\nAnother.\n";
    assert_eq!(
        made(lines),
        ["The first line of a paragraph goes on in the next one, and so does this.", "Another."]
    );
    // A word can be parted, by a hyphen that is only there for that or by another.
    assert_eq!(
        made("This paragraph has a word par{ca}|ted at a hyphen."),
        ["This paragraph has a word par\u{ad}ted at a hyphen."]
    );
    assert_eq!(made("This paragraph has a first-|class word."), ["This paragraph has a first-class word."]);
    // One is the end of a paragraph before a space, a tab or another end.
    assert_eq!(
        made("The first line of a paragraph| and more||»tab\n"),
        ["The first line of a paragraph", " and more", "", "»tab"]
    );
    // It is there if the text is not to be moved.
    let lines = LINES.replace("00f0 02 01", "00f0 02 00");
    assert_eq!(
        made(&format!("‹d4 05 {lines}›The first line of a paragraph|goes on.")),
        ["The first line of a paragraph", "goes on."]
    );
    // The text goes on in the next unit.
    let units = [unit(100, "The first line of a paragraph |"), unit(200, "goes on.{0c}")].concat();
    assert_eq!(
        texts(&read(&[head(), units, end()].concat()).0.sections[0].blocks),
        ["The first line of a paragraph goes on."]
    );
}

#[test]
fn lines_that_had_room_for_more() {
    assert_eq!(made("Two words|on a line."), ["Two words/on a line."]);
    // A line of a table, however long it is.
    assert_eq!(
        made("one             and        three|four            and         five"),
        ["one             and        three/four            and         five"]
    );
    // All lines were made shorter than they had to be: they are full all the same.
    assert_eq!(
        made("These lines are|all shorter|than they had|to be."),
        ["These lines are all shorter than they had to be."]
    );
    // A rest of a line that was parted without regard to words.
    assert_eq!(
        made("A line that was parted in a wo|rd |and goes on."),
        ["A line that was parted in a wo rd and goes on."]
    );
}

#[test]
fn looks() {
    let looks = |from: &str| {
        let paragraph = one(from);
        let mut all = Vec::new();
        for inline in &paragraph.inlines {
            let InlineKind::Text(text) = &inline.kind else { panic!("{inline:?}") };
            all.push((text.clone(), inline.props.clone()));
        }
        all
    };
    let of = |from: &str| looks(from).swap_remove(1);
    let (text, props) = of("a ‹d1 8a›bold‹d1 8e› word");
    assert_eq!((text.as_str(), props.bold), ("bold", Some(true)));
    assert_eq!(of("a ‹d4 0a 01 00›line‹d4 0e› below").1.underline, Some(Underline::Single));
    assert_eq!(of("a ‹d4 0a 02 00›line‹d4 0e› below").1.underline, Some(Underline::Double));
    assert_eq!(of("a ‹d4 0a 01 01›line‹d4 0e› below").1.underline, Some(Underline::Words));
    assert_eq!(of("a ‹d4 72 0000000060›line‹d4 76› through").1.strike, Some(Strike::Single));
    assert_eq!(lost("a ‹d4 72 0000000061›line‹d4 76› through"), [(What::CharacterFormat, How::Approximated)]);
    assert_eq!(of("a{09}b{38}c").1.position, Some(Position::Super));
    assert_eq!(of("a{38}b{09}c").1.position, Some(Position::Sub));
    assert_eq!(of("a‹d1 75 0401 ff02›b").1.color, Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))));
    // The word before a code, and what is printed over other letters.
    let (text, props) = of("one two{23} three");
    assert_eq!((text.as_str(), props.underline), ("two", Some(Underline::Single)));
    let (text, props) = of("one two{16 16 16}___ three");
    assert_eq!((text.as_str(), props.underline), ("two", Some(Underline::Single)));
    assert_eq!(lost("o{16}\""), [(What::Character, How::Approximated)]);
    // A font is known by its number. How many of its letters go in an inch says how large it is.
    let (_, props) = of("a ‹d1 05 0055 0078 01›b‹d4 13›c");
    assert_eq!((props.font.as_deref(), props.size), (None, Some(Length::points(10))));
    let (_, props) = of("a ‹d1 05 009b 0078 02›b‹d4 13›c");
    assert_eq!((props.bold, props.italic, props.size), (Some(true), Some(true), None));
    assert_eq!(lost("‹d1 05 fff0 0078 01›b"), [(What::Font, How::Replaced)]);
    let document = whole("text");
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(document.fonts.len(), 1);
}

#[test]
fn letters_of_other_tables() {
    // The same byte in the tables 500 and 37, and one letter of the table with signs.
    assert_eq!(made("{4a}‹d1 01 0000 0025›{4a}‹d1 01 0000 0000›{4a}"), ["[¢["]);
    assert_eq!(made("a‹d1 15 0103 b5›b"), ["a₅b"]);
    assert_eq!(made("a{41}b‹d1 01 0000 0100›{e1}c{ff}d"), ["a\u{a0}b\u{2007}cd"]);
    assert_eq!(lost("‹d1 01 0000 0999›{4a}"), [(What::Character, How::Replaced); 1]);
}

#[test]
fn tabs_and_indents() {
    let paragraph = one("a»b»1.5»c»d");
    assert_eq!(shown(&paragraph.inlines), "a»b»1.5»c»d");
    let stops = paragraph.props.tabs.expect("tabs");
    let stops: Vec<_> = stops.iter().map(|stop| (stop.position, stop.kind)).collect();
    let (left, point, middle, right) = (TabKind::Left, TabKind::Decimal, TabKind::Center, TabKind::Right);
    assert_eq!(
        stops,
        [(letters(5), left), (letters(10), point), (letters(20), middle), (letters(30), right)]
    );
    // In parts of an inch, and with nothing that says how they are counted.
    let stops = |from: &str| {
        let tabs = one(from).props.tabs.expect("tabs");
        tabs.iter().map(|stop| stop.position).collect::<Vec<_>>()
    };
    assert_eq!(stops("‹d2 01 0001 000120›a»b"), [Length::twips(288)]);
    assert_eq!(stops("‹d2 01 00 000004›a»b"), [letters(3)]);

    // The lines of a paragraph start where a tab went, up to its end.
    let document = whole("{39}The first|line.\nmore");
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!((all[0].props.left, all[0].props.first_line), (Some(letters(5)), None));
    assert_eq!(all[1].props.left, None);
    // A number before it.
    let paragraph = one("{39 16 16 16}1.{39}The first line of an item|goes on.");
    assert_eq!(shown(&paragraph.inlines), "1.»The first line of an item goes on.");
    assert_eq!((paragraph.props.left, paragraph.props.first_line), (Some(letters(5)), Some(letters(-3))));
}

#[test]
fn text_at_a_place_of_its_own() {
    let props = one("‹d4 0f 01›middle").props;
    assert_eq!(props.alignment, Some(Alignment::Center));
    assert_eq!(one("‹d4 0f 02›end").props.alignment, Some(Alignment::Right));
    let paragraph = one("     ‹d4 0b 03›middle");
    assert_eq!(shown(&paragraph.inlines), "»middle");
    let stops = paragraph.props.tabs.expect("tabs");
    assert_eq!(
        stops.iter().map(|stop| (stop.position, stop.kind)).collect::<Vec<_>>(),
        [(letters(5), TabKind::Center)]
    );
    assert_eq!(one("‹d4 0b 04 001f›end").props.tabs.expect("tabs")[0].position, letters(30));
    assert_eq!(lost("too long‹d4 0b 03 0002›middle"), [(What::ParagraphFormat, How::Dropped)]);
}

#[test]
fn lines_of_another_kind() {
    // From an inch and a half to three inches, one and a half times as far apart, at the right.
    let lines = "0000 000b 0090 01 0151 01f4 0870 10e0 00f0 03 01 00 04 00 64 02 04";
    let document = whole(&format!("\none\n‹d4 02›‹d4 05 {lines}›‹d4 06›two|‹d4 04›three"));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(texts(&document.sections[0].blocks), ["", "one", "two", "three"]);
    assert_eq!(all[1].props, all[3].props);
    assert_eq!(document.default_paras.line_spacing, Some(LineSpacing::Exactly(Length::points(12))));
    let props = &all[2].props;
    assert_eq!((props.left, props.right), (Some(Length::twips(720)), Some(Length::twips(1440))));
    assert_eq!(props.line_spacing, Some(LineSpacing::Exactly(Length::points(18))));
    assert_eq!(props.alignment, Some(Alignment::Right));
    // Letters that are higher than the line.
    let spacing = one("‹d1 05 00f5 0120 01›large").props.line_spacing;
    assert_eq!(spacing, Some(LineSpacing::AtLeast(Length::points(12))));
    // Lines that are left free, lines that stay together, a new page and a line beside another.
    let document = whole("one‹d8 97 0002›two\n‹d4 62›three\n‹d4 66›four{3a}five");
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all[1].props.above, Some(Length::points(24)));
    let kept: Vec<_> = all.iter().map(|paragraph| paragraph.props.keep_with_next).collect();
    assert_eq!(kept, [None, None, Some(true), None, None]);
    assert_eq!(all[4].props.page_break_before, Some(true));
    let document = whole("one{25}two");
    assert_eq!(paragraphs(&document.sections[0].blocks)[1].props.first_line, Some(letters(3)));
    assert_eq!(made("one{25 0d}two"), ["one", "two"]);
}

#[test]
fn pages() {
    let document = whole("text");
    let [Section { page, first_page, .. }] = document.sections.as_slice() else { panic!("one section") };
    assert_eq!((page.width, page.height), (Length::twips(12_240), Length::twips(15_840)));
    // The place of a line is that of its foot.
    let margins = page.margins;
    assert_eq!((margins.top, margins.bottom), (Length::twips(960), Length::twips(1440)));
    // There is a trifle more room at the right than a line needs.
    assert_eq!((margins.left, margins.right), (Length::twips(1440), Length::twips(12_240 - 5780)));
    assert_eq!(*first_page, None);
    // The first page begins two lines lower.
    assert_eq!(paragraphs(&document.sections[0].blocks)[0].props.above, Some(Length::points(24)));

    // Another format from the second unit on, with numbers of its own, and back.
    let numbers = field(0xe508, &hex("0009 0001 01"));
    let units = [unit(100, "one"), format(0xe204, &numbers), field(0xe807, &text("two")), unit(300, "three")];
    let document = read(&[head(), units.concat(), field(0xe301, b""), unit(400, "four"), end()].concat()).0;
    let all: Vec<_> = document.sections.iter().map(|section| texts(&section.blocks)).collect();
    assert_eq!(all, [vec!["one".to_owned()], vec!["twothree".to_owned()], vec!["four".to_owned()]]);
    let numbers: Vec<_> =
        document.sections.iter().map(|section| (section.first_page, section.page_numbers)).collect();
    let (plain, roman) = (NumberKind::Decimal, NumberKind::UpperRoman);
    assert_eq!(numbers, [(None, plain), (Some(9), roman), (None, plain)]);
}

#[test]
fn headers_and_footers() {
    // From the second page on, for all pages; and another for odd ones and for even ones.
    let header = [field(0xe501, &hex("01 0168")), field(0xe801, &text("on ‹d4 47›\nall"))].concat();
    let footer =
        [field(0xe504, &hex("00 3b10")), field(0xe805, &text("odd")), field(0xe806, &text("even"))].concat();
    let bands = [header, footer].concat();
    let document = read(&[head(), bands.clone(), unit(100, "one"), end()].concat()).0;
    let section = &document.sections[0];
    assert!(document.even_pages_differ && section.first_page_differs);
    let all = Some(vec!["on [PageNumber]".to_owned(), "all".to_owned()]);
    let line = |text: &str| Some(vec![text.to_owned()]);
    let headers = &section.headers;
    assert_eq!((band(&headers.other), band(&headers.first), band(&headers.even)), (all.clone(), None, all));
    let footers = &section.footers;
    assert_eq!(
        (band(&footers.other), band(&footers.first), band(&footers.even)),
        (line("odd"), line("odd"), line("even"))
    );
    assert_eq!(section.page.header, Length::twips(0x168 - 240));
    assert_eq!(section.page.footer, Length::twips(15_840 - 0x3b10));
    // A format of its own has none, also where the one before has them.
    let units = [unit(100, "one"), format(0xe204, b""), field(0xe807, &text("two"))].concat();
    let document = read(&[head(), bands, units, end()].concat()).0;
    let headers = &document.sections[1].headers;
    assert_eq!((band(&headers.other), band(&headers.first)), (line(""), None));
}

/// The code for a note whose text is in a unit, with what it says of its number.
fn note(unit: u32, number: &str) -> String {
    let name: String = unit.to_string().chars().map(|figure| format!("f{figure}")).collect();
    let number =
        if number.is_empty() { String::new() } else { format!("{:02x} 05 {number}", 2 + number.len() / 2) };
    format!("‹d9 85 {number} 0e 08 2b d9 0a 82 08 04 {name}›")
}

#[test]
fn notes() {
    // By itself, from another number on, and with a mark of its own.
    let from = format!(
        "a{} b{} c{} d{}.",
        note(900_000, ""),
        note(900_001, "02f7"),
        note(900_002, ""),
        note(900_000, "035c")
    );
    let units = [
        unit(100, &from),
        unit(900_000, "First.|"),
        unit(900_001, "Sec‹d1 8a›ond.\n"),
        unit(900_002, "Third."),
    ];
    let (document, losses) = read(&[head(), units.concat(), end()].concat());
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(texts(&document.sections[0].blocks), ["a^ b^ c^ d^."]);
    let notes: Vec<_> =
        document.notes.iter().map(|note| (note.mark.as_deref(), texts(&note.blocks).join("/"))).collect();
    let wanted = [(None, "^First."), (Some("7"), "^Second."), (Some("8"), "^Third."), (Some("*"), "^First.")];
    assert_eq!(notes, wanted.map(|(mark, text)| (mark, text.to_owned())));
    assert_eq!(document.footnotes.start, 1);
    // Nothing says what the text is.
    assert_eq!(lost(&note(900_007, "")), [(What::Note, How::Dropped)]);
}

#[test]
fn text_that_a_program_made_of_notes() {
    let from = format!("One{} line.\n‹d8 6a 80 01›^ First.|‹d8 6e 01›|More.", note(900_000, "02f5"));
    let document = read(&[head(), unit(100, &from), unit(900_000, "First."), end()].concat()).0;
    assert_eq!(texts(&document.sections[0].blocks), ["One^ line.", "More."]);
    // The first number is one of its own.
    assert_eq!((document.footnotes.start, document.notes[0].mark.as_deref()), (5, None));
}

#[test]
fn fields() {
    assert_eq!(made("page ‹d4 47› at ‹d9 89›"), ["page [PageNumber] at [Time]"]);
    assert_eq!(made("‹d8 92 00›, ‹d8 92 00 01›"), ["[FILENAME], [SUBJECT]"]);
    assert_eq!(made("‹d9 88 0303 01 0304 02 0305 60 0306 60›"), ["[DATE \\@ \"yy-MM-dd\"]"]);
    assert_eq!(made("‹d9 88 0303 03 0304 01 0405 4b40 0306 40›"), ["[DATE \\@ \"d. MMMM yyyy\"]"]);
    // A name in a letter, and what it was the last time.
    assert_eq!(
        made("Dear ‹d3 12 d5 c1 d4 c5 40 40›‹d8 6a 00 f0›Somebody‹d8 6e f0›,"),
        ["Dear [MERGEFIELD NAME=Somebody],"]
    );
    assert_eq!(made("‹d3 07 0301 00 0602 03 c1 40 c2›"), ["[MERGEFIELD \"A B\"]"]);
    // The numbers of a list are letters.
    let number = "‹d9 87 0303 01 0306 4b›";
    let from = format!("{number}one\n{number}two\n‹d9 87 0503 020001 0306 5d›three");
    assert_eq!(made(&from), ["1. one", "2. two", "1) three"]);
    let level = one("‹d9 6a 0305 02›Heading").props.outline_level;
    assert_eq!(level, Some(2));
    // What is not there.
    let dropped = [(What::Field, How::Dropped)];
    for code in ["{2f}", "‹d3 02 00›", "‹d4 90 c1 c2›", "‹d9 6b 00›", "‹d9 81 00›"] {
        assert_eq!(lost(&format!("a{code}b")), dropped, "{code}");
    }
    assert_eq!(lost("a‹d9 80 00›b"), [(What::Object, How::Dropped)]);
    assert_eq!(lost("a‹de ad›b{04}"), [(What::Unknown, How::Dropped)]);
}

#[test]
fn a_remark_is_hidden() {
    let (document, losses) = of("‹d3 08›Look at this.\ntext");
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all[0].inlines[0].props.hidden, Some(true));
    assert_eq!(all[1].inlines[0].props.hidden, None);
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::Comment, How::Approximated)]
    );
}

#[test]
fn columns() {
    // Two with a gap of three letters, and one that is wider than the other.
    let document = whole(
        "above\n‹d8 50 0302 02 0403 01b0›One\n‹d8 51›two\n‹d8 50 0302 02 0403 0090 1105 000000 0000 07e0 0000 0000 0870 0000›x\n‹d8 50 0302 01›below",
    );
    let sections = &document.sections;
    let all: Vec<_> = sections.iter().map(|section| texts(&section.blocks).join("/")).collect();
    assert_eq!(all, ["above", "One/‖two", "x", "below"]);
    assert_eq!(sections.iter().map(|s| s.start).collect::<Vec<_>>()[1..], [SectionStart::Continuous; 3]);
    let columns: Vec<_> =
        sections.iter().map(|section| (section.columns.count, section.columns.gap)).collect();
    assert_eq!(columns[1..3], [(2, letters(3)), (2, letters(1))]);
    let widths: Vec<_> = sections[2].columns.uneven.iter().map(|column| (column.width, column.gap)).collect();
    assert_eq!(widths, [(letters(14), letters(1)), (letters(15), Length::ZERO)]);
    assert_eq!(columns[3].0, 1);
}
