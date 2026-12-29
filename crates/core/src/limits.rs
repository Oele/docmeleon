//! What a file may cost.

use crate::{Error, Limit};

/// What reading or writing one file may cost. What goes beyond is an error, never a document that is shorter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of memory, about.
    pub memory: u64,
    /// Steps, about one for each byte that is looked at.
    pub work: u64,
    /// How deep groups, tables and fields may be in each other.
    pub depth: u32,
}

impl Default for Limits {
    /// Enough for a book with pictures: 512 MB, four thousand million steps, 200 deep.
    fn default() -> Limits {
        Limits { memory: 512 << 20, work: 4_000_000_000, depth: 200 }
    }
}

/// What is left of the [`Limits`]. A reader pays before it allocates or loops.
#[derive(Clone, Debug)]
pub struct Budget {
    memory: u64,
    work: u64,
    depth: u32,
}

impl Budget {
    /// All of it.
    pub fn new(limits: &Limits) -> Budget {
        Budget { memory: limits.memory, work: limits.work, depth: limits.depth }
    }

    /// Pays for so many bytes.
    pub fn memory(&mut self, bytes: usize) -> Result<(), Error> {
        self.memory = self.memory.checked_sub(bytes as u64).ok_or(Error::Limit(Limit::Memory))?;
        Ok(())
    }

    /// How many bytes there are still.
    pub fn memory_left(&self) -> usize {
        usize::try_from(self.memory).unwrap_or(usize::MAX)
    }

    /// Pays for so many steps.
    pub fn work(&mut self, steps: usize) -> Result<(), Error> {
        self.work = self.work.checked_sub(steps as u64).ok_or(Error::Limit(Limit::Work))?;
        Ok(())
    }

    /// Pays for the steps that a copy of this has paid for since. The memory that the copy used is free again.
    pub fn settle(&mut self, copy: &Budget) {
        self.work = self.work.min(copy.work);
    }

    /// Whether something may be so deep.
    pub fn depth(&self, depth: usize) -> Result<(), Error> {
        if depth as u64 > u64::from(self.depth) { Err(Error::Limit(Limit::Depth)) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_paid_is_gone() {
        let mut budget = Budget::new(&Limits { memory: 10, work: 3, depth: 2 });
        assert_eq!(budget.memory_left(), 10);
        assert_eq!(budget.memory(10), Ok(()));
        assert_eq!(budget.memory(1), Err(Error::Limit(Limit::Memory)));
        assert_eq!(budget.work(4), Err(Error::Limit(Limit::Work)));
        let mut copy = budget.clone();
        assert_eq!((copy.work(1), copy.work(1)), (Ok(()), Ok(())));
        budget.settle(&copy);
        assert_eq!(budget.work(2), Err(Error::Limit(Limit::Work)));
        assert_eq!(budget.work(1), Ok(()));
        assert_eq!((budget.depth(2), budget.depth(3)), (Ok(()), Err(Error::Limit(Limit::Depth))));
    }
}
