//! Files made by hand, byte by byte, after what was found in those of the programs.

mod made;

use docmeleon_clarisworks::{Content, File, Kind, Version, is_clarisworks, open};
use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use made::{Ruler, Section, Set, Style, Text, frame, picture, room, sized, text, words};

const VERSIONS: [u8; 5] = [1, 2, 4, 5, 6];

fn read(file: &made::File) -> (Document, Losses) {
    open(&file.bytes(), &Limits::default()).unwrap()
}

/// Reads a file that has nothing that a document has not.
fn whole(file: &made::File) -> Document {
    let (document, losses) = read(file);
    assert!(losses.is_empty(), "version {}: {losses:?}", file.version);
    document
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let mut all = Vec::new();
    for block in blocks {
        if let Block::Paragraph(paragraph) = block {
            all.push(paragraph);
        }
    }
    all
}

fn show(inlines: &[Inline]) -> String {
    let show = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "\t".into(),
        InlineKind::LineBreak => "\n".into(),
        InlineKind::Break(Break::Page) => "[page]".into(),
        InlineKind::Break(Break::Column) => "[column]".into(),
        InlineKind::Field(field) => format!("[{:?}]", field.kind),
        InlineKind::Note(note) => format!("[note {}]", note.0),
        InlineKind::NoteNumber => "[number]".into(),
        InlineKind::Picture(_) => "[picture]".into(),
        other => format!("[{other:?}]"),
    };
    inlines.iter().map(show).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| show(&paragraph.inlines)).collect()
}

fn points(n: i64) -> Option<Length> {
    Some(Length::points(n))
}

#[test]
fn all_versions() {
    for version in VERSIONS {
        let long = [&b"Caf\x8e\r"[..], &b"more than one piece ".repeat(30), b"\r\rend"].concat();
        let file = made::File::new(version, text(&long));
        let data = file.bytes();
        assert!(is_clarisworks(&data));
        let parsed = File::parse(&data).unwrap();
        assert_eq!(parsed.to_bytes(), data);
        assert_eq!(parsed.kind(), Some(Kind::Text));
        let parts = parsed.parts(&Limits::default()).unwrap();
        let Content::Text(text) = &parts.sets[0].content else { panic!("version {version}") };
        assert_eq!(&text.text[..], [&long[..], &[0]].concat());
        assert_eq!((text.columns.len(), text.columns[0].used), (1, 684));

        let document = whole(&file);
        let more = "more than one piece ".repeat(30);
        assert_eq!(texts(&document.sections[0].blocks), ["Café", &more, "", "end"], "version {version}");
        let page = &document.sections[0].page;
        assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
        let sides = [page.margins.top, page.margins.left, page.margins.bottom, page.margins.right];
        assert_eq!(sides, [72, 54, 36, 90].map(Length::points), "version {version}");
        assert_eq!(document.default_chars.size, points(12));
        assert_eq!(document.default_tab, points(36));
        assert_eq!(document.default_paras.widow_control, Some(false));
    }
    let versions = [Version::One, Version::Two, Version::Four, Version::Five, Version::Six];
    for (number, version) in VERSIONS.into_iter().zip(versions) {
        let data = made::File::new(number, text(b"")).bytes();
        assert_eq!(File::parse(&data).unwrap().version(), version);
    }
}

#[test]
fn what_is_not_read() {
    let limits = Limits::default();
    assert!(matches!(open(b"", &limits), Err(Error::NotThisFormat)));
    assert!(matches!(open(b"\x05\0\0\0BOBA", &limits), Err(Error::NotThisFormat)));
    let mut data = made::File::new(4, text(b"a")).bytes();
    data[0] = 3;
    assert!(is_clarisworks(&data));
    assert!(matches!(open(&data, &limits), Err(Error::UnsupportedVersion)));
    // A document is what its first data set is.
    for version in VERSIONS {
        let mut file = made::File::new(version, text(b"a"));
        file.sets.insert(0, (2, Set::Frames(vec![], vec![])));
        assert!(matches!(open(&file.bytes(), &limits), Err(Error::NoText)));
        for kind in [2, 3, 4, 5] {
            file.sets[0].1 = Set::Other(kind, vec![], vec![]);
            assert!(matches!(open(&file.bytes(), &limits), Err(Error::NoText)));
        }
    }
}

