//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use docmeleon_wordworth::{File, open};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// What chunks are called, and how long most of them are.
const CHUNKS: [(&[u8; 4], usize); 31] = [
    (b"WFNT", 14),
    (b"WKCO", 26),
    (b"WDOC", 54),
    (b"WINF", 184),
    (b"WSTY", 130),
    (b"WSTT", 12),
    (b"WPAR", 36),
    (b"WPAR", 36),
    (b"WPAR", 28),
    (b"WTAB", 18),
    (b"WTXT", 40),
    (b"WTXT", 40),
    (b"WTXT", 40),
    (b"WTXT", 0),
    (b"WFSC", 24),
    (b"WFSC", 12),
    (b"WSPC", 6),
    (b"WPAG", 0),
    (b"WCBK", 0),
    (b"WHED", 6),
    (b"WFOT", 6),
    (b"WLNK", 32),
    (b"WPIC", 170),
    (b"BODY", 20),
    (b"SIZE", 12),
    (b"CLDA", 8),
    (b"WOWO", 81),
    (b"TABL", 75),
    (b"PTXT", 90),
    (b"LINE", 84),
    (b"PICT", 90),
];

/// The forms in a form.
const FORMS: [&[u8; 4]; 14] = [
    b"GTID", b"GTID", b"GTMP", b"GTIP", b"GTIP", b"OBJF", b"WOWO", b"WOWO", b"OA09", b"AXES", b"RHED",
    b"CHED", b"CELS", b"CELL",
];

/// Which form a form has in it, most of the time.
fn inside(name: &[u8; 4], random: &mut Random) -> &'static [u8; 4] {
    match name {
        b"WOWO" => b"GTID",
        b"GTID" => random.of(&[b"GTMP", b"GTIP", b"GTIP"]),
        b"GTMP" | b"GTIP" | b"OBJF" => random.of(&[b"WOWO", b"OA09", b"OBJF"]),
        b"OA09" => random.of(&[b"AXES", b"CELS"]),
        b"AXES" => random.of(&[b"RHED", b"CHED"]),
        b"CELS" => b"CELL",
        b"CELL" => b"WRDY",
        b"WRDY" => b"WOWO",
        _ => random.of(&FORMS),
    }
}

/// Letters that mean something in a text.
const LETTERS: [u8; 14] = [b'a', b'b', b'z', b' ', b' ', b'\t', 0x0f, 0xe9, 0xa0, 1, 2, 3, 5, 0x80];

fn add(name: &[u8; 4], data: &[u8], out: &mut Vec<u8>) {
    out.extend(name);
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    out.resize(out.len().next_multiple_of(2), 0);
}

/// A form with some of everything.
fn form(name: &[u8; 4], depth: usize, random: &mut Random) -> Vec<u8> {
    let mut out = name.to_vec();
    for _ in 0..random.below(if depth == 0 { 40 } else { 9 }) {
        if depth < 9 && random.one_in(4) {
            let name = if random.one_in(8) { random.of(&FORMS) } else { inside(name, random) };
            let head: Option<(&[u8; 4], usize)> = match name {
                b"WOWO" => Some((b"WOWO", 81)),
                b"OA09" => Some((b"TABL", 75)),
                _ => None,
            };
            if let Some((name, len)) = head {
                let data = numbers(len, random);
                add(name, &data, &mut out);
            }
            let inner = form(name, depth + 1, random);
            add(b"FORM", &inner, &mut out);
        } else {
            let (name, len) = random.of(&CHUNKS);
            let data = match name {
                b"WTXT" => (0..random.below(len + 1)).map(|_| random.of(&LETTERS)).collect(),
                _ => numbers(len, random),
            };
            add(name, &data, &mut out);
        }
    }
    out
}

/// Bytes of which most are small.
fn numbers(len: usize, random: &mut Random) -> Vec<u8> {
    let mut small = || if random.one_in(5) { random.below(256) as u8 } else { random.below(4) as u8 };
    (0..len).map(|at| if at % 4 == 2 || at % 4 == 3 { small() } else { small() / 3 }).collect()
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let inner = form(b"WOWO", 0, &mut random);
        let mut file = Vec::new();
        add(b"FORM", &inner, &mut file);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 7] = [
            b"WTXT\0\0\0\x04",
            b"FORM\0\0\0\x20WOWO",
            b"WPAR\0\0\0\x24",
            b"WFSC\0\0\0\x0c",
            b"FORM\0\0\x01\0GTID",
            b"\xff\xff",
            b"\0\0\0",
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
