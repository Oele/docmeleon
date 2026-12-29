//! Files as Word 1 and 2 for Windows have them, made by hand.

use docmeleon_core::{Color, Error, Length, Limits, Losses, Rgb, What};
use docmeleon_doc::{File, is_doc, is_early_windows_doc, is_mac_doc, open};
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
    /// 1 or 2.
    version: u8,
    flags: u16,
    language: u16,
    parts: Vec<Part>,
    styles: Vec<Style>,
    /// What each section says, and how long it is.
    sections: Vec<(u32, Vec<u8>)>,
    settings: Vec<u8>,
    /// Other tables, by their numbers in Word 2.
    tables: Vec<(usize, Vec<u8>)>,
    lengths: Option<[u32; 5]>,
    fonts: Vec<(u8, &'static [u8])>,
    titles: Vec<&'static [u8]>,
    /// What stands at 0x1000.
    picture: Vec<u8>,
    /// The table of pages names only the first one.
    is_short: bool,
}

fn words(all: impl IntoIterator<Item = u16>) -> Vec<u8> {
    all.into_iter().flat_map(u16::to_le_bytes).collect()
}

fn longs(all: impl IntoIterator<Item = u32>) -> Vec<u8> {
    all.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn with_length(own: &[u8]) -> Vec<u8> {
    [&[own.len() as u8], own].concat()
}

const START: usize = 0x180;
const PICTURE: usize = 0x1000;
const PAGE: usize = 512;
/// So many styles of Word's own stand before the others.
const KNOWN: u8 = 34;

impl Made {
    fn new(version: u8, parts: Vec<Part>) -> Made {
        // Even pages have headers of their own; tab stops are at three quarters of an inch.
        let mut settings = vec![0x23, 0, 2, 0, 3, 3, 0, 0, 0, 0];
        if version == 1 {
            settings.extend(words([15840, 12240, 1440, 1800, 1440, 1800, 0]));
        }
        settings.extend(words([1080]));
        settings.resize(if version == 1 { 66 } else { 52 }, 0);
        Made {
            version,
            flags: 0,
            language: 1033,
            parts,
            styles: vec![(0, b"", &[], &[], 0, 222)],
            sections: Vec::new(),
            settings,
            tables: Vec::new(),
            lengths: None,
            fonts: vec![(0, b"Tms Rmn"), (2, b"Symbol"), (0, b"Helv")],
            titles: Vec::new(),
            picture: Vec::new(),
            is_short: false,
        }
    }

    /// Pages with what is said of the text, one for each stretch, and the table that names them.
    fn pages(&self, main: &mut Vec<u8>, said: impl Fn(&Part) -> Vec<u8>, is_halved: bool) -> Vec<u8> {
        let (mut places, mut numbers) = (vec![START as u32], Vec::new());
        main.resize(main.len().next_multiple_of(PAGE), 0);
        for part in &self.parts {
            let end = places[places.len() - 1] + part.text.len() as u32;
            let mut page = longs([places[places.len() - 1], end]);
            places.push(end);
            page.resize(PAGE, 0);
            let mut own = said(part);
            if !own.is_empty() {
                own.resize(if is_halved { own.len().next_multiple_of(2) } else { own.len() }, 0);
                page[8] = 8;
                page[16] = (own.len() / if is_halved { 2 } else { 1 }) as u8;
                page[17..17 + own.len()].copy_from_slice(&own);
            }
            page[PAGE - 1] = 1;
            numbers.push((main.len() / PAGE) as u16);
            main.extend(page);
        }
        if self.is_short {
            places = vec![places[0], places[places.len() - 1]];
            numbers.truncate(1);
        }
        [longs(places), words(numbers)].concat()
    }

    fn sheet(&self) -> Vec<u8> {
        let of = |k: u8| {
            let number = k.wrapping_sub(KNOWN);
            self.styles.iter().find(move |style| style.0 == number)
        };
        let count = self.styles.iter().map(|style| style.0.wrapping_add(KNOWN)).max().unwrap() + 1;
        let list = |own: &dyn Fn(&Style) -> Vec<u8>| {
            let all = (0..count).flat_map(|k| of(k).map_or(vec![0xff], |style| with_length(&own(style))));
            let all: Vec<u8> = all.collect();
            [words([all.len() as u16 + 2]), all].concat()
        };
        let mut sheet = words([KNOWN.into()]);
        sheet.extend(list(&|style| style.1.to_vec()));
        sheet.extend(list(&|style| style.2.to_vec()));
        sheet.extend(list(&|style| [&[style.0, 0, 0, 0, 0, 0, 0][..], style.3].concat()));
        sheet.extend(words([count.into()]));
        sheet.extend((0..count).flat_map(|k| of(k).map_or([0, 0], |style| [style.4, style.5])));
        sheet
    }

    fn bytes(&self) -> Vec<u8> {
        let is_1 = self.version == 1;
        let mut main = vec![0; START];
        main.extend(self.parts.iter().flat_map(|part| part.text.clone()));
        let end = main.len();
        let total = (end - START) as u32;
        if !self.picture.is_empty() {
            main.resize(PICTURE, 0);
            main.extend(&self.picture);
        }
        let chars = self.pages(&mut main, |part| part.chars.clone(), false);
        let said = |part: &Part| [&[part.style, 0, 0, 0, 0, 0, 0][..], &part.paras].concat();
        let paras = self.pages(&mut main, said, true);
        let usual = [(total, Vec::new())];
        let of_sections = if self.sections.is_empty() { &usual[..] } else { &self.sections };
        let (mut places, mut items) = (vec![0], Vec::new());
        for (len, said) in of_sections {
            places.push(places[places.len() - 1] + len);
            items.extend([words([0]), longs([main.len() as u32])].concat());
            main.extend(with_length(said));
        }
        // Word 1 has the first three without saying so, and no character sets.
        let fonts = self.fonts.iter().skip(if is_1 { 3 } else { 0 });
        let fonts: Vec<u8> = fonts
            .flat_map(|(set, name)| {
                let before = if is_1 { vec![0x12] } else { vec![0x12, *set] };
                with_length(&[&before[..], name, &[0]].concat())
            })
            .collect();
        let with_all = |own: Vec<u8>| [words([own.len() as u16 + 2]), own].concat();
        let mut tables = vec![
            (1, self.sheet()),
            (6, [longs(places), items].concat()),
            (12, chars),
            (13, paras),
            (15, with_all(fonts)),
            (31, self.settings.clone()),
        ];
        if !self.titles.is_empty() {
            tables.push((32, with_all(self.titles.iter().flat_map(|title| with_length(title)).collect())));
        }
        tables.extend(self.tables.clone());
        for (which, own) in tables {
            let place = 0x58 + 6 * if is_1 && which > 28 { which - 2 } else { which };
            let at = [longs([main.len() as u32]), words([own.len() as u16])].concat();
            main[place..place + 6].copy_from_slice(&at);
            main.extend(own);
        }
        let mut put = |at: usize, bytes: Vec<u8>| main[at..at + bytes.len()].copy_from_slice(&bytes);
        put(0, words(if is_1 { [0xa59b, 33] } else { [0xa5db, 45] }));
        put(6, words([if is_1 { 2 } else { self.language }]));
        put(10, words([self.flags]));
        put(0x18, longs([START as u32, end as u32]));
        put(0x34, longs(self.lengths.unwrap_or([total, 0, 0, 0, 0])));
        put(if is_1 { 0x136 } else { 0x142 }, words([self.parts.len() as u16; 2]));
        main
    }

    fn open(&self) -> (Document, Losses) {
        open(&self.bytes(), &Limits::default()).unwrap()
    }
}

fn text_of(inlines: &[Inline]) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.to_string(),
        InlineKind::Field(field) => format!("[{:?}: {}]", field.kind, text_of(&field.result)),
        InlineKind::Note(id) => format!("<note {}>", id.0),
        InlineKind::NoteNumber => "<number>".into(),
        InlineKind::Picture(_) => "<picture>".into(),
        InlineKind::Tab => "<tab>".into(),
        InlineKind::LineBreak => "<line>".into(),
        InlineKind::Break(Break::Page) => "<page>".into(),
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("<{name}:"),
        InlineKind::Bookmark(Bookmark::End(_)) => ">".into(),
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

/// Says of characters that they are small capitals of 15 points in the third font, red, raised by 3 points, a quarter of a point closer,
/// and with a line under each word.
fn many_looks(version: u8) -> Vec<u8> {
    const CLOSER: u8 = 63;
    if version == 1 {
        vec![0x20, 0xfc, 2, 0, 30, 6, CLOSER, 2 << 4 | 6]
    } else {
        vec![0x20, 0, 0x3f, 0, 2, 0, 30, 0, CLOSER, 2 << 5 | 6, 6]
    }
}

#[test]
fn text_with_its_looks() {
    let points = |points| Some(Length::points(points));
    for version in 1..=2 {
        // A heading is bold and in the middle, and what a stretch says to be bold in it is not.
        let heading: Style = (254, b"", &[1], &[0x05, 1], 0, 0);
        let own_chars: &'static [u8] =
            if version == 1 { &[2, 0x10, 0, 0, 20] } else { &[2, 0, 4, 0, 0, 0, 20] };
        let own: Style = (3, b"Citaat", own_chars, &[0x11, 0xd0, 2], 3, 0);
        let mut made = Made::new(
            version,
            vec![
                Part { style: 254, ..part(b"Gr\xf6\xdfe ", &[]) },
                Part { style: 254, ..part(b"thin\r\n", &[1]) },
                Part { style: 3, ..part(b"red\r\n", &many_looks(version)) },
                para(b"wide\r\n", 0, &[0x14, 0xd4, 0xfe]),
                part(b"plain", &[]),
            ],
        );
        made.styles.extend([heading, own]);
        made.titles = vec![b"", b"NORMAL.DOT", b"Title", b"", b"one, two", b"Said", b"Someone", b"Another"];
        let (document, losses) = made.open();
        assert!(losses.is_empty(), "{version}: {losses:?}");
        assert_eq!(all_text(&document), "Größe thin|red|wide|plain");
        let all = paragraphs(&document);
        assert_eq!(document.styles[all[0].style.unwrap().0 as usize].name, "Heading 1");
        assert_eq!(document.styles[all[1].style.unwrap().0 as usize].name, "Citaat");
        let looks = [look(&document, 0, 0), look(&document, 0, 1), look(&document, 1, 0)];
        assert_eq!((looks[0].bold, looks[1].bold), (Some(true), Some(false)));
        assert_eq!((looks[0].font.as_deref(), looks[0].size), (Some("Tms Rmn"), points(10)));
        let red = &looks[2];
        assert_eq!((red.italic, red.capitals, red.size), (Some(true), Some(Capitals::Small), points(15)));
        assert_eq!(red.color, Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))));
        assert_eq!((red.font.as_deref(), red.underline), (Some("Helv"), Some(Underline::Words)));
        assert_eq!(red.position, Some(Position::Raised(Length::points(3))));
        assert_eq!(red.spacing, Some(Length::twips(-5)));
        assert_eq!(all[2].props.line_spacing, Some(LineSpacing::Exactly(Length::points(15))));
        let page = &document.sections[0].page;
        assert_eq!((page.width, page.margins.left), (Length::points(612), Length::points(90)));
        assert_eq!((document.default_tab, document.even_pages_differ), (points(54), true));
        let info = &document.info;
        assert_eq!((info.title.as_deref(), info.subject.as_deref()), (Some("Title"), None));
        assert_eq!((info.author.as_deref(), info.keywords.as_deref()), (Some("Someone"), Some("one, two")));
        assert_eq!(info.comment.as_deref(), Some("Said"));
    }
}

