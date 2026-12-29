//! Files of WordPerfect for the Macintosh with anything in their codes are read without harm.

mod any;
mod mac_made;

use docmeleon_core::{Error, Limits};
use docmeleon_testing::Random;
use docmeleon_wordperfect::mac::{File, open};

use any::{bytes, open_any, seeds, weigh};
use mac_made::*;

/// The groups that are read, and about how long their data are.
const GROUPS: [(u8, &[u8], usize); 14] = [
    (0xd0, &[0, 1, 2, 4, 5, 6, 7, 8, 9, 12, 13, 14], 18),
    (0xd1, &[0, 1, 2, 3, 4], 22),
    (0xd2, &[1, 2, 3], 48),
    (0xd3, &[0, 1, 3, 4, 5, 12], 10),
    (0xd7, &[0, 3, 7, 8], 9),
    (0xd8, &[0, 1, 4, 6, 7], 16),
    (0xd9, &[1, 2, 3], 12),
    (0xdb, &[0, 1, 2, 3], 12),
    (0xdc, &[0, 2, 2, 3, 7, 8, 12, 14, 16, 22, 22, 24, 26], 0),
    (0xde, &[0, 1], 8),
    (0xdf, &[0, 1, 2, 3], 80),
    (0xe2, &[2, 3, 5, 8, 11, 13, 15], 7),
    (0xe3, &[0, 4], 6),
    (0xff, &[0], 3),
];

/// Measures as they are in files, and at times others.
fn points(random: &mut Random) -> i32 {
    if random.below(8) == 0 { random.number() as i16 as i32 } else { random.below(40) as i32 * 9 - 36 }
}

fn random_text(random: &mut Random, depth: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..random.below(if depth == 0 { 60 } else { 12 }) {
        let by = points(random);
        let some = random.below(256) as u8;
        out.extend(match random.below(17) {
            0..=3 => b"some words and more, 1.50"[random.below(20)..].to_vec(),
            4 => vec![random.of(&[0x80, 0x81, 0x82, 0x90, 0x91, 0x96, 0x97, 0xa0, 0, 0xff])],
            5 => sign(some, random.of(&[0, 1, 4, 8, 0xff]), some >> 2),
            6 => tab2(some % 5, some >> 2, by),
            7 => indent(some & 1, by),
            8 => vec![0xc3, some % 20, some & 0x80 | 1, 0xc3],
            9 => change(some & 3, some >> 6),
            10..=12 => {
                let (code, which, len) = random.of(&GROUPS);
                let which = random.of(which);
                group(code, which, &bytes(random, len))
            }
            13 => {
                let columns: Vec<i32> = (0..=some % 4).map(|_| points(random)).collect();
                table(some >> 5, &columns)
            }
            14 if depth < 3 => {
                let text = random_text(random, depth + 1);
                let len = (text.len() as u16).to_be_bytes();
                let content = [&len[..], &text].concat();
                a_box(
                    some % 7,
                    some >> 6,
                    some & 1,
                    [by, by],
                    if some & 8 != 0 { &text } else { b"" },
                    &content,
                )
            }
            15 if depth < 3 => {
                let text = random_text(random, depth + 1);
                let len = (text.len() as u16).to_be_bytes();
                let head = [&[0; 14][..], &[0, 0, some & 3], &longs(&[by]), &len].concat();
                group(0xd5, some >> 6, &[&head[..], &text].concat())
            }
            16 if depth < 3 => {
                let text = random_text(random, depth + 1);
                group(0xd6, some & 1, &[&[0; 5][..], &end(19), &group(0xd8, 7, b""), &text].concat())
            }
            _ => Vec::new(),
        });
    }
    out
}

fn random_file(seed: u64) -> Vec<u8> {
    let mut random = Random::new(seed);
    let text = random_text(&mut random, 0);
    if random.below(2) == 0 {
        return file(&text);
    }
    let record = bytes(&mut random, 120);
    let picture = [&[0, 40, 0, 0, 0, 0, 0, 9, 0, 9, 0, 0x11, 2, 0xff][..], &[0; 24]].concat();
    file_with(&[(b"PtPt", 1, &record), (b"PICT", 1, &picture), (b"WBOX", 0, b"\xffWPC")], &text)
}

#[test]
fn random_codes() {
    for seed in seeds(4000) {
        let data = random_file(seed);
        assert_eq!(File::parse(&data).unwrap().to_bytes(), data, "seed {seed}");
        open_any(open, &data, &format!("seed {seed}"));
    }
}

/// Whole files of which some bytes are others.
#[test]
fn damaged_files() {
    for seed in seeds(4000) {
        let mut data = random_file(seed);
        let mut random = Random::new(!seed);
        for _ in 0..=random.below(6) {
            // The head stays as it is, but for the place of the text.
            let at = random.below(data.len());
            if !matches!(at, 0..4 | 8..14) {
                data[at] = random.number() as u8;
            }
        }
        let end = if random.below(4) == 0 { 16 + random.below(data.len() - 15) } else { data.len() };
        open_any(open, &data[..end], &format!("seed {seed}"));
    }
}

#[test]
fn small_limits() {
    let files: Vec<_> = (0..40).map(random_file).collect();
    any::small_limits(open, &files);
}

/// Small files that would take very much, if not all of it were paid for.
#[test]
fn files_that_ask_for_much() {
    let limits = Limits { memory: 4 << 20, work: 1 << 26, depth: 60 };
    // Tables with many columns, of which there are many rows.
    let row = [&group(0xe2, 2, &[0, 0, 0xff, 0xff])[..], &end(22)].concat().repeat(200);
    let rows = [table(0, &[9; 200]), row, end(24).repeat(2000)].concat();
    // A long header on every second page.
    let header = |pages: u8| {
        let text = [b'x'; 40_000];
        let head = [&[0; 16][..], &[pages], &longs(&[20]), &(text.len() as u16).to_be_bytes()].concat();
        group(0xd5, 0, &[&head[..], &text].concat())
    };
    let new_margins = |n: i32| group(0xd0, 1, &longs(&[72, 72, 72 + n % 2, 72]));
    let pages = (0..400).flat_map(|n| [&new_margins(n)[..], b"a", &end(7)].concat());
    let columns = [&[0, 1, 2][..], &[0x80, 0], &longs(&[36]), &[0x80, 0]].concat();
    let sections = (0..400).flat_map(|n| {
        let columns = group(0xd2, 1, if n % 2 == 0 { &columns } else { &[1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0] });
        [&columns[..], b"a", &end(2)].concat()
    });
    let sections = [header(3), pages.collect(), sections.collect()].concat();
    // Tab stops of each paragraph.
    let stops = [&[0, 0xff, 0][..], &[0], &longs(&[1]), &[0x80], &longs(&[2]), &[0xff]].concat();
    let stops = [group(0xd0, 4, &stops), end(2).repeat(6000)].concat();
    // Text that was taken out, in many small pieces.
    let changes: Vec<u8> = (0..60_000)
        .flat_map(|n: u32| {
            let [_, a, b, c] = n.to_be_bytes();
            vec![0xcd, 1, 0, 0, 0, a, b, c, 0xcd]
        })
        .collect();
    for (name, text) in [("rows", rows), ("sections", sections), ("stops", stops), ("changes", changes)] {
        let result = open(&file(&text), &limits).map(|(document, _)| weigh(&document));
        assert!(matches!(result, Err(Error::Limit(_))), "{name}: {result:?}");
    }
}
