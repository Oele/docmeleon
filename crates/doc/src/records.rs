//! The tables of a file, taken apart ([MS-DOC] 2.4, 2.8 and 2.9): where the text is, what is said of it, and the styles, fonts, lists
//! and sections. What they say itself stays as it is in the file.

use std::borrow::Cow;
use std::ops::Range;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::ole::Ole;
use docmeleon_text::Info;
use docmeleon_word::LEVELS;

use crate::bytes::{long, part, short, wide, word};
use crate::fib::{Fib, table};
use crate::file::MAIN;
use crate::old::mac::is_of_mac;
use crate::old::objects::ObjectOf;

/// Pages with what is said of text are so long.
pub(crate) const PAGE: usize = 512;
/// Styles that name no other as their base have this.
pub(crate) const NO_STYLE: u16 = 0xfff;

/// Text that is in one piece in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Which characters of the document it has.
    pub chars: Range<u32>,
    /// Where it starts in the main stream.
    pub at: usize,
    /// Its characters have two bytes each, and not one.
    pub is_wide: bool,
    /// What is said of all of it, in the short form or as a place in [`Records::said`].
    pub said: u16,
}

impl Piece {
    /// How many bytes a character has.
    pub(crate) fn width(&self) -> usize {
        if self.is_wide { 2 } else { 1 }
    }

    /// Its bytes that are there.
    pub(crate) fn bytes(&self) -> Range<usize> {
        self.at..self.at + self.chars.len() * self.width()
    }
}

/// What is said of a stretch of the main stream: of its characters, or of the paragraph that ends in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// Which bytes of the main stream.
    pub bytes: Range<usize>,
    /// The style, of a paragraph.
    pub style: u16,
    /// Where it is said, in the main stream: see [`prls`](crate::prls).
    pub said: Range<usize>,
}

/// A stretch of the text with the same pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionOf {
    /// Its characters.
    pub chars: Range<u32>,
    /// Where it is said what its pages are like, in the main stream.
    pub said: Range<usize>,
}

/// A style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleOf {
    /// The number that a style of Word's own has in all files.
    pub known: u16,
    /// What it is one of: 1 paragraphs, 2 characters, 3 tables, 4 lists.
    pub kind: u8,
    /// The style that it is based on.
    pub base: Option<u16>,
    /// That of the next paragraph.
    pub next: u16,
    /// Its name.
    pub name: String,
    /// Where it is said what tables, paragraphs and characters look like, in the table stream.
    pub said: [Range<usize>; 3],
}

/// A font.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Font {
    /// Its name.
    pub name: String,
    /// Its character set as Windows numbers them; 2 is that of fonts with signs.
    pub charset: u8,
    /// What its letters are like, as Windows numbers that: 1 to 5.
    pub family: u8,
    /// 1 if its letters are as wide as each other, 2 if they are not.
    pub pitch: u8,
    /// The name of a font that can take its place.
    pub other: String,
}

/// A level of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelOf {
    /// Its first number.
    pub start: i32,
    /// What its numbers look like, by Office's numbers for that.
    pub kind: u8,
    /// Where the number stands before the paragraph, and more that is so or not.
    pub flags: u8,
    /// What comes after the number: a tab, a space or nothing.
    pub after: u8,
    /// The numbers of the first so many levels start it again.
    pub restart: u8,
    /// Places of numbers in the text, counted from 1.
    pub numbers: [u8; LEVELS],
    /// What stands before a paragraph, with the numbers of levels in the place of numbers.
    pub text: Vec<u16>,
    /// Where it is said what paragraphs and numbers look like, in the table stream.
    pub said: [Range<usize>; 2],
}

/// What lists look like.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListOf {
    /// Its number, by which it is called.
    pub id: i32,
    /// The paragraph styles that its levels belong to.
    pub styles: [u16; LEVELS],
    /// Its levels, one or nine.
    pub levels: Vec<LevelOf>,
}

