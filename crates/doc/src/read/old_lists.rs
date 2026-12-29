//! The numbers of Word 6 and 95, which had no lists: each paragraph or its style says what its number looks like, and nothing says which
//! ones belong together. Here they get lists as those of Word 97 are.
//!
//! What a number looks like is in the ANLD: the description of Word 97 of 2007 has that of later files, with two bytes for a character.
//! When a count goes on was found by looking at files in which Word itself wrote numbers down: see docs/word6.md.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Budget, Error, How, What};
use docmeleon_text::{List, ListId};
use docmeleon_word::read::lists::{Known, list_of};
use docmeleon_word::{LEVELS, Lost};

use super::lists::{BULLET, Counts, Key, Lists, Numbered, level};
use super::properties::Fonts;
use crate::bytes::word;
use crate::records::{LevelOf, Records};

/// So long is what is said of a number.
const LEN: usize = 52;
/// Where the text around it starts.
const TEXT: usize = 20;
/// No number, only text.
const NONE: u8 = 255;
/// A paragraph that is numbered by itself, one with a sign, and one that shows nothing among those.
const SIMPLE: u8 = 10;
const SIGN: u8 = 11;
const SKIPPED: u8 = 12;
/// Numbers of lists above this one mean something else.
const MOST: usize = 0xf800;

/// What stands before a paragraph, as an old file says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Look([u8; LEN]);

impl Look {
    pub(super) fn read(operand: &[u8]) -> Option<Look> {
        let mut own = [0; LEN];
        operand.get(..16)?;
        let len = operand.len().min(LEN);
        own[..len].copy_from_slice(&operand[..len]);
        // Two of the four bytes before the text say yes or no. Word 6 itself puts the text there if it comes from a list of levels.
        if own[16] > 1 {
            own.copy_within(16..LEN - 4, TEXT);
            own[16..TEXT].fill(0);
        }
        // Above this both the font and the size are those of the text.
        for (at, usual) in [(6, 0xffff_u16), (8, 0)] {
            if own[at + 1] & 0x80 != 0 {
                own[at..at + 2].copy_from_slice(&usual.to_le_bytes());
            }
        }
        Some(Look(own))
    }

    fn start(&self) -> u32 {
        word(&self.0, 10).unwrap_or(1).into()
    }

    /// The same with another first number: that says nothing of how it looks.
    fn without_start(mut self) -> Look {
        self.0[10..12].fill(0);
        self
    }

    fn has_number(&self) -> bool {
        self.0[0] != NONE
    }

    /// The text before the number and after it.
    fn around(&self) -> (&[u8], &[u8]) {
        let text = &self.0[TEXT..];
        let before = usize::from(self.0[1]).min(text.len());
        let (before, rest) = text.split_at(before);
        (before, &rest[..usize::from(self.0[2]).min(rest.len())])
    }

    /// Whether a count goes on from one to the other: they show the same but for the number, in whatever letters.
    fn is_shown_as(&self, other: &Look) -> bool {
        self.0[0] == other.0[0] && self.around() == other.around()
    }

    fn has_levels_before(&self) -> bool {
        self.0[3] & 4 != 0
    }

    /// Whether the count of headings starts again in each section.
    fn starts_in_sections(&self) -> bool {
        self.0[18] == 1
    }

    fn font(&self) -> Option<u16> {
        word(&self.0, 6).filter(|font| font & 0x8000 == 0)
    }

    /// What it says of its letters, as changes of Word 97.
    fn chars(&self) -> Vec<u8> {
        let [.., first, second, line] = self.0[..6] else { return Vec::new() };
        let mut said = Vec::new();
        let mut say = |code: u16, operand: &[u8]| {
            said.extend(code.to_le_bytes());
            said.extend(operand);
        };
        let on = |bit: u8| [u8::from(second & bit != 0)];
        for (is_said, code, value) in [
            (first & 0x10, 0x0835, on(0x08)),
            (first & 0x20, 0x0836, on(0x10)),
            (first & 0x40, 0x083a, on(0x20)),
            (first & 0x80, 0x083b, on(0x40)),
            (second & 0x01, 0x0837, on(0x80)),
            (second & 0x02, 0x2a3e, [line & 7]),
            (line >> 3, 0x2a42, [line >> 3]),
        ] {
            if is_said != 0 {
                say(code, &value);
            }
        }
        if let Some(size) = word(&self.0, 8).filter(|size| (1..0x8000).contains(size)) {
            say(0x4a43, &size.to_le_bytes());
        }
        if let Some(font) = self.font() {
            for code in [0x4a4f, 0x4a50, 0x4a51] {
                say(code, &font.to_le_bytes());
            }
        }
        said
    }

