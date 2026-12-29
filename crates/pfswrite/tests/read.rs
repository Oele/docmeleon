//! What a document has of a file, from files made here line by line.

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_pfswrite::{Edition, File, is_pfswrite, open};
use docmeleon_text::{
    Alignment, Block, Document, FieldKind, Inline, InlineKind, LineSpacing, Paragraph, Position, Underline,
};

/// A file of the first family: thirty-one letters on a line, from the eleventh column on, and pages of 66 lines.
fn file(name: &[u8; 6], text: &[u8]) -> Vec<u8> {
    let mut data = vec![0; 0x400];
    let mut put = |at: usize, bytes: &[u8]| data[at..at + bytes.len()].copy_from_slice(bytes);
    let len = u16::try_from(text.len() + 2).expect("a short text").to_le_bytes();
    put(0, &[66, 0, 6, 0, 5, 0, 0, 0, len[0], len[1], 10, 0, 40, 0]);
    put(0x280, b"\x06");
    put(0x281, name);
    put(0x288, b"\x042.00");
    data.push(0x0c);
    data.extend(text);
    data.push(0x0e);
    data
}

/// One of First Choice: `3 ` or two spaces for its version, and as many letters on a line.
fn choice(version: &[u8; 2], text: &[u8]) -> Vec<u8> {
    let mut data = vec![0; 0x200];
    let mut put = |at: usize, bytes: &[u8]| data[at..at + bytes.len()].copy_from_slice(bytes);
    let len = u16::try_from(text.len()).expect("a short text").to_le_bytes();
    put(0, &[10, 0, 40, 0, len[0], len[1], 0, 0, 12]);
    put(9, b"GERBILDOC");
    put(18, version);
    put(20, &[b' ', 0, 6, 0, 6, 0, 66]);
    put(0x164, b"CC");
    data.extend(text);
    data.push(0x0e);
    data.resize(data.len().next_multiple_of(0x200), 0);
    data
}

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).expect("a file of the family")
}

/// The document of a file of which nothing is lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let mut all = Vec::new();
    for block in blocks {
        let Block::Paragraph(paragraph) = block else { panic!("a table") };
        all.push(paragraph);
    }
    all
}

/// The text of inlines, with `#` for the number of a page.
fn text(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| text(&paragraph.inlines)).collect()
}

/// The texts of the paragraphs of a file.
fn made(data: &[u8]) -> Vec<String> {
    texts(&whole(data).sections[0].blocks)
}

fn professional(text: &[u8]) -> Vec<u8> {
    file(b"TYPE 4", text)
}

/// The width of so many letters.
fn letters(count: i64) -> Option<Length> {
    Some(Length::points(72).scaled(count, 10))
}

/// The letters of a text, each with its look.
fn looking(text: &[u8], look: u8) -> Vec<u8> {
    text.iter().flat_map(|byte| [byte | 0x80, 0x80 | look]).collect()
}

#[test]
fn only_its_own_files() {
    for (name, edition) in [
        (b"WRD PC", Edition::Write),
        (b"IBM   ", Edition::WritingAssistant),
        (b"TYPE 2", Edition::Professional(2)),
        (b"TYPE 4", Edition::Professional(4)),
        (b"TYPE 5", Edition::Fine),
    ] {
        let data = file(name, b"\x01text");
        assert!(is_pfswrite(&data));
        let parsed = File::parse(&data).expect("a file");
        assert_eq!(parsed.edition(), edition);
        assert_eq!(parsed.to_bytes(), data);
        assert_eq!(File::parse(&data[..0x400]), Err(Error::NotThisFormat));
    }
    assert_eq!(File::parse(&choice(b"  ", b"a")).expect("a file").edition(), Edition::Choice);
    assert_eq!(File::parse(&choice(b"3 ", b"\x80a")).expect("a file").edition(), Edition::Choice3);

    let mut data = professional(b"\x01text");
    for (at, byte) in [(0x280, 5), (0x284, b'F'), (0x289, b'x'), (0x400, b' ')] {
        let before = std::mem::replace(&mut data[at], byte);
        assert_eq!(File::parse(&data), Err(Error::NotThisFormat), "{at:x}");
        data[at] = before;
    }
    assert_eq!(File::parse(b""), Err(Error::NotThisFormat));
    assert_eq!(File::parse(&choice(b"3 ", b"")[..40]), Err(Error::NotThisFormat));
    let mut database = choice(b"3 ", b"");
    database[16..20].copy_from_slice(b"B3  ");
    assert!(is_pfswrite(&database));
    assert_eq!(File::parse(&database), Err(Error::NoText));
}

