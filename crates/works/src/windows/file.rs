//! What a file is, and what is in it: a stream with a list of parts, and storages with pictures and objects.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, Length, Limits, Unit};
use docmeleon_packing::ole::{self, Ole};

use super::block::{Block, Value};
use crate::Kind;
use crate::little::{long, part, utf16, word};
use crate::objects::{self, Image};

/// The stream that a document is in.
const MAIN: &str = "CONTENTS";
/// The streams of spreadsheets: Works 6 and later write files of Excel with names of their own.
const SHEETS: [&str; 2] = ["WksSSWorkBook", "Workbook"];
/// What lengths are measured in.
pub(super) const EMU: Unit = Unit::per_inch(914_400);
/// The pages that say how text looks have this length.
const PAGE: usize = 512;

/// How a file was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Version {
    /// As the first of these programs did.
    First,
    /// As later ones did, with another name at the start and the same parts.
    Later,
}

/// A text document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    version: Version,
}

/// What is in a document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// What is said of all of it: 0 how wide the paper is and 1 how high; 2 to 5 the margins at the top, left, bottom and right.
    pub document: Block,
    /// The fonts.
    pub fonts: Vec<Font>,
    /// The styles. The first is that of text that names none.
    pub styles: Vec<Style>,
    /// The texts.
    pub stories: Vec<Story>,
    /// What stands on a page by itself, or has a text or a picture of its own: 0 is the page, counted from 0, and 0xffff all of
    /// them; 1 what it is: 3 a picture, 6 a header, 7 a footer, 8 an object, 9 a text box, 12 a table; 4 and 5 where it is on the
    /// page; 6 and 7 its size; 12 its picture; 17 its object; 24 its text; 42 its table, with 44 columns and 45 rows.
    pub frames: Vec<Block>,
    /// How the cells of tables look.
    pub tables: Vec<Table>,
    /// The pictures and what objects look like.
    pub shown: Vec<Shown>,
    /// The objects that are words, drawn as a picture.
    pub words: Vec<Words>,
    /// How many places have names.
    pub bookmarks: usize,
    /// How many parts were not whole, or not known.
    pub damaged: usize,
}

/// A font.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Font {
    /// Its name.
    pub name: String,
    /// 1 with serifs, 2 without, 3 with one width, 4 as if written, 5 for decoration.
    pub family: u8,
}

/// A style.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// Its name; one of the program's own has none.
    pub name: String,
    /// Below zero for one of the program's own: those of Word, counted down from -1.
    pub number: i32,
    /// How its letters look.
    pub letters: Block,
    /// How its paragraphs stand.
    pub stand: Block,
}

/// A text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Story {
    /// 1 the main one, 5 that of a table or a text box, 6 a header, 7 a footer.
    pub kind: u32,
    /// Its paragraphs.
    pub paragraphs: Vec<Paragraph>,
    /// Behind how many of them each cell ends, if it is the text of a table.
    pub cells: Vec<usize>,
}

/// A paragraph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    /// How it stands, where that is not as its style says. 25 is the number of the style.
    pub stand: Arc<Block>,
    /// What is in it.
    pub pieces: Vec<Piece>,
    /// How its end looks.
    pub end: Arc<Block>,
}

/// Something in a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// How it looks, where that is not as the style of the paragraph says.
    pub look: Arc<Block>,
    /// What it is.
    pub content: Content,
}

/// What can be in a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// Letters, also tabs and the like.
    Text(String),
    /// Something that Works fills in; the look says what.
    Field,
    /// An object, a picture or a table that stands in the text. There is none if the file does not say which.
    Object(Option<Object>),
}

/// Something that stands in the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Object {
    /// 2 a picture or an object, 3 a table.
    pub kind: u32,
    /// How wide and how high it is.
    pub size: [Length; 2],
    /// Which one it is.
    pub number: u32,
}

/// The looks of a table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// Which one it is.
    pub number: u32,
    /// Its cells, row by row: 4 how wide and 5 how high it is, 6 to 9 the room at the top, left, bottom and right; 29 to 31 its
    /// colours and how they are mixed; from 32 on the colour, the kind and the width of the line at the top, 35 left, 38 right
    /// and 41 at the bottom.
    pub cells: Vec<Block>,
}