#[test]
fn looks_of_characters() {
    for version in VERSIONS {
        let bits = [0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x400, 0x800, 0x2000];
        let mut main = text(b"abcdefghijklmnopq");
        main.looks = bits.iter().enumerate().map(|(k, &bits)| (k as u32, 0, bits, 10, 1)).collect();
        // Red, another size, and the other font.
        main.looks.extend([(14, 0, 0, 10, 47), (15, 0, 0, 24, 1), (16, 1, 0, 10, 1)]);
        let mut file = made::File::new(version, main);
        if version == 1 {
            file.fonts.clear();
        }
        if version <= 2 {
            let Set::Text(main) = &mut file.sets[0].1 else { unreachable!() };
            for look in &mut main.looks {
                look.1 = [20, 3][usize::from(look.1)];
            }
        }
        let document = whole(&file);
        assert_eq!(document.default_chars.font.as_deref(), Some("Times"));
        assert_eq!(document.default_chars.size, points(10));
        let paragraph = paragraphs(&document.sections[0].blocks)[0];
        let props: Vec<_> = paragraph.inlines.iter().map(|inline| inline.props.clone()).collect();
        let plain = CharProps::default;
        let raised = |n: i64| Some(Position::Raised(Length::points(n)));
        assert_eq!(props.len(), 17, "version {version}");
        assert_eq!(
            props[..14],
            [
                plain(),
                CharProps { bold: Some(true), ..plain() },
                CharProps { italic: Some(true), ..plain() },
                CharProps { underline: Some(Underline::Single), ..plain() },
                CharProps { outline: Some(true), ..plain() },
                CharProps { shadow: Some(true), ..plain() },
                CharProps { spacing: points(-1), ..plain() },
                CharProps { spacing: points(1), ..plain() },
                CharProps { strike: Some(Strike::Single), ..plain() },
                CharProps { position: raised(2), ..plain() },
                CharProps { position: raised(-2), ..plain() },
                CharProps { position: Some(Position::Super), ..plain() },
                CharProps { position: Some(Position::Sub), ..plain() },
                CharProps { underline: Some(Underline::Double), ..plain() },
            ]
        );
        assert_eq!(props[14].color, Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))));
        assert_eq!(props[15].size, points(24));
        assert_eq!(props[16].font.as_deref(), Some("Geneva"));
    }
}

/// One and a half line, and so many points, as each version says it.
fn spacing(version: u8) -> [u16; 2] {
    if version == 1 { [1, 0x2000 | 15] } else { [1 << 3, 15 << 3 | 2] }
}

