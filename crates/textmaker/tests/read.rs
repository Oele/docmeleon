//! What is read of files that are made here.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_text::{
    Alignment, Block, BorderKind, Capitals, CellJoin, CharProps, Document, FieldKind, InlineKind,
    LineSpacing, Lines, Paragraph, PictureKind, Position, RowHeight, SectionStart, StyleKind, TabKind,
    TabLeader, Underline,
};
use docmeleon_textmaker::{File, Version, is_textmaker, open};

mod made;

use made::{
    BOLD, Cell, Drawing, ITALIC, Look, Made, NORMAL, Par, Row, Stand, Style, Thing, UNDERLINED, What as Is,
    letters, made, metafile, par, png,
};

fn read(made: &Made) -> (Document, Losses) {
    open(&made.file(), &Limits::default()).unwrap()
}

/// The document of a file of which nothing is lost.
fn whole(made: &Made) -> Document {
    let (document, losses) = read(made);
    assert!(losses.is_empty(), "version {}: {losses:?}", made.version);
    document
}

fn count(losses: &Losses, what: What, how: How) -> u32 {
    losses.iter().filter(|loss| (loss.what, loss.how) == (what, how)).map(|loss| loss.count).sum()
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    document.sections.iter().flat_map(|section| &section.blocks).map(of).collect()
}

/// The text of a paragraph, with signs for what is not text.
fn text(paragraph: &Paragraph) -> String {
    let one = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Break(_) => "^".into(),
        InlineKind::Field(field) => format!("<{:?}>", field.kind),
        InlineKind::Picture(_) => "@".into(),
        _ => "?".into(),
    };
    paragraph.inlines.iter().map(|inline| one(&inline.kind)).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    let one = |block: &Block| match block {
        Block::Paragraph(paragraph) => text(paragraph),
        Block::Table(table) => {
            let cells = table.rows.iter().map(|row| {
                let cells: Vec<String> = row.cells.iter().map(|cell| texts(&cell.blocks).join("/")).collect();
                cells.join("|")
            });
            format!("[{}]", cells.collect::<Vec<_>>().join("||"))
        }
    };
    blocks.iter().map(one).collect()
}

/// The texts of a paragraph with all of what they look like.
fn runs(document: &Document, paragraph: &Paragraph) -> Vec<(String, CharProps)> {
    let run = |inline: &docmeleon_text::Inline| {
        let InlineKind::Text(text) = &inline.kind else { return None };
        Some((text.clone(), document.chars_at(&inline.props, inline.style, paragraph.style)))
    };
    paragraph.inlines.iter().filter_map(run).collect()
}

fn unit(made: &Made) -> Unit {
    Unit::per_inch(if made.version < 5 { 1200 } else { 1440 })
}

fn thing(what: Is) -> Thing {
    Thing { sides: [0, 0, 600, 300], flags: 0, what }
}

fn cell(look: u16, at: u16, story: Option<&str>) -> Cell {
    Cell { look, left: 1000 * at, width: 1000, story: story.map(|text| vec![par(text)]) }
}

#[test]
fn text_of_all_versions() {
    let kinds = [
        Version::First,
        Version::Second,
        Version::Third,
        Version::Fourth,
        Version::Fifth,
        Version::Sixth,
        Version::Seventh,
    ];
    for (version, kind) in kinds.into_iter().enumerate() {
        let mut file = made(version);
        file.text = vec![par("One\ttwo é"), par(""), par("a\nb"), par("co\u{4}op")];
        file.info = ["A title", "What it is about", "A name", "words", "More of it"];
        let data = file.file();
        assert!(is_textmaker(&data));
        let parsed = File::parse(&data).unwrap();
        assert_eq!((parsed.version(), parsed.to_bytes()), (kind, &data[..]));
        assert_eq!(parsed.clone().into_owned().table(4), parsed.table(4));
        let document = whole(&file);
        let expected = ["One|two é", "", "a/b", "co\u{ad}op"];
        assert_eq!(texts(&document.sections[0].blocks), expected);
        assert_eq!(document.info.title.as_deref(), Some("A title"));
        assert_eq!(document.info.subject.as_deref(), Some("What it is about"));
        assert_eq!(document.info.author.as_deref(), Some("A name"));
        assert_eq!(document.info.keywords.as_deref(), Some("words"));
        assert_eq!(document.info.comment.as_deref(), Some("More of it"));
        let unit = unit(&file);
        let inch = |inches: i64, more: i64| {
            let per = if version < 5 { 1200 } else { 1440 };
            Length::new(inches * per + more, unit)
        };
        let page = document.sections[0].page;
        assert_eq!((page.width, page.height), (inch(8, 0), inch(11, 0)));
        let margins = page.margins;
        let sides = [margins.left, margins.top, margins.right, margins.bottom];
        assert_eq!(sides, [inch(1, 0), inch(1, 10), inch(1, 20), inch(1, 30)]);
        assert_eq!(document.default_tab, Some(Length::new(590, unit)));
        let run = &runs(&document, of(&document.sections[0].blocks[0]))[0].1;
        assert_eq!(run.font.as_deref(), Some("Times New Roman"));
        let ten = if version < 5 { 167 } else { 200 };
        assert_eq!(run.size, Some(Length::new(ten, unit)));
    }
}

