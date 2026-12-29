//! Lists: what the tables at the start of a file say of them, and which number Word gives an item.

use std::collections::{HashMap, HashSet};

use docmeleon_core::{Error, How, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment, Block, Counter, Document, Item, LabelEnd, LabelPart, Level, List, ListId, ParaProps, Paragraph,
};

use super::Reader;
use crate::{COPIES, MOST_LEVELS, filler, numbers};

/// What a level shows can not be longer in Word.
const MOST_SIGNS: usize = 255;

/// A level of a list as the file has it.
#[derive(Clone, Default)]
struct RawLevel {
    level: Level,
    /// The `\levelnfc`, or the `\levelnfcn` that holds in its place, and whether it is that.
    kind: (i32, bool),
    side: (i32, bool),
    /// Its numbers go on after an item of a level around it.
    goes_on: bool,
    /// What it shows: how long that is, and in it the numbers of levels as characters below 9.
    text: String,
    /// The same if its font has signs.
    signs: String,
    /// It has a kind of number that the model does not have, or a sign with a number in it.
    is_rare: bool,
    is_odd: bool,
}

/// A list as the file has it.
#[derive(Default)]
struct RawList {
    id: i32,
    template: i32,
    levels: Vec<RawLevel>,
}

/// What a paragraph names by its `\ls`: a list, and what is otherwise in it.
#[derive(Default)]
struct RawUse {
    id: i32,
    number: i32,
    levels: Vec<Change>,
}

/// What is otherwise in a level.
#[derive(Clone, Default)]
struct Change {
    has_start: bool,
    start: Option<i32>,
    level: Option<RawLevel>,
}

/// The lists of a file, by the numbers that it gives them.
#[derive(Default)]
pub(super) struct Lists {
    lists: Vec<RawList>,
    uses: Vec<RawUse>,
    /// The table of uses is read.
    is_use: bool,
    level: RawLevel,
    /// Where the lists and the uses with these numbers are.
    by_id: HashMap<i32, usize>,
    by_number: HashMap<i32, usize>,
    /// Those that are in the document: by the list, and by the use if that has levels of its own.
    known: HashMap<(usize, Option<usize>), ListId>,
    /// Which each of those is.
    places: Vec<(usize, Option<usize>)>,
    /// The uses that have had an item.
    begun: HashSet<usize>,
}

/// How far the lists of a file have come in a text, by their place among them.
pub(super) type Counts = HashMap<usize, [Option<u32>; MOST_LEVELS]>;

impl Lists {
    pub(super) fn start_table(&mut self, is_use: bool) {
        self.is_use = is_use;
    }

    /// A group in one of the tables starts with this word. Whether it is one.
    pub(super) fn start(&mut self, name: &str) -> bool {
        match name {
            "list" if !self.is_use => self.lists.push(RawList::default()),
            "listoverride" if self.is_use => self.uses.push(RawUse::default()),
            "lfolevel" if self.is_use => {
                if let Some(last) = self.uses.last_mut().filter(|last| last.levels.len() < MOST_LEVELS) {
                    last.levels.push(Change::default());
                }
            }
            "listlevel" => self.level = RawLevel::default(),
            _ => return false,
        }
        true
    }

    /// More of what a level shows: as text, and as signs if its font turns out to have those.
    pub(super) fn put_text(&mut self, text: &str, signs: &str) {
        self.level.text.push_str(text);
        self.level.signs.push_str(signs);
    }

    /// The level of a list, as this use has it.
    fn level(&self, one: usize, list: usize, level: usize) -> Option<&RawLevel> {
        let own = self.uses[one].levels.get(level).and_then(|change| change.level.as_ref());
        self.lists[list].levels.get(level).map(|raw| own.unwrap_or(raw))
    }