#[test]
fn looks_of_paragraphs() {
    for version in VERSIONS {
        let bits = if version == 6 { 13 } else { 14 };
        // The alignment, the character of a decimal tab, and what fills the room before a tab.
        let tab = |at: u8, kind: u8, leader: u8| {
            [0, at, if version == 1 { kind } else { kind << 6 | leader }, b'.']
        };
        let [lines, high] = spacing(version);
        let mut file = made::File::new(version, text(b"a\rb\rc\rd"));
        file.rulers = vec![
            Ruler { flags: 1 << bits | lines, sides: [-18, 36, 9], ..Ruler::plain() },
            Ruler { flags: 2 << bits | high, above: 6 << 8, below: 1 << 8 | 2, ..Ruler::plain() },
            Ruler {
                flags: 3 << bits,
                tabs: vec![tab(200, 2, 1), tab(20, 0, 0), tab(100, 1, 2), tab(250, 3, 3)],
                ..Ruler::plain()
            },
        ];
        if let Set::Text(main) = &mut file.sets[0].1 {
            main.runs = vec![(0, 0, 0), (2, 1, 0), (4, 2, 0)];
        }
        let document = whole(&file);
        let props: Vec<_> = paragraphs(&document.sections[0].blocks)
            .iter()
            .map(|paragraph| paragraph.props.clone())
            .collect();
        let first = ParaProps {
            alignment: Some(Alignment::Center),
            left: points(36),
            right: points(9),
            first_line: points(-18),
            line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))),
            ..ParaProps::default()
        };
        // The first version has no room around paragraphs.
        let around = |n| points(n).filter(|_| version > 1);
        let second = ParaProps {
            alignment: Some(Alignment::Right),
            line_spacing: Some(LineSpacing::Exactly(Length::points(15))),
            above: around(6),
            below: around(1),
            ..ParaProps::default()
        };
        let stop = |at, kind, leader| TabStop {
            position: Length::points(at),
            kind,
            leader: if version == 1 { TabLeader::None } else { leader },
        };
        let third = ParaProps {
            alignment: Some(Alignment::Justify),
            tabs: Some(vec![
                stop(20, TabKind::Left, TabLeader::None),
                stop(100, TabKind::Center, TabLeader::Hyphens),
                stop(200, TabKind::Right, TabLeader::Dots),
                stop(250, TabKind::Decimal, TabLeader::Line),
            ]),
            ..ParaProps::default()
        };
        assert_eq!(props, [first, second, third.clone(), third], "version {version}");
    }
}

#[test]
fn signs() {
    for version in VERSIONS {
        let mut main = text(b"a\tb\nc\x0bd\x01e\x04\x05\x06\x06\x06f\x08g");
        // The number of the page, of the section, and of all pages.
        main.tokens = vec![(11, 2, 0), (12, 2, 1 << 16), (13, 2, 3 << 16)];
        let document = whole(&made::File::new(version, main));
        assert_eq!(
            texts(&document.sections[0].blocks),
            ["a\tb\nc[page]d[column]e[Date][Time][PageNumber][SectionNumber][PageCount]f\u{ad}g"]
        );
    }
    let mut main = text(b"\x06");
    main.tokens = vec![(0, 2, 1 << 16 | 1)];
    let (_, losses) = read(&made::File::new(5, main));
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::Field, How::Approximated)]
    );
}

#[test]
fn notes() {
    for version in [4, 5, 6] {
        let mut main = text(b"a\x02b\x02");
        main.tokens = vec![(1, 0, 7), (3, 0, 9)];
        let mut file = made::File::new(version, main);
        file.sets.push((9, Set::Text(text(b"\x07 two"))));
        file.sets.push((7, Set::Text(text(b"\x07 one\rmore"))));
        let document = whole(&file);
        assert_eq!(texts(&document.sections[0].blocks), ["a[note 0]b[note 1]"]);
        assert_eq!(texts(&document.notes[0].blocks), ["[number] one", "more"]);
        assert_eq!(texts(&document.notes[1].blocks), ["[number] two"]);
    }
    // One that is not there.
    let mut main = text(b"a\x02b");
    main.tokens = vec![(1, 0, 7)];
    let (document, losses) = read(&made::File::new(5, main));
    assert_eq!((losses.count(What::Note), document.notes.len()), (1, 0));
}

