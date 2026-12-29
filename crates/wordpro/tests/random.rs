//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use docmeleon_wordpro::{File, open};
use made::{
    Attributes, BESIDE_FRAME, BESIDE_LAYOUT, CELL, COVERED_CELL, Content, Division, Doc, Edges, FOOTER,
    FORMS, FRAME, Face, Fonts, GROUP, HEADER, HEADING_LAYOUT, Id, JOINED_CELL, Layout, Made, PAGE, POINT,
    Para, Row, Run, Said, Stand, Style, Tab, cell, id, layout, other, page, para, table,
};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Things that a test names have numbers up to this one, whatever they are.
const LAST: usize = 24;

fn some(random: &mut Random) -> Id {
    id(random.below(LAST) as u16)
}

fn points(random: &mut Random, most: usize) -> i32 {
    (random.below(most + 20) as i32 - 20) * POINT + random.below(3) as i32
}

fn color(random: &mut Random) -> ([u8; 3], u16) {
    (random.number().to_le_bytes()[..3].try_into().unwrap(), random.below(3) as u16)
}

fn edges(random: &mut Random) -> Edges {
    Edges(
        [(); 4].map(|()| {
            random.maybe(2, |random| (random.below(0x1d) as u16, points(random, 10), color(random).0))
        }),
    )
}

fn stand(random: &mut Random) -> Stand {
    let bits = |random: &mut Random| (random.below(0x800) as u16, random.below(0x800) as u16);
    let lengths = |random: &mut Random| [(); 4].map(|()| points(random, 60));
    let room = |random: &mut Random| {
        random.maybe(3, |random| {
            let lines = random.below(0x4_0000) as i32;
            (random.below(8) as u16, random.below(5) as u16, points(random, 30), lines)
        })
    };
    Stand {
        alignment: random.maybe(3, |random| random.below(8) as u16),
        indents: random.maybe(3, |random| (bits(random).0, bits(random).1, lengths(random))),
        spacing: random.maybe(3, |random| [room(random), room(random), room(random)]),
        breaks: random.maybe(4, |random| (bits(random).0, bits(random).1, random.of(&["", "Body", "No"]))),
        levels: random.maybe(4, |random| {
            (bits(random).0, bits(random).1, [random.below(12) as u16, random.below(12) as u16])
        }),
        tabs: random.maybe(4, some),
        borders: random.maybe(6, edges),
        background: random.maybe(6, |random| (random.below(4) as u16, [color(random), color(random)])),
        bullet: random.maybe(3, |random| (bits(random).0, bits(random).1, random.maybe(1, some))),
    }
}

fn said(random: &mut Random) -> Vec<Said> {
    (0..random.below(3))
        .map(|_| match random.below(7) {
            0 | 1 => Said::Look(random.below(5) as u16, random.below(6) as u16),
            2 => Said::Style(some(random)),
            3 => Said::Hidden(random.one_in(2)),
            4 => Said::NotAt(random.number() as u16),
            5 => Said::Language(random.of(&[0x409, 0x413, 0x411, 0xffff])),
            _ => Said::Set(random.of(&[1250, 1252, 932, 7])),
        })
        .collect()
}

fn run(random: &mut Random) -> Run {
    let words: [&[u8]; 7] =
        [b"word ", b"a", b"\xe9\x81", b"\0\x8b\x5b\0\0", b"a\0\x05\xd8", b"\t", b"longer text of more words"];
    let mut run = match random.below(12) {
        0..=4 => other(2, random.of(&words)),
        5 => other(0x0e, random.of(&words)),
        6 => other(random.of(&[0x04, 0x09, 0x0a, 0x0b, 0x0d, 0x13, 0x15]), b"\x95"),
        7 => other(0x0c, &[random.below(7) as u8, 0, 0, 0, random.below(11) as u8, 0, 0, 0]),
        8 => other(0x14, &[random.below(6) as u8, 0, 4, 0, 2, 0, b'-', b' ', 0, 0, 1, 0, 1, 0, 0, 0]),
        9 => other(0x16, &[random.below(10) as u8, 0]),
        10 => Run { id: Some(some(random)), ..other(random.of(&[3, 6, 5, 8, 0x11]), &[]) },
        _ => Run {
            id: Some(some(random)),
            ..other(random.of(&[0x17, 0x19, 0x1a]), &[random.below(2) as u8 + 1])
        },
    };
    run.said = said(random);
    run
}

