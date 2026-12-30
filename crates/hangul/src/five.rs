//! Version 5: an OLE file. One stream says what the document has for its text to refer to, and each section has a stream. All of
//! these are records in each other, mostly packed.

mod boxes;
mod list;
mod looks;
mod read;

use docmeleon_core::{Budget, Error};

use crate::bytes::{Reader, long, word, words};

pub(crate) use read::read;

/// What the kinds of records start from.
const FIRST: u16 = 0x10;
/// A record that is as long as this or longer has its length behind its head.
const LONG: usize = 0xfff;

/// The kinds of records, as the description counts them.
pub(crate) mod tag {
    pub(crate) const COUNTS: u16 = 1;
    pub(crate) const FILE: u16 = 2;
    pub(crate) const FONT: u16 = 3;
    pub(crate) const FILL: u16 = 4;
    pub(crate) const CHARS: u16 = 5;
    pub(crate) const TABS: u16 = 6;
    pub(crate) const NUMBERS: u16 = 7;
    pub(crate) const BULLET: u16 = 8;
    pub(crate) const PARAS: u16 = 9;
    pub(crate) const STYLE: u16 = 10;
    pub(crate) const PARAGRAPH: u16 = 50;
    pub(crate) const TEXT: u16 = 51;
    pub(crate) const RUNS: u16 = 52;
    pub(crate) const MARKS: u16 = 54;
    pub(crate) const CONTROL: u16 = 55;
    pub(crate) const LIST: u16 = 56;
    pub(crate) const PAGE: u16 = 57;
    pub(crate) const NOTES: u16 = 58;
    pub(crate) const PAGE_BORDER: u16 = 59;
    pub(crate) const SHAPE: u16 = 60;
    pub(crate) const TABLE: u16 = 61;
    pub(crate) const PICTURE: u16 = 69;
    pub(crate) const DATA: u16 = 71;
    pub(crate) const EQUATION: u16 = 72;
    pub(crate) const MEMO: u16 = 77;
}

/// A record.
#[derive(Clone, Copy, Debug)]
struct Record<'a> {
    kind: u16,
    level: u16,
    data: &'a [u8],
    /// Where the next one is that is not in this one.
    end: usize,
}

/// The records of a stream.
#[derive(Debug, Default)]
pub(crate) struct Records<'a> {
    all: Vec<Record<'a>>,
    /// The stream ends where a record does.
    pub(crate) is_whole: bool,
}

/// A record and those in it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Node<'r, 'a> {
    records: &'r Records<'a>,
    at: usize,
}

impl<'a> Records<'a> {
    pub(crate) fn new(data: &'a [u8], budget: &mut Budget) -> Result<Records<'a>, Error> {
        let mut records = Records { all: Vec::new(), is_whole: true };
        // Those that the next record may be in.
        let mut open: Vec<usize> = Vec::new();
        let mut reader = Reader::new(data);
        while let Some(head) = reader.long() {
            let length = match (head >> 20) as usize {
                LONG => reader.long().map(|length| length as usize),
                length => Some(length),
            };
            let Some(length) = length else {
                records.is_whole = false;
                break;
            };
            let data = reader.take(length).unwrap_or_else(|| {
                records.is_whole = false;
                let rest = reader.rest();
                reader.take(rest.len()).unwrap_or_default()
            });
            budget.work(8)?;
            budget.memory(2 * size_of::<Record>() + 16)?;
            let level = (head >> 10 & 0x3ff) as u16;
            let at = records.all.len();
            while let Some(last) = open.pop_if(|last| records.all[*last].level >= level) {
                records.all[last].end = at;
            }
            open.push(at);
            // What is not a kind of record is one that nobody knows.
            let kind = ((head & 0x3ff) as u16).checked_sub(FIRST).unwrap_or(u16::MAX);
            records.all.push(Record { kind, level, data, end: 0 });
        }
        records.is_whole &= reader.rest().is_empty();
        let end = records.all.len();
        open.into_iter().for_each(|last| records.all[last].end = end);
        Ok(records)
    }

    /// Those that are in no other one.
    pub(crate) fn outer(&self) -> impl Iterator<Item = Node<'_, 'a>> {
        self.between(0, self.all.len())
    }

    /// All, in the order of the stream.
    pub(crate) fn all(&self) -> impl Iterator<Item = Node<'_, 'a>> {
        (0..self.all.len()).map(|at| Node { records: self, at })
    }

    fn between(&self, from: usize, to: usize) -> impl Iterator<Item = Node<'_, 'a>> {
        let mut at = from;
        std::iter::from_fn(move || {
            let record = self.all.get(at).filter(|_| at < to)?;
            let node = Node { records: self, at };
            at = record.end;
            Some(node)
        })
    }
}

impl<'r, 'a> Node<'r, 'a> {
    pub(crate) fn kind(self) -> u16 {
        self.records.all[self.at].kind
    }

    pub(crate) fn data(self) -> &'a [u8] {
        self.records.all[self.at].data
    }

    /// The records that are right in this one.
    pub(crate) fn inner(self) -> impl Iterator<Item = Node<'r, 'a>> {
        self.records.between(self.at + 1, self.records.all[self.at].end)
    }

    /// The first of a kind in this one.
    pub(crate) fn first(self, kind: u16) -> Option<Node<'r, 'a>> {
        self.inner().find(|node| node.kind() == kind)
    }

    /// The four letters that say what a control or a shape is. The file has the last one first.
    pub(crate) fn name(self) -> [u8; 4] {
        long(self.data(), 0).to_be_bytes()
    }
}

/// Text of two bytes a letter, with its length before it, at a place; and where it ends.
pub(crate) fn text(data: &[u8], at: usize) -> (String, usize) {
    let end = at + 2 + 2 * usize::from(word(data, at));
    let bytes = data.get(at + 2..end.min(data.len())).unwrap_or_default();
    let units = words(bytes).take_while(|&unit| unit != 0);
    (char::decode_utf16(units).map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER)).collect(), end)
}

/// The name that a field or a bookmark has in a record of its own: a set of properties with one text.
pub(crate) fn name(control: Node<'_, '_>) -> Option<String> {
    const TEXT: u16 = 1;
    let data = control.first(tag::DATA)?.data();
    let (name, _) = text(data, 10);
    (word(data, 8) == TEXT && !name.is_empty()).then_some(name)
}