#[test]
fn other_files() {
    let data = made(3).file();
    assert_eq!(open(b"MV and more of it", &Limits::default()).unwrap_err(), Error::NotThisFormat);
    let mut other = data.clone();
    other[8] = 24;
    assert_eq!(File::parse(&other).unwrap_err(), Error::UnsupportedVersion);
    let limits = Limits { memory: 100, ..Limits::default() };
    assert!(matches!(open(&data, &limits), Err(Error::Limit(_))));
    // Only its beginning: that it is damaged is no error.
    let (document, losses) = open(&data[..22], &Limits::default()).unwrap();
    assert_eq!((document.sections.len(), losses.count(What::Damage) > 0), (1, true));
}

#[test]
fn looks_of_letters() {
    for version in 0..7 {
        let mut file = made(version);
        file.looks.push(Look { font: 1, size: -333, bits: NORMAL | ITALIC, color: 5, ..Look::default() });
        file.stands.push(Stand { look: 1, ..file.stands[0] });
        let mut one = letters("a");
        for (what, value, letter) in [
            (8, BOLD, "b"),
            (9, 3, "c"),
            (12, 1, "d"),
            (1, 1, "e"),
            (2, 400, "f"),
            (3, 1, "g"),
            (15, 75, "h"),
            (6, 50, "i"),
            (7, 60, "j"),
            (8, 0x8000, "k"),
        ] {
            one.extend(file.set(what, value));
            one.extend(letters(letter));
        }
        file.text = vec![Par { text: one, ..Par::default() }, Par { format: 1, ..par("all of it") }];
        let document = whole(&file);
        let runs = runs(&document, of(&document.sections[0].blocks[0]));
        assert_eq!(runs.iter().map(|run| &run.0[..]).collect::<String>(), "abcdefghijk");
        let of = |letter: &str| &runs.iter().find(|run| run.0 == letter).unwrap().1;
        let unit = unit(&file);
        assert_eq!([of("a"), of("b"), of("k")].map(|run| run.bold), [None, Some(true), None]);
        assert_eq!([of("b"), of("c")].map(|run| run.underline), [None, Some(Underline::Words)]);
        assert_eq!([of("c"), of("d")].map(|run| run.italic), [None, Some(true)]);
        assert_eq!(of("e").font.as_deref(), Some("Arial"));
        assert_eq!([of("f"), of("i")].map(|run| run.size), [Some(Length::new(400, unit)); 2]);
        assert_eq!(of("g").color, Some(Color::Rgb(Rgb::from_bytes([0, 0, 255]))));
        assert_eq!(of("h").capitals, Some(Capitals::Small));
        assert_eq!(of("i").position, Some(Position::Raised(Length::new(200, unit))));
        // Raised by half of what they were, and then smaller.
        assert_eq!(of("j").position, Some(Position::Raised(Length::new(200, unit))));
        assert_eq!(of("j").size, Some(Length::new(240, unit)));

        let (_, all) = &self::runs(&document, self::of(&document.sections[0].blocks[1]))[0];
        assert_eq!((all.font.as_deref(), all.size), (Some("Arial"), Some(Length::new(333, unit))));
        assert_eq!((all.italic, all.color), (Some(true), Some(Color::Rgb(Rgb::from_bytes([255, 0, 0])))));
    }
}

#[test]
fn signs_and_scripts() {
    let mut file = made(3);
    let text = [letters("a"), file.set(1, 2), letters("q\u{f0}"), file.set(1, 0x8000), letters("b")];
    file.text = vec![Par { text: text.concat(), ..Par::default() }];
    let document = whole(&file);
    assert_eq!(texts(&document.sections[0].blocks), ["a❑⇨b"]);

    let mut file = made(5);
    file.looks[0].others = [[1, 300], [1, 500]];
    file.looks[0].other_bits = 1 | 8;
    file.text = vec![par("one 漢字 שלום, two")];
    let document = whole(&file);
    let runs = runs(&document, of(&document.sections[0].blocks[0]));
    let of = |run: &(String, CharProps)| (run.0.clone(), run.1.bold, run.1.italic);
    let expected = [
        ("one ".to_owned(), None, None),
        ("漢字 ".into(), Some(true), None),
        ("שלום, ".into(), None, Some(true)),
        ("two".into(), None, None),
    ];
    assert_eq!(runs.iter().map(of).collect::<Vec<_>>(), expected);
    assert_eq!(runs[1].1.font.as_deref(), Some("Arial"));
    assert_eq!([1, 2].map(|at| runs[at].1.size), [300, 500].map(|n| Some(Length::new(n, unit(&file)))));
}

