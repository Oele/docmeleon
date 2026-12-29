//! Files made by hand, and what is read from them.

mod made;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_packing::ole::Writer;
use docmeleon_starwriter::{File, is_starwriter, open};
use docmeleon_text::*;
use made::{
    Made, above, all, at, attribute, band, behind, beside, borders, font, format, item, le16, le32, level,
    nodes, page, paragraph, plain, range, record, rule, set, size, split, style, words,
};

fn read(made: &Made) -> (Document, Losses) {
    open(&made.bytes(), &Limits::default()).unwrap()
}

/// What is read without any loss.
fn whole(made: &Made) -> Document {
    let (document, losses) = read(made);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// What is lost, how, and how often.
fn lost(losses: &Losses) -> Vec<(What, How, u32)> {
    let mut all: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    all.sort_by_key(|loss| format!("{loss:?}"));
    all
}

fn of_block(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn main(document: &Document) -> Vec<&Paragraph> {
    document.sections.iter().flat_map(|section| &section.blocks).map(of_block).collect()
}

/// The text of a block, with signs for what is no text.
fn text(block: &Block) -> String {
    let inline = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::LineBreak => "↵".into(),
        InlineKind::Break(kind) => format!("<{kind:?}>"),
        InlineKind::Note(note) => format!("<note {}>", note.0),
        InlineKind::Picture(picture) => format!("<picture {}>", picture.picture.0),
        InlineKind::Field(Field { kind: FieldKind::Word(field), result }) => {
            format!("<{field}={}>", result.iter().map(shown).collect::<String>())
        }
        InlineKind::Field(field) => format!("<{:?}>", field.kind),
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("<{name}"),
        InlineKind::Bookmark(Bookmark::End(name)) => format!("{name}>"),
        other => panic!("{other:?}"),
    };
    match block {
        Block::Paragraph(paragraph) => {
            let label =
                paragraph.label.iter().flat_map(|label| &label.inlines).map(shown).collect::<String>();
            label + &paragraph.inlines.iter().map(inline).collect::<String>()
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

/// The piece that has this text.
fn piece<'d>(document: &'d Document, piece: &str) -> &'d Inline {
    let mut inlines = main(document).into_iter().flat_map(|paragraph| &paragraph.inlines);
    let is_it = |inline: &&Inline| matches!(&inline.kind, InlineKind::Text(text) if text == piece);
    inlines.find(is_it).unwrap_or_else(|| panic!("no {piece:?}"))
}

fn twips(n: i32) -> Option<Length> {
    Some(Length::twips(n.into()))
}

/// The versions of which files are made.
const VERSIONS: [u8; 3] = [3, 4, 5];

#[test]
fn a_file_is_known_by_its_streams() {
    let limits = Limits::default();
    for version in VERSIONS {
        let data = Made::new(version, vec![plain("A text")]).bytes();
        assert!(is_starwriter(&data));
        assert_eq!(File::parse(&data).unwrap().to_bytes(), data);
        assert_eq!(File::parse(&data).unwrap().into_owned().to_bytes(), data);
        let little = Limits { memory: 1000, ..limits };
        assert!(matches!(open(&data, &little), Err(Error::Limit(_))));
        let locked = Made { flags: 8, ..Made::new(version, vec![plain("A text")]) };
        assert_eq!(open(&locked.bytes(), &limits).unwrap_err(), Error::Protected);
    }
    let with = |name: &str, data: &[u8]| {
        let mut ole = Writer::new([0; 16]);
        ole.add(name, data.to_vec());
        ole.finish().unwrap()
    };
    assert_eq!(open(&with("StarCalcDocument", b"cells"), &limits).unwrap_err(), Error::NoText);
    assert!(is_starwriter(&with("StarCalcDocument", b"cells")));
    for data in [&with("WordDocument", b"\xec\xa5")[..], &with("StarWriterDocument", b"SW9"), b"SW3HDR", b""]
    {
        assert!(!is_starwriter(data));
        assert_eq!(open(data, &limits).unwrap_err(), Error::NotThisFormat);
    }
    for data in [&b"SWG2\x07\x02"[..], b".\\\\\\ WRITER 6 \\\\\\\r\n"] {
        assert!(is_starwriter(data));
        assert_eq!(open(data, &limits).unwrap_err(), Error::UnsupportedVersion);
    }
}

#[test]
fn letters_in_all_versions() {
    for version in VERSIONS {
        let stretches = [
            range(0x100e, 0, 3, &[8]),
            range(0x100a, 2, 5, &[2]),
            range(0x1002, 6, 7, &le16(&[12])),
            range(0x1007, 6, 7, &le16(&[480, 100])),
            range(0x1006, 8, 9, &font("StarBats", 0)),
            range(0x1009, 10, 12, &le16(&[0x413])),
        ];
        let text = b"abcde \xe9 \xfc Nl\tx\ny";
        let made = Made {
            defaults: vec![(0x1006, 0, font("Helvetica;Arial", 1)), (0x1007, 0, le16(&[200, 100]))],
            ..Made::new(version, vec![paragraph(0, text, &stretches)])
        };
        let document = whole(&made);
        assert_eq!(texts(&document.sections[0].blocks), ["abcde é \u{f0fc} Nl→x↵y"]);
        assert_eq!(document.default_chars.font.as_deref(), Some("Helvetica"));
        assert_eq!(document.default_chars.size, twips(200));
        let [ab, c, de] = ["ab", "c", "de"].map(|text| &piece(&document, text).props);
        assert_eq!([ab.bold, c.bold, de.bold], [Some(true), Some(true), None]);
        assert_eq!([ab.italic, c.italic, de.italic], [None, Some(true), Some(true)]);
        let e = &piece(&document, "é").props;
        assert_eq!((e.color, e.size), (Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))), twips(480)));
        assert_eq!(piece(&document, "Nl").props.language.as_deref(), Some("nl-NL"));
    }
}

