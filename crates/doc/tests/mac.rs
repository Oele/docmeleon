//! Files as Word 3, 4 and 5 for the Macintosh have them, made by hand.

use docmeleon_core::{Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_doc::{File, is_doc, is_mac_doc, open};
use docmeleon_text::*;

/// A stretch of text, with what is said of its characters and of the paragraph that ends in it.
#[derive(Clone, Default)]
struct Part {
    text: Vec<u8>,
    chars: Vec<u8>,
    style: u8,
    paras: Vec<u8>,
}

fn part(text: &[u8], chars: &[u8]) -> Part {
    Part { text: text.into(), chars: chars.into(), ..Part::default() }
}

fn para(text: &[u8], style: u8, paras: &[u8]) -> Part {
    Part { text: text.into(), chars: Vec::new(), style, paras: paras.into() }
}

/// A style: its number, its name, what it says of characters and of paragraphs, the next one and the one under it.
type Style = (u8, &'static [u8], &'static [u8], &'static [u8], u8, u8);

struct Made {
    /// 3, 4 or 5.
    version: u8,
    parts: Vec<Part>,
    styles: Vec<Style>,
    /// What each section says, and how long it is.
    sections: Vec<(u32, Vec<u8>)>,
    settings: [u16; 16],
    /// Other tables by their numbers.
    tables: Vec<(usize, Vec<u8>)>,
    lengths: Option<[u32; 3]>,
    fonts: Vec<(u16, &'static [u8])>,
    titles: Vec<&'static [u8]>,
    /// What stands at 0x1000.
    picture: Vec<u8>,
}

fn words(all: impl IntoIterator<Item = u16>) -> Vec<u8> {
    all.into_iter().flat_map(u16::to_be_bytes).collect()
}

fn longs(all: impl IntoIterator<Item = u32>) -> Vec<u8> {
    all.into_iter().flat_map(u32::to_be_bytes).collect()
}

fn with_length(own: &[u8]) -> Vec<u8> {
    [&[own.len() as u8], own].concat()
}

const START: usize = 0x100;
const PICTURE: usize = 0x1000;
/// So many styles of Word's own stand before the others.
const KNOWN: u8 = 32;
/// Letter, with an inch at the left and at the right, and half inches as tab stops.
const SETTINGS: [u16; 16] = [15840, 12240, 1440, 1800, 1440, 1800, 0, 720, 0x0200, 1, 1, 1, 0, 0, 0, 0];

impl Made {
    fn new(version: u8, parts: Vec<Part>) -> Made {
        Made {
            version,
            parts,
            styles: vec![(0, b"", &[0, 0x18, 0, 20, 24], &[], 0, 222)],
            sections: Vec::new(),
            settings: SETTINGS,
            tables: Vec::new(),
            lengths: None,
            fonts: Vec::new(),
            titles: Vec::new(),
            picture: Vec::new(),
        }
    }

    /// Pages with what is said of the text, one for each stretch, and the table that names them.
    fn pages(&self, main: &mut Vec<u8>, said: impl Fn(&Part) -> Vec<u8>, is_halved: bool) -> Vec<u8> {
        let (size, unit) = if self.version == 3 { (128, 1) } else { (512, 2) };
        let (mut places, mut numbers) = (vec![START as u32], Vec::new());
        main.resize(main.len().next_multiple_of(size), 0);
        for part in &self.parts {
            let end = places[places.len() - 1] + part.text.len() as u32;
            let mut page = longs([places[places.len() - 1], end]);
            places.push(end);
            page.resize(size, 0);
            let mut own = said(part);
            if !own.is_empty() {
                own.resize(if is_halved { own.len().next_multiple_of(2) } else { own.len() }, 0);
                page[8] = (16 / unit) as u8;
                page[16] = (own.len() / if is_halved { 2 } else { 1 }) as u8;
                page[17..17 + own.len()].copy_from_slice(&own);
            }
            page[size - 1] = 1;
            numbers.push((main.len() / size) as u16);
            main.extend(page);
        }
        [longs(places), words(numbers)].concat()
    }

    fn sheet(&self) -> Vec<u8> {
        let of = |k: u8| {
            let number = k.wrapping_sub(KNOWN);
            self.styles.iter().find(move |style| style.0 == number)
        };
        let count = self.styles.iter().map(|style| style.0.wrapping_add(KNOWN)).max().unwrap() + 1;
        let before = if self.version == 3 { 2 } else { 6 };
        let list = |own: &dyn Fn(&Style) -> Vec<u8>| {
            let all = (0..count).flat_map(|k| of(k).map_or(vec![0xff], |style| with_length(&own(style))));
            let all: Vec<u8> = all.collect();
            [words([all.len() as u16 + 2]), all].concat()
        };
        let mut sheet = words([KNOWN.into()]);
        sheet.extend(list(&|style| style.1.to_vec()));
        sheet.extend(list(&|style| style.2.to_vec()));
        sheet.extend(list(&|style| [&[style.0], &vec![0; before][..], style.3].concat()));
        sheet.extend(words([count.into()]));
        sheet.extend((0..count).flat_map(|k| of(k).map_or([0, 0], |style| [style.4, style.5])));
        sheet
    }

    fn bytes(&self) -> Vec<u8> {
        let is_3 = self.version == 3;
        let mut main = vec![0; START];
        main.extend(self.parts.iter().flat_map(|part| part.text.clone()));
        let end = main.len();
        let total = (end - START) as u32;
        if !self.picture.is_empty() {
            main.resize(PICTURE, 0);
            main.extend(&self.picture);
        }
        let chars = self.pages(&mut main, |part| part.chars.clone(), false);
        let before = if is_3 { 2 } else { 6 };
        let said = |part: &Part| [&[part.style], &vec![0; before][..], &part.paras].concat();
        let paras = self.pages(&mut main, said, !is_3);
        let usual = [(total, Vec::new())];
        let of_sections = if self.sections.is_empty() { &usual[..] } else { &self.sections };
        let (mut places, mut items) = (vec![0], Vec::new());
        for (len, said) in of_sections {
            places.push(places[places.len() - 1] + len);
            items.extend([words([0]), longs([main.len() as u32])].concat());
            main.extend(with_length(said));
        }
        let mut tables =
            vec![(1, self.sheet()), (4, [longs(places), items].concat()), (9, chars), (10, paras)];
        tables.extend(self.tables.clone());
        if !is_3 {
            tables.push((15, words(self.settings)));
        }
        let first = if is_3 { 0x1e } else { 0x40 };
        let mut places: Vec<(usize, Vec<u8>)> =
            tables.into_iter().map(|(which, own)| (first + 6 * which, own)).collect();
        if !self.fonts.is_empty() {
            let each = self
                .fonts
                .iter()
                .flat_map(|(number, name)| [words([0, *number]), with_length(name)].concat());
            places.push((0xc2, [words([self.fonts.len() as u16]), each.collect()].concat()));
        }
        if !self.titles.is_empty() {
            let own = self.titles.iter().flat_map(|title| with_length(title)).collect();
            places.push((0xd4, [vec![0, 0], own].concat()));
        }
        for (place, own) in places {
            let at = [longs([main.len() as u32]), words([own.len() as u16])].concat();
            main[place..place + 6].copy_from_slice(&at);
            main.extend(own);
        }
        let mut put = |at: usize, bytes: Vec<u8>| main[at..at + bytes.len()].copy_from_slice(&bytes);
        let lengths = longs(self.lengths.unwrap_or([total, 0, 0]));
        if is_3 {
            put(0, words([0xfe34]));
            put(0x78, longs([START as u32]));
            put(0x7c, lengths);
            put(0xac, words(self.settings));
        } else {
            put(0, words([0xfe37, if self.version == 4 { 0x1c } else { 0x23 }]));
            put(0x14, longs([START as u32, end as u32]));
            put(0x24, lengths);
        }
        main
    }

    fn open(&self) -> (Document, Losses) {
        open(&self.bytes(), &Limits::default()).unwrap()
    }
}

fn text_of(inlines: &[Inline]) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.to_string(),
        InlineKind::Field(field) => format!("[{:?}]", field.kind),
        InlineKind::Note(id) => format!("<note {}>", id.0),
        InlineKind::NoteNumber => "<number>".into(),
        InlineKind::Picture(_) => "<picture>".into(),
        InlineKind::Tab => "<tab>".into(),
        _ => "<other>".into(),
    };
    inlines.iter().map(one).collect()
}

fn text(blocks: &[Block]) -> String {
    let one = |block: &Block| match block {
        Block::Paragraph(paragraph) => text_of(&paragraph.inlines),
        Block::Table(table) => {
            let of_row =
                |row: &Row| row.cells.iter().map(|cell| text(&cell.blocks)).collect::<Vec<_>>().join(",");
            format!("<{}>", table.rows.iter().map(of_row).collect::<Vec<_>>().join(";"))
        }
    };
    blocks.iter().map(one).collect::<Vec<_>>().join("|")
}

fn all_text(document: &Document) -> String {
    text(&document.sections.iter().flat_map(|section| section.blocks.clone()).collect::<Vec<_>>())
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.filter_map(|block| if let Block::Paragraph(own) = block { Some(own) } else { None }).collect()
}

/// What the text at a place comes to with its styles.
fn look(document: &Document, paragraph: usize, at: usize) -> CharProps {
    let paragraph = paragraphs(document)[paragraph];
    let inline = &paragraph.inlines[at];
    document.chars_at(&inline.props, inline.style, paragraph.style)
}

#[test]
fn text_with_its_looks() {
    // A heading is bold and in the middle, and what a stretch says to be bold in it is not.
    let heading: Style = (255, b"", &[0x80], &[0x05, 1], 0, 0);
    let own: Style = (3, b"Citaat", &[0x40, 0x08, 0, 0, 20], &[0x11, 2, 0xd0], 3, 0);
    for version in 3..=5 {
        let mut made = Made::new(
            version,
            vec![
                part(b"Gr\x9a\xa7e ", &[]),
                Part { style: 255, ..part(b"thin\r", &[0x80]) },
                // Red, with a line under each word, raised by 3 points, in Geneva.
                Part { style: 3, ..part(b"red\r", &[0, 0x36, 0, 3, 0, 6, 0, 0x54]) },
                para(b"wide\r", 0, &[0x14, 0xfe, 0xd4]),
            ],
        );
        made.styles.extend([heading, own]);
        let (document, losses) = made.open();
        assert!(losses.is_empty(), "{version}: {losses:?}");
        assert_eq!(all_text(&document), "Größe thin|red|wide");
        let all = paragraphs(&document);
        assert_eq!(document.styles[all[0].style.unwrap().0 as usize].name, "Heading 1");
        assert_eq!(document.styles[all[1].style.unwrap().0 as usize].name, "Citaat");
        let looks = [look(&document, 0, 0), look(&document, 0, 1), look(&document, 1, 0)];
        assert_eq!(looks[0].font.as_deref(), Some("Times"));
        assert_eq!((looks[0].bold, looks[1].bold), (Some(true), Some(false)));
        assert_eq!(looks[0].size, Some(Length::points(12)));
        let red = &looks[2];
        assert_eq!((red.italic, red.size), (Some(true), Some(Length::points(10))));
        assert_eq!(red.color, Some(docmeleon_core::Color::Rgb(Rgb::from_bytes([255, 0, 0]))));
        assert_eq!((red.font.as_deref(), red.underline), (Some("Geneva"), Some(Underline::Words)));
        assert_eq!(all[2].props.line_spacing, Some(LineSpacing::Exactly(Length::points(15))));
        let page = &document.sections[0].page;
        assert_eq!((page.width, page.margins.left), (Length::points(612), Length::points(90)));
    }
}

#[test]
fn text_that_says_nothing() {
    let mut made = Made::new(5, vec![para(b"a\tb\r", 0, &[0x0f, 8, 0, 2, 2, 0xd0, 5, 0xa0, 0x20, 0x44])]);
    made.styles[0].2 = &[];
    let (document, losses) = made.open();
    assert!(losses.is_empty(), "{losses:?}");
    let own = look(&document, 0, 0);
    assert_eq!((own.font.as_deref(), own.size), (Some("New York"), Some(Length::points(12))));
    let tab = |points, kind, leader| TabStop { position: Length::points(points), kind, leader };
    let tabs = [tab(36, TabKind::Center, TabLeader::None), tab(72, TabKind::Right, TabLeader::Dots)];
    assert_eq!(paragraphs(&document)[0].props.tabs.as_deref(), Some(&tabs[..]));
}

#[test]
fn fonts_by_their_numbers() {
    let looks = [[0, 0x10, 0, 200], [0, 0x10, 0, 0], [0, 0x10, 0, 23]];
    let mut made =
        Made::new(5, vec![part(b"a", &looks[0]), part(b"\x11\x14", &looks[1]), part(b"b\r", &looks[2])]);
    made.fonts.push((200, b"Optima"));
    made.titles = vec![b"Title", b"", b"Someone", b"1", b"one, two"];
    let (document, losses) = made.open();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(look(&document, 0, 0).font.as_deref(), Some("Optima"));
    // Keys of the keyboard are signs of Chicago, and the letters of Symbol stand for others.
    assert_eq!(all_text(&document), "a⌘\u{f8ff}\u{f062}");
    let info = &document.info;
    assert_eq!((info.title.as_deref(), info.subject.as_deref()), (Some("Title"), None));
    assert_eq!((info.author.as_deref(), info.keywords.as_deref()), (Some("Someone"), Some("one, two")));
    // Word 4 does not say what the number of a font stands for.
    made.version = 4;
    let (document, losses) = made.open();
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Font]);
    assert_eq!(look(&document, 0, 0).font.as_deref(), Some("Times"));
}

