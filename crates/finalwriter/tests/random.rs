//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_finalwriter::{File, open};
use docmeleon_testing::{Random, damage};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// What chunks are called, and how long most of them are.
const CHUNKS: [(&[u8; 4], usize); 26] = [
    (b"FDTA", 144),
    (b"SWCL", 320),
    (b"PAGE", 34),
    (b"PAG3", 112),
    (b"SEC1", 288),
    (b"PASD", 278),
    (b"GINF", 422),
    (b"GINF", 422),
    (b"FORM", 40),
    (b"TXOB", 190),
    (b"SHD1", 80),
    (b"TBDY", 2),
    (b"RMST", 2),
    (b"LMST", 2),
    (b"RULE", 24),
    (b"RULE", 24),
    (b"RULE", 24),
    (b"TABS", 8),
    (b"TABS", 8),
    (b"ATTR", 22),
    (b"ATTR", 22),
    (b"ATTR", 22),
    (b"CHRS", 40),
    (b"CHRS", 40),
    (b"CHRS", 40),
    (b"CHRS", 0),
];

/// Letters that mean something in a text.
const LETTERS: [u8; 12] = [b'a', b'b', b'z', b' ', b' ', b'\t', 0xe9, 0xa0, 0x90, b'#', b'1', 1];

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut inside = b"SWRT".to_vec();
    let mut add = |name: &[u8; 4], data: &[u8]| {
        inside.extend(name);
        inside.extend((data.len() as u32).to_be_bytes());
        inside.extend(data);
        inside.resize(inside.len().next_multiple_of(2), 0);
    };
    add(b"FDTA", &[&b"SoftSans_Bold"[..], &[0; 131]].concat());
    for _ in 0..random.below(80) {
        let (name, len) = random.of(&CHUNKS);
        let small = |random: &mut Random| {
            if random.one_in(3) { random.below(256) as u8 } else { random.below(4) as u8 }
        };
        let mut data: Vec<u8> = match name {
            b"CHRS" => (0..random.below(len + 1)).map(|_| random.of(&LETTERS)).collect(),
            _ => (0..len).map(|_| small(random)).collect(),
        };
        match name {
            // Many objects are pictures.
            b"GINF" if random.one_in(2) => data[4..8].copy_from_slice(&[0, 0, 0, 0x80]),
            b"FORM" => data[..4].copy_from_slice(b"ILBM"),
            _ => {}
        }
        // Most lengths of texts are right, or more than there is.
        if name == b"ATTR" && !random.one_in(8) {
            data[..4].copy_from_slice(&[0, 0, 1, 0]);
        }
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
            [b"CHRS\0\0\0\x04", b"FORM", b"RULE\0\0\0\x18", b"ATTR\0\0\0\x16", b"\xff\xff", b"\0\0\0"];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
