//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_firstword::{File, open};
use docmeleon_testing::{Random, damage};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Pieces that mean something in a text.
const PIECES: [&[u8]; 26] = [
    b"word",
    b"a",
    b"longer-word",
    b"\x1e",
    b"\x1e",
    b"\x1e",
    b"\x1e\x1c",
    b"\x1e\r\n",
    b"\x1e\r\n",
    b"\r\n",
    b"\r\n",
    b"\r\n\r\n",
    b"\r\n\x1d\x1c\x1c",
    b"\r\n\x1d\x1c\r\n",
    b"\x1d",
    b"\x1d\x1c\x1c\x1c",
    b" ",
    b"-\r\n",
    b"\x19\r\n",
    b"\x1b\x81",
    b"\x1b\x88",
    b"\x1b\x80",
    b"\x1b\x90\x1801,1\x18\x1b\x80",
    b"\r\n\x0c",
    b"\r\n\x0b\x14",
    b"\x81\x9e\x7f\x01",
];

/// Lines that say something.
const LINES: [&[u8]; 12] = [
    b"\x1f1Left\x1f#\x1fRight\x1f0",
    b"\x1f2\x1fPage #\x1f",
    b"\x1fF0110030",
    b"\x1fR   [....\x7f...]000",
    b"\x1f9[....\x7f....\x7f....\x7f....]011",
    b"\x1f9   [....\x07....]3022",
    b"\x1f9[...............................................................................................]200",
    b"\x1f6L....T....T....R",
    b"\x1f8000300001\\OUTPUT1.IMG",
    b"\x1fN001:002100320003",
    b"\x1fN002:002100320003",
    b"\x1fE",
];

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let page: [&[u8]; 4] = [
        b"660103030566",
        b"6601030305800",
        b"72010303050000144002006006010000",
        b"999999999999999999999999999999",
    ];
    let mut data = [&b"\x1f0"[..], random.of(&page), b"\r\n"].concat();
    for _ in 0..random.below(20) {
        data.extend(random.of(&LINES));
        data.extend(b"\r\n");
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
        let pieces: [&[u8]; 12] = [
            b"\r\n",
            b"\n",
            b"\x1f",
            b"\x1f9",
            b"\x1b",
            b"\x0b",
            b"\x18",
            b"\x1c",
            b"\x1d",
            b"]",
            b"\x1fN",
            b"99999999999",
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
