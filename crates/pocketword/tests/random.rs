//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_pocketword::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{END, LETTER, START, block, kept, on, paragraph};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 14] = [
    b"word ",
    b"\xc4\x04",
    b"\xb5\x10",
    b"\xc1\xa9",
    b"\xe5\x02\x00",
    b"\xe5\x09\x00",
    b"\xe6\xff\xff",
    b"\xe7\x06\x00",
    b"\xe8\x07\x00",
    b"\xe9\x01",
    b"\xea\x01",
    b"\xc5\x31\x00",
    b"\xc4\x1b\xe1",
    b"\xff",
];

fn some_text(random: &mut Random) -> Vec<u8> {
    let mut text = START.to_vec();
    for _ in 0..random.below(12) {
        if random.one_in(3) {
            let what = random.of(&[0x2cd, 0x372, 0x374, 0xbef, 0xfd3, 0xfd7, 0xfd8, 0xfe0, 0xfe1, 0xfe4]);
            let value = random.of(&[None, Some(0), Some(720), Some(50_000), Some(u32::MAX)]);
            text.extend(kept(what, value, random.one_in(2)));
        } else {
            text.extend(random.of(&PIECES));
        }
    }
    if !random.one_in(9) {
        text.extend(END);
    }
    text
}

fn some_file(random: &mut Random) -> Vec<u8> {
    let sizes = random.of(&[LETTER, [3405, 15_840, 1440, 1440, 1440, 1440], [0; 6], [u32::MAX; 6]]);
    let mut paragraphs = Vec::new();
    for number in 0..random.below(6) as u16 {
        let indents = [0, 0].map(|_: i16| random.of(&[0, 0, -108, 150, i16::MIN, i16::MAX]));
        let stand = (indents[0], indents[1], random.one_in(3), random.of(&[0, 1, 2, 3, 255]));
        paragraphs.push(paragraph(2 * number, stand, &some_text(random)));
        if random.one_in(5) {
            paragraphs.push(block(random.of(&[0x54, 0x99]), 49, &[1; 40]));
        }
    }
    on(sizes, &paragraphs)
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = some_file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 5] = [&[0xff; 4], &[0; 4], &[0x41, 0], &[0xc4, 0], &[0x82, 0]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
