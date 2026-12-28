//! Writes the random document of a seed as RTF, to see what other programs make of it: `random SEED > FILE`.

use std::io::Write;

use docmeleon_core::Limits;
use docmeleon_testing::{Has, Random, document};

fn main() {
    let seed = std::env::args().nth(1).and_then(|seed| seed.parse().ok()).expect("a seed");
    let has = Has { nested_tables: true, notes: true, today: true, kerning_from: true, other_fonts: true };
    let document = document(&mut Random::new(seed), has);
    let (data, _) = docmeleon_rtf::save(&document, &Limits::default()).expect("a document");
    std::io::stdout().write_all(&data).expect("an open output");
}
