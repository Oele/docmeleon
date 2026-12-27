//! Files of WriteNow 2.2 and older.
//!
//! A head, kept twice, leads to three lists of texts. The texts are coded much as in WriteNow 4, with shorter records. They are
//! given as WriteNow 4 has them: with a list of fonts and one of pictures, and with right margins from the right.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Rgb, What};
use docmeleon_packing::mac_font;

use crate::file::{Color, Font, Pages, Parts, Setup, Start, Text, long, word};
use crate::items::{
    self, Alignment, Bytes, FIXED, Item, Items, Known, Look, Next, Placed, Ruler, Tab, TabKind, code,
};
use crate::records::{Block, Records, Written};

/// The two copies of the head, and how long each is. The blocks come after them.
const HEADS: [usize; 2] = [0x008, 0x104];
const HEAD: usize = 0xfc;
const BLOCKS: usize = 0x200;

/// Records that are not in WriteNow 4, or are something else there.
const LEADER: u8 = 0xfa;
const SHIFT: u8 = 0xf9;

/// Where the head has what.
mod at {
    pub(super) const MAIN: usize = 0x00;
    pub(super) const BANDS: usize = 0x04;
    pub(super) const NOTES: usize = 0x08;
    pub(super) const PRINT_RECORD: usize = 0x10;
    pub(super) const FOOTER: usize = 0x52;
    pub(super) const HEADER: usize = 0x5c;
    pub(super) const WINDOW: usize = 0x46;
    pub(super) const NUMBERED: usize = 0x62;
    pub(super) const FRACTIONAL: usize = 0x63;
    pub(super) const LEFT_BINDING: usize = 0x64;
    pub(super) const RIGHT_BINDING: usize = 0x68;
    pub(super) const ALTERNATE: usize = 0x6d;
    pub(super) const COLUMNS: usize = 0x6e;
    pub(super) const COLUMN: usize = 0x70;
    pub(super) const DOWN: usize = 0x74;
    pub(super) const ACROSS: usize = 0x76;
    pub(super) const FIRST_PAGE: usize = 0x78;
    pub(super) const WRAP: usize = 0x7a;
    pub(super) const HEIGHT: usize = 0x7c;
    pub(super) const WIDTH: usize = 0x7e;
    pub(super) const REACH: usize = 0x80;
    pub(super) const RULER: usize = 0x88;
    /// Times 32; what the bits below are is not known.
    pub(super) const FIRST_NOTE: usize = 0x8a;
}

/// Bits of an entry of a list.
mod flag {
    /// It is for what a mark in the main text brings in.
    pub(super) const ATTACHED: u8 = 0x80;
    pub(super) const PARA_RECORDS: u8 = 0x40;
    pub(super) const CHAR_RECORDS: u8 = 0x20;
    pub(super) const PAGE: u8 = 0x10;
    pub(super) const USED: u8 = 0x04;
    pub(super) const KEEP: u8 = 0x01;
    /// Of what is brought in: on all pages, or on those with an odd number. Without either, on those with an even one.
    pub(super) const ALL_PAGES: u8 = 0x20;
    pub(super) const ODD_PAGES: u8 = 0x40;
}

/// The height of a header or a footer that WriteNow 4 gives when it saves such a file, whatever it is.
pub(crate) const NOT_MEASURED: u16 = 66;

pub(crate) fn is_old(data: &[u8]) -> bool {
    head(data).is_some()
}

/// The newer of the two heads, or the other one if that leads nowhere.
fn head(data: &[u8]) -> Option<&[u8]> {
    if !data.starts_with(&[0; 8]) {
        return None;
    }
    let leads = |head: &&[u8]| {
        let lists = [at::MAIN, at::BANDS, at::NOTES].map(|at| pointed(data, head, at));
        lists.iter().all(|list| list.is_some_and(|list| list.len().is_multiple_of(6)))
            && lists[0].is_some_and(|list| !list.is_empty())
    };
    HEADS.into_iter().filter_map(|at| data.get(at..at + HEAD)).find(leads)
}

