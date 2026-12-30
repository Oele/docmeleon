//! The things that the texts name by a number: rulers, headers, notes, pictures and more.

use docmeleon_core::{Budget, Error};

use crate::file::{bytes, u16_at, u32_at};

/// The kinds of things. Those of which nothing is needed but how long they are have no name here.
pub(crate) mod kind {
    /// How the text stands in columns.
    pub(crate) const COLUMNS: u8 = 0x00;
    pub(crate) const RULER: u8 = 0x01;
    /// The number before a paragraph.
    pub(crate) const NUMBER: u8 = 0x02;
    /// A look: only what changes, or one with a name and all that belongs to it.
    pub(crate) const LOOK: u8 = 0x03;
    /// An entry in a list of contents.
    pub(crate) const ENTRY: u8 = 0x06;
    /// The text of a chapter.
    pub(crate) const CHAPTER: u8 = 0x0a;
    /// A remark that lies on the text.
    pub(crate) const REMARK: u8 = 0x0b;
    pub(crate) const NOTE: u8 = 0x0c;
    /// Text for a list of contents.
    pub(crate) const FOR_CONTENTS: u8 = 0x0f;
    pub(crate) const HEADER: u8 = 0x11;
    pub(crate) const FOOTER: u8 = 0x12;
    /// Frames with text of their own.
    pub(crate) const FRAME: u8 = 0x13;
    pub(crate) const OTHER_FRAME: u8 = 0x14;
    pub(crate) const PICTURE: u8 = 0x15;
    /// Something with a name that stands for a text, or for what the program works out.
    pub(crate) const VARIABLE: u8 = 0x18;
    /// A place that references name, and such a reference.
    pub(crate) const TARGET: u8 = 0x19;
    pub(crate) const REFERENCE: u8 = 0x1a;
    /// Where a variable is used.
    pub(crate) const USE: u8 = 0x1e;
}

/// Where the number of the piece with its text or its picture is in a thing that has one, and where its own number.
const PIECE: usize = 34;
const OWN: usize = 36;
const CHAPTER_LEN: usize = 191;
/// No thing of an unknown kind is looked for further than this.
const FURTHEST: usize = 1024;

/// How long a thing is that these bytes start with; none if the kind is not known, or if it is cut off.
fn len(kind: u8, data: &[u8]) -> Option<usize> {
    let word = |at: usize| u16_at(data, at).map(usize::from);
    let long = |at: usize| u32_at(data, at).map(|len| len as usize);
    let len = match kind {
        kind::COLUMNS | kind::RULER => long(0)?.checked_add(4)?,
        kind::NUMBER => 25,
        kind::LOOK => word(0)? + 2,
        kind::ENTRY | kind::USE => 2,
        kind::CHAPTER => CHAPTER_LEN,
        kind::REMARK => 76 + word(74)?.next_multiple_of(2),
        kind::NOTE | kind::FOR_CONTENTS | kind::HEADER | kind::FOOTER => 73,
        kind::FRAME | kind::OTHER_FRAME => 219 + 4 * word(102)?,
        kind::PICTURE if *data.get(72)? == 0 => 74,
        kind::PICTURE => long(73)?.checked_add(78)?,
        kind::VARIABLE => 78 + word(74)?,
        kind::TARGET => 22 + word(20)?,
        kind::REFERENCE => 12,
        _ => return None,
    };
    (len <= data.len()).then_some(len)
}

/// Whether a thing of this kind has a piece of its own, and says its own number.
fn has_piece(kind: u8) -> bool {
    matches!(kind, kind::CHAPTER..=kind::NOTE | kind::FOR_CONTENTS | kind::HEADER..=kind::PICTURE | kind::VARIABLE)
}

/// A thing in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    number: u16,
    kind: u8,
    next: u16,
    start: usize,
    end: usize,
}

/// A thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Item<'a> {
    pub(crate) number: u16,
    pub(crate) kind: u8,
    /// The number of the next one of its kind.
    pub(crate) next: u16,
    data: &'a [u8],
}

impl Item<'_> {
    pub(crate) fn word(&self, at: usize) -> u16 {
        u16_at(self.data, at).unwrap_or(0)
    }

    pub(crate) fn byte(&self, at: usize) -> u8 {
        self.data.get(at).copied().unwrap_or(0)
    }

    /// Whether it is so long that it has a byte at this place.
    pub(crate) fn has(&self, at: usize) -> bool {
        at < self.data.len()
    }

    /// A number with 16 bits behind the point.
    pub(crate) fn fixed(&self, at: usize) -> i32 {
        bytes(self.data, at).map_or(0, i32::from_be_bytes)
    }

    /// The piece that has its text or its picture, if it has one.
    pub(crate) fn piece(&self) -> Option<u16> {
        (u16_at(self.data, OWN)? == self.number).then(|| u16_at(self.data, PIECE))?
    }
}

