//! Files of Word 1 and 2 for Windows, and of Word 3, 4 and 5 for the Macintosh: their tables, made into those that a file of Word 97
//! has. They are no OLE files: all of a file is what the stream with the text is later on.
//!
//! There is no description of these files. How they are made was found by looking at them, with the later formats beside them, and is in
//! docs/winword.md and docs/macword.md. All have the same things in the same order, but on the Macintosh numbers have their highest byte
//! first, and what Word keeps in bits has these the other way round. What only one of the two has is in [`mac`] and [`windows`].

mod codes;
pub(crate) mod mac;
mod windows;

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::charset;

use super::letters::{Letters, Signs};
use super::{BANDS_CODE, Maker, TABLES};
use crate::bytes::part;
use crate::fib::{Fib, Kind, table};
use crate::prl::prls;
use crate::records::{Piece, Records, Run, SectionOf, StyleOf, in_order};
use codes::{Of, Translator, picture_at};

/// The first two bytes of a file of Word 1 for the Macintosh, which is not known.
const MARK_MAC_1: [u8; 2] = [0xfe, 0x32];
/// Those of Word 3 there, those of Word 4 and 5, and those of Word 1 and 2 for Windows.
const MARKS: [([u8; 2], Kind); 4] = [
    ([0xfe, 0x34], Kind::Mac3),
    ([0xfe, 0x37], Kind::Mac),
    ([0x9b, 0xa5], Kind::Windows1),
    ([0xdb, 0xa5], Kind::Windows2),
];
/// No head is shorter.
const SHORTEST: usize = 0x100;

/// Word's own styles have the numbers from here to 255.
const FIRST_KNOWN: u8 = 223;
/// So many places the styles have here for Word's own, with the usual one.
const KNOWN: u16 = 33;
/// The number of no style.
const NO_STYLE: u8 = 0xde;
/// What Word 97 has for a style that is not one of its own.
const OF_THE_USER: u16 = 0xffe;
/// So much of the settings of a document is made as Word 6 has it.
const SETTINGS: usize = 88;

/// Which of these formats a file has; none if it has another one or if it is of a version that is not read.
pub(crate) fn kind_of(data: &[u8]) -> Option<Kind> {
    let mark = data.get(..2).filter(|_| data.len() >= SHORTEST)?;
    MARKS.iter().find(|known| known.0 == mark).map(|known| known.1)
}

/// Whether bytes are a file of Word before Word 6, also if it is of one that is not read.
pub(crate) fn is_early(data: &[u8]) -> bool {
    kind_of(data).is_some() || data.len() >= SHORTEST && data.starts_with(&MARK_MAC_1)
}

/// How a file has its numbers.
impl Kind {
    fn word(self, data: &[u8], at: usize) -> Option<u16> {
        let bytes = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.is_of_mac() { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) })
    }

    fn long(self, data: &[u8], at: usize) -> Option<u32> {
        let bytes = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.is_of_mac() { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) })
    }

    /// The lengths of the pages with looks.
    fn page(self) -> usize {
        if self == Kind::Mac3 { 128 } else { 512 }
    }

    /// Where the list of tables starts in the head, and which tables are where in it, each with its place in that of Word 97. It is the
    /// same list, but on the Macintosh those are missing that Word had only for Windows.
    fn tables(self) -> (usize, &'static [(usize, usize)]) {
        const MAC: [(usize, usize); 9] = [
            (1, table::STYLES),
            (2, table::FOOTNOTES),
            (3, table::FOOTNOTE_TEXTS),
            (4, table::SECTIONS),
            (8, table::BANDS),
            (9, table::CHARS),
            (10, table::PARAS),
            (15, table::SETTINGS),
            (18, table::PIECES),
        ];
        const MAC_3: [(usize, usize); 8] =
            [MAC[0], MAC[1], MAC[2], MAC[3], MAC[4], MAC[5], MAC[6], (14, table::PIECES)];
        const WINDOWS_2: [(usize, usize); 17] = [
            (1, table::STYLES),
            (2, table::FOOTNOTES),
            (3, table::FOOTNOTE_TEXTS),
            (6, table::SECTIONS),
            (11, table::BANDS),
            (12, table::CHARS),
            (13, table::PARAS),
            (15, table::FONTS),
            (16, table::FIELDS),
            (17, table::FIELDS_IN_BANDS),
            (18, table::FIELDS_IN_FOOTNOTES),
            (21, table::PLACE_NAMES),
            (22, table::PLACE_STARTS),
            (23, table::PLACE_ENDS),
            (31, table::SETTINGS),
            (32, windows::TITLES),
            (33, table::PIECES),
        ];
        const WINDOWS_1: [(usize, usize); 17] = {
            let mut all = WINDOWS_2;
            // Word 2 has two more before these.
            let mut k = all.len() - 3;
            while k < all.len() {
                all[k].0 -= 2;
                k += 1;
            }
            all
        };
        match self {
            Kind::Mac3 => (0x1e, &MAC_3),
            Kind::Mac => (0x40, &MAC),
            Kind::Windows1 => (0x58, &WINDOWS_1),
            _ => (0x58, &WINDOWS_2),
        }
    }
}

