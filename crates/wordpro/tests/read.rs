//! Files made by hand, and what is read from them.

mod made;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use docmeleon_wordpro::{File, is_word_pro, open};
use made::{
    Attributes, BESIDE_FRAME, BESIDE_LAYOUT, CONTENTS_FRAME, COVERED_CELL, Content, Division, Doc, Edges,
    FOOTER, FORMS, FRAME, Face, Fonts, Form, GROUP, HEADER, HEADING_LAYOUT, Id, JOINED_CELL, Layout, Made,
    PAGE, POINT, Para, Row as Line, Run, Said, Stand, Style as Tag, Tab, cell, container, document, end, id,
    layout, named, other, page, para, paras, run, table,
};

const BLACK: [u8; 3] = [0; 3];
const RED: [u8; 3] = [255, 0, 0];

fn read(made: &Made, form: Form) -> (Document, Losses) {
    open(&made.bytes(form), &Limits::default()).unwrap_or_else(|e| panic!("{form:?}: {e}"))
}

/// What is read in the same way from each kind of file, and what is lost, how, and how often.
fn same(made: &Made) -> (Document, Vec<(What, How, u32)>) {
    let [early, old, new] = FORMS.map(|form| read(made, form));
    assert_eq!(early, old);
    assert_eq!(old, new);
    let packed = Made { is_packed: true, ..made.clone() };
    assert_eq!(read(&packed, Form::New), new);
    assert_eq!(read(&packed, Form::Old), new);
    let lost = lost(&new.1);
    (new.0, lost)
}

/// What is read without any loss.
fn whole(made: &Made) -> Document {
    let (document, lost) = same(made);
    assert_eq!(lost, []);
    document
}

/// What is read with these losses.
fn whole_but(made: &Made, expected: &[(What, How, u32)]) -> Document {
    let (document, lost) = same(made);
    assert_eq!(lost, expected);
    document
}

fn lost(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn paragraph(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn blocks(document: &Document) -> impl Iterator<Item = &Block> {
    document.sections.iter().flat_map(|section| &section.blocks)
}

fn main(document: &Document) -> Vec<&Paragraph> {
    blocks(document).map(paragraph).collect()
}

fn tables<'d>(document: &'d Document) -> Vec<&'d Table> {
    let table = |block: &'d Block| match block {
        Block::Table(table) => Some(table),
        Block::Paragraph(_) => None,
    };
    blocks(document).filter_map(table).collect()
}

/// The text of a block, with signs for what is no text.
fn text(block: &Block) -> String {
    let inline = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::LineBreak => "↵".into(),
        InlineKind::Break(kind) => format!("<{kind:?}>"),
        InlineKind::Picture(picture) => format!("<picture {}>", picture.picture.0),
        InlineKind::Field(Field { kind: FieldKind::Word(field), .. }) => format!("<{field}>"),
        InlineKind::Field(Field { kind, result }) => {
            format!("<{kind:?}{}>", result.iter().map(shown).collect::<String>())
        }
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("<{name}"),
        InlineKind::Bookmark(Bookmark::End(name)) => format!("{name}>"),
        other => panic!("{other:?}"),
    };
    match block {
        Block::Paragraph(paragraph) => {
            let label = paragraph.label.iter().flat_map(|label| &label.inlines);
            let label = label.map(|part| if part.kind == InlineKind::Tab { "→" } else { shown(part) });
            label.collect::<String>() + &paragraph.inlines.iter().map(inline).collect::<String>()
        }
        Block::Table(table) => {
            let cell = |cell: &Cell| texts(&cell.blocks).join("¶");
            let row = |row: &Row| row.cells.iter().map(cell).collect::<Vec<_>>().join("|");
            format!("[{}]", table.rows.iter().map(row).collect::<Vec<_>>().join("/"))
        }
    }
}

fn shown(inline: &Inline) -> &str {
    match &inline.kind {
        InlineKind::Text(text) => text,
        _ => "",
    }
}

fn texts(blocks: &[Block]) -> Vec<String> {
    blocks.iter().map(text).collect()
}

fn all(document: &Document) -> Vec<String> {
    blocks(document).map(text).collect()
}

fn points(n: i64) -> Option<Length> {
    Some(Length::points(n))
}

fn color(color: [u8; 3]) -> Color {
    Color::Rgb(Rgb::from_bytes(color))
}

/// A paragraph with these runs and its end.
fn line(mut runs: Vec<Run>) -> Para {
    runs.push(end());
    Para { runs, ..Para::default() }
}

fn stands(text: &str, stand: Stand) -> Para {
    Para { stand, ..para(text) }
}

fn fonts() -> Fonts {
    let face = |font: u16, size: i32| Face { font, size: size * POINT, ..Face::default() };
    Fonts {
        names: vec![b"Arial", b"Wingdings", b"\0\x8b\x5b\x53\x4f\0\0", b"Times New Roman CE"],
        faces: vec![
            face(1, 14),
            face(2, 0),
            face(3, 0),
            face(4, 0),
            Face { color: Some((RED, 0)), behind: Some(([1, 2, 3], 0)), ..Face::default() },
            Face { spacing: Some(-10 * POINT), color: Some((RED, 1)), ..Face::default() },
        ],
        attributes: vec![
            Attributes(1, 1, None, None),
            Attributes(2, 3, None, Some(2)),
            Attributes(4 | 0x100, 4 | 0x100, Some(2), Some(3)),
            Attributes(0x200 | 0x400, 0x600, None, Some(4)),
            Attributes(0, 0x300, Some(1), Some(1)),
        ],
    }
}

/// A file with this text and the fonts from above.
fn with_fonts(text: Vec<Para>) -> Made {
    let mut made = Made::new(text);
    made.documents[0].fonts = fonts();
    made
}

fn style(number: u16, name: &'static str, base: Option<Id>, look: (u16, u16), stand: Stand) -> Tag {
    Tag { id: id(number), name, base, look, stand }
}

#[test]
fn a_file_is_known_by_its_start() {
    let limits = Limits::default();
    for form in FORMS {
        let data = Made::new(vec![para("A text")]).bytes(form);
        assert!(is_word_pro(&data));
        assert_eq!(File::parse(&data).unwrap().to_bytes(), data);
        assert_eq!(File::parse(&data).unwrap().into_owned().to_bytes(), data);
        let little = Limits { memory: 1000, ..limits };
        assert!(matches!(open(&data, &little), Err(Error::Limit(_))));
    }
    assert_eq!(open(b"some text", &limits).unwrap_err(), Error::NotThisFormat);
    assert_eq!(open(b"WordPro and nothing that is a document", &limits).unwrap_err(), Error::NotThisFormat);
    // A container with something in it that nobody knows.
    let other = container(&[("WordProData".to_owned(), b"something else".to_vec())]);
    assert_eq!(open(&other, &limits).unwrap_err(), Error::UnsupportedVersion);
    for form in FORMS {
        assert_eq!(open(&Made::default().bytes(form), &limits).unwrap_err(), Error::NoText);
    }
}

#[test]
fn letters_and_what_stands_among_them() {
    let runs = vec![
        run("A text", &[Said::Unknown]),
        run(" goes on", &[]),
        other(4, &[]),
        run("caf\u{e9}\x07".chars().map(|c| c as u8).collect::<Vec<_>>(), &[]),
        other(9, &[]),
        other(0x0d, b"\x95"),
        other(0x0a, &[]),
        other(0x0e, b"\0\x8b\x5b\x53\x4f\0\0"),
        other(0x13, &[0; 9]),
        run("end", &[]),
    ];
    let made = Made::new(vec![line(runs), para(""), Para { is_short: true, ..para("Short") }]);
    let found = whole(&made);
    assert_eq!(all(&found), ["A text goes on→café ↵•\u{a0}宋体→end", "", "Short"]);
    assert_eq!(found.sections.len(), 1);
    // Runs that nothing is known of, and remarks.
    let runs = vec![run("a", &[]), other(0x0b, &[]), other(0x15, &[]), run("b", &[])];
    let (found, lost) = same(&Made::new(vec![line(runs)]));
    assert_eq!(all(&found), ["ab"]);
    assert_eq!(lost, [(What::Comment, How::Dropped, 1), (What::Unknown, How::Dropped, 1)]);
}

