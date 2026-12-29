//! What is read of Word 1 for the Macintosh and of Microsoft Write for the Atari ST, from files made by hand.

use docmeleon_core::{Error, How, Length, Limits, Unit, What};
use docmeleon_dosword::{File, System, is_dos_word, is_mac_word, open, read};
use docmeleon_text::*;

const PAGE: usize = 128;

/// What a file is made of. Looks and rulers are for so many bytes of the text each.
#[derive(Clone, Default)]
struct Made<'a> {
    text: &'a [u8],
    looks: Vec<(usize, &'a [u8])>,
    rulers: Vec<(usize, &'a [u8])>,
    /// Where notes are named, and where their text starts.
    notes: Vec<[usize; 2]>,
    /// Where divisions end, and what is said of them.
    divisions: Vec<(usize, &'a [u8])>,
}

fn fill(data: &mut Vec<u8>) -> usize {
    data.resize(data.len().next_multiple_of(PAGE), 0);
    data.len() / PAGE
}

/// One page for each stretch, and none if there are none.
fn put(data: &mut Vec<u8>, all: &[(usize, &[u8])]) {
    let mut end = PAGE;
    for (len, said) in all {
        let mut page = [0; PAGE];
        page[..4].copy_from_slice(&(end as u32).to_be_bytes());
        end += len;
        page[4..8].copy_from_slice(&(end as u32).to_be_bytes());
        page[8..10].copy_from_slice(&if said.is_empty() { u16::MAX } else { 6 }.to_be_bytes());
        page[10] = said.len() as u8;
        page[11..11 + said.len()].copy_from_slice(said);
        page[PAGE - 1] = 1;
        data.extend(page);
    }
}

impl Made<'_> {
    fn bytes(&self) -> Vec<u8> {
        let mut data = vec![0; PAGE];
        data.extend(self.text);
        let end = data.len() as u32;
        let mut pages = Vec::new();
        fill(&mut data);
        put(&mut data, &self.looks);
        pages.push(fill(&mut data));
        put(&mut data, &self.rulers);
        pages.push(fill(&mut data));
        let last = [self.text.len() + 1; 2];
        let count = |n: usize| [n as u16 + 1; 2].into_iter().flat_map(u16::to_be_bytes);
        if !self.notes.is_empty() {
            data.extend(count(self.notes.len()));
            let places = self.notes.iter().chain([&last]).flatten();
            data.extend(places.flat_map(|&at| (at as u32).to_be_bytes()));
        }
        pages.push(fill(&mut data));
        let mut starts = Vec::new();
        for (_, said) in &self.divisions {
            starts.push(if said.is_empty() { u32::MAX } else { data.len() as u32 });
            data.push(said.len() as u8);
            data.extend(*said);
        }
        pages.push(fill(&mut data));
        if !self.divisions.is_empty() {
            data.extend(count(self.divisions.len()));
            for (end, at) in self.divisions.iter().map(|division| division.0).zip(starts) {
                data.extend((end as u32).to_be_bytes());
                data.extend([0; 2]);
                data.extend(at.to_be_bytes());
            }
            data.extend([0; 10]);
        }
        pages.extend([fill(&mut data); 2]);
        data[..6].copy_from_slice(&[0xfe, 0x32, 0, 0, 0xab, 0]);
        data[14..18].copy_from_slice(&end.to_be_bytes());
        for (at, page) in (18..).step_by(2).zip(pages) {
            data[at..at + 2].copy_from_slice(&(page as u16).to_be_bytes());
        }
        data
    }

    fn open(&self) -> (Document, Vec<(What, How, u32)>) {
        let bytes = self.bytes();
        assert!(is_mac_word(&bytes) && !is_dos_word(&bytes));
        assert_eq!(File::parse(&bytes).unwrap().to_bytes(), bytes);
        let (document, losses) = open(&bytes, &Limits::default()).unwrap();
        (document, losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect())
    }

    fn open_well(&self) -> Document {
        let (document, losses) = self.open();
        assert!(losses.is_empty(), "{losses:?}");
        document
    }
}

fn text(text: &[u8]) -> Made<'_> {
    Made { text, ..Made::default() }
}

/// Text with one paragraph for each of these.
fn ruled<'a>(text: &'a [u8], said: &[&'a [u8]]) -> Made<'a> {
    let ends = text.split_inclusive(|&b| b == b'\r').map(<[u8]>::len);
    Made { text, rulers: ends.zip(said.iter().copied()).collect(), ..Made::default() }
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect()
}

fn body(document: &Document) -> Vec<&Paragraph> {
    paragraphs(&document.sections[0].blocks)
}

fn text_of(paragraph: &Paragraph) -> String {
    let piece = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::LineBreak => "↵".into(),
        InlineKind::Break(_) => "¶".into(),
        InlineKind::Note(id) => format!("[{}]", id.0),
        InlineKind::NoteNumber => "[]".into(),
        InlineKind::Field(field) => format!("{{{}}}", field.kind.to_word()),
        other => panic!("{other:?}"),
    };
    paragraph.inlines.iter().map(piece).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).into_iter().map(text_of).collect()
}