#[test]
fn looks_that_only_one_version_has() {
    // What is struck through in Word 1 was taken out in Word 2.
    let struck = |version: u8, chars: &[u8]| {
        let (document, losses) = Made::new(version, vec![part(b"a", chars), part(b"b\r\n", &[])]).open();
        (all_text(&document), look(&document, 0, 0).strike == Some(Strike::Single), losses.is_empty())
    };
    assert_eq!(struck(1, &[4]), ("ab".into(), true, true));
    assert_eq!(struck(2, &[0, 4]), ("ab".into(), true, true));
    assert_eq!(struck(2, &[4]), ("b".into(), false, false));
}

#[test]
fn letters_by_their_fonts() {
    // Word 1 has three fonts that no file names, and says no character sets; Word 2 says these, and the language of the file.
    let mut made = Made::new(1, vec![part(b"\xb7", &[0, 8, 1]), part(b"\xe0\r\n", &[0, 8, 3])]);
    made.fonts.push((0, b"Arial CYR"));
    let (document, losses) = made.open();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(all_text(&document), "\u{f0b7}\u{430}");
    assert_eq!(look(&document, 0, 0).font.as_deref(), Some("Symbol"));
    let mut made = Made::new(2, vec![part(b"\xe0", &[0, 0, 2, 0, 3]), part(b"\xf5\r\n", &[])]);
    made.fonts.push((204, b"Arial"));
    made.language = 1038;
    assert_eq!(all_text(&made.open().0), "\u{430}\u{151}");
}