#[test]
fn how_letters_look() {
    let piece = |text: &'static str, attributes: u16, face: u16| run(text, &[Said::Look(attributes, face)]);
    let runs = vec![
        piece("bold", 1, 0),
        piece("italic", 2, 0),
        piece("struck", 3, 0),
        piece("small", 4, 0),
        piece("none", 5, 0),
        piece("Arial", 0, 1),
        piece("\x4a", 0, 2),
        piece("\x4a", 0, 3),
        piece("\u{15}", 0, 4),
        piece("colours", 0, 5),
        run("hidden", &[Said::Hidden(true)]),
        run("shown", &[Said::Hidden(false)]),
        run("nl", &[Said::Language(0x413)]),
        run(b"\xbe", &[Said::Set(1250)]),
        run(b"\xbe", &[Said::Look(0, 4), Said::Set(1252)]),
        run(b"\xbe", &[Said::Look(0, 4)]),
        run("styled", &[Said::Style(id(20))]),
        run("beyond", &[Said::Look(2, 0), Said::Style(id(20))]),
        run("nobody", &[Said::Look(99, 99)]),
    ];
    let mut made = with_fonts(vec![Para { runs, ..Para::default() }]);
    made.character_styles = vec![(id(20), "Loud", (1, 1))];
    let found = whole(&made);
    let own = &main(&found)[0].inlines;
    let props: Vec<(&str, &CharProps)> = own.iter().map(|own| (shown(own), &own.props)).collect();
    let none = CharProps::default;
    let expected = [
        ("bold", CharProps { bold: Some(true), ..none() }),
        (
            "italic",
            CharProps { bold: Some(false), italic: Some(true), underline: Some(Underline::Single), ..none() },
        ),
        (
            "struck",
            CharProps {
                strike: Some(Strike::Single),
                position: Some(Position::Super),
                capitals: Some(Capitals::All),
                underline: Some(Underline::Double),
                ..none()
            },
        ),
        (
            "small",
            CharProps {
                position: Some(Position::Sub),
                capitals: Some(Capitals::Small),
                underline: Some(Underline::Words),
                ..none()
            },
        ),
        (
            "none",
            CharProps {
                position: Some(Position::Normal),
                capitals: Some(Capitals::None),
                underline: Some(Underline::None),
                ..none()
            },
        ),
        ("Arial", CharProps { font: Some("Arial".into()), size: points(14), ..none() }),
        ("\u{f04a}", CharProps { font: Some("Wingdings".into()), ..none() }),
        ("J", CharProps { font: Some("宋体".into()), ..none() }),
        (" ", CharProps { font: Some("Times New Roman CE".into()), ..none() }),
        ("colours", CharProps { color: Some(color(RED)), background: Some(color([1, 2, 3])), ..none() }),
        ("hidden", CharProps { hidden: Some(true), ..none() }),
        ("shown", CharProps { hidden: Some(false), ..none() }),
        ("nl", CharProps { language: Some("nl-NL".into()), ..none() }),
        ("ľ", none()),
        ("¾ľ", CharProps { font: Some("Times New Roman CE".into()), ..none() }),
        ("styled", none()),
        (
            "beyond",
            CharProps { bold: Some(false), italic: Some(true), underline: Some(Underline::Single), ..none() },
        ),
        ("nobody", none()),
    ];
    assert_eq!(props.len(), expected.len());
    for (found, expected) in props.iter().zip(&expected) {
        assert_eq!((found.0, found.1), (expected.0, &expected.1));
    }
    let loud = own.iter().filter_map(|own| own.style).collect::<Vec<_>>();
    assert_eq!(loud, [StyleId(0); 2]);
    assert_eq!(found.styles[0].name, "Loud");
    assert_eq!(found.styles[0].kind, StyleKind::Character);
    let loud = CharProps { bold: Some(true), font: Some("Arial".into()), size: points(14), ..none() };
    assert_eq!(found.styles[0].chars, loud);

    // A style that is not there.
    let (_, lost) = same(&Made::new(vec![line(vec![run("a", &[Said::Style(id(21))])])]));
    assert_eq!(lost, [(What::Style, How::Dropped, 1)]);

    // Small letters, and a capital for each word.
    for kind in [3, 4] {
        let mut made = with_fonts(vec![line(vec![run("A Word", &[Said::Look(6, 0)])])]);
        made.documents[0].fonts.attributes.push(Attributes(0, 0, Some(kind), None));
        let found = whole_but(&made, &[(What::CharacterFormat, How::Approximated, 1)]);
        assert_eq!(all(&found), ["A Word"]);
    }

    // The room between letters goes with their size and with the font.
    let looks = [[Said::Look(0, 1), Said::Unknown], [Said::Look(0, 6), Said::Unknown]];
    let runs = vec![run("wide", &looks[0]), run("near", &looks[1])];
    let (found, lost) = same(&with_fonts(vec![line(runs)]));
    assert_eq!(lost, [(What::CharacterFormat, How::Approximated, 1)]);
    let near = &main(&found)[0].inlines[1].props;
    // A tenth of two fifths of 12 points, and the colour of the window.
    assert_eq!(near.spacing, Some(Length::ZERO - Length::points(12).scaled(4, 100)));
    assert_eq!(near.color, Some(Color::Auto));
}

#[test]
fn styles_and_what_they_are_based_on() {
    let body = Stand { alignment: Some(3), breaks: Some((0x84, 0x84, "Title")), ..Stand::default() };
    let title = Stand {
        alignment: Some(2),
        breaks: Some((0x40, 0x45, "")),
        levels: Some((7, 7, [2, 1])),
        ..Stand::default()
    };
    let mut made = with_fonts(vec![
        Para { style: Some(id(10)), ..para("In the style") },
        Para { style: Some(id(11)), ..stands("Beyond it", Stand { alignment: Some(1), ..Stand::default() }) },
        Para { style: Some(id(11)), runs: vec![run("big", &[Said::Look(1, 1)]), end()], ..Para::default() },
    ]);
    made.styles = vec![
        style(12, "Unused", None, (0, 0), Stand::default()),
        style(11, "Title", None, (1, 0), title.clone()),
        style(10, "Body", None, (0, 1), body.clone()),
    ];
    let found = whole(&made);
    let of = |name: &str| found.styles.iter().find(|style| style.name == name).unwrap();
    let at = |name: &str| StyleId(found.styles.iter().position(|style| style.name == name).unwrap() as u32);
    assert_eq!(found.styles.len(), 3);
    assert_eq!(
        of("Body").chars,
        CharProps { font: Some("Arial".into()), size: points(14), ..CharProps::default() }
    );
    let paras =
        ParaProps { alignment: Some(Alignment::Justify), keep_together: Some(true), ..ParaProps::default() };
    assert_eq!(of("Body").paras, paras);
    assert_eq!(of("Body").next, Some(at("Title")));
    assert_eq!(of("Title").chars, CharProps { bold: Some(true), ..CharProps::default() });
    let paras = ParaProps {
        alignment: Some(Alignment::Center),
        keep_with_next: Some(true),
        outline_level: Some(2),
        ..ParaProps::default()
    };
    assert_eq!(of("Title").paras, paras);
    let own = main(&found);
    assert_eq!(
        own.iter().map(|own| own.style).collect::<Vec<_>>(),
        [Some(at("Body")), Some(at("Title")), Some(at("Title"))]
    );
    assert_eq!(own[0].props, ParaProps::default());
    assert_eq!(own[1].props, ParaProps { alignment: Some(Alignment::Right), ..ParaProps::default() });
    // What the style says already is not said again.
    assert_eq!(
        own[2].inlines[0].props,
        CharProps { font: Some("Arial".into()), size: points(14), ..CharProps::default() }
    );

    // Only the first files have no style that others are based on.
    made.styles[1].base = Some(id(10));
    made.styles[2].base = Some(id(11));
    for form in [Form::Old, Form::New] {
        let (found, losses) = read(&made, form);
        assert!(losses.is_empty());
        // The two are based on each other: one of them is read as if it were based on nothing.
        let based = found.styles.iter().filter(|style| style.based_on.is_some()).count();
        assert_eq!(based, 1);
    }
    made.styles[2].base = None;
    for form in [Form::Old, Form::New] {
        let (found, _) = read(&made, form);
        let title = found.styles.iter().find(|style| style.name == "Title").unwrap();
        assert_eq!(found.styles[title.based_on.unwrap().0 as usize].name, "Body");
        // It does not say that it keeps its lines together, but that it does not.
        assert_eq!(title.paras.keep_together, Some(false));
        assert_eq!(title.next, None);
        assert_eq!(title.chars.bold, Some(true));
    }
    // A style that is not there.
    let (_, lost) = same(&Made::new(vec![Para { style: Some(id(10)), ..para("a") }]));
    assert_eq!(lost, [(What::Style, How::Dropped, 1)]);
}