/// A block: its length in two bytes, and its content.
fn block(data: &[u8], at: usize) -> Option<&[u8]> {
    if at < BLOCKS {
        return None;
    }
    let len = usize::from(word(data, at)?);
    data.get(at + 2..at + 2 + len)
}

/// All blocks of a file, one after the other. They do not say what they are.
fn chain(data: &[u8]) -> impl Iterator<Item = Block<'_>> + Clone {
    let read = |at: usize| Some((at, 0, block(data, at)?));
    std::iter::successors(read(BLOCKS), move |&(at, _, content): &Block<'_>| read(at + 2 + content.len()))
}

fn pointed<'d>(data: &'d [u8], head: &[u8], at: usize) -> Option<&'d [u8]> {
    block(data, long(head, at)? as usize & 0xff_ffff)
}

struct Reader<'d, 'b> {
    data: &'d [u8],
    budget: &'b mut Budget,
    setup: Setup,
    fonts: Vec<Font>,
    pictures: Vec<Cow<'d, [u8]>>,
    damaged: usize,
    known: Records<'d>,
    /// How many more bytes of text there can be: texts do not overlap.
    left: usize,
}

pub(crate) fn parts<'d>(data: &'d [u8], budget: &mut Budget) -> Result<Parts<'d>, Error> {
    let head = head(data).unwrap_or(&[]);
    let setup = setup(head);
    let list = |at: usize| pointed(data, head, at).unwrap_or(&[]).as_chunks::<6>().0;
    let known = Records::find(chain(data), 0, budget)?;
    let mut reader = Reader {
        data,
        budget,
        known,
        setup,
        fonts: vec![Font { number: mac_font::GENEVA, name: "Geneva".to_owned() }],
        pictures: Vec::new(),
        damaged: 0,
        left: data.len(),
    };
    let setup = &reader.setup;
    let column = i32::from(setup.column());
    // What headers and footers count in: the columns together, each in whole points.
    let page = column * i32::from(setup.columns);
    let main = reader.texts(list(at::MAIN), column, Alignment::Left)?;
    let bands = reader.texts(list(at::BANDS), page, Alignment::Center)?;
    let notes = reader.texts(list(at::NOTES), column, Alignment::Left)?;
    let attached =
        list(at::MAIN).iter().filter(|entry| entry[0] & flag::ATTACHED != 0 && matches!(entry[0] & 3, 2 | 3));
    let band_pages =
        attached.map(|entry| match (entry[0] & flag::ALL_PAGES != 0, entry[0] & flag::ODD_PAGES != 0) {
            (true, _) => Pages::All,
            (false, true) => Pages::Odd,
            (false, false) => Pages::Even,
        });
    Ok(Parts {
        main,
        bands,
        band_pages: band_pages.collect(),
        notes,
        colors: vec![Color { rgb: Rgb::BLACK, name: String::new() }],
        styles: Vec::new(),
        record: Cow::Borrowed(
            pointed(data, head, at::PRINT_RECORD).map_or(&[], |record| &record[..record.len().min(120)]),
        ),
        damaged: reader.damaged,
        fonts: reader.fonts,
        pictures: reader.pictures,
        setup: reader.setup,
    })
}

fn setup(head: &[u8]) -> Setup {
    let new = Setup::default();
    let said = |at: usize| word(head, at).filter(|&n| n > 0);
    let on = |at: usize| head.get(at).is_some_and(|&b| b != 0);
    let reach = [0, 2, 4, 6].map(|i| word(head, at::REACH + i).unwrap_or(0) as i16);
    Setup {
        width: said(at::WIDTH).unwrap_or(new.width),
        height: said(at::HEIGHT).unwrap_or(new.height),
        binding: [at::LEFT_BINDING, at::RIGHT_BINDING].map(|at| word(head, at).unwrap_or(0)),
        alternate: on(at::ALTERNATE),
        reach: if reach == [0; 4] { new.reach } else { reach },
        columns: head.get(at::COLUMNS).copied().unwrap_or(1).max(1),
        header: said(at::HEADER).unwrap_or(NOT_MEASURED),
        footer: said(at::FOOTER).unwrap_or(NOT_MEASURED),
        fixed: false,
        wrap: said(at::WRAP).unwrap_or(new.wrap),
        ruler: said(at::RULER).unwrap_or(new.ruler),
        first_page: word(head, at::FIRST_PAGE).unwrap_or(new.first_page),
        first_note: (word(head, at::FIRST_NOTE).unwrap_or(0) >> 5) + 1,
        // WriteNow 4 says "off" in a document without footnotes.
        numbered: on(at::NUMBERED) || pointed_is_empty(head),
        fractional: on(at::FRACTIONAL),
        across: said(at::ACROSS).filter(|n| (36..=300).contains(n)).unwrap_or(new.across),
    }
}

