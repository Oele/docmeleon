//! Random codes and damaged files. `DOCMELEON_SEEDS` says how many of each, `DOCMELEON_FROM` from which seed on.

mod build;

use build::*;
use docmeleon_core::{Error, Length, Limits};
use docmeleon_testing::{Random, damage};
use docmeleon_text::*;
use docmeleon_wordperfect::{File, MOST_DATA, Packet, Version, open};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Looks whether a document is whole, and says about how much memory it takes: without what its parts have in common.
fn weigh(document: &Document) -> usize {
    let sizes = document.pictures.iter().map(|picture| size_of::<Picture>() + picture.data.len());
    let mut size = sizes.sum::<usize>() + document.notes.len() * size_of::<Note>();
    assert!(!document.sections.is_empty());
    for section in &document.sections {
        assert!(section.columns.count > 0);
        let Page { width, height, margins, .. } = section.page;
        assert!([width, height, margins.left, margins.right].iter().all(|&side| side >= Length::ZERO));
        let bands =
            [&section.headers, &section.footers].map(|bands| [&bands.other, &bands.first, &bands.even]);
        let bands = bands.iter().flatten().filter_map(|band| band.as_deref());
        size += bands.map(|blocks| weigh_blocks(document, blocks)).sum::<usize>();
        size += size_of::<Section>() + weigh_blocks(document, &section.blocks);
    }
    size + document.notes.iter().map(|note| weigh_blocks(document, &note.blocks)).sum::<usize>()
}

fn weigh_blocks(document: &Document, blocks: &[Block]) -> usize {
    assert!(!blocks.is_empty());
    let weigh_inline = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => {
            assert!(!text.is_empty() && !text.contains(char::is_control), "{text:?}");
            text.len()
        }
        InlineKind::Note(id) => {
            assert!((id.0 as usize) < document.notes.len());
            0
        }
        InlineKind::Picture(placed) => {
            assert!((placed.picture.0 as usize) < document.pictures.len());
            0
        }
        _ => 0,
    };
    let weigh_block = |block: &Block| match block {
        Block::Paragraph(p) => {
            let tabs = p.props.tabs.as_deref().unwrap_or_default();
            assert!(tabs.is_sorted_by(|a, b| a.position < b.position));
            assert!(tabs.iter().all(|tab| tab.position > Length::ZERO));
            size_of_val(tabs)
                + size_of_val(&p.inlines[..])
                + p.inlines.iter().map(weigh_inline).sum::<usize>()
        }
        Block::Table(table) => {
            assert!(!table.rows.is_empty());
            let cells = table.rows.iter().flat_map(|row| {
                assert!(!row.cells.is_empty());
                &row.cells
            });
            let cells = cells.map(|cell| size_of::<Cell>() + weigh_blocks(document, &cell.blocks));
            size_of_val(&table.rows[..]) + cells.sum::<usize>()
        }
    };
    size_of_val(blocks) + blocks.iter().map(weigh_block).sum::<usize>()
}

/// Opens a file that may be damaged. It is read as far as it goes, and what comes of it was paid for.
fn open_any(data: &[u8], name: &dyn std::fmt::Display) {
    let limits = Limits { memory: 64 << 20, work: 1 << 26, depth: 60 };
    match open(data, &limits) {
        Ok((document, _)) => {
            // But for the section that every document has.
            let memory = (weigh(&document) - size_of::<Section>()) as u64;
            let error = open(data, &Limits { memory: memory - 1, ..limits }).map(|_| ());
            assert!(matches!(error, Err(Error::Limit(_))), "{name}: {memory} bytes were not paid for");
        }
        Err(Error::Limit(_)) => {}
        Err(e) => panic!("{name}: {e}"),
    }
}

fn bytes(random: &mut Random, len: usize) -> Vec<u8> {
    match random.below(4) {
        0 => vec![random.of(&[0, 1, 0xff]); len],
        // Numbers that are not large.
        1 => (0..len)
            .map(|i| if i % 2 == 0 { random.number() as u8 } else { random.below(12) as u8 })
            .collect(),
        _ => (0..len).map(|_| random.number() as u8).collect(),
    }
}