/// A list that paragraphs are in: which looks it has, and what is otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OverrideOf {
    /// The number of its [`ListOf`].
    pub list: i32,
    /// Levels that start at another number.
    pub starts: [Option<i32>; LEVELS],
    /// Levels that are another altogether.
    pub levels: [Option<LevelOf>; LEVELS],
}

/// The streams of a file with its tables. Those of a file before Word 97 are made into what Word 97 has: the changes and the text
/// stand behind the stream itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Records<'a> {
    /// The stream with the text.
    pub main: Cow<'a, [u8]>,
    /// The stream with the tables.
    pub table: Cow<'a, [u8]>,
    /// The stream with pictures and with what is long.
    pub data: Cow<'a, [u8]>,
    /// The pictures of objects in a file of Word 6 or 95, in the order of their numbers.
    pub objects: Vec<ObjectOf<'a>>,
    /// The title and the like.
    pub summary: Cow<'a, [u8]>,
    /// The same in a file of Word 5 for the Macintosh, which has no stream for it.
    pub info: Info,
    /// The head.
    pub fib: Fib,
    /// The pieces of the text, in its order.
    pub pieces: Vec<Piece>,
    /// What is said of whole pieces, in the table stream.
    pub said: Vec<Range<usize>>,
    /// What is said of characters, in the order of the file.
    pub chars: Vec<Run>,
    /// What is said of paragraphs, in the order of the file.
    pub paras: Vec<Run>,
    /// The sections.
    pub sections: Vec<SectionOf>,
    /// The styles; places that are free have none.
    pub styles: Vec<Option<StyleOf>>,
    /// The fonts of text that says no other: of the West, of East Asia, of other text, and of Arabic, Hebrew and the like.
    pub usual_fonts: [u16; 4],
    /// The fonts.
    pub fonts: Vec<Font>,
    /// What lists look like.
    pub lists: Vec<ListOf>,
    /// The lists that paragraphs are in; they are counted from 1.
    pub overrides: Vec<OverrideOf>,
    /// Something of the file is missing, or cannot be right.
    pub is_damaged: bool,
}

/// A table of places in the text, with something for each stretch between two of them.
pub(crate) struct Places<'t> {
    bytes: &'t [u8],
    size: usize,
    /// How many stretches there are.
    pub(crate) len: usize,
}

impl<'t> Places<'t> {
    /// Takes a table that has `size` bytes for each stretch.
    pub(crate) fn new(bytes: &'t [u8], size: usize) -> Places<'t> {
        Places { bytes, size, len: bytes.len().saturating_sub(4) / (4 + size) }
    }

    /// Where the stretch at this place starts. The one after the last says where that ends.
    pub(crate) fn start(&self, at: usize) -> u32 {
        long(self.bytes, 4 * at).unwrap_or(0)
    }

    pub(crate) fn item(&self, at: usize) -> &'t [u8] {
        part(self.bytes, 4 * (self.len + 1) + at * self.size, self.size)
    }
}