#[test]
fn tables_with_lines() {
    let in_table = [0x18, 1];
    let mut row = vec![0x18, 1, 0x19, 1, 0x94, 0, 0x6c, 0x98, 0, 28, 2];
    row.extend(words([0, 0x5a0, 0xb40]));
    // The first cell has a thick line above it, and the other one a double one below.
    row.extend(words([0, 0x80, 0, 0, 0]));
    row.extend(words([0, 0, 0, 0x49, 0]));
    let mut parts =
        vec![para(b"one\x07", 0, &in_table), para(b"two\x07", 0, &in_table), para(b"\x07", 0, &row)];
    parts.push(para(b"end\r", 0, &[0x1e, 0, 0x40]));
    let (document, losses) = Made::new(4, parts).open();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(all_text(&document), "<one,two>|end");
    let Block::Table(table) = &document.sections[0].blocks[0] else { panic!() };
    let cells = &table.rows[0].cells;
    let line = |line: &Option<Border>| line.map(|line| (line.kind, line.width));
    assert_eq!(line(&cells[0].borders.top), Some((BorderKind::Single, Length::points(2))));
    assert_eq!(line(&cells[1].borders.bottom), Some((BorderKind::Double, Length::points(1))));
    let end = &paragraphs(&document)[0].props;
    let top = end.borders.as_ref().and_then(|borders| borders.sides.top);
    assert_eq!(line(&top), Some((BorderKind::Single, Length::points(1))));
}