#[test]
fn packed_letters() {
    for version in 4..7 {
        let mut file = made(version);
        file.is_packed = true;
        let text = [
            letters("An odd number of letters that take less room, é and "),
            file.set(8, BOLD),
            letters("漢 \u{1d11e}"),
            file.set(8, 0x8000),
            letters("the rest of it"),
        ];
        file.text = vec![Par { text: text.concat(), ..Par::default() }];
        let text = "An odd number of letters that take less room, é and 漢 \u{1d11e}the rest of it";
        assert_eq!(texts(&whole(&file).sections[0].blocks), [text]);
    }
}

#[test]
fn how_paragraphs_stand() {
    for version in 0..7 {
        let mut file = made(version);
        let unit = unit(&file);
        file.tabs.push((590, vec![[0, 1000], [1, 2000], [3, 3000], [0x102, 4000]]));
        file.stands.push(Stand {
            flags: 0x8004 | 3 | 0x80 | 0x100,
            left: 100,
            right: 200,
            first: -50,
            above: 30,
            below: 40,
            lines: 150,
            tabs: 1,
            ..Stand::default()
        });
        file.stands.push(Stand { flags: 0x8006 | 0x10, lines: 0x8000 | 300, ..Stand::default() });
        file.text = vec![par("a"), Par { format: 1, ..par("b") }, Par { format: 2, ..par("c") }];
        let (document, losses) = read(&file);
        // What leads to a tab.
        assert_eq!((losses.iter().count(), count(&losses, What::ParagraphFormat, How::Approximated)), (1, 1));
        let paragraphs = paragraphs(&document);
        let props = document.paras_at(&paragraphs[1].props, paragraphs[1].style);
        let length = |n| Some(Length::new(n, unit));
        assert_eq!(props.alignment, Some(Alignment::Justify));
        assert_eq!([props.left, props.right, props.first_line], [length(100), length(200), length(-50)]);
        assert_eq!([props.above, props.below], [length(30), length(40)]);
        assert_eq!(props.line_spacing, Some(LineSpacing::Multiple(Lines::new(150, 100))));
        assert_eq!((props.keep_with_next, props.hyphenation), (Some(true), Some(true)));
        let tabs = props.tabs.unwrap();
        let kinds: Vec<_> = tabs.iter().map(|tab| (tab.kind, tab.leader)).collect();
        let none = TabLeader::None;
        let expected = [
            (TabKind::Left, none),
            (TabKind::Right, none),
            (TabKind::Decimal, none),
            (TabKind::Center, TabLeader::Dots),
        ];
        assert_eq!((kinds, tabs[1].position), (expected.into(), Length::new(2000, unit)));
        let props = document.paras_at(&paragraphs[2].props, paragraphs[2].style);
        assert_eq!(props.alignment, Some(Alignment::Center));
        assert_eq!(props.line_spacing, Some(LineSpacing::AtLeast(Length::new(300, unit))));
        assert_eq!(props.page_break_before, Some(true));
    }
}

