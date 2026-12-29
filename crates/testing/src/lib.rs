//! What the tests of every format need: chance that can be had again, random documents, damaged files, and a way to
//! say what a document comes to, whichever way it says it.

mod damage;
mod document;
mod look;
mod mac;
mod xml;

pub use damage::damage;
pub use document::{Has, document};
pub use look::look;
pub use mac::{mac_binary, resource_fork};
pub use xml::check_xml;

/// Chance that can be had again: the same seed gives the same numbers.
#[derive(Clone, Debug)]
pub struct Random(u64);

impl Random {
    /// Starts with a seed.
    pub fn new(seed: u64) -> Random {
        Random(seed)
    }

    /// The next number (SplitMix64).
    pub fn number(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number below `n`; 0 if that is 0.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.number() % n as u64) as usize }
    }

    /// One time in `n`.
    pub fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    /// One of these.
    pub fn of<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())].clone()
    }

    /// Something one time in `n`, and otherwise nothing.
    pub fn maybe<T>(&mut self, n: usize, make: impl FnOnce(&mut Random) -> T) -> Option<T> {
        self.one_in(n).then(|| make(self))
    }
}
