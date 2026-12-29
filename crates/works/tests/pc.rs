//! Works for DOS, and 2 to 4 for Windows: files made by hand, byte by byte, after what is known of the format.

mod made;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use docmeleon_works::Kind;
use docmeleon_works::pc::{Band, Content, File, Version, is_works, kind, open};
use made::little::words;
use made::pc::*;

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let mut out = Vec::new();
    for block in blocks {
        let Block::Paragraph(paragraph) = block else { panic!("a table") };
        out.push(paragraph);
    }
    out
}

/// The text of a paragraph, with a sign for what is no text.
fn text(paragraph: &Paragraph) -> String {
    let sign = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "\t".into(),
        InlineKind::LineBreak => "\n".into(),
        InlineKind::Break(Break::Page) => "^".into(),
        InlineKind::Picture(_) => "[picture]".into(),
        InlineKind::Note(note) => format!("[note {}]", note.0),
        InlineKind::NoteNumber => "[number]".into(),
        InlineKind::Field(field) => format!("[{:?}]", field.kind),
        other => format!("{other:?}"),
    };
    paragraph.inlines.iter().map(sign).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).into_iter().map(text).collect()
}

fn told(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn twips(n: i64) -> Option<Length> {
    Some(Length::twips(n))
}

/// The looks of one letter each, in paragraphs of their own.
fn letters(extra: Extra<'_>, looks: &[&[u8]]) -> (Vec<CharProps>, Losses) {
    let pieces: Vec<_> = looks.iter().map(|&look| [(&b"x"[..], look)]).collect();
    let all: Vec<Para<'_>> = pieces.iter().map(|piece| (&b""[..], &piece[..])).collect();
    let (document, losses) = read(&file(&all, extra));
    let blocks = paragraphs(&document.sections[0].blocks);
    (blocks.iter().map(|paragraph| paragraph.inlines[0].props.clone()).collect(), losses)
}

/// How paragraphs with these codes stand.
fn stands(extra: Extra<'_>, codes: &[&[u8]]) -> (Vec<ParaProps>, Losses) {
    let one: &[(&[u8], &[u8])] = &[(b"x", b"")];
    let all: Vec<Para<'_>> = codes.iter().map(|&codes| (codes, one)).collect();
    let (document, losses) = read(&file(&all, extra));
    (
        paragraphs(&document.sections[0].blocks).iter().map(|paragraph| paragraph.props.clone()).collect(),
        losses,
    )
}

#[test]
fn what_is_a_file_of_works() {
    let version = |mark: [u16; 2]| {
        let data = file(&[(b"", &[(b"x", b"")])], Extra { mark, ..PLAIN });
        let found = kind(&if mark[0] == 0xfe01 { data } else { in_ole(data, &[]) });
        found.map(|(version, kind)| {
            assert_eq!(kind, Kind::Text);
            version
        })
    };
    assert_eq!(version([0xfe01, 0]), Some(Version::Dos1));
    assert_eq!(version([0xfe01, 1]), Some(Version::Dos2));
    assert_eq!(version([0xfe01, 0xda1]), Some(Version::Dos3));
    assert_eq!(version([0xfe01, 0x4c0d]), Some(Version::Windows2));
    assert_eq!(version([0xfe04, 0x4e27]), Some(Version::Windows3));
    // Converters of others have numbers of their own.
    assert_eq!(version([0xfe04, 0x148]), Some(Version::Windows3));
    assert_eq!(version([0xfe06, 0x150]), Some(Version::Windows4));
    assert_eq!(version([0xfe02, 1]), None);

    for data in all() {
        assert_eq!(File::parse(&data).unwrap().to_bytes(), data);
    }
    let sheet = words(&[0xff, 2, 0x404, 0x5405, 2, 0x5349, 0]);
    let database = words(&[0x5420, 2, 0, 0x5405, 2, 0xda1, 0]);
    for (data, expected) in [(&sheet, Kind::Spreadsheet), (&database, Kind::Database)] {
        assert_eq!(kind(data).map(|found| found.1), Some(expected));
        assert_eq!(File::parse(data), Err(Error::NoText));
        assert_eq!(File::parse(&in_ole(data.clone(), &[])), Err(Error::NoText));
    }
    for none in [&b""[..], b"\x01\xfe", &[0; 300], b"\xdb\xa5-\0"] {
        assert!(!is_works(none));
        assert_eq!(File::parse(none), Err(Error::NotThisFormat));
    }
}

#[test]
fn letters_look() {
    let looks: [&[u8]; 9] = [
        b"",
        b"\x07",
        b"\0\x08\x01",
        b"\0\x10\0\0\x14",
        b"\0\x20\0\x20",
        b"\0\x40\0\0\0\x01",
        b"\0\x40\0\0\0\xff",
        b"\0\x80\0\0\0\0\0\x06",
        // What does not hold is not there.
        b"\0\0\x01\x20\x14\x01\0\x06",
    ];
    let (found, losses) = letters(PLAIN, &looks);
    let plain = CharProps::default();
    let color = |rgb| Some(Color::Rgb(Rgb::from_bytes(rgb)));
    let bold =
        CharProps { bold: Some(true), italic: Some(true), strike: Some(Strike::Single), ..plain.clone() };
    let expected = [
        plain.clone(),
        bold,
        CharProps { font: Some("Times New Roman".into()), ..plain.clone() },
        CharProps { size: Some(Length::points(10)), ..plain.clone() },
        CharProps { underline: Some(Underline::Single), ..plain.clone() },
        CharProps { position: Some(Position::Super), ..plain.clone() },
        CharProps { position: Some(Position::Sub), ..plain.clone() },
        CharProps { color: color([255, 255, 0]), ..plain.clone() },
        plain,
    ];
    assert_eq!(found, expected);
    assert_eq!(told(&losses), []);

    // Later versions count colours in another way. A font that is not there is told.
    let later = Extra { mark: [0xfe01, 0x4e27], ..PLAIN };
    let data = file(&[(b"", &[(b"x", b"\0\x80\0\0\0\0\0\x06"), (b"y", b"\0\x08\x09")])], later);
    let (document, losses) = read(&in_ole([&[4], &data[1..]].concat(), &[]));
    let inlines = &paragraphs(&document.sections[0].blocks)[0].inlines;
    assert_eq!(inlines[0].props.color, color([255, 0, 0]));
    assert_eq!(told(&losses), [(What::Font, How::Replaced, 1)]);
}

#[test]
fn paragraphs_stand() {
    let codes: [&[u8]; 8] = [
        b"",
        b"\x05\x01",
        b"\x05\x02\x07\x01\x08\x01",
        b"\x05\x03\x11\x68\x01\x12\xd0\x02\x13\xd0\x02\x14\x30\xfd",
        b"\x15\x68\x01\x16\xf0\0\x17\x78\0",
        b"\x0f\x08\0\x02\xa0\x05\x40\x0b\x0a\x03",
        b"\x09\x12\x0a\x01\x0c\x01",
        b"\x1b\x04",
    ];
    let (found, losses) = stands(PLAIN, &codes);
    let plain = ParaProps::default();
    let stop = |at, kind, leader| TabStop { position: Length::twips(at), kind, leader };
    let line = Border {
        kind: BorderKind::Double,
        width: Length::twips(15),
        color: Color::Rgb(Rgb::from_bytes([255, 0, 0])),
    };
    let sides = Sides { top: Some(line), left: Some(line), ..Sides::default() };
    let expected = [
        plain.clone(),
        ParaProps { alignment: Some(Alignment::Center), ..plain.clone() },
        ParaProps {
            alignment: Some(Alignment::Right),
            keep_together: Some(true),
            keep_with_next: Some(true),
            ..plain.clone()
        },
        ParaProps {
            alignment: Some(Alignment::Justify),
            right: twips(360),
            left: twips(1440),
            first_line: twips(-720),
            ..plain.clone()
        },
        ParaProps {
            line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))),
            above: twips(240),
            below: twips(120),
            ..plain.clone()
        },
        ParaProps {
            tabs: Some(vec![
                stop(1440, TabKind::Right, TabLeader::Dots),
                stop(2880, TabKind::Decimal, TabLeader::None),
            ]),
            ..plain.clone()
        },
        ParaProps { borders: Some(Borders { sides, ..Borders::default() }), ..plain.clone() },
        plain,
    ];
    assert_eq!(found, expected);
    assert_eq!(told(&losses), [(What::ParagraphFormat, How::Dropped, 1)]);

    let (document, _) = read(&file(&[(b"\x0e\x01\x12\xd0\x02", &[(b"x", b"")])], PLAIN));
    let label = paragraphs(&document.sections[0].blocks)[0].label.clone().unwrap();
    assert_eq!(label.inlines[0].kind, InlineKind::Text("•".into()));
}