    /// A word in one of the tables, about a level or not.
    fn word(&mut self, name: &str, n: Option<i32>, is_level: bool) {
        let number = n.unwrap_or(0);
        if is_level {
            let level = &mut self.level;
            match name {
                "levelnfcn" => level.kind = (number, true),
                "levelnfc" if !level.kind.1 => level.kind.0 = number,
                "leveljcn" => level.side = (number, true),
                "leveljc" if !level.side.1 => level.side.0 = number,
                "levelstartat" => level.level.start = u32::try_from(number).unwrap_or(0),
                "levelfollow" => {
                    level.level.after = match number {
                        1 => LabelEnd::Space,
                        2 => LabelEnd::Nothing,
                        _ => LabelEnd::Tab,
                    }
                }
                "levellegal" => level.level.has_plain_numbers = n != Some(0),
                "levelnorestart" => level.goes_on = n != Some(0),
                _ => {}
            }
        } else if self.is_use {
            let Some(last) = self.uses.last_mut() else { return };
            match (name, last.levels.last_mut()) {
                ("listid", _) => last.id = number,
                ("ls", _) => last.number = number,
                ("listoverridestartat", Some(change)) => change.has_start = true,
                ("levelstartat", Some(change)) => change.start = n,
                _ => {}
            }
        } else if let Some(last) = self.lists.last_mut() {
            match name {
                "listid" => last.id = number,
                "listtemplateid" => last.template = number,
                _ => {}
            }
        }
    }

    /// Finds where all lists are. Some are copies of others, which we wrote for programs that cannot begin a list again.
    fn settle(&mut self) {
        for (i, list) in self.lists.iter().enumerate() {
            self.by_id.entry(list.id).or_insert(i);
        }
        for (i, one) in self.uses.iter().enumerate().filter(|(_, one)| one.number != 0) {
            self.by_number.entry(one.number).or_insert(i);
        }
    }

    /// The list that this one is a copy of, or itself.
    fn whole(&self, at: usize) -> usize {
        let RawList { id, template, levels } = &self.lists[at];
        let is_copy = template
            .checked_mul(COPIES)
            .is_some_and(|first| *template > 0 && *id > first && *id - first < COPIES);
        if !is_copy {
            return at;
        }
        let same = |other: &&usize| {
            let other = &self.lists[**other];
            let same = |(one, other): (&RawLevel, &RawLevel)| {
                let start = other.level.start;
                Level { start, ..one.level.clone() } == other.level && one.text == other.text
            };
            other.template == *template
                && other.levels.len() == levels.len()
                && levels.iter().zip(&other.levels).all(same)
        };
        self.by_id.get(&(template * COPIES)).filter(same).copied().unwrap_or(at)
    }

    /// The number that an item of a level gets.
    fn count(&mut self, counts: &mut Counts, one: usize, list: usize, level: usize) -> u32 {
        let start = self.level(one, list, level).map_or(1, |raw| raw.level.start);
        let change = self.uses[one].levels.get(level);
        // The first item of a use may begin the list again, but only the first, and only its own level.
        let is_first = self.begun.insert(one);
        let again = change.filter(|change| is_first && change.has_start);
        let again = again.map(|change| change.start.map_or(start, |n| u32::try_from(n).unwrap_or(0)));
        let counts = counts.entry(list).or_default();
        let next = counts[level].map_or(start, |n| n.saturating_add(1));
        let n = again.unwrap_or(next);
        // A level that has had no item yet has its first number now, as if it had one.
        for (count, around) in counts[..level].iter_mut().zip(&self.lists[list].levels) {
            count.get_or_insert(around.level.start);
        }
        counts[level] = Some(n);
        for (at, count) in counts.iter_mut().enumerate().skip(level + 1) {
            if !self.lists[list].levels.get(at).is_some_and(|level| level.goes_on) {
                *count = None;
            }
        }
        n
    }
}

impl Reader {
    /// A word in the tables of lists.
    pub(super) fn list_word(&mut self, name: &str, n: Option<i32>, is_level: bool) {
        self.lists.word(name, n, is_level);
    }