#[test]
fn styles_and_what_goes_beyond_them() {
    for version in [2, 3, 4, 5, 6] {
        let mut file = made(version);
        let none = if version == 6 { 4094 } else { 1 };
        file.looks.push(Look { bits: BOLD, size: 400, ..file.looks[0] });
        file.looks.push(Look { bits: BOLD | UNDERLINED, color: 1, ..file.looks[0] });
        file.stands.push(Stand { look: 1, above: 100, level: 1, style: 1, ..file.stands[0] });
        file.styles = vec![
            Style { name: "Normal", ..Style::default() },
            Style { name: "Heading 1", based_on: 0, format: 1, next: 0, ..Style::default() },
            Style { name: "Hidden", based_on: none, bits: 0x2000, ..Style::default() },
        ];
        if version == 6 {
            file.styles[0].based_on = none;
        }
        // It says that it is blue and has a line below, and not that it is bold.
        file.letter_styles.push(Style { name: "Link", format: 2, parts: 0x0104, ..Style::default() });
        let linked =
            [letters("to "), file.set(19, 1), letters("there"), file.set(19, 0x8000), letters(" and")];
        file.text =
            vec![Par { format: 1, ..par("Heading") }, Par { text: linked.concat(), ..Par::default() }];
        let document = whole(&file);
        let names: Vec<_> = document.styles.iter().map(|style| (&style.name[..], style.kind)).collect();
        let (all, some) = (StyleKind::Paragraph, StyleKind::Character);
        assert_eq!(names, [("Normal", all), ("Heading 1", all), ("Link", some)]);
        assert_eq!(document.styles[1].based_on.map(|id| id.0), Some(0));
        assert_eq!(document.styles[1].chars.bold, Some(true));
        assert_eq!(document.styles[1].paras.outline_level, Some(1));
        assert_eq!((document.styles[2].chars.bold, document.styles[2].chars.size), (None, None));
        let paragraphs = paragraphs(&document);
        assert!(paragraphs[0].props.is_empty() && paragraphs[0].inlines[0].props.is_empty());
        let runs = runs(&document, paragraphs[1]);
        assert_eq!(paragraphs[1].inlines[1].style.map(|id| id.0), Some(2));
        assert!(paragraphs[1].inlines[1].props.is_empty());
        let there = &runs[1].1;
        assert_eq!((there.underline, there.bold), (Some(Underline::Single), None));
        assert_eq!(there.color, Some(Color::Rgb(Rgb::from_bytes([0, 0, 255]))));
        assert_eq!(runs[2].1.underline, None);
    }
}

#[test]
fn styles_that_are_not_there() {
    let mut file = made(3);
    file.stands.push(Stand { style: 9, ..file.stands[0] });
    let text = [file.set(19, 7), letters("a")].concat();
    file.text = vec![Par { text, format: 1, ..Par::default() }, Par { format: 8, ..par("b") }];
    let (document, losses) = read(&file);
    assert_eq!(texts(&document.sections[0].blocks), ["a", "b"]);
    assert_eq!((losses.count(What::Style), losses.count(What::Damage)), (2, 1));
}

#[test]
fn bullets_and_numbers() {
    for version in 0..7 {
        let mut file = made(version);
        let is_early = version < 2;
        file.looks.push(Look { font: 2, ..file.looks[0] });
        // A bullet, a sign of Wingdings and a number.
        file.lists = if is_early {
            vec![
                vec![1],
                vec![2, 100, 300, 0, 0, 43, 0],
                vec![4, 100, 300, 0, 0, 0x71, 0],
                vec![10, 100, 300, 0],
            ]
        } else {
            let list = |kind, look, sign| vec![kind, 300, 0, look, sign];
            vec![vec![1], list(2, 0, 43), list(2, 1, 0x71), list(10, 0xffff, 0)]
        };
        file.stands.extend([1, 2, 3].map(|list| Stand { left: 500, list, ..Stand::default() }));
        file.text = [1, 2, 3, 0, 3].map(|format| Par { format, ..par("x") }).into();
        let (document, losses) = read(&file);
        assert_eq!(count(&losses, What::List, How::Approximated), 1);
        let labels: Vec<String> = paragraphs(&document)
            .iter()
            .map(|paragraph| {
                let inlines = paragraph.label.as_ref().map(|label| label.inlines.clone()).unwrap_or_default();
                text(&Paragraph { inlines, ..Paragraph::default() })
            })
            .collect();
        assert_eq!(labels, ["•|", "❑|", "1.|", "", "2.|"]);
        let first = paragraphs(&document)[0];
        let props = document.paras_at(&first.props, first.style);
        let sides = [props.left, props.first_line];
        assert_eq!(sides, [500, -300].map(|n| Some(Length::new(n, unit(&file)))));
    }
}