/// The first paragraph with such a stand.
fn stood(stand: Stand) -> (ParaProps, Vec<(What, How, u32)>) {
    let (found, lost) = same(&Made::new(vec![stands("Text", stand)]));
    (main(&found)[0].props.clone(), lost)
}

fn stood_whole(stand: Stand) -> ParaProps {
    let (props, lost) = stood(stand);
    assert_eq!(lost, []);
    props
}

#[test]
fn how_paragraphs_stand() {
    let none = ParaProps::default;
    for (kind, alignment) in
        [(1, Alignment::Right), (2, Alignment::Center), (3, Alignment::Justify), (4, Alignment::Justify)]
    {
        assert_eq!(
            stood_whole(Stand { alignment: Some(kind), ..Stand::default() }).alignment,
            Some(alignment)
        );
    }
    for kind in [0, 6] {
        assert_eq!(stood_whole(Stand { alignment: Some(kind), ..Stand::default() }), none());
    }
    // Of all lines, of the first, of the others, and from the right.
    let indents = |on: u16, mask: u16| {
        let indents = [36, 18, 9, 27].map(|points| points * POINT);
        stood_whole(Stand { indents: Some((on, mask, indents)), ..Stand::default() })
    };
    let (left, right) = (points(45), points(27));
    assert_eq!(indents(0xf, 0xf), ParaProps { left, right, first_line: points(9), ..none() });
    assert_eq!(indents(0x40f, 0x40f), ParaProps { left, right, first_line: points(9), ..none() });
    // The first line's own does not count.
    assert_eq!(indents(0xf, 0x40f), ParaProps { left, right, first_line: points(-9), ..none() });

    let breaks = Stand { breaks: Some((0x45, 0x45, "")), ..Stand::default() };
    let expected = ParaProps {
        keep_together: Some(true),
        keep_with_next: Some(true),
        page_break_before: Some(true),
        ..none()
    };
    assert_eq!(stood_whole(breaks), expected);
    // Only a heading has a level.
    let level =
        |on: u16| stood_whole(Stand { levels: Some((on, 7, [3, 1])), ..Stand::default() }).outline_level;
    assert_eq!([level(7), level(3)], [Some(3), None]);
}

#[test]
fn room_between_lines_and_paragraphs() {
    let none = ParaProps::default;
    let room = |rooms: [made::Room; 3]| stood(Stand { spacing: Some(rooms), ..Stand::default() });
    let lines = |lines: i32| Some((7, 0, 0, lines));
    // The usual fonts have lines that are 1.17 times as high as their size.
    let line = Length::points(12).scaled(117, 100);
    let (found, lost) = room([lines(POINT * 3 / 2), lines(POINT), Some((7, 2, 6 * POINT, 0))]);
    let expected = ParaProps {
        line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))),
        above: Some(line),
        below: points(6),
        ..none()
    };
    assert_eq!((found, lost), (expected, vec![]));
    let (found, lost) = room([Some((7, 2, 20 * POINT, 0)), None, None]);
    assert_eq!((found.line_spacing, lost), (Some(LineSpacing::Exactly(Length::points(20))), vec![]));
    // So much more than a line, of which only the program knows how high it is.
    let (found, lost) = room([Some((7, 1, 2 * POINT, 0)), None, None]);
    assert_eq!(lost, [(What::ParagraphFormat, How::Approximated, 1)]);
    let Some(LineSpacing::Multiple(spacing)) = found.line_spacing else { panic!("{found:?}") };
    assert_eq!(spacing, Lines::new(1142, 1000));
    // A kind that does not hold counts only as long as no style says another one.
    let (found, _) = room([Some((0, 3, 0, POINT * 2)), None, Some((6, 0, 6 * POINT, POINT))]);
    assert_eq!(found.line_spacing, Some(LineSpacing::Multiple(Lines::new(2, 1))));
    assert_eq!(found.below, Some(line));
}

#[test]
fn lines_around_paragraphs_and_what_is_behind_them() {
    let lines =
        Edges([Some((1, POINT, BLACK)), None, Some((0x15, 3 * POINT, RED)), Some((1, POINT / 2, RED))]);
    let found = stood_whole(Stand { borders: Some(lines), ..Stand::default() }).borders.unwrap();
    let line = |kind: BorderKind, width: Length, of: [u8; 3]| Some(Border { kind, width, color: color(of) });
    let sides = Sides {
        left: line(BorderKind::Single, Length::points(1), BLACK),
        right: None,
        top: line(BorderKind::Double, Length::points(3), RED),
        bottom: line(BorderKind::Single, Length::twips(10), RED),
    };
    let room = Sides {
        left: Length::points(1),
        right: Length::ZERO,
        top: Length::points(3),
        bottom: Length::points(4),
    };
    assert_eq!(found, Borders { sides, between: None, room });

    let behind = |kind: u16, is_none: u16| {
        let (props, lost) =
            stood(Stand { background: Some((kind, [(RED, is_none), ([1, 2, 3], 0)])), ..Stand::default() });
        (props.background, lost)
    };
    assert_eq!(behind(1, 0), (Some(color(RED)), vec![]));
    assert_eq!(behind(0, 0), (None, vec![]));
    assert_eq!(behind(1, 1), (None, vec![]));
    // A pattern.
    assert_eq!(behind(5, 0), (Some(color([1, 2, 3])), vec![(What::ParagraphFormat, How::Approximated, 1)]));
    // The same in a style.
    let mut made = Made::new(vec![Para { style: Some(id(10)), ..para("a") }]);
    let stand =
        Stand { background: Some((1, [(RED, 0), (RED, 0)])), borders: Some(lines), ..Stand::default() };
    made.styles = vec![style(10, "Behind", None, (0, 0), stand)];
    let found = whole(&made);
    assert_eq!(found.styles[0].paras.background, Some(color(RED)));
    assert_eq!(found.styles[0].paras.borders.as_ref().unwrap().sides, sides);
}