#[test]
fn codes_that_are_cut_off() {
    // Tab stops of which not even the length is there, of which one byte is not, and of which more is not.
    for cut in [&[0x0f][..], &[0x0f, 2, 0], &[0x0f, 9, 0], &[0x0f, 0]] {
        let (document, _) = Made::new(4, vec![para(b"end\r", 0, cut)]).open();
        assert_eq!(all_text(&document), "end");
    }
}

#[test]
fn headers_and_notes() {
    const SPECIAL: [u8; 2] = [0, 0x40];
    for version in 3..=5 {
        let parts = vec![
            part(b"word", &[]),
            part(b"\x05", &SPECIAL),
            part(b".\r", &[]),
            part(b"\x05", &SPECIAL),
            part(b" note\r", &[]),
            part(b"page ", &[]),
            part(b"\x02", &SPECIAL),
            part(b"\r", &[]),
            part(b"\x04\x0b\x10\r\r", &SPECIAL),
        ];
        let mut made = Made::new(version, parts);
        made.lengths = Some([7, 7, 12]);
        // A header and a footer on odd pages; the section goes on where it was, in two columns.
        let code = |code: u8| if version == 3 { code - 0x3f } else { code };
        made.sections = vec![(7, vec![code(0x75), 0, code(0x80), 0x0a, code(0x77), 0, 1])];
        made.tables = vec![(2, longs([4, 7])), (3, longs([0, 7, 8])), (8, longs([0, 7, 11, 12]))];
        let (document, losses) = made.open();
        // One of the signs is not known.
        assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Field], "{version}");
        assert_eq!(all_text(&document), "word<note 0>.");
        assert_eq!(text(&document.notes[0].blocks), "<number> note");
        let section = &document.sections[0];
        assert_eq!((section.start, section.columns.count), (SectionStart::Continuous, 2));
        let of = |band: &Option<Vec<Block>>| band.as_deref().map(text);
        assert_eq!(of(&section.headers.other).as_deref(), Some("page [PageNumber]"));
        assert_eq!(of(&section.footers.other).as_deref(), Some("[Time]<other>"));
        assert_eq!((&section.headers.first, &section.headers.even), (&None, &None));
    }
    // One that the section says nothing of is a header all the same.
    let mut made = Made::new(5, vec![part(b"a\r", &[]), part(b"head\r\r", &[])]);
    (made.lengths, made.tables) = (Some([2, 0, 6]), vec![(8, longs([0, 5, 6]))]);
    let (document, _) = made.open();
    assert_eq!(document.sections[0].headers.other.as_deref().map(text).as_deref(), Some("head"));
}

