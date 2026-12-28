//! Files of WordPerfect 4 with anything in their codes are read without harm.

mod any;

use docmeleon_core::{Error, Limits};
use docmeleon_testing::Random;
use docmeleon_wordperfect::four::{File, open};

use any::{bytes, open_any, seeds, weigh};

/// How long the codes are that have a length, without their first and last byte.
const FIXED: [(u8, usize); 41] = [
    (0xc0, 4),
    (0xc1, 2),
    (0xc2, 1),
    (0xc3, 3),
    (0xc4, 3),
    (0xc5, 4),
    (0xc6, 2),
    (0xc7, 4),
    (0xc8, 6),
    (0xc9, 40),
    (0xca, 1),
    (0xcb, 4),
    (0xcc, 2),
    (0xcd, 1),
    (0xce, 2),
    (0xcf, 1),
    (0xd0, 4),
    (0xd3, 2),
    (0xd4, 2),
    (0xd5, 2),
    (0xd6, 4),
    (0xd8, 2),
    (0xd9, 2),
    (0xda, 2),
    (0xdb, 2),
    (0xdd, 22),
    (0xde, 2),
    (0xe0, 2),
    (0xe1, 1),
    (0xe3, 148),
    (0xe4, 4),
    (0xe5, 21),
    (0xe6, 9),
    (0xe7, 1),
    (0xec, 2),
    (0xee, 42),
    (0xef, 16),
    (0xf0, 4),
    (0xf1, 104),
    (0xf3, 98),
    (0xf6, 3),
];

/// The codes that are likely to do something with each other.
const SINGLE: [u8; 24] = [
    9, 10, 10, 11, 12, 13, 2, 0x0e, 0x83, 0x84, 0x87, 0x88, 0x8c, 0x8d, 0x94, 0x95, 0x99, 0x9c, 0x9d, 0xa9,
    0xaf, 0xbc, 0xbe, 0xbf,
];

fn random_text(random: &mut Random, depth: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..random.below(if depth == 0 { 60 } else { 12 }) {
        match random.below(10) {
            0..=3 => out.extend_from_slice(&b"some words and more, 1.50"[random.below(20)..]),
            4..=5 => out.push(random.of(&SINGLE)),
            6 => out.push(0x7f + random.below(0x41) as u8),
            7..=8 => {
                let (code, len) = random.of(&FIXED);
                let data = bytes(random, len);
                out.extend([&[code][..], &data, &[code]].concat());
            }
            _ if depth < 3 => {
                let mut text = random_text(random, depth + 1);
                let code = random.of(&[0xd1, 0xd1, 0xe2, 0xe2, 0xd2, 0xf2, 0xea, 0xdf]);
                // A code in it that is as the one around it would end that.
                text.retain(|&byte| byte != code && byte != 0xff);
                let kind = random.below(16) as u8;
                let around: (&[u8], &[u8]) = match code {
                    0xd1 => (&[0, 0, 0xff, 0xff, 10, 74], &[0xff, 4, kind]),
                    0xe2 => (&[kind & 3, 0, 1, 0, 1, 0, 1, 1, 0xff, 10, 74], &[]),
                    0xd2 => (&[1, 2, 0xff, 10, 74], &[]),
                    0xf2 => (&[kind & 1, 0, 1, 0], &[]),
                    0xea => (&[], &[0]),
                    _ => (&[], &[]),
                };
                out.extend([&[code][..], around.0, &text, around.1, &[code]].concat());
            }
            _ => {}
        }
    }
    out
}

#[test]
fn random_codes() {
    let mut opened = 0;
    let count = seeds(4000);
    let all = count.end - count.start;
    for seed in count {
        let data = random_text(&mut Random::new(seed), 0);
        if let Ok(file) = File::parse(&data) {
            assert_eq!(file.to_bytes(), data, "seed {seed}");
            open_any(open, &data, &format!("seed {seed}"));
            opened += 1;
        }
    }
    assert!(opened * 4 > all, "{opened} of {all}");
}

#[test]
fn small_limits() {
    let files = (0..200).map(|seed| random_text(&mut Random::new(seed), 0));
    let files: Vec<_> = files.filter(|data| File::parse(data).is_ok()).take(40).collect();
    any::small_limits(open, &files);
}

/// Small files that would take very much, if not all of it were paid for.
#[test]
fn files_that_ask_for_much() {
    let limits = Limits { memory: 4 << 20, work: 1 << 26, depth: 60 };
    // Columns that start and end, each of them a row of cells.
    let mut columns = vec![0xf3];
    columns.resize(50, 0);
    columns.push(0x80 | 24);
    columns.extend((0..24).flat_map(|n| [n * 4, n * 4 + 2]));
    columns.push(0xf3);
    let columns = [&columns[..], &b"\x87\x88".repeat(5000)].concat();
    // A long header that every second page has not.
    let header = [&b"\xd1\0\0\xff\xff\x0a\x4a"[..], &[b'x'; 40_000], b"\xff\x04\x04\xd1"].concat();
    let pages = [&header[..], &b"\xcf\x10\xcfa\x0c\xcf\x20\xcfa\x0c".repeat(200)].concat();
    // Tab stops of each paragraph.
    let mut stops = vec![0xf1];
    stops.resize(53, 0);
    stops.extend([0x55; 32]);
    stops.resize(105, 0);
    stops.push(0xf1);
    let stops = [&stops[..], &b"\n".repeat(6000)].concat();
    for (name, data) in [("columns", columns), ("header", pages), ("stops", stops)] {
        let result = open(&data, &limits).map(|(document, _)| weigh(&document));
        assert!(matches!(result, Err(Error::Limit(_))), "{name}: {result:?}");
    }
}