/// Tab stops from the 22nd byte on, after a paragraph of which this is said.
fn with_stops(said: &[u8], stops: &[[u8; 4]]) -> Vec<u8> {
    let mut all = said.to_vec();
    all.resize(22, 0);
    all.extend(stops.iter().flatten());
    all
}

fn twips(n: i64) -> Option<Length> {
    Some(Length::twips(n))
}

#[test]
fn letters_of_both_computers() {
    // On the Macintosh a return ends a paragraph.
    let document = text(b"\xd2Caf\x8e\xd3\ra\tb\x0bc\x1fd\xcae \xa5\r").open_well();
    assert_eq!(texts(&document.sections[0].blocks), ["“Café”", "a→b↵c\u{ad}d\u{a0}e •"]);
    assert_eq!(document.default_chars.font.as_deref(), Some("New York"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    // On the Atari there is a line feed after it.
    let made = text(b"Atari\xbe \x9e\xe1 \xc2\r\n\xf9\xffGEM\xbf\r\n");
    let document = made.open_well();
    assert_eq!(texts(&document.sections[0].blocks), ["Atari® ßβ א", "∙\u{a0}GEM™"]);
    assert_eq!(document.default_chars.font.as_deref(), Some("Helvetica"));
    let bytes = made.bytes();
    let file = File::parse(&bytes).unwrap();
    assert_eq!(file.parts(&Limits::default()).unwrap().system, System::AtariSt);
    // Nothing at all is one empty paragraph.
    assert_eq!(texts(&text(b"").open_well().sections[0].blocks), [""]);
}

#[test]
fn looks() {
    let looks: [&[u8]; 9] = [
        &[],
        &[0x80, 0x94, 20, 0x80],
        &[0, 0x43, 24, 0x0c],
        &[0, 2, 24, 0x20, 0x10, 6],
        &[0, 2, 24, 0x40, 8, 0xfa],
        &[0, 0x17, 24],
        // A number of nine bits: 209, which nobody knows.
        &[0, 0x11, 24, 0, 0x60],
        &[0, 0, 24],
        &[0, 2, 24, 4],
    ];
    let made = Made { looks: looks.map(|said| (1, said)).into(), ..text(b"abcdeag\x11h") };
    let (document, losses) = made.open();
    assert_eq!(losses, [(What::Font, How::Replaced, 1)]);
    let inlines = &body(&document)[0].inlines;
    let plain = CharProps::default();
    let font = |name: &str| Some(name.into());
    let expected = [
        ("a", plain.clone()),
        (
            "b",
            CharProps {
                font: font("Times"),
                size: Some(Length::new(20, Unit::HALF_POINT)),
                bold: Some(true),
                underline: Some(Underline::Single),
                ..plain.clone()
            },
        ),
        (
            "c",
            CharProps {
                font: font("Geneva"),
                italic: Some(true),
                capitals: Some(Capitals::Small),
                ..plain.clone()
            },
        ),
        (
            "d",
            CharProps {
                underline: Some(Underline::Double),
                outline: Some(true),
                position: Some(Position::Super),
                ..plain.clone()
            },
        ),
        (
            "e",
            CharProps {
                strike: Some(Strike::Single),
                shadow: Some(true),
                position: Some(Position::Sub),
                ..plain.clone()
            },
        ),
        ("\u{f061}", CharProps { font: font("Symbol"), ..plain.clone() }),
        ("g", plain.clone()),
        ("⌘", CharProps { font: font("Chicago"), ..plain.clone() }),
        ("h", CharProps { capitals: Some(Capitals::All), ..plain }),
    ];
    assert_eq!(inlines.len(), expected.len());
    for (inline, (letters, props)) in inlines.iter().zip(expected) {
        assert_eq!((&inline.kind, &inline.props), (&InlineKind::Text(letters.into()), &props));
    }
    // The numbers of the Atari are others.
    let looks: [&[u8]; 4] = [&[0, 1], &[0, 14], &[0, 15], &[0, 44]];
    let made = Made { looks: looks.map(|said| (1, said)).into(), ..text(b"abcd\r\n") };
    let (document, losses) = made.open();
    let fonts: Vec<_> = body(&document)[0].inlines.iter().map(|i| i.props.font.as_deref()).collect();
    assert_eq!(fonts, [Some("Courier"), Some("Times"), Some("Courier"), None]);
    assert_eq!(losses, [(What::Font, How::Replaced, 2)]);
}

#[test]
fn rulers() {
    let stops = [[0x0b, 0x40, 0, 0], [0x10, 0xe0, 0x20, 0], [0x16, 0x80, 0x44, 0], [0x21, 0xc0, 0x68, 0]];
    let first = [0x80, 0x70, 0, 0, 2, 0xd0, 1, 0x68, 0xff, 0x4c, 1, 0xe0, 0, 0x78, 0, 0xf0];
    let first = with_stops(&first, &stops);
    let made = ruled(b"one\rtwo\rthree\rfour", &[&first, &[0, 0x80], &[0, 0xc0]]);
    let document = made.open_well();
    let all = body(&document);
    let stop = |at, kind, leader| TabStop { position: Length::twips(at), kind, leader };
    let expected = ParaProps {
        alignment: Some(Alignment::Center),
        keep_together: Some(true),
        keep_with_next: Some(true),
        right: twips(720),
        left: twips(360),
        first_line: twips(-180),
        line_spacing: Some(LineSpacing::Exactly(Length::twips(480))),
        above: twips(120),
        below: twips(240),
        tabs: Some(vec![
            stop(2880, TabKind::Left, TabLeader::None),
            stop(4320, TabKind::Center, TabLeader::None),
            stop(5760, TabKind::Right, TabLeader::Dots),
            stop(8640, TabKind::Decimal, TabLeader::Hyphens),
        ]),
        ..ParaProps::default()
    };
    assert_eq!(all[0].props, expected);
    let alignments: Vec<_> = all.iter().map(|p| p.props.alignment).collect();
    assert_eq!(alignments, [Some(Alignment::Center), Some(Alignment::Right), Some(Alignment::Justify), None]);
    assert_eq!(all[3].props, ParaProps::default());
}

/// How a paragraph of a header stands, for these pages.
fn band(bits: u8) -> Vec<u8> {
    let mut said = vec![0, 0, 0, 0, 0x07, 0x08, 0x07, 0x08];
    said.resize(16, 0);
    said.push(bits);
    with_stops(&said, &[[0x28, 0xc8, 0x40, 0]])
}

#[test]
fn headers_and_divisions() {
    // On even pages, on odd ones, and below on the first one.
    let bands = [0x40, 0x20, 0x90].map(band);
    let paper = [
        &[0, 0x48, 0x3b, 0xa0, 0x2d, 0, 0, 3, 5, 0xa0, 0x30, 0x60, 7, 8, 0x1e, 0xf0, 0, 2][..],
        &[4, 0x38, 0x37, 0x68, 2, 0xd0],
    ]
    .concat();
    let made = Made {
        divisions: vec![(27, &paper), (30, &[])],
        looks: vec![(5, &[]), (1, &[0, 2, 24, 2]), (24, &[])],
        rulers: vec![(3, &bands[0]), (4, &bands[1]), (4, &bands[2]), (15, &[]), (1, &[]), (3, &[])],
        ..text(b"ev\rod\x01\r(c)\rText of a page.\x0ctwo")
    };
    let document = made.open_well();
    let [first, second] = &document.sections[..] else { panic!("{:?}", document.sections) };
    assert!(document.even_pages_differ && first.first_page_differs);
    let band = |blocks: &Option<Vec<Block>>| texts(blocks.as_ref().unwrap());
    assert_eq!(band(&first.headers.even), ["ev"]);
    assert_eq!(band(&first.headers.other), ["od{PAGE}"]);
    assert_eq!(band(&first.footers.first), ["(c)"]);
    assert_eq!(texts(&first.blocks), ["Text of a page."]);
    assert_eq!(texts(&second.blocks), ["two"]);
    // The edges and the stops of a header count from the edge of the paper: the text starts at the margin.
    let props = &paragraphs(first.headers.even.as_ref().unwrap())[0].props;
    assert_eq!(props.left, None);
    let stop = props.tabs.as_ref().unwrap()[0];
    assert_eq!((stop.position, stop.kind), (Length::twips(10_440 - 1800), TabKind::Right));
    let page = first.page;
    assert_eq!((page.width, page.height), (Length::twips(11_520), Length::twips(15_264)));
    assert_eq!((page.header, page.footer), (Length::twips(1080), Length::twips(1080)));
    assert_eq!((first.columns.count, first.columns.gap), (2, Length::twips(720)));
    assert_eq!((first.first_page, first.page_numbers), (Some(3), NumberKind::LowerRoman));
    // One that says nothing is Letter.
    assert_eq!((second.page.width, second.page.height), (Length::points(612), Length::points(792)));
    assert_eq!((second.page.header, second.page.footer), (Length::twips(1080), Length::twips(1080)));
}

#[test]
fn notes() {
    let special: &[u8] = &[0x80, 2, 18, 2, 0, 6];
    let made = Made {
        looks: vec![(4, &[]), (1, special), (6, &[]), (1, special), (6, &[])],
        notes: vec![[4, 11], [7, 16]],
        ..text(b"Text\x05, *.\r\r\x05One\r*Two\r")
    };
    let document = made.open_well();
    assert_eq!(texts(&document.sections[0].blocks), ["Text[0], [1].", ""]);
    let notes: Vec<_> = document.notes.iter().map(|note| texts(&note.blocks)).collect();
    assert_eq!(notes, [["[]One"], ["*Two"]]);
    assert_eq!(document.notes[1].mark.as_deref(), Some("*"));
    // A division can have its notes at its end.
    let mut paper = [0; 17];
    paper[1] = 0x40;
    paper[2..16]
        .copy_from_slice(&[0x3d, 0xe0, 0x2f, 0xd0, 0xff, 0xff, 5, 0xa0, 0x32, 0xa0, 7, 8, 0x21, 0xc0]);
    paper[16] = 1;
    let document = Made { divisions: vec![(11, &paper)], ..made }.open_well();
    assert!(document.notes.iter().all(|note| note.kind == NoteKind::Endnote));
}

#[test]
fn pictures() {
    // A picture of 72 by 36 points with nothing in it, 28 points from the margin.
    let picture = [0, 28, 0, 0, 0, 0, 0, 12, 0, 0, 0, 0, 0, 36, 0, 72, 0x11, 1, 13, 0xff];
    let bytes = [b"one\r", &picture[..], b"two\r"].concat();
    let mut said = [0; 17];
    said[16] = 8;
    let made = Made { rulers: vec![(4, &[]), (20, &said), (4, &[])], ..text(&bytes) };
    let document = made.open_well();
    let all = body(&document);
    assert_eq!(all.len(), 3);
    let InlineKind::Picture(placed) = &all[1].inlines[0].kind else { panic!("{:?}", all[1]) };
    assert_eq!((placed.width, placed.height), (Some(Length::points(72)), Some(Length::points(36))));
    assert_eq!(all[1].props.left, Some(Length::points(28)));
    assert_eq!(document.pictures[0].kind, PictureKind::Pict);
    assert_eq!(document.pictures[0].data[..], picture[6..]);
    assert_eq!([text_of(all[0]), text_of(all[2])], ["one", "two"]);
    // In the middle it does not say where.
    said[1] = 0x40;
    let made = Made { rulers: vec![(4, &[]), (20, &said), (4, &[])], ..text(&bytes) };
    let document = made.open_well();
    let props = &body(&document)[1].props;
    assert_eq!((props.left, props.alignment), (None, Some(Alignment::Center)));
    // One without a size is told.
    let made = Made { rulers: vec![(4, &[]), (8, &said), (16, &[])], ..text(&bytes) };
    assert!(made.open().1.contains(&(What::Picture, How::Dropped, 1)));
}

#[test]
fn others_that_start_the_same() {
    let bytes = text(b"Text\r").bytes();
    // A glossary, and what a printer can do.
    for kind in [1, 3] {
        let mut other = bytes.clone();
        other[3] = kind;
        assert_eq!(File::parse(&other).unwrap_err(), Error::NotThisFormat);
    }
    assert!(!is_mac_word(&bytes[..100]));
    // The end of the text is beyond the file.
    let mut short = bytes;
    short.truncate(PAGE + 3);
    let file = File::parse(&short).unwrap();
    let (document, losses) = read(&file, &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["Tex"]);
    assert!(losses.iter().any(|loss| loss.what == What::Damage));
}

#[test]
fn damage_does_no_harm() {
    let special: &[u8] = &[0x80, 2, 18, 2, 0, 6];
    let made = Made {
        looks: vec![(4, &[]), (1, special), (6, &[])],
        rulers: vec![(10, &[0, 0x40]), (11, &[])],
        notes: vec![[4, 11]],
        divisions: vec![(10, &[0, 0x40, 0x3d, 0xe0])],
        ..text(b"Text\x05, *.\r\r\x05One\r*Two\r")
    };
    let bytes = made.bytes();
    let try_it = |bytes: &[u8]| drop(open(bytes, &Limits::default()));
    for at in 0..bytes.len() {
        try_it(&bytes[..at]);
        for value in [0, 1, 0x7f, 0xff] {
            let mut damaged = bytes.clone();
            damaged[at] = value;
            try_it(&damaged);
        }
    }
}