#[test]
fn sections_since_version_4() {
    for version in [4, 5, 6] {
        let mut main = text(b"one\x0ctwo\x0cthree\x0cfour");
        main.sections = vec![
            Section { start: 1, first_page: 1, bands: [5, 5, 6, 6], is_title: true, ..Section::default() },
            Section { from: 4, columns: vec![(150, 18), (150, 18), (151, 0)], ..Section::default() },
            Section {
                from: 8,
                columns: vec![(300, 20), (100, 0)],
                start: 3,
                first_page: 7,
                bands: [5, 0, 0, 0],
                ..Section::default()
            },
            Section { from: 14, start: 2, goes_on: true, first_page: 1, ..Section::default() },
        ];
        let mut file = made::File::new(version, main);
        file.first_page = 3;
        file.sets.push((5, Set::Text(text(b"top"))));
        file.sets.push((6, Set::Text(text(b"foot"))));
        let document = whole(&file);
        let sections = &document.sections;
        assert_eq!(
            sections.iter().flat_map(|section| texts(&section.blocks)).collect::<Vec<_>>(),
            ["one", "two", "three", "four"]
        );
        assert_eq!(
            sections.iter().map(|section| section.start).collect::<Vec<_>>(),
            [SectionStart::Page, SectionStart::Continuous, SectionStart::OddPage, SectionStart::EvenPage]
        );
        assert_eq!(
            sections.iter().map(|section| section.first_page).collect::<Vec<_>>(),
            [Some(3), Some(0), Some(7), None]
        );
        let band = |band: &Option<Vec<Block>>| band.as_ref().map(|blocks| texts(blocks));
        let top = Some(vec!["top".to_owned()]);
        assert_eq!((band(&sections[0].headers.other), band(&sections[0].headers.even)), (top.clone(), None));
        assert_eq!(band(&sections[0].footers.other), Some(vec!["foot".to_owned()]));
        assert!(sections[0].first_page_differs && !sections[1].first_page_differs);
        // The third has a header on right pages only.
        assert!(document.even_pages_differ);
        assert_eq!((band(&sections[2].headers.other), band(&sections[2].headers.even)), (top, Some(vec![])));
        assert_eq!((sections[1].columns.count, sections[1].columns.gap), (3, Length::points(18)));
        assert!(sections[1].columns.uneven.is_empty());
        let uneven: Vec<_> = sections[2].columns.uneven.iter().map(|one| (one.width, one.gap)).collect();
        assert_eq!(uneven, [(Length::points(300), Length::points(20)), (Length::points(100), Length::ZERO)]);
    }
}

#[test]
fn headers_and_columns_before_version_4() {
    for version in [1, 2] {
        let mut file = made::File::new(version, text(b"main"));
        let layer = vec![
            frame(version, 1, 0x0400, [0, 0], [30, 468], 5),
            frame(version, 1, 0x0100, [30, 0], [600, 468], 1),
            frame(version, 1, 0x0400, [630, 0], [18, 468], 6),
        ];
        file.sets.push((2, Set::Frames(layer, vec![])));
        file.sets.push((5, Set::Text(text(b"top"))));
        file.sets.push((6, Set::Text(text(b"foot"))));
        file.columns = vec![(225, 18), (225, 0)];
        let document = whole(&file);
        let section = &document.sections[0];
        assert_eq!(texts(section.headers.other.as_ref().unwrap()), ["top"]);
        assert_eq!(texts(section.footers.other.as_ref().unwrap()), ["foot"]);
        assert_eq!(section.columns.count, if version == 2 { 2 } else { 1 });
    }
}

#[test]
fn styles_with_names() {
    for version in [4, 5, 6] {
        let mut file = made::File::new(version, text(b"Title\rbody\rbold"));
        let named = |name, parent, look, says, ruler| Style { name, parent, look, says, ruler };
        // The numbers of the paragraphs' looks are 0, then those of the styles, and then those of a look without a name.
        file.styles = vec![
            named(b"Body", 0, (0, 0, 12, 1), 0, Ruler::plain()),
            named(
                b"Heading",
                1,
                (1, 1, 18, 1),
                1 | 4 | 0x10,
                Ruler {
                    says: 2,
                    flags: 1 << if version == 6 { 13 } else { 14 },
                    sides: [0, 5, 0],
                    ..Ruler::plain()
                },
            ),
        ];
        if let Set::Text(main) = &mut file.sets[0].1 {
            main.runs = vec![(0, 2, 0), (6, 1, 0)];
            main.looks = vec![(0, 1, 1, 18, 1), (6, 0, 0, 12, 1), (11, 0, 1, 12, 1)];
        }
        let document = whole(&file);
        let names: Vec<_> =
            document.styles.iter().map(|style| (style.name.as_str(), style.based_on)).collect();
        assert_eq!(names, [("Body", None), ("Heading", Some(StyleId(0)))]);
        let heading = &document.styles[1];
        assert_eq!(
            heading.chars,
            CharProps {
                font: Some("Geneva".into()),
                size: points(18),
                bold: Some(true),
                ..CharProps::default()
            }
        );
        assert_eq!(heading.paras, ParaProps { alignment: Some(Alignment::Center), ..ParaProps::default() });
        let all = paragraphs(&document.sections[0].blocks);
        assert_eq!(
            all.iter().map(|one| one.style.map(|id| id.0)).collect::<Vec<_>>(),
            [Some(1), Some(0), Some(0)]
        );
        // What the style says is not said again; the rest of the ruler is.
        assert_eq!(all[0].inlines[0].props, CharProps::default());
        assert_eq!(all[0].props, ParaProps { left: points(5), ..ParaProps::default() });
        assert_eq!(all[2].inlines[0].props, CharProps { bold: Some(true), ..CharProps::default() });
    }
}

