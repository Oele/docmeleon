//! Files of StarWriter from before StarOffice, made by hand as `docs/starwriter.md` has the format.

mod made;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_starwriter::{File, is_starwriter, open};
use docmeleon_testing::{Random, damage};
use docmeleon_text::*;
use made::{le16, le32, record};

/// Formats of frames and of what is around paragraphs, of letters, and of paragraphs.
const FRAME: u8 = 0x0b;
const LETTERS: u8 = 0x0a;
const PARAGRAPH: u8 = 0x09;

/// Lengths, which have three bytes.
fn lengths(all: &[i32]) -> Vec<u8> {
    all.iter().flat_map(|n| n.to_le_bytes().into_iter().take(3)).collect()
}

fn words(text: impl AsRef<[u8]>) -> Vec<u8> {
    record(0x1a, text.as_ref())
}

/// Attributes together.
fn set(all: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let own = all.iter().flat_map(|(kind, data)| record(*kind, data));
    record(0x1c, &le16(&[all.len() as i32]).into_iter().chain(own).collect::<Vec<u8>>())
}

/// A format with its number.
fn format(kind: u8, number: i32, all: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let head = [&le16(&[-2, number, -1])[..], &[1]].concat();
    record(kind, &[record(0x34, &head), words("Format"), set(all)].concat())
}

/// A style: its name, the numbers of the one below and the one after it, the level of a heading, and its three formats.
fn style(name: &str, [below, next]: [i32; 2], level: u8, own: &[Vec<u8>]) -> Vec<u8> {
    let head = [&[level][..], &le16(&[below, next, -1, 0])].concat();
    record(0x16, &[record(0x34, &head), words(name), own.concat()].concat())
}

/// A style that is no heading.
const NO_LEVEL: u8 = 0xc9;

/// A paragraph: the number of its style, those of its formats, and its level with the number of the numbering.
fn paragraph(
    style: i32,
    formats: &[(u8, i32)],
    number: Option<(u8, i32)>,
    text: &[u8],
    more: &[Vec<u8>],
) -> Vec<u8> {
    let mut body = vec![1];
    body.extend(le16(&[style]));
    for (bit, kind) in [(2, FRAME), (4, LETTERS), (8, PARAGRAPH)] {
        if let Some((_, number)) = formats.iter().find(|(own, _)| *own == kind) {
            body[0] |= bit;
            body.extend(le16(&[*number]));
        }
    }
    if let Some((level, rule)) = number {
        body[0] |= 0x10;
        body.push(level);
        body.extend(le16(&[rule]));
    }
    // Formats come before the words, and all else after them.
    let (before, after): (Vec<_>, Vec<_>) = more.iter().partition(|own| (9..=0x0b).contains(&own[0]));
    for own in before {
        body.extend(own);
    }
    body.extend(words(text));
    for own in after {
        body.extend(own);
    }
    record(0x0f, &body)
}

fn plain(text: &str) -> Vec<u8> {
    paragraph(1, &[], None, text.as_bytes(), &[])
}

/// Attributes of stretches of letters.
fn stretches(all: &[(u16, u16, u8, Vec<u8>)]) -> Vec<u8> {
    let mut body = le16(&[all.len() as i32]);
    for (from, to, kind, data) in all {
        body.extend(le16(&[(*from).into(), (*to).into()]));
        body.extend(record(*kind, data));
    }
    record(0x1b, &body)
}

/// A text.
fn story(nodes: &[Vec<u8>]) -> Vec<u8> {
    record(0x04, &[le16(&[0, nodes.len() as i32]), nodes.concat()].concat())
}

fn frame(all: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let head = [&le16(&[-2, 0x2000, -1])[..], &[1]].concat();
    record(0x0c, &[record(0x34, &head), words("Fly"), set(all)].concat())
}

fn font(name: &str, set: u8) -> Vec<u8> {
    [&[3, 2, set][..], &words(name)].concat()
}

fn size(kind: u8, width: i32, height: i32) -> Vec<u8> {
    [&[kind][..], &le32(&[width, height])].concat()
}