/// What a picture or an object shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// Which one it is.
    pub source: Source,
    pub(crate) image: Image,
}

/// Words that are drawn as a picture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    /// The number of the object.
    pub number: u32,
    /// The words. A line ends with 0D 0A.
    pub text: String,
    /// The name of the font.
    pub font: String,
}

/// Which of the pictures of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// The picture with this number.
    Picture(u32),
    /// The object with this number.
    Object(u32),
}

/// The program and the kind of a file, if it is of one of these programs.
pub fn kind(data: &[u8]) -> Option<(Version, Kind)> {
    if !ole::is_ole(data) {
        return None;
    }
    let mut budget = Budget::new(&Limits::default());
    let ole = Ole::open(data, &mut budget).ok()?;
    if ole.has(SHEETS[0]) && ole.has(SHEETS[1]) {
        return Some((Version::Later, Kind::Spreadsheet));
    }
    let main = ole.has(MAIN).then(|| ole.stream(MAIN, &mut budget).ok().flatten()).flatten()?;
    version(&main.data).map(|(version, _)| (version, Kind::Text))
}

/// How a stream was written, and whether that is known here.
fn version(main: &[u8]) -> Option<(Version, bool)> {
    let version = match main.get(..8)? {
        b"CHNKINK " => Version::First,
        b"CHNKWKS " => Version::Later,
        _ => return None,
    };
    // There are cards of another program with 6 in the first kind, and with values that are said otherwise.
    let is_known = word(main, 8) == Some(4)
        && matches!((version, word(main, 10)?), (Version::First, 7) | (Version::Later, 8));
    Some((version, is_known))
}

/// Whether these bytes are a file of one of these programs, also a spreadsheet.
pub fn is_works(data: &[u8]) -> bool {
    kind(data).is_some()
}

impl<'a> File<'a> {
    /// Takes the bytes of a file for a text document. Spreadsheets give [`Error::NoText`].
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        match kind(data) {
            Some((version, Kind::Text)) => Ok(File { data: Cow::Borrowed(data), version }),
            Some(_) => Err(Error::NoText),
            None => Err(Error::NotThisFormat),
        }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// How it was written.
    pub fn version(&self) -> Version {
        self.version
    }