/// Whether the head names no footnotes, as far as it can say.
fn pointed_is_empty(head: &[u8]) -> bool {
    long(head, at::NOTES).is_none_or(|at| at & 0xff_ffff == 0)
}

impl<'d> Reader<'d, '_> {
    /// The texts of a list. How they look goes on from one to the next.
    fn texts(&mut self, list: &'d [[u8; 6]], width: i32, alignment: Alignment) -> Result<Vec<Text>, Error> {
        let mut out: Vec<Text> = Vec::new();
        // The two records for letters are one in WriteNow 4: what they say, and whether that is new.
        let mut look = Look { size: 12, ..Look::default() };
        let mut font = mac_font::GENEVA;
        let mut is_new = true;
        for entry in list.iter().filter(|entry| entry[0] & flag::ATTACHED == 0) {
            let at = u32::from_be_bytes([0, entry[1], entry[2], entry[3]]) as usize;
            let Some(text) = block(self.data, at).filter(|text| text.len() <= self.left) else {
                self.damaged += 1;
                continue;
            };
            self.left -= text.len();
            let mut items = Items { out: Vec::new(), budget: &mut *self.budget };
            items.budget.memory(text.len() + size_of::<Text>())?;
            items.budget.work(text.len())?;
            let beside = self.known.text(at, text, items.budget)?;
            let mut known = Known::new(&beside);
            let mut bytes = Bytes { text, at: 0 };
            loop {
                let place = bytes.at;
                let Some(next) = bytes.next(items.budget)? else { break };
                match &next {
                    Next::Record(code::LOOK, r) => {
                        if let [high, low, size, style, ..] = r[..] {
                            font = u16::from_be_bytes([high, low]);
                            look = Look { size: size.into(), style, ..look };
                            is_new = true;
                        } else {
                            self.damaged += 1;
                        }
                        continue;
                    }
                    Next::Record(SHIFT, r) => {
                        look.shift = r.first().map_or(0, |&by| i16::from(by as i8));
                        is_new = true;
                        continue;
                    }
                    Next::Record(code::RULER, r) => {
                        match ruler(r, width) {
                            Some(ruler) => items.put(Item::Ruler(ruler))?,
                            None => self.damaged += 1,
                        }
                        continue;
                    }
                    Next::Broken => {
                        self.damaged += 1;
                        continue;
                    }
                    _ => {}
                }
                if std::mem::take(&mut is_new) {
                    let at = self.fonts.iter().position(|known| known.number == font);
                    look.font = at.unwrap_or_else(|| {
                        let name = mac_font::name(font).unwrap_or_default().to_owned();
                        self.fonts.push(Font { number: font, name });
                        self.fonts.len() - 1
                    }) as u16;
                    items.put(Item::Look(look))?;
                }
                match next {
                    Next::Letter(letter) => items.known_letter(letter, place, &mut known)?,
                    Next::Mark(mark) => items.mark(mark)?,
                    Next::Record(LEADER, r) if !r.is_empty() => items.put(Item::Leader(r[0]))?,
                    Next::Record(code::FIELD, r) if !r.is_empty() => items.put(Item::Field(r[0]))?,
                    Next::Record(code::PICTURE, mut r) if r.len() > 4 => {
                        let size = [0, 2].map(|at| u16::from_be_bytes([r[at], r[at + 1]]));
                        let number = u16::try_from(self.pictures.len()).ok().filter(|&n| n < u16::MAX - 8);
                        if let Some(number) = number {
                            items.put(Item::Picture(Placed::whole(number, size)))?;
                            self.pictures.push(Cow::Owned(r.split_off(4)));
                        } else {
                            self.damaged += 1;
                        }
                    }
                    Next::Record(code @ (LEADER | code::FIELD | code::PICTURE), _) => {
                        debug_assert!(code >= code::RECORD);
                        self.damaged += 1;
                    }
                    Next::Record(code, _) => items.put(Item::Unknown(code))?,
                    Next::Broken => {}
                }
            }
            let mut items = items.out;
            if out.is_empty() && !matches!(items.first(), Some(Item::Ruler(_))) {
                items.insert(0, Item::Ruler(first_ruler(&self.setup, alignment)));
            }
            let start = if entry[0] & flag::PAGE != 0 { Start::Page } else { Start::Below };
            let height = u16::from_be_bytes([entry[4], entry[5]]).into();
            out.push(Text { start, keep: entry[0] & flag::KEEP != 0, height, items });
        }
        Ok(out)
    }
}

