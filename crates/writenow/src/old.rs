//! Files of WriteNow 2.2 and older.
//!
//! A head, kept twice, leads to three lists of texts. The texts are coded much as in WriteNow 4, with shorter records. They are
//! given as WriteNow 4 has them: with a list of fonts and one of pictures, and with right margins from the right.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Rgb};
use docmeleon_packing::mac_font;

use crate::file::{Color, Font, Pages, Parts, Setup, Start, Text, long, word};
use crate::items::{
    self, Alignment, Bytes, FIXED, Item, Items, Known, Look, Next, Placed, Ruler, Tab, TabKind, code,
};
use crate::records::{Block, Records};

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
    pub(super) const NUMBERED: usize = 0x62;
    pub(super) const FRACTIONAL: usize = 0x63;
    pub(super) const LEFT_BINDING: usize = 0x64;
    pub(super) const RIGHT_BINDING: usize = 0x68;
    pub(super) const ALTERNATE: usize = 0x6d;
    pub(super) const COLUMNS: usize = 0x6e;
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
    pub(super) const PAGE: u8 = 0x10;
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
        let mut is_new = true;
        for entry in list.iter().filter(|entry| entry[0] & flag::ATTACHED == 0) {
            let at = u32::from_be_bytes([0, entry[1], entry[2], entry[3]]) as usize;
            let Some(text) = block(self.data, at).filter(|text| text.len() <= self.left) else {
                self.damaged += 1;
                continue;
            };
            self.left -= text.len();
            let mut items = Items { out: Vec::new(), budget: &mut *self.budget };
            if out.is_empty() {
                items.put(Item::Ruler(first_ruler(&self.setup, alignment)))?;
            }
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
                            let number = u16::from_be_bytes([high, low]);
                            let of = |fonts: &[Font]| fonts.iter().position(|font| font.number == number);
                            let font = of(&self.fonts).unwrap_or_else(|| {
                                let name = mac_font::name(number).unwrap_or_default().to_owned();
                                self.fonts.push(Font { number, name });
                                self.fonts.len() - 1
                            });
                            look = Look { font: font as u16, size: size.into(), style, ..look };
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
            let start = if entry[0] & flag::PAGE != 0 { Start::Page } else { Start::Below };
            let height = u16::from_be_bytes([entry[4], entry[5]]).into();
            out.push(Text { start, keep: entry[0] & flag::KEEP != 0, height, items: items.out });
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