#[test]
fn looks_of_letters() {
    let looks: [(u16, &[u8], CharProps); 18] = [
        (0x1000, &[1], CharProps { capitals: Some(Capitals::All), ..CharProps::default() }),
        (0x1000, &[4], CharProps { capitals: Some(Capitals::Small), ..CharProps::default() }),
        (
            0x1002,
            &[0, 0x80, 0, 0x12, 0x34, 0x34, 0xff, 0xff],
            CharProps {
                color: Some(Color::Rgb(Rgb::from_bytes([0x12, 0x34, 0xff]))),
                ..CharProps::default()
            },
        ),
        (0x1002, &[0, 0], CharProps { color: Some(Color::Auto), ..CharProps::default() }),
        (0x1003, &[1], CharProps { outline: Some(true), ..CharProps::default() }),
        (0x1004, &[1], CharProps { strike: Some(Strike::Single), ..CharProps::default() }),
        (0x1004, &[2], CharProps { strike: Some(Strike::Double), ..CharProps::default() }),
        (0x1005, &[58, 0x91, 0x35], CharProps { position: Some(Position::Super), ..CharProps::default() }),
        (0x1005, &[58, 0x6f, 0xca], CharProps { position: Some(Position::Sub), ..CharProps::default() }),
        (
            0x1005,
            &[100, 50, 0],
            CharProps { position: Some(Position::Raised(Length::twips(120))), ..CharProps::default() },
        ),
        (0x1007, &[144, 0, 100], CharProps { size: twips(144), ..CharProps::default() }),
        (0x1008, &[20, 0], CharProps { spacing: twips(20), ..CharProps::default() }),
        (0x100a, &[1], CharProps { italic: Some(true), ..CharProps::default() }),
        (0x100c, &[1], CharProps { shadow: Some(true), ..CharProps::default() }),
        (0x100d, &[1], CharProps { underline: Some(Underline::Single), ..CharProps::default() }),
        (0x100d, &[2], CharProps { underline: Some(Underline::Double), ..CharProps::default() }),
        (0x100e, &[5], CharProps { bold: Some(false), ..CharProps::default() }),
        (
            0x1014,
            &behind(0xffff, 0, 0),
            CharProps { background: Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))), ..CharProps::default() },
        ),
    ];
    for (id, data, expected) in looks {
        let made = Made::new(5, vec![paragraph(0, "one two", &[range(id, 4, 7, data)])]);
        let (document, _) = read(&made);
        assert_eq!(piece(&document, "two").props, expected, "{id:x} {data:?}");
    }
    let words_only = [range(0x100d, 0, 3, &[1]), range(0x100f, 0, 3, &[1])];
    let document = whole(&Made::new(4, vec![paragraph(0, "one two", &words_only)]));
    assert_eq!(piece(&document, "one").props.underline, Some(Underline::Words));
    let made =
        Made::new(5, vec![paragraph(0, "one two", &[range(0x1011, 4, 7, &[1]), range(0x1fff, 0, 1, &[])])]);
    let (_, losses) = read(&made);
    assert_eq!(lost(&losses), [(What::CharacterFormat, How::Dropped, 1), (What::Unknown, How::Dropped, 1)]);
}