/// The ruler of text before the first one: an inch and a quarter from both sides, or in columns a sixteenth of one.
fn first_ruler(setup: &Setup, alignment: Alignment) -> Ruler {
    let quarters = |n: i32| i32::from(setup.across) * n / 4;
    // An inch of a ruler that shows smaller has more points.
    let shown = |n: i32| if setup.columns > 1 { n } else { n * 100 / i32::from(setup.ruler.clamp(10, 1000)) };
    let side = if setup.columns > 1 { i32::from(setup.column() / 16) } else { shown(quarters(5)) } as i16;
    let tab = |n: i32| Tab { position: shown(quarters(n)).clamp(0, 16_383) as u16, kind: TabKind::Left };
    Ruler {
        left: side,
        right: side,
        first: side,
        spacing: 16,
        alignment,
        tabs: if alignment == Alignment::Center { Vec::new() } else { vec![tab(6), tab(22)] },
        ..Ruler::default()
    }
}

/// A ruler, whose right margin counts from the left in text that is so wide.
fn ruler(r: &[u8], width: i32) -> Option<Ruler> {
    let word = |at: usize| Some(i16::from_be_bytes([*r.get(at)?, *r.get(at + 1)?]));
    let right = width - i32::from(word(2)? as u16);
    let kind = *r.get(6)?;
    Some(Ruler {
        style: 0,
        left: word(0)?,
        right: right.clamp(i16::MIN.into(), i16::MAX.into()) as i16,
        first: word(4)?,
        spacing: u16::from(*r.get(7)?),
        fixed: kind & FIXED != 0,
        alignment: items::alignment(kind),
        tabs: items::tabs(&r[8..]),
    })
}

// Writing.

/// The head and the length of a record are in two bytes, so this is all that a block can have.
pub(crate) const MOST_BLOCK: usize = 0xffff;

struct Out {
    data: Vec<u8>,
    written: Written,
}

/// An entry of a list.
struct Entry {
    flags: u8,
    at: u32,
    height: u16,
}

impl Out {
    /// A block, of which the place has three bytes.
    fn block(&mut self, content: &[u8], what: What) -> Result<u32, Error> {
        let too_long = Error::DoesNotFit(what);
        let at = u32::try_from(self.data.len()).ok().filter(|&at| at <= 0xff_ffff).ok_or(too_long)?;
        self.data.extend(u16::try_from(content.len()).map_err(|_| too_long)?.to_be_bytes());
        self.data.extend(content);
        Ok(at)
    }

