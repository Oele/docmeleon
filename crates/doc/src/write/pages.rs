//! The two streams with the text and the tables: the head ([MS-DOC] 2.5), the text, pages of 512 bytes with what is said of it (2.9.33
//! and 2.9.174), and the tables that say where everything is.

use docmeleon_core::{Error, What};

use super::said::Said;
use super::{Part, Writer, lists, put_text};
use crate::fib::{MARK, WORD_97, table};

/// Where the text starts: behind the head of a file of Word 2000, which is as long as this.
const START: usize = 1024;
const PAGE: usize = 512;
/// How many tables the head of such a file can name.
const TABLES: usize = 0x6c;
const WORD_2000: u16 = 0xd9;
/// What is said of a paragraph has a page for itself, or else is in the stream with the data.
const LONGEST: usize = 480;
/// What is said of a paragraph in that stream may not be longer.
const LONGEST_IN_DATA: usize = 0x3fa2;

fn extend(out: &mut Vec<u8>, numbers: impl IntoIterator<Item = u32>) {
    out.extend(numbers.into_iter().flat_map(u32::to_le_bytes));
}

/// Pages with what is said of stretches of the main stream. Each has the places where these start, `size` bytes for each stretch of
/// which the first says where the rest is, and that rest from the end of the page on.
struct Pages {
    size: usize,
    /// The pages, and where each starts.
    done: Vec<u8>,
    starts: Vec<u32>,
    /// The one that is being filled.
    ends: Vec<u32>,
    /// By their places in the page.
    rows: Vec<(usize, Vec<u8>)>,
    places: Vec<usize>,
    free: usize,
}

impl Pages {
    fn new(size: usize) -> Pages {
        Pages {
            size,
            done: Vec::new(),
            starts: vec![START as u32],
            ends: Vec::new(),
            rows: Vec::new(),
            places: Vec::new(),
            free: PAGE - 1,
        }
    }

    /// Adds what is said of the stretch that ends here.
    fn add(&mut self, end: u32, said: Vec<u8>) {
        loop {
            let known = self.rows.iter().find(|(_, own)| *own == said).map(|(at, _)| *at);
            let (at, lowest) = match known {
                Some(at) => (at, self.free),
                None if said.is_empty() => (0, self.free),
                None => [self.free.saturating_sub(said.len()) & !1; 2].into(),
            };
            let head = 4 * (self.ends.len() + 2) + self.size * (self.ends.len() + 1);
            if head <= lowest {
                if known.is_none() && !said.is_empty() {
                    self.free = at;
                    self.rows.push((at, said));
                }
                self.places.push(at);
                self.ends.push(end);
                return;
            }
            self.close();
        }
    }

    /// Ends a page.
    fn close(&mut self) {
        let Some(&end) = self.ends.last() else { return };
        let start = self.starts[self.starts.len() - 1];
        let mut page = vec![0; PAGE];
        for (at, place) in std::iter::once(&start).chain(&self.ends).enumerate() {
            page[4 * at..4 * at + 4].copy_from_slice(&place.to_le_bytes());
        }
        let from = 4 * (self.ends.len() + 1);
        for (k, at) in self.places.iter().enumerate() {
            page[from + self.size * k] = (at / 2) as u8;
        }
        for (at, row) in &self.rows {
            page[*at..at + row.len()].copy_from_slice(row);
        }
        page[PAGE - 1] = self.ends.len() as u8;
        self.done.extend(page);
        self.starts.push(end);
        *self = Pages {
            done: std::mem::take(&mut self.done),
            starts: std::mem::take(&mut self.starts),
            ..Pages::new(self.size)
        };
    }

    /// Puts the pages in the main stream, and gives the table that says where they are.
    fn finish(mut self, main: &mut Vec<u8>) -> Vec<u8> {
        self.close();
        let first = (main.len() / PAGE) as u32;
        main.extend(self.done);
        let mut out = Vec::new();
        let count = self.starts.len() as u32 - 1;
        extend(&mut out, self.starts);
        extend(&mut out, first..first + count);
        out
    }
}