#[test]
fn looks_of_paragraphs() {
    let tab = |place: i32, kind: u8, fill: u8| [&le32(&[place])[..], &[kind, b',', fill]].concat();
    for version in VERSIONS {
        let tabs =
            [&[4][..], &tab(-500, 0, b' '), &tab(1000, 1, b'.'), &tab(2000, 3, b' '), &tab(3000, 4, b' ')]
                .concat();
        let own = set(&[
            attribute(0x5003, 2, (None, None), &beside(800, 200, -300)),
            attribute(0x5004, 1, (None, None), &above(60, 120)),
            all(0x4001, &[2, 0]),
            all(0x4005, &tabs),
            all(0x4000, &[150, 0, 0, 0, 0, 0, 1]),
            all(0x5011, &behind(0, 0xffff, 0)),
            all(0x5012, &borders(57, &[(0, 20), (3, 1)])),
            all(0x5016, &[1]),
            all(0x4002, &[0]),
        ]);
        let made = Made::new(version, vec![paragraph(0, "Text", &[own]), plain("More")]);
        let document = whole(&made);
        let props = &main(&document)[0].props;
        assert_eq!([props.left, props.right, props.first_line], [twips(800), twips(200), twips(-300)]);
        assert_eq!([props.above, props.below], [twips(60), twips(120)]);
        assert_eq!(props.alignment, Some(Alignment::Justify));
        assert_eq!(props.line_spacing, Some(LineSpacing::Multiple(Lines::new(150, 100))));
        // Files count tab stops from where the paragraph begins.
        let stop = |place: i32, kind, leader| TabStop { position: Length::twips(place.into()), kind, leader };
        let stops = [
            stop(300, TabKind::Left, TabLeader::None),
            stop(1800, TabKind::Right, TabLeader::Dots),
            stop(2800, TabKind::Decimal, TabLeader::None),
        ];
        assert_eq!(props.tabs.as_deref(), Some(&stops[..]));
        assert_eq!(props.background, Some(Color::Rgb(Rgb::from_bytes([0, 255, 0]))));
        let around = props.borders.unwrap();
        assert_eq!(around.sides.top.map(|line| line.width), twips(20));
        assert_eq!((around.sides.left, around.room.top), (None, Length::twips(57)));
        assert_eq!((props.keep_with_next, props.keep_together), (Some(true), Some(true)));
        assert_eq!(main(&document)[1].props, ParaProps::default());
    }
}

#[test]
fn styles_are_based_on_each_other() {
    for version in VERSIONS {
        let bold = (0x100e, 0, vec![8]);
        let mut heading = style("Heading", "Standard", vec![bold.clone(), (0x5003, 2, beside(500, 0, 0))]);
        (heading.level, heading.next) = (Some(1), "Standard");
        let mut strong = style("Strong", "", vec![bold, (0x1007, 0, le16(&[300, 100]))]);
        strong.family = 1;
        let tabs = [&[1][..], &le32(&[1000]), &[0, b',', b' ']].concat();
        let made = Made {
            styles: vec![
                style("Standard", "", vec![(0x1007, 0, le16(&[200, 100])), (0x4005, 0, tabs)]),
                heading,
                strong,
                // Two that are based on each other are not the end.
                style("Other", "First", Vec::new()),
                style("First", "Other", Vec::new()),
            ],
            ..Made::new(
                version,
                vec![
                    paragraph(1, "Head", &[]),
                    paragraph(0, "a strong one", &[range(0x2004, 2, 8, &le16(&[2]))]),
                    paragraph(3, "Round", &[]),
                ],
            )
        };
        let document = whole(&made);
        let names: Vec<&str> = document.styles.iter().map(|style| &style.name[..]).collect();
        assert_eq!(names, ["Standard", "Heading", "Strong", "Other", "First"]);
        let heading = &document.styles[1];
        assert_eq!((heading.based_on, heading.next), (Some(StyleId(0)), Some(StyleId(0))));
        assert_eq!((heading.chars.bold, heading.chars.size), (Some(true), None));
        assert_eq!((heading.paras.outline_level, heading.paras.left), (Some(2), twips(500)));
        // The tab stops of the style below go with the edge of this one.
        assert_eq!(heading.paras.tabs.as_ref().map(|tabs| tabs[0].position), twips(1500));
        assert_eq!(
            (document.styles[2].kind, document.styles[2].chars.size),
            (StyleKind::Character, twips(300))
        );
        let styles: Vec<_> = main(&document).iter().map(|paragraph| paragraph.style).collect();
        assert_eq!(styles, [1, 0, 3].map(|id| Some(StyleId(id))));
        let strong = piece(&document, "strong");
        assert_eq!((strong.style, &strong.props), (Some(StyleId(2)), &CharProps::default()));
    }
}