#[test]
fn tables_with_lines() {
    for version in 1..=2 {
        let in_table = [0x18, 1];
        let mut row = vec![0x18, 1, 0x19, 1, 0x94, 0x6c, 0];
        row.extend(if version == 1 { [0x98, 26, 0] } else { [0x9a, 26, 0] });
        row.push(2);
        row.extend(words([0, 0x5a0, 0xb40]));
        // The first cell has a double line above it, and the other one a thin one below. The end of that one is missing.
        let (double, thin) = if version == 1 { (0x49, 0x40) } else { (0x19, 0x09) };
        row.extend(words([0, double, 0, 0, 0]));
        row.extend([0, 0, 0, 0, 0, 0, thin as u8]);
        if version == 2 {
            // Of the first one a quarter is dark.
            row.extend([0x9b, 4, 0, 0x14, 0, 0]);
        } else {
            row[8] = row.len() as u8 - 9;
        }
        let at = row.iter().position(|&byte| byte == 0x98 || byte == 0x9a).unwrap();
        row[at + 1] = (1 + 1 + 6 + 10 + 7) as u8;
        let parts = vec![
            para(b"one\r\x07", 0, &in_table),
            para(b"two\r\x07", 0, &in_table),
            para(b"\r\x07", 0, &row),
            para(b"end\r\n", 0, if version == 1 { &[0x1e, 0x40, 0] } else { &[0x26, 0x09, 0x08] }),
        ];
        let (document, losses) = Made::new(version, parts).open();
        assert!(losses.is_empty(), "{losses:?}");
        assert_eq!(all_text(&document), "<one,two>|end");
        let Block::Table(table) = &document.sections[0].blocks[0] else { panic!() };
        let cells = &table.rows[0].cells;
        let kind = |line: &Option<Border>| line.map(|line| line.kind);
        assert_eq!(kind(&cells[0].borders.top), Some(BorderKind::Double));
        assert_eq!(kind(&cells[1].borders.bottom), Some(BorderKind::Single));
        assert_eq!(cells[0].fill == Color::Auto, version == 1);
        let end = &paragraphs(&document)[0].props;
        let top = end.borders.as_ref().and_then(|borders| borders.sides.top);
        assert_eq!(kind(&top), Some(BorderKind::Single));
    }
}