#[test]
fn tab_stops() {
    let mut made = Made::new(vec![stands("a", Stand { tabs: Some(id(30)), ..Stand::default() })]);
    // From the left, from the right edge and from the middle of a text of 468 points.
    let tabs = [(100, 4, 1, 1), (68, 3, 2, 2), (10, 2, 3, 3), (36, 1, 0, 1), (36, 3, 0, 1)];
    made.tabs =
        vec![(id(30), tabs.map(|(at, kind, leader, from)| Tab(at * POINT, kind, leader, from)).to_vec())];
    let stop =
        |at: i64, kind: TabKind, leader: TabLeader| TabStop { position: Length::points(at), kind, leader };
    let expected = [
        stop(36, TabKind::Left, TabLeader::None),
        stop(100, TabKind::Decimal, TabLeader::Hyphens),
        stop(244, TabKind::Center, TabLeader::Line),
        stop(400, TabKind::Right, TabLeader::Dots),
    ];
    assert_eq!(main(&whole(&made))[0].props.tabs.as_deref(), Some(&expected[..]));
}

/// The data of a number: what it counts with, and the level.
fn number(kind: u32, level: u32) -> Run {
    other(0x0c, &[kind.to_le_bytes(), level.to_le_bytes()].concat())
}

#[test]
fn lists() {
    let indents =
        |all: i32, first: i32, rest: i32| Some((0x40f, 0x40f, [all, first, rest, 0].map(|n| n * POINT)));
    let item = |text: &str, bullet: u16, indents: Option<(u16, u16, [i32; 4])>| {
        stands(text, Stand { bullet: Some((1, 1, Some(id(bullet)))), indents, ..Stand::default() })
    };
    let hidden = Stand { bullet: Some((0x11, 0x11, Some(id(40)))), ..Stand::default() };
    let none = Stand { bullet: Some((0, 1, None)), ..Stand::default() };
    let mut made = with_fonts(vec![
        item("one", 40, indents(18, 18, 18)),
        item("two", 40, indents(18, 18, 18)),
        item("sign", 41, indents(0, 0, 0)),
        stands("hidden", hidden),
        stands("none", none),
        item("three", 40, indents(18, 27, 18)),
        item("empty", 42, None),
        item("nothing shown", 43, None),
    ]);
    made.bullets = vec![
        (id(40), vec![number(5, 1), run(".", &[Said::Look(1, 0)]), end()]),
        (id(41), vec![run("\x4a", &[Said::Look(0, 2)]), end()]),
        (id(42), vec![end()]),
        (id(43), vec![number(0, 1), end()]),
    ];
    let found = whole(&made);
    let expected =
        ["i.→one", "ii.→two", "\u{f04a} sign", "hidden", "none", "iii.→three", "empty", "nothing shown"];
    assert_eq!(all(&found), expected);
    assert_eq!(found.lists.len(), 2);
    let own = main(&found);
    assert_eq!((own[0].props.left, own[0].props.first_line), (points(36), points(-18)));
    assert_eq!(own[0].props.tabs, None);
    // The text of the first line begins further in than the others.
    assert_eq!((own[5].props.left, own[5].props.first_line), (points(36), points(-18)));
    assert_eq!(own[5].props.tabs.as_ref().unwrap()[0].position, Length::points(45));
    let level = &found.lists[0].levels[0];
    assert_eq!((level.kind, level.after), (NumberKind::LowerRoman, LabelEnd::Tab));
    assert_eq!(level.label, [LabelPart::Number(0), LabelPart::Text(".".into())]);
    assert_eq!(found.lists[1].levels[0].after, LabelEnd::Space);
    assert_eq!(found.lists[1].levels[0].chars.font.as_deref(), Some("Wingdings"));
}

#[test]
fn an_outline() {
    let item = |text: &str, level: u16| {
        let levels = Some((7, 7, [level, level]));
        stands(text, Stand { bullet: Some((1, 1, Some(id(40)))), levels, ..Stand::default() })
    };
    let mut made =
        Made::new(vec![item("a", 1), item("b", 2), item("c", 2), item("d", 3), item("e", 1), item("f", 2)]);
    // One bit for each level at which a piece does not show, that of the first level is 2.
    let not_at = |mut run: Run, levels: u16| {
        run.said = vec![Said::NotAt(levels)];
        run
    };
    let pieces = vec![
        run("Part ", &[Said::NotAt(0x3fc)]),
        not_at(number(4, 1), 0x3f8),
        not_at(run(".", &[]), 0x3fa),
        not_at(number(1, 2), 0x3fa),
        not_at(number(3, 3), 0x3f6),
        end(),
    ];
    made.bullets = vec![(id(40), pieces)];
    let found = whole(&made);
    assert_eq!(all(&found), ["Part I a", "I.1 b", "I.2 c", "a d", "Part II e", "II.1 f"]);
    assert_eq!(found.lists[0].levels.len(), 9);
    assert_eq!(main(&found)[3].props.outline_level, Some(3));
}

#[test]
fn tables_in_the_text() {
    let edges = Edges([None, None, Some((1, POINT, BLACK)), None]);
    let mut first = cell(0, 0, &["a", "b"]);
    first.margins = Some([4, 1, 5, 2].map(|n| n * POINT));
    first.borders = Some(edges);
    first.fill = Some((1, [(RED, 0), (RED, 0)]));
    // The cell at the end is not there.
    let rows = vec![vec![first, cell(0, 1, &["c"])], vec![cell(1, 0, &["d"])]];
    let mut own = table(id(50), 3, rows);
    own.relation = Some((4, 1, 9 * POINT));
    own.size = Some([300 * POINT, 0, 0, 0]);
    own.within[0].widths = vec![(2, 60 * POINT)];
    own.within[0].rows[1].height = 30 * POINT;
    let mut made = Made::new(vec![para("before"), line(vec![named(3, id(50), &[])]), para("after")]);
    made.layouts = vec![own.clone()];
    let found = whole(&made);
    assert_eq!(all(&found), ["before", "[a¶b|c|/d||]", "after"]);
    let table = tables(&found)[0];
    let [first, second] = &table.rows[..] else { panic!("{table:?}") };
    // The two columns of which nothing is said share the rest.
    let widths: Vec<_> = first.cells.iter().map(|cell| cell.width).collect();
    assert_eq!(widths, [120, 120, 60].map(Length::points));
    assert_eq!((first.left, first.alignment), (Length::points(9), Alignment::Left));
    assert_eq!((first.height, second.height), (RowHeight::Auto, RowHeight::AtLeast(Length::points(30))));
    let padding = [4, 5, 1, 2].map(Length::points);
    let [left, right, top, bottom] = padding;
    assert_eq!(first.padding, Sides { left, right, top, bottom });
    assert_eq!(first.cells[0].fill, color(RED));
    let line = Border { kind: BorderKind::Single, width: Length::points(1), color: color(BLACK) };
    assert_eq!(first.cells[0].borders, Sides { top: Some(line), ..Sides::default() });
    assert_eq!(first.cells[1].borders, Sides::default());

    // In the middle and at the right.
    for (at, alignment) in [(9, Alignment::Center), (3, Alignment::Right), (5, Alignment::Right)] {
        made.layouts[0].relation = Some((1, at, 9 * POINT));
        let found = whole(&made);
        let row = &tables(&found)[0].rows[0];
        assert_eq!((row.alignment, row.left), (alignment, Length::ZERO));
    }
    // A cell that has its lines from another layout, and one with a pattern behind it.
    let mut base = layout(PAGE, Content::None);
    (base.id, base.borders) = (Some(id(51)), Some(edges));
    let cells = &mut made.layouts[0].within[0].rows[0].cells;
    cells[1].base = Some(id(51));
    cells[1].fill = Some((9, [(RED, 0), (BLACK, 0)]));
    made.layouts.push(base);
    let (found, lost) = same(&made);
    assert_eq!(lost, [(What::Table, How::Approximated, 1)]);
    let cell = &tables(&found)[0].rows[0].cells[1];
    assert_eq!((cell.borders.top, cell.fill), (Some(line), color(BLACK)));
}

