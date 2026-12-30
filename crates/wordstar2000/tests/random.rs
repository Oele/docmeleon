//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use docmeleon_wordstar2000::{File, open};

use made::{code, file, ruler};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

fn part(random: &mut Random) -> Vec<u8> {
    let byte = |random: &mut Random| random.below(256) as u8;
    match random.below(10) {
        0 => vec![0x7f, byte(random), 0x7f],
        1 => {
            let kind = random.of(b"BEFBE\x11\x13?()\x14\x17\x03\x1f\x1e\x04\x05\x06\x08\x09\x0a");
            if kind.is_ascii_uppercase() {
                code(kind, b"0     0   2    12   999")
            } else {
                vec![0x7f, kind, 0x7f]
            }
        }
        2 => {
            let stops: Vec<_> = (0..random.below(9)).map(|_| (random.of(&[1, 2, 3]), byte(random))).collect();
            ruler(byte(random), byte(random), &stops)
        }
        3 => {
            let said = random.of(&[
                &b" 0  1"[..],
                b"",
                b"255",
                b"254",
                b"14",
                b"1 2 3 4",
                b"x",
                b"  8  52",
                b"-99999 99999",
            ]);
            code(random.of(b"IIIIZZab^_\\]zxw{gi3KMOPRST"), said)
        }
        4 => random.of(&[&b"\n"[..], b"\n\n", b"\r\n", b"\x0c", b"\x08^"]).to_vec(),
        5 => random.of(&[&b"&%page&"[..], b"&%date&", b"&name&", b"&", b"a & b"]).to_vec(),
        6 => b"\t".to_vec(),
        _ => random.of(&[&b"one "[..], b"two three", b"\x82\xe1", b"-"]).to_vec(),
    }
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(6000) {
        let mut random = Random::new(seed);
        let parts =
            |random: &mut Random| (0..random.below(20)).flat_map(|_| part(random)).collect::<Vec<u8>>();
        let whole = file(&parts(&mut random), &parts(&mut random));
        open(&whole, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let data = damage(&mut random, &whole, &[b"\x7f", b"\x7fE", b"E\x7f", b"\x7f\x11\x7f", b"\n"]);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