impl Writer<'_> {
    /// Puts together the main stream and the stream with the tables.
    pub(super) fn streams(&mut self, sections: &[(u32, Said)]) -> Result<(Vec<u8>, Vec<u8>), Error> {
        let main = std::mem::take(&mut self.part);
        let [mut foot, mut end] = std::mem::take(&mut self.notes);
        let mut bands = std::mem::take(&mut self.bands);
        // After the last text of each part comes one more mark.
        for notes in [&mut foot, &mut bands, &mut end] {
            notes.starts.push(notes.part.text.len() as u32);
            if !notes.part.text.is_empty() {
                self.part = std::mem::take(&mut notes.part);
                self.put_guard()?;
                notes.part = std::mem::take(&mut self.part);
            }
            notes.starts.push(notes.part.text.len() as u32);
        }
        let mut parts = [main, foot.part, bands.part, end.part];
        let lengths = [0, 1, 2, 3].map(|k| parts[k].text.len() as u32);
        if lengths[1..].iter().any(|&len| len > 0) {
            // And one after all of them.
            self.part = std::mem::take(&mut parts[3]);
            self.put_guard()?;
            parts[3] = std::mem::take(&mut self.part);
        }
        let mut firsts = [0; 4];
        for k in 1..4 {
            firsts[k] = firsts[k - 1] + lengths[k - 1];
        }
        let total: usize = parts.iter().map(|part| part.text.len()).sum();
        if total > 0x1fff_0000 {
            return Err(Error::DoesNotFit(What::Unknown));
        }

        let mut out = vec![0; START];
        for part in &parts {
            out.extend(part.text.iter().flat_map(|unit| unit.to_le_bytes()));
        }
        out.resize(out.len().next_multiple_of(PAGE), 0);
        let mut tables: Vec<(usize, Vec<u8>)> = Vec::new();
        let (chars, paras) = self.pages(&parts, firsts);
        tables.push((table::CHARS, chars.finish(&mut out)));
        tables.push((table::PARAS, paras.finish(&mut out)));

        let mut places = Vec::new();
        let mut own = Vec::new();
        extend(&mut places, [0].into_iter().chain(sections.iter().map(|(end, _)| *end)));
        for (_, said) in sections {
            own.extend([0; 2]);
            extend(&mut own, [out.len() as u32]);
            own.extend([0; 6]);
            out.extend((said.0.len() as u16).to_le_bytes());
            out.extend(&said.0);
            out.resize(out.len().next_multiple_of(2), 0);
        }
        places.extend(own);
        tables.push((table::SECTIONS, places));

        for ((which, texts), notes) in
            [(table::FOOTNOTES, table::FOOTNOTE_TEXTS), (table::ENDNOTES, table::ENDNOTE_TEXTS)]
                .into_iter()
                .zip([(foot.starts, foot.places), (end.starts, end.places)])
        {
            tables.extend(notes_of(notes.0, &notes.1, lengths[0]).into_iter().zip([which, texts]).map(swap));
        }
        if lengths[2] > 0 {
            let mut starts = Vec::new();
            extend(&mut starts, bands.starts);
            tables.push((table::BANDS, starts));
        }
        for (part, which) in parts.iter().zip([
            table::FIELDS,
            table::FIELDS_IN_FOOTNOTES,
            table::FIELDS_IN_BANDS,
            table::FIELDS_IN_ENDNOTES,
        ]) {
            if !part.fields.is_empty() {
                let mut own = Vec::new();
                let end = part.text.len() as u32;
                extend(&mut own, part.fields.iter().map(|(at, _)| *at).chain([end]));
                own.extend(part.fields.iter().flat_map(|(_, says)| *says));
                tables.push((which, own));
            }
        }
        tables.extend(places_of(&parts, firsts, total as u32));

        let mut heads = None;
        let of_lists =
            lists::tables(&self.numbers, &self.styles, self.document, &mut self.fonts, &mut self.lost);
        if let Some((looks, len, lists)) = of_lists {
            heads = Some(len);
            tables.push((table::LISTS, looks));
            tables.push((table::OVERRIDES, lists));
        }
        tables.push((table::STYLES, self.styles.table(0)));
        tables.push((table::FONTS, self.fonts.table(self.document)));
        tables.push((table::SETTINGS, self.settings()));
        // All of the text is one piece.
        let mut pieces = vec![2];
        extend(&mut pieces, [16, 0, total as u32]);
        pieces.extend([0; 2]);
        extend(&mut pieces, [START as u32]);
        pieces.extend([0; 2]);
        tables.push((table::PIECES, pieces));

        let mut table = Vec::new();
        let mut pairs = [(0_u32, 0_u32); TABLES];
        tables.sort_by_key(|(which, _)| *which);
        for (which, own) in tables {
            // Of the looks of lists only the heads count for the length.
            let len = heads.filter(|_| which == table::LISTS).unwrap_or(own.len());
            pairs[which] = (table.len() as u32, len as u32);
            table.extend(own);
            table.resize(table.len().next_multiple_of(4), 0);
        }
        let head = head(&lengths, &pairs, out.len(), 1024 + 2 * total);
        out[..head.len()].copy_from_slice(&head);
        self.budget.memory(out.len() + table.len())?;
        Ok((out, table))
    }

    /// The pages with what is said of characters and of paragraphs.
    fn pages(&mut self, parts: &[Part; 4], firsts: [u32; 4]) -> (Pages, Pages) {
        let (mut chars, mut paras) = (Pages::new(1), Pages::new(13));
        let place = |k: usize, end: u32| START as u32 + 2 * (firsts[k] + end);
        for (k, part) in parts.iter().enumerate() {
            for (end, said) in &part.chars {
                let mut row = Vec::with_capacity(said.0.len() + 1);
                if !said.0.is_empty() {
                    row.push(said.0.len().min(255) as u8);
                    row.extend(&said.0);
                }
                chars.add(place(k, *end), row);
            }
            for (end, style, said) in &part.paras {
                let mut own = &said.0[..];
                let long;
                if own.len() > LONGEST {
                    let at = self.data.len() as u32;
                    let len = own.len().min(LONGEST_IN_DATA);
                    self.data.extend((len as u16).to_le_bytes());
                    self.data.extend(&own[..len]);
                    self.data.resize(self.data.len().next_multiple_of(2), 0);
                    let mut there = Said::default();
                    there.long(0x6646, at);
                    long = there.0;
                    own = &long;
                }
                // Half its length with the style; one byte more tells an even length from an odd one.
                let len = own.len() + 2;
                let mut row =
                    if len % 2 == 1 { vec![len.div_ceil(2) as u8] } else { vec![0, (len / 2) as u8] };
                row.extend(style.to_le_bytes());
                row.extend(own);
                paras.add(place(k, *end), row);
            }
        }
        (chars, paras)
    }
}