#[test]
fn cells_that_are_one() {
    let covered = || Layout { kind: COVERED_CELL, ..cell(0, 0, &[]) };
    let joined = |row, column, span, text| Layout { kind: JOINED_CELL, span, ..cell(row, column, &[text]) };
    let rows = vec![
        vec![joined(0, 0, [2, 2], "four"), covered(), cell(0, 2, &["a"])],
        vec![covered(), covered(), cell(1, 2, &["b"])],
        vec![cell(2, 0, &["c"]), joined(2, 1, [1, 9], "to the end"), covered()],
    ];
    let mut own = table(id(50), 3, rows);
    // The first two rows are its heading.
    let heading = |row: u16| Line { repeats: Some(id(row)), ..Line::default() };
    own.within[0].rows[0].id = Some(id(60));
    own.within[0].rows[1].id = Some(id(61));
    own.within[0].rows[2].id = Some(id(62));
    own.within.push(Layout { rows: vec![heading(60), heading(61)], ..layout(HEADING_LAYOUT, Content::None) });
    let mut made = Made::new(vec![line(vec![named(3, id(50), &[])])]);
    made.layouts = vec![own];
    let found = whole(&made);
    assert_eq!(all(&found), ["[four|a/|b/c|to the end]"]);
    let table = tables(&found)[0];
    assert_eq!(table.rows.iter().map(|row| row.heading).collect::<Vec<_>>(), [true, true, false]);
    let joins = |at: usize| table.rows[at].cells.iter().map(|cell| cell.join).collect::<Vec<_>>();
    assert_eq!(joins(0), [CellJoin::First, CellJoin::None]);
    assert_eq!(joins(1), [CellJoin::WithAbove, CellJoin::None]);
    let widths = |at: usize| table.rows[at].cells.iter().map(|cell| cell.width).collect::<Vec<_>>();
    assert_eq!(widths(0), [312, 156].map(Length::points));
    assert_eq!(widths(2), [156, 312].map(Length::points));

    // A heading from the middle of a table is none.
    made.layouts[0].within[1].rows.remove(0);
    let (found, lost) = same(&made);
    assert_eq!(lost, [(What::Table, How::Approximated, 1)]);
    assert!(tables(&found)[0].rows.iter().all(|row| !row.heading));
}

#[test]
fn tables_with_other_names() {
    // A table of contents, and texts beside each other.
    let contents = Layout {
        kind: CONTENTS_FRAME,
        ..table(id(50), 2, vec![vec![cell(0, 0, &["One"]), cell(0, 1, &["1"])]])
    };
    let mut beside = Layout {
        kind: BESIDE_FRAME,
        ..table(id(51), 2, vec![vec![cell(0, 0, &["left"]), cell(0, 1, &["right"])]])
    };
    beside.within[0].kind = BESIDE_LAYOUT;
    let mut made = Made::new(vec![
        line(vec![run("Beside ", &[]), named(3, id(50), &[])]),
        line(vec![named(6, id(51), &[])]),
    ]);
    made.layouts = vec![contents, beside];
    assert_eq!(all(&whole(&made)), ["Beside ", "[One|1]", "[left|right]"]);
    // One without anything in it, and one that is not there.
    made.layouts[0].within.clear();
    made.layouts.pop();
    let (found, lost) = same(&made);
    assert_eq!(all(&found), ["Beside ", ""]);
    assert_eq!(lost, [(What::Damage, How::Dropped, 2)]);
}

/// A picture that is so wide and high.
fn bitmap(width: i32, height: i32) -> Vec<u8> {
    let mut data = b"BM\0\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0".to_vec();
    data.extend([width.to_le_bytes(), height.to_le_bytes()].concat());
    data.extend([1, 0, 24, 0]);
    data.resize(54 + 12, 0);
    data
}

fn picture(number: u16, size: [i32; 2], scale: Option<(u16, [i32; 4])>) -> Layout {
    let [width, height] = size.map(|side| side * POINT);
    Layout {
        id: Some(id(number)),
        size: Some([width, height, 0, 0]),
        flags: 2,
        relation: Some((3, 1, 0)),
        scale: scale.map(|(kind, size)| (kind, size.map(|side| side * POINT))),
        ..layout(FRAME, Content::Picture(id(number + 100), Some(bitmap(40, 20))))
    }
}

#[test]
fn pictures() {
    let placed = |frame: Layout| {
        let mut made =
            Made::new(vec![line(vec![run("a", &[]), named(6, frame.id.unwrap(), &[]), run("b", &[])])]);
        made.layouts = vec![frame];
        let found = whole(&made);
        assert_eq!(all(&found), ["a<picture 0>b"]);
        assert_eq!(found.pictures.len(), 1);
        assert_eq!(
            (found.pictures[0].kind, &found.pictures[0].data[..]),
            (PictureKind::Dib, &bitmap(40, 20)[14..])
        );
        let InlineKind::Picture(picture) = &main(&found)[0].inlines[1].kind else { panic!("{found:?}") };
        picture.clone()
    };
    let size = |picture: &PlacedPicture| (picture.width, picture.height);
    let none = Sides::default();
    // As large as it is.
    assert_eq!(size(&placed(picture(1, [100, 80], None))), (None, None));
    // As large as the frame, or as there is room for it without another shape.
    assert_eq!(size(&placed(picture(1, [100, 80], Some((2, [0; 4]))))), (points(100), points(80)));
    assert_eq!(size(&placed(picture(1, [100, 80], Some((0x12, [0; 4]))))), (points(100), points(50)));
    assert_eq!(size(&placed(picture(1, [100, 20], Some((0x12, [0; 4]))))), (points(40), points(20)));
    // As large as it says, of which the frame shows a part.
    let own = placed(picture(1, [100, 80], Some((4, [90, 60, 0, 0]))));
    assert_eq!((size(&own), own.crop), ((points(90), points(60)), none));
    let own = placed(picture(1, [100, 80], Some((8, [150, 100, -20, 0]))));
    let sides = Sides {
        left: Length::points(20),
        right: Length::points(30),
        top: Length::ZERO,
        bottom: Length::points(20),
    };
    assert_eq!((size(&own), own.crop), ((points(100), points(80)), sides));
    // A frame without a height of its own grows with what is in it.
    let own = placed(Layout { flags: 0, ..picture(1, [100, 80], Some((8, [100, 100, 0, 0]))) });
    assert_eq!((size(&own), own.crop), ((points(100), points(100)), none));
}