fn text(random: &mut Random, most: usize) -> Vec<Para> {
    let paragraph = |random: &mut Random| {
        let mut runs: Vec<Run> = (0..random.below(9)).map(|_| run(random)).collect();
        runs.push(Run { said: said(random), ..other(1, &[]) });
        let is_short = random.one_in(3);
        Para { style: random.maybe(2, some), runs, stand: stand(random), is_short }
    };
    (0..random.below(most) + 1).map(|_| paragraph(random)).collect()
}

/// Measures for a layout.
fn measured(random: &mut Random, own: Layout) -> Layout {
    let four = |random: &mut Random, most: usize| [(); 4].map(|()| points(random, most));
    Layout {
        base: random.maybe(3, some),
        flags: random.below(4) as u32,
        pages: random.of(&[1, 2, 8, 32]),
        from: random.below(3) as u16,
        size: random.maybe(2, |random| four(random, 800)),
        margins: random.maybe(2, |random| four(random, 90)),
        columns: random.maybe(4, |random| {
            (0..random.below(4)).map(|_| [points(random, 200), points(random, 20)]).collect()
        }),
        borders: random.maybe(4, edges),
        fill: random.maybe(4, |random| (random.below(4) as u16, [color(random), color(random)])),
        relation: random
            .maybe(2, |random| (random.below(6) as u8, random.below(10) as u8, points(random, 90))),
        scale: random.maybe(2, |random| (random.below(32) as u16, four(random, 200))),
        ..own
    }
}

fn grid(random: &mut Random, number: Id) -> Layout {
    let columns = random.below(5) as u16 + 1;
    let rows = (0..random.below(4) as u16 + 1)
        .map(|row| {
            let one = |random: &mut Random, column: u16| {
                let kind = random.of(&[CELL, CELL, CELL, JOINED_CELL, COVERED_CELL]);
                let span = [random.below(4) as u16, random.below(4) as u16];
                let content = Content::Text(text(random, 2));
                let own = Layout { kind, span, content, ..cell(row, column, &[]) };
                measured(random, own)
            };
            (0..columns).map(|column| one(random, column)).collect()
        })
        .collect();
    let mut own = table(number, columns, rows);
    let cells = &mut own.within[0];
    cells.widths = (0..random.below(4)).map(|_| (random.below(6) as u16, points(random, 200))).collect();
    for row in &mut cells.rows {
        (row.id, row.height) = (random.maybe(3, some), points(random, 40));
    }
    if random.one_in(3) {
        cells.kind = BESIDE_LAYOUT;
        own.kind = BESIDE_FRAME;
    }
    if random.one_in(3) {
        let rows = (0..3).map(|_| Row { repeats: Some(some(random)), ..Row::default() }).collect();
        own.within.push(Layout { rows, ..layout(HEADING_LAYOUT, Content::None) });
    }
    own
}

fn framed(random: &mut Random, number: Id) -> Layout {
    let pictures: [&[u8]; 4] = [b"GIF89a and more", b"BM", b"\xd7\xcd\xc6\x9a\0\0", b"a drawing"];
    let content = match random.below(5) {
        0 | 1 => Content::Text(text(random, 3)),
        2 => Content::Picture(some(random), random.maybe(1, |random| random.of(&pictures).to_vec())),
        3 => Content::Same(some(random)),
        _ => random.of(&[Content::Ole, Content::None]),
    };
    let own = Layout { id: Some(number), ..layout(random.of(&[FRAME, FRAME, PAGE]), content) };
    let mut own = measured(random, own);
    if random.one_in(6) {
        own.kind = GROUP;
        own.within = (0..3)
            .map(|_| some(random))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|id| framed(random, id))
            .collect();
    }
    own
}

fn paper(random: &mut Random) -> Layout {
    let content = Content::Text(text(random, 8));
    let mut own = Layout { content, ..page(Vec::new()) };
    if random.one_in(2) {
        own = measured(random, own);
    }
    own.within = (0..random.below(5))
        .map(|_| {
            let content = Content::Text(text(random, 2));
            let kind = random.of(&[HEADER, FOOTER, FRAME, PAGE]);
            let own = layout(kind, content);
            measured(random, own)
        })
        .collect();
    own
}