#[test]
fn a_line_says_who_ended_it() {
    // The byte is before the line: 0 for the program, 1 for the writer.
    let text = b"\x00The first line of a paragraph\x00goes on in the one that is here\x01and ends.\x01Another.\x00 \x01More";
    assert_eq!(
        made(&professional(text)),
        ["The first line of a paragraph goes on in the one that is here and ends.", "Another.", "", "More"]
    );
    // One that the writer ended stays, also if it is full.
    assert_eq!(
        made(&professional(b"\x01The first line of a paragraph\x01and another line\x00of the program that goes on in\x01a third")),
        ["The first line of a paragraph", "and another line", "of the program that goes on in a third"]
    );
    // There was much room, or the letters are in columns.
    assert_eq!(made(&professional(b"\x00Name\x00Street\x01Town")), ["Name", "Street", "Town"]);
    assert_eq!(made(&professional(b"\x00one     two  three\x00four    five six")).len(), 2);
    // A word of the writer's with a hyphen at the end of a line.
    assert_eq!(
        made(&professional(b"\x00This line ends in a half-\x01finished word")),
        ["This line ends in a half-finished word"]
    );
    assert_eq!(
        made(&professional(b"\x00This line ends in a dash, or -\x01-half")),
        ["This line ends in a dash, or --half"]
    );
    assert_eq!(
        made(&professional(b"\x00This line ends in the dash --\x01all")),
        ["This line ends in the dash -- all"]
    );
}

#[test]
fn lines_that_do_not_say_who_ended_them() {
    let text = b"\rThe first line of a paragraph\rgoes on in the one that is nex\rto it.\r \rShort\rlines";
    let joined =
        ["The first line of a paragraph goes on in the one that is nex to it.", "", "Short", "lines"];
    for name in [b"WRD PC", b"IBM   ", b"TYPE 2"] {
        assert_eq!(made(&file(name, text)), joined);
    }
    // The same if all lines of a text say that the writer ended them: it came from another program.
    let text: Vec<u8> = text.iter().map(|&byte| if byte == b'\r' { 1 } else { byte }).collect();
    assert_eq!(made(&professional(&text)), joined);
    let ends: Vec<u8> = text[1..].iter().map(|&byte| if byte == 1 { 0x0c } else { byte }).collect();
    assert_eq!(made(&choice(b"  ", &ends)), joined);
    // A list, a line of a table, and one that is drawn.
    let list = b"\r- one that is as long as a line\r- another\r=============================\rwords and more words that go\r1234      567        1234567890\r5678";
    assert_eq!(made(&file(b"WRD PC", list)).len(), 6);
}