#[test]
fn characters() {
    let one = |mark, text: &[u8]| {
        let (document, losses) = read(&file(&[(b"", &[(text, b"")])], Extra { mark, ..PLAIN }));
        (texts(&document.sections[0].blocks).remove(0), told(&losses))
    };
    // DOS has two character sets for the West; and the text of a Russian is known by itself.
    assert_eq!(one([0xfe01, 1], b"abc \x9b \x82"), ("abc ¢ é".to_owned(), vec![]));
    assert_eq!(one([0xfe01, 0x4c0d], b"abc \x9b \x82"), ("abc ø é".to_owned(), vec![]));
    assert_eq!(one([0xfe01, 1], b"\x8f\xe0\xa8\xa2\xa5\xe2").0, "Привет");
    let text = b"a\x0bb\x11c\x12d\x1fe\rf\0g\x1a";
    assert_eq!(one([0xfe01, 1], text), ("a\nb\u{2011}c\u{a0}d\u{ad}e\nfg".to_owned(), vec![]));
    assert_eq!(one([0xfe01, 1], b"a\x0cb\x0e"), ("a^b".to_owned(), vec![(What::Character, How::Dropped, 1)]));

    let data = file(
        &[(b"", &[(b"\x0cx", b""), (b"y", b"\x01")]), (b"", &[(b"\xb7", b"\0\x08\x07")])],
        Extra { fonts: &[(7, 0, b"Symbol")], ..PLAIN },
    );
    let (document, _) = read(&data);
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["xy", "\u{f0b7}"]);
    assert_eq!(paragraphs(blocks)[0].props.page_break_before, Some(true));
}