#[test]
fn what_stands_before_paragraphs() {
    let label = |kind: u16, level: u16| level << 8 | kind << 3;
    let labels = |runs: &[(u16, u16)]| -> Vec<String> {
        let mut main = text(&b"x\r".repeat(runs.len()));
        main.text.pop();
        main.runs = (0..).zip(runs).map(|(k, &(kind, level))| (2 * k, 0, label(kind, level))).collect();
        let document = whole(&made::File::new(5, main));
        let all = paragraphs(&document.sections[0].blocks);
        all.iter().map(|one| one.label.as_ref().map_or(String::new(), |label| show(&label.inlines))).collect()
    };
    // Numbers of their own level, and those of the levels above.
    let legal = labels(&[(6, 0), (6, 1), (6, 1), (6, 2), (6, 0), (6, 1)]);
    assert_eq!(legal, ["1.\t", "1.1.\t", "1.2.\t", "1.2.1.\t", "2.\t", "2.1.\t"]);
    let harvard = labels(&[(4, 0), (4, 1), (4, 2), (4, 3), (4, 4), (4, 1)]);
    assert_eq!(harvard, ["I.\t", "A.\t", "1.\t", "a)\t", "(1)\t", "B.\t"]);
    let signs = labels(&[(2, 0), (3, 0), (1, 0), (5, 0)]);
    assert_eq!(signs, ["•\t", "☐\t", "◆\t", "+\t"]);
    let letters = labels(&[(7, 0), (8, 0), (9, 0), (10, 0), (11, 0), (11, 0)]);
    assert_eq!(letters, ["A.\t", "a.\t", "1.\t", "I.\t", "i.\t", "ii.\t"]);
    // A paragraph without a number ends a list, but not if it is below.
    let broken = labels(&[(9, 0), (9, 0), (0, 0), (9, 0), (0, 1), (9, 0)]);
    assert_eq!(broken, ["1.\t", "2.\t", "", "1.\t", "", "2.\t"]);

    let mut main = text(b"x");
    main.runs = vec![(0, 0, label(20, 0))];
    let (document, losses) = read(&made::File::new(5, main));
    assert_eq!(losses.count(What::List), 1);
    assert!(paragraphs(&document.sections[0].blocks)[0].label.is_none());
}

