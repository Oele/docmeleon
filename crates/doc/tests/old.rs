//! Files as Word 6 and 95 have them, made by hand.

use docmeleon_core::{Error, Length, Limits, Losses, What};
use docmeleon_doc::{File, open};
use docmeleon_text::*;

/// A stretch of text, with what is said of its characters and of the paragraph that ends in it.
#[derive(Clone, Default)]
struct Part {
    text: Vec<u8>,
    chars: Vec<u8>,
    paras: Vec<u8>,
    style: u16,
}

fn part(text: &[u8]) -> Part {
    Part { text: text.into(), ..Part::default() }
}

/// A file in one stream.
struct Made {
    parts: Vec<Part>,
    /// Character sets and names.
    fonts: Vec<(u8, &'static [u8])>,
    styles: Vec<Vec<u8>>,
    /// What the only section says.
    section: Vec<u8>,
    /// Other tables by their numbers.
    tables: Vec<(usize, Vec<u8>)>,
    lengths: Option<[u32; 8]>,
    mark: u16,
    version: u16,
    language: u16,
    flags: u16,
    is_of_mac: bool,
    /// Whether the tables name all pages with looks, and not only the first.
    names_pages: bool,
}

fn words(all: impl IntoIterator<Item = u16>) -> Vec<u8> {
    all.into_iter().flat_map(u16::to_le_bytes).collect()
}

fn longs(all: impl IntoIterator<Item = u32>) -> Vec<u8> {
    all.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// A style of paragraphs with what it says.
fn style(own: &[u8], known: u16, base: Option<u16>, paras: &[u8], chars: &[u8]) -> Vec<u8> {
    let mut out = words([known, 1 | base.unwrap_or(0xfff) << 4, 2, 0]);
    out.push(own.len() as u8);
    out.extend(own);
    out.push(0);
    for (says, before) in [(paras, &[0, 0][..]), (chars, &[])] {
        out.resize(out.len().next_multiple_of(2), 0);
        out.extend(words([(before.len() + says.len()) as u16]));
        out.extend(before);
        out.extend(says);
    }
    out
}

/// A page with what is said of one stretch.
fn page(ends: [u32; 2], said: &[u8], each: usize) -> Vec<u8> {
    let mut page = longs(ends);
    page.resize(512, 0);
    if !said.is_empty() {
        let at = 400 - 2 * said.len().div_ceil(2);
        page[at..at + said.len()].copy_from_slice(said);
        page[8] = (at / 2) as u8;
    }
    assert!(8 + each < 100);
    page[511] = 1;
    page
}

impl Made {
    fn new(parts: Vec<Part>) -> Made {
        Made {
            parts,
            fonts: vec![(0, b"Times New Roman")],
            styles: vec![style(b"Normal", 0, None, &[], &[])],
            section: Vec::new(),
            tables: Vec::new(),
            lengths: None,
            mark: 0xa5dc,
            version: 101,
            language: 0x409,
            flags: 0,
            is_of_mac: false,
            names_pages: true,
        }
    }

    fn stream(&self) -> Vec<u8> {
        const START: usize = 0x300;
        let mut main = vec![0; START];
        let mut places = vec![START as u32];
        for part in &self.parts {
            main.extend(&part.text);
            places.push(main.len() as u32);
        }
        let end = main.len();
        let total = (end - START) as u32 / if self.flags & 0x1000 != 0 { 2 } else { 1 };
        let count = self.parts.len() as u16;
        // Each stretch has a page of its own.
        main.resize(end.next_multiple_of(512), 0);
        let first = (main.len() / 512) as u16;
        let ends = |k: usize| [places[k], places[k + 1]];
        for (k, part) in self.parts.iter().enumerate() {
            let said = if part.chars.is_empty() { vec![] } else { vec![part.chars.len() as u8] };
            main.extend(page(ends(k), &[said, part.chars.clone()].concat(), 1));
        }
        for (k, part) in self.parts.iter().enumerate() {
            let mut said = [words([part.style]), part.paras.clone()].concat();
            said.resize(said.len().next_multiple_of(2), 0);
            main.extend(page(ends(k), &[vec![(said.len() / 2) as u8], said].concat(), 7));
        }
        let pages = |first: u16| {
            if self.names_pages {
                [longs(places.iter().copied()), words(first..first + count)].concat()
            } else {
                [longs([places[0], end as u32]), words([first])].concat()
            }
        };

        let mut sheet = words([14, self.styles.len() as u16, 8, 1, 75, 15, 0, 0]);
        for style in &self.styles {
            sheet.extend(words([style.len() as u16]));
            sheet.extend(style);
        }
        let mut fonts = vec![0, 0];
        for (charset, name) in &self.fonts {
            fonts.extend([name.len() as u8 + 6, 0x12, 0x90, 1, *charset, 0]);
            fonts.extend(*name);
            fonts.push(0);
        }
        let len = fonts.len() as u16;
        fonts[..2].copy_from_slice(&len.to_le_bytes());
        let section = main.len() as u32;
        main.extend([words([self.section.len() as u16]), self.section.clone()].concat());
        let sections = [longs([0, total]), words([0]), longs([section]), vec![0; 6]].concat();

        let mut tables = vec![(1, sheet), (6, sections), (12, pages(first)), (13, pages(first + count))];
        tables.push((15, fonts));
        tables.extend(self.tables.clone());
        for (which, own) in tables {
            let place = if which < 38 { 0x58 + 8 * which } else { 0x192 + 8 * (which - 38) };
            let pair = longs([main.len() as u32, own.len() as u32]);
            main[place..place + 8].copy_from_slice(&pair);
            main.extend(own);
        }
        let mut put = |at: usize, bytes: Vec<u8>| main[at..at + bytes.len()].copy_from_slice(&bytes);
        put(0, words([self.mark, self.version, 0, self.language, 0, self.flags]));
        if self.is_of_mac {
            put(0x14, words([256, 256]));
        }
        put(0x18, longs([START as u32, end as u32]));
        put(0x34, longs(self.lengths.unwrap_or([total, 0, 0, 0, 0, 0, 0, 0])));
        put(0x18a, words([first, first + count, count, count]));
        main
    }

    fn bytes(&self) -> Vec<u8> {
        File::from_streams([("WordDocument", self.stream())]).unwrap().to_bytes()
    }

    fn open(&self) -> (Document, Losses) {
        open(&self.bytes(), &Limits::default()).unwrap()
    }
}

fn text_of(inlines: &[Inline]) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.to_string(),
        InlineKind::Field(field) => format!("[{}]", text_of(&field.result)),
        InlineKind::Note(id) => format!("<note {}>", id.0),
        InlineKind::NoteNumber => "<number>".into(),
        InlineKind::Bookmark(mark) => format!("<{mark:?}>"),
        _ => "<other>".into(),
    };
    inlines.iter().map(one).collect()
}

