//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_pfswrite::{File, open};
use docmeleon_testing::{Random, damage};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Pieces that mean something in a text.
const PIECES: [&[u8]; 34] = [
    b"word",
    b"a",
    b"longer-word",
    b" ",
    b" ",
    b" ",
    b"         ",
    b"- ",
    b"-",
    b"\x00",
    b"\x00",
    b"\x01",
    b"\x02",
    b"\x03 ",
    b"\r",
    b"\x0c",
    b"\r\x80",
    b"\r\xe0\x81",
    b"\r\xe2\x83",
    b"\r\xcc\xc0\xc0\x800\xc2\x88[\xc2\x88\xc2\x88T\xc2\x88]\r",
    b"\r\xe8\xc1\xe7\xc0\x80",
    b"\xe1\x81\xe2\x82",
    b"\xe3\x84\xe4\x88\xe5\x90",
    b"\x94\xc0\xc4\xc4\xc4\xc4",
    b"\xb2\xc0\x84",
    b"\x07\x07\x00\x00\x00\x07\x07",
    b"\x07\x07\x00\x01\xb5\x07\x07",
    b"\x07\x0a\x01\x0a\x46\x01\x00\x0f\x0a\x07",
    b"\x07\x0a\x01\xfa\x01\x01\x00\x0f\x0a\x07",
    b"\x07\x0d\x01\x00\x64\x00\x96\x01\x00\x00\x96\x0d\x07",
    b"*NEW PAGE*",
    b"*P 27,52*",
    b"*JOIN more*",
    b"\x05\x7f\xff",
];

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut text: Vec<u8> = Vec::new();
    for _ in 0..random.below(200) {
        text.extend(random.of(&PIECES));
    }
    let len = (text.len() as u16 + 2).to_le_bytes();
    let numbers = [0, 1, 6, 10, 40, 66, 70, 250, 255];
    let mut head = [0; 14];
    for at in [0, 2, 4, 10, 12] {
        head[at] = random.of(&numbers);
    }
    let band = |random: &mut Random, data: &mut [u8]| {
        let bands: [&[u8]; 6] =
            [b"", b"Title  \x01", b"*7*", b"page 99999\x01", b"\x04\x02 1 P", b"*123456* \xe1"];
        let band = random.of(&bands);
        data[..band.len()].copy_from_slice(band);
    };
    let mut data;
    if random.one_in(3) {
        data = vec![0; 0x200];
        data[..4].copy_from_slice(&head[10..14]);
        data[4..6].copy_from_slice(&len);
        let name: [&[u8]; 2] = [b"\x0cGERBILDOC   ", b"\x0cGERBILDOC3  "];
        data[8..21].copy_from_slice(random.of(&name));
        data[0x16..0x1c].copy_from_slice(&head[..6]);
        for at in [0x1d, 0x6f, 0xc1, 0x113] {
            band(random, &mut data[at..]);
        }
        data[0x164..0x166].copy_from_slice(random.of(&[b"CC", b"LR", b"RL"]));
    } else {
        data = vec![0; 0x400];
        head[8..10].copy_from_slice(&len);
        data[..14].copy_from_slice(&head);
        for at in [0x149, 0x193, 0x1e5, 0x22f] {
            band(random, &mut data[at..]);
        }
        let name = random.of(&[b"WRD PC", b"IBM   ", b"TYPE 2", b"TYPE 3", b"TYPE 4", b"TYPE 5"]);
        data[0x280] = 6;
        data[0x281..0x287].copy_from_slice(name);
        data[0x288..0x28d].copy_from_slice(b"\x042.00");
        data[0x35c..0x363].copy_from_slice(b"\x06A name");
        data.push(0x0c);
    }
    data.extend(text);
    data.push(0x0e);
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
        let data = damage(&mut random, &file, &PIECES);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