/// What a field shows.
fn field(version: u8, data: &[u8]) -> (String, Losses) {
    let counts = if version == 5 {
        [le16(&[0; 3]), le32(&[7, 0, 80, 900])].concat()
    } else {
        [le16(&[0, 0, 0, 7, 0]), le32(&[80, 900])].concat()
    };
    let made = Made {
        before: vec![record(b'd', &counts), record(b'Y', &[&[1][..], &le16(&[9]), &words("mine")].concat())],
        ..Made::new(version, vec![paragraph(0, b"<\xff>", &[at(0x3000, 1, data)])])
    };
    let (document, losses) = read(&made);
    let shown = text(&document.sections[0].blocks[0]);
    (shown[1..shown.len() - 1].to_owned(), losses)
}

#[test]
fn fields() {
    let old = |kind: i32, format: i32, rest: &[u8]| [&le16(&[kind, format])[..], rest].concat();
    let new = |kind: i32, format: i32, rest: &[u8]| [&le16(&[kind])[..], &le32(&[format]), rest].concat();
    let both = |kind, format, rest: &[u8]| [old(kind, format, rest), new(kind, format, rest)];
    let show = |version, data: &[u8]| field(version, data).0;
    for (version, own) in [(3, 0), (5, 1)] {
        let is_new = version == 5;
        let extra = if is_new { le16(&[0]) } else { Vec::new() };
        let with = |rest: &[u8]| [&extra[..], rest].concat();
        assert_eq!(show(version, &both(4, 0, &[])[own]), "<Date>");
        assert_eq!(show(version, &both(5, 0, &[])[own]), "<Time>");
        assert_eq!(show(version, &both(6, 4, &with(&le16(&[0])))[own]), "<PageNumber>");
        assert_eq!(show(version, &both(9, 4, &le16(&[0]))[own]), "<PageCount>");
        assert_eq!(show(version, &both(9, 4, &le16(&[2]))[own]), "<NUMWORDS=80>");
        assert_eq!(show(version, &both(9, 4, &le16(&[3]))[own]), "<NUMCHARS=900>");
        assert_eq!(show(version, &both(1, 0, &with(&le16(&[9])))[own]), "mine");
        assert_eq!(show(version, &both(0x0f, 0, &le32(&[19_960_401]))[own]), "1.4.1996");
        assert_eq!(show(version, &both(0x22, 0, &with(&words("Your name")))[own]), "<Your name>");
        assert_eq!(
            show(
                version,
                &both(
                    0,
                    0,
                    &with(
                        &[
                            &vec![0; own][..],
                            &le16(&[10]),
                            &le16(&[11][..own]),
                            &words("Ada"),
                            &vec![0; 1 - own]
                        ]
                        .concat()
                    )
                )[own]
            ),
            "Ada"
        );
        let link = [words("http://example.org/"), words("There")].concat();
        assert_eq!(show(version, &both(0x21, 0, &link)[own]), "<Link(\"http://example.org/\")>");
    }
    assert_eq!(show(3, &old(0, 0, &[&words("NAME")[..], &words("Ada"), &[0]].concat())), "Ada");
    assert_eq!(show(5, &new(6, 6, &[&le16(&[1, 1])[..], &words("next")].concat())), "next");
    let count = [&le16(&[0x0b, 4, 0, 0, 0])[..], &words("Table+1"), &le32(&[3]), &words("")].concat();
    assert_eq!(show(5, &count), "<SEQ Table=3>");
    let sender = new(0x1e, 0, &[&le16(&[1, 0])[..], &words("Ada")].concat());
    assert_eq!(show(5, &sender), "Ada");
    let (shown, losses) = field(3, &old(0x1e, 0, &le16(&[0, 1])));
    assert_eq!((&shown[..], lost(&losses)), ("", vec![(What::Field, How::Dropped, 1)]));
    assert_eq!(lost(&field(3, &[4]).1), [(What::Damage, How::Dropped, 1)]);
}

