//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_paige::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{end, font, format, look, object, place_of, raw, text};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 12] = [
    b"word ",
    b"a",
    b"\r",
    b"\r\n",
    b"\n",
    b"\t",
    b"[]",
    b"\x8e\x11",
    b"\x07",
    b"\x07\x06",
    b"\x0c",
    b"\x82\xb1\x82\xcc",
];

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut file = Vec::new();
    for _ in 0..1 + random.below(3) {
        let mut letters = Vec::new();
        for _ in 0..random.below(60) {
            letters.extend(random.of(&PIECES));
        }
        let mut text = text(&letters);
        text.version = random
            .of(&[0x1_0005, 0x1_000e, 0x1_0012, 0x1_0012, 0x1_0017, 0x1_001d, 0x2_0001, 0x3_0002, 0x4_0000]);
        text.is_windows = random.below(2) == 0;
        text.dots = random.of(&[72, 96, 0, 5000]);
        let runs = |random: &mut Random| {
            let mut at = 0;
            let mut runs = Vec::new();
            for _ in 0..random.below(12) {
                runs.push((at, random.below(8)));
                at += random.below(20);
            }
            runs
        };
        text.runs = runs(random);
        text.paras = runs(random);
        text.fonts = vec![font(b"Times", 20), font(b"Symbol", 23), font(b"Osaka", 0x4000)];
        text.looks = (0..random.below(6))
            .map(|_| {
                let place = random.below(76);
                let number = random.of(&[-1, 1, 25, 0x1_0000, -0x1_0000, i64::from(i32::MIN)]);
                look(random.below(4) as i64, random.of(&[0, 9, 12, 2000]), &[(place, number)])
            })
            .chain([place_of(7), place_of(8)])
            .collect();
        text.formats = (0..random.below(6))
            .map(|_| {
                let place = random.below(29);
                let number = random.of(&[-1, 1, 2, 4, 72, 0x2_0000, i64::from(i32::MAX)]);
                let tabs = [[random.below(6) as i64, number, 46], [1, 9, 0]];
                format(&[(place, number)], &tabs[..random.below(3)])
            })
            .collect();
        let kind = random.of(&[20, 0x1_0019, 0x9_001e, 0x1_001f, 0x19_0013]);
        text.more = vec![
            object(7, kind, [72, 36], random.of(&[b"1", b"2/4", b"x", b""]), &[0x11; 40]),
            object(8, 20, [0, -4], b"", &[]),
            raw(30, 0, &[0, 3, 0, 0, 0, 72, 0, 72].repeat(15)),
        ];
        file.extend(text.bytes());
    }
    if random.below(2) == 0 {
        file.extend(end());
    }
    file
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] = [b"\r", b"FFFF", b"\x01-7FFFFFFF", b"\xc2\xff", b"\x00FFFFFFF,", b"\x03"];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