#[test]
fn kinds_of_pictures() {
    let mut placeable = b"\xd7\xcd\xc6\x9a\0\0\0\0\0\0\x40\0\x20\0\x48\0\0\0\0\0\0\0".to_vec();
    let metafile = b"\x01\0\x09\0\0\x03 and so on";
    placeable.extend(metafile);
    let all: [(&[u8], PictureKind); 7] = [
        (b"GIF89a", PictureKind::Gif),
        (b"II\x2a\0", PictureKind::Tiff),
        (b"\xff\xd8\xff\xe0", PictureKind::Jpeg),
        (b"\xffWPC", PictureKind::Wpg),
        (b"\x89PNG", PictureKind::Png),
        (metafile, PictureKind::Wmf),
        (&placeable, PictureKind::Wmf),
    ];
    // The same picture in two frames is there once.
    let mut made = Made::new(vec![line((1..=8).map(|n| named(6, id(n.min(7)), &[])).collect())]);
    for (n, (data, _)) in (1..).zip(&all) {
        let content = Content::Picture(id(n + 100), Some(data.to_vec()));
        made.layouts.push(Layout { content, ..picture(n, [10, 10], None) });
    }
    let found = whole(&made);
    assert_eq!(texts(&found.sections[0].blocks)[0].matches("<picture").count(), 8);
    let kinds: Vec<_> = found.pictures.iter().map(|own| (&own.data[..], own.kind)).collect();
    assert_eq!(kinds[..6], all[..6]);
    assert_eq!(kinds[6], (&metafile[..], PictureKind::Wmf));
    // One of the program's own, one that is not there, and an object of another program.
    made.layouts[0].content = Content::Picture(id(101), Some(b"a drawing".to_vec()));
    made.layouts[1].content = Content::Picture(id(102), None);
    made.layouts[2].content = Content::Ole;
    let (found, lost) = same(&made);
    assert_eq!(found.pictures.len(), 4);
    let looked: Vec<_> = [101, 102].map(|n| (id(n), bitmap(8, 8))).to_vec();
    let shown = whole_but(
        &Made { looked, ..made.clone() },
        &[(What::Picture, How::Approximated, 2), (What::Object, How::Dropped, 1)],
    );
    assert_eq!((shown.pictures.len(), &shown.pictures[0].data[..]), (6, &bitmap(8, 8)[14..]));
    assert_eq!(lost, [(What::Picture, How::Dropped, 2), (What::Object, How::Dropped, 1)]);
}

#[test]
fn frames() {
    let frame = |number: u16, relation: u8, text: &[&str]| Layout {
        id: Some(id(number)),
        relation: Some((relation, 1, 0)),
        ..layout(FRAME, paras(text))
    };
    let mut made = Made::new(vec![line(vec![run("Text", &[]), named(6, id(1), &[])])]);
    // Text of a frame comes after the paragraph that names it.
    made.layouts = vec![frame(1, 4, &["in a frame", "of two"])];
    assert_eq!(all(&whole(&made)), ["Text", "in a frame", "of two"]);
    made.layouts = vec![frame(1, 1, &["beside it"])];
    let (found, lost) = same(&made);
    assert_eq!(
        (all(&found), lost),
        (vec!["Text".into(), "beside it".into()], vec![(What::Object, How::Approximated, 1)])
    );
    // One with only lines, and one with nothing.
    made.layouts = vec![Layout { borders: Some(Edges([Some((1, POINT, RED)); 4])), ..frame(1, 1, &[""]) }];
    assert_eq!(same(&made).1, [(What::Object, How::Dropped, 1)]);
    made.layouts = vec![frame(1, 1, &[""])];
    assert_eq!(all(&whole(&made)), ["Text"]);
    // A group, from the top down.
    let at = |top: i32, frame: Layout| Layout {
        size: Some([100 * POINT, 20 * POINT, 0, top * POINT]),
        id: None,
        ..frame
    };
    let within = vec![at(50, frame(0, 1, &["low"])), at(10, frame(0, 1, &["high"]))];
    made.layouts =
        vec![Layout { id: Some(id(1)), relation: Some((1, 1, 0)), within, ..layout(GROUP, Content::None) }];
    let (found, lost) = same(&made);
    assert_eq!(
        (all(&found), lost),
        (vec!["Text".into(), "high".into(), "low".into()], vec![(What::Object, How::Approximated, 1)])
    );
}

#[test]
fn a_text_does_not_stand_in_itself() {
    // Two frames, each with the other one in its text.
    let own = |number: u16, other: u16| Layout {
        id: Some(id(number)),
        relation: Some((4, 1, 0)),
        ..layout(FRAME, Content::Text(vec![line(vec![run("in", &[]), named(6, id(other), &[])])]))
    };
    let mut made = Made::new(vec![line(vec![named(6, id(1), &[])])]);
    made.layouts = vec![own(1, 2), own(2, 1)];
    let (found, lost) = same(&made);
    assert_eq!(all(&found), ["in", "in"]);
    assert_eq!(lost, [(What::Damage, How::Dropped, 1)]);
}

