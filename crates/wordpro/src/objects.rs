//! The objects of a file, and the numbers and references in them.
//!
//! The main stream is a row of objects, each with a head that says what it is, what its number is and how long it is. There are two
//! kinds of files. In that of Word Pro 96 a head has four letters for what the object is, and all numbers are written out. In that of
//! 97 and later the letters have become a number, data may be packed, and the first half of a number of an object, which is the
//! time when somebody made it, is a place in a table behind the index.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;

use docmeleon_core::{Budget, Error};

/// What the main stream begins with, packed or not.
pub(crate) const MAGIC: &[u8] = b"LWP7";
/// The length of an object's head in the older kind of file, and that of the first object in each.
const HEAD: usize = 26;
/// The first version of the newer kind.
const NEWER: u16 = 0x0701;
/// Objects from this number on are parts of the index.
const INDEX: u16 = 0xfff0;

/// What an object is.
pub(crate) mod tag {
    pub(crate) const PARAGRAPH: u16 = 0x00;
    pub(crate) const DOCUMENT: u16 = 0x05;
    pub(crate) const DIVISION: u16 = 0x07;
    pub(crate) const STORY: u16 = 0x0d;
    pub(crate) const TABLE: u16 = 0x11;
    pub(crate) const CELL: u16 = 0x12;
    pub(crate) const STYLE: u16 = 0x17;
    /// A cell that is one with others, and each of those others.
    pub(crate) const JOINED_CELL: u16 = 0x1c;
    pub(crate) const COVERED_CELL: u16 = 0x1d;
    pub(crate) const TABLE_LAYOUT: u16 = 0x1f;
    pub(crate) const ROW: u16 = 0x20;
    pub(crate) const COLUMN: u16 = 0x23;
    pub(crate) const TABS: u16 = 0x26;
    pub(crate) const GRAPHIC: u16 = 0x29;
    pub(crate) const MARK: u16 = 0x2d;
    pub(crate) const OLE: u16 = 0x36;
    pub(crate) const FIELD: u16 = 0x57;
    pub(crate) const CLICK_HERE: u16 = 0x5e;
    pub(crate) const CHARACTER_STYLE: u16 = 0x6a;
    pub(crate) const GROUP: u16 = 0x6c;
    /// The frame around a table, and the table with its headings.
    pub(crate) const TABLE_FRAME: u16 = 0x6d;
    pub(crate) const WHOLE_TABLE: u16 = 0x73;
    pub(crate) const HEADING_LAYOUT: u16 = 0x75;
    pub(crate) const HEADING_ROW: u16 = 0x76;
    /// What stands before the paragraphs of a list.
    pub(crate) const BULLET: u16 = 0x7f;
    pub(crate) const SECTION: u16 = 0x88;
    pub(crate) const HEADER: u16 = 0x8b;
    pub(crate) const FOOTER: u16 = 0x8c;
    pub(crate) const FRAME: u16 = 0x8d;
    pub(crate) const PAGE: u16 = 0x8f;
    /// What a document says of itself.
    pub(crate) const DESCRIPTION: u16 = 0x89;
    /// What holds the documents in a document.
    pub(crate) const SOCKET: u16 = 0x9b;
    /// What this library does not look into.
    pub(crate) const OTHER: u16 = 0xffff;
}

