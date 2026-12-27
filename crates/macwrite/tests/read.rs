//! Files made by hand, byte by byte, after the descriptions of the format.

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_macwrite::{File, LETTERS, Version, is_macwrite, open};
use docmeleon_text::*;

/// An item: its height, its status byte and its content.
type Item = (i16, u8, Vec<u8>);

/// The printer of these files: 80 dots to an inch across and 72 down, paper of 8.5 by 11 inches of which it reaches all but
/// half an inch at the top and a quarter at the bottom.
const RECORD: [i16; 13] = [3, 0, 72, 80, 0, 0, 738, 640, -36, -20, 756, 660, 0x0100];

fn words(words: &[i16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

/// Left and right margin, first line, alignment and tabs.
fn ruler([left, right, first]: [i16; 3], alignment: u8, spacing: u16, tabs: &[i16]) -> Item {
    let mut data = words(&[left, right]);
    data.extend([alignment, tabs.len() as u8]);
    data.extend(spacing.to_be_bytes());
    data.extend(words(&[first]));
    data.extend(words(tabs));
    data.resize(34, 0);
    (0, 0, data)
}

fn plain() -> Item {
    ruler([10, 480, 10], 0, 0, &[])
}

/// A text of so many characters, whose bytes are these, with its looks: where each starts, size, style and font.
fn text_of(count: usize, bytes: &[u8], status: u8, looks: &[(u16, u8, u8, u16)]) -> Item {
    let mut data = (count as u16).to_be_bytes().to_vec();
    data.extend(bytes);
    data.resize(data.len().next_multiple_of(2), 0);
    data.extend((6 * looks.len() as u16).to_be_bytes());
    for (from, size, style, font) in looks {
        data.extend(from.to_be_bytes());
        data.extend([*size, *style]);
        data.extend(font.to_be_bytes());
    }
    (16, status, data)
}

fn text(s: &[u8]) -> Item {
    text_of(s.len(), s, 0, &[(0, 12, 0, 3)])
}

fn picture(frame: [i16; 4]) -> Item {
    (frame[0] - frame[2], 0, [words(&frame), vec![7; 12]].concat())
}

fn page_break() -> Item {
    (-1, 0, [&[0; 10], &b"MAGICPIC"[..]].concat())
}

struct Made {
    main: Vec<Item>,
    header: Vec<Item>,
    footer: Vec<Item>,
    /// Whether there are a title page, a footer and a header.
    has: [bool; 3],
    first_page: i16,
    record: Vec<u8>,
    /// Where the page number, the date and the time are in the header, down and across.
    icons: [[i16; 2]; 3],
}

impl Made {
    fn new(main: Vec<Item>) -> Made {
        Made {
            main,
            header: vec![plain(), text(b"")],
            footer: vec![plain(), text(b"")],
            has: [false; 3],
            first_page: 1,
            record: words(&RECORD),
            icons: [[-14, 30]; 3],
        }
    }

    fn windows(&self) -> [&Vec<Item>; 3] {
        [&self.main, &self.header, &self.footer]
    }

    fn icons(&self, is_header: bool) -> Vec<u8> {
        words(&if is_header { self.icons } else { [[-14, 30]; 3] }.concat())
    }

    /// As MacWrite 4.5 and later have it: the items, and behind them for each window where they are.
    fn new_file(&self) -> Vec<u8> {
        let mut out = words(&[6]);
        out.extend(words(&self.windows().map(|window| window.len() as i16)));
        out.extend([self.has[0].into(), 0, 0, self.has[1].into(), self.has[2].into(), 0, 0, 0]);
        out.extend(words(&[self.first_page]));
        out.resize(40, 0);
        out.extend(&self.record);
        out.resize(160 + 3 * 46, 0);
        for (window, at) in self.windows().into_iter().zip([252, 206, 160]) {
            let (mut entries, mut top) = (Vec::new(), 0);
            for (height, status, data) in window {
                let place = (out.len() as u32).to_be_bytes();
                entries.extend(words(&[*height, top]));
                entries.extend([1, 0, 0, 0, *status, place[1], place[2], place[3]]);
                entries.extend(words(&[data.len() as i16, 0]));
                top += height.abs();
                out.extend(data);
                out.resize(out.len().next_multiple_of(2), 0);
            }
            let place = (out.len() as u32).to_be_bytes();
            out[at + 12..at + 16].copy_from_slice(&place);
            out[at + 16..at + 18].copy_from_slice(&(entries.len() as u16).to_be_bytes());
            out[at + 24..at + 36].copy_from_slice(&self.icons(at == 206));
            // Icons count without the heights of rulers.
            out[at + 41] = 0xff;
            out.extend(entries);
        }
        out
    }

    /// As MacWrite 2.2 has it: entries of 8 bytes first, and then the items, each with its kind and its length.
    fn old_file(&self) -> Vec<u8> {
        let count: usize = self.windows().iter().map(|window| window.len()).sum();
        let mut out = words(&[3, (242 + 8 * count) as i16]);
        out.extend(words(&self.windows().map(|window| window.len() as i16)));
        out.extend([self.has[0].into(), 0, 0, self.has[1].into(), self.has[2].into(), 0, 0, 0]);
        out.extend(words(&[self.first_page]));
        out.extend(&self.record);
        out.resize(20 + 120, 0);
        for is_header in [false, true, false] {
            out.extend([0; 12]);
            out.extend(self.icons(is_header));
            out.extend([0; 10]);
        }
        for window in self.windows() {
            let mut top = 0;
            for (height, ..) in window {
                out.extend(words(&[*height, top, 0, 0]));
                top += height.abs();
            }
        }
        for (height, _, data) in self.windows().into_iter().flatten() {
            let kind = match height {
                0 => 0,
                1.. => 1,
                _ => 2,
            };
            out.extend(words(&[kind, data.len() as i16]));
            out.extend(data);
        }
        out
    }

    fn open(&self) -> (Document, Losses) {
        open(&self.new_file(), &Limits::default()).expect("a document")
    }
}

fn read(main: Vec<Item>) -> (Vec<Paragraph>, Losses) {
    let (document, losses) = Made::new(main).open();
    (paragraphs(&document.sections[0].blocks), losses)
}

fn paragraphs(blocks: &[Block]) -> Vec<Paragraph> {
    let paragraph = |block: &Block| match block {
        Block::Paragraph(p) => p.clone(),
        Block::Table(_) => panic!("MacWrite has no tables"),
    };
    blocks.iter().map(paragraph).collect()
}

/// The text of a paragraph, with `^` for a tab, `[P]`, `[D]` and `[T]` for fields and `*` for a picture.
fn words_of(p: &Paragraph) -> String {
    let word = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "^".to_owned(),
        InlineKind::Picture(_) => "*".to_owned(),
        InlineKind::Field(field) => format!("[{}]", &format!("{:?}", field.kind)[..1]),
        other => panic!("{other:?}"),
    };
    p.inlines.iter().map(word).collect()
}

fn texts(all: &[Paragraph]) -> Vec<String> {
    all.iter().map(words_of).collect()
}

fn inches(n: i64, of: i64) -> Option<Length> {
    Some(Length::from_smallest(Length::PER_INCH * n / of))
}

#[test]
fn what_is_macwrite() {
    let made = Made::new(vec![plain(), text(b"Hello")]);
    assert_eq!(File::parse(&made.new_file()).unwrap().version(), Version::New);
    assert_eq!(File::parse(&made.old_file()).unwrap().version(), Version::Old);
    assert_eq!(File::parse(&made.new_file()).unwrap().to_bytes(), made.new_file());
    for other in [&b""[..], b"\0", b"\0\x06", b"\0\x03", b"{\\rtf1 }", &[0; 400], b"\0\x06\0\x01\0\x01\0\x01"]
    {
        assert!(!is_macwrite(other));
        assert_eq!(File::parse(other), Err(Error::NotThisFormat));
    }
    // Cut off before the places of the items there is nothing to go by.
    let file = made.new_file();
    assert!(!is_macwrite(&file[..320]));
}

#[test]
fn both_versions_say_the_same() {
    let mut made = Made::new(vec![
        ruler([0, 400, 40], 3, 1, &[200, -300]),
        text_of(9, b"plain bol", 0, &[(0, 12, 0, 20), (6, 12, 1, 20)]),
        page_break(),
        picture([0, 40, 50, 140]),
        text(b"end"),
    ]);
    made.header = vec![plain(), text(b"Page ")];
    made.has = [true, false, true];
    made.icons[0] = [3, 45];
    made.first_page = 7;
    let limits = Limits::default();
    let (new, losses) = open(&made.new_file(), &limits).unwrap();
    assert!(losses.is_empty());
    let (old, losses) = open(&made.old_file(), &limits).unwrap();
    assert!(losses.is_empty());
    assert_eq!(
        format!("{old:#?}").lines().collect::<Vec<_>>(),
        format!("{new:#?}").lines().collect::<Vec<_>>()
    );
    let section = &new.sections[0];
    assert_eq!((section.first_page, section.first_page_differs), (Some(7), true));
    assert_eq!(texts(&paragraphs(section.headers.other.as_ref().unwrap())), ["Page [P]"]);
    assert_eq!((&section.headers.first, &section.footers), (&None, &Bands::default()));
    assert_eq!(texts(&paragraphs(&section.blocks)), ["plain bol", "*", "end"]);
}

#[test]
fn packed_text() {
    // Half a byte for each of the usual letters: t, h, e, space, and then a whole one for B.
    let packed = [0x2b, 0x10, 0xf4, 0x20];
    let letters = |file: File<'_>| {
        let (document, losses) = docmeleon_macwrite::read(&file, &Limits::default()).unwrap();
        assert!(losses.is_empty());
        texts(&paragraphs(&document.sections[0].blocks))
    };
    assert_eq!([LETTERS[2], LETTERS[11], LETTERS[1], LETTERS[0]], *b"the ");
    let file = Made::new(vec![plain(), text_of(5, &packed, 8, &[(0, 12, 0, 3)])]).new_file();
    assert_eq!(letters(File::parse(&file).unwrap()), ["the B"]);
    // A file in another language can have letters of its own.
    let own = *b"_abcdefghijklmn";
    assert_eq!(letters(File::parse(&file).unwrap().with_letters(own)), ["bka_B"]);
}