    /// The texts of a list, in text that is so wide.
    fn texts(
        &mut self,
        texts: &[Text],
        parts: &Parts<'_>,
        width: i32,
        what: What,
    ) -> Result<Vec<Entry>, Error> {
        let mut out = Vec::new();
        // What holds goes on from one to the next.
        let mut last = (None, 0);
        for text in texts {
            let mut flags = flag::USED | if text.keep { flag::KEEP } else { 0 };
            flags |= if text.start == Start::Below { 0 } else { flag::PAGE };
            let put = |item: &Item, out: &mut Vec<u8>| match item {
                Item::Look(look) => {
                    let font = parts.fonts.get(usize::from(look.font));
                    let [high, low] = font.map_or(mac_font::GENEVA, |font| font.number).to_be_bytes();
                    let underline = if look.underline == 0 { 0 } else { 4 };
                    let chars = [high, low, look.size.min(255) as u8, look.style | underline];
                    let shift = look.shift.clamp(-128, 127) as i8;
                    if last.0 != Some(chars) || last.1 == shift {
                        items::record(code::LOOK, &chars, out);
                    }
                    if last.1 != shift {
                        items::record(SHIFT, &[shift as u8], out);
                    }
                    last = (Some(chars), shift);
                    flags |= flag::CHAR_RECORDS;
                }
                Item::Ruler(ruler) => {
                    items::record(code::RULER, &ruler_bytes(ruler, width), out);
                    flags |= flag::PARA_RECORDS;
                }
                Item::Field(what) => items::record(code::FIELD, &[*what], out),
                Item::Leader(letter) => items::record(LEADER, &[*letter], out),
                // In a text that is too long already more pictures do not matter.
                Item::Picture(placed) if out.len() <= MOST_BLOCK => {
                    let [top, left, bottom, right] = placed.drawn.map(i32::from);
                    let size =
                        [bottom - top, right - left].map(|n| (n.clamp(1, 0x7fff) as u16).to_be_bytes());
                    let picture = parts.pictures.get(usize::from(placed.picture));
                    let picture = picture.map_or(&[][..], |picture| picture);
                    items::record(code::PICTURE, &[size.as_flattened(), picture].concat(), out);
                }
                _ => {}
            };
            let coded = items::coded(&text.items, put);
            let at = self.block(&coded.bytes, what)?;
            self.written.note(at, coded);
            let height = text.height.min(0x7fff) as u16;
            out.push(Entry { flags, at, height });
        }
        Ok(out)
    }

    fn list(&mut self, entries: &[Entry], what: What) -> Result<u32, Error> {
        let bytes = entries.iter().flat_map(|entry| {
            let [_, a, b, c] = entry.at.to_be_bytes();
            let [high, low] = entry.height.to_be_bytes();
            [entry.flags, a, b, c, high, low]
        });
        self.block(&bytes.collect::<Vec<u8>>(), what)
    }
}

/// A ruler, whose right margin counts from the left in text that is so wide.
fn ruler_bytes(ruler: &Ruler, width: i32) -> Vec<u8> {
    let right = (width - i32::from(ruler.right)).clamp(0, 0x7fff) as i16;
    let mut out = [ruler.left, right, ruler.first].map(i16::to_be_bytes).concat();
    out.extend([ruler.alignment as u8 | if ruler.fixed { FIXED } else { 0 }, ruler.spacing.min(255) as u8]);
    out.extend(ruler.tabs.iter().flat_map(|tab| tab.word().to_be_bytes()));
    out
}