#[test]
fn a_file_that_was_saved_fast() {
    // The text stands in another order, and one piece of it says to be bold, another one to be of 18 points.
    let mut made = Made::new(4, vec![part(b"world\rHello, ", &[])]);
    let changes = [vec![1], words([2]), vec![0x4a, 36]].concat();
    let places = longs([0, 7, 9, 13]);
    let of = |at: u32, said: u16| [words([0]), longs([START as u32 + at]), words([said])].concat();
    let pieces = [places, of(6, 0x3c01), of(0, 0), of(2, 0x8000)].concat();
    made.tables.push((18, [changes, vec![2], words([pieces.len() as u16]), pieces].concat()));
    let (document, losses) = made.open();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(all_text(&document), "Hello, world");
    let looks = [0, 1, 2].map(|at| look(&document, 0, at));
    assert_eq!(looks.each_ref().map(|look| look.bold), [Some(true), None, None]);
    assert_eq!(looks.map(|look| look.size), [12, 12, 18].map(|size| Some(Length::points(size))));
}

#[test]
fn a_picture_in_the_text() {
    // A picture of 20 by 10 points, of which the last 5 points at the right are cut off.
    let pict = [words([0, 0, 0, 10, 20, 0x1101]), vec![0xff]].concat();
    let own = [longs([16 + pict.len() as u32]), words([0x0800, 1, 0, 0, 10, 20]), pict.clone()].concat();
    let whole = [longs([14 + own.len() as u32]), vec![1, 0], words([0, 0, 10, 15]), own].concat();
    for version in 3..=5 {
        let look = [0, 0x40, 0, 0, 0, 0, 0, 0, 3, 0, 0x10, 0];
        let mut made = Made::new(version, vec![part(b"\x01", &look), part(b"\r", &[])]);
        made.picture = whole.clone();
        let (document, losses) = made.open();
        assert!(losses.is_empty(), "{losses:?}");
        let InlineKind::Picture(placed) = &paragraphs(&document)[0].inlines[0].kind else { panic!() };
        assert_eq!(placed.width.zip(placed.height), Some((Length::points(15), Length::points(10))));
        let picture = &document.pictures[placed.picture.0 as usize];
        assert_eq!((picture.kind, &picture.data[..]), (PictureKind::Pict, &pict[..]));
        assert!(placed.crop.right > Length::ZERO && placed.crop.left == Length::ZERO);
    }
}

