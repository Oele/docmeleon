//! Small files of WordPerfect 4, put together byte by byte after the description of the format.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Unit, What};
use docmeleon_text::*;
use docmeleon_wordperfect::four::{File, is_wordperfect, open};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// Reads a file of which nothing is lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// So many characters of 1/10 inch.
fn columns(n: i64) -> Length {
    Length::new(n, Unit::per_inch(10))
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    fn of(block: &Block) -> &Paragraph {
        let Block::Paragraph(paragraph) = block else { panic!("{block:?}") };
        paragraph
    }
    blocks.iter().map(of).collect()
}

/// The text, with a mark for what is no letter, and what is bold and so on between brackets.
fn text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for Inline { kind, props, .. } in inlines {
        let shown = match kind {
            InlineKind::Text(text) => text.clone(),
            InlineKind::Tab => "→".to_owned(),
            InlineKind::NoteNumber => "#".to_owned(),
            InlineKind::Note(id) => format!("[{}]", id.0),
            InlineKind::Field(Field { kind, .. }) => format!("{{{kind:?}}}"),
            InlineKind::Break(kind) => format!("<{kind:?}>"),
            other => panic!("{other:?}"),
        };
        let mut looks = String::new();
        looks += if props.bold == Some(true) { "b" } else { "" };
        looks += if props.italic == Some(true) { "i" } else { "" };
        looks += match props.underline {
            Some(Underline::Single) => "u",
            Some(Underline::Double) => "U",
            _ => "",
        };
        looks += match props.position {
            Some(Position::Super) if !matches!(kind, InlineKind::Note(_)) => "^",
            Some(Position::Sub) => "_",
            _ => "",
        };
        out += &if looks.is_empty() { shown } else { format!("({looks} {shown})") };
    }
    out
}

fn lines(document: &Document) -> Vec<String> {
    let blocks = document.sections.iter().flat_map(|section| paragraphs(&section.blocks));
    blocks.map(|paragraph| text(&paragraph.inlines)).collect()
}

/// The first code of most tests: without one it is a plain text.
const PLAIN: &[u8] = b"\xc1\x02\x02\xc1";

fn file(text: &[u8]) -> Vec<u8> {
    [PLAIN, text].concat()
}

#[test]
fn what_is_a_file() {
    for text in [&b"\x9dbold\x9c"[..], b"\xc1\x02\x04\xc1a", b"a\xe1\x81\xe1b", b"a \x94b\x95\x1a\0\0"] {
        assert!(is_wordperfect(text), "{text:x?}");
        assert_eq!(File::parse(text).unwrap().to_bytes(), text);
    }
    for text in [
        // Plain texts of ASCII, DOS, Windows and today, and codes that do not end.
        &b""[..],
        b"plain\ntext\n",
        b"\x81ber\r\n\x9d\r\n",
        b"\xfcber die Stra\xdfe",
        b"St\xe9phane et Ren\xe9e",
        "“Über” – é, é, â, â".as_bytes(),
        b"\xc1\x02\x04a",
        // What has a head of its own.
        b"\xffWPC\x10\0\0\0\x01\x0a\x02\x01\0\0\0\0",
    ] {
        assert!(!is_wordperfect(text), "{text:x?}");
        assert_eq!(open(text, &Limits::default()), Err(Error::NotThisFormat));
    }
}

#[test]
fn text_and_how_it_looks() {
    let document = whole(&file(
        b"One \x9dtwo\x9c \x94three\x95\rfour half\xa9\xaaway hyphen\xadated.\n\xe1\x81\xe1ber\xa0all\n\
          x\xbc2y\xbd3 \xb2i\xb3 a\x99'\n\xda\0\x01\xda\x94z\x95",
    ));
    // A line that ends has no space there, but after a hyphen there is none.
    let expected = [
        "One (b two) (u three) four half--way hyphen\u{ad}ated.",
        "über\u{a0}all",
        "x(^ 2)y(_ 3) (i i) a\u{301}",
        "(U z)",
    ];
    assert_eq!(lines(&document), expected);
    let props = &document.default_chars;
    assert_eq!((props.font.as_deref(), props.size), (Some("Courier New"), Some(Length::points(12))));
    assert_eq!(props.color, Some(Color::Auto));
    let props = &document.default_paras;
    assert_eq!(props.alignment, Some(Alignment::Justify));
    assert_eq!(props.line_spacing, Some(LineSpacing::Exactly(Length::points(12))));
}