#[test]
fn places_links_and_signs() {
    for version in VERSIONS {
        let records = [
            range(0x2000, 0, 4, &[words("page.html"), words("")].concat()),
            range(0x2002, 5, 6, &words("spot")),
            at(0x3003, 6, &[]),
            at(0x3004, 7, &[]),
            record(b'K', &[0, 0, 0, 9, 0]),
            record(b'K', &[1, 0, 0, 10, 0]),
        ];
        let made = Made {
            before: vec![record(b'a', &record(b'B', &[&le16(&[0])[..], &words("mark")].concat()))],
            ..Made::new(version, vec![paragraph(0, b"link x\xff\xff-ab", &records)])
        };
        let document = whole(&made);
        let expected = "<Link(\"page.html\")> <spotxspot>\u{ad}\u{a0}-<markamark>b";
        assert_eq!(texts(&document.sections[0].blocks), [expected]);
    }
}

#[test]
fn notes() {
    for version in VERSIONS {
        let note = |mark: &str, text: &str| {
            [&le16(&[1])[..], &words(mark), &nodes(version, &[plain(text)])].concat()
        };
        let records = [at(0x3002, 1, &note("", "Below")), at(0x3002, 3, &note("*", "And this"))];
        let document = whole(&Made::new(version, vec![paragraph(0, b"a\xffb\xffc", &records)]));
        assert_eq!(texts(&document.sections[0].blocks), ["a<note 0>b<note 1>c"]);
        let notes: Vec<_> =
            document.notes.iter().map(|note| (texts(&note.blocks), note.mark.as_deref())).collect();
        assert_eq!(notes, [(vec!["Below".to_owned()], None), (vec!["And this".to_owned()], Some("*"))]);
        assert_eq!(document.footnotes.kind, NumberKind::Decimal);
    }
}

#[test]
fn numbers_of_the_versions_before_five() {
    let edges = [300, -300];
    let levels = [
        level(["", "."], "", (4, 0, 1), edges),
        level(["(", ")"], "", (1, 0, 2), edges),
        level(["", "."], "StarBats", (6, 0x95, 1), edges),
    ];
    let own = split(b'R', 0, &[3], &rule(&levels)[1..]);
    for version in [3, 4] {
        let made = Made::new(
            version,
            vec![
                item(0, 0, "one", std::slice::from_ref(&own)),
                item(0, 0, "two", &[]),
                item(0, 0x20, "more of it", &[]),
                item(0, 1, "within", &[]),
                plain("between"),
                item(0, 0, "three", &[]),
                item(0, 2, "a sign", &[]),
                // A level that the file does not have.
                item(0, 3, "deep", &[]),
                item(0, 0, "again", std::slice::from_ref(&own)),
            ],
        );
        let document = whole(&made);
        let expected = [
            "1.→one",
            "2.→two",
            "more of it",
            "(2.a)→within",
            "between",
            "3.→three",
            "\u{f095}→a sign",
            "1.→deep",
            "1.→again",
        ];
        assert_eq!(labelled(&document), expected);
        assert_eq!(document.lists.len(), 1);
        assert_eq!(document.lists[0].levels[2].chars.font.as_deref(), Some("StarBats"));
    }
}

/// The paragraphs of the main text, with a sign for the tab after their number.
fn labelled(document: &Document) -> Vec<String> {
    let label = |own: &Paragraph| {
        own.label
            .iter()
            .flat_map(|own| &own.inlines)
            .map(|own| if own.kind == InlineKind::Tab { "→" } else { shown(own) })
            .collect::<String>()
    };
    let words = |own: &Paragraph| own.inlines.iter().map(shown).collect::<String>();
    main(document).into_iter().map(|own| label(own) + &words(own)).collect()
}