#[test]
fn lines_and_shades() {
    for version in 0..7 {
        let mut file = made(version);
        let is_early = version < 2;
        // Above a line, below two, at the left a red one, the room between them and the text, and yellow or blue behind it.
        file.borders.push(if is_early {
            let lines = [[0; 4], [1, 10, 0, 0], [2, 20, 10, 20], [0x0501, 10, 0, 0], [0; 4]].concat();
            [lines, vec![0, 30, 40, 50, 60, 0x60, 0]].concat()
        } else {
            let lines = [[0; 5], [1, 10, 0, 0, 0], [2, 20, 10, 20, 0], [1, 10, 0, 0, 5], [0; 5]].concat();
            [lines, vec![0, 30, 40, 50, 60, 0, 100, 0, 1]].concat()
        });
        let shade = match version {
            0 => vec![0, 0, 0, 0, 0, 101 << 8 | 0x70],
            1 => vec![0, 0, 0, 0, 0, 0x0170, 50],
            _ => vec![0, 0, 0, 0, 0, 0x0100, 50, 0, 7],
        };
        file.borders.push([vec![0; if is_early { 20 } else { 25 }], shade].concat());
        file.stands.extend([1, 2].map(|borders| Stand { borders, ..file.stands[0] }));
        file.text = [1, 2].map(|format| Par { format, ..par("x") }).into();
        let (document, _) = read(&file);
        let paragraphs = paragraphs(&document);
        let props = document.paras_at(&paragraphs[0].props, paragraphs[0].style);
        let borders = props.borders.unwrap();
        let unit = unit(&file);
        let kinds =
            [borders.sides.top, borders.sides.bottom, borders.sides.left].map(|line| line.unwrap().kind);
        assert_eq!(kinds, [BorderKind::Single, BorderKind::Double, BorderKind::Single]);
        let left = borders.sides.left.unwrap();
        assert_eq!(left.color, Color::Rgb(Rgb::from_bytes([255, 0, 0])));
        assert_eq!((left.width, borders.sides.right), (Length::new(10, unit), None));
        let room = borders.room;
        let room = [room.left, room.top, room.right, room.bottom];
        assert_eq!(room, [30, 40, 0, 60].map(|n| Length::new(n, unit)));
        let back = if is_early { [255, 255, 0] } else { [0, 0, 255] };
        assert_eq!(props.background, Some(Color::Rgb(Rgb::from_bytes(back))));
        let props = document.paras_at(&paragraphs[1].props, paragraphs[1].style);
        let Some(Color::Rgb(mixed)) = props.background else { panic!("no shade in version {version}") };
        let expected = if version == 0 { 0 } else { 0x80 };
        assert!(mixed.to_bytes().iter().all(|&part| part.abs_diff(expected) < 2), "{version}: {mixed:?}");
    }
}

#[test]
fn colors_of_the_document_itself() {
    for (version, number) in [(2, 0x201), (3, 0x11), (4, 0x201), (6, 0x201)] {
        let mut file = made(version);
        // As light, and as ink: half of the cyan and no other.
        file.colors = vec![[0, 1, 2, 3], [2, 128, 0, 0]];
        file.looks[0].color = number;
        file.text = vec![par("a")];
        let document = whole(&file);
        let color = runs(&document, paragraphs(&document)[0])[0].1.color;
        assert_eq!(color, Some(Color::Rgb(Rgb::from_bytes([127, 255, 255]))));
        file.looks[0].color = 0x200;
        let document = whole(&file);
        let color = runs(&document, paragraphs(&document)[0])[0].1.color;
        assert_eq!(color, Some(Color::Rgb(Rgb::from_bytes([1, 2, 3]))));
    }
}

#[test]
fn tables() {
    for version in 0..7 {
        let mut file = made(version);
        file.cells = if version < 2 {
            // A line above, and yellow.
            vec![vec![0], [vec![1, 12], vec![0; 15], vec![0x60]].concat()]
        } else {
            vec![vec![0], [vec![1, 12], vec![0; 22], vec![6]].concat()]
        };
        let rows = vec![
            Row { height: 300, cells: vec![cell(1, 0, Some("a")), cell(0, 1, Some("b"))] },
            Row { height: 0, cells: vec![cell(1, 0, Some("c")), cell(0, 1, None)] },
        ];
        let mut table = file.with("", thing(Is::Table(rows)), "");
        // One code for each cell.
        if version < 4 {
            table.text = [file.object(), file.object(), file.object()].concat();
        }
        file.text = vec![par("before"), table.clone(), table, par("after")];
        let document = whole(&file);
        let blocks = &document.sections[0].blocks;
        assert_eq!(texts(blocks), ["before", "[a|b||c|]", "", "[a|b||c|]", "after"]);
        let Block::Table(table) = &blocks[1] else { panic!("no table") };
        let unit = unit(&file);
        let row = &table.rows[0];
        assert_eq!(row.height, RowHeight::AtLeast(Length::new(300, unit)));
        assert_eq!((table.rows[1].height, row.cells[0].width), (RowHeight::Auto, Length::new(1000, unit)));
        let padding = [row.padding.left, row.padding.top, row.padding.right, row.padding.bottom];
        assert_eq!(padding, [40, 41, 42, 43].map(|n| Length::new(n, unit)));
        assert_eq!([row.cells[1].join, table.rows[1].cells[1].join], [CellJoin::First, CellJoin::WithAbove]);
        assert_eq!(row.cells[0].join, CellJoin::None);
        let borders = row.cells[0].borders;
        if version == 0 {
            // Those around the table are double, and those in it single.
            let kinds =
                [borders.top, borders.left, borders.right, borders.bottom].map(|line| line.unwrap().kind);
            let (one, two) = (BorderKind::Single, BorderKind::Double);
            assert_eq!(kinds, [two, two, one, one]);
        } else {
            assert_eq!(borders.top.map(|line| line.width), Some(Length::new(12, unit)));
            assert_eq!((borders.bottom, borders.left), (None, None));
            assert_eq!(row.cells[0].fill, Color::Rgb(Rgb::from_bytes([255, 255, 0])));
        }
        // The narrow versions count from the edge of the page, which has a margin of an inch.
        let left = if version < 4 { -1200 } else { 0 };
        assert_eq!(row.left, Length::new(left, unit));
    }
}