#[test]
fn margins_and_pitch() {
    // Columns 10 to 74, and those are 6.5 inches of 8.5.
    let page = whole(&file(b"a")).sections[0].page;
    assert_eq!((page.width, page.height), (columns(85), columns(110)));
    let margins = page.margins;
    assert_eq!([margins.left, margins.right, margins.top, margins.bottom], [columns(10); 4]);

    // With 12 characters in an inch.
    let document = whole(b"\xcb\x0a\x01\x0c\x01\xcb\xc0\x0a\x4a\x0c\x5a\xc0a\n\tb");
    let page = document.sections[0].page;
    let twelfths = |n| Length::new(n, Unit::per_inch(12));
    assert_eq!((page.margins.left, page.margins.right), (twelfths(12), twelfths(102 - 91)));
    assert_eq!(document.default_chars.size, Some(Length::points(10)));
    // The tab stops are still at every fifth character.
    let tabs = paragraphs(&document.sections[0].blocks)[1].props.tabs.clone().unwrap();
    assert_eq!(tabs[0].position, twelfths(3));

    // Letters that have widths of their own.
    let document = whole(b"\xcb\x0a\x01\xf3\x01\xcba");
    assert_eq!(document.default_chars.font.as_deref(), Some("Times New Roman"));
    // Text that needs wider paper.
    let page = whole(b"\xc0\x0a\x4a\x0a\x64\xc0a").sections[0].page;
    assert_eq!((page.width, page.margins.right), (columns(110), columns(110 - 101)));
}

#[test]
fn pages() {
    // The top margin is 6 half lines, the page 66 lines, and 114 half lines of it are text.
    let document =
        whole(b"\xd0\x42\x6c\x42\x72\xd0\xce\x0c\x06\xce\xc6\0\x06\xc6\xc7\0\x01\x80\x05\xc7a\x0cb");
    let [section] = &document.sections[..] else { panic!("{:?}", document.sections) };
    let halves = |n| Length::new(n, Unit::per_inch(12));
    let margins = section.page.margins;
    // The number is below, with a line between it and the text.
    assert_eq!((margins.top, section.page.footer), (halves(6), halves(132 - 6 - 114)));
    assert_eq!(margins.bottom, halves(132 - 6 - 114 + 4));
    assert_eq!((section.first_page, section.page_numbers), (Some(5), NumberKind::LowerRoman));
    let paragraphs = paragraphs(&section.blocks);
    assert_eq!(paragraphs[1].props.page_break_before, Some(true));
    let footer = section.footers.other.as_deref().unwrap();
    assert_eq!(lines_of(footer), ["{PageNumber}"]);
}

fn lines_of(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| text(&paragraph.inlines)).collect()
}

#[test]
fn headers() {
    // Header A on all pages, footer B on even ones. The byte before the end says it: 1 or 4 above two bits with which it is.
    let text = b"\xd1\0\0\xff\xff\x0a\x4aTop \x02\xff\x04\x04\xd1\xd1\x03\0\xff\xff\x0a\x4a\xe1\xd1\xe1 \x0e\xff\x04\x13\xd1text";
    let document = whole(text);
    let section = &document.sections[0];
    assert_eq!(lines_of(section.headers.other.as_deref().unwrap()), ["Top {PageNumber}"]);
    assert!(document.even_pages_differ && section.footers.other.is_none());
    assert_eq!(lines_of(section.footers.even.as_deref().unwrap()), ["╤ {PageNumber}"]);
    // It is a line high, and a line more is between it and the text.
    let margins = section.page.margins;
    assert_eq!((section.page.header, margins.top), (columns(10), Length::new(16, Unit::per_inch(12))));

    // Not on the first page.
    let document = whole(b"\xd1\0\0\xff\xff\x0a\x4aTop\xff\x04\x04\xd1\xcf\x08\xcftext");
    let section = &document.sections[0];
    assert!(
        section.first_page_differs && section.headers.first.as_ref().is_none_or(|blocks| blocks.is_empty())
    );
    assert_eq!(lines_of(section.headers.other.as_deref().unwrap()), ["Top"]);
}

