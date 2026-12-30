//! Numbers before headings, which the program counts while it prints.

use docmeleon_core::{Budget, Error};
use docmeleon_text::{Counter, Item, LabelEnd, LabelPart, Level, List, ListId};

/// How many levels there are.
const LEVELS: u8 = 9;

/// The numbers of a document.
#[derive(Default)]
pub(crate) struct Headings {
    /// A new list for each time that the numbers begin again.
    pub(crate) lists: Vec<List>,
    counter: Counter,
    is_new: bool,
}

impl Headings {
    /// The next heading counts from the start again.
    pub(crate) fn restart(&mut self) {
        self.is_new = true;
    }

    /// The next heading of a level counted from 0, and its number as it is printed: 2.1 for the first one of the second level in the
    /// second of the first.
    pub(crate) fn next(&mut self, level: u8, budget: &mut Budget) -> Result<(Item, String), Error> {
        let level = level.min(LEVELS - 1);
        if self.is_new || self.lists.is_empty() {
            self.is_new = false;
            budget.memory(usize::from(LEVELS) * 2 * size_of::<Level>())?;
            self.lists.push(List { levels: (0..LEVELS).map(level_of).collect(), own: Vec::new() });
        }
        let at = self.lists.len() - 1;
        let list = &self.lists[at];
        let item = Item { list: ListId(at as u32), level, start: None };
        self.counter.count(list, item);
        let label = self.counter.label(list, item.list, level, None);
        budget.memory(label.len())?;
        Ok((item, label))
    }
}

/// A level that shows the numbers of those around it, with points between them.
fn level_of(at: u8) -> Level {
    let mut label = Vec::new();
    for around in 0..=at {
        if around > 0 {
            label.push(LabelPart::Text(".".into()));
        }
        label.push(LabelPart::Number(around));
    }
    Level { label, after: LabelEnd::Nothing, ..Level::default() }
}
