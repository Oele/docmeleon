//! Files of Word 3, 4 and 5 for the Macintosh: their tables, made into those that a file of Word 97 has.
//!
//! There is no description of these files. How they are made was found by looking at them, with the later formats beside it, and is in
//! docs/macword.md. They are no OLE files: all of a file is what the stream with the text is later on. Numbers have their highest byte
//! first, and what Word keeps in bits has these the other way round than on a PC.

mod codes;

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::Info;

use super::letters::{Letters, SIGN_OF_MAC};
use super::{BANDS_CODE, Maker, TABLES};
use crate::bytes::part;
use crate::fib::{Fib, table};
use crate::prl::prls;
use crate::records::{Font, Piece, Records, Run, SectionOf, StyleOf, in_order};
use codes::{Of, Translator, picture_at};

/// The first two bytes of a file of Word 1, which is not known.
const MARK_1: u16 = 0xfe32;
/// Those of Word 3.
const MARK_3: u16 = 0xfe34;
/// Those of Word 4 and 5.
const MARK_4: u16 = 0xfe37;

/// Word's own styles have the numbers from here to 255.
const FIRST_KNOWN: u8 = 223;
/// So many places the styles have here for Word's own, with the usual one.
const KNOWN: u16 = 33;
/// The number of no style.
const NO_STYLE: u8 = 0xde;
/// What Word 97 has for a style that is not one of its own.
const OF_THE_USER: u16 = 0xffe;
/// The font of text that says no other: New York.
const USUAL_FONT: u16 = 2;
/// The kind that the head of a picture gets here. It has no picture behind it, but says where that is.
pub(crate) const PICTURE: u16 = 0x4d61;
/// How long the head is that Word has before a picture, with the size to show; and the one behind that, with the size of the picture.
const PICTURE_HEADS: [usize; 2] = [14, 16];

fn word(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// Whether bytes are a file of Word 1 to 5 for the Macintosh.
pub(crate) fn is_of_mac(data: &[u8]) -> bool {
    matches!(word(data, 0), Some(MARK_1 | MARK_3 | MARK_4)) && data.len() >= 0x100
}

/// The tables of a file by their places in the list of its head, which is in all versions the same as far as Word 3 has it.
mod own {
    pub(super) const STYLES: usize = 1;
    pub(super) const FOOTNOTES: usize = 2;
    pub(super) const FOOTNOTE_TEXTS: usize = 3;
    pub(super) const SECTIONS: usize = 4;
    pub(super) const BANDS: usize = 8;
    pub(super) const CHARS: usize = 9;
    pub(super) const PARAS: usize = 10;
    pub(super) const PIECES_OF_3: usize = 14;
    pub(super) const SETTINGS: usize = 15;
    pub(super) const PIECES: usize = 18;
}

/// What the head of a file says.
struct Head {
    is_word_3: bool,
    /// Where the text starts.
    start: usize,
    /// The numbers that the pages, the margins and the notes of the document have.
    settings: Range<usize>,
    /// Where the first table is said to be.
    tables: usize,
}

impl Head {
    fn read(main: &[u8]) -> Result<Head, Error> {
        let start = |at: usize| long(main, at).unwrap_or(0) as usize;
        match word(main, 0) {
            Some(MARK_3) => {
                Ok(Head { is_word_3: true, start: start(0x78), settings: 0xac..0xcc, tables: 0x1e })
            }
            Some(MARK_4) => {
                let settings = place(main, 0x40 + 6 * own::SETTINGS);
                Ok(Head { is_word_3: false, start: start(0x14), settings, tables: 0x40 })
            }
            Some(MARK_1) => Err(Error::UnsupportedVersion),
            _ => Err(Error::NotThisFormat),
        }
    }

    /// The lengths of the pages with looks.
    fn page(&self) -> usize {
        if self.is_word_3 { 128 } else { 512 }
    }
}

/// A place in the file as its head says it: where, and how long.
fn place(main: &[u8], at: usize) -> Range<usize> {
    let from = long(main, at).unwrap_or(0) as usize;
    from..from + usize::from(word(main, at + 4).unwrap_or(0))
}

/// What the head says, as that of a later file.
pub(crate) fn fib(main: &[u8]) -> Result<Fib, Error> {
    let head = Head::read(main)?;
    let lengths_at = if head.is_word_3 { 0x7c } else { 0x24 };
    let length = |k: usize| long(main, lengths_at + 4 * k).filter(|&n| n < 0x8000_0000).unwrap_or(0);
    let is_fast = !head.is_word_3 && word(main, 10).unwrap_or(0) & 0x2000 != 0;
    Ok(Fib {
        version: if head.is_word_3 { 3 } else { word(main, 2).unwrap_or(0).clamp(4, 99) },
        flags: if is_fast { 4 } else { 0 },
        lengths: [length(0), length(1), length(2), 0, 0, 0, 0, 0],
        tables: Vec::new(),
    })
}

/// A table of places in the text, with something for each stretch between two of them.
struct Places<'t> {
    bytes: &'t [u8],
    size: usize,
    len: usize,
}