fn document(random: &mut Random, depth: usize) -> Doc {
    let face = |random: &mut Random| Face {
        font: random.below(4) as u16,
        size: points(random, 40).max(0),
        spacing: random.maybe(4, |random| points(random, 30)),
        color: random.maybe(3, color),
        behind: random.maybe(5, color),
    };
    let bits = |random: &mut Random| random.below(0x800) as u16;
    let attributes = |random: &mut Random| {
        let [capitals, below] = [(); 2].map(|()| random.maybe(3, |random| random.below(5) as u8));
        Attributes(bits(random), bits(random), capitals, below)
    };
    let fonts = Fonts {
        names: vec![b"Arial", b"Wingdings", b"Times New Roman CE"],
        faces: (0..4).map(|_| face(random)).collect(),
        attributes: (0..4).map(|_| attributes(random)).collect(),
    };
    let division = |random: &mut Random| Division {
        flags: random.of(&[1, 1, 1, 0]),
        file: random.of(&["", "", "", "OTHER"]),
        page: Some(paper(random)),
    };
    let inner = if depth < 2 { random.below(3) } else { 0 };
    Doc {
        fonts,
        divisions: (0..random.below(3)).map(|_| division(random)).collect(),
        inner: (0..inner).map(|_| document(random, depth + 1)).collect(),
        printer: random.maybe(2, |random| [random.below(15) as u16, 3, random.below(3) as u16, 2000, 1500]),
    }
}

/// A file with some of everything. What names something else names anything.
fn file(random: &mut Random) -> Vec<u8> {
    let numbers = |from: u16, count: usize| (from..).take(count).map(id);
    let styles = numbers(0, 4).map(|id| Style {
        id,
        name: random.of(&["Body", "Title", "Body"]),
        base: random.maybe(2, some),
        look: (random.below(5) as u16, random.below(5) as u16),
        stand: stand(random),
    });
    let mut made = Made { styles: styles.collect(), ..Made::default() };
    made.documents = vec![document(random, 0)];
    let page = Some(paper(random));
    made.documents[0].divisions.push(Division { flags: 1, page, ..Division::default() });
    made.layouts = numbers(4, 3).map(|id| framed(random, id)).collect();
    made.layouts.extend(numbers(7, 2).map(|id| grid(random, id)));
    made.layouts.extend(numbers(9, 2).map(|id| Layout { id: Some(id), ..paper(random) }));
    made.character_styles = numbers(11, 2).map(|id| (id, "Loud", (1, random.below(5) as u16))).collect();
    let tab = |random: &mut Random| {
        Tab(points(random, 500), random.below(6) as u8, random.below(5) as u8, random.below(5) as u8)
    };
    made.tabs = numbers(13, 2).map(|id| (id, (0..random.below(5)).map(|_| tab(random)).collect())).collect();
    let pieces = |random: &mut Random| (0..random.below(5)).map(|_| run(random)).collect();
    made.bullets = numbers(15, 3).map(|id| (id, pieces(random))).collect();
    made.marks = vec![(id(18), "Here"), (id(19), "")];
    made.fields = vec![(id(20), "Now() %Da"), (id(21), "NumPages"), (id(22), "a + b")];
    made.sections = vec![(id(23), random.one_in(2), random.maybe(1, some))];
    made.about = random.maybe(2, |_| ["a remark", "", "Somebody"]);
    made.is_packed = random.one_in(4);
    made.bytes(random.of(&FORMS))
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 9] = [
            &[0xff; 2],
            &[0; 4],
            &[1, 0],
            b"SEnd",
            b"LGeo",
            b"Para",
            &[0xff, 0xff, 0xff, 0x7f],
            &[2, 232, 3],
            &[1, 0, 1, 0, 0, 48, 5, 0],
        ];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_)
            | Err(Error::Limit(_) | Error::NoText | Error::NotThisFormat | Error::UnsupportedVersion) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}

/// Text that is a circle of any things in each other ends.
#[test]
fn a_page_in_itself() {
    for form in FORMS {
        let mut own = page(vec![para("a")]);
        own.id = Some(id(1));
        own.base = Some(id(1));
        own.within = vec![Layout { id: Some(id(1)), ..layout(PAGE, Content::None) }];
        let made = Made { documents: vec![made::document(own)], ..Made::default() };
        let _ = open(&made.bytes(form), &Limits::default());
    }
}