#[test]
fn numbers_of_version_five() {
    let edges = [300, -300];
    let of = |name: &str| set(&[attribute(0x4009, 1, (None, None), &[words(name), le16(&[0, 0])].concat())]);
    let number = |level: u8, numbers: &[i32]| split(b'3', 0, &[level], &le16(numbers));
    let mut heading = style("Heading", "Standard", Vec::new());
    heading.level = Some(1);
    let made = Made {
        numberings: vec![
            ("Numbers", vec![level(["", ")"], "", (4, 0, 1), edges)]),
            ("Signs", vec![level(["", ""], "Symbol", (6, 0xb7, 1), edges)]),
        ],
        headings: vec![level(["", ""], "", (4, 0, 1), [0, 0]), level(["", ""], "", (4, 0, 2), [0, 0])],
        styles: vec![style("Standard", "", Vec::new()), heading],
        ..Made::new(
            5,
            vec![
                paragraph(1, "Head", &[]),
                paragraph(0, "a", &[of("Numbers"), number(0, &[1])]),
                paragraph(0, "x", &[of("Signs"), number(0, &[1])]),
                paragraph(0, "b", &[of("Numbers"), number(0, &[5])]),
                paragraph(0, "without", &[of("Numbers"), number(0x20, &[5])]),
                paragraph(0, "c", &[of("Numbers"), number(1, &[5, 2])]),
                paragraph(0, "of none", &[of("Nobody"), number(0, &[1])]),
            ],
        )
    };
    let document = whole(&made);
    assert_eq!(labelled(&document), ["1.1→Head", "1)→a", "\u{f0b7}→x", "5)→b", "without", "2.→c", "of none"]);
    let starts: Vec<_> = main(&document).iter().filter_map(|own| own.label.as_ref()?.item?.start).collect();
    assert_eq!(starts, [5, 2]);
}

/// A box of a table with a width.
fn cell(version: u8, number: i32, width: i32, more: &[Vec<u8>], inside: &[Vec<u8>]) -> Vec<u8> {
    let own = format(b'f', &[&[all(0x5001, &size(0, width, 0))][..], more].concat());
    if version == 5 {
        split(b't', 0, &[], &[own, inside.concat()].concat())
    } else {
        split(b't', 0, &le16(&[number]), &[own, inside.concat()].concat())
    }
}

fn line(version: u8, number: i32, height: i32, cells: &[Vec<u8>]) -> Vec<u8> {
    let own = format(b'f', &[all(0x5001, &size(2, 0, height))]);
    let fixed = if version == 5 { le16(&[1]) } else { le16(&[number, 1]) };
    split(b'L', 0, &fixed, &[own, cells.concat()].concat())
}

fn table(lines: &[Vec<u8>]) -> Vec<u8> {
    let own = format(b'f', &[all(0x5001, &size(0, 0xffff, 0)), all(0x500f, &[0, 0, 0, 0, 0])]);
    split(b'E', 0, &le16(&[1, 2]), &[own, lines.concat()].concat())
}

#[test]
fn tables() {
    for version in VERSIONS {
        let words = |text: &str| nodes(version, &[plain(text)]);
        let looks = [
            all(0x5011, &behind(0xffff, 0xffff, 0)),
            all(0x5012, &borders(57, &[(0, 20)])),
            all(0x500e, &[0, 0, 0, 0, 2]),
        ];
        let inner = [
            line(version, 10, 0, &[cell(version, 11, 100, &[], &[words("b1")])]),
            line(
                version,
                12,
                0,
                &[cell(version, 13, 50, &[], &[words("b2")]), cell(version, 14, 50, &[], &[words("b3")])],
            ),
        ];
        let made = Made::new(
            version,
            vec![
                table(&[
                    line(
                        version,
                        1,
                        400,
                        &[
                            cell(version, 2, 3000, &looks, &[words("a")]),
                            cell(version, 3, 1000, &[], &[words("c")]),
                        ],
                    ),
                    // One box beside two lines.
                    line(
                        version,
                        4,
                        0,
                        &[cell(version, 5, 3000, &[], &[words("tall")]), cell(version, 6, 1000, &[], &inner)],
                    ),
                ]),
                plain("after"),
            ],
        );
        let document = whole(&made);
        let Block::Table(table) = &document.sections[0].blocks[0] else { panic!("no table") };
        assert_eq!(texts(&document.sections[0].blocks), ["[a|c/tall|b1/|b2|b3]", "after"]);
        let widths: Vec<Vec<_>> =
            table.rows.iter().map(|row| row.cells.iter().map(|cell| Some(cell.width)).collect()).collect();
        assert_eq!(
            widths,
            [
                vec![twips(6000), twips(2000)],
                vec![twips(6000), twips(2000)],
                vec![twips(6000), twips(1000), twips(1000)]
            ]
        );
        assert_eq!(table.rows[0].height, RowHeight::AtLeast(Length::twips(400)));
        let first = &table.rows[0].cells[0];
        assert_eq!(first.fill, Color::Rgb(Rgb::from_bytes([255, 255, 0])));
        assert_eq!((first.borders.top.is_some(), first.borders.bottom), (true, None));
        assert_eq!(first.align, VerticalAlign::Middle);
        assert_eq!([1, 2].map(|row| table.rows[row].cells[0].join), [CellJoin::First, CellJoin::WithAbove]);
    }
}