impl<'a> Records<'a> {
    /// Reads the tables of a file.
    pub(crate) fn read(data: &'a [u8], budget: &mut Budget) -> Result<Records<'a>, Error> {
        if is_of_mac(data) {
            return crate::old::mac::records(Cow::Borrowed(data), budget);
        }
        let ole = Ole::open(data, budget)?;
        let mut is_damaged = !ole.is_whole();
        let mut stream = |name: &str, budget: &mut Budget| -> Result<Option<Cow<'a, [u8]>>, Error> {
            let stream = ole.stream(name, budget)?;
            is_damaged |= stream.as_ref().is_some_and(|stream| !stream.is_whole);
            Ok(stream.map(|stream| stream.data))
        };
        let main = stream(MAIN, budget)?.ok_or(Error::NotThisFormat)?;
        let fib = Fib::read(&main)?;
        if fib.is_old() {
            let summary = stream("\u{5}SummaryInformation", budget)?.unwrap_or_default();
            let (objects, is_whole) = crate::old::objects::objects(&ole, budget)?;
            let records = crate::old::records(main, summary, fib, is_damaged || !is_whole, budget)?;
            return Ok(Records { objects, ..records });
        }
        let names = if fib.is_in_first() { ["1Table", "0Table"] } else { ["0Table", "1Table"] };
        let own = stream(names[0], budget)?;
        let table = match own {
            Some(own) => Some(own),
            None => stream(names[1], budget)?,
        };
        let data = stream("Data", budget)?.unwrap_or_default();
        let summary = stream("\u{5}SummaryInformation", budget)?.unwrap_or_default();
        is_damaged |= table.is_none();
        let mut records = Records {
            main,
            table: table.unwrap_or_default(),
            data,
            summary,
            fib,
            is_damaged,
            ..Records::default()
        };
        records.read_pieces(budget)?;
        records.chars = records.runs(table::CHARS, budget)?;
        records.paras = records.runs(table::PARAS, budget)?;
        records.read_sections(budget)?;
        records.read_styles(budget)?;
        records.read_fonts(budget)?;
        records.read_lists(budget)?;
        Ok(records)
    }

    /// The bytes of a table, as far as they are there.
    pub(crate) fn table(&self, which: usize) -> &[u8] {
        let (at, len) = self.fib.table(which);
        part(&self.table, at, len)
    }

    /// Marks the file as damaged if a table is not all there.
    fn whole(&mut self, which: usize) -> Range<usize> {
        let (at, len) = self.fib.table(which);
        let end = at.saturating_add(len).min(self.table.len());
        self.is_damaged |= len > 0 && end < at.saturating_add(len);
        at.min(end)..end
    }

    fn read_pieces(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.whole(table::PIECES);
        let mut at = range.start;
        let table = self.table.get(range.clone()).unwrap_or_default();
        budget.work(table.len())?;
        budget.memory(table.len().saturating_mul(4))?;
        let mut pieces: Option<(usize, usize)> = None;
        while at < range.end {
            let rest = &self.table[at..range.end];
            match rest[0] {
                1 => {
                    let len = usize::from(word(rest, 1).unwrap_or(0));
                    self.said.push(at + 3..(at + 3 + len).min(range.end).max(at + 3));
                    at += 3 + len;
                }
                2 => {
                    pieces = Some((at + 5, long(rest, 1).unwrap_or(0) as usize));
                    break;
                }
                _ => break,
            }
        }
        let total = self.fib.lengths.iter().fold(0_u32, |sum, &n| sum.saturating_add(n));
        let Some((at, len)) = pieces else {
            // A file that says nothing of pieces has its text in one.
            self.is_damaged = true;
            let at = long(&self.main, 24).unwrap_or(0) as usize;
            let have = self.main.len().saturating_sub(at).min(total as usize) as u32;
            self.pieces.push(Piece { chars: 0..have, at, is_wide: false, said: 0 });
            return Ok(());
        };
        let end = range.end.min(at.saturating_add(len));
        let places = Places::new(self.table.get(at..end).unwrap_or_default(), 8);
        let mut have = 0;
        for i in 0..places.len {
            let (start, end) = (places.start(i), places.start(i + 1));
            let item = places.item(i);
            let (Some(fc), Some(said)) = (long(item, 2), word(item, 6)) else { break };
            if start < have || end < start {
                self.is_damaged = true;
                break;
            }
            have = end;
            let is_wide = fc & 0x4000_0000 == 0;
            let fc = (fc & 0x3fff_ffff) as usize;
            let at = if is_wide { fc } else { fc / 2 };
            let width = if is_wide { 2 } else { 1 };
            let there = self.main.len().saturating_sub(at) / width;
            let count = ((end - start) as usize).min(there) as u32;
            self.is_damaged |= start + count < end;
            if count > 0 {
                self.pieces.push(Piece { chars: start..start + count, at, is_wide, said });
            }
        }
        self.is_damaged |= have < total;
        Ok(())
    }