#[test]
fn pictures_in_lines_and_on_pages() {
    for version in VERSIONS {
        let kind = if version == 1 { 0x0f } else { 8 };
        let mut main = text(b"first\rwith \x03 in it\rlast");
        main.tokens = vec![(11, 1, 5)];
        let mut file = made::File::new(version, main);
        let inline = vec![frame(version, kind, 0, [0, 0], [20, 30], 0)];
        file.sets.push((5, Set::Frames(inline, vec![picture()])));
        // The page, and at the end of it a picture and a text.
        let page = vec![
            frame(version, 1, 0x0800, [0, 0], [684, 468], 0),
            frame(version, kind, 0x0100, [680, 0], [40, 50], 0),
            frame(version, 1, 0x0100, [682, 0], [40, 50], 6),
        ];
        file.sets.push((2, Set::Frames(page, vec![picture()])));
        file.sets.push((6, Set::Text(text(b"aside"))));
        let (document, losses) = read(&file);
        let all = texts(&document.sections[0].blocks);
        assert_eq!(all, ["first", "with [picture] in it", "last", "[picture]", "aside"], "version {version}");
        assert_eq!(document.pictures.len(), 2);
        assert_eq!(
            (document.pictures[0].kind, &document.pictures[0].data[..]),
            (PictureKind::Pict, &picture()[..])
        );
        let InlineKind::Picture(placed) = &paragraphs(&document.sections[0].blocks)[1].inlines[1].kind else {
            panic!()
        };
        assert_eq!((placed.width, placed.height), (points(30), points(20)));
        let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
        assert_eq!(lost, [(What::Picture, How::Approximated), (What::Object, How::Approximated)]);
    }
}

#[test]
fn texts_that_are_turned() {
    let mut main = text(b"a\x03b");
    main.tokens = vec![(1, 1, 5)];
    let mut file = made::File::new(5, main);
    file.sets.push((5, Set::Frames(vec![frame(5, 0x0b, 0, [0, 0], [9, 90], 0)], vec![])));
    file.sets.push((8, Set::Text(Text { parent: 5, ..text(b"turned") })));
    let (document, _) = read(&file);
    assert_eq!(texts(&document.sections[0].blocks), ["ab", "turned"]);
    // A line has no text.
    file.sets[1].1 = Set::Frames(vec![frame(5, 2, 0, [0, 0], [9, 90], 0)], vec![]);
    let (document, losses) = read(&file);
    assert_eq!(texts(&document.sections[0].blocks), ["ab"]);
    assert_eq!(losses.count(What::Object), 1);
}

#[test]
fn painted_pictures() {
    // Two dots wide and one high, with a dot around it: black and red, then white.
    let mut colors = room(vec![], 8);
    for (number, [red, green, blue]) in [(0, [255; 3]), (1, [0; 3]), (2, [255, 0, 0])] {
        colors.extend(words(&[number, red * 257, green * 257, blue * 257]));
    }
    let row = |dots: [u8; 4]| dots.to_vec();
    let dots = [row([0; 4]), row([0, 1, 2, 0]), row([0; 4])].concat();
    let mut extra = room(vec![], 72);
    extra[12..14].copy_from_slice(&words(&[8]));
    extra[68..72].copy_from_slice(&words(&[1, 2]));
    let mut main = text(b"\x03");
    main.tokens = vec![(0, 1, 5)];
    let mut file = made::File::new(6, main);
    file.sets.push((5, Set::Frames(vec![frame(6, 1, 0, [0, 0], [1, 2], 8)], vec![])));
    file.sets.push((8, Set::Other(4, extra, vec![colors, dots])));
    let document = whole(&file);
    assert_eq!(texts(&document.sections[0].blocks), ["[picture]"]);
    let picture = &document.pictures[0];
    assert_eq!(picture.kind, PictureKind::Dib);
    assert_eq!(picture.data[..16], [40, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 8, 0]);
    assert_eq!(picture.data[40..52], [255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 255, 0]);
    assert_eq!(picture.data[40 + 1024..], [1, 2, 0, 0]);
}