    pub(super) fn end_level(&mut self) -> Result<(), Error> {
        let mut raw = std::mem::take(&mut self.lists.level);
        let font = self.state.chars.font.and_then(|n| self.fonts.get(&n));
        let has_signs = font.is_some_and(|font| font.has_signs);
        raw.level.chars = self.chars_of("").props;
        // Other formatting of paragraphs means nothing here.
        let ParaProps { left, first_line, tabs, .. } = self.state.para.props();
        raw.level.paras = ParaProps { left, first_line, tabs, ..ParaProps::default() };
        let lists = &mut self.lists;
        let at = match lists.lists.last() {
            Some(list) if !lists.is_use => list.levels.len(),
            _ => lists.uses.last().map_or(0, |one| one.levels.len().saturating_sub(1)),
        };
        if at >= MOST_LEVELS {
            return Ok(());
        }
        let signs = std::mem::take(&mut raw.signs);
        raw.level.label = label_of(if has_signs { &signs } else { &raw.text }, at, has_signs);
        let kind = numbers::of_level(raw.kind.0);
        let is_sign = raw.kind.0 == numbers::SIGN;
        raw.is_rare = kind.is_none() && !is_sign;
        raw.is_odd = is_sign && raw.level.label.iter().any(|part| matches!(part, LabelPart::Number(_)));
        raw.level.kind = kind.unwrap_or_default();
        raw.level.alignment = match raw.side.0 {
            1 => Alignment::Center,
            2 => Alignment::Right,
            _ => Alignment::Left,
        };
        let tabs = raw.level.paras.tabs.as_deref().unwrap_or_default();
        self.budget.memory(2 * (size_of::<RawLevel>() + size_of_val(tabs) + raw.text.len()))?;
        if lists.is_use {
            let change = lists.uses.last_mut().and_then(|one| one.levels.last_mut());
            change.into_iter().for_each(|change| change.level = Some(std::mem::take(&mut raw)));
        } else if let Some(list) = lists.lists.last_mut() {
            // There are nine at most, and there may be many lists.
            list.levels.reserve_exact(1);
            list.levels.push(raw);
        }
        Ok(())
    }

    pub(super) fn settle_lists(&mut self) {
        self.lists.settle();
    }

    /// The item that a `\ls` and a `\ilvl` name, without its number, and where its use and its list are. None if the file has
    /// no such list.
    pub(super) fn item(&mut self, number: Option<i32>, level: Option<i32>) -> Result<Option<Found>, Error> {
        let level = usize::try_from(level.unwrap_or(0)).unwrap_or(usize::MAX);
        let lists = &self.lists;
        let Some(&one) = number.and_then(|n| lists.by_number.get(&n)) else { return Ok(None) };
        let Some(&at) = lists.by_id.get(&lists.uses[one].id) else { return Ok(None) };
        // A sign with a number in it is none: there is no telling what such a level shows.
        let Some(raw) = lists.level(one, at, level).filter(|raw| !raw.is_odd) else { return Ok(None) };
        let is_rare = raw.is_rare;
        let is_own = lists.uses[one].levels.iter().any(|change| change.level.is_some());
        let place = (at, is_own.then_some(one));
        let list = match lists.known.get(&place) {
            Some(&list) => list,
            None => self.add_list(place)?,
        };
        if is_rare {
            self.lose(What::List, How::Approximated);
        }
        let item = Item { list, level: level as u8, start: None };
        Ok(Some(Found { item, one, at }))
    }

    /// Puts a list in the document, unless what it is a copy of is there.
    fn add_list(&mut self, (at, own): (usize, Option<usize>)) -> Result<ListId, Error> {
        let lists = &self.lists;
        self.budget.work(lists.lists[at].levels.len())?;
        let place = (if own.is_none() { lists.whole(at) } else { at }, own);
        if let Some(&list) = lists.known.get(&place) {
            self.lists.known.insert((at, own), list);
            return Ok(list);
        }
        let raw = &lists.lists[place.0].levels;
        let levels = raw.iter().enumerate().map(|(i, raw)| match own {
            Some(one) => lists.level(one, at, i).unwrap_or(raw),
            None => raw,
        });
        let size = |raw: &RawLevel| {
            let tabs = raw.level.paras.tabs.as_deref().unwrap_or_default();
            size_of::<Level>() + size_of_val(tabs) + raw.text.len()
        };
        self.budget.memory(size_of::<List>() + levels.clone().map(size).sum::<usize>())?;
        let list = List { levels: levels.map(|raw| raw.level.clone()).collect(), own: Vec::new() };
        let id = ListId(self.document.lists.len() as u32);
        self.document.lists.push(list);
        self.lists.places.push(place);
        self.lists.known.insert((at, own), id);
        self.lists.known.insert(place, id);
        Ok(id)
    }