impl<'t> Places<'t> {
    fn new(bytes: &'t [u8], size: usize) -> Places<'t> {
        Places { bytes, size, len: bytes.len().saturating_sub(4) / (4 + size) }
    }

    fn start(&self, at: usize) -> u32 {
        long(self.bytes, 4 * at).unwrap_or(0)
    }

    fn item(&self, at: usize) -> &'t [u8] {
        part(self.bytes, 4 * (self.len + 1) + at * self.size, self.size)
    }
}

struct Mac<'a> {
    maker: Maker<'a>,
    head: Head,
    /// The names of fonts that the file says, by their numbers.
    names: HashMap<u16, String>,
    /// The places of the fonts that are used, by their numbers.
    fonts: HashMap<u16, u16>,
    /// Where the heads of pictures are that were made, by where these are in the file.
    pictures: HashMap<u32, u32>,
    /// The changes of whole pieces that were said in the short form, with their places in the list of the long ones.
    short: HashMap<u16, u16>,
}

/// Makes the tables of a file.
pub(crate) fn records<'a>(main: Cow<'a, [u8]>, budget: &mut Budget) -> Result<Records<'a>, Error> {
    let (head, fib, len) = (Head::read(&main)?, fib(&main)?, main.len());
    let mut letters = Letters::new(0, true);
    letters.is_with_signs = true;
    let mut maker = Maker {
        old: fib.clone(),
        records: Records { main, fib, ..Records::default() },
        added: Vec::new(),
        len,
        table: Vec::new(),
        is_from_right: false,
        letters,
        style_fonts: Vec::new(),
    };
    maker.records.fib.tables = vec![(0, 0); TABLES];
    let mut mac = Mac {
        maker,
        head,
        names: HashMap::new(),
        fonts: HashMap::new(),
        pictures: HashMap::new(),
        short: HashMap::new(),
    };
    mac.names(budget)?;
    let first = mac.settings();
    mac.styles(budget)?;
    mac.sections(budget)?;
    let bands = mac.starts(own::BANDS, budget)?;
    mac.maker.put_bands(&bands, first, budget)?;
    mac.text(budget)?;
    mac.info();
    mac.maker.finish(budget)
}

impl<'a> Mac<'a> {
    fn main(&self) -> &[u8] {
        &self.maker.records.main[..self.maker.len]
    }

    /// Where a table is, as far as it is there.
    fn whole(&mut self, which: usize) -> Range<usize> {
        let range = place(self.main(), self.head.tables + 6 * which);
        let len = self.maker.len;
        self.maker.records.is_damaged |= range.end > len && !range.is_empty();
        range.start.min(len)..range.end.min(len)
    }

    /// A table that has places only.
    fn starts(&mut self, which: usize, budget: &mut Budget) -> Result<Vec<u32>, Error> {
        let range = self.whole(which);
        budget.memory(range.len())?;
        budget.work(range.len())?;
        let bytes = &self.main()[range];
        Ok(bytes.as_chunks::<4>().0.iter().map(|bytes| u32::from_be_bytes(*bytes)).collect())
    }

    /// The names of the fonts, which only Word 5 has in its files.
    fn names(&mut self, budget: &mut Budget) -> Result<(), Error> {
        const WORD_5: u16 = 0x23;
        if self.maker.old.version < WORD_5 {
            return Ok(());
        }
        let main = &self.maker.records.main;
        let names = place(main, 0xc2);
        let names = part(main, names.start, names.len());
        budget.work(names.len())?;
        budget.memory(8 * names.len())?;
        let mut at = 2;
        while let (Some(number), Some(&len)) = (word(names, at + 2), names.get(at + 4)) {
            let name = charset::decode(charset::MAC_ROMAN, part(names, at + 5, len.into()));
            if !name.trim().is_empty() {
                self.names.insert(number, name.trim().to_owned());
            }
            at += 5 + usize::from(len);
        }
        Ok(())
    }

