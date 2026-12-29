//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_testing::{Random, damage};
use docmeleon_text::Document;
use docmeleon_works::{File, open, pc, windows};

type Open = fn(&[u8], &Limits) -> Result<(Document, Losses), Error>;

/// A damaged file is read as far as it goes, within the limits.
fn damaged(files: &[Vec<u8>], bytes_of: fn(&[u8]) -> Option<Vec<u8>>, open: Open, but: &[Error]) {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from: u64 = number("DOCMELEON_FROM").unwrap_or(0);
    let limits = Limits { memory: 16 << 20, work: 1 << 26, depth: 60 };
    for seed in from..from + number("DOCMELEON_SEEDS").unwrap_or(8000) {
        let mut random = Random::new(seed);
        let file = &files[random.below(files.len())];
        let pieces: [&[u8]; 6] =
            [b"\0\x09", b"\xff\xff", b"\0\0\0\0", b"\x7f\xff", b"\x03\0\0\0\x01\x80", b"\r"];
        let data = damage(&mut random, file, &pieces);
        let Some(bytes) = bytes_of(&data) else { continue };
        assert_eq!(bytes, data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) if but.contains(&e) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}

#[test]
fn of_the_macintosh() {
    damaged(&made::all(), |data| File::parse(data).ok().map(|file| file.to_bytes()), open, &[]);
}

#[test]
fn of_dos_and_the_first_for_windows() {
    damaged(&made::pc::all(), |data| pc::File::parse(data).ok().map(|file| file.to_bytes()), pc::open, &[]);
}

#[test]
fn of_later_ones_for_windows() {
    let bytes_of = |data: &[u8]| windows::File::parse(data).ok().map(|file| file.to_bytes());
    // The number of the version can be damaged, and the name of the part with the text.
    damaged(&made::later::all(), bytes_of, windows::open, &[Error::UnsupportedVersion, Error::NoText]);
}