#[test]
fn tables() {
    // Two rows; the second has one cell over the whole width.
    let cell = |[top, left, bottom, right]: [i32; 4], set: u16| {
        let place = [top, left, bottom, right].map(|n| (n * 256) as u32);
        room([made::longs(&place), words(&[0, 0, 0, 0, 0, set])].concat(), 32)
    };
    let cells = [cell([0, 0, 20, 100], 11), cell([0, 100, 20, 200], 12), cell([20, 0, 40, 200], 13)];
    let list = |items: &[Vec<u8>], size| made::list(&[], size, items)[4..].to_vec();
    let mut main = text(b"\x03");
    main.tokens = vec![(0, 1, 5)];
    let mut file = made::File::new(6, main);
    file.sets.push((5, Set::Frames(vec![frame(6, 1, 0, [0, 0], [40, 200], 8)], vec![])));
    file.sets.push((8, Set::Other(6, vec![], vec![list(&[], 18), list(&cells, 32)])));
    for (number, one) in [(11, &b"a"[..]), (12, b"b"), (13, b"c\rd")] {
        file.sets.push((number, Set::Text(text(one))));
    }
    let (document, losses) = read(&file);
    assert_eq!(losses.count(What::Table), 1);
    let blocks = &document.sections[0].blocks;
    let table =
        blocks.iter().find_map(|block| if let Block::Table(table) = block { Some(table) } else { None });
    let rows: Vec<Vec<_>> = table
        .unwrap()
        .rows
        .iter()
        .map(|row| row.cells.iter().map(|cell| (cell.width, texts(&cell.blocks).join("/"))).collect())
        .collect();
    let of = |width, text: &str| (Length::points(width), text.to_owned());
    assert_eq!(rows, [vec![of(100, "a"), of(100, "b")], vec![of(200, "c/d")]]);
}

#[test]
fn what_is_known_of_a_document() {
    for version in VERSIONS {
        let mut file = made::File::new(version, text(b"a"));
        file.summary = vec![b"Title", b"Letter", b"What it is", b"Who", b"", b"some words"];
        let document = whole(&file);
        let info = &document.info;
        let all = [&info.title, &info.subject, &info.comment, &info.author, &info.keywords];
        assert_eq!(
            all.map(|text| text.as_deref().unwrap_or_default()),
            ["Title", "Letter", "What it is", "Who", "some words"]
        );
        // A document has no place for its version.
        file.summary[4] = b"2.1";
        assert_eq!(read(&file).1.count(What::Info), 1);
    }
}

#[test]
fn letters_of_other_scripts() {
    for version in [2, 5] {
        let mut main = text(b"\x93\xfa\x96\x7b a\xa5");
        main.looks = vec![(0, 0, 0, 12, 1), (5, 1, 0, 12, 1)];
        let mut file = made::File::new(version, main);
        file.fonts = vec![(0x4000, b"Osaka"), (23, b"Symbol")];
        if version == 2
            && let Set::Text(main) = &mut file.sets[0].1
        {
            (main.looks[0].1, main.looks[1].1) = (0x4000, 23);
        }
        let document = whole(&file);
        assert_eq!(texts(&document.sections[0].blocks), ["日本 \u{f061}\u{f0a5}"], "version {version}");
    }
}

#[test]
fn parts_without_a_table_and_damage() {
    for version in [2, 4, 5, 6] {
        let mut file = made::File::new(version, text(b"a"));
        file.has_table = !file.has_table;
        assert_eq!(texts(&whole(&file).sections[0].blocks), ["a"]);
    }
    // The styles are gone: the text is still there.
    let mut data = made::File::new(5, text(b"a\rb")).bytes();
    while let Some(at) = data.windows(4).position(|name| name == b"STYL") {
        data[at] = b'X';
    }
    let (document, losses) = open(&data, &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["a", "b"]);
    assert_eq!(losses.count(What::Damage), 1);
    // The end of the file is gone.
    let data = made::File::new(5, text(&b"abc ".repeat(100))).bytes();
    let to = data.windows(4).position(|text| text == b"abc ").unwrap() + 300;
    let (document, losses) = open(&data[..to], &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["abc ".repeat(50)]);
    assert!(losses.count(What::Damage) > 0);
    // Something else between two data sets, as after a spreadsheet.
    let mut file = made::File::new(5, text(b"a\x02"));
    let Set::Text(main) = &mut file.sets[0].1 else { unreachable!() };
    main.tokens = vec![(1, 0, 7)];
    file.sets.push((3, Set::Other(2, vec![], vec![sized(b"DSE"), vec![0xff; 7]])));
    file.sets.push((7, Set::Text(text(b"note"))));
    assert_eq!(texts(&whole(&file).notes[0].blocks), ["note"]);
}