    /// The same with its number, as an item of the text that is read.
    pub(super) fn count(&mut self, found: Found) -> Item {
        let Found { mut item, one, at } = found;
        let counts = &mut self.stories.last_mut().expect("the main text stays").counts;
        item.start = Some(self.lists.count(counts, one, at, item.level.into()));
        item
    }

    /// Leaves out lists without items and the numbers of items that go without saying, and says what stands before those of
    /// which the file does not say it.
    pub(super) fn settle_numbers(&mut self) -> Result<(), Error> {
        let mut document = std::mem::take(&mut self.document);
        // How many levels of each have items. Some may be gone with what they were in.
        let mut depths = vec![0; document.lists.len()];
        let mut see = |item: &Item| {
            let depth: &mut usize = &mut depths[item.list.0 as usize];
            *depth = (*depth).max(usize::from(item.level) + 1);
        };
        document.styles.iter().filter_map(|style| style.item.as_ref()).for_each(&mut see);
        each_paragraph_of(&mut document, &mut |p, _| {
            p.label.iter().filter_map(|label| label.item.as_ref()).for_each(&mut see);
            self.budget.work(1)
        })?;
        // They are in the order of the file.
        let mut order: Vec<usize> = (0..depths.len()).filter(|&at| depths[at] > 0).collect();
        order.sort_by_key(|&at| self.lists.places[at]);
        let mut now = vec![ListId(0); depths.len()];
        (0..).zip(&order).for_each(|(at, &was)| now[was] = ListId(at));
        let mut all: Vec<List> = std::mem::take(&mut document.lists);
        let mut lists: Vec<List> = order.iter().map(|&at| std::mem::take(&mut all[at])).collect();
        for item in document.styles.iter_mut().filter_map(|style| style.item.as_mut()) {
            item.list = now[item.list.0 as usize];
        }

        let language = document.default_chars.language.clone();
        let flat = self.flat.as_ref();
        each_paragraph_of(&mut document, &mut |p, counter| {
            let Some(label) = &mut p.label else { return Ok(()) };
            let Some(item) = &mut label.item else { return Ok(()) };
            item.list = now[item.list.0 as usize];
            let list = &lists[item.list.0 as usize];
            item.start = item.start.filter(|&n| n != counter.next(list, item.list, item.level));
            counter.count(list, *item);
            if label.inlines.is_empty() {
                self.budget.memory(1024)?;
                label.inlines = counter.show(list, *item, &p.mark, language.as_deref());
                let (below, unsaid) = flat.map_or_else(Default::default, |flat| flat.chars(None, p.style));
                for inline in &mut label.inlines {
                    inline.props = inline.props.beyond(&below, &unsaid);
                }
            }
            Ok(())
        })?;
        for (list, was) in lists.iter_mut().zip(order) {
            // Word has one level or nine, so lists get levels that are none.
            while list.levels.len() > depths[was] && list.levels.last() == Some(&filler()) {
                list.levels.pop();
            }
        }
        document.lists = lists;
        self.document = document;
        Ok(())
    }
}

/// Goes through all paragraphs, with how far the lists are in the text that each is in.
fn each_paragraph_of(
    document: &mut Document,
    act: &mut impl FnMut(&mut Paragraph, &mut Counter) -> Result<(), Error>,
) -> Result<(), Error> {
    let mut main = Counter::new();
    for section in &mut document.sections {
        for bands in [&mut section.headers, &mut section.footers] {
            for blocks in [&mut bands.first, &mut bands.other, &mut bands.even].into_iter().flatten() {
                each_paragraph(blocks, &mut Counter::new(), act)?;
            }
        }
        each_paragraph(&mut section.blocks, &mut main, act)?;
    }
    for note in &mut document.notes {
        each_paragraph(&mut note.blocks, &mut Counter::new(), act)?;
    }
    Ok(())
}