/// The letters of the older kind for the numbers of the newer one.
const LETTERS: [(&[u8; 4], u16); 37] = [
    (b"Para", tag::PARAGRAPH),
    (b"Doc ", tag::DOCUMENT),
    (b"DivI", tag::DIVISION),
    (b"Stry", tag::STORY),
    (b"Tabl", tag::TABLE),
    (b"CelL", tag::CELL),
    (b"PSty", tag::STYLE),
    (b"CnCL", tag::JOINED_CELL),
    (b"HnCL", tag::COVERED_CELL),
    (b"TbLy", tag::TABLE_LAYOUT),
    (b"RowL", tag::ROW),
    (b"ColL", tag::COLUMN),
    (b"Tab ", tag::TABS),
    (b"Grph", tag::GRAPHIC),
    (b"SMrk", tag::MARK),
    (b"OleO", tag::OLE),
    (b"TMrL", tag::FIELD),
    (b"CHMk", tag::CLICK_HERE),
    (b"CSty", tag::CHARACTER_STYLE),
    (b"GrpL", tag::GROUP),
    (b"STbL", tag::TABLE_FRAME),
    (b"SuTb", tag::WHOLE_TABLE),
    (b"TbHL", tag::HEADING_LAYOUT),
    (b"RoHL", tag::HEADING_ROW),
    (b"SBul", tag::BULLET),
    (b"Sect", tag::SECTION),
    (b"HdrL", tag::HEADER),
    (b"FtrL", tag::FOOTER),
    (b"Fram", tag::FRAME),
    (b"Page", tag::PAGE),
    (b"DocD", tag::DESCRIPTION),
    (b"DSox", tag::SOCKET),
    // A table of contents, and texts beside each other, are tables of another name.
    (b"Tstl", tag::TABLE_FRAME),
    (b"SPCL", tag::TABLE_FRAME),
    (b"PCol", tag::TABLE),
    (b"PCLy", tag::TABLE_LAYOUT),
    (b"ONdx", INDEX),
];

/// The same in the newer kind, where they have numbers of their own.
fn usual(tag: u16) -> u16 {
    match tag {
        0x95 | 0xae => tag::TABLE_FRAME,
        0xa3 => tag::TABLE,
        0xce => tag::TABLE_LAYOUT,
        0xcf => tag::CELL,
        tag => tag,
    }
}

/// The number of an object: when it was made, and a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Id(pub(crate) u32, pub(crate) u16);

/// The kinds of files. The oldest one is of the first months: more numbers have a part that is always zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Form {
    Early,
    Old,
    New,
}

/// The objects of a file.
pub(crate) struct Objects<'a> {
    pub(crate) form: Form,
    pub(crate) version: u16,
    data: Cow<'a, [u8]>,
    all: BTreeMap<Id, (u16, Range<usize>)>,
    times: Vec<u32>,
    /// All objects were found, up to the end of the stream.
    pub(crate) is_whole: bool,
}

/// An object in the newer kind of file, before its number is known.
struct Found {
    at: usize,
    tag: u16,
    time: u8,
    number: u16,
    data: Range<usize>,
    is_packed: bool,
}

impl<'a> Objects<'a> {
    /// The objects of a stream that begins with [`MAGIC`].
    pub(crate) fn read(data: Cow<'a, [u8]>, budget: &mut Budget) -> Result<Objects<'a>, Error> {
        budget.work(data.len())?;
        let mut objects = Objects {
            form: Form::Old,
            version: 0,
            data,
            all: BTreeMap::new(),
            times: Vec::new(),
            is_whole: false,
        };
        let mut head = Numbers::new(&objects.data);
        // The magic, and the head of an object of which the last part is how long it is.
        let Some(size) = head.skip(HEAD).and_then(|()| head.u32()) else { return Ok(objects) };
        let start = head.at;
        let Some(first) = head.take(size as usize) else { return Ok(objects) };
        let after = start + first.len();
        objects.version = Numbers::new(first).u16().unwrap_or(0);
        if objects.version >= NEWER {
            objects.form = Form::New;
            let index = first.get(16..).and_then(|rest| Numbers::new(rest).u32());
            objects.newer(after, index.map_or(usize::MAX, |at| at as usize), budget)?;
        } else {
            objects.older(after, budget)?;
        }
        Ok(objects)
    }

    fn older(&mut self, start: usize, budget: &mut Budget) -> Result<(), Error> {
        let mut numbers = Numbers { data: &self.data, at: start };
        // The first object is a part of the index. In the oldest files the length of its data is behind four bytes of nothing.
        let is_early = self.data.get(start..start + 4) == Some(b"ONdx")
            && self.data.get(start + HEAD - 4..start + HEAD) == Some(&[0; 4]);
        if is_early {
            self.form = Form::Early;
        }
        let mut next = || {
            let letters: [u8; 4] = numbers.take(4)?.try_into().ok()?;
            let is_name = letters.iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b' ');
            if !is_name {
                return None;
            }
            let id = Id(numbers.u32()?, numbers.u16()?);
            numbers.skip(if is_early { 16 } else { 12 })?;
            let size = numbers.u32()? as usize;
            let from = numbers.at;
            numbers.skip(size)?;
            let tag = LETTERS.iter().find(|(name, _)| **name == letters).map_or(tag::OTHER, |(_, tag)| *tag);
            Some((id, tag, from..from + size, numbers.at))
        };
        let mut end = start;
        while let Some((id, tag, data, after)) = next() {
            budget.memory(64)?;
            end = after;
            // Of an object that is there more than once the last one holds, also if that says that it is gone.
            if tag != INDEX {
                self.all.insert(id, (tag, data));
            }
        }
        self.is_whole = end == self.data.len();
        Ok(())
    }