#[test]
fn fields() {
    for version in 0..7 {
        let mut file = made(version);
        let end = |text: &str| [letters(text), vec![0]].concat();
        let fill = |start: Vec<u16>, at: usize, text: &str| {
            let mut content = start;
            content.resize(at, 0);
            [content, end(text)].concat()
        };
        let is_wide = file.is_wide();
        let at = |narrow, wide| if is_wide { wide } else { narrow };
        let fields = [
            fill(vec![0, 6], 7, "{CITY}"),
            fill(vec![0, 6], 7, "Rome"),
            fill(vec![1], at(5, 3), "7"),
            fill(vec![2], at(11, 6), "d. mmmm yyyy\u{0}1. May 2001"),
            fill(vec![2], at(11, 6), "HH:MM\u{0}12:30"),
            fill(vec![14], at(5, 3), "9"),
            fill(vec![6, 12], at(3, 2), "A Company"),
            fill(vec![6, 12], at(3, 2), ""),
            fill(vec![8], at(291, 274), "12,50"),
            vec![18, 1],
            fill(vec![11], 3, "a place"),
            vec![99, 1],
        ];
        let all = fields.iter().flat_map(|field| file.field(field)).collect();
        file.text = vec![Par { text: all, ..Par::default() }];
        let (document, losses) = read(&file);
        let paragraph = of(&document.sections[0].blocks[0]);
        let word = |field: &str| FieldKind::Word(field.into());
        let expected = [
            (word("MERGEFIELD \"CITY\""), "{CITY}"),
            (FieldKind::PageNumber, "7"),
            (word("DATE \\@ \"d. MMMM yyyy\""), "1. May 2001"),
            (word("TIME \\@ \"HH:mm\""), "12:30"),
            (FieldKind::PageCount, "9"),
        ];
        let mut found = Vec::new();
        let mut plain = String::new();
        for inline in &paragraph.inlines {
            match &inline.kind {
                InlineKind::Field(field) => {
                    let result = Paragraph { inlines: field.result.clone(), ..Paragraph::default() };
                    found.push((field.kind.clone(), text(&result)));
                }
                InlineKind::Text(text) => plain.push_str(text),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(found, expected.map(|(kind, text)| (kind, text.to_owned())));
        assert_eq!(plain, "RomeA Company12,50");
        assert_eq!(count(&losses, What::Field, How::Replaced), 3);
        assert_eq!(count(&losses, What::Field, How::Dropped), 2);
        assert_eq!(losses.count(What::Bookmark), 1);
    }
}

#[test]
fn headers_and_footers() {
    for version in 0..7 {
        let mut file = made(version);
        let number = [letters("Page "), file.field(&[1, 0, 0, 0, 0, 0])].concat();
        let number = Par { text: number, ..Par::default() };
        let inch = if version < 5 { 1200 } else { 1440 };
        let footer =
            Thing { sides: [100, 10 * inch, 500, inch / 2], flags: 0x2040, what: Is::Text(vec![number]) };
        let header = Thing { sides: [100, 180, 500, 200], flags: 0x1040, what: Is::Text(vec![par("Top")]) };
        // The wide versions have one frame there.
        file.masters = vec![if version < 4 { vec![footer, header] } else { vec![footer] }];
        file.first_is_bare = true;
        file.text = vec![par("a")];
        let document = whole(&file);
        let section = &document.sections[0];
        let of = |bands: &docmeleon_text::Bands| bands.other.as_ref().map(|blocks| texts(blocks));
        assert_eq!(of(&section.footers), Some(vec!["Page <PageNumber>".into()]));
        let unit = unit(&file);
        assert_eq!(section.page.footer, Length::new((inch / 2).into(), unit));
        if version < 4 {
            assert_eq!(of(&section.headers), Some(vec!["Top".into()]));
            assert_eq!(section.page.header, Length::new(180, unit));
        }
        assert!(section.first_page_differs && section.footers.first.is_none());
    }
}

#[test]
fn columns_and_sections() {
    for version in 0..7 {
        let mut file = made(version);
        let two = if version < 4 { vec![0, 0, 2, 300, 0, 0, 0, 1] } else { vec![0, 2, 300, 0, 1] };
        let one = if version < 4 { vec![0, 0, 1] } else { vec![0, 1] };
        file.sections = vec![one, two];
        file.stands.push(Stand { flags: 0x10, ..file.stands[0] });
        file.text = vec![
            par("a"),
            Par { format: 1, ..par("b") },
            Par { section: 1, ..par("c") },
            Par { section: 1, format: 1, ..par("d") },
        ];
        let document = whole(&file);
        let sections: Vec<_> = document.sections.iter().map(|section| texts(&section.blocks)).collect();
        assert_eq!(sections, [["a", "b"], ["c", "^d"]]);
        assert_eq!(of(&document.sections[0].blocks[1]).props.page_break_before, Some(true));
        let section = &document.sections[1];
        assert_eq!((section.start, section.page), (SectionStart::Continuous, document.sections[0].page));
        let columns = &section.columns;
        assert_eq!((columns.count, columns.line), (2, true));
        assert_eq!(columns.gap, Length::new(300, unit(&file)));
        assert_eq!(document.sections[0].columns.count, 1);
    }
}

#[test]
fn what_stands_in_the_text() {
    for version in 0..4 {
        let mut file = made(version);
        let picture = file.with("a", thing(Is::Picture(metafile(true))), "b");
        let frame = file.with("c", thing(Is::Text(vec![par("inside")])), "d");
        let line = file.with("e", thing(Is::Line), "f");
        // Its file is elsewhere.
        let lost = file.with("g", thing(Is::Picture(b"C:\\PICTURES\\A.PCX".to_vec())), "h");
        file.text = vec![picture, frame, line, lost];
        let (document, losses) = read(&file);
        assert_eq!(texts(&document.sections[0].blocks), ["a@b", "cd", "inside", "ef", "gh"]);
        assert_eq!(count(&losses, What::Object, How::Approximated), 1);
        assert_eq!(count(&losses, What::Object, How::Dropped), 1);
        assert_eq!(count(&losses, What::Picture, How::Dropped), 1);
        assert_eq!(document.pictures.len(), 1);
        assert_eq!(
            (document.pictures[0].kind, &document.pictures[0].data[..]),
            (PictureKind::Wmf, &metafile(false)[..])
        );
        let InlineKind::Picture(placed) = &of(&document.sections[0].blocks[0]).inlines[1].kind else {
            panic!("no picture")
        };
        assert_eq!([placed.width, placed.height], [600, 300].map(|n| Some(Length::new(n, unit(&file)))));
    }
    // Forms.
    let mut file = made(3);
    file.text = vec![file.with("Take ", thing(Is::Choices(vec!["one", "two"])), ".")];
    let (document, losses) = read(&file);
    assert_eq!(texts(&document.sections[0].blocks), ["Take one."]);
    assert_eq!(count(&losses, What::Field, How::Replaced), 1);
    let mut file = made(6);
    file.text = vec![file.with("", thing(Is::Tick("Yes")), "")];
    let (document, losses) = read(&file);
    assert_eq!(texts(&document.sections[0].blocks), ["☐ Yes"]);
    assert_eq!(count(&losses, What::Field, How::Replaced), 1);
}

#[test]
fn what_stands_on_pages() {
    for version in 0..4 {
        let mut file = made(version);
        let at = |y, text| Thing { sides: [100, y, 500, 300], flags: 1, what: Is::Text(vec![par(text)]) };
        file.text = vec![par("1"), par("2"), par("3")];
        // The second page begins with the third paragraph.
        file.pages = vec![(0, vec![at(9000, "low"), at(1000, "high")]), (2, vec![at(700, "second")])];
        if version > 0 {
            let group = Is::Group(vec![at(1000, "one of"), at(1100, "some")]);
            file.pages[1].1.push(Thing { sides: [0, 10_000, 500, 500], flags: 1, what: group });
        }
        let (document, losses) = read(&file);
        let mut expected = vec!["high", "1", "2", "low", "second", "3"];
        if version > 0 {
            expected.extend(["one of", "some"]);
        }
        assert_eq!(texts(&document.sections[0].blocks), expected);
        let count = count(&losses, What::Object, How::Approximated);
        assert_eq!((count, losses.iter().count()), (if version > 0 { 4 } else { 3 }, 1));
    }
}

#[test]
fn drawings() {
    for version in 4..7 {
        let mut file = made(version);
        file.text = vec![par("1"), par("2"), par("3")];
        file.pages = vec![(0, Vec::new()), (2, Vec::new())];
        file.pictures = vec![b"no picture".to_vec(), png()];
        let sides = [100, 9000, 600, 300];
        file.drawings = vec![
            Drawing {
                text: Some(vec![par("with the first")]),
                paragraph: Some(0),
                sides,
                ..Drawing::default()
            },
            Drawing { picture: 2, page: 1, sides, ..Drawing::default() },
            Drawing { words: "LETTERS", page: 0, sides, ..Drawing::default() },
            // A line.
            Drawing { page: 1, sides, ..Drawing::default() },
            Drawing {
                text: Some(vec![par("on all pages")]),
                sides: [100, 700, 600, 300],
                ..Drawing::default()
            },
        ];
        file.masters = vec![Vec::new()];
        file.on_masters = vec![4];
        let (document, losses) = read(&file);
        let expected = ["1", "with the first", "2", "LETTERS", "3", "@"];
        assert_eq!(texts(&document.sections[0].blocks), expected);
        let header = document.sections[0].headers.other.as_ref().unwrap();
        assert_eq!(texts(header), ["on all pages"]);
        assert_eq!(
            (document.pictures[0].kind, &document.pictures[0].data[..]),
            (PictureKind::Png, &png()[..])
        );
        assert_eq!(count(&losses, What::Picture, How::Approximated), 1);
        assert_eq!(count(&losses, What::Object, How::Approximated), 3);
        assert_eq!(count(&losses, What::Object, How::Replaced), 1);
        assert_eq!(count(&losses, What::Object, How::Dropped), 1);
    }
}

#[test]
fn tabs_of_other_widths() {
    let mut file = made(4);
    file.tabs.push((1000, Vec::new()));
    file.stands.push(Stand { tabs: 1, ..file.stands[0] });
    file.text =
        vec![par("a\tb"), par("a\tb"), Par { format: 1, ..par("a\tb") }, Par { format: 1, ..par("c") }];
    let document = whole(&file);
    assert_eq!(document.default_tab, Some(Length::new(590, unit(&file))));
    let tabs = |at: usize| paragraphs(&document)[at].props.tabs.clone().unwrap_or_default();
    // As many as there is room for between the margins, and only where there are tabs.
    let places: Vec<_> = tabs(2).iter().map(|tab| tab.position).collect();
    assert_eq!(places, [1000, 2000, 3000, 4000, 5000, 6000, 7000].map(|n| Length::new(n, unit(&file))));
    assert_eq!([tabs(0).len(), tabs(3).len()], [0, 0]);
}

#[test]
fn what_is_not_known_is_told() {
    let mut file = made(3);
    file.stands.push(Stand { flags: 0x4000, ..file.stands[0] });
    file.looks.push(Look { bits: 0x2004, ..file.looks[0] });
    file.stands.push(Stand { look: 1, ..file.stands[0] });
    let code = [file.set(4, 1), letters("a\u{7}")].concat();
    file.text = vec![
        Par { format: 1, ..par("a") },
        Par { format: 2, ..par("b") },
        Par { text: code, ..Par::default() },
    ];
    let (document, losses) = read(&file);
    assert_eq!(texts(&document.sections[0].blocks), ["a", "b", "a"]);
    let counts =
        [What::ParagraphFormat, What::CharacterFormat, What::Character].map(|what| losses.count(what));
    assert_eq!(counts, [1, 2, 1]);
}

#[test]
fn text_after_damage() {
    for version in 1..7 {
        let mut file = made(version);
        let frame = file.with("two", thing(if version < 4 { Is::Box } else { Is::Tick("x") }), "");
        file.text = vec![par("one"), frame, par("three")];
        let mut data = file.file();
        // The kind of the frame, which comes behind the last code of its paragraph and a byte.
        let code: Vec<u8> = if version < 4 {
            [&b"two"[..], &[2, 0, 0, 0, 0, 0, 0, 0, 0, 2]].concat()
        } else {
            letters("two").into_iter().chain([2, 0, 0, 0, 2]).flat_map(|unit| unit.to_le_bytes()).collect()
        };
        let at = data.windows(code.len()).position(|part| part == code).unwrap() + code.len();
        data[at + 1] = 0x77;
        let (document, losses) = open(&data, &Limits::default()).unwrap();
        assert_eq!(texts(&document.sections[0].blocks), ["one", "two", "three"]);
        assert!(losses.count(What::Damage) > 0);
    }
}