    /// What comes after it: the text starts so far from the start of the number, or so far from its end.
    fn after(&self) -> u8 {
        let [from_start, from_end] = [12, 14].map(|at| word(&self.0, at).unwrap_or(0));
        match (from_start, from_end) {
            (0, 0) if self.0[3] & 8 == 0 => 2,
            (0, 1..) => 1,
            _ => 0,
        }
    }
}

/// How the paragraph is numbered.
#[derive(Clone, Copy, Debug)]
pub(super) struct Asked<'a> {
    pub(super) level: Option<u8>,
    pub(super) look: Option<&'a Look>,
    /// It has a style for headings, or one made of such a style. These are counted through the whole text.
    pub(super) is_heading: bool,
    /// The column of a table that it is in.
    pub(super) column: Option<usize>,
}

/// An item of one of the lists that were made, and its number if the count of the list does not say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub(super) list: u16,
    pub(super) level: u8,
    pub(super) start: Option<u32>,
}

type Looks = [Option<Look>; LEVELS];

/// A list with levels, by what these look like.
#[derive(Clone, Debug)]
struct Leveled {
    looks: Looks,
    number: u16,
}

/// The lists that were made of old numbers.
#[derive(Debug, Default)]
pub(super) struct OldLists {
    /// Those of one level, by what that looks like.
    simple: HashMap<(Look, bool), u16>,
    /// Those of more; the first one is that of the headings.
    leveled: Vec<Leveled>,
}

/// Numbers that a paragraph without one ends.
#[derive(Clone, Copy, Debug)]
enum Run {
    Simple {
        look: Look,
        last: u32,
    },
    /// By its place among those with levels.
    Leveled(usize),
}

/// How far the old numbers have come in a text.
#[derive(Debug, Default)]
pub(super) struct OldCounts {
    run: Option<Run>,
    /// The column of a table that the paragraph is in, and how far those of this table have come.
    column: Option<usize>,
    columns: Vec<Option<Run>>,
    /// No heading has come yet in this section, and whether the section says that they start again.
    section: Option<bool>,
}

impl OldCounts {
    pub(super) fn begin_section(&mut self, starts_again: bool) {
        self.section = Some(starts_again);
    }

    /// Goes to a column of a table, or out of it: numbers go on down the columns.
    fn go_to(&mut self, column: Option<usize>) {
        if column == self.column {
            return;
        }
        if let Some(last) = self.column {
            if self.columns.len() <= last {
                self.columns.resize(last + 1, None);
            }
            self.columns[last] = self.run;
        }
        match column {
            // Before the first cell is the text before the table, and after the last one that behind it.
            Some(0) if self.column.is_none() => {}
            Some(column) => self.run = self.columns.get(column).copied().flatten(),
            None => self.columns.clear(),
        }
        self.column = column;
    }

    /// Whether a column of this table has numbers.
    fn has_numbers_beside(&self) -> bool {
        let is_simple = |run: &Option<Run>| matches!(run, Some(Run::Simple { .. }));
        self.columns.iter().enumerate().any(|(at, run)| Some(at) != self.column && is_simple(run))
    }
}

/// What the lists are made with.
pub(super) struct Maker<'a, 'm> {
    pub(super) records: &'a Records<'a>,
    pub(super) fonts: &'a Fonts,
    pub(super) made: &'m mut Vec<List>,
    pub(super) lost: &'m mut Lost,
    pub(super) budget: &'m mut Budget,
}

impl Lists {
    /// Which item a paragraph is; none if nothing stands before it. All paragraphs of a text are asked for in their order, for one
    /// without a number ends a list.
    pub(super) fn old_item(
        &mut self,
        counts: &mut Counts,
        asked: Asked,
        maker: &mut Maker,
    ) -> Result<Option<Found>, Error> {
        counts.old.go_to(asked.column);
        let level = asked.level.unwrap_or(0);
        if level == SKIPPED {
            return Ok(None);
        }
        let Some(&look) = asked.look.filter(|_| (1..=SIGN).contains(&level)) else {
            counts.old.run = None;
            return Ok(None);
        };
        if level < SIMPLE {
            return self.leveled_item(counts, level - 1, look, asked.is_heading, maker);
        }
        let is_sign = level == SIGN || !look.has_number();
        let Some(list) = self.simple_list(look, is_sign, maker)? else { return Ok(None) };
        // A count goes on behind signs.
        if is_sign {
            return Ok(Some(Found { list, level: 0, start: None }));
        }
        let n = match counts.old.run {
            Some(Run::Simple { look: before, last }) if before.is_shown_as(&look) => last.saturating_add(1),
            _ => {
                // Word goes down one column and then the next, which is not known yet here.
                if counts.old.has_numbers_beside() {
                    maker.lost.push((What::List, How::Approximated));
                }
                look.start()
            }
        };
        counts.old.run = Some(Run::Simple { look, last: n });
        Ok(Some(Found { list, level: 0, start: Some(n) }))
    }