/// Codes that are whole, with anything in them. Some have others in the text that they end with.
fn random_text(random: &mut Random, depth: usize) -> Vec<u8> {
    // The codes that the reader knows, with where the text in them starts.
    const KNOWN: [(u8, u8, usize); 30] = [
        (0xd0, 0, 0),
        (0xd0, 1, 0),
        (0xd0, 4, 0),
        (0xd0, 5, 0),
        (0xd0, 7, 0),
        (0xd0, 8, 0),
        (0xd0, 11, 0),
        (0xd1, 1, 0),
        (0xd2, 1, 0),
        (0xd2, 11, 0),
        (0xd3, 4, 0),
        (0xd3, 7, 0),
        (0xd3, 18, 30),
        (0xd5, 0, 18),
        (0xd5, 3, 18),
        (0xd6, 0, 15),
        (0xd6, 1, 7),
        (0xd7, 7, 2),
        (0xd8, 1, 17),
        (0xd8, 2, 2),
        (0xd8, 3, 0),
        (0xd9, 1, 0),
        (0xda, 0, 117),
        (0xda, 2, 117),
        (0xdb, 0, 0),
        (0xdc, 0, 0),
        (0xdc, 1, 0),
        (0xdc, 2, 0),
        (0xdd, 3, 0),
        (0xdf, 0, 8),
    ];
    let mut out = Vec::new();
    for _ in 0..random.below(if depth == 0 { 60 } else { 8 }) {
        match random.below(12) {
            0..3 => out.extend(random.of(&[&b"one"[..], b" ", b"two-", b"three four"])),
            3 | 4 => {
                out.extend(random.of(&[HRT, HPG, SRT, SPG, HRT_SPG, COLUMNS_ON, COLUMNS_OFF, PAGE_NUMBER]))
            }
            5 => out.push(random.number() as u8),
            6 => {
                let code = random.below(16) as u8;
                let len = [4, 9, 11, 3, 3, 5, 6, 7, 4, 5, 6, 6, 8, 10, 10, 12][usize::from(code)] - 2;
                out.extend(fixed(0xc0 | code, &bytes(random, len)));
            }
            7 if random.one_in(4) => {
                let len = random.below(300);
                let (code, which) = (random.below(0x2f) as u8, random.below(20) as u8);
                out.extend(group(0xd0 + code, which, &bytes(random, len)));
            }
            7 | 8 => {
                let edges = [[1200, 4800], [5400, 9000]];
                let columns = columns(random.of(&[0, 0x40, 0x80]), &edges);
                let table = define_table(Defined { columns: &[(2000, 0, 0); 2], ..Defined::default() });
                let any = cell(random.of(&[0, 1, 200]));
                out.extend(random.of(&[
                    text![columns, COLUMNS_ON],
                    text![table, row(0, &[0; 2]), cell(0), "a", cell(1)],
                    row(0, &[0; 2]),
                    any,
                    table_off(),
                ]));
            }
            _ => {
                let (code, which, from) = random.of(&KNOWN);
                let len = if from > 0 { from } else { random.of(&[1, 2, 6, 11, 31, 200, 243]) };
                let mut data = bytes(random, len);
                if (code, random.below(3)) == (0xda, 0) {
                    data[48] = random.of(&[8, 16, 128]);
                }
                if from > 0 && depth < 4 {
                    data.extend(random_text(random, depth + 1));
                }
                if random.one_in(8) {
                    data.truncate(random.below(data.len()));
                }
                data.truncate(MOST_DATA);
                out.extend(group(code, which, &data));
            }
        }
    }
    out
}

fn version(seed: u64) -> Version {
    if seed.is_multiple_of(2) { Version::V50 } else { Version::V51 }
}

#[test]
fn random_bytes() {
    for seed in seeds(2000) {
        let mut random = Random::new(seed);
        let len = random.below(1500);
        let text = bytes(&mut random, len);
        open_any(&file(Vec::new(), &[], text, version(seed)), &format!("seed {seed}"));
    }
}

#[test]
fn random_codes() {
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let kinds = [1, 2, 3, 7, 12, 15, 256];
        let packets = (0..random.below(5)).map(|_| {
            let kind = random.of(&kinds);
            let len = random.below(400);
            let data = if kind == 3 { random_text(&mut random, 1) } else { bytes(&mut random, len) };
            packet(kind, data)
        });
        let packets: Vec<Packet<'static>> = packets.collect();
        let text = random_text(&mut random, 0);
        open_any(&file(packets, &[b"picture"], text, version(seed)), &format!("seed {seed}"));
    }
}