#[test]
fn what_is_no_such_file() {
    let limits = Limits::default();
    let made = Made::new(5, vec![part(b"a\r", &[])]).bytes();
    assert!(is_mac_doc(&made) && !is_doc(&made));
    let old = [&[0xfe, 0x32][..], &made[2..]].concat();
    assert!(!is_mac_doc(&old));
    assert_eq!(File::parse(&old, &limits), Err(Error::UnsupportedVersion));
    assert_eq!(open(&made[..0x80], &limits), Err(Error::NotThisFormat));
}

#[test]
fn what_is_damaged() {
    let limits = Limits::default();
    let mut made = Made::new(5, vec![part(b"one\r", &[0x80]), para(b"two\r", 255, &[0x05, 1])]);
    made.styles.push((255, b"", &[0x80], &[0x05, 1], 0, 0));
    let whole = made.bytes();
    let (_, losses) = open(&whole, &limits).unwrap();
    assert!(losses.is_empty());
    // The end is missing.
    let (document, losses) = open(&whole[..0x600], &limits).unwrap();
    assert_eq!(all_text(&document), "one|two");
    assert!(losses.iter().any(|loss| loss.what == What::Damage));
    for len in 0x100..whole.len() {
        let _ = open(&whole[..len], &limits);
    }
    for version in 3..=5 {
        made.version = version;
        let whole = made.bytes();
        for at in 0..whole.len() {
            for bits in [0xff, 0x01, 0x80] {
                let mut other = whole.clone();
                other[at] ^= bits;
                let _ = open(&other, &limits);
            }
        }
    }
}