    /// What is said of characters or of paragraphs, from the pages that one of the two tables names.
    fn runs(&mut self, which: usize, budget: &mut Budget) -> Result<Vec<Run>, Error> {
        let range = self.whole(which);
        let table = self.table.get(range).unwrap_or_default();
        let places = Places::new(table, 4);
        let mut runs: Vec<Run> = Vec::new();
        // No page counts twice.
        let mut seen: Vec<u32> = Vec::new();
        budget.memory(places.len.saturating_mul(4))?;
        let mut is_damaged = false;
        for i in 0..places.len {
            let number = long(places.item(i), 0).unwrap_or(0) & 0x3f_ffff;
            let start = number as usize * PAGE;
            let Some(page) = self.main.get(start..start + PAGE) else {
                is_damaged = true;
                continue;
            };
            seen.push(number);
            budget.work(PAGE)?;
            let count = usize::from(page[PAGE - 1]);
            budget.memory(count * size_of::<Run>())?;
            let each = if which == table::PARAS { 13 } else { 1 };
            if count * (4 + each) + 4 > PAGE - 1 {
                is_damaged = true;
                continue;
            }
            for k in 0..count {
                let bytes = [k, k + 1].map(|k| long(page, 4 * k).unwrap_or(0) as usize);
                let at = 2 * usize::from(page[4 * (count + 1) + k * each]);
                let (style, said) = if at == 0 {
                    (0, 0..0)
                } else if which == table::PARAS {
                    let (from, len) = match page[at] {
                        0 => (at + 2, 2 * usize::from(page.get(at + 1).copied().unwrap_or(0))),
                        half => (at + 1, 2 * usize::from(half) - 1),
                    };
                    let end = (from + len).min(PAGE - 1);
                    (word(page, from).unwrap_or(0), (from + 2).min(end)..end)
                } else {
                    let end = (at + 1 + usize::from(page[at])).min(PAGE - 1);
                    (0, at + 1..end.max(at + 1))
                };
                if bytes[0] >= bytes[1] {
                    is_damaged = true;
                    continue;
                }
                runs.push(Run {
                    bytes: bytes[0]..bytes[1],
                    style,
                    said: start + said.start..start + said.end,
                });
            }
        }
        self.is_damaged |= !in_order(&mut runs) || is_damaged;
        Ok(runs)
    }

    fn read_sections(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.whole(table::SECTIONS);
        let places = Places::new(self.table.get(range).unwrap_or_default(), 12);
        budget.memory(places.len * size_of::<SectionOf>())?;
        for i in 0..places.len {
            let chars = places.start(i)..places.start(i + 1);
            let at = long(places.item(i), 2).unwrap_or(u32::MAX) as usize;
            // One that is not there says nothing.
            let len = usize::from(word(&self.main, at).filter(|&len| len < 0x8000).unwrap_or(0));
            let said = if len == 0 { 0..0 } else { at + 2..(at + 2 + len).min(self.main.len()) };
            if chars.start > chars.end {
                self.is_damaged = true;
                break;
            }
            // One without a text is of no use, and there are files that have it.
            if chars.start < chars.end {
                self.sections.push(SectionOf { chars, said });
            }
        }
        Ok(())
    }

    fn read_styles(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.whole(table::STYLES);
        let base = range.start;
        let table = self.table.get(range).unwrap_or_default();
        budget.work(table.len())?;
        budget.memory(table.len())?;
        let len = usize::from(word(table, 0).unwrap_or(0));
        let count = usize::from(word(table, 2).unwrap_or(0));
        let fixed = usize::from(word(table, 4).unwrap_or(10));
        self.usual_fonts = [14, 16, 18, 20].map(|at| {
            word(table, at).filter(|_| at + 2 <= len + 2).unwrap_or(if at == 20 { 0xffff } else { 0 })
        });
        let mut at = 2 + len;
        for _ in 0..count {
            let Some(size) = word(table, at).map(usize::from) else { break };
            at += 2;
            let style = part(table, at, size);
            budget.memory(size_of::<Option<StyleOf>>())?;
            self.styles.push(if size == 0 { None } else { style_of(style, fixed, base + at) });
            at += size + size % 2;
        }
        self.is_damaged |= self.styles.is_empty();
        Ok(())
    }