#[test]
fn looks() {
    let looks = [(0, 12, 0, 3), (1, 24, 0x1f, 20), (2, 12, 0x20, 3), (3, 12, 0x60, 3), (4, 0, 0, 999)];
    let (all, losses) = read(vec![plain(), text_of(5, b"abcde", 0, &looks), text(b" and most of the text")]);
    // What most of the text has is the document's; the last letter's font has no name and so is Geneva.
    let kinds: Vec<_> = all[0].inlines.iter().map(|inline| (&inline.kind, inline.props.clone())).collect();
    let plain = CharProps::default();
    let big = CharProps {
        font: Some("Times".into()),
        size: Some(Length::points(24)),
        bold: Some(true),
        italic: Some(true),
        underline: Some(Underline::Single),
        outline: Some(true),
        shadow: Some(true),
        ..plain.clone()
    };
    let at = |position| CharProps { position: Some(position), ..plain.clone() };
    let text = |s: &str| InlineKind::Text(s.to_owned());
    let expected = [
        (&text("a"), plain.clone()),
        (&text("b"), big),
        (&text("c"), at(Position::Super)),
        (&text("d"), at(Position::Sub)),
        (&text("e and most of the text"), plain.clone()),
    ];
    // The first text has no carriage return, so the second goes on in it.
    assert_eq!(all.len(), 1);
    assert_eq!(kinds, expected);
    assert_eq!(losses.count(What::Font), 1);
}