/// Formats that boxes have in common are stored once.
#[test]
fn boxes_with_the_same_format() {
    let words = |version, text: &str| nodes(version, &[plain(text)]);
    let yellow = [all(0x5001, &size(0, 500, 0)), all(0x5011, &behind(0xffff, 0xffff, 0))];
    let old = [
        split(b't', 0, &le16(&[2]), &[format(b'f', &yellow), words(3, "a")].concat()),
        split(b't', 0, &le16(&[2]), &words(3, "b")),
    ];
    let new = [
        split(b't', 0x40, &[], &[format(b'f', &yellow), words(5, "a")].concat()),
        split(b't', 0x20, &le16(&[0]), &words(5, "b")),
    ];
    for (version, cells) in [(3, old), (5, new)] {
        let document = whole(&Made::new(version, vec![table(&[line(version, 1, 0, &cells)])]));
        let Block::Table(table) = &document.sections[0].blocks[0] else { panic!("no table") };
        let yellow = Color::Rgb(Rgb::from_bytes([255, 255, 0]));
        assert!(
            table.rows[0].cells.iter().all(|cell| cell.fill == yellow && cell.width == Length::twips(4000))
        );
    }
}

#[test]
fn pages_and_what_stands_on_all_of_them() {
    for version in VERSIONS {
        let head = |text: &str, own| all(0x5008, &band(version, own, [0, 200], &[plain(text)]));
        let foot = |text: &str| all(0x5009, &band(version, (0, 0), [300, 0], &[plain(text)]));
        let gap = [
            &[0, 0, 0][..],
            &le16(&[600, 8000]),
            &[0],
            &le16(&[0, 0, 0, 0, 2]),
            &le16(&[4000, 0, 0, 300, 0, 4000, 300, 0, 0, 0]),
        ]
        .concat();
        let two = page("Standard", &[head("Every page", (1, 700)), foot("The end"), all(0x5015, &gap)]);
        let mut first = page("First", &[head("Only here", (1, 700)), foot("One"), all(0x5015, &gap)]);
        first.next = "Standard";
        let new =
            |style: i32, number: i32| set(&[all(0x5005, &[&[1][..], &le16(&[number, style])].concat())]);
        let made = Made {
            pages: vec![two, first],
            ..Made::new(
                version,
                vec![
                    paragraph(0, "a", &[new(4, 0)]),
                    plain("b"),
                    paragraph(0, "c", &[new(0, 5)]),
                    paragraph(0, "d", &[set(&[all(0x5006, &[4])])]),
                    paragraph(0, "e", &[set(&[all(0x5006, &[1])])]),
                ],
            )
        };
        let document = whole(&made);
        let [one, other] = &document.sections[..] else { panic!("{} sections", document.sections.len()) };
        assert!(one.first_page_differs && !other.first_page_differs);
        assert_eq!([one.first_page, other.first_page], [Some(1), Some(5)]);
        let shown = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(texts).unwrap_or_default();
        assert_eq!([shown(&one.headers.first), shown(&one.headers.other)], [["Only here"], ["Every page"]]);
        assert_eq!([shown(&one.footers.first), shown(&other.footers.other)], [["One"], ["The end"]]);
        // A height that is said has the room to the text in it. The other is that of a line.
        assert_eq!(one.page.margins.top, Length::twips(1700));
        assert_eq!(one.page.margins.bottom, Length::twips(1000 + 283 + 300));
        assert_eq!((one.page.width, one.page.header), (Length::twips(10_000), Length::twips(1000)));
        assert_eq!((one.columns.count, one.columns.gap), (2, Length::twips(600)));
        assert_eq!(texts(&other.blocks), ["c", "d", "<Column>e"]);
        assert_eq!(main(&document)[3].props.page_break_before, Some(true));
    }
}