pub(crate) fn put_parts(parts: &Parts<'_>) -> Result<Vec<u8>, Error> {
    let mut texts = parts.main.iter().chain(&parts.bands).chain(&parts.notes);
    if texts.any(|text| text.items.iter().any(|item| matches!(item, Item::Table(_) | Item::Cell(_)))) {
        return Err(Error::DoesNotFit(What::Table));
    }
    let mut out = Out { data: vec![0; BLOCKS], written: Written::default() };
    let setup = &parts.setup;
    let column = i32::from(setup.column());
    let page = column * i32::from(setup.columns.max(1));
    let bands = out.texts(&parts.bands, parts, page, What::Header)?;
    let notes = out.texts(&parts.notes, parts, column, What::Note)?;
    let main = out.texts(&parts.main, parts, column, What::Unknown)?;
    let first_text = main.first().map_or(BLOCKS as u32, |entry| entry.at);

    // What marks bring in is listed right after the text that they are in, as in WriteNow 4.
    let mut index = Vec::new();
    let pages = parts.band_pages.iter().chain(std::iter::repeat(&Pages::All));
    let mut later_bands = bands.iter().skip(2).zip(pages);
    let mut later_notes = notes.iter();
    for (entry, text) in main.into_iter().zip(&parts.main) {
        index.push(entry);
        for item in &text.items {
            let (kind, entry, pages) = match item {
                Item::Note => (1, later_notes.next(), Pages::Even),
                Item::Header | Item::Footer => {
                    let band = later_bands.next();
                    let kind = if *item == Item::Header { 2 } else { 3 };
                    (kind, band.map(|band| band.0), band.map_or(Pages::All, |band| *band.1))
                }
                _ => continue,
            };
            let pages = match pages {
                Pages::All => flag::ALL_PAGES,
                Pages::Odd => flag::ODD_PAGES,
                Pages::Even => 0,
            };
            if let Some(entry) = entry {
                index.push(Entry {
                    flags: flag::ATTACHED | flag::USED | pages | kind,
                    at: entry.at,
                    height: 0,
                });
            }
        }
    }
    let mut record = vec![0; 120];
    let known = &parts.record[..parts.record.len().min(120)];
    record[..known.len()].copy_from_slice(known);
    let places = [
        out.list(&index, What::Unknown)?,
        out.list(&bands, What::Header)?,
        out.list(&notes, What::Note)?,
        // What it is for is not known.
        out.block(&[0, 8, 0, 0, 0, 0], What::Unknown)?,
        out.block(&record, What::Unknown)?,
    ];
    for record in out.written.records(MOST_BLOCK) {
        out.block(&record, What::Character)?;
    }
    let mut data = out.data;
    let head = put_head(setup, places, first_text, data.len() as u32);
    for at in HEADS {
        data[at..at + HEAD].copy_from_slice(&head);
    }
    Ok(data)
}

/// The head of a file: where its lists are, and the page and the numbers. What is not known is as WriteNow 4 writes it.
fn put_head(setup: &Setup, places: [u32; 5], first_text: u32, end: u32) -> Vec<u8> {
    let mut head = vec![0; HEAD];
    let mut put = |at: usize, words: &[u16]| {
        for (i, word) in words.iter().enumerate() {
            head[at + 2 * i..][..2].copy_from_slice(&word.to_be_bytes());
        }
    };
    let long = |n: u32| [(n >> 16) as u16, n as u16];
    let place = |at: u32| long(u32::from(flag::USED) << 24 | at);
    for (i, at) in places.into_iter().enumerate() {
        put(4 * i, &place(at));
    }
    put(0x38, &[0x0900]);
    // The window: from the start of the text.
    let top = setup.header.saturating_add(20);
    put(at::WINDOW, &[top, 86, top.saturating_add(263), 581]);
    put(at::FOOTER, &[setup.footer]);
    put(at::HEADER, &[setup.header]);
    let on = |is_on: bool, bits: u16| if is_on { bits } else { 0 };
    put(at::NUMBERED, &[on(setup.numbered, 0xff00) | on(setup.fractional, 0x00ff)]);
    put(at::LEFT_BINDING, &[setup.binding[0]]);
    put(at::RIGHT_BINDING, &[setup.binding[1]]);
    put(at::ALTERNATE - 1, &[on(setup.alternate, 0x00ff)]);
    let (columns, column) = (setup.columns.max(1), setup.column());
    put(at::COLUMNS, &[u16::from_be_bytes([columns, 1])]);
    put(at::COLUMN, &[column, column.saturating_mul(u16::from(columns - 1))]);
    put(at::DOWN, &[72, setup.across, setup.first_page]);
    put(at::WRAP, &[setup.wrap, setup.height.max(1), setup.width.max(1)]);
    put(at::REACH, &setup.reach.map(|n| n as u16));
    put(at::RULER, &[setup.ruler, setup.first_note.saturating_sub(1).min(0x7ff) << 5]);
    // The two ends of the selection: a text, a place in it, and one on the page that is worked out later.
    for at in [0x8e, 0x9a] {
        put(at, &place(first_text));
        put(at + 4, &[8, 0x7fff]);
    }
    put(0xa6, &[0xffff]);
    put(0xb0, &[0x00ff]);
    (0..4).for_each(|i| put(0xb8 + 4 * i, &long(end)));
    head
}