fn swap((table, which): (Vec<u8>, usize)) -> (usize, Vec<u8>) {
    (which, table)
}

/// The tables of notes: where they belong in the main text, and where their texts start. None if there are none.
fn notes_of(starts: Vec<u32>, places: &[(u32, bool)], end: u32) -> Vec<Vec<u8>> {
    if places.is_empty() {
        return Vec::new();
    }
    let (mut of, mut texts) = (Vec::new(), Vec::new());
    extend(&mut of, places.iter().map(|(at, _)| *at).chain([end]));
    of.extend(places.iter().flat_map(|(_, has_number)| u16::from(*has_number).to_le_bytes()));
    extend(&mut texts, starts);
    vec![of, texts]
}

/// The tables of places with names: the names, where they start and where they end.
fn places_of(parts: &[Part; 4], firsts: [u32; 4], total: u32) -> Vec<(usize, Vec<u8>)> {
    let mut all: Vec<(u32, u32, &str)> = Vec::new();
    for (part, first) in parts.iter().zip(firsts) {
        all.extend(part.places.iter().map(|p| (first + p.chars.start, first + p.chars.end, &p.name[..])));
    }
    if all.is_empty() {
        return Vec::new();
    }
    all.sort_by_key(|(start, ..)| *start);
    let mut ends: Vec<(u32, usize)> = all.iter().enumerate().map(|(k, (_, end, _))| (*end, k)).collect();
    ends.sort_unstable();
    let mut of = vec![0_u16; all.len()];
    for (at, (_, k)) in ends.iter().enumerate() {
        of[*k] = at as u16;
    }
    let mut names = vec![0xff, 0xff];
    names.extend((all.len() as u16).to_le_bytes());
    names.extend([0; 2]);
    let (mut from, mut to) = (Vec::new(), Vec::new());
    extend(&mut from, all.iter().map(|(start, ..)| *start).chain([total]));
    extend(&mut to, ends.iter().map(|(end, _)| *end).chain([total]));
    for (k, (.., name)) in all.iter().enumerate() {
        put_text(&mut names, name);
        from.extend(of[k].to_le_bytes());
        from.extend([0; 2]);
    }
    vec![(table::PLACE_NAMES, names), (table::PLACE_STARTS, from), (table::PLACE_ENDS, to)]
}

/// The head of the main stream.
fn head(lengths: &[u32; 4], pairs: &[(u32, u32); TABLES], len: usize, end: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(START);
    let mut words = |all: &[u16]| out.extend(all.iter().flat_map(|word| word.to_le_bytes()));
    // The version that Word 97 knows, the language, and that the tables are in "1Table" and the text is not packed.
    words(&[MARK, WORD_97, 0, 0x0409, 0, 0x1200, 0xbf, 0, 0, 0, 0, 0]);
    words(&[START as u16, 0, end as u16, (end >> 16) as u16]);
    // Fourteen numbers of two bytes, of which the last is the language again.
    words(&[14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x0409]);
    words(&[22]);
    let [main, foot, bands, notes] = *lengths;
    let mut longs = [0_u32; 22];
    longs[0] = len as u32;
    (longs[3], longs[4], longs[5], longs[8]) = (main, foot, bands, notes);
    extend(&mut out, longs);
    out.extend((TABLES as u16).to_le_bytes());
    extend(&mut out, pairs.iter().flat_map(|(at, len)| [*at, *len]));
    // Two more: the version of today, and that it was never saved fast.
    out.extend([2, WORD_2000, 0].into_iter().flat_map(u16::to_le_bytes));
    out
}