#[test]
fn first_choice() {
    // Up to version 2 the end of a line says who ended it.
    assert_eq!(
        made(&choice(b"  ", b"The first line of a paragraph\rgoes on.\x0cAnother.\x0c\x0cMore")),
        ["The first line of a paragraph goes on.", "Another.", "", "More"]
    );
    // From then on it is said at the start, with how the line stands.
    let text = b"\x80The first line of a paragraph\r\xe0\x81goes on.\r\xe0\x83     In the middle\r\x82Lines that are further apart\r\xe2\x81than others.\r";
    let document = whole(&choice(b"3 ", text));
    let blocks = &document.sections[0].blocks;
    assert_eq!(
        texts(blocks),
        [
            "The first line of a paragraph goes on.",
            "In the middle",
            "Lines that are further apart than others."
        ]
    );
    let all = paragraphs(blocks);
    assert_eq!((all[1].props.alignment, all[1].props.left), (Some(Alignment::Center), None));
    assert_eq!(all[0].props.line_spacing, None);
    assert_eq!(all[2].props.line_spacing, Some(LineSpacing::Exactly(Length::points(24))));

    // A line with a number, one that shows the ruler, and letters with looks.
    let text = b"\xe8\xc1\xe7\xc0\x80one\r\xcc\xc0\xc0\x800\xc2\x88\xc2\x88[\xc2\x88\xc2\x88T\xc2\x88\xc2\x88\xc2\x88\xc2\x88\xc2\x88\xc2\x88\xc2\x88\xc2\x88]\r\xe0\x81t\xf7\x81o \xe2\x82 30\xf8\x88 x\xb2\xc0\x84\r";
    let document = whole(&choice(b"3 ", text));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(text_of(&all), ["one", "two b 30° x2"]);
    assert_eq!((all[0].props.left, all[1].props.left), (None, letters(-7)));
    let looks: Vec<_> = all[1].inlines.iter().map(|inline| inline.props.clone()).collect();
    assert_eq!(looks[1].underline, Some(Underline::Single));
    assert_eq!(looks[3].bold, Some(true));
    assert_eq!(looks.last().expect("a look").position, Some(Position::Super));
}

fn text_of(all: &[&Paragraph]) -> Vec<String> {
    all.iter().map(|paragraph| text(&paragraph.inlines)).collect()
}

#[test]
fn looks() {
    let mut line = vec![1];
    for (at, look) in [1, 2, 4, 8, 0x10, 3].into_iter().enumerate() {
        line.extend(looking(&[b'a' + at as u8], look));
        line.push(b' ');
    }
    line.extend(b"b\x94\xc4");
    let document = whole(&professional(&line));
    let paragraph = paragraphs(&document.sections[0].blocks)[0];
    assert_eq!(text(&paragraph.inlines), "a b c d e f bö");
    let look = |at: usize| &paragraph.inlines[2 * at].props;
    assert_eq!(look(0).underline, Some(Underline::Single));
    assert_eq!(look(1).bold, Some(true));
    assert_eq!(look(2).italic, Some(true));
    assert_eq!(look(3).position, Some(Position::Super));
    assert_eq!(look(4).position, Some(Position::Sub));
    assert_eq!((look(5).underline, look(5).bold), (Some(Underline::Single), Some(true)));
    assert_eq!(paragraph.inlines.last().expect("a letter").props.italic, Some(true));
    assert_eq!(paragraph.inlines[1].props, Default::default());

    // The oldest programs had letters above 7f as they are.
    assert_eq!(made(&file(b"IBM   ", b"\r\xa8Qu\x82? \xc4\xc4\xc4\xf2\x82")), ["¿Qué? ───r"]);
    // A look that nobody knows.
    let (_, losses) = read(&professional(b"\x01\xe1\xa0"));
    assert_eq!(losses.count(What::CharacterFormat), 1);
}

#[test]
fn letters_of_windows() {
    assert_eq!(made(&professional(b"\x01M\xfc\xc0nchen \x93\xc0so\x94\xc0")), ["München “so”"]);
    assert_eq!(made(&professional(b"\x01M\x81\xc0nchen \xc4\xc0\xc4\xc0\xc4\xc0")), ["München ───"]);
}

