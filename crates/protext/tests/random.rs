//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_protext::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{Made, PAPER, SETTINGS, on_cpc};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Pieces that mean something in a text. A `^` is what stands before a code.
const PIECES: [&[u8]; 30] = [
    b"word",
    b"a",
    b" ",
    b" ",
    b" ",
    b"  ",
    b"\t",
    b"\t\t",
    b"^\t",
    b"^\x90",
    b"^\x90",
    b"^\x91",
    b"^_\r\x8a",
    b" \r\x8a",
    b" \r\x8a",
    b" \r\x8a",
    b"-\r\x8a",
    b"\r\n",
    b"\r\n",
    b"\r\n\r\n",
    b"^\xe2",
    b"^\xe9",
    b"^\xe5",
    b"^\xec",
    b"^\xc1",
    b"^\xbf",
    b"^\xa6e",
    b"^\x95",
    b"\x82\x9c\xb1",
    b"\x0c\x04\x1a",
];

/// Lines that say something.
const LINES: [&[u8]; 44] = [
    b"----!----L-----.----C--------R",
    b"R",
    b"---!---R---L",
    b"PA",
    b"PA 5",
    b"EP",
    b"OP",
    b"PN 7",
    b"PN xix",
    b"PC 2 4",
    b"PC 99999 99999",
    b"PC 1",
    b"EC",
    b"HE1 a\t%\tb",
    b"HE9 %",
    b"FO %",
    b"EF even",
    b"OH odd",
    b"HE off",
    b"FO on",
    b"TM 0",
    b"TM 99999",
    b"BM 3cm",
    b"SM 200",
    b"PL 88",
    b"PL 1",
    b"PL 99999",
    b"ZM",
    b"LA on",
    b"OC 27,48",
    b"LS 2",
    b"LS 0.0001",
    b"RJ on",
    b"TL .",
    b"CE middle",
    b"FN a note",
    b"FN",
    b"FE",
    b"EN on",
    b"US a",
    b"FS =b",
    b"CO text",
    b"IF a",
    b">> text",
];

fn text(random: &mut Random, code: &[u8]) -> Vec<u8> {
    let mut text = Vec::new();
    for _ in 0..random.below(20) {
        for _ in 0..random.below(5) {
            text.push(b'>');
            text.extend(random.of(&LINES));
            text.extend(b"\r\n");
        }
        for _ in 0..random.below(60) {
            for &byte in random.of(&PIECES) {
                if byte == b'^' { text.extend(code) } else { text.push(byte) }
            }
        }
        if !random.one_in(9) {
            text.extend(b"\r\n");
        }
    }
    text
}

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let code: &[u8] = random.of(&[&b""[..], b"\0", b"\x05", b"\x05"]);
    let text = text(random, code);
    if random.one_in(2) {
        let sizes = [0, 1200, 3600, 20_000, 42128, u16::MAX];
        let paper = if random.one_in(2) { PAPER } else { std::array::from_fn(|_| random.of(&sizes)) };
        let styles = b"STYLE A \"One\" \"Univers\" 12 PS b 1.2\r\nSTYLE B \"One\" \"Courier\" 500 100 10\r\nSTYLE C\r\n";
        let settings = if random.one_in(3) { &b""[..] } else { SETTINGS };
        let machine = random.below(5) as u16;
        return Made { machine, paper, styles: random.of(&[&b""[..], styles]), settings, text: &text }.file();
    }
    let text = [&b"\r\nA line \r\x8agoes on"[..], &text].concat();
    if random.one_in(4) { on_cpc(&text) } else { text }
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        match open(&file, &limits) {
            // Some pieces make another kind of text of it.
            Ok(_) | Err(Error::NotThisFormat) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
        let pieces: [&[u8]; 10] = [
            b"\r\n",
            b"\n",
            b"\r\x8a",
            b">",
            b"\x05",
            b"\x1a",
            b"\r\n>PN ",
            b"\0\0\0\0",
            b"\xff\xff\xff\xff",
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
