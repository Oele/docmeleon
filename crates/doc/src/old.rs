//! Files of Word 6 and 95: their tables, made into those that a file of Word 97 has, so that all that comes after reads one format.
//! Those of the versions before are in [`early`].
//!
//! There is no open description of these files. [MS-DOC] and the description of Word 97 of 2007 say in places what was different
//! before; the rest was found by looking at files, and is in docs/doc.md. All is in one stream; text has a byte for a character, in
//! the character set of its font; changes have codes of one byte, see [`codes`].

mod codes;
pub(crate) mod early;
mod letters;
pub(crate) mod objects;

use std::borrow::Cow;
use std::ops::Range;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::{charset, windows_font};

use crate::bytes::{long, part, word};
use crate::fib::{Fib, OLD_EAST, Part, table};
use crate::prl::prls;
use crate::records::{Font, NO_STYLE, PAGE, Piece, Places, Records, Run, SectionOf, StyleOf, in_order};
use codes::{CHARSET, translate};
use letters::{LetterLook, Letters, is_from_right_to_left, page_of_charset};

/// How many tables the head of a file of Word 97 has, as far as they are of use here.
const TABLES: usize = 75;
/// Tables that are the same in both, but for where they are.
const SAME: [usize; 17] = [
    table::FOOTNOTES,
    table::FOOTNOTE_TEXTS,
    table::FIELDS,
    table::FIELDS_IN_BANDS,
    table::FIELDS_IN_FOOTNOTES,
    table::PLACE_STARTS,
    table::PLACE_ENDS,
    table::SETTINGS,
    table::OLD_DRAWINGS,
    table::OLD_DRAWINGS_IN_BANDS,
    table::ENDNOTES,
    table::ENDNOTE_TEXTS,
    table::FIELDS_IN_ENDNOTES,
    table::BOXES,
    table::FIELDS_IN_BOXES,
    table::BOXES_IN_BANDS,
    table::FIELDS_IN_BOXES_IN_BANDS,
];
/// So much of the settings is as in Word 97. A few files have more, which is something else there.
const SETTINGS: usize = 88;

/// Where the head has the first page with looks of characters and the one with looks of paragraphs, and how many there are of each.
const PAGES_AT: usize = 0x18a;
/// The bits of a section for the headers and footers it has, in the order in which these are in the file.
const BANDS_CODE: u16 = 0x3014;

/// Where the tables of an old file are.
pub(crate) fn tables(main: &[u8]) -> Vec<(u32, u32)> {
    // Behind the 38th are the numbers of pages.
    let place = |k: usize| if k < 38 { 0x58 + 8 * k } else { 0x192 + 8 * (k - 38) };
    // The head ends where the text or its first table begins.
    let end = long(main, 0x18).unwrap_or(0).min(0x300) as usize;
    let pair = |k: usize| Some((long(main, place(k))?, long(main, place(k) + 4)?));
    (0..60).map(|k| if place(k) + 8 <= end { pair(k).unwrap_or((0, 0)) } else { (0, 0) }).collect()
}

/// The number of the character set of the Macintosh.
const MAC: u16 = 0x100;

/// The tables of a file, made anew.
struct Maker<'a> {
    old: Fib,
    records: Records<'a>,
    /// Behind the stream itself: the text with two bytes for each character, and what is said of it.
    added: Vec<u8>,
    /// How long the stream is.
    len: usize,
    table: Vec<u8>,
    is_from_right: bool,
    letters: Letters,
    /// What the changes in each style say of the font, with those it is based on.
    style_fonts: Vec<Option<u16>>,
}

/// Makes the tables of a file with this head and stream.
pub(crate) fn records<'a>(
    main: Cow<'a, [u8]>,
    summary: Cow<'a, [u8]>,
    fib: Fib,
    is_damaged: bool,
    budget: &mut Budget,
) -> Result<Records<'a>, Error> {
    let language = word(&main, 6).unwrap_or(0);
    // Files of Word for the Macintosh say so, with the number of its character set.
    let is_of_mac = word(&main, 0x14) == Some(MAC);
    let len = main.len();
    let mut maker = Maker {
        old: fib.clone(),
        records: Records { main, summary, fib, is_damaged, ..Records::default() },
        added: Vec::new(),
        len,
        table: Vec::new(),
        is_from_right: is_from_right_to_left(language),
        letters: Letters::new(language, is_of_mac),
        style_fonts: Vec::new(),
    };
    maker.records.fib.tables = vec![(0, 0); TABLES];
    maker.copy(&SAME, budget)?;
    maker.fonts(budget)?;
    maker.styles(budget)?;
    maker.sections(budget)?;
    maker.place_names(budget)?;
    maker.bands(budget)?;
    maker.text(budget)?;
    maker.finish(budget)
}