    /// What the document says of its pages and its notes, as Word 6 has that. Gives the bits for the lines before notes.
    fn settings(&mut self) -> u8 {
        let main = self.main();
        let own = part(main, self.head.settings.start, self.head.settings.len());
        let own = |at: usize| word(own, at).unwrap_or(0);
        let bits = own(16);
        let mut new = vec![0; 88];
        let mut put = |at: usize, number: u16| new[at..at + 2].copy_from_slice(&number.to_le_bytes());
        // Whether even pages have headers of their own, and whether no line of a paragraph stands alone.
        put(0, bits >> 15 | bits >> 13 & 2);
        // Where the numbers of notes start again, and the first one.
        let notes = own(18);
        put(2, notes >> 14 | (notes & 0x3fff) << 2);
        // Whether the margins of even pages are those of odd ones in a mirror.
        put(6, own(26) >> 15 << 5);
        put(10, own(14));
        put(52, 1 << 2);
        let from = self.maker.table.len();
        self.maker.table.extend(new);
        self.maker.put_table(table::SETTINGS, from);
        bits as u8
    }

    /// Puts changes behind others as Word 97 has them.
    fn changes(&mut self, range: Range<usize>, of: Of, budget: &mut Budget) -> Result<Vec<u8>, Error> {
        budget.work(1 + range.len())?;
        budget.memory(4 * range.len())?;
        let mut out = Vec::new();
        self.translate(&mut out, |mac, translator| {
            translator.changes(mac.get(range).unwrap_or_default(), of)
        });
        Ok(out)
    }

    /// What is said of characters, as changes.
    fn look(
        &mut self,
        range: Range<usize>,
        picture: Option<u32>,
        budget: &mut Budget,
    ) -> Result<Vec<u8>, Error> {
        budget.work(1 + range.len())?;
        budget.memory(64)?;
        let mut out = Vec::new();
        self.translate(&mut out, |main, translator| {
            translator.look(main.get(range).unwrap_or_default(), picture);
            true
        });
        Ok(out)
    }

    fn translate(&mut self, out: &mut Vec<u8>, work: impl FnOnce(&[u8], &mut Translator) -> bool) {
        let Mac { maker, head, names, fonts, .. } = self;
        let Maker { records, letters, len, .. } = maker;
        let Records { main, fonts: list, is_damaged, .. } = records;
        let mut font = |number: u16| {
            *fonts.entry(number).or_insert_with(|| {
                let name = names.get(&number).map(String::as_str).or_else(|| mac_font::name(number));
                let name = name.unwrap_or_default().to_owned();
                let has_signs =
                    mac_font::number(&name).is_some_and(|(number, _)| mac_font::has_signs(number));
                letters.pages.push(has_signs.then_some(1252));
                list.push(Font {
                    pitch: u8::from(mac_font::is_monospaced(number) && !name.is_empty()),
                    charset: if has_signs { 2 } else { 77 },
                    name,
                    ..Font::default()
                });
                list.len() as u16 - 1
            })
        };
        let mut translator = Translator { is_word_3: head.is_word_3, font: &mut font, out };
        *is_damaged |= !work(&main[..*len], &mut translator);
    }

    /// Puts what was made behind the stream with the text, and says where it is.
    fn add(&mut self, new: &[u8]) -> Range<usize> {
        let from = self.maker.len + self.maker.added.len();
        self.maker.added.extend(new);
        from..from + new.len()
    }

    /// The same behind the tables.
    fn add_to_table(&mut self, new: &[u8]) -> Range<usize> {
        let from = self.maker.table.len();
        self.maker.table.extend(new);
        from..from + new.len()
    }