/// A place in the file as its head says it: where, and how long.
fn place(kind: Kind, main: &[u8], at: usize) -> (u32, u32) {
    (kind.long(main, at).unwrap_or(0), kind.word(main, at + 4).unwrap_or(0).into())
}

/// What the head says, as that of a later file.
pub(crate) fn fib(main: &[u8]) -> Result<Fib, Error> {
    // Bits in the flags of a file for Windows: it was saved fast, and nobody can read it without a word.
    const FAST: u16 = 4;
    const LOCKED: u16 = 0x100;
    let Some(kind) = kind_of(main) else {
        return Err(if is_early(main) { Error::UnsupportedVersion } else { Error::NotThisFormat });
    };
    let first = kind.word(main, 2).unwrap_or(0);
    let bits = kind.word(main, 10).unwrap_or(0);
    let (version, flags, lengths_at, parts) = match kind {
        Kind::Mac3 => (3, 0, 0x7c, 3),
        Kind::Mac => (first.clamp(4, 99), if bits & 0x2000 != 0 { FAST } else { 0 }, 0x24, 3),
        _ => (first, bits, 0x34, 5),
    };
    if !kind.is_of_mac() && flags & LOCKED != 0 {
        return Err(Error::Protected);
    }
    let length = |k: usize| kind.long(main, lengths_at + 4 * k).filter(|&n| n < 0x8000_0000).unwrap_or(0);
    let mut lengths = [0; 8];
    (0..parts).for_each(|k| lengths[k] = length(k));
    let mut tables = vec![(0, 0); TABLES];
    let (first, all) = kind.tables();
    for (own, new) in all {
        tables[*new] = place(kind, main, first + 6 * own);
    }
    if kind == Kind::Mac3 {
        tables[table::SETTINGS] = mac::SETTINGS_OF_3;
    }
    Ok(Fib { kind, version, flags, lengths, tables })
}

/// A table of places in the text, with something for each stretch between two of them.
struct Places<'t> {
    kind: Kind,
    bytes: &'t [u8],
    size: usize,
    len: usize,
}

impl<'t> Places<'t> {
    fn new(kind: Kind, bytes: &'t [u8], size: usize) -> Places<'t> {
        Places { kind, bytes, size, len: bytes.len().saturating_sub(4) / (4 + size) }
    }

    fn start(&self, at: usize) -> u32 {
        self.kind.long(self.bytes, 4 * at).unwrap_or(0)
    }

    fn item(&self, at: usize) -> &'t [u8] {
        part(self.bytes, 4 * (self.len + 1) + at * self.size, self.size)
    }
}

struct Early<'a> {
    kind: Kind,
    maker: Maker<'a>,
    /// What only files of the Macintosh have.
    of_mac: mac::Known,
    /// The changes of whole pieces that were said in the short form, with their places in the list of the long ones.
    short: HashMap<u16, u16>,
}