#[test]
fn headers_notes_fields_and_places() {
    const SPECIAL: [u8; 2] = [0, 2];
    for version in 1..=2 {
        let parts = vec![
            part(b"word", &[]),
            part(b"\x02", &SPECIAL),
            part(b".\r\n", &[]),
            part(b"\x02", &SPECIAL),
            part(b" note\r\n", &[]),
            part(b"page ", &[]),
            part(b"\x13", &SPECIAL),
            part(b"PAGE", &[]),
            part(b"\x14", &SPECIAL),
            part(b"4", &[]),
            part(b"\x15", &SPECIAL),
            part(b"\r\n\r\n\r\n", &[]),
        ];
        let mut made = Made::new(version, parts);
        made.lengths = Some([8, 8, 19, 0, 0]);
        // A header and a footer on odd pages; the section goes on where it was, in two columns.
        made.sections = vec![(8, vec![0x75, 0, 0x80, 0x0a, 0x77, 1, 0])];
        let marks = if version == 1 { longs([4, 8]) } else { [longs([4, 8]), words([1])].concat() };
        made.tables = vec![
            (2, marks),
            (3, longs([0, 8, 9])),
            (11, longs([0, 15, 17, 19])),
            (17, [longs([5, 10, 12, 19]), vec![0x13, 33, 0x14, 0, 0x15, 0]].concat()),
            (21, [&[6, 0, 3][..], b"odd"].concat()),
            (22, [longs([0, 8]), words([0])].concat()),
            (23, longs([4, 8])),
        ];
        let (document, losses) = made.open();
        assert!(losses.is_empty(), "{version}: {losses:?}");
        assert_eq!(all_text(&document), "<odd:word><note 0>.");
        assert_eq!(text(&document.notes[0].blocks), "<number> note");
        let section = &document.sections[0];
        assert_eq!((section.start, section.columns.count), (SectionStart::Continuous, 2));
        let of = |band: &Option<Vec<Block>>| band.as_deref().map(text);
        assert_eq!(of(&section.headers.other).as_deref(), Some("page [PageNumber: 4]"));
        assert_eq!(of(&section.footers.other).as_deref(), Some(""));
        assert_eq!((&section.headers.first, &section.headers.even), (&None, &None));
    }
}