#[test]
fn tabs_and_indents() {
    let position = |paragraph: &Paragraph| {
        let props = &paragraph.props;
        [props.left, props.first_line, props.right]
            .map(|length| length.unwrap_or_default().in_units(Unit::per_inch(10)))
    };
    let document = whole(&file(
        b"\tafter\n1.\xcc\x0a\x0f\xcchang\xde\x0f\x4a\xde\n\xe0\0\x05\xe0both\n\xcc\0\0\xcc\xc2\x05\xc2back\n\
          \xc3\0\x2a\x28\xc3middle\x83\n\xc4\x0a\x4b\x45\xc4right\x84",
    ));
    let paragraphs = paragraphs(&document.sections[0].blocks);
    let texts: Vec<_> = paragraphs.iter().map(|paragraph| text(&paragraph.inlines)).collect();
    assert_eq!(texts, ["→after", "1.→hang", "both", "back", "middle", "right"]);
    assert_eq!(position(paragraphs[0]), [0, 0, 0]);
    assert_eq!(position(paragraphs[1]), [5, -5, 0]);
    assert_eq!(position(paragraphs[2]), [5, 0, 5]);
    assert_eq!(position(paragraphs[3]), [5, -5, 0]);
    assert_eq!(paragraphs[4].props.alignment, Some(Alignment::Center));
    assert_eq!(paragraphs[5].props.alignment, Some(Alignment::Right));
}

/// A table of tab stops: a bit for each column, and four bits for the kind of each.
fn stops(all: &[(usize, u8)]) -> Vec<u8> {
    let mut data = [0; 52];
    for (i, &(column, kind)) in all.iter().enumerate() {
        data[column / 8] |= 0x80 >> (column % 8);
        data[32 + i / 2] |= if i % 2 == 0 { kind << 4 } else { kind };
    }
    [&[0xf1][..], &[0; 52], &data, &[0xf1]].concat()
}

#[test]
fn tab_stops_of_all_kinds() {
    let codes = stops(&[(20, 0), (30, 1), (40, 6), (50, 7)]);
    let document = whole(&[&codes[..], b"twelve chars\ta\tb\tc"].concat());
    let [paragraph] = paragraphs(&document.sections[0].blocks)[..] else { panic!() };
    let expected = [
        (10, TabKind::Left, TabLeader::None),
        (20, TabKind::Center, TabLeader::None),
        (30, TabKind::Right, TabLeader::Dots),
        (40, TabKind::Decimal, TabLeader::Dots),
    ];
    let expected = expected.map(|(n, kind, leader)| TabStop { position: columns(n), kind, leader });
    assert_eq!(paragraph.props.tabs.as_deref(), Some(&expected[..]));
}

#[test]
fn notes() {
    let note = |flags: u8, text: &[u8]| {
        [&[0xe2, flags, 0, 1, 0, 1, 0, 1, 1, 0xff, 0x0a, 0x4a], text, &[0xe2]].concat()
    };
    let text = [PLAIN, b"a", &note(0, b"\xbc\x8d Below.")[..], b"b", &note(2, b"\x8d. End.")[..]].concat();
    let document = whole(&text);
    assert_eq!(lines(&document), ["a[0]b[1]"]);
    let notes: Vec<_> = document.notes.iter().map(|note| (note.kind, lines_of(&note.blocks))).collect();
    assert_eq!(notes[1], (NoteKind::Endnote, vec!["#. End.".to_owned()]));
    assert_eq!(notes[0], (NoteKind::Footnote, vec!["(^ #) Below.".to_owned()]));

    // With signs, and another first number.
    let marked = [0xe2, 1, 2, b'*', 0, 1, 0, 1, 1, 0xff, 0x0a, 0x4a, b'c', 0xe2];
    let text = [&b"\xe4\0\x01\x01\x02\xe4a"[..], &marked].concat();
    let document = whole(&text);
    assert_eq!(document.footnotes.start, 130);
    assert_eq!(document.notes[0].mark.as_deref(), Some("**"));
}