    /// The item that new paragraphs of a style are.
    pub(super) fn old_item_of_style(
        &mut self,
        asked: Asked,
        maker: &mut Maker,
    ) -> Result<Option<Found>, Error> {
        let (Some(level @ 1..=SIGN), Some(&look)) = (asked.level, asked.look) else { return Ok(None) };
        let (list, level) = if level >= SIMPLE {
            (self.simple_list(look, level == SIGN || !look.has_number(), maker)?, 0)
        } else {
            let from = asked.is_heading.then_some(0);
            let of = self.with_level(from, level - 1, look, maker)?;
            (of.map(|of| self.old.leveled[of].number), level - 1)
        };
        let Some(list) = list else { return Ok(None) };
        Ok(Some(Found { list, level, start: None }))
    }

    fn leveled_item(
        &mut self,
        counts: &mut Counts,
        level: u8,
        look: Look,
        is_heading: bool,
        maker: &mut Maker,
    ) -> Result<Option<Found>, Error> {
        let last = counts.old.run.take();
        let (from, starts_again) = if is_heading {
            let section = counts.old.section.take();
            (Some(0), section.is_some_and(|says| says || look.starts_in_sections()))
        } else {
            let from = last.and_then(|run| if let Run::Leveled(of) = run { Some(of) } else { None });
            (from, from.is_none())
        };
        let Some(of) = self.with_level(from, level, look, maker)? else { return Ok(None) };
        if !is_heading {
            counts.old.run = Some(Run::Leveled(of));
        }
        let list = self.old.leveled[of].number;
        let count = self.count_of(list);
        if starts_again {
            counts.forget(count);
        }
        let start = counts.last(count, level.into()).is_none().then(|| look.start());
        Ok(Some(Found { list, level, start }))
    }

    /// The list with one level that looks so.
    fn simple_list(&mut self, look: Look, is_sign: bool, maker: &mut Maker) -> Result<Option<u16>, Error> {
        let key = (look.without_start(), is_sign);
        if let Some(&list) = self.old.simple.get(&key) {
            return Ok(Some(list));
        }
        let (before, after) = look.around();
        if is_sign && before.iter().chain(after).all(|&byte| byte <= b' ') {
            return Ok(None);
        }
        let mut looks = Looks::default();
        looks[0] = Some(look);
        let Some(list) = self.add(&looks, is_sign, None, maker)? else { return Ok(None) };
        self.old.simple.insert(key, list);
        Ok(Some(list))
    }

    /// The list with a level that looks so, by its place: this one, if the level is new in it or the same, or another that is counted
    /// with it and has the other levels of this one.
    fn with_level(
        &mut self,
        from: Option<usize>,
        level: u8,
        look: Look,
        maker: &mut Maker,
    ) -> Result<Option<usize>, Error> {
        let at = usize::from(level);
        let look = Some(look);
        maker.budget.work(LEVELS * (1 + self.old.leveled.len()))?;
        // The list of the headings is there from the first.
        if self.old.leveled.is_empty() {
            let looks = Looks::default();
            let Some(number) = self.add(&looks, false, None, maker)? else { return Ok(None) };
            self.old.leveled.push(Leveled { looks, number });
        }
        let is_same = |own: Option<Look>| own.map(Look::without_start) == look.map(Look::without_start);
        let bare = |looks: &Looks| looks.map(|look| look.map(Look::without_start));
        let mut looks = Looks::default();
        if let Some(from) = from {
            let own = &mut self.old.leveled[from];
            if is_same(own.looks[at]) {
                return Ok(Some(from));
            }
            if own.looks[at].is_none() {
                own.looks[at] = look;
                let (looks, number) = (own.looks, own.number);
                self.renew(&looks, number, maker)?;
                return Ok(Some(from));
            }
            looks = own.looks;
            looks[at] = look;
        }
        let others = self.old.leveled.iter().enumerate().skip(1);
        let known = others.filter(|(_, own)| is_same(own.looks[at])).find(|(_, own)| match from {
            Some(from) => {
                bare(&own.looks) == bare(&looks)
                    && self.count_of(own.number) == self.count_of(self.old.leveled[from].number)
            }
            None => true,
        });
        if let Some((known, _)) = known {
            return Ok(Some(known));
        }
        looks[at] = look;
        let with = from.map(|from| self.count_of(self.old.leveled[from].number));
        let Some(number) = self.add(&looks, false, with, maker)? else { return Ok(None) };
        self.old.leveled.push(Leveled { looks, number });
        Ok(Some(self.old.leveled.len() - 1))
    }