    fn newer(&mut self, start: usize, index: usize, budget: &mut Budget) -> Result<(), Error> {
        let mut numbers = Numbers { data: &self.data, at: start };
        let mut next = || {
            let at = numbers.at;
            let (tag, flags) = (numbers.u16()?, numbers.u8()?);
            let (mut time, mut number) = (0, 0);
            if tag >= INDEX {
                numbers.skip(9)?;
            } else {
                (time, number) = (numbers.u8()?, numbers.u16()?);
                numbers.skip(match flags >> 2 & 3 {
                    1 => 1,
                    2 => 2,
                    _ => return None,
                })?;
            }
            let size = match flags >> 4 & 3 {
                1 => numbers.u8()?.into(),
                2 => numbers.u16()?.into(),
                3 => numbers.u32()? as usize,
                _ => return None,
            };
            let from = numbers.at;
            numbers.skip(size)?;
            Some(Found { at, tag, time, number, data: from..from + size, is_packed: flags & 0x80 != 0 })
        };
        let mut found = Vec::new();
        while let Some(object) = next() {
            budget.memory(2 * size_of::<Found>() + 64)?;
            found.push(object);
        }
        self.is_whole = numbers.at == self.data.len();

        let unpack = |object: &Found, out: &mut Vec<u8>, budget: &mut Budget| {
            let packed = &self.data[object.data.clone()];
            if !object.is_packed {
                budget.memory(packed.len())?;
                out.extend_from_slice(packed);
                return Ok(());
            }
            unpack(packed, out, budget)
        };
        let mut data = Vec::new();
        if let Some(object) = found.iter().find(|object| object.at == index) {
            unpack(object, &mut data, budget)?;
            self.times = times(&data).unwrap_or_default();
            budget.memory(4 * self.times.len())?;
        }
        self.is_whole &= !self.times.is_empty();
        data.clear();
        for object in found.iter().filter(|object| object.tag < INDEX) {
            let from = data.len();
            unpack(object, &mut data, budget)?;
            let id = Id(time(&self.times, object.time), object.number);
            self.all.insert(id, (usual(object.tag), from..data.len()));
        }
        self.data = Cow::Owned(data);
        Ok(())
    }

    /// The numbers in an object, if there is one of this kind with this number.
    pub(crate) fn get(&self, id: Option<Id>, tag: u16) -> Option<Reading<'_>> {
        self.any(id).filter(|(own, _)| *own == tag).map(|(_, reading)| reading)
    }

    /// What an object is, and the numbers in it.
    pub(crate) fn any(&self, id: Option<Id>) -> Option<(u16, Reading<'_>)> {
        let (tag, data) = self.all.get(&id?)?;
        Some((*tag, self.reading(&self.data[data.clone()])))
    }

    /// Whether there is an object of this kind with this number.
    pub(crate) fn has(&self, id: Id, tag: u16) -> bool {
        self.all.get(&id).is_some_and(|(own, _)| *own == tag)
    }

    /// All objects by their numbers, with what they are.
    pub(crate) fn every(&self) -> impl Iterator<Item = (Id, u16, Reading<'_>)> {
        self.all.iter().map(|(id, (tag, data))| (*id, *tag, self.reading(&self.data[data.clone()])))
    }

    /// All objects of a kind.
    pub(crate) fn all(&self, tag: u16) -> impl Iterator<Item = (Id, Reading<'_>)> {
        self.every().filter(move |(_, own, _)| *own == tag).map(|(id, _, numbers)| (id, numbers))
    }

    /// How many objects there are.
    pub(crate) fn len(&self) -> usize {
        self.all.len()
    }

    /// Reads what stands in an object.
    pub(crate) fn reading<'b>(&'b self, data: &'b [u8]) -> Reading<'b> {
        Reading { numbers: Numbers::new(data), form: self.form, version: self.version, times: &self.times }
    }
}