#[test]
fn notes_with_marks_of_their_own() {
    // No looks change behind the marks, as in the sources of help files: each one ends at a space, or where the next one starts.
    for version in 1..=2 {
        let mut made = Made::new(version, vec![part(b"#$ Index\r\n# one\r\n$ two\r\n", &[])]);
        made.lengths = Some([10, 14, 0, 0, 0]);
        let marks =
            if version == 1 { longs([0, 1, 10]) } else { [longs([0, 1, 10]), words([0, 0])].concat() };
        made.tables = vec![(2, marks), (3, longs([0, 7, 14, 15]))];
        let (document, losses) = made.open();
        assert!(losses.is_empty(), "{version}: {losses:?}");
        assert_eq!(all_text(&document), "<note 0><note 1> Index");
        let marks: Vec<_> = document.notes.iter().map(|note| note.mark.as_deref()).collect();
        assert_eq!(marks, [Some("#"), Some("$")]);
        assert_eq!(text(&document.notes[1].blocks), "<number> two");
    }
}

#[test]
fn pages_of_sections() {
    // In Word 2 each section says how large its pages are and what their margins are.
    let sizes =
        [&[0x89, 1, 0x8b][..], &words([16838]), &[0x8c], &words([11906]), &[0x8d], &words([720])].concat();
    let mut made = Made::new(2, vec![para(b"a\r\n\x0c", 0, &[]), part(b"b\r\n", &[])]);
    made.sections = vec![(4, sizes), (3, vec![0x8e, 0xa0, 5, 0x86, 1])];
    let (document, losses) = made.open();
    assert!(losses.is_empty(), "{losses:?}");
    let pages = [0, 1].map(|at| &document.sections[at].page);
    assert_eq!((pages[0].width, pages[0].margins.left), (Length::twips(16838), Length::points(36)));
    assert_eq!((pages[1].width, pages[1].margins.right), (Length::points(612), Length::points(72)));
}

#[test]
fn a_file_that_was_saved_fast() {
    for version in 1..=2 {
        // The text stands in another order, and one piece of it says to be bold, another one to be of 18 points.
        let mut made = Made::new(version, vec![part(b"world\r\nHello, ", &[])]);
        made.flags = 4;
        let changes = [vec![1], words([2]), vec![0x4a, 36]].concat();
        let places = longs([0, 7, 9, 14]);
        let of = |at: u32, said: u16| [words([0]), longs([START as u32 + at]), words([said])].concat();
        let pieces = [places, of(7, 0x0100 | 0x3c << 1), of(0, 0), of(2, 1)].concat();
        made.tables.push((33, [changes, vec![2], words([pieces.len() as u16]), pieces].concat()));
        let (document, losses) = made.open();
        assert!(losses.is_empty(), "{losses:?}");
        assert_eq!(all_text(&document), "Hello, world");
        let looks = [0, 1, 2].map(|at| look(&document, 0, at));
        assert_eq!(looks.each_ref().map(|look| look.bold), [Some(true), None, None]);
        assert_eq!(looks.map(|look| look.size), [10, 10, 18].map(|size| Some(Length::points(size))));
    }
}