#[test]
fn columns_next_to_each_other() {
    let columns_of = |kind: u8| {
        let mut data = vec![0xf3];
        data.extend([0; 49]);
        data.extend([kind | 2, 10, 40, 45, 75]);
        data.resize(99, 0);
        data.push(0xf3);
        data
    };
    let text = [PLAIN, b"one\n", &columns_of(0), b"\x87left\x0cright\x88two"].concat();
    let document = whole(&text);
    let [_, section, _] = &document.sections[..] else { panic!("{:?}", document.sections) };
    assert_eq!((section.columns.count, section.columns.gap), (2, columns(5)));
    assert_eq!(lines(&document), ["one", "left", "<Column>right", "two"]);
    // Next to each other as in a table.
    let text = [PLAIN, b"one\n", &columns_of(0x80), b"\x87left\x0cright\x88two"].concat();
    let document = whole(&text);
    let [_, Block::Table(table), _] = &document.sections[0].blocks[..] else { panic!("{document:?}") };
    let cells: Vec<_> = table.rows[0].cells.iter().map(|cell| lines_of(&cell.blocks)).collect();
    assert_eq!(cells, [["left"], ["right"]]);
}

#[test]
fn numbers_of_paragraphs() {
    // The level, how it looks, and the numbers before: capital roman with a point, small letters with a parenthesis, and 2.1.
    let number = |level: u8, shape: u8, before: [u8; 2]| {
        let mut code = vec![0xef, 0x80 | level, shape, before[0], 0, before[1], 0];
        code.resize(17, 0);
        code.push(0xef);
        code
    };
    let text =
        [&number(0, 0x10, [3, 0])[..], b" a\n", &number(1, 0x23, [4, 1]), b" b\n", &number(1, 5, [2, 0])];
    let (document, losses) = read(&text.concat());
    assert_eq!(lines(&document), ["IV. a", "b) b", "2.1"]);
    assert_eq!(losses.count(What::List), 3);
}

#[test]
fn what_is_left_out_is_told() {
    let summary = b"\xf2\x01\0\x04\0May\nAda\nBob\nA comment\non two lines\xf2";
    let (document, losses) = read(&[summary, &b"\xf2\0\0\x01\0hidden\xf2text"[..]].concat());
    assert_eq!(document.info.author.as_deref(), Some("Ada"));
    assert_eq!(document.info.comment.as_deref(), Some("A comment\non two lines"));
    assert_eq!((losses.count(What::Info), losses.count(What::Comment)), (2, 1));
    assert_eq!(lines(&document), ["text"]);

    for (code, what, how) in [
        (&b"\xdfprinter\xdf"[..], What::Own, How::Dropped),
        (b"\xeaheading\0\xea", What::Bookmark, How::Dropped),
        (b"\xe7\x01\xe7", What::Bookmark, How::Dropped),
        (b"\xd4\x02\x04\xd4", What::ParagraphFormat, How::Dropped),
        (b"\xf0\0\0\x81\x05\xf0", What::Section, How::Dropped),
        (b"\x86", What::Section, How::Dropped),
        (b"\xa3", What::Field, How::Dropped),
        (b"\x12", What::Field, How::Dropped),
        (b"\xbe", What::CharacterFormat, How::Approximated),
    ] {
        let (_, losses) = read(&file(&[b"a", code, b"b"].concat()));
        let losses: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
        assert_eq!(losses, [(what, how, 1)], "{code:x?}");
    }
    // A date shows the day of today, or the time.
    for (format, expected) in [(&b"3 1, 4"[..], "{Date}"), (b"8:90", "{Time}")] {
        let mut code = [&[0xeb][..], format].concat();
        code.resize(31, 0);
        code.push(0xeb);
        assert_eq!(lines(&whole(&code)), [expected]);
    }
}