/// All things of a document.
#[derive(Clone, Debug, Default)]
pub(crate) struct Items {
    entries: Vec<Entry>,
    data: Vec<u8>,
    /// Some of what the list has could not be read.
    pub(crate) is_damaged: bool,
}

impl Items {
    pub(crate) fn new(list: &[u8], data: Vec<u8>, budget: &mut Budget) -> Result<Items, Error> {
        let mut items = Items { data, ..Items::default() };
        let count = u16_at(list, 0).unwrap_or(0);
        budget.memory(usize::from(count) * size_of::<Entry>())?;
        budget.work(usize::from(count) + list.len())?;
        let mut rest = list.get(6..).unwrap_or_default();
        // Zero is counted, but not in the list. A number that is free has one byte.
        for number in 1..count {
            rest = match rest {
                [0, rest @ ..] => rest,
                [_, kind, a, b, _, _, rest @ ..] => {
                    let next = u16::from_be_bytes([*a, *b]);
                    items.entries.push(Entry { number, kind: *kind, next, start: 0, end: 0 });
                    rest
                }
                _ => {
                    items.is_damaged = true;
                    break;
                }
            };
        }
        let mut at = 0;
        for index in 0..items.entries.len() {
            let rest = &items.data[at..];
            let known = len(items.entries[index].kind, rest);
            let Some(len) = known.map_or_else(|| items.search(index, at, budget), |len| Ok(Some(len)))?
            else {
                items.entries.truncate(index);
                items.is_damaged = true;
                break;
            };
            (items.entries[index].start, items.entries[index].end) = (at, at + len);
            at += len;
        }
        Ok(items)
    }

    /// How long a thing of an unknown kind is: so long that those after it are in their places.
    fn search(&self, index: usize, at: usize, budget: &mut Budget) -> Result<Option<usize>, Error> {
        for len in 0..=FURTHEST.min(self.data.len() - at) {
            if self.fits(index + 1, at + len, budget)? {
                return Ok(Some(len));
            }
        }
        Ok(None)
    }

    /// Whether the things from this one on can start at this place, as far as the first one that says its number.
    fn fits(&self, index: usize, mut at: usize, budget: &mut Budget) -> Result<bool, Error> {
        for entry in &self.entries[index..] {
            budget.work(1)?;
            let Some(len) = len(entry.kind, &self.data[at..]) else { return Ok(false) };
            if has_piece(entry.kind) {
                return Ok(u16_at(&self.data, at + OWN) == Some(entry.number));
            }
            at += len;
        }
        Ok(at == self.data.len())
    }

    /// Adds a chapter of which only the text was found.
    pub(crate) fn add_chapter(&mut self, piece: u16, budget: &mut Budget) -> Result<(), Error> {
        let number = self.entries.last().map_or(0, |entry| entry.number).saturating_add(1);
        budget.memory(CHAPTER_LEN + size_of::<Entry>())?;
        let start = self.data.len();
        self.data.resize(start + CHAPTER_LEN, 0);
        self.data[start + PIECE..][..2].copy_from_slice(&piece.to_be_bytes());
        self.data[start + OWN..][..2].copy_from_slice(&number.to_be_bytes());
        self.entries.push(Entry { number, kind: kind::CHAPTER, next: 0, start, end: self.data.len() });
        Ok(())
    }

    /// The thing with this number.
    pub(crate) fn get(&self, number: u16) -> Option<Item<'_>> {
        let at = self.entries.binary_search_by_key(&number, |entry| entry.number).ok()?;
        Some(self.item(&self.entries[at]))
    }

    /// The thing with this number, if it is of this kind.
    pub(crate) fn of_kind(&self, number: u16, kind: u8) -> Option<Item<'_>> {
        self.get(number).filter(|item| item.kind == kind)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = Item<'_>> {
        self.entries.iter().map(|entry| self.item(entry))
    }

    fn item(&self, entry: &Entry) -> Item<'_> {
        let Entry { number, kind, next, start, end } = *entry;
        Item { number, kind, next, data: &self.data[start..end] }
    }
}
