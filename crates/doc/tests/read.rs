//! Files made by hand, with what Word writes and this library does not.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_doc::{File, open, save};
use docmeleon_text::*;

/// A stretch of text, with what is said of its characters and of the paragraph that ends in it.
#[derive(Clone, Default)]
struct Part {
    text: String,
    /// It has two bytes for each character.
    is_wide: bool,
    chars: Vec<u8>,
    paras: Vec<u8>,
    style: u16,
    /// What is said of the piece as a whole.
    piece: u16,
}

fn part(text: &str) -> Part {
    Part { text: text.into(), ..Part::default() }
}

fn wide(text: &str) -> Part {
    Part { is_wide: true, ..part(text) }
}

/// A property with its code.
fn prl(code: u16, operand: &[u8]) -> Vec<u8> {
    [&code.to_le_bytes(), operand].concat()
}

/// A file as Word 97 has it.
#[derive(Default)]
struct Made {
    /// The text in the order of the file, and the order in which it is read; that of the file if there is none.
    parts: Vec<Part>,
    order: Vec<usize>,
    styles: Vec<Vec<u8>>,
    /// Other tables by their numbers.
    tables: Vec<(usize, Vec<u8>)>,
    /// What pieces may say.
    said: Vec<Vec<u8>>,
    /// How many characters the parts of the text have, if there is more than the main one.
    lengths: Option<[u32; 8]>,
    flags: u16,
    mark: Option<u16>,
}

