//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_framework::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{Cell, Content, EARLY, FRAMES, Frame, GRAPH, LATER, OUTLINE, TEXT, file, number, ruler, string};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 18] = [
    b"word ",
    b"a",
    b"\t",
    b"\r",
    b"\x0c",
    b"\xfe\xff",
    b"\x81\x1b",
    b"\0\x05\x01\0",
    b"\0\x05\xb6\0",
    b"\0\x85\x01\0",
    b"\0\x43\x01\x01\0",
    b"\0\x44\x02\x01\0",
    b"\0\x08\x01\0",
    b"\0\x0ecode\0",
    b"\0\x0f\x03\0",
    b"<page>",
    b"<return><",
    b"\0",
];

fn some_text(random: &mut Random, version: u16) -> Vec<u8> {
    let mut text = Vec::new();
    for _ in 0..random.below(9) {
        if random.one_in(5) {
            text.extend(some_ruler(random, version));
        } else {
            text.extend(random.of(&PIECES));
        }
    }
    text
}

fn some_ruler(random: &mut Random, version: u16) -> Vec<u8> {
    let left = random.of(&[0, 1, 5, 0x81, 127, 255]);
    let right = random.of(&[0, 1, 5, 65, 80, 254, 255]);
    ruler(version, left, right, random.number() as u8, random.of(&[0, 1, 5, 8, 255]))
}

fn some_frame(random: &mut Random, version: u16, depth: usize) -> Frame {
    const VALUES: [u16; 8] = [0, 1, 5, 40, 66, 70, 132, u16::MAX];
    let options = (0..random.below(5) * random.below(2)).map(|_| {
        let key = random.below(32) as u16 * 2;
        if matches!(key, 14..=24 | 56..=60) {
            string(key, &some_text(random, version))
        } else {
            number(key, random.of(&VALUES))
        }
    });
    let options = options.collect();
    let (kind, content) = match random.below(6) {
        0..=3 if depth > 0 => {
            let frames = (0..random.below(4)).map(|_| some_frame(random, version, depth - 1)).collect();
            (random.of(&[OUTLINE, FRAMES, 0x13]), Content::Frames(frames))
        }
        4 => {
            let cell = |random: &mut Random| {
                let text = some_text(random, version);
                let formula = if random.one_in(4) { b"1+1".to_vec() } else { Vec::new() };
                Cell { is_number: random.one_in(2), text, formula, edge: random.below(4) as u8 }
            };
            let row = |random: &mut Random| {
                (0..random.below(5)).map(|_| random.one_in(2).then(|| cell(random))).collect::<Vec<_>>()
            };
            let rows = (0..random.below(5)).map(|_| row(random)).collect();
            let widths = (0..random.below(5)).map(|_| random.of(&VALUES)).collect();
            (0x0e, Content::Sheet { widths, is_database: random.one_in(2), rows })
        }
        _ => {
            let ruler = some_ruler(random, version);
            (random.of(&[TEXT, TEXT, TEXT, GRAPH]), Content::Text(ruler, some_text(random, version)))
        }
    };
    let program = if random.one_in(5) { b"@beep".to_vec() } else { Vec::new() };
    Frame { kind, label: some_text(random, version), program, options, content }
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let version = random.of(&[EARLY, LATER]);
        let file = file(version, &some_frame(&mut random, version, 3));
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] = [&[0xff; 4], &[0; 4], &[2, 0], &[4, 0, 0, 0x0c], &[1, 0], &[0; 16]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
