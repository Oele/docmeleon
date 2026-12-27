//! Writes the random document of a seed as MacWrite, to see what is in it or what other programs make of it: `random SEED > FILE`.

use std::io::Write;

use docmeleon_core::Limits;
use docmeleon_testing::{Has, Random, document};

fn main() {
    let seed: u64 = std::env::args().nth(1).and_then(|seed| seed.parse().ok()).expect("a seed");
    let has = Has { nested_tables: true, notes: seed.is_multiple_of(2), ..Has::default() };
    let (data, losses) = docmeleon_macwrite::save(&document(&mut Random::new(seed), has), &Limits::default())
        .expect("within the limits");
    losses.iter().for_each(|loss| eprintln!("{loss:?}"));
    std::io::stdout().write_all(&data).expect("a place to write");
}