#[test]
fn characters() {
    let looks = [(0, 12, 0, 3), (4, 12, 0, 0), (7, 12, 0, 23), (9, 12, 0, 3)];
    let (all, losses) = read(vec![plain(), text_of(12, b"\x8e\xdb\xf0\0\x11\x12Qa \x07\xcab", 0, &looks)]);
    // The sign for any money, the apple; the signs of Chicago; a code of Symbol; and two control characters less.
    assert_eq!(texts(&all), ["é¤\u{f8ff}⌘✓Q\u{f061} \u{a0}b"]);
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(lost, [(What::Character, How::Dropped, 2)]);
}

#[test]
fn rulers() {
    let (document, losses) = Made::new(vec![
        ruler([10, 480, 10], 0, 0, &[]),
        text(b"Most of the text is here, and so the page's margins are this ruler's.\r"),
        ruler([20, 440, 0], 1, 2, &[160, -240, 0]),
        text(b"in\r"),
        text_of(2, b"o\r", 0x42, &[(0, 12, 0, 3)]),
        ruler([10, 480, 10], 3, 0x8001, &[]),
        text(b"six\r"),
        ruler([300, 310, 300], 0, 9, &[]),
        text(b"no room"),
    ])
    .open();
    assert!(losses.is_empty());
    let page = &document.sections[0].page;
    // Places are from an inch from the paper's left edge, 80 to an inch.
    assert_eq!([Some(page.margins.left), Some(page.margins.right)], [inches(90, 80), inches(120, 80)]);
    assert_eq!([Some(page.width), Some(page.height)], [inches(680, 80), inches(792, 72)]);
    // The text starts where the printer does.
    assert_eq!([Some(page.margins.top), Some(page.margins.bottom)], [inches(36, 72), inches(18, 72)]);
    let all = paragraphs(&document.sections[0].blocks);
    let props: Vec<_> = all.into_iter().map(|p| p.props).collect();
    assert_eq!(props[0], ParaProps::default());
    let tab = |n, kind| TabStop { position: inches(n, 80).unwrap(), kind, ..TabStop::default() };
    let second = ParaProps {
        alignment: Some(Alignment::Center),
        left: inches(10, 80),
        right: inches(40, 80),
        first_line: inches(-20, 80),
        line_spacing: Some(LineSpacing::Multiple(Lines::new(2, 1))),
        tabs: Some(vec![tab(-10, TabKind::Left), tab(150, TabKind::Left), tab(230, TabKind::Decimal)]),
        ..ParaProps::default()
    };
    assert_eq!(props[1], second);
    // A text can have an alignment of its own.
    assert_eq!(props[2], ParaProps { alignment: Some(Alignment::Right), ..second });
    let six = LineSpacing::Exactly(Length::points(18));
    let expected = (Some(Alignment::Justify), Some(six), None);
    assert_eq!((props[3].alignment, props[3].line_spacing, props[3].left), expected);
    assert_eq!(props[4], ParaProps::default());
}