    fn read_fonts(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.whole(table::FONTS);
        let table = self.table.get(range).unwrap_or_default();
        budget.work(table.len())?;
        budget.memory(table.len())?;
        let count = usize::from(word(table, 0).unwrap_or(0));
        let mut at = 4;
        for _ in 0..count {
            let Some(size) = table.get(at).copied().map(usize::from) else { break };
            let font = part(table, at + 1, size);
            budget.memory(size_of::<Font>())?;
            // Its name, and where in the same text the name of the other one starts.
            let names = part(font, 39, size);
            let name = |from: usize| {
                let units = names.as_chunks::<2>().0.iter().skip(from).map(|unit| u16::from_le_bytes(*unit));
                let name: String =
                    char::decode_utf16(units.take_while(|unit| *unit != 0)).flatten().collect();
                name.trim().to_owned()
            };
            let [says, _, _, charset, other] = font.first_chunk().copied().unwrap_or_default();
            self.fonts.push(Font {
                name: name(0),
                charset,
                family: says >> 4 & 7,
                pitch: says & 3,
                other: if other > 0 { name(other.into()) } else { String::new() },
            });
            at += 1 + size;
        }
        Ok(())
    }

    fn read_lists(&mut self, budget: &mut Budget) -> Result<(), Error> {
        const HEAD: usize = 28;
        let range = self.whole(table::LISTS);
        let bytes: &[u8] = &self.table;
        let mut lists: Vec<ListOf> = Vec::new();
        if range.len() >= 2 {
            let count = usize::from(word(bytes, range.start).unwrap_or(0));
            // The levels of all lists come behind the list of them.
            let mut at = range.start + 2 + count * HEAD;
            for i in 0..count {
                let head = part(bytes, range.start + 2 + i * HEAD, HEAD);
                let (Some(id), Some(flags)) = (long(head, 0), head.get(26)) else { break };
                budget.memory(size_of::<ListOf>() + LEVELS * size_of::<LevelOf>())?;
                let mut list = ListOf { id: id as i32, ..ListOf::default() };
                for (k, style) in list.styles.iter_mut().enumerate() {
                    *style = word(head, 8 + 2 * k).unwrap_or(NO_STYLE);
                }
                let levels = if flags & 1 != 0 { 1 } else { LEVELS };
                for _ in 0..levels {
                    let Some((level, end)) = level_of(bytes, at) else { break };
                    budget.memory(2 * level.text.len())?;
                    at = end;
                    list.levels.push(level);
                }
                lists.push(list);
            }
        }
        let range = self.whole(table::OVERRIDES);
        let bytes: &[u8] = &self.table;
        let mut overrides: Vec<OverrideOf> = Vec::new();
        if range.len() >= 4 {
            const EACH: usize = 16;
            let count = (long(bytes, range.start).unwrap_or(0) as usize).min(range.len() / EACH);
            budget.memory(count * size_of::<OverrideOf>())?;
            let mut at = range.start + 4 + count * EACH;
            for i in 0..count {
                let head = part(bytes, range.start + 4 + i * EACH, EACH);
                let mut own = OverrideOf { list: long(head, 0).unwrap_or(0) as i32, ..OverrideOf::default() };
                // Each has a place in the text before its levels.
                at += 4;
                for _ in 0..head.get(12).copied().unwrap_or(0) {
                    let (Some(start), Some(flags)) = (long(bytes, at), long(bytes, at + 4)) else { break };
                    at += 8;
                    let k = (flags & 15) as usize;
                    let mut level = None;
                    if flags & 0x20 != 0 {
                        let Some((own, end)) = level_of(bytes, at) else { break };
                        budget.memory(2 * own.text.len())?;
                        (level, at) = (Some(own), end);
                    }
                    if k < LEVELS {
                        own.starts[k] = (flags & 0x10 != 0).then_some(start as i32);
                        own.levels[k] = level;
                    }
                }
                overrides.push(own);
            }
        }
        (self.lists, self.overrides) = (lists, overrides);
        Ok(())
    }
}