/// An item, and where its use and its list are in the tables.
#[derive(Clone, Copy)]
pub(super) struct Found {
    pub(super) item: Item,
    one: usize,
    at: usize,
}

fn each_paragraph(
    blocks: &mut [Block],
    counter: &mut Counter,
    act: &mut impl FnMut(&mut Paragraph, &mut Counter) -> Result<(), Error>,
) -> Result<(), Error> {
    for block in blocks {
        match block {
            Block::Paragraph(p) => act(p, counter)?,
            Block::Table(table) => {
                for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                    each_paragraph(&mut cell.blocks, counter, act)?;
                }
            }
        }
    }
    Ok(())
}

/// How long a text is, as Word counts it.
fn length_of(text: &str) -> usize {
    text.encode_utf16().count()
}

/// What a level shows. Its `text` is how long that is, and then that, with the numbers of levels as characters below 9.
fn label_of(text: &str, at: usize, has_signs: bool) -> Vec<LabelPart> {
    let code_of = |c: char| match c as usize {
        code @ 0xf020..=0xf0ff => code - 0xf000,
        code => code,
    };
    let count = text.chars().next().map_or(0, code_of);
    let mut rest = text.chars();
    let mut count = if count < length_of(text) {
        rest.next();
        count
    } else {
        // One without its length ends with a semicolon.
        length_of(text.trim_end_matches(';')).min(MOST_SIGNS)
    };
    let mut parts = Vec::new();
    for c in rest {
        // It counts as UTF-16 does.
        if count < c.len_utf16() {
            break;
        }
        count -= c.len_utf16();
        let code = c as usize;
        if code < MOST_LEVELS {
            // One of a level in it shows nothing.
            if code <= at {
                parts.push(LabelPart::Number(code as u8));
            }
            continue;
        }
        let c = match charset::windows_west(c).filter(|&b| has_signs && b > 0x20) {
            Some(b) => char::from_u32(0xf000 + u32::from(b)).unwrap_or(c),
            None if c.is_control() => continue,
            None => c,
        };
        match parts.last_mut() {
            Some(LabelPart::Text(text)) => text.push(c),
            _ => parts.push(LabelPart::Text(c.to_string())),
        }
    }
    parts
}

/// Whether two labels show the same. A sign may be the code of a font, or the letter that has that code.
pub(crate) fn is_same_label(one: &str, other: &str) -> bool {
    let plain = |text: &str| -> Vec<char> {
        let of = |c: char| match c as u32 {
            code @ 0xf020..=0xf0ff => {
                charset::decode(charset::WINDOWS_WEST, &[code as u8]).chars().next().unwrap_or(c)
            }
            _ => c,
        };
        text.trim_end().chars().map(of).collect()
    };
    plain(one) == plain(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_level_shows() {
        let text = |text: &str| LabelPart::Text(text.to_owned());
        let number = LabelPart::Number;
        for (raw, at, has_signs, expected) in [
            ("\u{4}\0.\u{1})x;", 1, false, vec![number(0), text("."), number(1), text(")")]),
            ("\u{3}\0.\u{1};", 0, false, vec![number(0), text(".")]),
            ("\u{1}\u{b7};", 0, true, vec![text("\u{f0b7}")]),
            ("\u{1}\u{f0b7}\u{f03b}", 0, true, vec![text("\u{f0b7}")]),
            ("-;", 0, false, vec![text("-")]),
            ("\0;", 0, false, vec![]),
            ("\u{3}\u{1f600}-;", 0, false, vec![text("\u{1f600}-")]),
            ("", 0, false, vec![]),
        ] {
            assert_eq!(label_of(raw, at, has_signs), expected, "{raw:?}");
        }
        let long = format!("\u{f030}{}\u{f03b}", "\u{f0a8}".repeat(48));
        assert_eq!(label_of(&long, 0, true), [text(&"\u{f0a8}".repeat(48))]);
    }

    #[test]
    fn labels_that_are_the_same() {
        assert!(is_same_label("\u{f0b7}\t", "·") && is_same_label("1. ", "1.") && !is_same_label("1.", "2."));
    }
}