#[test]
fn where_text_stands() {
    let document = whole(&professional(
        b"\x00   The first line is further to\x01the right.\x001. This one is an item, that\x01   goes on below its text.\x01     alone",
    ));
    let all = paragraphs(&document.sections[0].blocks);
    let places: Vec<_> = all.iter().map(|p| (p.props.left, p.props.first_line)).collect();
    assert_eq!(places, [(None, letters(3)), (letters(3), letters(-3)), (letters(5), None)]);
    let page = &document.sections[0].page;
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    assert_eq!((page.margins.top, page.margins.bottom), (Length::points(72), Length::points(60)));
    assert_eq!(Some(page.margins.left), letters(10));

    // A ruler holds for the lines after it. The one before comes along, so that the text can be read backwards.
    let ruler = |left: u8, right: u8| [7, 10, 1, left, right, 1, 0, 15, 10, 7];
    let fine = [7, 13, 1, 0, 100, 0, 150, 1, 0, 0, 150, 13, 7];
    let text = [
        &b"\x07\x07\x00\x00\x00\x07\x07"[..],
        &ruler(10, 40),
        b"\x01one",
        &ruler(10, 40),
        &ruler(15, 35),
        b"\x01two",
    ]
    .concat();
    let document = whole(&professional(&text));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(text_of(&all), ["one", "two"]);
    assert_eq!((all[0].props.left, all[0].props.right), (None, None));
    assert_eq!((all[1].props.left, all[1].props.right), (letters(5), letters(5)));

    // The later program counts in hundredths of an inch, and has one more byte before each line.
    let text = [&b"\x07\x0a\x00\x00\x00\x00\x00\x0c\x0a\x07"[..], &fine, b"\x01@one\x01@two"].concat();
    let document = whole(&file(b"TYPE 5", &text));
    assert_eq!(texts(&document.sections[0].blocks), ["one", "two"]);
    assert_eq!(Some(document.sections[0].page.margins.left), letters(10));
}

#[test]
fn lines_twice_as_far_apart() {
    let document = whole(&professional(
        b"\x01Title\x02The first line of a paragraph\x03 \x03goes on.\x03 \x01One\x01 \x01Two",
    ));
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["Title", "The first line of a paragraph goes on.", "One", "", "Two"]);
    let spacing: Vec<_> = paragraphs(blocks).iter().map(|p| p.props.line_spacing.is_some()).collect();
    assert_eq!(spacing, [false, true, false, false, false]);
}

/// A file with something in its header and its footer, two lines in each.
fn with_bands(name: &[u8; 6], bands: [&[u8]; 4]) -> Vec<u8> {
    let mut data = file(name, b"\rtext");
    for (at, band) in [0x149, 0x193, 0x1e5, 0x22f].into_iter().zip(bands) {
        data[at..at + band.len()].copy_from_slice(band);
    }
    data
}

fn bands(document: &Document) -> [Option<Vec<String>>; 2] {
    let section = &document.sections[0];
    [&section.headers, &section.footers].map(|bands| bands.other.as_deref().map(texts))
}

#[test]
fn headers_and_footers() {
    let document = whole(&with_bands(b"TYPE 4", [b"Title   ", b"- *3* -", b"", b"Version 2.1"]));
    assert_eq!(
        bands(&document),
        [Some(vec!["Title".into(), "- # -".into()]), Some(vec!["".into(), "Version 2.1".into()])]
    );
    assert_eq!(document.sections[0].first_page, Some(3));
    let header = document.sections[0].headers.other.as_deref().expect("a header");
    assert_eq!(paragraphs(header)[0].props.alignment, Some(Alignment::Center));
    // Two lines in the middle of six, and of five.
    let page = &document.sections[0].page;
    assert_eq!((page.header, page.footer), (Length::points(24), Length::points(18)));

    let document = whole(&with_bands(b"TYPE 3", [b"*1* Title", b"", b"- *1* -", b""]));
    assert_eq!(bands(&document), [Some(vec!["# Title".into()]), Some(vec!["- # -".into()])]);

    // The old programs have a byte at the end, and take the last number of the footer for that of the page.
    let document = whole(&with_bands(b"WRD PC", [b"Part 7   \x01", b"", b"1985, Page 1  \x01", b""]));
    assert_eq!(bands(&document), [Some(vec!["Part 7".into()]), Some(vec!["1985, Page #".into()])]);
    assert_eq!(document.sections[0].first_page, None);
    // Without it, that is what happened to be in memory.
    let document = whole(&with_bands(b"IBM   ", [b"\xcc\x00\x01", b"", b"a\x02b\x01", b"text"]));
    assert_eq!(bands(&document), [None, None]);

    let mut data = choice(b"  ", b"text");
    for (at, band) in [(0x1c, &b"\x05Title"[..]), (0x112, b"\x08Page *1*"), (0x164, b"RL")] {
        data[at..at + band.len()].copy_from_slice(band);
    }
    let document = whole(&data);
    assert_eq!(bands(&document), [Some(vec!["Title".into()]), Some(vec!["".into(), "Page #".into()])]);
    let header = document.sections[0].headers.other.as_deref().expect("a header");
    assert_eq!(paragraphs(header)[0].props.alignment, Some(Alignment::Right));
}

