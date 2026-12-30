//! Outlines: headlines with numbers or signs, in seven levels.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{CharProps, Inline, Item, Label, LabelPart, Level, List, ListId, NumberKind, ParaProps};

use crate::file::word;
use crate::looks::Look;
use crate::objects::{OUTLINE, twips};
use crate::parts::{Key, Kind};
use crate::read::Reader;

/// How many levels an outline has, and how long the record of each is.
pub(crate) const LEVELS: usize = 7;
pub(crate) const LEVEL: usize = 13;
/// What stands before a headline that has a sign of its own instead of a number.
const SIGN: u16 = 13;

/// A kind of number, with what stands before and behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Numbers {
    pub(crate) kind: NumberKind,
    pub(crate) before: &'static str,
    pub(crate) after: &'static str,
    /// Whether files show that it is this one, or only the order of the program's list.
    pub(crate) is_sure: bool,
}

/// The kind of numbers that a number stands for, for headlines and for pages.
pub(crate) fn numbers(kind: u16) -> Option<Numbers> {
    use NumberKind::{Decimal, LowerLetter, LowerRoman, UpperLetter, UpperRoman};
    let (kind, before, after, is_sure) = match kind {
        0 => (UpperRoman, "", ".", true),
        1 => (UpperLetter, "", ".", true),
        2 => (Decimal, "", ".", true),
        3 => (LowerLetter, "", ")", true),
        4 => (Decimal, "(", ")", true),
        5 => (LowerLetter, "(", ")", true),
        6 => (LowerRoman, "", ")", true),
        7 => (UpperRoman, "", "", false),
        8 => (UpperLetter, "", "", false),
        9 => (Decimal, "", "", true),
        10 => (LowerLetter, "", "", false),
        11 => (LowerRoman, "", "", false),
        12 => (LowerRoman, "", ".", false),
        _ => return None,
    };
    Some(Numbers { kind, before, after, is_sure })
}

/// An outline that a section has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Outline {
    list: Option<ListId>,
    /// Of each level: its left and its right edge, and how much room its number has.
    edges: Vec<[Length; 3]>,
    is_told: bool,
}

impl Reader<'_> {
    /// Takes an outline for a section, which counts from the start.
    pub(crate) fn outline(&mut self, objects: (Kind, u16), number: u16) -> Result<Outline, Error> {
        let key: Key = (objects.0, objects.1, number);
        let Some(data) = self.data(key)?.filter(|data| data.first() == Some(&OUTLINE)) else {
            return Ok(Outline::default());
        };
        self.budget.memory(size_of::<List>() + LEVELS * (size_of::<Level>() + 100))?;
        let mut outline = Outline::default();
        let mut levels = Vec::new();
        let mut left = Length::ZERO;
        for level in data[2.min(data.len())..].as_chunks::<LEVEL>().0.iter().take(LEVELS) {
            // The indents add up.
            left = left + twips(word(level, 3));
            let right = twips(word(level, 5));
            let look = Look::of(word(level, 0), level[2]);
            let half = Length::new(look.size.unwrap_or(120).into(), docmeleon_core::Unit::per_inch(1440));
            let room = half.scaled(i64::from(level[9]) + 2, 1);
            outline.edges.push([left, right, room]);
            let (kind, label) = match (word(level, 7), level[11]) {
                (SIGN, 0) => (NumberKind::None, Vec::new()),
                (SIGN, sign) => (NumberKind::None, vec![LabelPart::Text(self.letters(&[sign], &look))]),
                (kind, _) => match numbers(kind) {
                    Some(Numbers { kind, before, after, .. }) => {
                        let text = |text: &str| LabelPart::Text(text.to_owned());
                        let mut label =
                            vec![text(before), LabelPart::Number(levels.len() as u8), text(after)];
                        label.retain(|part| *part != LabelPart::Text(String::new()));
                        (kind, label)
                    }
                    None => (NumberKind::None, Vec::new()),
                },
            };
            let said = self.chars(&look);
            let chars = CharProps {
                // Whatever the letters behind it look like.
                font: said.font.or_else(|| self.document.default_chars.font.clone()),
                size: said.size.or(self.document.default_chars.size),
                bold: Some(look.is_bold),
                italic: Some(look.is_italic),
                ..CharProps::default()
            };
            let paras = ParaProps {
                left: Some(left + room),
                first_line: Some(Length::ZERO - room),
                ..ParaProps::default()
            };
            levels.push(Level { kind, label, chars, paras, ..Level::default() });
        }
        outline.list = Some(ListId(self.document.lists.len() as u32));
        self.document.lists.push(List { levels, ..List::default() });
        Ok(outline)
    }

    /// Makes a paragraph one of a level: a headline, or only text in the outline. Gives what stands before it.
    pub(crate) fn headline(
        &mut self,
        outline: &mut Outline,
        level: u8,
        is_headline: bool,
        props: &mut ParaProps,
        mark: &CharProps,
    ) -> Result<Option<Label>, Error> {
        let (Some(list), Some(&[left, right, room])) = (outline.list, outline.edges.get(usize::from(level)))
        else {
            self.lose(What::List, How::Dropped);
            return Ok(None);
        };
        let own = &self.document.lists[list.0 as usize];
        let has_label = is_headline && !own.levels[usize::from(level)].label.is_empty();
        // Its number stands where its first line begins, and the text has at least that much room behind it.
        let first = props.first_line.unwrap_or(Length::ZERO);
        let begin = props.left.unwrap_or(Length::ZERO) + left + first;
        let edge = (begin - first).max(begin + room);
        props.left = Some(edge);
        if right != Length::ZERO {
            props.right = Some(props.right.unwrap_or(Length::ZERO) + right);
        }
        if !has_label {
            return Ok(None);
        }
        props.first_line = Some(begin - edge);
        let item = Item { list, level, start: None };
        self.counter.count(own, item);
        let inlines = self.counter.show(own, item, mark, None);
        self.budget.memory(inlines.len() * size_of::<Inline>())?;
        // Where exactly numbers stand in their room is not known, nor all of their kinds.
        if !std::mem::replace(&mut outline.is_told, true) {
            self.lose(What::List, How::Approximated);
        }
        Ok(Some(Label { inlines, item: Some(item) }))
    }
}
