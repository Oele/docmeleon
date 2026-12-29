//! Numbered lists and those with signs ([MS-DOC] 2.9.147, 2.9.131 and 2.9.150).
//!
//! A file has the looks of lists, and lists with these looks. Lists with the same looks are counted through together, so that they
//! are one list in the model, unless one has levels of its own.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use docmeleon_core::{Budget, Error, How, What};
use docmeleon_text::{Alignment, Counter, Item, LabelEnd, LabelPart, Level, List, ListId, NumberKind};
use docmeleon_word::read::chars::Chars;
use docmeleon_word::read::lists::{self, Known, Levels, SoFar, list_of};
use docmeleon_word::read::paras::Paras;
use docmeleon_word::read::signs::sign_of_byte;
use docmeleon_word::{LEVELS, Lost};

use super::old_lists::{OldCounts, OldLists};
use super::properties::{Fonts, read_chars, read_paras};
use crate::names::number_kind;
use crate::prl::prls;
use crate::records::{LevelOf, Records};

/// What is kept of what a level puts around its number, in characters.
const LONGEST: usize = 500;
/// The kind of a level that has a sign and no number.
pub(crate) const BULLET: u8 = 0x17;

#[derive(Debug, Default)]
struct Looks {
    levels: [Option<Rc<Known>>; LEVELS],
    styles: [u16; LEVELS],
}

#[derive(Debug, Default)]
pub(super) struct Numbered {
    pub(super) looks: i32,
    pub(super) starts: [Option<u32>; LEVELS],
    pub(super) levels: [Option<Rc<Known>>; LEVELS],
}

/// Which list of the model one is: by its looks, or by itself if it has levels of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Looks(i32),
    Itself(u16),
}

impl Numbered {
    fn key(&self, number: u16) -> Key {
        let has_own = self.levels.iter().any(Option::is_some);
        if has_own { Key::Itself(number) } else { Key::Looks(self.looks) }
    }
}

/// The lists of a file.
#[derive(Debug, Default)]
pub(super) struct Lists {
    looks: HashMap<i32, Looks>,
    pub(super) lists: Vec<Numbered>,
    /// Those that are in the document.
    pub(super) made: HashMap<Key, ListId>,
    /// Those that were made of the numbers in a file of Word 6 or 95, which has none.
    pub(super) old: OldLists,
}

/// How far the lists have come in a text.
#[derive(Debug, Default)]
pub(super) struct Counts {
    counts: HashMap<i32, SoFar>,
    /// The lists that have had an item of a level, which is when a start of their own holds.
    begun: HashSet<(u16, usize)>,
    /// The same as a program counts that has the document.
    counter: Counter,
    pub(super) old: OldCounts,
}

impl Counts {
    /// The number of the last item of a level, if none of a level around it came after that.
    pub(super) fn last(&self, looks: i32, at: usize) -> Option<u32> {
        self.counts.get(&looks)?[at]
    }

    pub(super) fn forget(&mut self, looks: i32) {
        self.counts.remove(&looks);
    }
}

impl Lists {
    pub(super) fn read(
        records: &Records,
        fonts: &Fonts,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<Lists, Error> {
        let mut lists = Lists::default();
        let mut known = |own: &LevelOf, at: usize, budget: &mut Budget| -> Result<Rc<Known>, Error> {
            budget.memory(size_of::<Known>() + 8 * own.text.len())?;
            budget.work(own.said[0].len() + own.said[1].len())?;
            let said = [0, 1].map(|which| records.table.get(own.said[which].clone()).unwrap_or_default());
            Ok(Rc::new(level(own, at, said, fonts, lost)))
        };
        for list in &records.lists {
            budget.memory(size_of::<Looks>())?;
            let mut looks = Looks { styles: list.styles, ..Looks::default() };
            for (at, own) in list.levels.iter().enumerate().take(LEVELS) {
                looks.levels[at] = Some(known(own, at, budget)?);
            }
            lists.looks.entry(list.id).or_insert(looks);
        }
        for list in &records.overrides {
            budget.memory(size_of::<Numbered>())?;
            let mut own = Numbered { looks: list.list, ..Numbered::default() };
            for at in 0..LEVELS {
                own.starts[at] = list.starts[at].map(|start| start.max(0) as u32);
                if let Some(level) = &list.levels[at] {
                    own.levels[at] = Some(known(level, at, budget)?);
                }
            }
            lists.lists.push(own);
        }
        Ok(lists)
    }

    fn numbered(&self, list: u16) -> Option<&Numbered> {
        self.lists.get(usize::from(list).checked_sub(1)?)
    }

    /// A level of a list as the file has it.
    pub(super) fn level(&self, list: u16, at: usize) -> Option<&Rc<Known>> {
        let list = self.numbered(list)?;
        let own = list.levels.get(at)?.as_ref();
        own.or_else(|| self.looks.get(&list.looks)?.levels.get(at)?.as_ref())
    }

    pub(super) fn levels(&self, list: u16) -> Levels<'_> {
        std::array::from_fn(|at| self.level(list, at).map(|level| &**level))
    }