/// A picture that is in the file.
fn picture(data: &[u8]) -> Vec<u8> {
    let own = [words(""), words(""), vec![0; 44], data.to_vec()].concat();
    record(0x10, &[le16(&[-2, -2]), record(0x1d, &own)].concat())
}

/// A level of a numbering: what stands behind it, the kind of number, the sign and how many levels it shows, and the edges.
fn level(behind: &str, font: &str, (kind, sign, shown): (u8, u8, u8), edges: [i32; 2]) -> Vec<u8> {
    let head = [&[6, 0xff, 0xff, kind, sign, shown, 1, 0, 0][..], &lengths(&edges), &[0; 3]].concat();
    record(0x2a, &[words(""), words(behind), words(font), record(0x34, &head)].concat())
}

fn levels(all: &[Vec<u8>]) -> Vec<u8> {
    let numbers = (0..all.len() as u8).collect::<Vec<u8>>();
    [&[1, all.len() as u8][..], &numbers, &all.concat()].concat()
}

/// A page style: its name, the place of the next one, and what it says.
fn page(name: &str, next: i32, more: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut all = vec![
        (0xd1, size(1, 10_000, 15_000)),
        (0xd7, lengths(&[1000, 1000, 0])),
        (0xd8, lengths(&[1000, 1000])),
        (0xe4, [&[0, 1, 0][..], &[0xff; 12]].concat()),
    ];
    all.extend(more.iter().cloned());
    let head = [&le16(&[next])[..], &[4], &le16(&[0xc3, 1])].concat();
    let sides = [format(8, 0, &all), format(7, 1, &all)].concat();
    record(0x12, &[words(name), record(0x34, &head), sides].concat())
}

/// The parts of a file.
#[derive(Clone)]
struct Early {
    set: u8,
    /// Formats of everything that says nothing else.
    defaults: Vec<Vec<u8>>,
    styles: Vec<Vec<u8>>,
    pages: Vec<Vec<u8>>,
    /// Frames on pages.
    frames: Vec<Vec<u8>>,
    headings: Vec<Vec<u8>>,
    numberings: Vec<Vec<u8>>,
    text: Vec<Vec<u8>>,
}

