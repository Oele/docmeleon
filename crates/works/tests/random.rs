//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use docmeleon_works::{File, open};

/// A damaged file is read as far as it goes, within the limits.
#[test]
fn damaged_files() {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from: u64 = number("DOCMELEON_FROM").unwrap_or(0);
    let limits = Limits { memory: 16 << 20, work: 1 << 26, depth: 60 };
    let files = made::all();
    for seed in from..from + number("DOCMELEON_SEEDS").unwrap_or(8000) {
        let mut random = Random::new(seed);
        let file = &files[random.below(files.len())];
        let pieces: [&[u8]; 6] =
            [b"\0\x09", b"\xff\xff", b"\0\0\0\0", b"\x7f\xff", b"\x03\0\0\0\x01\x80", b"\r"];
        let data = damage(&mut random, file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