    /// The styles: three lists with their names, their characters and their paragraphs, and a list of which style comes next and which
    /// is under each. First come those of Word itself, as many as the first number says.
    fn styles(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let sheet = self.whole(own::STYLES);
        budget.work(sheet.len())?;
        let main = self.main();
        let known = usize::from(word(&main[..sheet.end], sheet.start).unwrap_or(0));
        let mut at = sheet.start + 2;
        let mut lists: [Vec<Option<Range<usize>>>; 3] = Default::default();
        for list in &mut lists {
            let end = (at + usize::from(word(&main[..sheet.end], at).unwrap_or(0))).min(sheet.end);
            at += 2;
            while at < end && list.len() < 256 {
                let len = usize::from(main[at]);
                list.push((len != 0xff).then(|| at + 1..(at + 1 + len).min(end)));
                at += 1 + if len == 0xff { 0 } else { len };
            }
            at = end.max(at);
        }
        let pairs = part(&main[..sheet.end], at + 2, 512).to_vec();
        let [names, chars, paras] = lists;
        let count = names.len().max(chars.len()).max(paras.len());
        budget.memory(256 * size_of::<Option<StyleOf>>())?;
        let usual = self.font(USUAL_FONT);
        self.maker.records.usual_fonts = [usual, usual, usual, 0xffff];
        for k in 0..count {
            let number = if k < known { 256 - known.min(256) + k } else { k - known };
            let Ok(number) = u8::try_from(number) else { continue };
            let all = [&names, &chars, &paras].map(|list| list.get(k).cloned().flatten());
            if all.iter().all(Option::is_none) {
                continue;
            }
            let [name, chars, paras] = all.map(Option::unwrap_or_default);
            let name = charset::decode(charset::MAC_ROMAN, &self.main()[name]).into_owned();
            let paras = self.said_of_para(paras).1;
            let paras = self.changes(paras, Of::Text, budget)?;
            let chars = self.look(chars, None, budget)?;
            let pair = pairs.get(2 * k..2 * k + 2).unwrap_or(&[0, NO_STYLE]);
            let style = StyleOf {
                known: known_as(number).unwrap_or(OF_THE_USER),
                kind: 1,
                base: Some(pair[1]).filter(|base| *base != NO_STYLE).map(codes::style),
                next: codes::style(pair[0]),
                name: if number == FIRST_KNOWN + 1 { "PostScript".into() } else { name },
                said: [0..0, self.add_to_table(&paras), self.add_to_table(&chars)],
            };
            let at = usize::from(codes::style(number));
            let styles = &mut self.maker.records.styles;
            if styles.len() <= at {
                styles.resize(at + 1, None);
            }
            styles[at] = Some(style);
        }
        self.maker.records.is_damaged |= count == 0;
        // The usual one can have nothing to say.
        if self.maker.records.styles.first().is_none_or(Option::is_none) {
            let usual = StyleOf {
                known: 0,
                kind: 1,
                base: None,
                next: 0,
                name: String::new(),
                said: Default::default(),
            };
            self.maker.records.styles.resize(self.maker.records.styles.len().max(1), None);
            self.maker.records.styles[0] = Some(usual);
        }
        self.maker.find_style_fonts(budget)
    }

    fn font(&mut self, number: u16) -> u16 {
        let mut place = 0;
        self.translate(&mut Vec::new(), |_, translator| {
            place = (translator.font)(number);
            true
        });
        place
    }

    /// Takes what is said of a paragraph apart: the number of its style, something on how high it was, and changes.
    fn said_of_para(&self, said: Range<usize>) -> (u8, Range<usize>) {
        let style = self.main().get(said.start).copied().filter(|_| !said.is_empty()).unwrap_or(0);
        let before = if self.head.is_word_3 { 3 } else { 7 };
        (style, (said.start + before).min(said.end)..said.end)
    }

