//! What stands before paragraphs, as lists.

use docmeleon_core::{Error, How, What};
use docmeleon_text::{
    CharProps, Counter, Inline, InlineKind, Item, Label, LabelEnd, LabelPart, Level, List, ListId, NumberKind,
};

use super::Reader;

/// The numbers for what stands before a paragraph.
const HARVARD: u8 = 4;
const LEGAL: u8 = 6;

/// The lists of one text, as far as it is read.
#[derive(Default)]
pub(super) struct Numbering {
    list: Option<ListId>,
    /// What each level of it has, if a paragraph had it.
    kinds: [Option<u8>; List::MOST_LEVELS],
    /// On which levels the numbers begin again.
    is_ended: [bool; List::MOST_LEVELS],
    counter: Counter,
}

impl Reader<'_> {
    /// The item of a list that a paragraph is, by the number that the text has for it.
    pub(super) fn item(&mut self, label: u16, state: &mut Numbering) -> Result<Option<Item>, Error> {
        let kind = (label >> 3 & 31) as u8;
        let level = usize::from(label >> 8).min(List::MOST_LEVELS - 1);
        if kind == 0 {
            // One without a number on the same level is between two lists. What is below a number is part of it.
            state.is_ended[level..].fill(true);
            return Ok(None);
        }
        let Some(own) = level_of(kind, level) else {
            self.lose(What::List, How::Dropped);
            return Ok(None);
        };
        let is_new = state.kinds[level].is_some_and(|other| other != kind);
        let list = match state.list.filter(|_| !is_new) {
            Some(list) => list,
            None => {
                self.budget.memory(size_of::<List>() + List::MOST_LEVELS * size_of::<Level>())?;
                let list = ListId(self.document.lists.len() as u32);
                let levels = (0..List::MOST_LEVELS).filter_map(|level| level_of(kind, level));
                self.document.lists.push(List { levels: levels.collect(), ..List::default() });
                *state = Numbering { list: Some(list), ..Numbering::default() };
                list
            }
        };
        if state.kinds[level].is_none() {
            self.document.lists[list.0 as usize].levels[level] = own;
            state.kinds[level] = Some(kind);
        }
        let begins = std::mem::take(&mut state.is_ended[level]);
        state.is_ended[level + 1..].fill(false);
        Ok(Some(Item { list, level: level as u8, start: begins.then_some(1) }))
    }
}

impl Reader<'_> {
    /// Fills in what stands before the paragraph that is at its end, whose mark has this look.
    pub(super) fn show(
        &mut self,
        label: &mut Label,
        mark: &CharProps,
        state: &mut Numbering,
    ) -> Result<(), Error> {
        let Some(item) = label.item else { return Ok(()) };
        let Some(list) = self.document.lists.get(item.list.0 as usize) else { return Ok(()) };
        state.counter.count(list, item);
        label.inlines = state.counter.show(list, item, mark, None);
        let letters =
            |inline: &Inline| if let InlineKind::Text(text) = &inline.kind { text.len() } else { 0 };
        self.budget.memory(label.inlines.iter().map(|inline| size_of::<Inline>() + letters(inline)).sum())
    }
}

/// What a level has before its paragraphs.
fn level_of(kind: u8, level: usize) -> Option<Level> {
    let number = LabelPart::Number(level as u8);
    let text = |text: &str| LabelPart::Text(text.to_owned());
    let (numbers, label) = match kind {
        1 => (NumberKind::None, vec![text("◆")]),
        2 => (NumberKind::None, vec![text("•")]),
        3 => (NumberKind::None, vec![text("☐")]),
        5 => (NumberKind::None, vec![text("+")]),
        HARVARD => match level {
            0 => (NumberKind::UpperRoman, vec![number, text(".")]),
            1 => (NumberKind::UpperLetter, vec![number, text(".")]),
            2 => (NumberKind::Decimal, vec![number, text(".")]),
            3 => (NumberKind::LowerLetter, vec![number, text(")")]),
            _ => match level % 3 {
                1 => (NumberKind::Decimal, vec![text("("), number, text(")")]),
                2 => (NumberKind::LowerLetter, vec![text("("), number, text(")")]),
                _ => (NumberKind::LowerRoman, vec![number, text(")")]),
            },
        },
        LEGAL => {
            let all = (0..=level as u8).flat_map(|level| [LabelPart::Number(level), text(".")]);
            (NumberKind::Decimal, all.collect())
        }
        7 => (NumberKind::UpperLetter, vec![number, text(".")]),
        8 => (NumberKind::LowerLetter, vec![number, text(".")]),
        9 => (NumberKind::Decimal, vec![number, text(".")]),
        10 => (NumberKind::UpperRoman, vec![number, text(".")]),
        11 => (NumberKind::LowerRoman, vec![number, text(".")]),
        _ => return None,
    };
    Some(Level { kind: numbers, label, after: LabelEnd::Tab, ..Level::default() })
}