#[test]
fn damaged_files() {
    let whole = [Version::V50, Version::V51].map(everything);
    let pieces: Vec<Vec<u8>> = vec![
        vec![0xff; 4],
        vec![0; 8],
        text![HPG],
        text![COLUMNS_ON],
        text![COLUMNS_OFF],
        row(0, &[0; 2]),
        cell(1),
        table_off(),
        indent(0, Some(0)),
        words(&[0xfffb, 5, 50, 16, 0]),
        words(&[8, 2, 0, 16, 0]),
    ];
    let pieces: Vec<&[u8]> = pieces.iter().map(|piece| &piece[..]).collect();
    for seed in seeds(6000) {
        let mut random = Random::new(seed);
        let data = damage(&mut random, &whole[(seed % 2) as usize], &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        open_any(&data, &format!("seed {seed}"));
    }
}

/// With less than it takes a file gives an error, and never a document with less in it.
#[test]
fn small_limits() {
    let mut files = [Version::V50, Version::V51].map(everything).to_vec();
    files
        .extend((0..30).map(|seed| file(vec![], &[], random_text(&mut Random::new(seed), 0), version(seed))));
    for (i, data) in files.iter().enumerate() {
        let whole = open(data, &Limits::default()).unwrap();
        let mut worked = [false; 3];
        for step in 0..60 {
            let less = 1u64 << (step / 3);
            let all = Limits::default();
            let limits = [
                Limits { memory: less + step, ..all },
                Limits { work: less + step, ..all },
                Limits { depth: step as u32, ..all },
            ];
            for (limits, worked) in limits.iter().zip(&mut worked) {
                match open(data, limits) {
                    Ok(document) => {
                        assert!(document == whole, "file {i} {limits:?}");
                        *worked = true;
                    }
                    Err(Error::Limit(_)) => assert!(!*worked, "file {i} {limits:?}"),
                    Err(e) => panic!("file {i} {limits:?}: {e}"),
                }
            }
        }
        assert_eq!(worked, [true; 3], "file {i}");
    }
}

/// Small files that would take very much, if not all of it were paid for.
#[test]
fn files_that_ask_for_much() {
    let limits = Limits { memory: 4 << 20, work: 1 << 26, depth: 60 };
    let is_too_much = |name: &str, packets: Vec<Packet<'static>>, text: Vec<u8>| {
        let data = file(packets, &[], text, Version::V51);
        let result = open(&data, &limits).map(|(document, _)| weigh(&document));
        assert!(matches!(result, Err(Error::Limit(_))), "{name}: {result:?}");
    };
    // A long header that every second page has not.
    let header = band(0, 1, 200, &vec![b'x'; 40_000]);
    let pages = text![suppress(4), "a", HPG, suppress(8), "a", HPG].repeat(200);
    is_too_much("header", vec![], text![header, pages]);
    // Columns without any text.
    let many = columns(0x40, &std::array::from_fn::<_, 24, _>(|i| [i as u16 * 100, i as u16 * 100 + 50]));
    is_too_much("columns", vec![], text![many, text![COLUMNS_ON, COLUMNS_OFF].repeat(5000)]);
    // Tab stops of each paragraph.
    let stops: Vec<_> = (0..40).map(|n| (1300 + 100 * n, 1)).collect();
    is_too_much("tabs", vec![], text![ruler(&stops, None, Version::V51), HRT.repeat(6000)]);
    // Texts in each other.
    let deep = (0..200).fold(b"a".to_vec(), |inside, _| footnote(0, &inside));
    let deep = (0..200).fold(deep, |inside, _| group(0xd8, 3, &inside));
    is_too_much("depth", vec![], deep);
}

/// The names of fonts are looked for in one list, and each may start wherever it wants.
#[test]
fn many_fonts_with_one_long_name() {
    let mut packets = font_packets(&vec![TIMES; 20_000], Version::V51);
    let names = vec![b'x'; 2_000_000];
    packets[0] = packet(7, names);
    for font in packets[1].data.to_mut().chunks_mut(86) {
        font[18..20].copy_from_slice(&[0, 0]);
    }
    open_any(&file(packets, &[], text!["a"], Version::V51), &"fonts");
}