#[test]
fn texts_and_carriage_returns() {
    let main =
        vec![plain(), text(b"one\rtwo\r"), text(b"open"), text(b" goes on\r"), text(b"next"), text(b"\r")];
    // An empty text after an open one is a line that is to be seen.
    assert_eq!(texts(&read(main).0), ["one", "two", "open goes on", "next", ""]);
    assert_eq!(texts(&read(vec![plain(), text(b"")]).0), [""]);
}

#[test]
fn page_breaks() {
    let main = vec![
        plain(),
        page_break(),
        text(b"a\r"),
        page_break(),
        page_break(),
        plain(),
        text(b"b"),
        page_break(),
    ];
    let (all, _) = read(main);
    let pages: Vec<_> = all.iter().map(|p| (words_of(p), p.props.page_break_before == Some(true))).collect();
    let expected = [("", false), ("a", true), ("", true), ("b", true), ("", true)];
    assert_eq!(pages, expected.map(|(text, starts)| (text.to_owned(), starts)));
}

#[test]
fn pictures() {
    let (document, losses) = Made::new(vec![
        plain(),
        picture([0, 10, 30, 110]),
        picture([0, 90, 30, 190]),
        ruler([10, 480, 10], 1, 0, &[]),
        picture([0, 195, 30, 295]),
        picture([0, 10, 30, 10]),
        text(b"end"),
    ])
    .open();
    assert_eq!(losses.count(What::Picture), 1);
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(texts(&all), ["*", "*", "*", "", "end"]);
    // At the ruler's place, 80 dots from it, and in the middle.
    let places: Vec<_> = all.iter().take(3).map(|p| (p.props.left, p.props.alignment)).collect();
    assert_eq!(places, [(None, None), (inches(1, 1), None), (None, Some(Alignment::Center))]);
    assert_eq!(document.pictures.len(), 3);
    assert_eq!(
        (document.pictures[0].kind, &document.pictures[0].data[..]),
        (PictureKind::Pict, &[7; 12][..])
    );
    let InlineKind::Picture(placed) = &all[0].inlines[0].kind else { panic!("a picture") };
    assert_eq!((placed.width, placed.height), (Some(Length::points(100)), Some(Length::points(30))));
}

