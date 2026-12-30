//! The block with the text: objects on the pages, and behind each frame the lines that stand in it.

use std::ops::Range;

use docmeleon_core::{Budget, Error, Length, Unit};

use crate::file::{Block, Blocks, Order, UNICODE, number};

/// Places of objects are in dots of these.
const DOT: Unit = Unit::per_inch(90);
/// A place beyond this one is left of the page.
const MOST: i64 = 40_000;

/// Where in an object things are, by the version of the file.
#[derive(Clone, Copy, Debug)]
struct Places {
    fill: usize,
    id: usize,
    /// Its left upper corner and its right lower one, six bytes each. What the object is of its own follows.
    corners: usize,
    /// In a frame: its kind, the frame before it whose text goes on in it, and how long the object is.
    kind: usize,
    before: usize,
    len: usize,
    /// In a cell: the room beside its text and above it, how many columns and rows more it takes, and its lines.
    padding: usize,
    joined: usize,
    borders: usize,
}

const NEW: Places = Places {
    fill: 0x18,
    id: 0x28,
    corners: 0x36,
    kind: 0x43,
    before: 0x74,
    len: 0x72,
    padding: 0x68,
    joined: 0x78,
    borders: 0x82,
};
const OLD: Places = Places {
    fill: 0x0a,
    id: 0x10,
    corners: 0x24,
    kind: 0x39,
    before: 0x48,
    len: 0x46,
    padding: 0x54,
    joined: 0x58,
    borders: 0x5e,
};
const OLDEST: Places = Places {
    fill: 0x0a,
    id: 0x10,
    corners: 0x1c,
    kind: 0x31,
    before: 0x38,
    len: 0x36,
    padding: 0x44,
    joined: 0x48,
    borders: 0x4e,
};

/// What an object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The text itself goes through these.
    Body,
    /// Where it goes on pages like this one.
    Template,
    Header,
    Footer,
    /// The text of footnotes.
    Notes,
    /// It belongs to a table, whose rows are in some text.
    Cell,
    /// Text that stands on its own.
    Text,
    Picture,
    Drawing,
}

/// An object on a page.
#[derive(Clone, Debug)]
pub(crate) struct Object<'a> {
    pub(crate) place: usize,
    pub(crate) kind: Kind,
    pub(crate) id: u32,
    /// The page that it stands on. The first ones are master pages.
    pub(crate) page: usize,
    pub(crate) left: Length,
    pub(crate) top: Length,
    pub(crate) right: Length,
    pub(crate) bottom: Length,
    pub(crate) fill: u32,
    /// The text of another frame goes on in it.
    pub(crate) goes_on: bool,
    /// The lines in it.
    pub(crate) lines: Range<usize>,
    data: &'a [u8],
}

/// A line of text as the program had broken it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Line<'a> {
    /// Where in the file it is.
    pub(crate) place: usize,
    pub(crate) bits: u16,
    pub(crate) height: u32,
    pub(crate) tokens: &'a [u8],
}

/// What the program says of a cell of a table.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CellHead {
    pub(crate) beside: u16,
    pub(crate) above: u16,
    /// How many columns and rows more it takes.
    pub(crate) columns: u16,
    pub(crate) rows: u16,
    /// Its lines on the right, below, on the left and above: their width, their kind and their colour.
    pub(crate) borders: [Option<(u16, u8, u32)>; 4],
}

/// Everything in the block.
#[derive(Debug, Default)]
pub(crate) struct Objects<'a> {
    pub(crate) all: Vec<Object<'a>>,
    pub(crate) lines: Vec<Line<'a>>,
    /// From where on it could not be read.
    pub(crate) damage: Option<usize>,
    pub(crate) order: Order,
}

struct Reader<'a> {
    data: &'a [u8],
    version: u16,
    order: Order,
    places: Places,
}

impl<'a> Objects<'a> {
    pub(crate) fn of(
        blocks: &Blocks<'a>,
        block: Block<'a>,
        budget: &mut Budget,
    ) -> Result<Objects<'a>, Error> {
        let places = match blocks.version {
            UNICODE.. => NEW,
            3000.. => OLD,
            _ => OLDEST,
        };
        let reader = Reader { data: block.data, version: blocks.version, order: blocks.order, places };
        let mut objects = Objects { order: blocks.order, ..Objects::default() };
        let mut at = 0;
        let mut is_behind_object = false;
        while at < block.data.len() {
            if is_behind_object && let Some(end) = reader.outline(at) {
                at = end;
                continue;
            }
            let start = at;
            let Some(record) = reader.record(&mut at) else {
                objects.damage = Some(block.place + start);
                break;
            };
            let place = block.place + at - record.len();
            is_behind_object = reader.is_object(record);
            if is_behind_object {
                budget.memory(size_of::<Object<'_>>())?;
                let first = objects.lines.len();
                objects.all.push(reader.object(record, place, first));
            } else if !reader.is_sum(record) {
                let Some(line) = reader.line(record, place) else {
                    objects.damage = Some(place);
                    break;
                };
                budget.memory(size_of::<Line<'_>>())?;
                objects.lines.push(line);
                if let Some(object) = objects.all.last_mut() {
                    object.lines.end = objects.lines.len();
                }
            }
        }
        Ok(objects)
    }
}

impl<'a> Reader<'a> {
    /// An object or a line, with its length before it.
    fn record(&self, at: &mut usize) -> Option<&'a [u8]> {
        let len = number(self.data, at)? as usize;
        let record = self.data.get(*at..at.checked_add(len)?)?;
        *at += len;
        (len >= 6).then_some(record)
    }