fn text(blocks: &[Block]) -> String {
    let one = |block: &Block| match block {
        Block::Paragraph(paragraph) => text_of(&paragraph.inlines),
        Block::Table(_) => "<table>".into(),
    };
    blocks.iter().map(one).collect::<Vec<_>>().join("|")
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.filter_map(|block| if let Block::Paragraph(own) = block { Some(own) } else { None }).collect()
}

#[test]
fn text_with_its_looks() {
    let mut made = Made::new(vec![
        Part { chars: vec![0x55, 1, 0x63, 28, 0, 0x5d, 1, 0], ..part(b"Gr\xf6\xdfe ") },
        // In the middle, 36 points from the left; red.
        Part { chars: vec![0x62, 6], paras: vec![0x05, 1, 0x11, 0xd0, 2], style: 1, ..part(b"\x93x\x94\r") },
        part(b"last\r"),
    ]);
    made.fonts.push((0, b"Arial"));
    made.styles.push(style(b"\xdcberschrift", 1, Some(0), &[0x15, 240, 0], &[0x56, 1]));
    // A page of 5 by 6 inches, in two columns.
    made.section =
        [&[0xa4][..], &7200_u16.to_le_bytes(), &[0xa5], &8640_u16.to_le_bytes(), &[0x90, 1, 0]].concat();
    for (names_pages, version) in [(true, 104), (false, 101)] {
        (made.names_pages, made.version) = (names_pages, version);
        let (document, losses) = made.open();
        assert!(losses.is_empty(), "{losses:?}");
        assert_eq!(text(&document.sections[0].blocks), "Größe “x”|last");
        let all = paragraphs(&document);
        assert_eq!(all[0].props.alignment, Some(Alignment::Center));
        assert_eq!(all[0].props.left, Some(Length::points(36)));
        let style = &document.styles[all[0].style.unwrap().0 as usize];
        assert_eq!(style.paras.above, Some(Length::points(12)));
        assert_eq!(style.chars.italic, Some(true));
        let looks = &all[0].inlines[0].props;
        assert_eq!((looks.bold, looks.size), (Some(true), Some(Length::points(14))));
        assert_eq!(all[0].inlines[1].props.bold, None);
        assert!(all[0].inlines[1].props.color.is_some());
        let page = &document.sections[0].page;
        assert_eq!((page.width, page.height), (Length::points(360), Length::points(432)));
        assert_eq!(document.sections[0].columns.count, 2);
        assert_eq!(looks.font.as_deref(), Some("Arial"));
    }
}

