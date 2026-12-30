//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_stwriter::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 14] = [
    b"word ",
    b"a longer piece of text that fills more than a line if there are some of them ",
    b"\0",
    b"\0\0",
    b"\x10",
    b"\x03",
    b"\x08Page @\0",
    b"\x06\x03\x03@\0",
    b"\x05\0",
    b"\x0bremark\0",
    b"\x16NEXT.DOC\0",
    b"\x18\x1bE\x18",
    b"\xe1\x9a\x7f",
    b"\x1f",
];

fn some_file(random: &mut Random) -> Vec<u8> {
    let mut text = Vec::new();
    for _ in 0..random.below(60) {
        if random.one_in(3) {
            text.extend(random.of(&PIECES));
            continue;
        }
        // Any command, with a number or without.
        text.push(random.below(0x20) as u8);
        text.extend(random.of(&[
            &b""[..],
            b"0 ",
            b"1",
            b"2 ",
            b"-5 ",
            b"9",
            b"12 ",
            b"60",
            b"132 ",
            b"999999",
            b"-1 ",
        ]));
    }
    if random.one_in(2) { made::usual(&text) } else { made::file(&text) }
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = some_file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] = [&[0; 40], &[0x1a; 9], b"\x05\x05", b"\x011", b"\x0d40 \x0e70 ", b"\x11-3 "];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