    /// The shape of an object that is not a rectangle, as pairs of numbers behind it: where it ends.
    fn outline(&self, at: usize) -> Option<usize> {
        let head = self.data.get(at..at + 4)?;
        let len = self.order.long(head, 0) as usize;
        let end = at + 4 + len;
        ((8..=0x4000).contains(&len) && len.is_multiple_of(8) && end <= self.data.len()).then_some(end)
    }

    /// Nothing in the file says whether something is an object or a line. An object has its own length in it, or at least places that
    /// are zero, and no line has that.
    fn is_object(&self, record: &[u8]) -> bool {
        let kind = record[0] & 0x7f;
        if !(1..16).contains(&kind) {
            return false;
        }
        if self.version < UNICODE {
            return record.len() >= 40 && record[10..13] == [0; 3] && (1..16).contains(&record[13]);
        }
        let fill = self.order.long(record, self.places.fill);
        let has_len = usize::from(self.order.word(record, self.places.len)) == record.len();
        let is_short = matches!(record.len(), 66 | 94)
            && kind != 3
            && self.order.long(record, 0x2c) < 0x1_0000
            && !(0x0200_0000..=0xffff_ff00).contains(&fill);
        has_len || is_short
    }

    /// In old files what a cell reckons is behind it.
    fn is_sum(&self, record: &[u8]) -> bool {
        self.version < UNICODE
            && record.len() >= 12
            && usize::from(self.order.word(record, 2)) == record.len()
    }

    fn object(&self, record: &'a [u8], place: usize, first: usize) -> Object<'a> {
        let Places { fill, id, corners, kind, before, .. } = self.places;
        let kind = match record[0] & 0x7f {
            3 => match record.get(kind) {
                Some(0x81) => Kind::Body,
                Some(0x80) => Kind::Template,
                Some(0x82) => Kind::Notes,
                Some(1) => Kind::Header,
                Some(2) => Kind::Footer,
                Some(3) => Kind::Cell,
                _ => Kind::Text,
            },
            4 => Kind::Picture,
            _ => Kind::Drawing,
        };
        // Both have a fraction of one byte: that of the first is behind it, and the second is a byte and a word.
        let across = |at: usize| {
            let whole = i64::from(self.order.word(record, at));
            let part = i64::from(record.get(at + 2).copied().unwrap_or(0));
            dots((if whole > MOST { whole - 0x1_0000 } else { whole }) * 256 + part)
        };
        let down = |at: usize| {
            let high = i64::from(record.get(at + 3).copied().unwrap_or(0));
            dots(high << 16 | i64::from(self.order.word(record, at + 4)))
        };
        Object {
            place,
            kind,
            id: self.order.long(record, id),
            page: 0,
            left: across(corners),
            top: down(corners),
            right: across(corners + 6),
            bottom: down(corners + 6),
            fill: self.order.long(record, fill),
            goes_on: self.order.long(record, before) != 0,
            lines: first..first,
            data: record,
        }
    }

    fn line(&self, record: &'a [u8], place: usize) -> Option<Line<'a>> {
        // The oldest files have one byte of bits.
        let (bits, mut at) =
            if self.version < 3000 { (record[0].into(), 1) } else { (self.order.word(record, 0), 2) };
        let height = number(record, &mut at)?;
        // How much of it is above and below the foot of the letters, and how much room is left in it. Some bits have a number too.
        let more = 3 + (bits & 0xf00).count_ones();
        for _ in 0..more {
            number(record, &mut at)?;
        }
        Some(Line { place: place + at, bits, height, tokens: &record[at..] })
    }
}

/// Dots of the page with a fraction of 256.
fn dots(count: i64) -> Length {
    Length::new(count, DOT).scaled(1, 256)
}

impl Object<'_> {
    fn places(&self, blocks: &Blocks<'_>) -> Places {
        match blocks.version {
            UNICODE.. => NEW,
            3000.. => OLD,
            _ => OLDEST,
        }
    }

    /// Of a cell: what else is said of it.
    pub(crate) fn cell(&self, blocks: &Blocks<'_>) -> CellHead {
        let Places { padding, joined, borders, .. } = self.places(blocks);
        let word = |at: usize| blocks.order.word(self.data, at);
        // Two bytes before the lines say which sides have one.
        let sides = self.data.get(borders - 2).copied().unwrap_or(0);
        let borders = [0, 1, 2, 3].map(|side| {
            let at = borders + 8 * side;
            let kind = self.data.get(at + 3).copied().unwrap_or(0);
            (sides >> side & 1 != 0).then(|| (word(at), kind, blocks.order.long(self.data, at + 4)))
        });
        CellHead {
            beside: word(padding),
            above: word(padding + 2),
            columns: word(joined),
            rows: word(joined + 2),
            borders,
        }
    }

    /// Of a picture: its number, and what of it is shown in its own dots: from where, and how wide and high.
    pub(crate) fn picture(&self, blocks: &Blocks<'_>) -> (u16, [u32; 4]) {
        let at = self.places(blocks).corners + 12;
        let part = [0, 1, 2, 3].map(|n| blocks.order.long(self.data, at + 2 + 4 * n));
        (blocks.order.word(self.data, at), part)
    }
}
