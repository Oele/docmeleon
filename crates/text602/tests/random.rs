//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use docmeleon_text602::{File, open};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Pieces that mean something in a text.
const PIECES: [&[u8]; 28] = [
    b"word",
    b"a",
    b"longer-word",
    b" ",
    b" ",
    b" ",
    b"  ",
    b"         ",
    b"\xfe",
    b"\x8d\n",
    b"\x8d\n",
    b"\x8d\r\n",
    b"\xad\x8d\n",
    b"-\x8d\n",
    b"\r\n",
    b"\r\n",
    b"\r\n\r\n",
    b"\x02",
    b"\x04",
    b"\x0f",
    b"\x10",
    b"\x13",
    b"\x1d",
    b"\x01\x03",
    b"\x14\x16\x15",
    b"\t",
    b"#\x0b",
    b"\xe7\x9f\xc4\x05\x7f",
];

/// Lines that say something.
const LINES: [&[u8]; 24] = [
    b"@LM 1",
    b"@LM 9",
    b"@RM 65",
    b"@RM 20",
    b"@RM 999",
    b"@PL 60",
    b"@PL 0",
    b"@MT 3",
    b"@MB 99",
    b"@PO 10",
    b"@HM 1",
    b"@FM 2",
    b"@TB -----T-----T-----T",
    b"@LH 6",
    b"@LH 3",
    b"@LH 99999",
    b"@HE \x02head\x0bmore # ",
    b".FO\xfe\xfe\xfe#",
    b".HE",
    b"@PN 7",
    b"@PA",
    b"\x02.PA",
    b"@CP 4",
    b".KP",
];

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let set: [&[u8]; 5] = [b"0", b"1", b"2", b"3", b"9"];
    let mut data = [&b"@CT "[..], random.of(&set), b"\r\n"].concat();
    for _ in 0..random.below(20) {
        for _ in 0..random.below(6) {
            data.extend(random.of(&LINES));
            data.extend(b"\r\n");
        }
        for _ in 0..random.below(60) {
            data.extend(random.of(&PIECES));
        }
        if !random.one_in(9) {
            data.extend(b"\r\n");
        }
    }
    data
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 10] =
            [b"\r\n", b"\n", b"\x8d", b"@", b".", b"\x1a", b"\r\n@PN ", b"\x0b", b"\xad", b"99999999999"];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