    /// The sections. What the document says of its pages is said of each.
    fn sections(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.whole(own::SECTIONS);
        let main = self.main();
        let settings = part(main, self.head.settings.start, self.head.settings.len());
        let mut pages = Vec::new();
        for (code, at) in
            [(0xb01f_u16, 2), (0xb020, 0), (0xb021, 6), (0xb022, 10), (0x9023, 4), (0x9024, 8), (0xb025, 12)]
        {
            if let Some(number) = word(settings, at) {
                pages.extend(code.to_le_bytes());
                pages.extend(number.to_le_bytes());
            }
        }
        let places = Places::new(&main[range], 6);
        budget.memory(places.len * (size_of::<SectionOf>() + pages.len() + 24))?;
        let mut found: Vec<(Range<u32>, Range<usize>)> = Vec::new();
        for i in 0..places.len {
            let chars = places.start(i)..places.start(i + 1);
            let at = long(places.item(i), 2).unwrap_or(u32::MAX) as usize;
            // One that is not there says nothing.
            let len = main.get(at).copied().map_or(0, usize::from);
            let said = if len == 0 { 0..0 } else { at + 1..(at + 1 + len).min(main.len()) };
            if chars.start > chars.end {
                self.maker.records.is_damaged = true;
                break;
            }
            found.push((chars, said));
        }
        if found.is_empty() {
            found.push((0..self.maker.old.lengths[0], 0..0));
        }
        let mut sections = Vec::new();
        for (chars, said) in found {
            sections.push((chars, self.changes(said, Of::Sections, budget)?));
        }
        // A file can have one text and not say what it is. Then it is the usual header.
        let says = |said: &[u8]| prls(said).any(|prl| prl.code == BANDS_CODE);
        if place(self.main(), self.head.tables + 6 * own::BANDS).len() == 12
            && !sections.iter().any(|(_, said)| says(said))
            && let Some((_, said)) = sections.first_mut()
        {
            codes::put_bands(said);
        }
        for (chars, own) in sections {
            let from = self.add(&pages).start;
            let said = from..self.add(&own).end;
            self.maker.records.sections.push(SectionOf { chars, said });
        }
        Ok(())
    }

    /// The pieces of the text, with what is said of whole ones.
    fn pieces(&mut self, budget: &mut Budget) -> Result<Vec<Piece>, Error> {
        let which = if self.head.is_word_3 { own::PIECES_OF_3 } else { own::PIECES };
        let range = self.whole(which);
        let total = self.maker.old.lengths.iter().fold(0_u32, |sum, &n| sum.saturating_add(n));
        budget.work(range.len())?;
        budget.memory(2 * range.len())?;
        let (mut at, mut said, mut places) = (range.start, Vec::new(), None);
        while at < range.end {
            let rest = &self.main()[at..range.end];
            let len = usize::from(word(rest, 1).unwrap_or(0));
            let own = (at + 3).min(range.end)..(at + 3 + len).min(range.end);
            match rest[0] {
                1 => {
                    at = own.end;
                    said.push(own);
                }
                2 => {
                    places = Some(own);
                    break;
                }
                _ => break,
            }
        }
        for said in said {
            let new = self.changes(said, Of::Text, budget)?;
            let said = self.add_to_table(&new);
            self.maker.records.said.push(said);
        }
        let len = self.maker.len;
        let there = |chars: Range<u32>, at: usize| chars.len().min(len.saturating_sub(at)) as u32;
        let Some(range) = places else {
            // A file that was not saved fast has its text in one.
            let (at, count) = (self.head.start, there(0..total, self.head.start));
            self.maker.records.is_damaged |= count < total || self.maker.old.is_fast();
            return Ok(vec![Piece { chars: 0..count, at, is_wide: false, said: 0 }]);
        };
        let places = Places::new(&self.main()[range], 8);
        let all: Vec<(Range<u32>, usize, u16)> = (0..places.len)
            .map_while(|i| {
                let item = places.item(i);
                Some((places.start(i)..places.start(i + 1), long(item, 2)? as usize, word(item, 6)?))
            })
            .collect();
        budget.memory(all.len() * size_of::<Piece>())?;
        let (mut pieces, mut last, mut is_whole) = (Vec::new(), 0, true);
        for (chars, at, said) in all {
            if chars.start != last || chars.end < chars.start {
                is_whole = false;
                break;
            }
            let count = there(chars.clone(), at);
            is_whole &= count == chars.len() as u32;
            last = chars.end;
            if count > 0 {
                let said = self.of_piece(said, budget)?;
                pieces.push(Piece { chars: chars.start..chars.start + count, at, is_wide: false, said });
            }
        }
        self.maker.records.is_damaged |= !is_whole || last < total;
        Ok(pieces)
    }

    /// What is said of a piece: the number of a row of changes, or one change with an operand of one byte. That one is made a row.
    fn of_piece(&mut self, said: u16, budget: &mut Budget) -> Result<u16, Error> {
        if said & 0x8000 != 0 {
            return Ok(said << 1 | 1);
        }
        if said & 0x7f00 == 0 {
            return Ok(0);
        }
        if let Some(known) = self.short.get(&said) {
            return Ok(*known);
        }
        budget.memory(64)?;
        let bytes = said.to_be_bytes();
        let mut new = Vec::new();
        self.translate(&mut new, |_, translator| translator.changes(&bytes, Of::Text));
        let range = self.add_to_table(&new);
        let place = self.maker.records.said.len();
        self.maker.records.said.push(range);
        let place = u16::try_from(2 * place + 1).unwrap_or(0);
        self.short.insert(said, place);
        Ok(place)
    }