#[test]
fn pages_that_no_table_names() {
    for version in 1..=2 {
        let mut made = Made::new(version, vec![part(b"a", &[1]), part(b"b", &[2]), part(b"c\r\n", &[1])]);
        made.is_short = true;
        let (document, losses) = made.open();
        assert!(losses.is_empty(), "{losses:?}");
        let looks = [0, 1, 2].map(|at| look(&document, 0, at));
        assert_eq!(looks.each_ref().map(|look| look.bold), [Some(true), None, Some(true)]);
        assert_eq!(looks.each_ref().map(|look| look.italic), [None, Some(true), None]);
    }
}

#[test]
fn a_picture_in_the_text() {
    // A bitmap of eight by two dots, to show an inch wide and half of that high, twice as large.
    for (version, head) in [(1, 46_u16), (2, 58)] {
        let mut own =
            [longs([u32::from(head) + 4]), words([head, 99, 8, 2, 0, 0, 8, 2, 2, 0x0101, 0])].concat();
        own.resize(28, 0);
        own.extend(words([1440, 720, 2000, 2000]));
        own.resize(head.into(), 0);
        own.extend([0xaa, 0, 0x55, 0]);
        let place = longs([PICTURE as u32 | 0x0600_0000]);
        let before = if version == 1 {
            &[0, 2, 0, 0, 0, 0, 0, 0][..]
        } else {
            &[0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        };
        let mut made =
            Made::new(version, vec![part(b"\x01", &[before, &place].concat()), part(b"\r\n", &[])]);
        made.picture = own;
        let (document, losses) = made.open();
        assert!(losses.is_empty(), "{losses:?}");
        let InlineKind::Picture(placed) = &paragraphs(&document)[0].inlines[0].kind else { panic!() };
        assert_eq!(placed.width.zip(placed.height), Some((Length::points(144), Length::points(72))));
        assert_eq!(document.pictures[placed.picture.0 as usize].kind, PictureKind::Dib);
    }
}

#[test]
fn ends_of_lines_from_other_systems() {
    // One of the two characters that end a paragraph can stand alone.
    let (document, losses) = Made::new(1, vec![part(b"one\ntwo\rthree\r\r\nfour\r\n", &[])]).open();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(all_text(&document), "one|two<line>three|four");
}

#[test]
fn what_is_no_such_file() {
    let limits = Limits::default();
    for version in 1..=2 {
        let mut made = Made::new(version, vec![part(b"a\r\n", &[])]);
        let whole = made.bytes();
        assert!(is_early_windows_doc(&whole) && !is_mac_doc(&whole) && !is_doc(&whole));
        assert_eq!(open(&whole[..0x80], &limits), Err(Error::NotThisFormat));
        assert_eq!(open(&[&[0x9c, 0xa5], &whole[2..]].concat(), &limits), Err(Error::UnsupportedVersion));
        made.flags = 0x100;
        assert_eq!(File::parse(&made.bytes(), &limits), Err(Error::Protected));
    }
}

#[test]
fn what_is_damaged() {
    let limits = Limits::default();
    for version in 1..=2 {
        let mut made = Made::new(version, vec![part(b"one\r\n", &[1]), para(b"two\r\n", 254, &[0x05, 1])]);
        made.styles.push((254, b"", &[1], &[0x05, 1], 0, 0));
        let whole = made.bytes();
        let (document, losses) = open(&whole[..0x800], &limits).unwrap();
        assert_eq!(all_text(&document), "one|two");
        assert!(losses.iter().any(|loss| loss.what == What::Damage));
        for len in 0x100..whole.len() {
            let _ = open(&whole[..len], &limits);
        }
        for at in 0..whole.len() {
            for bits in [0xff, 0x01, 0x80] {
                let mut other = whole.clone();
                other[at] ^= bits;
                let _ = open(&other, &limits);
            }
        }
    }
}
