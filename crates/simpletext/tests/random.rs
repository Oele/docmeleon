//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_simpletext::{File, open};
use docmeleon_testing::{Random, damage, mac_binary, resource_fork};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Pieces that mean something in a text.
const PIECES: [&[u8]; 9] =
    [b"word ", b"a", b"\r", b"\r\r\r", b"\t", b"\xca", b"\xca\r\r", b"\x82\xb1\x82\xcc", b"\x8e\x11"];

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut text = b"A text that starts well. ".repeat(4);
    for _ in 0..random.below(80) {
        text.extend(random.of(&PIECES));
    }
    let count = random.below(12);
    let mut looks = (count as u16).to_be_bytes().to_vec();
    let mut start = 0;
    for _ in 0..count {
        let font: u16 = random.of(&[0, 1, 3, 20, 23, 2000, 0x4000, 0x4001, 0x4200, 0x4800, 0x7000]);
        looks.extend((start as u32).to_be_bytes());
        looks.extend([0, random.of(&[0, 12, 16]), 0, 12]);
        looks.extend(font.to_be_bytes());
        looks.extend([random.below(128) as u8, 0, 0, random.of(&[0, 9, 12, 24])]);
        looks.extend([random.of(&[0, 0xff]); 6]);
        start += random.below(40);
    }
    let picture = [0, 0, 0, 0, 0, 0, 0, random.below(200) as u8, 0, random.below(200) as u8, 0x11, 1, 0xff];
    let resources: [(&[u8; 4], u16, &[u8]); 4] = [
        (b"PICT", 1000, &picture),
        (b"PICT", 1001, &picture),
        (b"snd ", 10_000, b"sound"),
        (b"styl", 128, &looks),
    ];
    let from = random.below(4);
    mac_binary(&random.of(&[*b"ttrottxt", *b"TEXTttxt"]), &text, &resource_fork(&resources[from..]))
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] = [b"\r", b"\xca", b"styl", b"PICT", &[0, 0x80], &[0xff; 4]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_) | Error::NotThisFormat) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