#[test]
fn pages_and_bands() {
    let one: &[Para<'_>] = &[(b"", &[(b"x", b"")])];
    let head = &[(0x70, 5), (0x72, 1)];
    let (document, losses) =
        read(&file(one, Extra { header: b"Left&cPage &p&r&d &t &f&&", footer: b"&cfoot &x", head, ..PLAIN }));
    let section = &document.sections[0];
    assert_eq!((section.page.width, section.page.margins.left), (Length::points(612), Length::points(90)));
    assert_eq!((section.page.header, section.page.footer), (Length::points(36), Length::points(54)));
    assert_eq!((section.first_page, section.first_page_differs), (Some(5), true));
    let header = section.headers.other.as_ref().unwrap();
    assert_eq!(texts(header), ["\tLeftPage [PageNumber]\t[Date] [Time] [Word(\"FILENAME\")]&"]);
    assert_eq!(section.headers.first, None);
    // The footer is also on the first page.
    assert_eq!(section.footers.first, section.footers.other);
    let footer = section.footers.other.as_ref().unwrap();
    assert_eq!(
        (texts(footer), paragraphs(footer)[0].props.alignment),
        (vec!["foot &x".to_owned()], Some(Alignment::Center))
    );
    assert_eq!(document.default_tab, twips(720));
    assert_eq!(told(&losses), []);

    // Paragraphs before the text, of which the last is the footer, go before the lines.
    let all: &[Para<'_>] = &[
        (b"", &[(b"head", b"")]),
        (b"", &[(b"more", b"")]),
        (b"", &[(b"foot", b"")]),
        (b"", &[(b"text", b"")]),
    ];
    let data = file(all, Extra { bands: Some(2), header: b"no", ..PLAIN });
    let parts = File::parse(&data).unwrap().parts(&Limits::default()).unwrap();
    assert!(matches!(&parts.header, Band::Paragraphs(header) if header.len() == 2));
    assert!(matches!(&parts.main[0].pieces[0].content, Content::Text(text) if text == b"text"));
    let (document, _) = read(&data);
    let section = &document.sections[0];
    assert_eq!(texts(section.headers.other.as_ref().unwrap()), ["head", "more"]);
    assert_eq!(texts(section.footers.other.as_ref().unwrap()), ["foot"]);
    assert_eq!(texts(&section.blocks), ["text"]);
}

#[test]
fn notes_and_pictures() {
    let files = all();
    let (document, losses) = read(&files[0]);
    assert_eq!(
        texts(&document.sections[0].blocks),
        ["One two\tthree", "A note[note 0] here", "[picture][PageNumber]^more"]
    );
    assert_eq!(texts(&document.notes[0].blocks), ["[number] The note"]);
    assert_eq!(document.pictures.len(), 1);
    assert_eq!(document.pictures[0].kind, PictureKind::Wmf);
    assert_eq!(document.pictures[0].data[..], metafile()[8..]);
    assert_eq!(told(&losses), []);

    // Files for DOS have no list of pictures and no fonts.
    let (document, losses) = read(&files[1]);
    assert_eq!(texts(&document.sections[0].blocks)[2], "[PageNumber]^more");
    assert_eq!(told(&losses), [(What::Font, How::Replaced, 2), (What::Object, How::Dropped, 1)]);

    // An object in a storage of its own.
    let (document, losses) = read(&files[3]);
    assert_eq!(texts(&document.sections[0].blocks)[2], "[picture][PageNumber]^more");
    let InlineKind::Picture(placed) = &paragraphs(&document.sections[0].blocks)[2].inlines[0].kind else {
        panic!()
    };
    assert_eq!((placed.width, placed.height), (twips(2880), twips(1440)));
    assert_eq!(told(&losses), [(What::Object, How::Replaced, 1)]);

    // A mark of one's own.
    let all: &[Para<'_>] = &[(b"", &[(b"text", b""), (b"**", b"\x01")]), (b"", &[(b"**note", b"")])];
    let (document, _) = read(&file(all, Extra { notes: &[[4, 8]], ..PLAIN }));
    assert_eq!(texts(&document.sections[0].blocks), ["text[note 0]"]);
    assert_eq!(document.notes[0].mark.as_deref(), Some("**"));

    // Bookmarks are only counted.
    let one: &[Para<'_>] = &[(b"", &[(b"x", b"")])];
    let (_, losses) = read(&file(one, Extra { bookmarks: 2, ..PLAIN }));
    assert_eq!(told(&losses), [(What::Bookmark, How::Dropped, 2)]);
}
