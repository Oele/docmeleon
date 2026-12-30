//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_prowrite::{File, open};
use docmeleon_testing::{Random, damage};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// What chunks are called, and how long most of them are.
const CHUNKS: [(&[u8; 4], usize); 25] = [
    (b"FONT", 10),
    (b"COLR", 8),
    (b"PSET", 14),
    (b"DOC ", 8),
    (b"SECT", 120),
    (b"HEAD", 6),
    (b"FOOT", 6),
    (b"PARA", 16),
    (b"PARA", 16),
    (b"PARA", 16),
    (b"TABS", 12),
    (b"PAGE", 0),
    (b"TEXT", 40),
    (b"TEXT", 40),
    (b"TEXT", 40),
    (b"TEXT", 0),
    (b"FSCC", 24),
    (b"FSCC", 24),
    (b"FSCC", 8),
    (b"PCTS", 2),
    (b"PINF", 14),
    (b"BODY", 30),
    (b"PINF", 14),
    (b"BODY", 30),
    (b"BMAP", 90),
];

/// Letters that mean something in a text.
const LETTERS: [u8; 12] = [b'a', b'b', b'z', b' ', b' ', b'\t', 0xe9, 0xa0, 0x80, 0x81, 0x82, 1];

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut inside = b"WORD".to_vec();
    let mut add = |name: &[u8; 4], data: &[u8]| {
        inside.extend(name);
        inside.extend((data.len() as u32).to_be_bytes());
        inside.extend(data);
        inside.resize(inside.len().next_multiple_of(2), 0);
    };
    add(b"FONT", b"\x01\0\0\x0btopaz\0");
    add(b"DOC ", &[0, 1, 0, 0, 0, 0, 0, 0]);
    for _ in 0..random.below(60) {
        let (name, len) = random.of(&CHUNKS);
        let letter = |random: &mut Random| random.of(&LETTERS);
        let small = |random: &mut Random| {
            if random.one_in(3) { random.below(256) as u8 } else { random.below(4) as u8 }
        };
        let data: Vec<u8> = match name {
            b"TEXT" => (0..random.below(len + 1)).map(|_| letter(random)).collect(),
            _ => (0..len).map(|_| small(random)).collect(),
        };
        add(name, &data);
    }
    [&b"FORM"[..], &(inside.len() as u32).to_be_bytes(), &inside].concat()
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] =
            [b"TEXT\0\0\0\x04", b"FORM", b"PARA\0\0\0\x10", b"FSCC\0\0\0\x08", b"\xff\xff", b"\0\0\0"];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