/// The time at a place of the table, counted from 1. If the table is missing the place itself does as well.
fn time(times: &[u32], at: u8) -> u32 {
    usize::from(at).checked_sub(1).and_then(|at| times.get(at)).copied().unwrap_or(at.into())
}

/// The table of times that stands behind the first part of the index: first come the numbers of objects, of which most only say how
/// much they are more than the one before, then where each is, and if there are further parts of the index where those are.
fn times(index: &[u8]) -> Option<Vec<u32>> {
    let mut numbers = Numbers::new(index);
    let count = usize::from(numbers.u16()?);
    numbers.skip(6)?;
    for _ in 1..count {
        if numbers.u8()? == 0xff {
            numbers.skip(6)?;
        }
    }
    let after_places = numbers.at + 4 * count;
    // Whether there are further parts shows by what fits.
    [after_places, after_places + 4 * (count + 1)].into_iter().find_map(|at| {
        let mut numbers = Numbers { data: index, at };
        let count = usize::from(numbers.u16()?);
        let table = index.get(numbers.at..)?;
        (table.len() == 4 * count)
            .then(|| table.as_chunks().0.iter().map(|n| u32::from_le_bytes(*n)).collect())
    })
}

/// Unpacks data of which most zeros are only counted.
fn unpack(packed: &[u8], out: &mut Vec<u8>, budget: &mut Budget) -> Result<(), Error> {
    let mut rest = packed;
    while let Some((&code, after)) = rest.split_first() {
        let low = usize::from(code & 0x3f) + 1;
        let (zeros, letters) = match code >> 6 {
            0 => (low, 0),
            1 => (usize::from(code >> 3 & 7) + 1, usize::from(code & 7) + 1),
            2 => (1, low),
            _ => (0, low),
        };
        let (own, after) = after.split_at(letters.min(after.len()));
        budget.memory(zeros + own.len())?;
        out.resize(out.len() + zeros, 0);
        out.extend_from_slice(own);
        rest = after;
    }
    Ok(())
}

/// Numbers after each other, with the lowest byte first.
#[derive(Clone, Copy, Debug)]
struct Numbers<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Numbers<'a> {
    fn new(data: &'a [u8]) -> Numbers<'a> {
        Numbers { data, at: 0 }
    }

    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let taken = self.data.get(self.at..self.at.checked_add(len)?)?;
        self.at += len;
        Some(taken)
    }

    fn skip(&mut self, len: usize) -> Option<()> {
        self.take(len).map(|_| ())
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|bytes| bytes[0])
    }

    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

/// Reads what stands in an object. Nothing comes of it after its end.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reading<'a> {
    numbers: Numbers<'a>,
    pub(crate) form: Form,
    pub(crate) version: u16,
    times: &'a [u32],
}

/// The numbers of the first and the last of the objects in another one.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ends {
    pub(crate) first: Option<Id>,
}

/// What objects that are in a row and in each other begin with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Node<'a> {
    pub(crate) next: Option<Id>,
    pub(crate) previous: Option<Id>,
    /// The first of those in it.
    pub(crate) inner: Option<Id>,
    /// What it is in.
    pub(crate) outer: Option<Id>,
    pub(crate) name: &'a [u8],
}

impl<'a> Reading<'a> {
    pub(crate) fn is_new(&self) -> bool {
        self.form == Form::New
    }

    pub(crate) fn is_early(&self) -> bool {
        self.form == Form::Early
    }