#[test]
fn letters_go_by_their_font() {
    let font = |n: u8| vec![0x5d, n, 0];
    let parts = vec![
        Part { chars: font(1), ..part(b"\xcf\xf0 ") },
        Part { chars: font(2), ..part(b"\x93\xfa\x96{ ") },
        part(b"\xe9\r"),
        // The font of the style, and text that says itself that it is of Windows.
        Part { style: 1, ..part(b"\xe4\r") },
        Part { chars: vec![0x49, 1, 0, 0], ..part(b"\xe9\r") },
    ];
    let mut made = Made::new(parts);
    made.fonts.extend([(204, &b"Arial Cyr"[..]), (128, b"\x82l\x82r")]);
    made.styles.push(style(b"Other", 0xffe, Some(0), &[], &font(1)));
    assert_eq!(text(&made.open().0.sections[0].blocks), "Пр 日本 é|д|é");
    let font = paragraphs(&made.open().0)[0].inlines[1].props.font.clone();
    assert_eq!(font.as_deref(), Some("ＭＳ"));
    // Only the name of the font tells.
    made.fonts[1].0 = 0;
    assert_eq!(text(&made.open().0.sections[0].blocks), "Пр 日本 é|д|é");
    made.fonts[1].0 = 204;
    made.is_of_mac = true;
    assert_eq!(text(&made.open().0.sections[0].blocks), "Пр 日本 È|д|é");
    // The usual letters of Windows in Greek.
    (made.is_of_mac, made.language) = (false, 0x408);
    assert_eq!(text(&made.open().0.sections[0].blocks), "Пр 日本 ι|д|ι");
}