fn longs(all: impl IntoIterator<Item = u32>) -> Vec<u8> {
    all.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// Text with its length before it and a zero after it.
fn name(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    [units.len() as u16].iter().chain(&units).chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect()
}

/// A style of paragraphs with what it says.
fn style(own: &str, known: u16, base: Option<u16>, paras: &[u8], chars: &[u8]) -> Vec<u8> {
    let base = base.unwrap_or(0xfff);
    let mut out: Vec<u8> =
        [known, 1 | (base << 4), 2, 0, 0].into_iter().flat_map(u16::to_le_bytes).chain(name(own)).collect();
    for (says, before) in [(paras, vec![0, 0]), (chars, vec![])] {
        out.extend(((before.len() + says.len()) as u16).to_le_bytes());
        out.extend(before);
        out.extend(says);
        out.resize(out.len().next_multiple_of(2), 0);
    }
    out
}

/// A page with what is said of stretches: two of these for each part, at most.
fn page(ends: &[u32], said: &[Vec<u8>], size: usize) -> Vec<u8> {
    let mut page = vec![0; 512];
    let head = longs(ends.iter().copied());
    page[..head.len()].copy_from_slice(&head);
    let mut free = 511;
    for (k, said) in said.iter().enumerate().filter(|(_, said)| !said.is_empty()) {
        free = (free - said.len()) & !1;
        page[free..free + said.len()].copy_from_slice(said);
        page[head.len() + size * k] = (free / 2) as u8;
    }
    page[511] = said.len() as u8;
    page
}

impl Made {
    fn new(parts: Vec<Part>) -> Made {
        Made { parts, ..Made::default() }
    }

    fn streams(&self) -> Vec<(&'static str, Vec<u8>)> {
        let mut main = vec![0; 1024];
        let mut places = vec![1024];
        for part in &self.parts {
            let units = part.text.encode_utf16();
            if part.is_wide {
                main.extend(units.flat_map(u16::to_le_bytes));
            } else {
                main.extend(units.map(|unit| u8::try_from(unit).unwrap()));
            }
            places.push(main.len() as u32);
        }
        main.resize(main.len().next_multiple_of(512), 0);
        let first = main.len() as u32 / 512;
        let chars = |part: &Part| match part.chars.len() {
            0 => vec![],
            len => [&[len as u8], &part.chars[..]].concat(),
        };
        let paras = |part: &Part| {
            let own = [&part.style.to_le_bytes(), &part.paras[..]].concat();
            let len = own.len();
            [if len % 2 == 1 { vec![len.div_ceil(2) as u8] } else { vec![0, (len / 2) as u8] }, own].concat()
        };
        main.extend(page(&places, &self.parts.iter().map(chars).collect::<Vec<_>>(), 1));
        main.extend(page(&places, &self.parts.iter().map(paras).collect::<Vec<_>>(), 13));

        let order = if self.order.is_empty() { (0..self.parts.len()).collect() } else { self.order.clone() };
        let (mut ends, mut pieces) = (vec![0], Vec::new());
        for &k in &order {
            let part = &self.parts[k];
            ends.push(ends[ends.len() - 1] + part.text.encode_utf16().count() as u32);
            pieces.extend([0; 2]);
            pieces.extend(longs([if part.is_wide { places[k] } else { (places[k] * 2) | (1 << 30) }]));
            pieces.extend(part.piece.to_le_bytes());
        }
        let total = ends[ends.len() - 1];
        let mut clx: Vec<u8> = Vec::new();
        for said in &self.said {
            clx.push(1);
            clx.extend((said.len() as u16).to_le_bytes());
            clx.extend(said);
        }
        clx.push(2);
        clx.extend(longs([(4 * ends.len() + pieces.len()) as u32]));
        clx.extend(longs(ends));
        clx.extend(pieces);

        let styles = if self.styles.is_empty() {
            vec![style("Normal", 0, None, &[], &[])]
        } else {
            self.styles.clone()
        };
        let mut sheet: Vec<u8> = vec![18, 0];
        sheet.extend([styles.len() as u16, 10, 1, 91, 15, 0, 0, 0, 0].into_iter().flat_map(u16::to_le_bytes));
        for style in styles {
            sheet.extend((style.len() as u16).to_le_bytes());
            sheet.extend(style);
        }
        let mut tables = vec![
            (1, sheet),
            (12, longs([1024, places[places.len() - 1], first])),
            (13, longs([1024, places[places.len() - 1], first + 1])),
            (33, clx),
        ];
        tables.extend(self.tables.clone());
        let mut table = Vec::new();
        let mut pairs = [0; 2 * 0x5d];
        for (which, own) in tables {
            (pairs[2 * which], pairs[2 * which + 1]) = (table.len() as u32, own.len() as u32);
            table.extend(own);
        }

        let mut head: Vec<u8> = [self.mark.unwrap_or(0xa5ec), 0xc1, 0, 0x409, 0, 0x1200 | self.flags]
            .into_iter()
            .chain([0xbf, 0, 0, 0, 0, 0, 0, 0, 0, 0, 14])
            .chain([0; 14])
            .chain([22])
            .flat_map(u16::to_le_bytes)
            .collect();
        head.extend(longs([main.len() as u32, 0, 0]));
        head.extend(longs(self.lengths.unwrap_or([total, 0, 0, 0, 0, 0, 0, 0])));
        head.extend(longs([0; 11]));
        head.extend([0x5d, 0]);
        head.extend(longs(pairs));
        main[..head.len()].copy_from_slice(&head);
        vec![("WordDocument", main), ("1Table", table)]
    }

    fn bytes(&self) -> Vec<u8> {
        File::from_streams(self.streams()).unwrap().to_bytes()
    }

    fn open(&self) -> (Document, Losses) {
        open(&self.bytes(), &Limits::default()).unwrap()
    }
}

/// What the text says, with a word for what is no letter.
fn text(blocks: &[Block]) -> String {
    fn inlines(all: &[Inline]) -> String {
        let one = |inline: &Inline| match &inline.kind {
            InlineKind::Text(text) => text.to_string(),
            InlineKind::Tab => "<tab>".into(),
            InlineKind::LineBreak => "<line>".into(),
            InlineKind::Break(kind) => format!("<{kind:?}>"),
            InlineKind::Note(id) => format!("<note {}>", id.0),
            InlineKind::NoteNumber => "<number>".into(),
            InlineKind::Picture(_) => "<picture>".into(),
            InlineKind::Field(field) => format!("<{:?}: {}>", field.kind, inlines(&field.result)),
            InlineKind::Bookmark(own) => format!("<{own:?}>"),
            _ => "<?>".into(),
        };
        all.iter().map(one).collect()
    }
    let block = |block: &Block| match block {
        Block::Paragraph(p) => {
            inlines(p.label.as_ref().map_or(&[], |label| &label.inlines[..])) + &inlines(&p.inlines)
        }
        Block::Table(table) => {
            let cell = |cell: &Cell| text(&cell.blocks);
            let row = |row: &Row| row.cells.iter().map(cell).collect::<Vec<_>>().join("|");
            format!("[{}]", table.rows.iter().map(row).collect::<Vec<_>>().join("/"))
        }
    };
    blocks.iter().map(block).collect::<Vec<_>>().join("$")
}

fn main_text(document: &Document) -> String {
    document.sections.iter().map(|section| text(&section.blocks)).collect::<Vec<_>>().join("§")
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.filter_map(|block| if let Block::Paragraph(p) = block { Some(p) } else { None }).collect()
}

#[test]
fn letters_of_one_byte_and_of_two() {
    let (document, losses) = Made::new(vec![
        part("caf\u{e9} \u{93}x\u{94}\u{1e}\u{1f}\ta\u{b}b\r"),
        wide("\u{3b1}\u{f0b7}\u{e}\u{c}c\r"),
    ])
    .open();
    assert_eq!(
        main_text(&document),
        "caf\u{e9} \u{201c}x\u{201d}\u{2011}\u{ad}<tab>a<line>b$\u{3b1}\u{f0b7}<Column><Page>c"
    );
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn a_file_that_was_saved_fast() {
    // The new text stands behind the old one, and a piece says something of all that is in it.
    let mut made = Made::new(vec![part("one "), part("three\r"), wide("two "), part("gone")]);
    made.order = vec![0, 2, 1];
    // Bold as one number, and then size 20 as one of the things that pieces may say.
    made.parts[2].piece = (0x55 << 1) | (1 << 8);
    made.parts[1].piece = 1;
    made.said = vec![prl(0x4a43, &[40, 0])];
    made.flags = 4;
    let (document, losses) = made.open();
    assert_eq!(main_text(&document), "one two three");
    let inlines = &paragraphs(&document)[0].inlines;
    assert_eq!(inlines[1].props.bold, Some(true));
    assert_eq!(inlines[2].props.size, Some(Length::points(20)));
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn a_piece_that_gives_another_style() {
    let centered = prl(0x2403, &[1]);
    let mut made = Made::new(vec![
        Part { paras: centered.clone(), ..part("one\r") },
        Part { paras: centered.clone(), ..part("two\r") },
        Part { style: 1, paras: centered, ..part("three\r") },
    ]);
    // Another style, with which goes what the paragraph said; and a heading that goes two levels down.
    made.parts[1].piece = 1;
    made.said = vec![[prl(0x4600, &[1, 0]), prl(0x2406, &[1])].concat()];
    made.parts[2].piece = (4 << 1) | (2 << 8);
    made.styles = (0..4)
        .map(|n| match n {
            0 => style("Normal", 0, None, &[], &[]),
            n => style(&format!("heading {n}"), n, Some(0), &[], &[]),
        })
        .collect();
    let (document, losses) = made.open();
    assert!(losses.is_empty(), "{losses:?}");
    let all: Vec<_> = paragraphs(&document)
        .iter()
        .map(|p| (p.style.map(|style| style.0), p.props.alignment, p.props.keep_with_next))
        .collect();
    let center = Some(Alignment::Center);
    assert_eq!(all, [(Some(0), center, None), (Some(1), None, Some(true)), (Some(3), center, None)]);
}

#[test]
fn what_was_changed_is_as_if_accepted() {
    let gone = prl(0x0800, &[1]);
    let new = prl(0x0801, &[1]);
    let made = Made::new(vec![
        part("a"),
        Part { chars: gone.clone(), ..part("b") },
        Part { chars: new, ..part("c") },
        // Its mark is gone, so that the next one goes on after it.
        Part { chars: gone, ..part("\r") },
        part("d\r"),
    ]);
    let (document, losses) = made.open();
    assert_eq!(main_text(&document), "acd");
    let losses: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(losses, [(What::Revision, How::Dropped, 3)]);
}

#[test]
fn styles_and_what_is_said_twice() {
    let bold = prl(0x0835, &[1]);
    let mut made = Made::new(vec![
        Part { style: 1, ..part("a") },
        // On where the style is off, and off where it is on.
        Part { style: 1, chars: prl(0x0835, &[0x81]), ..part("b") },
        // As the style has it.
        Part { style: 1, chars: prl(0x0835, &[0x80]), ..part("c\r") },
    ]);
    made.styles = vec![
        style("Normal", 0, None, &[], &prl(0x4a43, &[24, 0])),
        style("Mine", 0xffe, Some(0), &prl(0x2403, &[1]), &bold),
    ];
    let (document, losses) = made.open();
    assert!(losses.is_empty(), "{losses:?}");
    let [normal, mine] = &document.styles[..] else { panic!() };
    assert_eq!((&normal.name[..], normal.chars.size), ("Normal", Some(Length::points(12))));
    assert_eq!((&mine.name[..], mine.based_on, mine.chars.bold), ("Mine", Some(StyleId(0)), Some(true)));
    assert_eq!(mine.paras.alignment, Some(Alignment::Center));
    let p = paragraphs(&document)[0];
    assert_eq!(p.style, Some(StyleId(1)));
    let bold = |inline: &Inline| inline.props.bold.unwrap_or(true);
    assert_eq!(p.inlines.iter().map(bold).collect::<Vec<_>>(), [true, false, true]);
}

/// Page numbers stand in frames that are as wide as they are: where such a frame is, the number is.
#[test]
fn a_frame_as_wide_as_its_text_says_where_lines_are() {
    let at = |place: i16| prl(0x8418, &place.to_le_bytes());
    let (center, right) = (Some(Alignment::Center), Some(Alignment::Right));
    for (said, wanted, how) in [
        (at(-4), center, How::Approximated),
        (at(-8), right, How::Approximated),
        (at(-16), right, How::Approximated),
        ([at(-8), prl(0x2403, &[0])].concat(), right, How::Approximated),
        // It says itself where its lines are.
        ([at(-8), prl(0x2403, &[1])].concat(), center, How::Approximated),
        // A frame with a width of its own has room beside the line.
        ([at(-8), prl(0x841a, &3000_i16.to_le_bytes())].concat(), None, How::Dropped),
        (at(5000), None, How::Dropped),
        (at(-12), None, How::Dropped),
        // A table is in a frame as a whole.
        ([at(-4), prl(0x2416, &[1])].concat(), None, How::Dropped),
    ] {
        let made = Made::new(vec![Part { paras: said.clone(), ..part("7\r") }, part("b\r")]);
        let (document, losses) = made.open();
        assert_eq!(paragraphs(&document)[0].props.alignment, wanted, "{said:x?}");
        assert!(
            losses.iter().any(|loss| (loss.what, loss.how) == (What::ParagraphFormat, how)),
            "{said:x?} {losses:?}"
        );
    }
}

#[test]
fn a_section_without_a_text_is_no_damage() {
    let mut made = Made::new(vec![part("a\r")]);
    let section = [&[0; 2][..], &[0xff; 4], &[0; 6]].concat();
    made.tables = vec![(6, [longs([0, 0, 2]), section.repeat(2)].concat())];
    let (document, losses) = made.open();
    assert_eq!((document.sections.len(), main_text(&document)), (1, "a".to_owned()));
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn colors_and_lines_as_older_ones_say_them() {
    let made = Made::new(vec![Part {
        chars: [prl(0x2a42, &[6]), prl(0x2a3e, &[3])].concat(),
        paras: [prl(0x840f, &720_u16.to_le_bytes()), prl(0x6424, &[8, 1, 1, 4])].concat(),
        ..part("a\r")
    }]);
    let document = made.open().0;
    let p = paragraphs(&document)[0];
    assert_eq!(p.inlines[0].props.color, Some(Color::Rgb(Rgb { red: 0xffff, green: 0, blue: 0 })));
    assert_eq!(p.inlines[0].props.underline, Some(Underline::Double));
    assert_eq!(p.props.left, Some(Length::points(36)));
    let top = p.props.borders.as_ref().unwrap().sides.top.unwrap();
    assert_eq!((top.width, top.kind), (Length::points(1), BorderKind::Single));
}

#[test]
fn raised_and_superscript() {
    let of = |all: [&[u8]; 2]| {
        let (document, losses) = Made::new(vec![Part { chars: all.concat(), ..part("a\r") }]).open();
        (paragraphs(&document)[0].inlines[0].props.position, losses.iter().map(|loss| loss.how).collect())
    };
    let (raised, level, script) = (prl(0x4845, &[6, 0]), prl(0x4845, &[0, 0]), prl(0x2a48, &[1]));
    assert_eq!(of([&raised, &[]]), (Some(Position::Raised(Length::points(3))), vec![]));
    assert_eq!(of([&raised, &script]), (Some(Position::Super), vec![How::Approximated]));
    assert_eq!(of([&script, &raised]), (Some(Position::Super), vec![How::Approximated]));
    assert_eq!(of([&script, &level]), (Some(Position::Super), vec![]));
}

#[test]
fn fields_and_one_without_an_end() {
    let (document, losses) =
        Made::new(vec![part("a\u{13} PAGE \u{14}7\u{15}b\u{13} HYPERLINK \"http://x.nl\" \u{14}y\u{15}\r")])
            .open();
    assert_eq!(main_text(&document), "a<PageNumber: 7>b<Link(\"http://x.nl\"): y>");
    assert!(losses.is_empty(), "{losses:?}");
    // The first shows what it has; the second shows nothing, and that is told.
    let (document, losses) =
        Made::new(vec![part("a\u{13} PAGE \u{14}7\r"), part("b\u{13} PAGE c\rd\r")]).open();
    assert_eq!(main_text(&document), "a7$b$d");
    assert!(losses.count(What::Field) >= 1, "{losses:?}");
}

/// A row with cells that end at these places, and more that is said of it.
fn row(ends: &[u16], more: &[u8]) -> Part {
    let mut own = vec![ends.len() as u8 - 1];
    own.extend(ends.iter().flat_map(|at| at.to_le_bytes()));
    own.resize(own.len() + 20 * (ends.len() - 1), 0);
    let mut paras = [prl(0x2416, &[1]), prl(0x2417, &[1])].concat();
    paras.extend(prl(0xd608, &((own.len() + 1) as u16).to_le_bytes()));
    paras.extend(own);
    paras.extend(more);
    Part { paras, ..part("\u{7}") }
}

#[test]
fn tables() {
    let cell = |letters: &str| Part { paras: prl(0x2416, &[1]), ..part(letters) };
    let made = Made::new(vec![
        cell("a\rb\u{7}"),
        cell("c\u{7}"),
        // The first cell is grey, and the row at least 20 points high.
        row(&[0, 1440, 2880], &[prl(0x9407, &[0x90, 1]), prl(0xd609, &[2, 0x40, 1])].concat()),
        cell("d\u{7}"),
        row(&[0, 2880], &[]),
        part("e\r"),
    ]);
    let (document, losses) = made.open();
    assert_eq!(main_text(&document), "[a$b|c/d]$e");
    assert!(losses.is_empty(), "{losses:?}");
    let Block::Table(table) = &document.sections[0].blocks[0] else { panic!() };
    assert_eq!(table.rows[0].cells[0].width, Length::points(72));
    assert_eq!(table.rows[0].height, RowHeight::AtLeast(Length::points(20)));
    assert!(matches!(table.rows[0].cells[0].fill, Color::Rgb(_)));
    assert_eq!(table.rows[1].cells[0].width, Length::points(144));
}

#[test]
fn notes_and_headers() {
    let mark = Part { chars: prl(0x0855, &[1]), ..part("\u{2}") };
    let mut made = Made::new(vec![
        part("a"),
        mark.clone(),
        part("\r"),
        mark,
        part(" below\r\r"),
        // The lines between text and notes have no text of their own; then come the headers and footers of the section.
        part("top\r\r"),
        part("\r"),
    ]);
    made.lengths = Some([3, 9, 5, 0, 0, 0, 0, 0]);
    made.tables = vec![
        (2, [longs([1, 3]), vec![1, 0]].concat()),
        (3, longs([0, 8, 9])),
        (6, [longs([0, 3]), vec![0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0]].concat()),
        (11, longs([0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 5])),
    ];
    let (document, losses) = made.open();
    assert_eq!(main_text(&document), "a<note 0>");
    assert_eq!(text(&document.notes[0].blocks), "<number> below");
    assert_eq!(document.notes[0].mark, None);
    assert_eq!(text(document.sections[0].headers.other.as_ref().unwrap()), "top");
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn what_is_no_document() {
    let kind = |made: Made| open(&made.bytes(), &Limits::default()).unwrap_err();
    let text = || Made::new(vec![part("a\r")]);
    // Word 6 and 95 have the same kind of file, and another mark.
    assert!(matches!(kind(Made { mark: Some(0xa5dc), ..text() }), Error::UnsupportedVersion));
    assert!(matches!(kind(Made { flags: 0x100, ..text() }), Error::Protected));
    assert!(matches!(kind(Made { mark: Some(0x1234), ..text() }), Error::NotThisFormat));
    let other = File::from_streams([("Workbook", vec![0; 100])]).unwrap().to_bytes();
    assert!(!docmeleon_doc::is_doc(&other) && docmeleon_doc::is_doc(&text().bytes()));
    for bytes in [&other[..], b"", b"{\\rtf1 a}", &[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]] {
        assert!(open(bytes, &Limits::default()).is_err());
    }
}

#[test]
fn without_its_tables_the_text_is_still_there() {
    let mut streams = Made::new(vec![part("a\rb\r")]).streams();
    let table = &mut streams[1].1;
    // Only the pieces, which stand last, stay.
    let pieces = table.len() - 21;
    table[..pieces].fill(0xff);
    let bytes = File::from_streams(streams).unwrap().to_bytes();
    let (document, losses) = open(&bytes, &Limits::default()).unwrap();
    assert_eq!(main_text(&document), "a$b");
    assert!(losses.count(What::Damage) > 0);
}

#[test]
fn what_is_deep_is_an_error_and_no_crash() {
    let deep = std::thread::Builder::new().stack_size(1 << 20).spawn(|| {
        let limits = Limits::default();
        for n in [50, 1_000, 100_000] {
            let fields = part(&format!("{}a{}\r", "\u{13} PAGE \u{14}".repeat(n), "\u{15}".repeat(n)));
            let codes = part(&format!("{}a{}\r", "\u{13} ".repeat(n), "\u{14}\u{15}".repeat(n)));
            // Cells that are in as many tables.
            let cell = Part {
                paras: [prl(0x2416, &[1]), prl(0x6649, &(n as u32).to_le_bytes()), prl(0x244b, &[1])]
                    .concat(),
                ..part("b\r")
            };
            for part in [fields, codes, cell] {
                match open(&Made::new(vec![part, self::part("c\r")]).bytes(), &limits) {
                    Ok((document, _)) => {
                        save(&document, &limits).unwrap();
                    }
                    Err(error) => assert!(matches!(error, Error::Limit(_)), "{error}"),
                }
            }
        }
        let mut blocks = vec![Block::Paragraph(Paragraph::default())];
        for _ in 0..150 {
            let cell = Cell { width: Length::points(300), blocks, ..Cell::default() };
            let rows = vec![Row { cells: vec![cell], ..Row::default() }];
            blocks = vec![Block::Table(Table { rows }), Block::Paragraph(Paragraph::default())];
        }
        let document =
            Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() };
        let (bytes, _) = save(&document, &limits).unwrap();
        open(&bytes, &limits).unwrap();
    });
    deep.unwrap().join().unwrap();
}