    /// Makes a list; none if there are too many. It is counted with others or by itself.
    fn add(
        &mut self,
        looks: &Looks,
        is_sign: bool,
        with: Option<i32>,
        maker: &mut Maker,
    ) -> Result<Option<u16>, Error> {
        if self.lists.len() >= MOST {
            maker.lost.push((What::List, How::Dropped));
            return Ok(None);
        }
        maker.budget.memory(size_of::<Numbered>() + size_of::<Leveled>())?;
        let levels = levels(looks, is_sign, maker)?;
        let count = with.unwrap_or(self.lists.len() as i32);
        self.lists.push(Numbered { looks: count, levels, ..Numbered::default() });
        Ok(Some(self.lists.len() as u16))
    }

    /// Gives a list the levels that are known now, in the document too.
    fn renew(&mut self, looks: &Looks, number: u16, maker: &mut Maker) -> Result<(), Error> {
        let at = usize::from(number) - 1;
        self.lists[at].levels = levels(looks, false, maker)?;
        if let Some(&ListId(made)) = self.made.get(&Key::Itself(number)) {
            maker.made[made as usize] = list_of(&self.levels(number));
        }
        Ok(())
    }

    /// The number by which a list is counted.
    fn count_of(&self, list: u16) -> i32 {
        self.lists[usize::from(list) - 1].looks
    }
}

fn levels(looks: &Looks, is_sign: bool, maker: &mut Maker) -> Result<[Option<Rc<Known>>; LEVELS], Error> {
    let mut levels = [const { None }; LEVELS];
    for (at, level) in levels.iter_mut().enumerate() {
        if looks[at].is_some() {
            maker.budget.memory(size_of::<Known>() + 256)?;
            maker.budget.work(LEN * (at + 1))?;
            *level = known(looks, at, is_sign, maker).map(Rc::new);
        }
    }
    Ok(levels)
}

/// A level as Word 97 would have it.
fn known(looks: &Looks, at: usize, is_sign: bool, maker: &mut Maker) -> Option<Known> {
    let look = looks[at].as_ref()?;
    let has_number = look.has_number() && !is_sign;
    let letters = |of: &Look, bytes: &[u8]| {
        let letters = crate::old::letters_of(maker.records, of.font().or(look.font()), bytes);
        letters.into_iter().filter(|&unit| unit >= 0x20)
    };
    let mut text = Vec::new();
    // A space of its own before the number.
    if look.0[4] & 4 != 0 {
        text.push(b' '.into());
    }
    let (before, after) = look.around();
    if has_number && look.has_levels_before() {
        for (k, around) in looks[..at].iter().enumerate() {
            // Of one that has not come yet nothing is known but what this one is like.
            let of = around.as_ref().unwrap_or(look);
            let (its_before, its_after) = of.around();
            if around.is_some() {
                text.extend(letters(of, its_before));
            }
            if of.has_number() {
                text.push(k as u16);
            }
            if around.is_some() || before.is_empty() {
                text.extend(letters(of, its_after));
            }
        }
    }
    text.extend(letters(look, before));
    if has_number {
        text.push(at as u16);
    }
    text.extend(letters(look, after));
    // The number can stand in the middle or at the end of the room that it has, which later files have no word for.
    if look.0[3] & 3 != 0 {
        maker.lost.push((What::List, How::Approximated));
    }
    let own = LevelOf {
        start: look.start() as i32,
        kind: if has_number { look.0[0] } else { BULLET },
        after: look.after(),
        text,
        ..LevelOf::default()
    };
    Some(level(&own, at, [&[], &look.chars()], maker.fonts, maker.lost))
}