#[test]
fn letters_with_two_bytes() {
    let mut made = Made::new(vec![part(&[b'a', 0, 0xfa, 0x93, 0x7b, 0x96, 0xb1, 0x20, 13, 0])]);
    (made.mark, made.flags) = (0xa697, 0x1000);
    made.fonts.push((128, b"\x82l\x82r"));
    let (document, losses) = made.open();
    assert_eq!(text(&document.sections[0].blocks), "a日本ｱ");
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn text_from_right_to_left() {
    let mut made = Made::new(vec![Part {
        chars: vec![0x4f, 1, 0x81, 0x6f, 1, 1, 0x74, 2, 40, 0],
        paras: vec![0x40, 1, 1],
        ..part(b"\xf9\xec\r")
    }]);
    made.language = 0x40d;
    let (document, losses) = made.open();
    assert_eq!(text(&document.sections[0].blocks), "של");
    let paragraph = paragraphs(&document)[0];
    let looks = &paragraph.inlines[0].props;
    assert_eq!((looks.bold, looks.size), (Some(true), Some(Length::points(20))));
    assert_eq!(paragraph.props.right_to_left, Some(true));
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn tables_with_lines() {
    // A row of two cells of an inch and of two, with lines of three quarters of a point.
    let mut row = vec![0x18, 1, 0x19, 1, 0xbb];
    row.extend([9, 0].repeat(6));
    row.extend([0xbe, 28, 0, 2, 0, 0, 0xa0, 5, 0xe0, 0x10]);
    row.extend([&[0, 0][..], &[9, 0].repeat(4)].concat().repeat(2));
    // The second one is grey.
    row.extend([0xbf, 4, 0, 0, 0, 4]);
    let cell = |text: &[u8]| Part { paras: vec![0x18, 1], ..part(text) };
    let end = Part { paras: row, ..part(b"\x07") };
    let made = Made::new(vec![cell(b"a\x07"), cell(b"b\x07"), end, part(b"c\r")]);
    let (document, losses) = made.open();
    assert!(losses.is_empty(), "{losses:?}");
    let blocks = &document.sections[0].blocks;
    assert_eq!(text(blocks), "<table>|c");
    let Block::Table(table) = &blocks[0] else { panic!() };
    let cells = &table.rows[0].cells;
    assert_eq!(cells.iter().map(|cell| text(&cell.blocks)).collect::<Vec<_>>(), ["a", "b"]);
    let widths: Vec<_> = cells.iter().map(|cell| cell.width).collect();
    assert_eq!(widths, [Length::points(72), Length::points(144)]);
    assert_eq!(cells[0].borders.top.map(|line| line.width), Some(Length::twips(15)));
    assert_ne!(cells[0].fill, cells[1].fill);
}

#[test]
fn headers_notes_and_places() {
    // The main text; the note; and the headers: one for the footnotes, those of the section, and one more.
    let mut made = Made::new(vec![
        part(b"a"),
        Part { chars: vec![0x75, 1], ..part(b"\x02") },
        part(b"bc\r"),
        Part { chars: vec![0x75, 1], ..part(b"\x02") },
        part(b" note\r"),
        part(b"--\r\rtop\r\rbottom\r\r\r\r"),
    ]);
    made.lengths = Some([5, 7, 21, 0, 0, 0, 0, 0]);
    // The header and the footer of the other pages.
    made.section = vec![0x99, 2 | 8];
    let mut settings = vec![0; 84];
    settings[1] = 1;
    made.tables = vec![
        (2, [longs([1, 5]), words([1])].concat()),
        (3, longs([0, 7, 8])),
        (11, longs([0, 4, 9, 17, 19])),
        (21, vec![9, 0, 6, b'p', b'l', b'a', b'c', b'\xe9', b's']),
        (22, [longs([2, 5]), words([0, 0])].concat()),
        (23, longs([3, 5])),
        (31, settings),
    ];
    let (document, losses) = made.open();
    assert_eq!(text(&document.sections[0].blocks), "a<note 0><Start(\"placés\")>b<End(\"placés\")>c");
    assert_eq!(text(&document.notes[0].blocks), "<number> note");
    let section = &document.sections[0];
    assert_eq!(text(section.headers.other.as_ref().unwrap()), "top");
    assert_eq!(text(section.footers.other.as_ref().unwrap()), "bottom");
    assert!(section.headers.first.is_none() && section.headers.even.is_none());
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn a_file_that_was_saved_fast() {
    let mut made = Made::new(vec![part(b"world\r"), part(b"Hello ")]);
    made.flags = 4;
    // Two pieces in the other order, the second of which is made bold as a whole, and the first with a row of changes.
    let pieces = [
        longs([0, 6, 12]),
        [words([0]), longs([0x306]), words([0x0155 & 0xff00 | 0x55 << 1])].concat(),
        [words([0]), longs([0x300]), words([1])].concat(),
    ]
    .concat();
    let clx = [&[1, 3, 0, 0x63, 40, 0, 2][..], &longs([pieces.len() as u32]), &pieces].concat();
    made.tables = vec![(33, clx)];
    let (document, losses) = made.open();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(text(&document.sections[0].blocks), "Hello world");
    let inlines = &paragraphs(&document)[0].inlines;
    assert_eq!((inlines[0].props.bold, inlines[0].props.size), (Some(true), None));
    assert_eq!((inlines[1].props.bold, inlines[1].props.size), (None, Some(Length::points(20))));
}

#[test]
fn what_is_not_read() {
    let kind = |change: &dyn Fn(&mut Made)| {
        let mut made = Made::new(vec![part(b"a\r")]);
        change(&mut made);
        let bytes = made.bytes();
        let is_old = made.mark == 0xa5dc;
        assert_eq!((docmeleon_doc::is_doc(&bytes), docmeleon_doc::is_old_doc(&bytes)), (is_old, is_old));
        open(&bytes, &Limits::default()).unwrap_err()
    };
    assert!(matches!(kind(&|made| made.flags = 0x100), Error::Protected));
    assert!(matches!(kind(&|made| made.version = 45), Error::UnsupportedVersion));
    assert!(matches!(kind(&|made| made.version = 0xc1), Error::UnsupportedVersion));
    assert!(matches!(kind(&|made| made.mark = 0xa5db), Error::UnsupportedVersion));
}

#[test]
fn what_is_damaged() {
    // A change that is not known, and tables that are not there.
    let unknown = Part { chars: vec![0x55, 1, 0xf5, 0], ..part(b"a\r") };
    let (document, losses) = Made::new(vec![unknown]).open();
    assert_eq!(paragraphs(&document)[0].inlines[0].props.bold, Some(true));
    assert!(losses.count(What::Damage) > 0);
    let whole = Made::new(vec![part(b"a\rb\r")]).stream();
    for at in (0x58..0x1a0).step_by(8) {
        let mut stream = whole.clone();
        stream[at..at + 8].fill(0x7f);
        let bytes = File::from_streams([("WordDocument", stream)]).unwrap().to_bytes();
        let (document, _) = open(&bytes, &Limits::default()).unwrap();
        assert_eq!(text(&document.sections[0].blocks), "a|b", "{at:x}");
    }
    for len in 0..whole.len() {
        let bytes = File::from_streams([("WordDocument", whole[..len].to_vec())]).unwrap().to_bytes();
        let _ = open(&bytes, &Limits::default());
    }
}
