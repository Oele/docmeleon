//! Lists: what stands before their items, by how far they have come.

use docmeleon_text::{
    CharProps, Counter, Inline, InlineKind, Item, LabelEnd, LabelPart, Level, List, ListId, NumberKind,
};

use super::paras::Paras;
use crate::LEVELS;

/// A level as the model has it, with what that has no place for.
#[derive(Debug)]
pub struct Known {
    /// The level itself.
    pub level: Level,
    /// What it says of its paragraphs.
    pub paras: Paras,
    /// After an item of which level its numbers begin again, counted from 1; 0 for none, and after each around it if not said.
    pub restart: Option<usize>,
}

/// The levels of a list, where the file has them.
pub type Levels<'a> = [Option<&'a Known>; LEVELS];

/// The numbers of the last items of each level.
pub type SoFar = [Option<u32>; LEVELS];

/// The list in the model.
pub fn list_of(levels: &Levels) -> List {
    let count = levels.iter().rposition(Option::is_some).map_or(0, |at| at + 1);
    let of = |level: &Option<&Known>| level.map_or_else(Level::default, |of| of.level.clone());
    List { levels: levels[..count].iter().map(of).collect(), own: Vec::new() }
}

/// Counts an item of a level. Its number, and what Word shows before it but for how that looks; none if there is no such level.
/// `start` is the number that it has if the list says that itself.
pub fn count(
    levels: &Levels,
    so_far: &mut SoFar,
    at: usize,
    start: Option<u32>,
    language: Option<&str>,
) -> Option<(u32, String)> {
    let of = (*levels.get(at)?)?;
    let restarts =
        |k: usize| k > at && levels[k].is_none_or(|level| level.restart.is_none_or(|after| at < after));
    let n = match (start, so_far[at]) {
        (Some(start), _) => start,
        (None, None) => of.level.start,
        (None, Some(n)) => n.saturating_add(1),
    };
    // A level that has had no item yet has its first number now, as if it had one.
    for (count, around) in so_far[..at].iter_mut().zip(levels) {
        count.get_or_insert(around.map_or(1, |around| around.level.start));
    }
    so_far[at] = Some(n);
    for k in (0..LEVELS).filter(|&k| restarts(k)) {
        so_far[k] = None;
    }
    let mut text = String::new();
    for part in &of.level.label {
        match part {
            LabelPart::Text(part) => text.push_str(part),
            LabelPart::Number(k) => {
                let k = usize::from(*k);
                let around = levels.get(k).copied().flatten().map(|of| (of.level.kind, of.level.start));
                let (kind, start) = around.unwrap_or((NumberKind::Decimal, 1));
                let is_plain = of.level.has_plain_numbers && kind != NumberKind::None;
                let kind = if is_plain { NumberKind::Decimal } else { kind };
                text.push_str(&kind.show(so_far[k].unwrap_or(start), language));
            }
        }
    }
    Some((n, text))
}

/// The item with this number in the document. It says the number only where a program that counts the document has another one.
pub fn item(counter: &mut Counter, known: &List, list: ListId, at: usize, n: u32) -> Item {
    let level = at as u8;
    let start = Some(n).filter(|&n| n != counter.next(known, list, level));
    let item = Item { list, level, start };
    counter.count(known, item);
    item
}

impl Known {
    /// What stands before an item with this text in its number, as [`Counter::show`] has it.
    pub fn show(&self, mut text: String, mark: &CharProps) -> Vec<Inline> {
        if self.level.after == LabelEnd::Space {
            text.push(' ');
        }
        let props = self.level.label_props(mark);
        let mut inlines = Vec::new();
        if !text.is_empty() {
            inlines.push(Inline { props: props.clone(), ..Inline::text(text) });
        }
        if self.level.after == LabelEnd::Tab {
            inlines.push(Inline { props, ..Inline::new(InlineKind::Tab) });
        }
        inlines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_begin_again() {
        let level = |label: Vec<LabelPart>, restart: Option<usize>| {
            let level = Level { start: 1, label, ..Level::default() };
            Known { level, paras: Paras::default(), restart }
        };
        let first = level(vec![LabelPart::Number(0)], None);
        let of_both = vec![LabelPart::Number(0), LabelPart::Text(".".to_owned()), LabelPart::Number(1)];
        for (restart, last) in [(None, "2.1"), (Some(0), "2.2")] {
            let second = level(of_both.clone(), restart);
            let mut levels: Levels = [None; LEVELS];
            (levels[0], levels[1]) = (Some(&first), Some(&second));
            let mut so_far = SoFar::default();
            let mut next = |at: usize| count(&levels, &mut so_far, at, None, None).map(|(_, text)| text);
            assert_eq!([0, 1, 0, 1].map(&mut next).map(Option::unwrap), ["1", "1.1", "2", last]);
            assert_eq!(next(2), None);
        }
    }
}