/// Letters that each have a byte outside of the text, in the character set of a font or that of the file.
pub(crate) fn letters_of(records: &Records, font: Option<u16>, bytes: &[u8]) -> Vec<u16> {
    let is_of_mac = word(&records.main, 0x14) == Some(MAC);
    let mut letters = Letters::new(word(&records.main, 6).unwrap_or(0), is_of_mac);
    let font = font.and_then(|font| records.fonts.get(usize::from(font)));
    letters.pages.push(font.and_then(|font| page_of_font(font.charset, &font.name, is_of_mac)));
    let mut out = Vec::new();
    letters.put(bytes, false, LetterLook::default(), &mut out);
    out.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
}

/// The character set of a font. Some have no number for it, and a name that tells: "Arial Cyr".
fn page_of_font(charset: u8, name: &str, is_of_mac: bool) -> Option<u16> {
    if charset == 0 && !is_of_mac { windows_font::character_set(name) } else { page_of_charset(charset) }
}

impl<'a> Maker<'a> {
    /// Puts what was made behind the streams.
    fn finish(self, budget: &mut Budget) -> Result<Records<'a>, Error> {
        let Maker { mut records, added, table, .. } = self;
        budget.memory(records.main.len())?;
        records.main.to_mut().extend(added);
        records.table = Cow::Owned(table);
        Ok(records)
    }

    /// Where a table of the old file is in its stream, as far as it is there.
    fn whole(&mut self, which: usize) -> Range<usize> {
        let (at, len) = self.old.table(which);
        let end = at.saturating_add(len).min(self.len);
        self.records.is_damaged |= len > 0 && end < at.saturating_add(len);
        at.min(end)..end
    }

    /// Says where a table is that was put at the end of the new ones.
    fn put_table(&mut self, which: usize, from: usize) {
        self.records.fib.tables[which] = (from as u32, (self.table.len() - from) as u32);
    }

    /// Takes tables that are the same.
    fn copy(&mut self, same: &[usize], budget: &mut Budget) -> Result<(), Error> {
        for &which in same {
            let mut range = self.whole(which);
            if which == table::SETTINGS {
                range.end = range.end.min(range.start + SETTINGS);
            }
            budget.memory(range.len())?;
            let from = self.table.len();
            self.table.extend(&self.records.main[range]);
            self.put_table(which, from);
        }
        Ok(())
    }

    /// Puts changes behind the stream as Word 97 has them, and says where they are.
    fn said(&mut self, range: Range<usize>, budget: &mut Budget) -> Result<Range<usize>, Error> {
        let old = self.records.main.get(range).unwrap_or_default();
        budget.work(1 + old.len())?;
        budget.memory(3 * old.len())?;
        let from = self.len + self.added.len();
        self.records.is_damaged |= !translate(old, self.is_from_right, &mut self.added);
        Ok(from..self.len + self.added.len())
    }

    /// The same behind the tables.
    fn said_in_table(&mut self, range: Range<usize>, budget: &mut Budget) -> Result<Range<usize>, Error> {
        let old = self.records.main.get(range).unwrap_or_default();
        budget.work(1 + old.len())?;
        budget.memory(3 * old.len())?;
        let from = self.table.len();
        self.records.is_damaged |= !translate(old, self.is_from_right, &mut self.table);
        Ok(from..self.table.len())
    }

    fn fonts(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.whole(table::FONTS);
        let main = &self.records.main;
        budget.work(range.len())?;
        budget.memory(2 * range.len())?;
        // The length of all of it, with these two bytes.
        let mut at = range.start + 2;
        while at < range.end {
            let size = usize::from(main[at]);
            let font = part(&main[..range.end], at + 1, size);
            at += 1 + size;
            budget.memory(size_of::<Font>())?;
            let [says, _, _, charset, other] = font.first_chunk().copied().unwrap_or_default();
            let page = page_of_charset(charset).unwrap_or(self.letters.usual);
            let name = |from: usize| {
                let bytes = font.get(5 + from..).unwrap_or_default();
                let len = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
                charset::decode(page, &bytes[..len]).trim().to_owned()
            };
            let (own_name, other) = (name(0), if other > 0 { name(other.into()) } else { String::new() });
            let own = page_of_font(charset, &own_name, page == charset::MAC_ROMAN);
            self.letters.pages.push(own);
            self.records.fonts.push(Font {
                name: own_name,
                charset,
                family: says >> 4 & 7,
                pitch: says & 3,
                other,
            });
        }
        Ok(())
    }

    fn styles(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.whole(table::STYLES);
        let of = |main: &[u8], at: usize| word(main.get(range.clone()).unwrap_or_default(), at);
        let main = &self.records.main;
        let len = usize::from(of(main, 0).unwrap_or(0));
        let count = usize::from(of(main, 2).unwrap_or(0));
        let fixed = usize::from(of(main, 4).unwrap_or(8));
        // Files of the West have one font for all text.
        let font = |at: usize| of(main, at).filter(|_| at < len + 2);
        let usual = font(14).unwrap_or(0);
        self.records.usual_fonts = [usual, font(16).unwrap_or(usual), font(18).unwrap_or(usual), 0xffff];
        let mut at = range.start + 2 + len;
        for _ in 0..count {
            let Some(size) = word(&self.records.main[..range.end], at).map(usize::from) else { break };
            at += 2;
            budget.memory(size_of::<Option<StyleOf>>() + size)?;
            let style =
                if size == 0 { None } else { self.style(at..(at + size).min(range.end), fixed, budget)? };
            self.records.styles.push(style);
            at += size;
        }
        self.records.is_damaged |= self.records.styles.is_empty();
        self.find_style_fonts(budget)
    }

    fn style(
        &mut self,
        range: Range<usize>,
        fixed: usize,
        budget: &mut Budget,
    ) -> Result<Option<StyleOf>, Error> {
        let bytes = &self.records.main[range.clone()];
        let (Some(first), Some(second), Some(third)) = (word(bytes, 0), word(bytes, 2), word(bytes, 4))
        else {
            return Ok(None);
        };
        let Some(&len) = bytes.get(fixed) else { return Ok(None) };
        let len = usize::from(len);
        let name = charset::decode(self.letters.usual, part(bytes, fixed + 1, len)).into_owned();
        let (kind, base) = ((second & 15) as u8, second >> 4);
        // Behind the name and its zero are lists for what it is a style of.
        let mut found = [0..0, 0..0, 0..0];
        let mut from = fixed + 1 + len + 1;
        let order: &[usize] = if kind == 1 { &[1, 2] } else { &[2] };
        for &which in order.iter().take(usize::from(third & 15)) {
            from += from % 2;
            let Some(len) = word(bytes, from).map(usize::from) else { break };
            let end = (from + 2 + len).min(bytes.len());
            // What is said of paragraphs begins with the number of the style.
            let start = (from + 2 + if which == 1 { 2 } else { 0 }).min(end);
            found[which] = range.start + start..range.start + end;
            from += 2 + len;
        }
        let mut said = [0..0, 0..0, 0..0];
        for (said, found) in said.iter_mut().zip(found) {
            *said = self.said_in_table(found, budget)?;
        }
        Ok(Some(StyleOf {
            known: first & 0xfff,
            kind,
            base: Some(base).filter(|&base| base != NO_STYLE),
            next: third >> 4,
            name,
            said,
        }))
    }

    /// Finds the font of each style, which says how its letters are to be read.
    fn find_style_fonts(&mut self, budget: &mut Budget) -> Result<(), Error> {
        const DEEPEST: usize = 30;
        let styles = &self.records.styles;
        budget.memory(2 * styles.len() * size_of::<Option<u16>>())?;
        let own = |style: &Option<StyleOf>| {
            let said = self.table.get(style.as_ref()?.said[2].clone())?;
            Said::of(said).font
        };
        let own: Vec<Option<u16>> = styles.iter().map(own).collect();
        for at in 0..styles.len() {
            budget.work(DEEPEST)?;
            let mut chain = std::iter::successors(Some(at), |&at| {
                styles.get(at)?.as_ref()?.base.map(usize::from).filter(|&base| base < styles.len())
            });
            let font = chain.by_ref().take(DEEPEST).find_map(|at| own[at]);
            self.style_fonts.push(font);
        }
        Ok(())
    }

    fn sections(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.whole(table::SECTIONS);
        let main = &self.records.main;
        let places = Places::new(&main[range], 12);
        budget.memory(places.len * size_of::<SectionOf>())?;
        let mut found: Vec<(Range<u32>, Range<usize>)> = Vec::new();
        for i in 0..places.len {
            let chars = places.start(i)..places.start(i + 1);
            let at = long(places.item(i), 2).unwrap_or(u32::MAX) as usize;
            // One that is not there says nothing.
            let len = usize::from(word(main, at).filter(|&len| len < 0x8000).unwrap_or(0));
            let said = if len == 0 { 0..0 } else { at + 2..(at + 2 + len).min(main.len()) };
            if chars.start > chars.end {
                self.records.is_damaged = true;
                break;
            }
            found.push((chars, said));
        }
        for (chars, said) in found {
            let said = self.said(said, budget)?;
            self.records.sections.push(SectionOf { chars, said });
        }
        Ok(())
    }

    /// Names of places had a byte for a letter.
    fn place_names(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.whole(table::PLACE_NAMES);
        let names = &self.records.main[range];
        budget.work(names.len())?;
        budget.memory(3 * names.len())?;
        let from = self.table.len();
        self.table.extend([0xff, 0xff, 0, 0, 0, 0]);
        let (mut at, mut count) = (2, 0_u16);
        while let Some(&len) = names.get(at).filter(|_| count < u16::MAX) {
            let name = charset::decode(self.letters.usual, part(names, at + 1, len.into()));
            self.table.extend((name.encode_utf16().count() as u16).to_le_bytes());
            self.table.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
            (at, count) = (at + 1 + usize::from(len), count + 1);
        }
        self.table[from + 2..from + 4].copy_from_slice(&count.to_le_bytes());
        self.put_table(table::PLACE_NAMES, from);
        Ok(())
    }

    /// The texts of headers and footers. An old file has only those that its settings and sections say they have, and one more.
    fn bands(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.whole(table::BANDS);
        let settings = self.whole(table::SETTINGS);
        budget.memory(range.len())?;
        budget.work(range.len())?;
        let starts: Vec<u32> = self.records.main[range]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| u32::from_le_bytes(*bytes))
            .collect();
        // Those that part notes from the text.
        let first = self.records.main[settings].get(1).copied().unwrap_or(0);
        self.put_bands(&starts, first, budget)
    }

    /// Puts the starts of headers and footers where a file of Word 97 has them. `first` says which lines before notes there are.
    fn put_bands(&mut self, starts: &[u32], first: u8, budget: &mut Budget) -> Result<(), Error> {
        let Some(last) = starts.len().checked_sub(1).filter(|&last| last > 0) else { return Ok(()) };
        let mut has = vec![first];
        for section in &self.records.sections {
            let said = &self.added[section.said.start - self.len..section.said.end - self.len];
            budget.work(1 + said.len())?;
            has.push(prls(said).filter(|prl| prl.code == BANDS_CODE).last().map_or(0, |prl| prl.byte()));
        }
        budget.memory(has.len() * 32)?;
        let from = self.table.len();
        let mut at = 0;
        for (bits, bit) in has.iter().flat_map(|bits| (0..6).map(move |bit| (bits, bit))) {
            self.table.extend(starts[at].to_le_bytes());
            if bits >> bit & 1 != 0 && at + 1 < last {
                at += 1;
            }
        }
        // Where the last one ends, and the one more.
        self.table.extend(starts[at].to_le_bytes());
        self.table.extend(starts[last].to_le_bytes());
        self.put_table(table::BANDS, from);
        Ok(())
    }

    /// The pieces of the text as the file has them, with what is said of whole ones.
    fn pieces(&mut self, budget: &mut Budget) -> Result<Vec<Piece>, Error> {
        let is_wide = self.old.flags & OLD_EAST != 0;
        let width = if is_wide { 2 } else { 1 };
        let range = self.whole(table::PIECES);
        let total = self.old.part(Part::BoxesInBands).1;
        budget.work(range.len())?;
        budget.memory(2 * range.len())?;
        let (mut at, mut said, mut places) = (range.start, Vec::new(), None);
        while at < range.end {
            let rest = &self.records.main[at..range.end];
            match rest[0] {
                1 => {
                    let len = usize::from(word(rest, 1).unwrap_or(0));
                    said.push(at + 3..(at + 3 + len).min(range.end).max(at + 3));
                    at += 3 + len;
                }
                2 => {
                    let len = long(rest, 1).unwrap_or(0) as usize;
                    places = Some(at + 5..range.end.min((at + 5).saturating_add(len)));
                    break;
                }
                _ => break,
            }
        }
        for said in said {
            let said = self.said_in_table(said, budget)?;
            self.records.said.push(said);
        }
        let mut pieces = Vec::new();
        let mut have = 0;
        let mut put = |chars: Range<u32>, at: usize, said: u16| {
            let there = self.len.saturating_sub(at) / width;
            let count = chars.len().min(there) as u32;
            if count > 0 {
                pieces.push(Piece { chars: chars.start..chars.start + count, at, is_wide, said });
            }
            have = chars.start + count;
            count == chars.len() as u32
        };
        let mut is_whole = true;
        match places {
            Some(range) => {
                let places = Places::new(self.records.main.get(range).unwrap_or_default(), 8);
                let mut last = 0;
                for i in 0..places.len {
                    let chars = places.start(i)..places.start(i + 1);
                    let item = places.item(i);
                    let (Some(at), Some(said)) = (long(item, 2), word(item, 6)) else { break };
                    if chars.start < last || chars.end < chars.start {
                        is_whole = false;
                        break;
                    }
                    last = chars.end;
                    is_whole &= put(chars, at as usize, said);
                }
            }
            // A file that was not saved fast has its text in one.
            None => {
                let at = long(&self.records.main, 24).unwrap_or(0) as usize;
                is_whole = put(0..total, at, 0) && !self.old.is_fast();
            }
        }
        self.records.is_damaged |= !is_whole || have < total;
        Ok(pieces)
    }

    /// The numbers of the pages that say what characters or paragraphs look like.
    fn pages(&mut self, which: usize, budget: &mut Budget) -> Result<Vec<usize>, Error> {
        let range = self.whole(which);
        let main = &self.records.main;
        let places = Places::new(&main[range], 2);
        let head = PAGES_AT + if which == table::PARAS { 2 } else { 0 };
        let count = usize::from(word(main, head + 4).unwrap_or(0));
        let most = main.len() / PAGE;
        budget.memory(8 * places.len.max(count.min(most)))?;
        // Word 6 often names only the first one: the others follow it.
        if places.len < count {
            let first = usize::from(word(main, head).unwrap_or(0));
            return Ok((first..first + count.min(most)).collect());
        }
        Ok((0..places.len).filter_map(|i| word(places.item(i), 0)).map(usize::from).collect())
    }

    /// What is said of characters or of paragraphs, by the bytes of the old text.
    fn runs(&mut self, which: usize, budget: &mut Budget) -> Result<Vec<Run>, Error> {
        let is_paras = which == table::PARAS;
        let each = if is_paras { 7 } else { 1 };
        let mut runs: Vec<Run> = Vec::new();
        for number in self.pages(which, budget)? {
            let start = number * PAGE;
            let count = match self.records.main.get(start..start + PAGE) {
                Some(page) => usize::from(page[PAGE - 1]),
                None => 0,
            };
            budget.work(PAGE)?;
            if count == 0 || count * (4 + each) + 4 > PAGE - 1 {
                self.records.is_damaged = true;
                continue;
            }
            // Runs that look the same have it said in the same place.
            let mut known: Vec<(usize, u16, Range<usize>)> = Vec::new();
            for k in 0..count {
                let page = &self.records.main[start..start + PAGE];
                let bytes = [k, k + 1].map(|k| long(page, 4 * k).unwrap_or(0) as usize);
                let at = 2 * usize::from(page[4 * (count + 1) + k * each]);
                if bytes[0] >= bytes[1] {
                    self.records.is_damaged = true;
                    continue;
                }
                let (style, said) = match known.iter().find(|known| known.0 == at) {
                    _ if at == 0 => (0, 0..0),
                    Some((_, style, said)) => (*style, said.clone()),
                    None => {
                        let len = usize::from(page[at]) * if is_paras { 2 } else { 1 };
                        let end = (at + 1 + len).min(PAGE - 1);
                        let style = if is_paras { word(&page[..end], at + 1).unwrap_or(0) } else { 0 };
                        let from = (at + if is_paras { 3 } else { 1 }).min(end);
                        let said = self.said(start + from..start + end, budget)?;
                        known.push((at, style, said.clone()));
                        (style, said)
                    }
                };
                budget.memory(size_of::<Run>())?;
                runs.push(Run { bytes: bytes[0]..bytes[1], style, said });
            }
        }
        self.records.is_damaged |= !in_order(&mut runs);
        Ok(runs)
    }

    fn text(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let pieces = self.pieces(budget)?;
        let chars = self.runs(table::CHARS, budget)?;
        let paras = self.runs(table::PARAS, budget)?;
        self.weave(pieces, &chars, &paras, budget)
    }

    /// Puts the text behind the stream in its order, with two bytes for each character, and what is said of it with it.
    fn weave(
        &mut self,
        pieces: Vec<Piece>,
        chars: &[Run],
        paras: &[Run],
        budget: &mut Budget,
    ) -> Result<(), Error> {
        self.added.resize(self.added.len().next_multiple_of(2), 0);
        for piece in pieces {
            let old = piece.bytes();
            let width = piece.width();
            budget.work(old.len())?;
            budget.memory(2 * piece.chars.len() + size_of::<Piece>())?;
            let start = self.len + self.added.len();
            let new = |at: usize| start + (at.clamp(old.start, old.end) - old.start) / width * 2;
            let of_piece = self.of_piece(piece.said);
            let mut place = paras.partition_point(|run| run.bytes.end <= old.start);
            let mut at = old.start;
            // The text up to a place, whose looks are in one stretch of the page.
            let mut lay = |to: usize, said: Said, maker: &mut Self| {
                while at < to {
                    let run = paras.get(place).filter(|run| run.bytes.start < to);
                    let (stop, number) = match run {
                        Some(run) if run.bytes.start > at => (run.bytes.start, 0),
                        Some(run) => (run.bytes.end.min(to), run.style),
                        None => (to, 0),
                    };
                    let of = |style: u16| maker.style_fonts.get(usize::from(style)).copied().flatten();
                    let font = said.font.or_else(|| of(said.style?)).or_else(|| of(number));
                    let font = font.unwrap_or(maker.records.usual_fonts[0]);
                    let next = maker.records.main[..old.end].get(stop).copied();
                    let look =
                        LetterLook { font, is_of_mac: said.is_of_mac, is_special: said.is_special, next };
                    let bytes = &maker.records.main[at..stop];
                    maker.letters.put(bytes, piece.is_wide, look, &mut maker.added);
                    if run.is_some_and(|run| run.bytes.end <= stop) {
                        place += 1;
                    }
                    at = stop;
                }
            };
            let first = chars.partition_point(|run| run.bytes.end <= old.start);
            for run in chars[first..].iter().take_while(|run| run.bytes.start < old.end) {
                budget.memory(size_of::<Run>())?;
                budget.work(1 + run.said.len())?;
                lay(run.bytes.start, of_piece, self);
                let from = run.said.start.saturating_sub(self.len);
                let said = Said::of(part(&self.added, from, run.said.len())).below(of_piece);
                lay(run.bytes.end.min(old.end), said, self);
                let bytes = new(run.bytes.start)..new(run.bytes.end);
                self.records.chars.push(Run { bytes, style: 0, said: run.said.clone() });
            }
            lay(old.end, of_piece, self);
            let first = paras.partition_point(|run| run.bytes.end <= old.start);
            for run in paras[first..].iter().take_while(|run| run.bytes.start < old.end) {
                budget.memory(size_of::<Run>())?;
                let bytes = new(run.bytes.start)..new(run.bytes.end);
                self.records.paras.push(Run { bytes, style: run.style, said: run.said.clone() });
            }
            self.records.pieces.push(Piece { at: start, is_wide: true, ..piece });
        }
        Ok(())
    }

    fn of_piece(&self, said: u16) -> Said {
        let range = self.records.said.get(usize::from(said >> 1)).filter(|_| said & 1 != 0);
        range.and_then(|range| self.table.get(range.clone())).map(Said::of).unwrap_or_default()
    }
}

/// What changes say of how letters are to be read.
#[derive(Clone, Copy, Debug, Default)]
struct Said {
    font: Option<u16>,
    style: Option<u16>,
    is_of_mac: Option<bool>,
    is_special: bool,
}

impl Said {
    fn of(said: &[u8]) -> Said {
        let mut all = Said::default();
        for prl in prls(said) {
            match prl.code {
                0x4a4f => all.font = Some(prl.word()),
                0x4a30 => all.style = Some(prl.word()),
                0x0855 => all.is_special = prl.byte() != 0,
                0x6a03 => all.is_special = true,
                CHARSET => all.is_of_mac = (prl.byte() != 0).then(|| word(prl.operand, 1) == Some(MAC)),
                _ => {}
            }
        }
        all
    }

    /// With something else said on top of it.
    fn below(self, other: Said) -> Said {
        Said {
            font: other.font.or(self.font),
            style: other.style.or(self.style),
            is_of_mac: other.is_of_mac.or(self.is_of_mac),
            is_special: other.is_special || self.is_special,
        }
    }
}