/// A header or a footer with this text.
fn band(kind: (&'static [u8; 4], u16), text: Vec<Para>) -> Layout {
    let margins = Some([72, 36, 72, 30].map(|n| n * POINT));
    Layout { margins, ..layout(kind, Content::Text(text)) }
}

/// The number of the page: what it counts with, what stands around it, how many pages come before the first one, and its number.
fn page_number(kind: u8, before: &str, pages: u8, first: u16) -> Run {
    let mut data = vec![kind, 0];
    let len = before.len() as u8;
    data.extend(if len > 0 { vec![len + 2, 0, len, 0] } else { vec![0, 0] });
    data.extend(before.as_bytes());
    data.extend([0, 0, pages, 0]);
    data.extend(first.to_le_bytes());
    data.extend([0; 6]);
    other(0x14, &data)
}

fn bands(bands: &Bands) -> [Option<Vec<String>>; 3] {
    [&bands.other, &bands.first, &bands.even].map(|band| band.as_ref().map(|blocks| texts(blocks)))
}

fn said(texts: &[&str]) -> Option<Vec<String>> {
    Some(texts.iter().map(|text| text.to_string()).collect())
}

#[test]
fn pages_and_their_columns() {
    let mut made = Made::new(vec![para("Text")]);
    let own = made.page();
    own.size = Some([500, 700, 0, 0].map(|n| n * POINT));
    own.margins = Some([50, 60, 70, 80].map(|n| n * POINT));
    own.columns = Some(vec![[180 * POINT, 20 * POINT], [180 * POINT, 0]]);
    let found = whole(&made);
    let page = &found.sections[0].page;
    assert_eq!((page.width, page.height), (Length::points(500), Length::points(700)));
    let [left, top, right, bottom] = [50, 60, 70, 80].map(Length::points);
    assert_eq!(page.margins, Sides { left, top, right, bottom });
    let even = Columns { count: 2, gap: Length::points(20), line: false, uneven: Vec::new() };
    assert_eq!(found.sections[0].columns, even);
    made.page().columns = Some(vec![[100 * POINT, 20 * POINT], [260 * POINT, 0]]);
    let uneven = &whole(&made).sections[0].columns.uneven;
    assert_eq!(uneven.iter().map(|own| own.width).collect::<Vec<_>>(), [100, 260].map(Length::points));
    // Columns that cannot be, and a page that cannot.
    made.page().columns = Some(vec![[0, 20 * POINT], [260 * POINT, 0]]);
    let (found, lost) = same(&made);
    assert_eq!((found.sections[0].columns.count, lost), (2, vec![(What::Section, How::Replaced, 1)]));
    made.page().columns = None;
    made.page().margins = Some([300 * POINT; 4]);
    let (found, lost) = same(&made);
    assert_eq!((&found.sections[0].page, lost), (&Page::default(), vec![(What::Section, How::Replaced, 1)]));
}

#[test]
fn the_paper_of_the_printer() {
    let paper = |flags: u32, printer: Option<[u16; 5]>| {
        let mut made = Made::new(vec![para("Text")]);
        made.page().size = Some([500, 700, 0, 0].map(|n| n * POINT));
        made.page().flags = flags;
        made.documents[0].printer = printer;
        let page = whole(&made).sections[0].page;
        (page.width, page.height)
    };
    let points = |width, height| (Length::points(width), Length::points(height));
    // The kind of paper, which parts are said, whether it lies on its side, and its height and width in tenths of a millimetre.
    let a4 = Some([9, 3, 1, 0, 0]);
    assert_eq!(paper(0, a4), points(595, 842));
    assert_eq!(paper(0, Some([9, 3, 2, 0, 0])), points(842, 595));
    assert_eq!(paper(0, Some([256, 0xc, 1, 2540, 1270])), points(360, 720));
    // One that somebody gave the page, and a paper that nobody knows.
    assert_eq!(paper(2, a4), points(500, 700));
    assert_eq!(paper(0, Some([99, 3, 1, 0, 0])), points(500, 700));
}

#[test]
fn headers_and_footers() {
    let number = page_number(1, "Page ", 0, 1);
    let footer = Para { runs: vec![other(4, &[]), number, end()], ..Para::default() };
    let mut made = Made::new(vec![para("Text")]);
    made.page().within = vec![band(HEADER, vec![para("Head")]), band(FOOTER, vec![footer.clone()])];
    let found = whole(&made);
    let own = &found.sections[0];
    assert_eq!(bands(&own.headers), [said(&["Head"]), None, None]);
    assert_eq!(bands(&own.footers), [said(&["→Page <PageNumber>"]), None, None]);
    assert_eq!((own.page.header, own.page.footer), (Length::points(36), Length::points(30)));
    assert_eq!((own.first_page, own.page_numbers), (None, NumberKind::Decimal));
    // Its edges are not those of the text.
    let head = &mut made.page().within[0];
    head.margins = Some([50, 36, 90, 0].map(|n| n * POINT));
    let found = whole(&made);
    let head = &paragraph(&found.sections[0].headers.other.as_ref().unwrap()[0]).props;
    assert_eq!((head.left, head.right), (points(-22), points(18)));
    // One that begins on the second page.
    made.page().within[0].from = 2;
    let found = whole(&made);
    assert!(found.sections[0].first_page_differs);
    assert_eq!(bands(&found.sections[0].headers), [said(&["Head"]), None, None]);
    assert_eq!(bands(&found.sections[0].footers).map(|own| own.is_some()), [true, true, false]);
    // Numbers that begin on the second page, and there with 1: the first one would have 0.
    let mut later = footer.clone();
    later.runs[1] = page_number(4, "", 1, 1);
    made.page().within = vec![band(FOOTER, vec![later])];
    let found = whole(&made);
    let own = &found.sections[0];
    assert_eq!(bands(&own.footers), [said(&["→<PageNumber>"]), said(&["→"]), None]);
    assert_eq!(
        (own.first_page_differs, own.first_page, own.page_numbers),
        (true, Some(0), NumberKind::UpperRoman)
    );
}

#[test]
fn left_and_right_pages() {
    let sides = |number: u16, pages: u16, margins: [i32; 4], within: Vec<Layout>| Layout {
        id: Some(id(number)),
        pages,
        margins: Some(margins.map(|n| n * POINT)),
        within,
        ..layout(PAGE, Content::None)
    };
    let mut made = Made::new(vec![para("Text")]);
    made.page().within = vec![
        sides(2, 2, [50, 72, 100, 72], vec![band(HEADER, vec![para("left")])]),
        sides(1, 1, [100, 72, 50, 72], vec![band(HEADER, vec![para("right")])]),
    ];
    // They are based on the page that they are in, in all but the first files.
    let (id_of_page, size) = (Some(id(3)), made.page().size);
    made.page().id = id_of_page;
    for own in &mut made.page().within {
        (own.base, own.size, own.flags) = (id_of_page, size, 2);
    }
    let found = whole(&made);
    assert!(found.mirrored_margins && found.even_pages_differ);
    assert_eq!(found.sections[0].page.margins.left, Length::points(100));
    assert_eq!(bands(&found.sections[0].headers), [said(&["right"]), None, said(&["left"])]);
    // Without a header of their own they are as the right ones, and margins that are not the other way round are lost.
    made.page().within[0].within.clear();
    made.page().within[0].margins = Some([20 * POINT; 4]);
    let found = whole(&made);
    assert!(!found.mirrored_margins && !found.even_pages_differ);
    assert_eq!(bands(&found.sections[0].headers), [said(&["right"]), None, None]);
}

#[test]
fn frames_on_pages() {
    let frame = |top: i32, pages: u16, from: u16, text: &str| Layout {
        size: Some([100, 20, 72, top].map(|n| n * POINT)),
        relation: Some((1, 1, 0)),
        pages,
        from,
        ..layout(FRAME, paras(&[text]))
    };
    let mut made = Made::new(vec![para("Text")]);
    made.page().within = vec![
        frame(740, 1, 1, "at the foot"),
        frame(20, 1, 1, "at the head"),
        frame(300, 8, 2, "on page 2"),
        frame(200, 8, 1, "on page 1"),
        layout(FRAME, Content::None),
    ];
    let (found, lost) = same(&made);
    assert_eq!(all(&found), ["on page 1", "Text", "on page 2"]);
    assert_eq!(bands(&found.sections[0].headers), [said(&["at the head"]), None, None]);
    assert_eq!(bands(&found.sections[0].footers), [said(&["at the foot"]), None, None]);
    assert_eq!(lost, [(What::Object, How::Approximated, 4)]);
}

#[test]
fn new_pages_and_columns() {
    let mut wide = page(vec![]);
    (wide.id, wide.content) = (Some(id(1)), Content::None);
    wide.size = Some([792, 612, 0, 0].map(|n| n * POINT));
    wide.within = vec![band(HEADER, vec![para("Wide")])];
    let none = [0xff, 0xff];
    let mut made = Made::new(vec![
        para("one"),
        line(vec![run("two", &[]), other(8, &[])]),
        line(vec![run("three", &[])]),
        line(vec![run("fo", &[]), other(9, &[]), run("ur", &[]), named(5, id(1), &[])]),
        para("five"),
    ]);
    // A column that ends before "three", and a page of another kind after "four".
    made.layouts = vec![wide];
    let found = whole(&made);
    let own: Vec<_> = found.sections.iter().map(|own| texts(&own.blocks)).collect();
    assert_eq!(own, [vec!["one", "two", "<Column>three", "fo↵ur"], vec!["five"]]);
    assert_eq!(found.sections[1].page.width, Length::points(792));
    assert_eq!(found.sections[1].start, SectionStart::Page);
    assert_eq!(bands(&found.sections[1].headers), [said(&["Wide"]), None, None]);
    // Without a layout it is only a new page; what names none stands there in its own way in each kind of file.
    for form in FORMS {
        let data: &[u8] = if form == Form::New { &[0; 7] } else { &none };
        let text = vec![
            line(vec![run("a", &[]), other(5, data), run("b", &[])]),
            line(vec![other(5, data), run("c", &[])]),
        ];
        let (found, losses) = read(&Made::new(text), form);
        assert_eq!(all(&found), ["a<Page>b", "<Page>c"]);
        assert!(losses.is_empty());
    }
    // Pages do not change in a paragraph, and not in a frame.
    let mut frame = layout(FRAME, Content::Text(vec![line(vec![named(5, id(1), &[]), run("d", &[])])]));
    (frame.id, frame.relation) = (Some(id(2)), Some((4, 1, 0)));
    made.page().content = Content::Text(vec![
        para("a"),
        line(vec![run("b", &[]), named(5, id(1), &[]), run("c", &[]), named(6, id(2), &[])]),
    ]);
    made.layouts.push(frame);
    let (found, lost) = same(&made);
    let own: Vec<_> = found.sections.iter().map(|own| texts(&own.blocks)).collect();
    assert_eq!(own, [vec!["a"], vec!["bc", "d"]]);
    assert_eq!(lost, [(What::Section, How::Dropped, 1), (What::Section, How::Approximated, 1)]);
}

#[test]
fn stretches_with_names() {
    let mut own = page(vec![]);
    (own.id, own.content) = (Some(id(1)), Content::None);
    own.columns = Some(vec![[224 * POINT, 20 * POINT], [224 * POINT, 0]]);
    let start = |n: u16| named(0x11, id(n), &[]);
    let mut made = Made::new(vec![
        para("one"),
        line(vec![start(10), run("two", &[])]),
        line(vec![start(11), run("three", &[])]),
        line(vec![start(12), run("four", &[])]),
    ]);
    made.layouts = vec![own];
    // On the same page with its columns, on a new page, and one that only has a name.
    made.sections = vec![(id(10), true, Some(id(1))), (id(11), false, Some(id(1))), (id(12), true, None)];
    let found = whole(&made);
    let own: Vec<_> =
        found.sections.iter().map(|own| (own.start, own.columns.count, texts(&own.blocks))).collect();
    let text = |texts: &[&str]| texts.iter().map(|text| text.to_string()).collect::<Vec<_>>();
    let expected = [
        (SectionStart::Page, 1, text(&["one"])),
        (SectionStart::Continuous, 2, text(&["two"])),
        (SectionStart::Page, 2, text(&["three", "four"])),
    ];
    assert_eq!(own, expected);
}

#[test]
fn fields_and_bookmarks() {
    let field = |n: u16, runs: &[Run]| {
        let mut all = vec![named(0x19, id(n), &[1])];
        all.extend_from_slice(runs);
        all.push(named(0x19, id(n), &[2]));
        all
    };
    let mut runs = vec![named(0x17, id(20), &[1]), run("marked", &[]), named(0x17, id(20), &[2])];
    runs.extend(field(10, &[run("12 May", &[])]));
    runs.extend(field(11, &[run("9:30", &[])]));
    runs.extend(field(12, &[run("7", &[])]));
    runs.extend([other(0x16, &[2, 0]), other(0x16, &[9, 0])]);
    let click = [named(0x1a, id(30), &[1]), run("Click here", &[]), named(0x1a, id(30), &[2])];
    let mut made = Made::new(vec![line(runs), line(click.to_vec())]);
    made.marks = vec![(id(20), "Here")];
    made.fields =
        vec![(id(10), "Now() %FLMonth D, YYYY"), (id(11), "Now() %FLSystemTime"), (id(12), "NumPages")];
    let found = whole(&made);
    let expected = "<HeremarkedHere><Date12 May><Time9:30><PageCount7><FILENAME><PageCount>";
    assert_eq!(all(&found), [expected, "Click here"]);

    // A formula that nobody knows leaves what it showed, an entry of an index shows nothing, and so does a date without any text.
    let mut runs = field(13, &[run("42", &[])]);
    runs.extend(field(14, &[]));
    runs.extend(field(10, &[]));
    runs.push(other(0x16, &[7, 0]));
    // One without an end.
    runs.extend([named(0x19, id(10), &[1]), run("open", &[])]);
    made.page().content = Content::Text(vec![line(runs)]);
    made.fields.extend([(id(13), "Sum(a)"), (id(14), "Index \"word\" #")]);
    let (found, lost) = same(&made);
    assert_eq!(all(&found), ["42open"]);
    assert_eq!(lost, [(What::Field, How::Dropped, 3), (What::Field, How::Replaced, 2)]);
}

#[test]
fn documents_in_a_document() {
    let named = |text: &str| document(page(vec![para(text)]));
    let mut made = Made::new(vec![para("first")]);
    made.documents[0].inner = vec![Doc { inner: vec![named("second a")], ..named("second") }, named("third")];
    made.documents[0].divisions.push(Division {
        flags: 1,
        page: Some(page(vec![para("first b")])),
        file: "",
    });
    assert_eq!(all(&whole(&made)), ["first", "first b", "second", "second a", "third"]);
    // The one that holds them has no page of its own; one is a script and one is another file.
    made.documents[0].divisions = vec![
        Division { flags: 1, ..Division::default() },
        Division { flags: 0, page: Some(page(vec![para("a script")])), ..Division::default() },
        Division { flags: 1, page: Some(page(vec![para("not here")])), file: "OTHER.LWP" },
    ];
    let (found, lost) = same(&made);
    assert_eq!(all(&found), ["second", "second a", "third"]);
    assert_eq!(lost, [(What::Object, How::Dropped, 1), (What::Own, How::Dropped, 1)]);

    // Each document has fonts of its own, and styles that are the same are one.
    let look = |text: &str, size: i32| {
        let mut own = document(page(vec![line(vec![run(text, &[Said::Look(0, 1)])])]));
        own.fonts = fonts();
        own.fonts.faces[0].size = size * POINT;
        own
    };
    let made = Made { documents: vec![look("a", 10), look("b", 20)], ..Made::default() };
    let found = whole(&made);
    let sizes: Vec<_> = main(&found).iter().map(|own| own.inlines[0].props.size).collect();
    assert_eq!(sizes, [points(10), points(20)]);
}

#[test]
fn what_a_document_says_of_itself() {
    let mut made = Made::new(vec![para("Text")]);
    made.about = Some(["A remark", "words, more", "Somebody "]);
    let info = whole(&made).info;
    let own = [info.comment, info.keywords, info.author];
    assert_eq!(own, ["A remark", "words, more", "Somebody"].map(|own| Some(own.to_owned())));
}

#[test]
fn files_without_their_end() {
    let limits = Limits::default();
    let made = Made::new(vec![para("The first paragraph"), para("The second one"), para("The third one")]);
    for form in FORMS {
        for is_packed in [false, true] {
            let made = Made { is_packed, ..made.clone() };
            let data = made.bytes(form);
            // Without the table of contents all is still there.
            let (found, losses) = open(&data[..data.len() - 30], &limits).unwrap();
            assert_eq!(all(&found).len(), 3);
            assert_eq!(lost(&losses), [(What::Damage, How::Dropped, 1)]);
        }
        // Without what says which text comes where those that are found are shown.
        let mut file = made.file(form);
        let page = file.objects.iter().position(|((letters, _), ..)| *letters == b"Page").unwrap();
        file.objects.truncate(page);
        let stream = file.stream(false);
        let data = [&b"WordPro\0\0\0\0\0\0\0\0\0"[..], &stream[..stream.len() - 1]].concat();
        let (found, losses) = open(&data, &limits).unwrap();
        assert_eq!(all(&found), ["The first paragraph", "The second one", "The third one"]);
        assert_eq!(lost(&losses), [(What::Damage, How::Dropped, 1)]);
        // Without any text there is nothing to show.
        assert_eq!(open(&data[..200], &limits).unwrap_err(), Error::NotThisFormat);
    }
}

#[test]
fn objects_that_are_there_twice() {
    for form in [Form::Early, Form::Old] {
        let mut file = Made::new(vec![para("old")]).file(form);
        let newer = Made::new(vec![para("new")]).file(form);
        let is_text = |((letters, _), ..): &&((&[u8; 4], u16), Id, Vec<u8>)| *letters == b"Para";
        file.objects.extend(newer.objects.iter().filter(is_text).cloned());
        let (found, _) = open(&file.bytes(false), &Limits::default()).unwrap();
        assert_eq!(all(&found), ["new"]);
    }
}

#[test]
fn damaged_texts() {
    // A paragraph that comes again, and one that is cut.
    for form in FORMS {
        let mut file = Made::new(vec![para("one"), para("two")]).file(form);
        let texts: Vec<usize> =
            (0..file.objects.len()).filter(|&at| file.objects[at].0.0 == b"Para").collect();
        let (first, second) = (file.objects[texts[0]].clone(), &mut file.objects[texts[1]]);
        second.2 = first.2;
        let (found, losses) = open(&file.bytes(false), &Limits::default()).unwrap();
        assert_eq!(all(&found), ["one", "one"]);
        assert_eq!(lost(&losses), [(What::Damage, How::Dropped, 1)]);
        let last = file.objects[texts[0]].2.len() - 2;
        file.objects[texts[0]].2.truncate(last);
        let (_, losses) = open(&file.bytes(false), &Limits::default()).unwrap();
        assert_eq!(lost(&losses), [(What::Damage, How::Dropped, 2)]);
    }
}