#[test]
fn commands_between_stars() {
    let (document, losses) = read(&professional(
        b"\x01one\x01*NEW PAGE*\x01two\x01  *n*\x01*n*\x01three *p 27,52*very*PRINTER 27, 53* long\x01*NAME* and *P x*\x01*JOIN list*\x01*g sales.pic*",
    ));
    let blocks = &document.sections[0].blocks;
    assert_eq!(
        texts(blocks),
        ["one", "two", "", "three very long", "*NAME* and *P x*", "*JOIN list*", "*g sales.pic*"]
    );
    let breaks: Vec<_> = paragraphs(blocks).iter().map(|p| p.props.page_break_before == Some(true)).collect();
    assert_eq!(breaks, [false, true, true, true, false, false, false]);
    let all: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(
        all,
        [
            (What::CharacterFormat, How::Dropped, 1),
            (What::Picture, How::Dropped, 1),
            (What::Object, How::Dropped, 1)
        ]
    );
}

#[test]
fn what_else_a_file_says() {
    let mut data = professional(b"\x01text\x07\x07\x00\x00\x6a\x07\x07\x01mo\x05re\x07");
    data[0x35c..0x363].copy_from_slice(b"\x06A name");
    let (document, losses) = read(&data);
    assert_eq!(document.info.title.as_deref(), Some("A name"));
    assert_eq!(texts(&document.sections[0].blocks), ["text", "more"]);
    // A font that only the printer knew, and two bytes that are nothing.
    assert_eq!((losses.count(What::Font), losses.count(What::Character)), (1, 2));

    // A sheet of labels, a long one, and text without pages.
    for (lines, points) in [(24, 288), (54, 792), (66, 792), (84, 1008), (0x7ffd_u16, 792)] {
        data[..2].copy_from_slice(&lines.to_le_bytes());
        assert_eq!(read(&data).0.sections[0].page.height, Length::points(points), "{lines}");
    }
    // Wide paper.
    data[12] = 140;
    assert!(read(&data).0.sections[0].page.width > Length::points(1000));
}

#[test]
fn damaged_and_empty() {
    // No end, one that comes too early, and nothing at all.
    let data = professional(b"\x01text\x01more");
    let (document, losses) = read(&data[..data.len() - 2]);
    assert_eq!(texts(&document.sections[0].blocks), ["text", "mor"]);
    assert_eq!(losses.count(What::Damage), 2);
    let (document, losses) = read(&professional(b"\x01text\x0e\x01more"));
    assert_eq!(texts(&document.sections[0].blocks), ["text"]);
    assert_eq!(losses.count(What::Damage), 1);
    assert_eq!(made(&professional(b"")), [""]);
    assert_eq!(made(&choice(b"3 ", b"")), [""]);
    let limits = Limits { memory: 100, ..Limits::default() };
    assert!(matches!(open(&data, &limits), Err(Error::Limit(_))));
}
