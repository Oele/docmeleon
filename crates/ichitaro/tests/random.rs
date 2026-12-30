//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_ichitaro::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::old::{FRAMES, LOOKS, RUNS, SETTINGS, TEXT};
use made::{longs, new, old};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const LIMITS: Limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };

/// Reads a file that is right, and then what comes of damage to it.
fn harm(random: &mut Random, seed: u64, file: &[u8], pieces: &[&[u8]]) {
    open(file, &LIMITS).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    let data = damage(random, file, pieces);
    let Ok(parsed) = File::parse(&data) else { return };
    assert_eq!(parsed.to_bytes(), data, "seed {seed}");
    match open(&data, &LIMITS) {
        Ok(_) | Err(Error::Limit(_)) => {}
        Err(e) => panic!("seed {seed}: {e}"),
    }
}

const PIECES: [&[u8]; 22] = [
    b"word ",
    b"\x88\xea\x91\xbe",
    b"\t",
    b"\xfe\x41",
    b"\xfe\x42",
    b"\xfe\x46",
    b"\xfe\x49",
    b"\xfd\x25\xfd\x2c\xfd\x2c\xfd\x29\xfe\x46",
    b"\xfd\x23a \xfd\x23\xfe\x46",
    b"\xfd\x27\xfd\x2c\xfd\x2c\xfd\x2b\xfe\x46",
    b"\xfd\x26\xfd\x2c\xfd\x2c\xfd\x2a\xfe\x46",
    b"\xfd\x83\xfd\x8c\xfd\xff",
    b"\x11\x01\x00f",
    b"\x12\xc8\x80s",
    b"\x12\x11\x01p",
    b"\x1c\xf5\x4b",
    b"\x86\xa2\x86\xa4",
    b"\x1f\x00\x07\x00\x05\x02\xff\x01",
    b"\x1f\x00\x0a\x00\x02\x05\x24\x2c\x2d\x2c\x28",
    b"\x1f\x00\x09\x00\x04\x04\x00\x07\x90\x81",
    b"\x1e\x05\x1e\x00\x02\x00\x0e\x00\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01\x00\0\0",
    b"\x1e\x04\x1c\x00\x02\x00\x07\x00\x08\x07\0\0\x1e\x80\x10\x00\x02\x00\0\0\0\0\0\0wide",
];

fn some_text(random: &mut Random) -> Vec<u8> {
    (0..random.below(30)).flat_map(|_| random.of(&PIECES).to_vec()).collect()
}

fn older(random: &mut Random) -> Vec<u8> {
    let names: [(u16, &[u8]); 2] = [(1, b"\x82l\x82r"), (2, b"Font")];
    let settings = [old::settings(), old::fonts(&names, 1)].concat();
    let some = |random: &mut Random, count: usize| -> Vec<u32> {
        (0..count).map(|_| random.number() as u32 & random.number() as u32).collect()
    };
    let count = random.below(20);
    let looks = longs(&some(random, count));
    let lengths = longs(&(0..count).map(|_| random.below(9) as u32).collect::<Vec<_>>());
    let notes = old::record(0x4022, &[vec![0; 4], some_text(random)].concat());
    let version = 1 + random.below(3) as u8;
    // The first word of the looks of versions 3 and 4 is always nought.
    let looks = if version == 1 { [vec![0; 2], looks].concat() } else { looks };
    let settings = if version == 1 { vec![0; 80] } else { settings };
    let mut parts = vec![(SETTINGS, settings), (LOOKS, looks), (TEXT, some_text(random))];
    if version > 1 {
        parts.extend([(RUNS, lengths), (FRAMES, notes)]);
    }
    old::file(version, b"title", &parts)
}

#[test]
fn damaged_older_files() {
    let pieces: [&[u8]; 6] = [&[0xff; 4], &[0; 4], &[0xfd, 0x2c], &[0xfe, 0x46], &[0x1e, 4], &[0x1f, 0]];
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let file = older(&mut random);
        harm(&mut random, seed, &file, &pieces);
    }
}

fn some_units(random: &mut Random) -> Vec<u16> {
    let mut own = Vec::new();
    for _ in 0..random.below(20) {
        own.extend(match random.below(12) {
            0 => new::units("word "),
            1 => new::units("\n"),
            2 => new::units("\t\u{29e3d}\u{c}"),
            3 => new::before(&[(0x24, &[random.below(4) as u16, 0]), (0x20, &[0, 0, 0x8100, 0])]),
            4 => new::before(&[(0x26, &[0, random.below(9) as u16, 0, 1, 0])]),
            5 => [new::before(&[(0x8f, &[9, 11, 0, 8, 6, 11, 0])]), new::mark(0x30, &[0, 1, 7], false)]
                .concat(),
            6 => [new::before(&[(0x90, &[3, 4, 7, 4, 3])]), vec![0x0a, 0x0e]].concat(),
            7 => new::units("a\n\u{e}"),
            8 => new::field(0x48, &[(0, "here"), (2, "there")]),
            9 => new::field(random.below(0x50) as u16, &[(0, "1"), (1, "%P")]),
            10 => new::mark(random.below(0x40) as u16, &[0, 1], random.one_in(2)),
            _ => new::UNTIL.to_vec(),
        });
    }
    own
}

fn newer(random: &mut Random) -> Vec<u8> {
    let changes: [new::Change<'_>; 3] =
        [(0, &[(3, &[0, 8]), (1, &[0, 2])]), (7, &[(0x14, &[0x84, 0, 0x0c, 0x10])]), (30, &[(4, &[50])])];
    let count = random.below(4);
    let mut some = || new::text(&some_units(random), &changes[..count]);
    let texts = [some(), some(), some()];
    let own = |number: usize| new::blocks(&[(0, texts[0].clone()), (1, texts[number].clone())]);
    new::file(&[
        ("DocumentText", new::blocks(&[(0, texts[0].clone())])),
        ("Header", own(1)),
        ("LayoutBoxText", own(2)),
        ("Font", new::fonts(&[(7, "One", 400, false), (8, "Two", 700, true)])),
        ("\u{5}SummaryInformation", new::info(&[(2, b"title")])),
        ("EmbedItems/Embedding 1/Contents", new::picture(b"A.GIF", b"GIF89a\x01\0\x01\0")),
        ("EmbedItems/EmbeddingInfo", new::sizes(&[(1, [2000, 1000])])),
    ])
}

#[test]
fn damaged_newer_files() {
    let pieces: [&[u8]; 6] = [&[0xff; 4], &[0; 4], &[0, 0x1c], &[0, 0x1d], &[0xfe, 3], &[0, 0x0a]];
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let file = newer(&mut random);
        harm(&mut random, seed, &file, &pieces);
    }
}