/// Puts runs in their order, as they are in a file that is not damaged. Whether there were none that say something else of the same text.
pub(crate) fn in_order(runs: &mut Vec<Run>) -> bool {
    if !runs.is_sorted_by_key(|run| run.bytes.start) {
        runs.sort_by_key(|run| run.bytes.start);
    }
    let (before, mut last) = (runs.len(), 0);
    runs.retain(|run| {
        let is_next = run.bytes.start >= last;
        last = if is_next { run.bytes.end } else { last };
        is_next
    });
    runs.len() == before
}

/// Takes a style apart; `at` is where it starts in the table stream.
fn style_of(bytes: &[u8], fixed: usize, at: usize) -> Option<StyleOf> {
    let [first, second, third] = [0, 2, 4].map(|at| word(bytes, at));
    let (kind, base) = ((second? & 15) as u8, second? >> 4);
    let len = usize::from(word(bytes, fixed)?);
    let name = wide(bytes, fixed + 2, len);
    let mut style = StyleOf {
        known: first? & 0xfff,
        kind,
        base: Some(base).filter(|&base| base != NO_STYLE),
        next: third? >> 4,
        name,
        said: [0..0, 0..0, 0..0],
    };
    // Behind the name and its zero are lists for what it is a style of.
    let mut from = fixed + 2 + 2 * len + 2;
    let order: &[usize] = match kind {
        1 => &[1, 2],
        2 => &[2],
        3 => &[0, 1, 2],
        4 => &[1],
        _ => &[],
    };
    for &which in order.iter().take(usize::from(third? & 15)) {
        from += from % 2;
        let Some(len) = word(bytes, from).map(usize::from) else { break };
        let end = (from + 2 + len).min(bytes.len());
        // What is said of paragraphs begins with the number of the style.
        let start = from + 2 + if which == 1 { 2 } else { 0 };
        style.said[which] = at + start.min(end)..at + end;
        from += 2 + len;
    }
    Some(style)
}

/// Takes a level apart, and says where it ends.
fn level_of(bytes: &[u8], at: usize) -> Option<(LevelOf, usize)> {
    const HEAD: usize = 28;
    let head = bytes.get(at..at.checked_add(HEAD)?)?;
    let [chars, paras] = [usize::from(head[24]), usize::from(head[25])];
    let from = at + HEAD;
    let text_at = from + paras + chars;
    let len = usize::from(word(bytes, text_at)?);
    let text = part(bytes, text_at + 2, 2 * len).as_chunks().0;
    let level = LevelOf {
        start: long(head, 0)? as i32,
        kind: head[4],
        flags: head[5],
        numbers: head[6..15].try_into().ok()?,
        after: head[15],
        restart: head[26],
        text: text.iter().map(|unit| u16::from_le_bytes(*unit)).collect(),
        said: [from..from + paras, from + paras..text_at],
    };
    Some((level, text_at + 2 + 2 * len))
}

/// Where a shape is, in twips from what it hangs on: left, top, right and bottom.
pub(crate) fn rectangle(shape: &[u8]) -> Option<[i64; 4]> {
    let side = |at| long(shape, at).map(|n| i64::from(n as i32));
    Some([side(4)?, side(8)?, side(12)?, side(16)?])
}

/// Whether the note at this place of its table has a number, and not a mark of its own.
pub(crate) fn has_number(item: &[u8]) -> bool {
    short(item, 0) != Some(0)
}