/// A frame with a text, where it hangs, and its size.
fn frame(version: u8, anchor: &[u8], text: &[Vec<u8>]) -> Vec<u8> {
    let own = [all(0x5001, &size(1, 2000, 1000)), all(0x5010, anchor), all(0x5007, &nodes(version, text))];
    format(b'l', &own)
}

#[test]
fn frames_and_pictures() {
    let gif = b"GIF89a and so on";
    let stored = [vec![0; 44], gif.to_vec()].concat();
    let picture = |name: &str| split(b'G', 0x10, &[], &words(name));
    for version in VERSIONS {
        let made = Made {
            streams: vec![("EmbeddedPictures/Pic1", stored.clone())],
            before: vec![record(
                b'F',
                &[
                    &[0][..],
                    &frame(version, &[2, 2, 0], &[plain("On page two")]),
                    &frame(version, &[2, 1, 0], &[plain("On page one")]),
                ]
                .concat()[1..],
            )],
            ..Made::new(
                version,
                vec![
                    paragraph(
                        0,
                        b"in \xff the line",
                        &[at(0x3001, 3, &frame(version, &[1], &[picture("Pic1")]))],
                    ),
                    paragraph(0, "beside", &[frame(version, &[0], &[plain("In a frame"), picture("Pic1")])]),
                    paragraph(0, "next", &[set(&[all(0x5006, &[4])])]),
                    plain("last"),
                    split(b'G', 0x10, &[], &words("Pic2")),
                    record(b'O', &words("Obj1")),
                ],
            )
        };
        let (document, losses) = read(&made);
        let expected = [
            "On page one",
            "in <picture 0> the line",
            "In a frame",
            "<picture 0>",
            "beside",
            "next",
            "On page two",
            "last",
        ];
        assert_eq!(texts(&document.sections[0].blocks), expected);
        assert_eq!((document.pictures.len(), &document.pictures[0].data[..]), (1, &gif[..]));
        let InlineKind::Picture(placed) = &main(&document)[1].inlines[1].kind else { panic!("no picture") };
        assert_eq!([placed.width, placed.height], [twips(2000), twips(1000)]);
        let expected = [
            (What::Object, How::Approximated, 3),
            (What::Object, How::Dropped, 1),
            (What::Picture, How::Dropped, 1),
        ];
        assert_eq!(lost(&losses), expected);
    }
}

#[test]
fn parts_of_the_text() {
    for version in VERSIONS {
        let head = [words("Part"), words(""), vec![0, 0, 0]].concat();
        let part = record(b'I', &[&head[..], &nodes(version, &[plain("b"), plain("c")])].concat());
        let document = whole(&Made::new(version, vec![plain("a"), part, plain("d")]));
        assert_eq!(texts(&document.sections[0].blocks), ["a", "b", "c", "d"]);
    }
}

#[test]
fn what_a_file_says_of_itself() {
    let info = Some(["Title", "Somebody", "Subject", "A\ncomment", "key, words"]);
    let found = whole(&Made { info, ..Made::new(5, vec![plain("a")]) }).info;
    let expected = [found.title, found.author, found.subject, found.comment, found.keywords];
    assert_eq!(expected.map(Option::unwrap), ["Title", "Somebody", "Subject", "A comment", "key, words"]);
}

/// A file that ends too early is read up to there.
#[test]
fn a_file_without_its_end() {
    let made = Made::new(3, vec![plain("a"), plain("b")]);
    let main = made.main();
    let mut ole = Writer::new([0; 16]);
    ole.add("StarWriterDocument", main[..main.len() - 5].to_vec());
    let (document, losses) = open(&ole.finish().unwrap(), &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["a"]);
    assert!(losses.iter().any(|loss| loss.what == What::Damage));
}
