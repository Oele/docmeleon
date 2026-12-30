//! Numbers that the program counts: of pages, of paragraphs, and in text.

use std::sync::Arc;

use docmeleon_core::{Error, How, What};
use docmeleon_packing::charset::{self, WINDOWS_WEST};
use docmeleon_text::{CharProps, Item, Label, LabelEnd, LabelPart, Level, List, ListId, NumberKind};

use crate::file::until_nought;
use crate::read::Reader;
use crate::styles::{Mark, MarkKind};

/// How long what is said of a level of a number style is, and how long the text before a number and after it may be.
const LEVEL: usize = 52;
const AROUND: usize = 16;
/// Bits of a level: its numbers are those of pages or of footnotes, and it has those of the level around it too.
const OF_PAGES: u8 = 8;
const OF_NOTES: u8 = 1;
const WITH_THOSE_AROUND: u8 = 4;
/// Bits of a number in a text.
const IS_SET: u8 = 0x80;
const IS_HIDDEN: u8 = 0x40;

/// A number style.
#[derive(Clone, Debug, Default)]
pub(crate) struct Numbers {
    levels: Vec<Level>,
    pub(crate) is_of_pages: bool,
    is_of_notes: bool,
}

/// What a number in a text is.
pub(crate) enum Counted {
    /// It shows nothing.
    Nothing,
    /// The number of the page, with what is before it and after it.
    Page(String, String),
    /// This text.
    Text(String),
}

fn kind(level: &[u8; LEVEL]) -> NumberKind {
    match level[16] >> 5 {
        1 => NumberKind::UpperRoman,
        2 => NumberKind::LowerRoman,
        3 => NumberKind::UpperLetter,
        4 => NumberKind::LowerLetter,
        _ => NumberKind::Decimal,
    }
}

fn around(level: &[u8; LEVEL], at: usize) -> String {
    let text = charset::decode(WINDOWS_WEST, until_nought(&level[at..at + AROUND]));
    text.chars().filter(|c| !c.is_control()).collect()
}

impl Numbers {
    fn parse(data: &[u8]) -> Numbers {
        let mut numbers = Numbers::default();
        let mut inner: Vec<LabelPart> = Vec::new();
        for (at, level) in data.as_chunks::<LEVEL>().0.iter().take(List::MOST_LEVELS).enumerate() {
            numbers.is_of_pages |= level[17] & OF_PAGES != 0;
            numbers.is_of_notes |= level[17] & OF_NOTES != 0;
            if at > 0 && level[17] & WITH_THOSE_AROUND != 0 {
                inner.push(LabelPart::Text(char::from(level[51]).to_string()));
            } else {
                inner.clear();
            }
            inner.push(LabelPart::Number(at as u8));
            let text = |at| Some(around(level, at)).filter(|text| !text.is_empty()).map(LabelPart::Text);
            let label = text(18).into_iter().chain(inner.iter().cloned()).chain(text(34)).collect();
            numbers.levels.push(Level {
                kind: kind(level),
                label,
                after: LabelEnd::Nothing,
                ..Level::default()
            });
        }
        numbers
    }
}