    /// Other data of the same file.
    pub(crate) fn of(&self, data: &'a [u8]) -> Reading<'a> {
        Reading { numbers: Numbers::new(data), ..*self }
    }

    pub(crate) fn u8(&mut self) -> Option<u8> {
        self.numbers.u8()
    }

    pub(crate) fn u16(&mut self) -> Option<u16> {
        self.numbers.u16()
    }

    pub(crate) fn u32(&mut self) -> Option<u32> {
        self.numbers.u32()
    }

    pub(crate) fn i32(&mut self) -> Option<i32> {
        self.numbers.u32().map(u32::cast_signed)
    }

    pub(crate) fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        self.numbers.take(len)
    }

    pub(crate) fn skip(&mut self, len: usize) -> Option<()> {
        self.numbers.skip(len)
    }

    /// What was not read yet.
    pub(crate) fn rest(&self) -> &'a [u8] {
        self.numbers.data.get(self.numbers.at..).unwrap_or_default()
    }

    /// The number of another object, if one is named. The outer option is whether there was anything to read.
    pub(crate) fn id(&mut self) -> Option<Option<Id>> {
        const NONE: u16 = 0xffff;
        if self.is_new() {
            let at = self.u8()?;
            let first = if at == 0 { self.u32()? } else { time(self.times, at) };
            let id = Id(first, self.u16()?);
            return Some(Some(id).filter(|id| *id != Id(0, 0)));
        }
        if self.u16()? == NONE {
            return Some(None);
        }
        Some(Some(Id(self.u32()?, self.u16()?)))
    }

    /// The same where the oldest files have a number more.
    fn wide_id(&mut self) -> Option<Option<Id>> {
        let id = self.id()?;
        if self.is_early() {
            self.u16()?;
        }
        Some(id)
    }

    /// The first and the last object of a row.
    pub(crate) fn ends(&mut self) -> Option<Ends> {
        let first = self.id()?;
        if self.is_early() {
            self.id()?;
            self.u16()?;
        } else if first.is_some() {
            self.id()?;
        }
        Some(Ends { first })
    }

    /// The bytes of a text, or of a name.
    pub(crate) fn words(&mut self) -> Option<&'a [u8]> {
        const NONE: u16 = 0xffff;
        match self.u16()? {
            0 | NONE => Some(&[]),
            len => {
                // How many letters it has.
                self.u16()?;
                self.take(usize::from(len).checked_sub(2)?)
            }
        }
    }

    pub(crate) fn node(&mut self) -> Option<Node<'a>> {
        let (next, previous) = (self.wide_id()?, self.wide_id()?);
        let inner = self.ends()?.first;
        Some(Node { next, previous, inner, outer: self.wide_id()?, name: self.words()? })
    }

    /// What a text and a table begin with, up to what is in it.
    pub(crate) fn content(&mut self) -> Option<()> {
        self.node()?;
        if self.is_early() {
            self.u16()?;
        }
        self.id()?;
        self.ends()?;
        self.u16()?;
        self.u16()?;
        self.words()?;
        if self.is_early() {
            return self.u16().map(|_| ());
        }
        self.id()?;
        self.id()?;
        if self.is_new() && self.u8()? & 1 == 0 {
            self.u16()?;
        } else {
            self.id()?;
            self.u32()?;
        }
        Some(())
    }

    /// The first and the last paragraph of a text.
    pub(crate) fn story_ends(&mut self) -> Option<Ends> {
        if self.is_early() {
            let first = self.wide_id()?;
            self.wide_id()?;
            return Some(Ends { first });
        }
        self.ends()
    }

    /// What a later version of the program added: pieces with their length before them, until one without any.
    pub(crate) fn additions(&mut self) -> Option<()> {
        loop {
            match self.u16()? {
                0 => return Some(()),
                len => self.skip(len.into())?,
            }
        }
    }

    /// What a property says and what it leaves to what is below it: the bits that are on, and those that it says anything of. None if
    /// it says nothing at all.
    pub(crate) fn said(&mut self) -> Option<Option<Said>> {
        match self.u16()? {
            0 => Some(None),
            1 => {
                let said = Said { on: self.u16()?, mask: self.u16()? };
                self.u16()?;
                self.additions()?;
                Some(Some(said))
            }
            _ => None,
        }
    }
}

/// Bits that a property says are on, and those that it says anything of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Said {
    pub(crate) on: u16,
    pub(crate) mask: u16,
}
