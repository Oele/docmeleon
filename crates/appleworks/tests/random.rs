//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_appleworks::{File, open};
use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use made::{Part, file_with, line, option, tabs};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Pieces that mean something in a line.
const PIECES: [&[u8]; 16] = [
    b"word ",
    b"a",
    b"\x01bold\x02",
    b"\x01",
    b"\x07",
    b"\x08",
    b"\x03",
    b"\x05x\x06",
    b"Page \x09",
    b"\x0b",
    b"\x0c<NAME>",
    b"\x0e\x0f",
    b"\x16\x17\x17",
    b"\xc7\xd3\xda",
    b"\x81\xe1",
    b"\x10",
];

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut parts = Vec::new();
    for _ in 0..random.below(60) {
        let mut text = Vec::new();
        for _ in 0..random.below(12) {
            text.extend(random.of(&PIECES));
        }
        let kind = 0xd4 + random.below(0x2b) as u8;
        let part = match random.below(10) {
            0..3 => line(&text),
            3 | 4 => Part::Open(text),
            5 => Part::Return,
            6 => Part::Ruler(tabs(random.of(b"<^>.|="))),
            7 => option(kind),
            8 => Part::Option(kind, random.number() as u8),
            // Headers and footers, with and without an end.
            _ => {
                parts.push(option(random.of(&[0xec, 0xed])));
                parts.extend((0..random.below(3)).map(|_| line(&text)));
                option(random.of(&[0xd5, 0xd6, 0xe9]))
            }
        };
        parts.push(part);
    }
    let kind = random.of(b"<|");
    file_with(&tabs(kind), random.one_in(2), random.below(20) as u8, &parts)
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 8] = [
            &[0, 0xd0],
            &[0, 0xe9],
            &[0, 0xec],
            &[0, 0xd5],
            &[255, 0xe2],
            &[0xff; 2],
            &[4, 0, 0, 0x82, b'h', b'i'],
            &[80, 0, 0xff, 79],
        ];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