impl Reader<'_> {
    /// The number style with this number.
    pub(crate) fn numbers(&mut self, id: u16) -> Result<Option<Arc<Numbers>>, Error> {
        if let Some(known) = self.numbers.get(&id) {
            return Ok(known.clone());
        }
        let data = self.misc.item(id).map_or(&[][..], |item| item.data);
        let is_style = !data.is_empty() && data.len().is_multiple_of(LEVEL);
        self.budget.memory(List::MOST_LEVELS * (size_of::<Level>() + 20 * size_of::<LabelPart>()))?;
        let found = is_style.then(|| Arc::new(Numbers::parse(data)));
        self.numbers.insert(id, found.clone());
        Ok(found)
    }

    /// The list that marks of this kind are of. With room behind the mark there is a tab.
    fn list(&mut self, mark: Mark) -> Result<Option<ListId>, Error> {
        // All levels of a number style are one list.
        let key = match mark.kind {
            MarkKind::Number(id, _) => Mark { kind: MarkKind::Number(id, 0), ..mark },
            MarkKind::Bullet(_) => mark,
        };
        if let Some(&known) = self.lists.get(&key) {
            return Ok(Some(known));
        }
        let mut levels = match mark.kind {
            MarkKind::Bullet(sign) => {
                vec![Level { label: vec![LabelPart::Text(sign.to_string())], ..Level::default() }]
            }
            MarkKind::Number(id, _) => match self.numbers(id)? {
                Some(numbers) => numbers.levels.clone(),
                None => return Ok(None),
            },
        };
        for level in &mut levels {
            level.after = if mark.has_room { LabelEnd::Tab } else { LabelEnd::Nothing };
        }
        self.budget.memory(size_of::<List>() + levels.len() * (size_of::<Level>() + 200))?;
        let id = ListId(self.document.lists.len() as u32);
        self.document.lists.push(List { levels, ..List::default() });
        self.lists.insert(key, id);
        Ok(Some(id))
    }

    /// What stands before a paragraph with this mark, whose end looks like this.
    pub(crate) fn label(&mut self, mark: Mark, end: &CharProps) -> Result<Option<Label>, Error> {
        let Some(list) = self.list(mark)? else {
            self.lose(What::List, How::Dropped);
            return Ok(None);
        };
        let level = match mark.kind {
            MarkKind::Number(_, level) => level,
            MarkKind::Bullet(_) => 0,
        };
        let own = &self.document.lists[list.0 as usize];
        let item = Item { list, level: level.min(own.levels.len().saturating_sub(1) as u8), start: None };
        self.counter.count(own, item);
        let inlines = self.counter.show(own, item, end, None);
        self.budget.memory(inlines.len() * size_of::<docmeleon_text::Inline>())?;
        Ok(Some(Label { inlines, item: Some(item) }))
    }

    /// What a number in a text shows. Which it is and whether it is shown, its bits say.
    pub(crate) fn counted(&mut self, id: u16, value: u8, bits: u8) -> Result<Counted, Error> {
        let Some(numbers) = self.numbers(id)? else {
            self.lose(What::Field, How::Dropped);
            return Ok(Counted::Nothing);
        };
        let is_hidden = bits & IS_HIDDEN != 0;
        if numbers.is_of_pages {
            let level = &numbers.levels[0];
            // The frames of the pages say themselves which number each page has.
            if is_hidden {
                return Ok(Counted::Nothing);
            }
            self.page_numbers.get_or_insert(level.kind);
            let text = |part: Option<&LabelPart>| match part {
                Some(LabelPart::Text(text)) => text.clone(),
                _ => String::new(),
            };
            return Ok(Counted::Page(
                text(level.label.first()),
                text(level.label.get(1..).and_then(<[_]>::last)),
            ));
        }
        if numbers.is_of_notes {
            self.lose(What::Note, How::Dropped);
            return Ok(Counted::Nothing);
        }
        // No file that was seen has another number in its text. It is counted as those before paragraphs are.
        let kind = MarkKind::Number(id, 0);
        let Some(list) = self.list(Mark { kind, has_room: false })? else { return Ok(Counted::Nothing) };
        let own = &self.document.lists[list.0 as usize];
        let is_set = bits & IS_SET != 0;
        let level = if is_set { 0 } else { value.saturating_sub(1) };
        let item = Item { list, level, start: is_set.then_some(u32::from(value)) };
        self.counter.count(own, item);
        if is_hidden {
            return Ok(Counted::Nothing);
        }
        let text = self.counter.label(own, list, level, None);
        self.lose(What::List, How::Approximated);
        Ok(Counted::Text(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(kind: u8, bits: u8, before: &str, after: &str) -> Vec<u8> {
        let mut level = vec![0; LEVEL];
        level[16] = kind;
        level[17] = bits;
        level[18..18 + before.len()].copy_from_slice(before.as_bytes());
        level[34..34 + after.len()].copy_from_slice(after.as_bytes());
        level[51] = b'-';
        level
    }

    #[test]
    fn levels_say_what_stands_there() {
        let data = [level(0x20, 0, "", "."), level(0, 4, "Part ", ""), level(0x80, 4, "", ")")].concat();
        let numbers = Numbers::parse(&data);
        let (text, number) = (|text: &str| LabelPart::Text(text.into()), LabelPart::Number);
        assert_eq!(numbers.levels[0].kind, NumberKind::UpperRoman);
        assert_eq!(numbers.levels[0].label, [number(0), text(".")]);
        assert_eq!(numbers.levels[1].label, [text("Part "), number(0), text("-"), number(1)]);
        let all = [number(0), text("-"), number(1), text("-"), number(2), text(")")];
        assert_eq!(numbers.levels[2].label, all);
        assert!(!numbers.is_of_pages);
    }
}