    /// The level of a list that belongs to a paragraph style.
    pub(super) fn level_of_style(&self, list: u16, style: u16) -> Option<usize> {
        let looks = self.looks.get(&self.numbered(list)?.looks)?;
        (0..LEVELS).find(|&at| looks.levels[at].is_some() && looks.styles[at] == style)
    }

    /// The list in the document, which gets it if it has not got it yet.
    pub(super) fn list(
        &mut self,
        number: u16,
        lists: &mut Vec<List>,
        budget: &mut Budget,
    ) -> Result<Option<ListId>, Error> {
        let Some(key) = self.numbered(number).map(|list| list.key(number)) else { return Ok(None) };
        if let Some(made) = self.made.get(&key) {
            return Ok(Some(*made));
        }
        budget.memory(size_of::<List>() + LEVELS * size_of::<Level>())?;
        let new = ListId(lists.len() as u32);
        lists.push(list_of(&self.levels(number)));
        self.made.insert(key, new);
        Ok(Some(new))
    }

    /// Counts an item. Which one it is, and what Word shows before it but for how that looks. `start` is its number if something else
    /// than the list says that.
    #[expect(clippy::too_many_arguments, reason = "the item and what it is counted with")]
    pub(super) fn count(
        &mut self,
        counts: &mut Counts,
        number: u16,
        at: usize,
        start: Option<u32>,
        made: &mut Vec<List>,
        language: Option<&str>,
        budget: &mut Budget,
    ) -> Result<Option<(Item, String)>, Error> {
        if self.level(number, at).is_none() {
            return Ok(None);
        }
        let Some(list) = self.list(number, made, budget)? else { return Ok(None) };
        let Some(numbered) = self.numbered(number) else { return Ok(None) };
        budget.work(LEVELS * LEVELS)?;
        budget.memory(16)?;
        let is_first = counts.begun.insert((number, at));
        let start = start.or(numbered.starts[at].filter(|_| is_first));
        let so_far = counts.counts.entry(numbered.looks).or_default();
        let counted = lists::count(&self.levels(number), so_far, at, start, language);
        let Some((n, text)) = counted else { return Ok(None) };
        budget.memory(text.len())?;
        let item = lists::item(&mut counts.counter, &made[list.0 as usize], list, at, n);
        Ok(Some((item, text)))
    }
}

/// A level of a list, with what is said of its paragraphs and of what stands before them.
pub(super) fn level(own: &LevelOf, at: usize, said: [&[u8]; 2], fonts: &Fonts, lost: &mut Lost) -> Known {
    let (paras, _) = read_paras(prls(said[0]), &Paras::default(), lost);
    let (chars, _) = read_chars(prls(said[1]), &Chars::default(), fonts, lost);
    let is_bullet = own.kind == BULLET;
    let kind = if is_bullet { Some(NumberKind::default()) } else { number_kind(own.kind.into()) };
    if kind.is_none() {
        lost.push((What::List, How::Approximated));
    }
    let has_signs = chars.font.is_some_and(|font| fonts.has_signs(font));
    let mut label = Vec::new();
    let mut text = String::new();
    for c in char::decode_utf16(own.text.iter().take(LONGEST).copied()) {
        let c = c.unwrap_or(char::REPLACEMENT_CHARACTER);
        match c as u32 {
            // The number of a level; one of a level within it shows nothing.
            k @ 0..9 if !is_bullet => {
                if k as usize <= at {
                    if !text.is_empty() {
                        label.push(LabelPart::Text(std::mem::take(&mut text)));
                    }
                    label.push(LabelPart::Number(k as u8));
                }
            }
            _ if c.is_control() => {}
            _ if is_bullet && has_signs => text.push(sign_of_byte(c)),
            _ => text.push(c),
        }
    }
    if !text.is_empty() {
        label.push(LabelPart::Text(text));
    }
    let level = Level {
        start: own.start.max(0) as u32,
        kind: kind.unwrap_or_default(),
        label,
        has_plain_numbers: own.flags & 4 != 0,
        after: match own.after {
            1 => LabelEnd::Space,
            2 => LabelEnd::Nothing,
            _ => LabelEnd::Tab,
        },
        alignment: match own.flags & 3 {
            1 => Alignment::Center,
            2 => Alignment::Right,
            _ => Alignment::Left,
        },
        chars: chars.props,
        paras: paras.beyond(&Paras::default(), &paras),
    };
    let restart = (own.flags & 8 != 0).then_some(usize::from(own.restart));
    Known { level, paras, restart }
}