#[test]
fn headers_and_footers() {
    let mut made = Made::new(vec![plain(), text(b"text")]);
    made.header = vec![ruler([10, 480, 10], 0, 0, &[400]), text(b"Title\tpage        of 9\r"), text(b"")];
    made.footer = vec![plain(), text(b"taken out")];
    made.has = [false, false, true];
    made.icons = [[3, 440], [16 + 3, 10], [3, 200]];
    let (document, losses) = made.open();
    assert!(losses.is_empty());
    let section = &document.sections[0];
    // The time is in the room that the tab makes, and so gets one of its own.
    let header = paragraphs(section.headers.other.as_ref().unwrap());
    assert_eq!(texts(&header), ["Title^[T]^page   [P] of 9", "[D]"]);
    let stops: Vec<_> = header[0].props.tabs.iter().flatten().map(|tab| Some(tab.position)).collect();
    assert_eq!(stops, [inches(190, 80), inches(390, 80)]);
    // MacWrite keeps the text of a footer that was taken out, but does not show it.
    assert_eq!(section.footers, Bands::default());
}

#[test]
fn a_record_that_says_nothing() {
    let mut made = Made::new(vec![plain(), text(b"text")]);
    made.record = vec![0; 120];
    let (document, losses) = made.open();
    let page = &document.sections[0].page;
    assert_eq!((page.width, page.height), (Page::default().width, Page::default().height));
    assert_eq!((losses.count(What::Section), document.sections[0].own.len()), (1, 0));
    // One that says all but the dots down.
    let mut record = RECORD;
    record[2] = 0;
    made.record = words(&record);
    assert!(made.open().1.is_empty());
}

#[test]
fn what_is_damaged_is_left_out() {
    let mut made = Made::new(vec![plain(), text(b"one\r"), text(b"two\r"), text(b"three")]);
    made.main[1].2 = vec![0];
    assert_eq!(
        (texts(&read(made.main.clone()).0), made.open().1.count(What::Damage)),
        (vec!["two".into(), "three".into()], 1)
    );
    // Every beginning of a file is a document or none, and no more.
    for file in [made.new_file(), made.old_file()] {
        for len in 0..file.len() {
            assert!(matches!(open(&file[..len], &Limits::default()), Ok(_) | Err(Error::NotThisFormat)));
        }
    }
}