    /// What is said of characters or of paragraphs, by the bytes of the text.
    fn runs(&mut self, which: usize, budget: &mut Budget) -> Result<Vec<Run>, Error> {
        let range = self.whole(which);
        let places = Places::new(&self.main()[range], 2);
        budget.memory(8 * places.len)?;
        let numbers: Vec<usize> =
            (0..places.len).filter_map(|i| word(places.item(i), 0)).map(usize::from).collect();
        let size = self.head.page();
        let mut runs: Vec<Run> = Vec::new();
        for number in numbers {
            let start = number * size;
            budget.work(size)?;
            let count = self.main().get(start + size - 1).map_or(0, |&count| usize::from(count));
            if count == 0 || count * 5 + 4 > size - 1 {
                self.maker.records.is_damaged = true;
                continue;
            }
            // Runs that look the same have it said in the same place.
            let mut known: HashMap<usize, (u16, Range<usize>)> = HashMap::new();
            for k in 0..count {
                let page = &self.main()[start..start + size];
                let bytes = [k, k + 1].map(|k| long(page, 4 * k).unwrap_or(0) as usize);
                let at = usize::from(page[4 * (count + 1) + k]) * if self.head.is_word_3 { 1 } else { 2 };
                if bytes[0] >= bytes[1] {
                    self.maker.records.is_damaged = true;
                    continue;
                }
                budget.memory(size_of::<Run>())?;
                let own = if at == 0 || at >= size - 1 {
                    0..0
                } else {
                    let len = usize::from(page[at]);
                    let is_half = which == own::PARAS && !self.head.is_word_3;
                    start + at + 1..start + (at + 1 + len * if is_half { 2 } else { 1 }).min(size - 1)
                };
                let is_picture = which == own::CHARS && self.main().get(bytes[0]) == Some(&1);
                let picture = picture_at(&self.main()[own.clone()]).filter(|_| is_picture);
                let (style, said) = match known.get(&at) {
                    Some(known) if picture.is_none() => known.clone(),
                    _ => {
                        let (style, new) = if which == own::PARAS {
                            let (style, said) = self.said_of_para(own);
                            (codes::style(style), self.changes(said, Of::Text, budget)?)
                        } else {
                            let picture = match picture {
                                Some(at) => Some(self.picture(at, budget)?),
                                None => None,
                            };
                            (0, self.look(own, picture, budget)?)
                        };
                        let new = (style, self.add(&new));
                        known.insert(at, new.clone());
                        new
                    }
                };
                runs.push(Run { bytes: bytes[0]..bytes[1], style, said });
            }
        }
        self.maker.records.is_damaged |= !in_order(&mut runs);
        Ok(runs)
    }

    /// Makes the head that Word 97 has for a picture, and says where it is.
    ///
    /// Word for the Macintosh has a rectangle for what is seen, and behind it for each thing in it, of which there is always one, its
    /// length, its rectangle and itself: a picture of the Macintosh without its first 512 bytes.
    fn picture(&mut self, at: u32, budget: &mut Budget) -> Result<u32, Error> {
        if let Some(known) = self.pictures.get(&at) {
            return Ok(*known);
        }
        budget.memory(256)?;
        let from = at as usize;
        let [first, second] = PICTURE_HEADS;
        let main = self.main();
        let of = |at: usize| word(main, from + at).map_or(0, |n| i32::from(n as i16));
        let seen = [6, 8, 10, 12].map(of);
        let whole = [8, 10, 12, 14].map(|at| of(first + at));
        let len = long(main, from + first).unwrap_or(0) as usize;
        let len = len.saturating_sub(second).min(main.len().saturating_sub(from + first + second));
        let twips = |points: i32| (20 * points).clamp(i16::MIN.into(), i16::MAX.into()) as i16;
        let size =
            [whole[3] - whole[1], whole[2] - whole[0]].map(|points| (20 * points).clamp(0, 0xffff) as u16);
        // At the left, at the top, at the right and at the bottom.
        let cut = [seen[1] - whole[1], seen[0] - whole[0], whole[3] - seen[3], whole[2] - seen[2]].map(twips);
        let mut head = [0; 68];
        let mut put = |at: usize, bytes: &[u8]| head[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &68_u32.to_le_bytes());
        put(4, &68_u16.to_le_bytes());
        put(6, &PICTURE.to_le_bytes());
        put(14, &((from + first + second) as u32).to_le_bytes());
        put(18, &(len as u32).to_le_bytes());
        for (k, size) in size.into_iter().enumerate() {
            put(28 + 2 * k, &size.to_le_bytes());
            put(32 + 2 * k, &1000_u16.to_le_bytes());
        }
        for (k, cut) in cut.into_iter().enumerate() {
            put(36 + 2 * k, &cut.to_le_bytes());
        }
        let new = self.add(&head).start as u32;
        self.pictures.insert(at, new);
        Ok(new)
    }