    /// What is in it.
    pub fn parts(&self, limits: &Limits) -> Result<Parts, Error> {
        self.parts_within(&mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts, Error> {
        let ole = Ole::open(&self.data, budget)?;
        let main = ole.stream(MAIN, budget)?.ok_or(Error::NotThisFormat)?;
        if !version(&main.data).is_some_and(|(_, is_known)| is_known) {
            return Err(Error::UnsupportedVersion);
        }
        let mut reader = Reader { chunks: Vec::new(), damaged: usize::from(!main.is_whole), budget };
        reader.list(&main.data)?;
        reader.parts(&main.data, &ole)
    }
}

/// A part of the stream.
struct Chunk<'d> {
    name: [u8; 4],
    number: u16,
    /// Where it starts in the stream.
    start: u32,
    data: &'d [u8],
}

struct Reader<'d, 'b> {
    chunks: Vec<Chunk<'d>>,
    damaged: usize,
    budget: &'b mut Budget,
}

/// Places in a text, and what is said of them.
struct Places {
    /// There can be one more than there are blocks: where the last one ends.
    at: Vec<u32>,
    blocks: Vec<Block>,
}

/// A stretch of the stream, and how the text in it looks.
struct Run {
    start: u32,
    end: u32,
    said: Arc<Block>,
}

impl<'d> Reader<'d, '_> {
    /// Reads the list of parts: blocks of entries, each of which says where the next one is.
    fn list(&mut self, data: &'d [u8]) -> Result<(), Error> {
        const ENTRY: usize = 24;
        let mut next = 0x18;
        // No two of them are at the same place, and each has its own bytes.
        let mut most = data.len() / 8;
        while next < data.len() && most > 0 {
            most -= 1;
            let Some((count, after)) = word(data, next + 2).zip(long(data, next + 4)) else { break };
            self.budget.work(usize::from(count) + 1)?;
            let mut rest = &data[next + 8..];
            for _ in 0..count {
                // Some have a name behind them.
                let len = usize::from(word(rest, 0).unwrap_or(0));
                let Some((entry, after)) = rest.split_at_checked(len.max(ENTRY)) else {
                    self.damaged += 1;
                    break;
                };
                rest = after;
                let (Some(name), Some(number)) = (entry[2..].first_chunk(), word(entry, 6)) else { break };
                let place = long(entry, 16).zip(long(entry, 20));
                match place.and_then(|(at, len)| Some((at, part(data, at, len)?))) {
                    Some((start, data)) if len >= ENTRY => {
                        self.budget.memory(size_of::<Chunk<'_>>())?;
                        self.chunks.push(Chunk { name: *name, number, start, data });
                    }
                    _ => self.damaged += 1,
                }
            }
            most = most.saturating_sub(usize::from(count));
            next = after as usize;
        }
        // The last one says that there is no other.
        self.damaged += usize::from(next != u32::MAX as usize);
        Ok(())
    }

    /// The parts with a name.
    fn named(&self, name: &[u8; 4]) -> Vec<(u16, &'d [u8])> {
        self.chunks
            .iter()
            .filter(|chunk| chunk.name == *name)
            .map(|chunk| (chunk.number, chunk.data))
            .collect()
    }

    fn block(&mut self, data: &[u8]) -> Result<(Block, usize), Error> {
        let (block, is_whole, len) = Block::parse(data, self.budget)?;
        self.damaged += usize::from(!is_whole);
        Ok((block, len))
    }

    fn parts(mut self, data: &'d [u8], ole: &Ole<'_>) -> Result<Parts, Error> {
        let mut out = Parts::default();
        if let [(_, data), ..] = self.named(b"DOP ")[..] {
            out.document = self.block(data)?.0;
        }
        if let [(_, data), ..] = self.named(b"FONT")[..] {
            for (name, after) in self.names(data)? {
                out.fonts.push(Font { name, family: after.get(2).copied().unwrap_or(0) });
            }
        }
        if let [(_, data), ..] = self.named(b"FRAM")[..] {
            let mut rest = data.get(2..).unwrap_or_default();
            for _ in 0..word(data, 0).unwrap_or(0) {
                let (frame, len) = self.block(rest)?;
                self.budget.memory(size_of::<Block>())?;
                out.frames.push(frame);
                rest = &rest[len..];
            }
        }
        if let [(_, data), ..] = self.named(b"MCLD")[..] {
            self.tables(data, &mut out.tables)?;
        }
        for (_, data) in self.named(b"BMKT") {
            out.bookmarks += long(data, 0).unwrap_or(0).min(data.len() as u32 / 4) as usize;
        }
        self.styles(&mut out)?;
        self.stories(data, &mut out)?;

        for (number, data) in self.named(b"PICT") {
            if let Some(image) = picture(data, self.budget)? {
                self.budget.memory(size_of::<Shown>())?;
                out.shown.push(Shown { source: Source::Picture(number.into()), image });
            }
        }
        // In the text and on pages by themselves.
        let mut objects = Vec::new();
        for piece in
            out.stories.iter().flat_map(|story| &story.paragraphs).flat_map(|paragraph| &paragraph.pieces)
        {
            if let Content::Object(Some(Object { kind: 2, number, .. })) = piece.content {
                objects.push(number);
            }
        }
        objects.extend(out.frames.iter().filter(|frame| frame.number(1) == Some(8)).filter_map(object_of));
        objects.sort_unstable();
        objects.dedup();
        for number in objects {
            let storage = format!("Object {number}");
            self.budget.memory(size_of::<Shown>())?;
            if let Some(image) = objects::object(ole, &storage, self.budget)? {
                out.shown.push(Shown { source: Source::Object(number), image });
            } else if let Some((text, font)) = objects::words(ole, &storage, self.budget)? {
                out.words.push(Words { number, text, font });
            }
        }
        out.damaged = self.damaged;
        Ok(out)
    }

    /// Reads a list of blocks with a place for each.
    fn places(&mut self, data: &[u8]) -> Result<Places, Error> {
        let count = long(data, 0).unwrap_or(0) as usize;
        // The places, and behind them the blocks, if there are any.
        if data.len() < 16 || count > data.len() / 4 - 4 {
            self.damaged += 1;
            return Ok(Places { at: Vec::new(), blocks: Vec::new() });
        }
        self.budget.memory(4 * (count + 1))?;
        let at = (0..=count).filter_map(|n| long(data, 12 + 4 * n)).collect();
        let mut out = Places { at, blocks: Vec::new() };
        let mut rest = &data[16 + 4 * count..];
        let mut last = Block::default();
        while out.blocks.len() < count && !rest.is_empty() {
            let (block, len) = self.block(rest)?;
            last = block.after(&last, self.budget)?;
            self.budget.memory(size_of::<Block>())?;
            out.blocks.push(last.clone());
            rest = &rest[len..];
        }
        Ok(out)
    }

    /// Reads names, each with some bytes behind it. Where they are is said from behind the first 20 bytes on.
    fn names(&mut self, data: &'d [u8]) -> Result<Vec<(String, &'d [u8])>, Error> {
        let mut out = Vec::new();
        for item in self.items(data)? {
            let len = 2 * usize::from(word(item, 0).unwrap_or(0));
            let Some(name) = item.get(2..2 + len) else {
                self.damaged += 1;
                continue;
            };
            self.budget.memory(2 * name.len() + size_of::<(String, &[u8])>())?;
            out.push((utf16(name), &item[2 + len..]));
        }
        Ok(out)
    }

    /// The items of a part that says where each of them starts.
    fn items(&mut self, data: &'d [u8]) -> Result<Vec<&'d [u8]>, Error> {
        const HEAD: usize = 20;
        let after = data.get(HEAD..).unwrap_or_default();
        let count = long(data, 4).unwrap_or(0) as usize;
        let count = count.min(after.len() / 4);
        self.budget.memory(count * size_of::<&[u8]>())?;
        let item = |n: usize| after.get(long(after, 4 * n)? as usize..);
        let items: Vec<_> = (0..count).map_while(item).collect();
        self.damaged += usize::from(items.len() < count);
        Ok(items)
    }

    fn styles(&mut self, out: &mut Parts) -> Result<(), Error> {
        let parts = self.named(b"STSH");
        let find =
            |number: u16| parts.iter().find(|part| part.0 == number).map(|part| part.1).unwrap_or_default();
        let names = self.names(find(0))?;
        // For each two: how its letters look, and how its paragraphs stand. A word before them says how many there are.
        let mut looks = Vec::new();
        for item in self.items(find(1))?.iter().take(2 * names.len()) {
            looks.push(self.block(item.get(2..).unwrap_or_default())?.0);
        }
        let mut looks = looks.into_iter();
        for (name, after) in names {
            self.budget.memory(size_of::<Style>())?;
            let number = long(after, 0).unwrap_or(0) as i32;
            let (letters, stand) = (looks.next().unwrap_or_default(), looks.next().unwrap_or_default());
            out.styles.push(Style { name, number, letters, stand });
        }
        Ok(())
    }

    fn tables(&mut self, data: &[u8], out: &mut Vec<Table>) -> Result<(), Error> {
        let count = (long(data, 4).unwrap_or(0) as usize).min(data.len() / 4);
        let mut rest = data.get(8 + 4 * count..).unwrap_or_default();
        for n in 0..count {
            // The first block says nothing of use.
            let (_, len) = self.block(rest)?;
            let Some(cells) = long(rest, len) else {
                self.damaged += 1;
                break;
            };
            rest = &rest[len + 4..];
            let mut table = Table { number: long(data, 8 + 4 * n).unwrap_or(0), cells: Vec::new() };
            self.budget.memory(size_of::<Table>())?;
            for _ in 0..cells {
                if rest.is_empty() {
                    break;
                }
                let (cell, len) = self.block(rest)?;
                self.budget.memory(size_of::<Block>())?;
                table.cells.push(cell);
                rest = &rest[len..];
            }
            out.push(table);
        }
        Ok(())
    }

    /// How stretches of the stream look, from the pages of a kind.
    fn runs(&mut self, name: &[u8; 4]) -> Result<Vec<Run>, Error> {
        let mut out: Vec<Run> = Vec::new();
        for (_, page) in self.named(name) {
            let count = usize::from(word(page, 0).unwrap_or(0));
            if page.len() != PAGE || 8 + 6 * count > PAGE {
                self.damaged += 1;
                continue;
            }
            // Many have the same.
            let mut known: BTreeMap<u16, Arc<Block>> = BTreeMap::new();
            for n in 0..count {
                let place = |n: usize| long(page, 4 + 4 * n).unwrap_or(0);
                let from = word(page, 8 + 4 * count + 2 * n).unwrap_or(0);
                let said = match known.get(&from) {
                    Some(said) => said.clone(),
                    None if from == 0 => Arc::default(),
                    None => Arc::new(self.block(page.get(from.into()..).unwrap_or_default())?.0),
                };
                known.insert(from, said.clone());
                self.budget.memory(size_of::<Run>())?;
                out.push(Run { start: place(n), end: place(n + 1), said });
            }
        }
        out.sort_by_key(|run| run.start);
        // Each goes on at most to the next, so that there is one for each place.
        for n in 0..out.len() {
            let next = out.get(n + 1).map_or(u32::MAX, |next| next.start);
            out[n].end = out[n].end.min(next).max(out[n].start);
        }
        Ok(out)
    }

    /// The texts, which come after each other in one part.
    fn stories(&mut self, data: &[u8], out: &mut Parts) -> Result<(), Error> {
        let Some(all) = self.chunks.iter().find(|chunk| chunk.name == *b"TEXT") else {
            return Err(Error::NoText);
        };
        let (mut at, end) = (all.start, all.start + all.data.len() as u32);
        let mut lens = vec![(1, u32::MAX)];
        if let [(_, data), ..] = self.named(b"STRS")[..] {
            let list = self.places(data)?;
            lens =
                list.blocks.iter().zip(&list.at).map(|(is, &len)| (is.number(0).unwrap_or(0), len)).collect();
        }
        let of_stories = |name| -> BTreeMap<usize, &'d [u8]> {
            self.named(name).into_iter().map(|(number, data)| (number.into(), data)).collect()
        };
        let (objects, cells) = (of_stories(b"EOBJ"), of_stories(b"TCD "));
        let (looks, stands) = (self.runs(b"FDPC")?, self.runs(b"FDPP")?);
        let mut text = Text { data, looks, stands, look: 0, stand: 0, start: at, objects: BTreeMap::new() };
        for (number, (kind, len)) in lens.into_iter().enumerate() {
            let next = at.saturating_add(len.saturating_mul(2)).min(end);
            (text.start, text.objects) = (at, BTreeMap::new());
            if let Some(data) = objects.get(&number) {
                let list = self.places(data)?;
                self.budget.memory(list.blocks.len() * size_of::<(u32, Object)>())?;
                text.objects = list.at.into_iter().zip(list.blocks.iter().map(object)).collect();
            }
            let (paragraphs, ends) = text.paragraphs(at, next, self.budget)?;
            let mut story = Story { kind, paragraphs, cells: Vec::new() };
            if let Some(data) = cells.get(&number) {
                let list = self.places(data)?;
                self.budget.work(16 * list.at.len())?;
                self.budget.memory(8 * list.at.len())?;
                let cells = list.at.iter().map(|cell| ends.partition_point(|end| end <= cell));
                story.cells = cells.collect();
            }
            self.budget.memory(size_of::<Story>())?;
            out.stories.push(story);
            at = next;
        }
        // More than one text was not seen, nor any that is not of a story.
        self.damaged += self.named(b"TEXT").len() - 1 + usize::from(at < end);
        Ok(())
    }
}

fn object(said: &Block) -> Object {
    let side = |number: u8| Length::new(said.number(number).unwrap_or(0) as i32 as i64, EMU);
    Object {
        kind: said.number(0).unwrap_or(0),
        size: [side(1), side(2)],
        number: said.number(3).unwrap_or(0),
    }
}

/// The number of the object that a frame has.
pub(super) fn object_of(frame: &Block) -> Option<u32> {
    // It is not a block of values, but some numbers.
    match frame.get(17)? {
        Value::Bytes(bytes) => long(bytes, 0),
        _ => None,
    }
}

/// A picture: a word for its kind; its size, said in two ways; and a metafile.
fn picture(data: &[u8], budget: &mut Budget) -> Result<Option<Image>, Error> {
    let side = |at: usize| long(data, at).filter(|&side| side > 0).map(|side| Length::new(side.into(), EMU));
    let (head, size) = match data.first_chunk() {
        Some(b"MEF4") => (20, [side(12), side(16)]),
        Some(b"META") => (12, [None; 2]),
        _ => return Ok(None),
    };
    let data = data.get(head..).unwrap_or_default();
    objects::plain_metafile(data, size, budget)
}

/// The text with what is said of it.
struct Text<'d> {
    data: &'d [u8],
    looks: Vec<Run>,
    stands: Vec<Run>,
    /// The runs that were the last.
    look: usize,
    stand: usize,
    /// Where the story starts.
    start: u32,
    /// What stands in it, by the number of the character.
    objects: BTreeMap<u32, Object>,
}

