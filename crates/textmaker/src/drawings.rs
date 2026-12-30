//! What is drawn or stands free on a page in the wide versions: Office Art, which Microsoft has described ([MS-ODRAW]), with a list
//! before it of what the program itself says of each shape.

use docmeleon_core::{Budget, Error};

use crate::bytes::{long, size, wide_text, word};
use crate::file::File;

/// Kinds of records.
const STORE_AND_MORE: u16 = 0xf000;
const STORE: u16 = 0xf001;
const SHAPE: u16 = 0xf004;
const PICTURE: u16 = 0xf007;
const SHAPE_ID: u16 = 0xf00a;
const OPTIONS: u16 = 0xf00b;
const ANCHOR: u16 = 0xf010;
/// Pictures as they are in the store, in the formats that are files: how many bytes two of its names take, and one more byte.
const JPEG: u16 = 0xf01d;
const PNG: u16 = 0xf01e;
const DIB: u16 = 0xf01f;
const NAME: usize = 16;
/// How long the entry of a picture is before its record.
const ENTRY: usize = 36;

/// What a shape can say: the number of its picture, and the words of one that is made of letters.
const PICTURE_NUMBER: u16 = 260;
const WORDS: u16 = 192;

/// The number of the first shape, which is all of them together. That of the first entry of the list comes next.
const FIRST: usize = 1024;

/// What an entry is, by its first word.
const TEXT: u16 = 6;
/// Where the frame of one with text begins.
const TEXT_PLACE: usize = 548;

/// Something that stands free.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Drawing {
    /// Where in the file its entry is, and if it has text, its frame.
    pub(crate) place: usize,
    pub(crate) text: Option<usize>,
    /// The number of its picture, from 1 on.
    pub(crate) picture: usize,
    pub(crate) words: String,
    pub(crate) anchor: Anchor,
}

/// Where it stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Anchor {
    /// The paragraph of the text that it goes with, or if there is none, only its page.
    pub(crate) paragraph: Option<usize>,
    pub(crate) page: usize,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

/// All drawings of a file, and its pictures.
#[derive(Debug, Default)]
pub(crate) struct Drawings<'a> {
    pub(crate) all: Vec<Drawing>,
    /// The files of the pictures; empty ones where they are of a kind that is not read.
    pub(crate) pictures: Vec<&'a [u8]>,
    /// Not all of it could be read.
    pub(crate) is_damaged: bool,
}

struct Record<'a> {
    head: u16,
    kind: u16,
    data: &'a [u8],
}

fn records(data: &[u8]) -> impl Iterator<Item = Record<'_>> {
    let mut rest = data;
    std::iter::from_fn(move || {
        let (head, behind) = rest.split_at_checked(8)?;
        let len = size(head, 4).min(behind.len());
        rest = &behind[len..];
        Some(Record { head: word(head, 0), kind: word(head, 2), data: &behind[..len] })
    })
}

impl<'a> Drawings<'a> {
    pub(crate) fn new(file: &'a File<'_>, budget: &mut Budget) -> Result<Drawings<'a>, Error> {
        let table = file.table(crate::file::id::DRAWINGS);
        let data = table.data;
        let mut drawings = Drawings::default();
        budget.work(data.len())?;
        let mut at = 4;
        for _ in 0..long(data, 0) {
            let Some(entry) = data.get(at + 4..).and_then(|rest| rest.get(..size(data, at))) else {
                drawings.is_damaged = true;
                return Ok(drawings);
            };
            budget.memory(size_of::<Drawing>())?;
            let place = table.place + at + 4;
            let text = (word(entry, 0) == TEXT).then_some(place + TEXT_PLACE);
            drawings.all.push(Drawing { place, text, ..Drawing::default() });
            at += 4 + entry.len();
        }
        // Behind the length of all of it. An empty table ends here.
        let rest = data.get(at + 4..).unwrap_or_default();
        let Some(first) = records(rest).next().filter(|first| first.kind == STORE_AND_MORE) else {
            drawings.is_damaged = !drawings.all.is_empty();
            return Ok(drawings);
        };
        for store in records(first.data).filter(|record| record.kind == STORE) {
            for entry in records(store.data) {
                budget.memory(size_of::<&[u8]>())?;
                drawings.pictures.push(if entry.kind == PICTURE { picture(entry.data) } else { &[] });
            }
        }
        // Then come the drawings, each with a byte before it.
        let mut rest = &rest[8 + first.data.len()..];
        while let Some(drawing) = rest.get(1..).and_then(|rest| records(rest).next()) {
            rest = &rest[9 + drawing.data.len()..];
            drawings.shapes(drawing.data, 0, budget)?;
        }
        Ok(drawings)
    }

    /// Takes what the shapes in these records say.
    fn shapes(&mut self, data: &[u8], depth: usize, budget: &mut Budget) -> Result<(), Error> {
        budget.depth(depth)?;
        budget.work(data.len())?;
        for record in records(data) {
            match record.kind {
                SHAPE => self.shape(record.data),
                _ if record.head & 15 == 15 => self.shapes(record.data, depth + 1, budget)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn shape(&mut self, data: &[u8]) {
        let id =
            records(data).find(|record| record.kind == SHAPE_ID).map_or(0, |record| size(record.data, 0));
        let Some(own) = id.checked_sub(FIRST + 1).and_then(|at| self.all.get_mut(at)) else { return };
        for record in records(data) {
            match record.kind {
                OPTIONS => {
                    let count = usize::from(record.head >> 4);
                    let options = record.data.as_chunks::<6>().0.iter().take(count);
                    // What is long comes behind the list.
                    let mut behind = 6 * count;
                    for option in options {
                        let (id, value) = (word(option, 0), size(option, 2));
                        if id & 0x3fff == PICTURE_NUMBER {
                            own.picture = value;
                        }
                        if id & 0x8000 != 0 {
                            let long = record.data.get(behind..).unwrap_or_default();
                            if id & 0x3fff == WORDS {
                                own.words = wide_text(&long[..value.min(long.len())]);
                            }
                            behind = behind.saturating_add(value);
                        }
                    }
                }
                ANCHOR => own.anchor = anchor(record.data),
                _ => {}
            }
        }
    }
}

/// The program's own way to say where a shape is: first the paragraph and bits, and at the end where it was on the page.
fn anchor(data: &[u8]) -> Anchor {
    /// It goes with the paragraph.
    const WITH_PARAGRAPH: u32 = 0x20;
    let count = data.len() / 4;
    let last = |n: usize| count.checked_sub(n).map_or(0, |at| long(data, 4 * at) as i32);
    Anchor {
        paragraph: (long(data, 4) & WITH_PARAGRAPH != 0).then(|| size(data, 0)),
        page: usize::try_from(last(3)).unwrap_or(0),
        x: last(2),
        y: last(1),
        width: last(5),
        height: last(4),
    }
}

/// The file in the entry of a picture.
fn picture(entry: &[u8]) -> &[u8] {
    let own = entry.get(ENTRY..).and_then(|rest| records(rest).next());
    let Some(own) = own.filter(|own| matches!(own.kind, JPEG | PNG | DIB)) else { return &[] };
    // An odd number says that there is a second name.
    let names = if own.head >> 4 & 1 != 0 { 2 } else { 1 };
    own.data.get(names * NAME + 1..).unwrap_or_default()
}