impl Early {
    fn new(text: Vec<Vec<u8>>) -> Early {
        Early {
            set: 1,
            defaults: Vec::new(),
            styles: vec![style("Standard", [0, 1], NO_LEVEL, &[])],
            pages: vec![page("Standard", 0, &[])],
            frames: Vec::new(),
            headings: Vec::new(),
            numberings: Vec::new(),
            text,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let row =
            |kind: u8, all: &[Vec<u8>]| record(kind, &[le16(&[all.len() as i32]), all.concat()].concat());
        let counts = [&le16(&[0, 0, 0, 7, 8])[..], &lengths(&[90, 100])].concat();
        let mut data = b"SWG2\x07\x02".to_vec();
        data.resize(0x375, 0);
        data.extend(record(6, &[1, self.set, 0, 0, 0, 0, 0, 0]));
        data.extend(record(2, b"Adressen"));
        data.extend(record(4, &counts));
        data.extend(record(0, &[]));
        data.extend(row(2, &self.frames));
        data.extend(record(0x28, &levels(&self.headings)));
        data.extend(record(5, &self.defaults.concat()));
        data.extend(row(0x13, &self.styles));
        data.extend(row(0x19, &self.pages));
        data.extend(story(&self.text));
        let numberings: Vec<_> = self.numberings.iter().map(|own| record(0x2b, own)).collect();
        data.extend(row(0x29, &numberings));
        data
    }
}

fn read(made: &Early) -> (Document, Losses) {
    open(&made.bytes(), &Limits::default()).unwrap()
}

fn whole(made: &Early) -> Document {
    let (document, losses) = read(made);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn lost(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

/// The text of blocks, with signs for what is no text.
fn texts(blocks: &[Block]) -> Vec<String> {
    let plain = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::Picture(own) => format!("<{:?}>", own.width.zip(own.height).is_some()),
        InlineKind::Note(note) => format!("<note {}>", note.0),
        InlineKind::Field(field) => {
            let result = field.result.iter().map(|own| match &own.kind {
                InlineKind::Text(text) => text.as_str(),
                _ => "",
            });
            format!("<{:?} {}>", field.kind, result.collect::<String>())
        }
        other => panic!("{other:?}"),
    };
    let text = |block: &Block| match block {
        Block::Paragraph(own) => {
            let label = own.label.iter().flat_map(|label| &label.inlines);
            label.chain(&own.inlines).map(plain).collect::<String>()
        }
        Block::Table(table) => {
            let row =
                |row: &Row| row.cells.iter().map(|cell| texts(&cell.blocks).join("¶")).collect::<Vec<_>>();
            table.rows.iter().map(|own| row(own).join("|")).collect::<Vec<_>>().join("/")
        }
    };
    blocks.iter().map(text).collect()
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.filter_map(|block| if let Block::Paragraph(own) = block { Some(own) } else { None }).collect()
}

fn twips(n: i32) -> Option<Length> {
    Some(Length::twips(n.into()))
}

#[test]
fn a_file_is_known_by_its_start() {
    let data = Early::new(vec![plain("A text")]).bytes();
    assert!(is_starwriter(&data));
    let file = File::parse(&data).unwrap();
    assert_eq!(file.to_bytes(), data);
    assert_eq!(file.into_owned().to_bytes(), data);
    let little = Limits { memory: 1000, ..Limits::default() };
    assert!(matches!(open(&data, &little), Err(Error::Limit(_))));
    // Without a text, or with half of it.
    let (document, losses) = open(&data[..0x3a0], &Limits::default()).unwrap();
    assert_eq!(
        (texts(&document.sections[0].blocks), lost(&losses)[0].0),
        (vec![String::new()], What::Damage)
    );
    let cut = Early { numberings: Vec::new(), ..Early::new(vec![plain("One"), plain("Two")]) }.bytes();
    let (document, losses) = open(&cut[..cut.len() - 8], &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["One", "T"]);
    assert_eq!(losses.iter().next().unwrap().what, What::Damage);
}

#[test]
fn looks_of_letters() {
    let green = [0, 0, 0, 0x80, 0, 0].to_vec();
    let own = stretches(&[
        (0, 1, 0x6d, vec![6]),
        (1, 2, 0x69, vec![3]),
        (2, 3, 0x61, green),
        (3, 4, 0x65, lengths(&[480])),
        (4, 5, 0x64, font("StarBats", 10)),
        (5, 6, 0x6c, vec![1, 1]),
        (6, 7, 0x67, le16(&[0x413])),
        (7, 8, 0x62, vec![1]),
        (8, 9, 0x63, vec![b'-', 0, 1]),
        (9, 9, 0x6d, vec![4]),
        (9, 10, 0x87, vec![0]),
    ]);
    let text = [plain("before"), paragraph(1, &[], None, b"abcde\x81ghij", &[own])];
    let mut made = Early { set: 4, ..Early::new(text.to_vec()) };
    made.defaults = vec![format(LETTERS, 0, &[(0x46, font("Helvetica", 1)), (0x47, lengths(&[200]))])];
    let document = whole(&made);
    let chars = &document.default_chars;
    assert_eq!((chars.font.as_deref(), chars.size), (Some("Helvetica"), twips(200)));
    let inlines = &paragraphs(&document)[1].inlines;
    let text: Vec<_> = inlines.iter().map(|own| texts(&[one(own)]).concat()).collect();
    assert_eq!(text, ["a", "b", "c", "d", "\u{f065}", "ü", "g", "h", "i", "j"]);
    let look = |at: usize| &inlines[at].props;
    assert_eq!((look(0).bold, look(1).italic), (Some(true), Some(true)));
    assert_eq!(look(2).color, Some(Color::Rgb(Rgb::from_bytes([0, 0x80, 0]))));
    assert_eq!((look(3).size, look(4).font.as_deref()), (twips(480), Some("StarBats")));
    assert_eq!((look(5).underline, look(6).language.as_deref()), (Some(Underline::Single), Some("nl-NL")));
    assert_eq!((look(7).outline, look(8).strike), (Some(true), Some(Strike::Single)));
    assert_eq!(*look(9), CharProps::default());

    let own = stretches(&[(0, 1, 0x6e, vec![1, 0x40])]);
    let (_, losses) = read(&Early::new(vec![paragraph(1, &[], None, b"a", &[own])]));
    assert_eq!(lost(&losses), [(What::Unknown, How::Dropped, 1)]);
}

fn one(inline: &Inline) -> Block {
    Block::Paragraph(Paragraph { inlines: vec![inline.clone()], ..Paragraph::default() })
}

#[test]
fn styles_and_paragraphs() {
    let line = |side: u8| record(0x20 + side, &le16(&[0, 0, 0, 50, 0, 0]));
    let heading = [
        format(FRAME, 0, &[(0xd8, lengths(&[240, 120])), (0xe9, vec![1, 1])]),
        format(LETTERS, 0, &[(0x50, vec![6])]),
        format(PARAGRAPH, 0, &[(0xa2, vec![3])]),
    ];
    let around = format(
        FRAME,
        7,
        &[
            (0xd7, lengths(&[600, 300, -200])),
            (0xe5, [le16(&[100]), line(0), line(3)].concat()),
            (0xe4, [&[1, 1, 0][..], &le16(&[0xc0, 0xc0, 0xc0].map(|n| n << 8)), &[0xff; 6]].concat()),
            (0xe6, vec![0; 17]),
            (0xd2, vec![1, 1]),
        ],
    );
    let tab = |at: i32, kind: u8| [&lengths(&[at])[..], &[kind, b',', b'.']].concat();
    let lines = [&lengths(&[3, 2])[..], &[0, 1, 0, 0, 200, 0]].concat();
    let within = format(
        PARAGRAPH,
        7,
        &[
            (0xa6, [le16(&[3]), tab(900, 0), tab(1136, 4), tab(4000, 1)].concat()),
            (0xa0, lines),
            (0xa4, vec![2, 0, 0, 0, 0]),
        ],
    );
    let formats = [(FRAME, 7), (PARAGRAPH, 7)];
    let mut made = Early::new(vec![
        paragraph(2, &[], None, b"Title", &[]),
        paragraph(1, &formats, None, b"First", &[around, within]),
        paragraph(1, &formats, None, b"Again", &[]),
        paragraph(9, &[], None, b"No such style", &[]),
    ]);
    made.styles.push(style("Heading", [1, 1], 0, &heading));
    let document = whole(&made);
    let own = &document.styles[1];
    assert_eq!((&own.name[..], own.based_on, own.next), ("Heading", Some(StyleId(0)), Some(StyleId(0))));
    assert_eq!((own.chars.bold, own.paras.alignment), (Some(true), Some(Alignment::Center)));
    assert_eq!(
        (own.paras.above, own.paras.below, own.paras.outline_level),
        (twips(240), twips(120), Some(1))
    );
    assert_eq!(own.paras.keep_with_next, Some(true));
    assert_eq!(document.default_tab, twips(1136));
    let all = paragraphs(&document);
    assert_eq!([all[0].style, all[3].style], [Some(StyleId(1)), None]);
    let first = &all[1].props;
    assert_eq!((first.left, first.right, first.first_line), (twips(600), twips(300), twips(-200)));
    assert_eq!(first.line_spacing, Some(LineSpacing::Multiple(Lines::new(150, 100))));
    let tabs: Vec<_> =
        first.tabs.iter().flatten().map(|tab| (Some(tab.position), tab.kind, tab.leader)).collect();
    assert_eq!(
        tabs,
        [(twips(1500), TabKind::Left, TabLeader::Dots), (twips(4600), TabKind::Right, TabLeader::Dots)]
    );
    assert_eq!(first.background, Some(Color::Rgb(Rgb::from_bytes([0xc0; 3]))));
    let borders = first.borders.as_ref().unwrap();
    assert!(borders.sides.top.is_some() && borders.sides.bottom.is_some() && borders.sides.left.is_none());
    assert_eq!((first.page_break_before, first.widow_control), (Some(true), Some(true)));
    // The second time only the numbers of the formats are there.
    assert_eq!(all[2].props, *first);
}

#[test]
fn fields_and_notes() {
    let two =
        |kind: u8, format: u8, a: &str, b: &str| [&[kind, 0, format, 0][..], &words(a), &words(b)].concat();
    let count = |sum: &str, shown: &str| {
        [&[0x0b, 0, 32, 0, 2, 0][..], &words("Nr"), &[2], &words(sum), &words(shown)].concat()
    };
    let note = [words(""), le16(&[1]), story(&[plain("Below")])].concat();
    let own = stretches(&[
        (0, 0, 0x88, two(0, 0, "NAME", "Somebody")),
        (1, 1, 0x88, two(1, 1, "Price", "555")),
        (2, 2, 0x88, vec![6, 0, 7, 0, 0, 0, 0, 0]),
        (3, 3, 0x88, count("Nr+1", "33")),
        (4, 4, 0x88, count("32", "32")),
        (5, 5, 0x88, vec![9, 0, 4, 0, 0, 0]),
        (6, 6, 0x88, vec![4, 0, 0, 0]),
        (7, 7, 0x88, [&[0x0f, 0, 0, 0][..], &le32(&[19_940_510])].concat()),
        (8, 8, 0x88, [&[0x10, 0, 0, 0][..], &le32(&[16_094_700])].concat()),
        (9, 9, 0x88, [&[0x1e, 0, 0, 0][..], &words(""), &[1, 0]].concat()),
        (10, 10, 0x8b, vec![1]),
        (11, 11, 0x8d, vec![1]),
        (12, 12, 0x8c, note),
        (13, 14, 0x8a, [&[0, 1][..], &words("Index")].concat()),
    ]);
    let text = [&[0xff; 13][..], b"x"].concat();
    let (document, losses) = read(&Early::new(vec![paragraph(1, &[], None, &text, &[own])]));
    let shown = [
        "Somebody",
        "555",
        "<PageNumber >",
        "<Word(\"SEQ Nr\") 33>",
        "32",
        "<PageCount 7>",
        "<Date >",
        "10.5.1994",
        "16:09",
        "\u{ad}\u{a0}",
        "<note 0>",
        "x",
    ];
    assert_eq!(texts(&document.sections[0].blocks), [shown.concat()]);
    assert_eq!(texts(&document.notes[0].blocks), ["Below"]);
    let mut lost = lost(&losses);
    lost.sort_by_key(|own| own.2);
    assert_eq!(lost, [(What::Field, How::Dropped, 2), (What::Field, How::Replaced, 5)]);
}

/// A cell: the number of its format, how wide it is as a part of 1000, or no format, and what is in it.
fn cell(number: i32, width: Option<i32>, inside: &[u8]) -> Vec<u8> {
    let own = width.map(|width| format(FRAME, number, &[(0xd1, size(0, 0, width * (i32::MAX / 1000)))]));
    record(0x26, &[le16(&[number, 0]), own.unwrap_or_default(), inside.to_vec()].concat())
}

fn line(cells: &[Vec<u8>]) -> Vec<u8> {
    let own = format(FRAME, 90, &[(0xd0, vec![2])]);
    record(0x25, &[le16(&[90, cells.len() as i32]), own, cells.concat()].concat())
}

fn table(lines: &[Vec<u8>]) -> Vec<u8> {
    let own = format(
        FRAME,
        99,
        &[(0xd1, size(0, i32::MAX, 0)), (0xe1, [&lengths(&[0])[..], &[6, 1, 0, 0, 0]].concat())],
    );
    record(0x24, &[&[2][..], &le16(&[lines.len() as i32, 4, 99]), &own, &lines.concat()].concat())
}

#[test]
fn tables() {
    let inner = [
        line(&[cell(3, Some(750), &story(&[plain("b")]))]),
        line(&[cell(4, Some(500), &story(&[plain("c")])), cell(5, Some(250), &story(&[plain("d")]))]),
    ];
    let lines = [
        line(&[cell(1, Some(250), &story(&[plain("a")])), cell(2, Some(750), &inner.concat())]),
        // Formats that were there before.
        line(&[cell(1, None, &story(&[plain("e")])), cell(2, None, &story(&[plain("f")]))]),
    ];
    let document = whole(&Early::new(vec![table(&lines), plain("after")]));
    assert_eq!(texts(&document.sections[0].blocks), ["a|b/|c|d/e|f", "after"]);
    let Block::Table(table) = &document.sections[0].blocks[0] else { panic!("no table") };
    let widths = |row: usize| -> Vec<i64> {
        table.rows[row].cells.iter().map(|cell| cell.width.in_units(docmeleon_core::Unit::TWIP)).collect()
    };
    let near = |row: usize, all: &[i64]| {
        let own = widths(row);
        assert!(own.len() == all.len() && own.iter().zip(all).all(|(a, b)| (a - b).abs() < 5), "{own:?}");
    };
    // The text is 8000 wide.
    near(0, &[2000, 6000]);
    near(1, &[2000, 4000, 2000]);
    near(2, &[2000, 6000]);
}

#[test]
fn pages_and_frames() {
    let band = |name: &str| {
        let own = [(0xd1, size(0, 0, 0)), (0xd8, lengths(&[0, 170])), (0xd9, story(&[plain(name)]))];
        let head = [&le16(&[-2, 0x6000, -1])[..], &[1]].concat();
        [&[1][..], &record(0x0e, &[record(0x34, &head), words("Header"), set(&own)].concat())].concat()
    };
    let part = |width: i32, left: i32, right: i32| le32(&[width, left, right]);
    let columns = [
        [&[0, 1, 200, 0][..], &le32(&[8000, 1, 1]), &[1], &[0; 8], &le16(&[2])].concat(),
        part(4000, 0, 100),
        part(4000, 100, 0),
    ]
    .concat();
    let new = format(FRAME, 5, &[(0xe7, [&words("Columns")[..], &le16(&[-0x8000 + 3])].concat())]);
    let anchor = |kind: u8| (0xe3, [&[kind][..], &le16(&[1]), &[0; 4]].concat());
    let at = |id: u8| (id, [&lengths(&[100])[..], &[0, 1, 0, 0, 0]].concat());
    let own = frame(&[
        (0xd1, size(2, 3000, 500)),
        at(0xe0),
        at(0xe1),
        anchor(14),
        (0xd9, story(&[plain("Beside")])),
    ]);
    let gif = frame(&[(0xd1, size(2, 3000, 500)), anchor(1), (0xd9, story(&[picture(b"GIF89a")]))]);
    let mut made = Early::new(vec![
        paragraph(1, &[], None, b"One", &[own]),
        paragraph(1, &[(FRAME, 5)], None, b"Two", &[new]),
        record(0x11, &le16(&[-2, -2])),
    ]);
    made.frames = vec![gif];
    made.pages = vec![
        page("Standard", 0, &[(0xda, band("Above")), (0xdb, vec![0])]),
        page("Columns", 1, &[(0xea, columns)]),
    ];
    let (document, losses) = read(&made);
    let [first, second] = &document.sections[..] else { panic!("{} sections", document.sections.len()) };
    assert_eq!(texts(&first.blocks), ["<true>", "Beside", "One"]);
    assert_eq!(texts(&second.blocks), ["Two"]);
    assert_eq!(texts(first.headers.other.as_ref().unwrap()), ["Above"]);
    assert_eq!((Some(first.page.width), Some(first.page.margins.left)), (twips(10_000), twips(1000)));
    // The header is a line high, with room under it.
    assert_eq!(Some(first.page.margins.top), twips(1000 + 283 + 170));
    assert_eq!((second.columns.count, second.first_page), (2, Some(3)));
    assert_eq!(document.pictures[0].kind, PictureKind::Gif);
    let mut lost = lost(&losses);
    lost.sort_by_key(|own| format!("{own:?}"));
    let near = |what: What| (what, How::Approximated, 1);
    assert_eq!(lost, [near(What::Object), (What::Object, How::Dropped, 1), near(What::Picture)]);
}

#[test]
fn numbers() {
    let numbers = [level(".", "", (4, 0, 1), [283, -283]), level(")", "", (1, 0, 2), [566, -283])];
    let signs = [level(".", "StarBats", (6, b';', 0), [283, -283])];
    let own = |level: u8, rule: i32, text: &str| paragraph(1, &[], Some((level, rule)), text.as_bytes(), &[]);
    let mut made = Early::new(vec![
        paragraph(2, &[], None, b"Chapter", &[]),
        own(0, 0, "a"),
        own(1, 0, "b"),
        own(0, 1, "sign"),
        plain("between"),
        own(0, 0, "c"),
        paragraph(2, &[], None, b"Chapter", &[]),
    ]);
    made.styles.push(style("Heading", [0, 1], 0, &[]));
    made.numberings = vec![levels(&numbers), levels(&signs)];
    made.headings = vec![level("", "", (2, 0, 1), [0, 0])];
    let document = whole(&made);
    let shown = ["I→Chapter", "1.→a", "1.a)→b", "\u{f03b}→sign", "between", "2.→c", "II→Chapter"];
    let all = texts(&document.sections[0].blocks);
    assert_eq!(
        all.iter().map(|own| own.replace('→', "")).collect::<Vec<_>>(),
        shown.map(|own| own.replace('→', ""))
    );
}

#[test]
fn parts_with_names() {
    let piece = [&[3, 1][..], &words("Offer"), &words("OF"), &le16(&[1]), &plain("A piece of text")].concat();
    let index = [record(0x2c, &[0; 20]), story(&[plain("Contents")])].concat();
    let document = whole(&Early::new(vec![record(0x32, &piece), record(0x2d, &index)]));
    assert_eq!(texts(&document.sections[0].blocks), ["A piece of text", "Contents"]);
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    let seeds = std::env::var("DOCMELEON_SEEDS").ok().and_then(|n| n.parse().ok()).unwrap_or(2000);
    let own = frame(&[(0xd1, size(2, 3000, 500)), (0xd9, story(&[picture(b"GIF89a"), plain("In a frame")]))]);
    let note = [words(""), le16(&[1]), story(&[plain("Below")])].concat();
    let marks = stretches(&[(0, 0, 0x8c, note), (1, 3, 0x6d, vec![6]), (4, 4, 0x88, vec![4, 0, 0, 0])]);
    let look = format(PARAGRAPH, 1, &[(0xa2, vec![3]), (0xa4, vec![2, 0, 0, 0, 0])]);
    let inner = line(&[cell(3, Some(750), &story(&[plain("b"), plain("c")]))]);
    let mut made = Early::new(vec![
        paragraph(1, &[(PARAGRAPH, 1)], Some((0, 0)), b"\xffab \xff", &[look, own.clone(), marks]),
        table(&[line(&[cell(1, Some(250), &story(&[plain("a")])), cell(2, Some(750), &inner)])]),
        paragraph(2, &[(PARAGRAPH, 1)], None, b"the end", &[]),
    ]);
    made.styles.push(style("Heading", [1, 2], 0, &[format(LETTERS, 0, &[(0x46, font("Arial", 1))])]));
    made.frames = vec![own];
    made.numberings = vec![levels(&[level(".", "", (4, 0, 1), [283, -283])])];
    let whole = made.bytes();
    open(&whole, &limits).unwrap();
    for seed in 0..seeds {
        let mut random = Random::new(seed);
        let pieces: [&[u8]; 6] =
            [b"\xff\xff", b"\0\0\0\0", b"\x0f\x04\0\0", b"\x04\xff\xff\xff", b"\x1a", b"\x0b"];
        let mut data = whole[..0x381].to_vec();
        data.extend(damage(&mut random, &whole[0x381..], &pieces));
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