#[test]
fn a_last_paragraph_without_an_end() {
    let (document, losses) = Made::new(3, vec![para(b"a\r", 0, &[]), para(b"b", 0, &[0x05, 1])]).open();
    assert!(losses.is_empty(), "{losses:?}");
    let all = paragraphs(&document);
    assert_eq!(all_text(&document), "a|b");
    assert_eq!([0, 1].map(|at| all[at].props.alignment), [None, Some(Alignment::Center)]);
}

#[test]
fn signs_in_the_text() {
    let (document, losses) = Made::new(5, vec![part(b"one\ntwo\x0bthree \x06f(1,2)\r", &[])]).open();
    assert_eq!(all_text(&document), "one<other>two<other>three f(1,2)");
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::Field, How::Replaced)]
    );
}

#[test]
fn grounds_that_are_dark() {
    let cell = [0x18, 1];
    let mut row = vec![0x18, 1, 0x19, 1, 0x98, 0, 8, 2];
    row.extend(words([0, 0x5a0, 0xb40]));
    row.extend([0x9a, 4]);
    // One of 8 percent and one of all.
    row.extend(words([800, 10_000]));
    let parts = vec![
        para(b"one\x07", 0, &cell),
        para(b"two\x07", 0, &cell),
        para(b"\x07", 0, &row),
        para(b"end\r", 0, &[0x38, 2, 0x09, 0xc4]),
    ];
    let (document, losses) = Made::new(5, parts).open();
    assert!(losses.is_empty(), "{losses:?}");
    let Block::Table(table) = &document.sections[0].blocks[0] else { panic!() };
    let gray = |light| docmeleon_core::Color::Rgb(Rgb::from_bytes([light; 3]));
    assert_eq!(table.rows[0].cells.iter().map(|cell| cell.fill).collect::<Vec<_>>(), [gray(235), gray(0)]);
    assert_eq!(paragraphs(&document)[0].props.background, Some(gray(191)));
}
