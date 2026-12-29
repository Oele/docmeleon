//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_dca::{File, open};
use docmeleon_testing::{Random, damage};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Pieces that mean something in a text. A longer code is without its length.
const PIECES: [&[u8]; 58] = [
    b"\xa6\x96\x99\x84",
    b"\x81",
    b"\x93\x96\x95\x87\x85\x99",
    b"\x40",
    b"\x40",
    b"\x40\x40\x40\x40\x40",
    b"\x60",
    b"\xca",
    b"\x6d\x6d",
    b"\x15",
    b"\x15",
    b"\x15",
    b"\x06",
    b"\x06",
    b"\x05",
    b"\x39",
    b"\x16",
    b"\x16\x16\x16",
    b"\x1a",
    b"\x36",
    b"\x23",
    b"\x09",
    b"\x38",
    b"\x25",
    b"\x25\x0d",
    b"\x0c",
    b"\x3a",
    b"\x3f",
    b"\x2f",
    b"\x2b\xd1\x8a",
    b"\x2b\xd1\x8e",
    b"\x2b\xd1\x01\x00\x00\x01\x00",
    b"\x2b\xd1\x05\x00\xf5\x01\x20\x01",
    b"\x2b\xd1\x05\x04\x1b\x00\x42\x03",
    b"\x2b\xd1\x15\x01\x03\xb5",
    b"\x2b\xd1\x75\x04\x01\xff\x02",
    b"\x2b\xd2\x01\x00\x00\x00\x00\x06\x01\x00\x0b\x03\x00\x15\x04\x00\x1f\x05\x00\x22",
    b"\x2b\xd4\x02",
    b"\x2b\xd4\x04",
    b"\x2b\xd4\x05\x00\x00\x00\x0b\x00\x90\x01\x01\x51\x01\x00\x05\xa0\x16\x80\x00\xf0\x03\x01\x00\x04\x00\x64\x02\x04",
    b"\x2b\xd4\x0a\x02\x01",
    b"\x2b\xd4\x0b\x03",
    b"\x2b\xd4\x0b\x04\x00\x20",
    b"\x2b\xd4\x0e",
    b"\x2b\xd4\x0f\x01",
    b"\x2b\xd4\x47",
    b"\x2b\xd4\x62",
    b"\x2b\xd3\x12\xc1\xc2",
    b"\x2b\xd8\x50\x03\x02\x02\x04\x03\x01\xb0",
    b"\x2b\xd8\x50\x03\x02\x01",
    b"\x2b\xd8\x51",
    b"\x2b\xd8\x6a\x80\x01",
    b"\x2b\xd8\x6a\x00\xf0",
    b"\x2b\xd8\x6e\xf0",
    b"\x2b\xd8\x97\x00\x03",
    b"\x2b\xd9\x85\x0e\x08\x2b\xd9\x0a\x82\x08\x04\xf9\xf0\xf0\xf0\xf0\xf0",
    b"\x2b\xd9\x87\x03\x03\x01\x03\x06\x4b",
    b"\x2b\xd9\x88\x03\x03\x01\x03\x04\x01",
];

fn field(kind: u16, content: &[u8]) -> Vec<u8> {
    let length = (content.len() + 5) as u16;
    [&length.to_be_bytes()[..], &kind.to_be_bytes(), &[0], content].concat()
}

fn text(random: &mut Random, most: usize) -> Vec<u8> {
    let mut data = Vec::new();
    for _ in 0..random.below(most) {
        match random.of(&PIECES) {
            [0x2b, class, rest @ ..] => {
                data.extend([0x2b, *class, rest.len() as u8 + 1]);
                data.extend(rest);
            }
            piece => data.extend(piece),
        }
    }
    data
}

fn format(random: &mut Random, kind: u16) -> Vec<u8> {
    let mut parts = Vec::new();
    if !random.one_in(4) {
        parts.extend(field(0xe507, b"\0\0\0\0\x2f\xd0\x3d\xe0\x06\x90\x04\xb0\x38\x40"));
    }
    if random.one_in(3) {
        parts.extend(field(0xe508, &[0, random.below(9) as u8, 0, 1, random.below(2) as u8]));
    }
    if !random.one_in(4) {
        let mut lines =
            *b"\0\0\0\x0b\0\x90\x01\x01\x51\x01\0\x05\xa0\x16\x80\0\xf0\x02\x01\0\x04\0\x64\x01\x04";
        lines[17] = random.below(6) as u8;
        lines[18] = random.below(2) as u8;
        lines[23] = random.below(6) as u8;
        parts.extend(field(0xe601, &lines));
    }
    if !random.one_in(4) {
        parts.extend(field(0xe602, b"\0\0\0\0\x06\x01\0\x0b\x03\0\x15\x04\0\x1f"));
    }
    field(kind, &parts)
}

fn bands(random: &mut Random) -> Vec<u8> {
    let mut data = Vec::new();
    for (place, first) in [(0xe501, 0xe801), (0xe504, 0xe804)] {
        if random.one_in(2) {
            data.extend(field(place, &[random.below(2) as u8, 1, 0x68]));
            for _ in 0..random.below(4) {
                let text = text(random, 9);
                data.extend(field(first + random.below(3) as u16, &text));
            }
        }
    }
    data
}

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let about = b"\x01\x51\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x02\xff\xff\xf9\xf0\xf0\xf0\xf0\xf0\0";
    let mut data = [field(0xe103, b""), field(0xe205, about), field(0xe103, b"")].concat();
    for kind in [0xe201, 0xe202] {
        data.extend(format(random, kind));
        data.extend(bands(random));
    }
    for unit in 0..random.below(7) {
        let first = if random.one_in(3) { 0xf9 } else { 0xf0 };
        data.extend(field(0xe104, &[first, 0xf0, 0xf0, 0xf0, 0xf0, 0xf0 + unit as u8]));
        match random.below(8) {
            0 => {
                data.extend(format(random, 0xe204));
                data.extend(bands(random));
            }
            kind @ 1..=3 => data.extend(field(0xe300 + kind as u16, b"")),
            _ => {}
        }
        for _ in 0..random.below(3) {
            let text = text(random, 80);
            data.extend(field(0xe807, &text));
        }
    }
    [data, field(0xe106, b""), field(0xe807, b"\x0c")].concat()
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 9] = [
            b"\0\x05\xe1\x04\0",
            b"\xff\xff",
            b"\0\0",
            b"\x2b\xd4\x02",
            b"\x2b\xd8\xff\x50",
            b"\x15",
            b"\x16",
            b"\x0c",
            b"\x06",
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