/// Makes the tables of a file.
pub(crate) fn records<'a>(main: Cow<'a, [u8]>, budget: &mut Budget) -> Result<Records<'a>, Error> {
    let (fib, len) = (fib(&main)?, main.len());
    let kind = fib.kind;
    let mut letters = Letters::new(windows::language(kind, &main), kind.is_of_mac());
    letters.signs = if kind.is_of_mac() { Signs::OfMac } else { Signs::OfWindows };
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
    let mut early = Early { kind, maker, of_mac: mac::Known::default(), short: HashMap::new() };
    if kind.is_of_mac() {
        early.names(budget)?;
    } else {
        early.fonts(budget)?;
        early.places(budget)?;
    }
    let settings = if kind.is_of_mac() { early.settings_of_mac() } else { early.settings_of_windows() };
    early.styles(budget)?;
    early.sections(budget)?;
    let bands = early.starts(table::BANDS, budget)?;
    early.maker.put_bands(&bands, settings, budget)?;
    early.text(budget)?;
    early.maker.records.info = if kind.is_of_mac() { early.info_of_mac() } else { early.info_of_windows() };
    early.maker.finish(budget)
}

impl Early<'_> {
    fn main(&self) -> &[u8] {
        &self.maker.records.main[..self.maker.len]
    }

    /// Where the text starts.
    fn start(&self) -> usize {
        let at = match self.kind {
            Kind::Mac3 => 0x78,
            Kind::Mac => 0x14,
            _ => 0x18,
        };
        self.kind.long(self.main(), at).unwrap_or(0) as usize
    }

    /// A table that has places only.
    fn starts(&mut self, which: usize, budget: &mut Budget) -> Result<Vec<u32>, Error> {
        let range = self.maker.whole(which);
        budget.memory(range.len())?;
        budget.work(range.len())?;
        let bytes = &self.main()[range];
        Ok(bytes.as_chunks::<4>().0.iter().filter_map(|bytes| self.kind.long(bytes, 0)).collect())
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
        let Early { kind, maker, of_mac, .. } = self;
        let Maker { records, letters, len, .. } = maker;
        let Records { main, fonts, is_damaged, .. } = records;
        // On the Macintosh it is not the place of a font in a list.
        let mut font = |number| if kind.is_of_mac() { of_mac.font(number, letters, fonts) } else { number };
        let mut translator = Translator { kind: *kind, font: &mut font, out };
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
        let sheet = self.maker.whole(table::STYLES);
        budget.work(sheet.len())?;
        let main = self.main();
        let number = |at: usize| usize::from(self.kind.word(&main[..sheet.end], at).unwrap_or(0));
        let known = number(sheet.start);
        let mut at = sheet.start + 2;
        let mut lists: [Vec<Option<Range<usize>>>; 3] = Default::default();
        for list in &mut lists {
            let end = (at + number(at)).min(sheet.end);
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
        let usual = if self.kind.is_of_mac() { self.usual_font() } else { 0 };
        self.maker.records.usual_fonts = [usual, usual, usual, 0xffff];
        for k in 0..count {
            let number = if k < known { 256 - known.min(256) + k } else { k - known };
            let Ok(number) = u8::try_from(number) else { continue };
            let all = [&names, &chars, &paras].map(|list| list.get(k).cloned().flatten());
            let of_word = if self.kind.is_of_mac() { mac::style(number) } else { windows::style(number) };
            // One of the user's own without a name is one that was thrown away: no text that has it looks different for it.
            if all.iter().all(Option::is_none) || of_word.is_none() && all[0].is_none() {
                continue;
            }
            let [name, chars, paras] = all.map(Option::unwrap_or_default);
            let name = charset::decode(self.maker.letters.usual, &self.main()[name]).into_owned();
            let paras = self.said_of_para(paras).1;
            let paras = self.changes(paras, Of::Text, budget)?;
            let chars = self.look(chars, None, budget)?;
            let pair = pairs.get(2 * k..2 * k + 2).unwrap_or(&[0, NO_STYLE]);
            let style = StyleOf {
                known: of_word.unwrap_or(OF_THE_USER),
                kind: 1,
                base: Some(pair[1])
                    .filter(|base| *base != NO_STYLE)
                    .map(|base| codes::style(self.kind, base)),
                next: codes::style(self.kind, pair[0]),
                name: if self.kind.is_of_mac() && number == mac::FOR_PRINTER {
                    "PostScript".into()
                } else {
                    name
                },
                said: [0..0, self.add_to_table(&paras), self.add_to_table(&chars)],
            };
            let at = usize::from(codes::style(self.kind, number));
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

    /// Takes what is said of a paragraph apart: the number of its style, something on how high it was, and changes.
    fn said_of_para(&self, said: Range<usize>) -> (u8, Range<usize>) {
        let style = self.main().get(said.start).copied().filter(|_| !said.is_empty()).unwrap_or(0);
        let before = if self.kind == Kind::Mac3 { 3 } else { 7 };
        (style, (said.start + before).min(said.end)..said.end)
    }

    /// The sections. What the document says of its pages is said of each; in Word 2 the sections have that themselves.
    fn sections(&mut self, budget: &mut Budget) -> Result<(), Error> {
        let range = self.maker.whole(table::SECTIONS);
        let of_pages = self.maker.whole(table::SETTINGS);
        let main = self.main();
        let of_pages = match self.kind {
            Kind::Windows1 => part(main, of_pages.start + windows::PAGES, mac::PAGES),
            Kind::Windows2 => &[],
            _ => part(main, of_pages.start, mac::PAGES),
        };
        let mut pages = Vec::new();
        for (code, at) in
            [(0xb01f_u16, 2), (0xb020, 0), (0xb021, 6), (0xb022, 10), (0x9023, 4), (0x9024, 8), (0xb025, 12)]
        {
            if let Some(number) = self.kind.word(of_pages, at) {
                pages.extend(code.to_le_bytes());
                pages.extend(number.to_le_bytes());
            }
        }
        let places = Places::new(self.kind, &main[range], 6);
        budget.memory(places.len * (size_of::<SectionOf>() + pages.len() + 24))?;
        let mut found: Vec<(Range<u32>, Range<usize>)> = Vec::new();
        for i in 0..places.len {
            let chars = places.start(i)..places.start(i + 1);
            let at = self.kind.long(places.item(i), 2).unwrap_or(u32::MAX) as usize;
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
        // A file of the Macintosh can have one text and not say what it is. Then it is the usual header.
        let says = |said: &[u8]| prls(said).any(|prl| prl.code == BANDS_CODE);
        if self.kind.is_of_mac()
            && self.maker.old.table(table::BANDS).1 == 12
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
        let kind = self.kind;
        let range = self.maker.whole(table::PIECES);
        let total = self.maker.old.lengths.iter().fold(0_u32, |sum, &n| sum.saturating_add(n));
        budget.work(range.len())?;
        budget.memory(2 * range.len())?;
        let (mut at, mut said, mut places) = (range.start, Vec::new(), None);
        while at < range.end {
            let rest = &self.main()[at..range.end];
            let len = usize::from(kind.word(rest, 1).unwrap_or(0));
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
            let at = self.start();
            let count = there(0..total, at);
            self.maker.records.is_damaged |= count < total || self.maker.old.is_fast();
            return Ok(vec![Piece { chars: 0..count, at, is_wide: false, said: 0 }]);
        };
        let places = Places::new(kind, &self.main()[range], 8);
        let all: Vec<(Range<u32>, usize, u16)> = (0..places.len)
            .map_while(|i| {
                let item = places.item(i);
                let chars = places.start(i)..places.start(i + 1);
                Some((chars, kind.long(item, 2)? as usize, kind.word(item, 6)?))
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
        let [high, low] = said.to_be_bytes();
        // The number of a row as Word 97 has it, and else the change.
        let (row, change) = if self.kind.is_of_mac() {
            ((high & 0x80 != 0).then_some(said << 1 | 1), [high, low])
        } else {
            ((low & 1 != 0).then_some(said), [low >> 1, high])
        };
        if let Some(row) = row {
            return Ok(row);
        }
        if change[0] == 0 {
            return Ok(0);
        }
        if let Some(known) = self.short.get(&said) {
            return Ok(*known);
        }
        budget.memory(64)?;
        let mut new = Vec::new();
        self.translate(&mut new, |_, translator| translator.changes(&change, Of::Text));
        let range = self.add_to_table(&new);
        let place = self.maker.records.said.len();
        self.maker.records.said.push(range);
        let place = u16::try_from(2 * place + 1).unwrap_or(0);
        self.short.insert(said, place);
        Ok(place)
    }

    /// The numbers of the pages that say what characters or paragraphs look like.
    fn pages(&mut self, which: usize, budget: &mut Budget) -> Result<Vec<usize>, Error> {
        let range = self.maker.whole(which);
        let main = self.main();
        let places = Places::new(self.kind, &main[range], 2);
        let count = windows::pages(self.kind, main, which).min(main.len() / self.kind.page());
        budget.memory(8 * places.len.max(count))?;
        let mut numbers: Vec<usize> =
            (0..places.len).filter_map(|i| self.kind.word(places.item(i), 0)).map(usize::from).collect();
        // Word for Windows often names only the first ones: the others follow them.
        let last = numbers.last().map_or(0, |last| last + 1);
        numbers.extend((last..).take(count.saturating_sub(numbers.len())));
        Ok(numbers)
    }

    /// What is said of characters or of paragraphs, by the bytes of the text.
    fn runs(&mut self, which: usize, budget: &mut Budget) -> Result<Vec<Run>, Error> {
        let kind = self.kind;
        // Places in a page are counted in twos, but in Word 3.
        let unit = if kind == Kind::Mac3 { 1 } else { 2 };
        let size = kind.page();
        let mut runs: Vec<Run> = Vec::new();
        for number in self.pages(which, budget)? {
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
                let bytes = [k, k + 1].map(|k| kind.long(page, 4 * k).unwrap_or(0) as usize);
                let at = usize::from(page[4 * (count + 1) + k]) * unit;
                if bytes[0] >= bytes[1] {
                    self.maker.records.is_damaged |= bytes[0] > bytes[1];
                    continue;
                }
                budget.memory(size_of::<Run>())?;
                let own = if at == 0 || at >= size - 1 {
                    0..0
                } else {
                    let len = usize::from(page[at]);
                    let unit = if which == table::PARAS { unit } else { 1 };
                    start + at + 1..start + (at + 1 + len * unit).min(size - 1)
                };
                let is_picture = which == table::CHARS && self.main().get(bytes[0]) == Some(&1);
                let picture = picture_at(kind, &self.main()[own.clone()]).filter(|_| is_picture);
                let (style, said) = match known.get(&at) {
                    Some(known) if picture.is_none() => known.clone(),
                    _ => {
                        let (style, new) = if which == table::PARAS {
                            let (style, said) = self.said_of_para(own);
                            (codes::style(kind, style), self.changes(said, Of::Text, budget)?)
                        } else {
                            let picture = match picture {
                                Some(at) if kind.is_of_mac() => Some(self.picture(at, budget)?),
                                Some(at) => Some(at),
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

    /// The tables of the footnotes. In Word 97 each says whether it has a number or another mark.
    fn notes(&mut self, pieces: &[Piece], budget: &mut Budget) -> Result<(), Error> {
        let number = if self.kind.is_of_mac() { mac::NUMBER_OF_NOTE } else { windows::NUMBER_OF_NOTE };
        let mut marks = self.starts(table::FOOTNOTES, budget)?;
        let texts = self.starts(table::FOOTNOTE_TEXTS, budget)?;
        if marks.len() < 2 || texts.len() < 2 {
            return Ok(());
        }
        // Word 2 has that too, behind the places: one for each text, and one more. The texts have one more than that.
        marks.truncate(texts.len() - 1);
        budget.memory(6 * marks.len() + 4 * texts.len())?;
        let from = self.maker.table.len();
        self.maker.table.extend(marks.iter().flat_map(|at| at.to_le_bytes()));
        for mark in &marks[..marks.len() - 1] {
            let piece = pieces.partition_point(|piece| piece.chars.end <= *mark);
            let piece = pieces.get(piece).filter(|piece| piece.chars.contains(mark));
            let at = piece.map(|piece| piece.at + (mark - piece.chars.start) as usize);
            let is_number = at.and_then(|at| self.main().get(at)) == Some(&number);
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
        let chars = self.runs(table::CHARS, budget)?;
        let paras = self.runs(table::PARAS, budget)?;
        self.maker.weave(pieces, &chars, &paras, budget)
    }
}