    /// The tables of the footnotes. In Word 97 each says whether it has a number or another mark.
    fn notes(&mut self, pieces: &[Piece], budget: &mut Budget) -> Result<(), Error> {
        const NUMBER: u8 = 5;
        let marks = self.starts(own::FOOTNOTES, budget)?;
        let texts = self.starts(own::FOOTNOTE_TEXTS, budget)?;
        if marks.len() < 2 || texts.len() < 2 {
            return Ok(());
        }
        budget.memory(6 * marks.len() + 4 * texts.len())?;
        let from = self.maker.table.len();
        self.maker.table.extend(marks.iter().flat_map(|at| at.to_le_bytes()));
        for mark in &marks[..marks.len() - 1] {
            let piece = pieces.partition_point(|piece| piece.chars.end <= *mark);
            let piece = pieces.get(piece).filter(|piece| piece.chars.contains(mark));
            let at = piece.map(|piece| piece.at + (mark - piece.chars.start) as usize);
            let is_number = at.and_then(|at| self.main().get(at)) == Some(&NUMBER);
            self.maker.table.extend(u16::from(is_number).to_le_bytes());
        }
        self.maker.put_table(table::FOOTNOTES, from);
        let from = self.maker.table.len();
        self.maker.table.extend(texts.iter().flat_map(|at| at.to_le_bytes()));
        self.maker.put_table(table::FOOTNOTE_TEXTS, from);
        Ok(())
    }

    fn text(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let pieces = self.pieces(budget)?;
        self.notes(&pieces, budget)?;
        let chars = self.runs(own::CHARS, budget)?;
        let paras = self.runs(own::PARAS, budget)?;
        self.maker.weave(pieces, &chars, &paras, budget)
    }

    /// The title and the like, which only Word 5 has.
    fn info(&mut self) {
        const WORD_5: u16 = 0x23;
        if self.maker.old.version < WORD_5 {
            return;
        }
        let main = self.main();
        let texts = place(main, 0xd4);
        let texts = part(main, texts.start, texts.len());
        let mut at = 2;
        let mut next = || {
            let len = usize::from(*texts.get(at)?);
            let text = charset::decode(charset::MAC_ROMAN, part(texts, at + 1, len));
            at += 1 + len;
            Some(text.trim().to_owned()).filter(|text| !text.is_empty())
        };
        let [title, subject, author, _version, keywords] = [(); 5].map(|()| next());
        self.maker.records.info = Info { title, subject, author, keywords, comment: None };
    }
}

/// The number that Word 97 has for a style of Word's own. The order is that of its list of names in the menu of Word 4: headings, the
/// text of footnotes, their numbers, header, footer, page number, line number, seven for an index, nine for a table of contents, and
/// one for what the printer is told.
fn known_as(number: u8) -> Option<u16> {
    Some(match number {
        0 => 0,
        247..=255 => 256 - u16::from(number),
        246 => 29,
        245 => 38,
        244 => 31,
        243 => 32,
        242 => 41,
        241 => 40,
        234..=240 => 250 - u16::from(number),
        225..=233 => 252 - u16::from(number),
        _ => return None,
    })
}

/// What stands in the text for a sign that is not a letter: the page number, the date, the time. None for one that is not known.
pub(crate) fn sign(unit: u16) -> Option<u8> {
    unit.checked_sub(SIGN_OF_MAC).and_then(|sign| u8::try_from(sign).ok())
}