/// What is said of a place, and up to where. `last` is where the last one was found.
fn said_at(runs: &[Run], last: &mut usize, at: u32) -> (Arc<Block>, u32) {
    if !runs.get(*last).is_some_and(|run| run.start <= at && at < run.end) {
        *last = runs.partition_point(|run| run.end <= at);
    }
    match runs.get(*last) {
        Some(run) if run.start <= at => (run.said.clone(), run.end),
        Some(run) => (Arc::default(), run.start),
        None => (Arc::default(), u32::MAX),
    }
}

impl Text<'_> {
    /// The paragraphs in a stretch of the stream, and behind which character of the story each of them ends.
    fn paragraphs(
        &mut self,
        from: u32,
        to: u32,
        budget: &mut Budget,
    ) -> Result<(Vec<Paragraph>, Vec<u32>), Error> {
        let (mut out, mut ends) = (Vec::new(), Vec::new());
        let mut at = from;
        // An odd byte at the end is no character.
        while to - at > 1 {
            let (stand, limit) = said_at(&self.stands, &mut self.stand, at);
            let limit = limit.min(to).max(at + 2);
            let text = &self.data[at as usize..limit as usize];
            budget.work(text.len() + 8)?;
            budget.memory(size_of::<Paragraph>() + 4)?;
            let len = text.as_chunks().0.iter().position(|unit| *unit == [13, 0]);
            let last = at + 2 * len.unwrap_or(text.len() / 2) as u32;
            let mut paragraph = Paragraph { stand, ..Paragraph::default() };
            self.pieces(at, last, &mut paragraph.pieces, budget)?;
            at = last + if len.is_some() { 2 } else { 0 };
            paragraph.end = said_at(&self.looks, &mut self.look, at - 2).0;
            ends.push((at - self.start) / 2);
            out.push(paragraph);
        }
        Ok((out, ends))
    }

    fn pieces(&mut self, from: u32, to: u32, out: &mut Vec<Piece>, budget: &mut Budget) -> Result<(), Error> {
        let mut at = from;
        while at < to {
            let (look, end) = said_at(&self.looks, &mut self.look, at);
            // One of these is one character.
            let special = look.number(0).unwrap_or(0);
            let end = if special == 0 { end.min(to).max(at + 2) } else { at + 2 };
            let content = match special {
                0 => {
                    let text = &self.data[at as usize..end as usize];
                    budget.memory(2 * text.len())?;
                    Content::Text(utf16(text))
                }
                2 => Content::Object(self.objects.get(&((at - self.start) / 2)).copied()),
                _ => Content::Field,
            };
            budget.memory(size_of::<Piece>())?;
            out.push(Piece { look, content });
            at = end;
        }
        Ok(())
    }
}
