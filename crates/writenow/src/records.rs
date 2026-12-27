//! What WriteThen leaves in a file beside what WriteNow has: the characters that Mac OS Roman lacks, each of which is a `?` in the
//! text, and the space between paragraphs. They are in blocks that nothing points at, and WriteNow leaves those alone.
//!
//! A record says of what block it is by the place, the length and a checksum. A block that WriteNow wrote later is another one: its
//! paragraphs are looked up among those that were there when the record was made.
//!
//! Taken over from WriteThen, whose `spec/file-format.md` describes it.

use std::collections::HashMap;
use std::ops::Range;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::charset;

use crate::file::{long, word};
use crate::items::{Space, code};

/// What a record starts with. Its version follows, and a checksum of all that comes after that.
const OTHERS: &[u8; 16] = b"WriteThenUnicode";
const SPACES: &[u8; 16] = b"WriteThenSpacing";
const VERSION: u32 = 1;
const HEAD: usize = 24;
/// Before what is said of a block: its place, its length, its checksum, and how many runs follow.
const BLOCK_HEAD: usize = 16;
/// A run of characters: the place of the first, and how many bytes they are here.
const RUN_HEAD: usize = 6;
/// So many characters are in one at most, that a record can end between two.
const RUN: usize = 1000;
/// A run of paragraphs with the same space: the number of the first, how many, above, below, and flags.
const SPACE_RUN: usize = 14;
const NONE_BETWEEN: u16 = 1;

/// What a character is that the bytes do not tell: where its byte is in a block, or in a name.
pub(crate) type Other = (usize, char);
/// The space around a paragraph or a table, by its number in a text, or around those of a style.
pub(crate) type Spaced = (usize, Space);

/// Bytes for a block, with what they do not tell.
#[derive(Clone, Default)]
pub(crate) struct Coded {
    pub bytes: Vec<u8>,
    pub others: Vec<Other>,
    pub spaces: Vec<Spaced>,
}

impl Coded {
    /// A name of at most 255 characters, after its length.
    pub(crate) fn name(name: &str) -> Coded {
        let mut out = Coded { bytes: vec![0], ..Coded::default() };
        for c in name.chars().take(255) {
            let byte = if c.is_ascii() { c as u8 } else { charset::mac_roman(c).unwrap_or(b'?') };
            if letter(byte) != c {
                out.others.push((out.bytes.len(), c));
            }
            out.bytes.push(byte);
        }
        out.bytes[0] = (out.bytes.len() - 1) as u8;
        out
    }

    pub(crate) fn append(&mut self, more: Coded) {
        let at = self.bytes.len();
        self.bytes.extend(more.bytes);
        self.others.extend(more.others.into_iter().map(|(i, c)| (at + i, c)));
    }
}

impl From<Vec<u8>> for Coded {
    fn from(bytes: Vec<u8>) -> Coded {
        Coded { bytes, ..Coded::default() }
    }
}

/// What a byte of a name is.
fn letter(byte: u8) -> char {
    if byte.is_ascii() { byte as char } else { charset::old_mac_roman(byte) }
}

/// CRC-32, as in ZIP and PNG files.
fn checksum(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let (mut c, mut bit) = (i as u32, 0);
            while bit < 8 {
                c = if c & 1 == 0 { c >> 1 } else { 0xedb8_8320 ^ c >> 1 };
                bit += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    !bytes.iter().fold(!0, |crc, &b| TABLE[usize::from(crc as u8 ^ b)] ^ crc >> 8)
}

/// What is said of the blocks that are written.
#[derive(Default)]
pub(crate) struct Written {
    others: Vec<([u32; 3], Vec<Other>)>,
    spaces: Vec<([u32; 3], Vec<Spaced>)>,
}

impl Written {
    /// Notes what the block at this place does not tell.
    pub(crate) fn note(&mut self, at: u32, coded: Coded) {
        if coded.others.is_empty() && coded.spaces.is_empty() {
            return;
        }
        let block = [at, coded.bytes.len() as u32, checksum(&coded.bytes)];
        if !coded.others.is_empty() {
            self.others.push((block, coded.others));
        }
        if !coded.spaces.is_empty() {
            self.spaces.push((block, coded.spaces));
        }
    }

    /// The records, none of them longer than this.
    pub(crate) fn records(&self, most: usize) -> Vec<Vec<u8>> {
        let mut out = Made { records: Vec::new(), mark: OTHERS, most, count: None };
        for (block, others) in &self.others {
            out.count = None;
            let runs = others.chunk_by(|a, b| a.0 + 1 == b.0).flat_map(|run| run.chunks(RUN));
            for run in runs {
                let text: String = run.iter().map(|&(_, c)| c).collect();
                let head = [&(run[0].0 as u32).to_be_bytes()[..], &(text.len() as u16).to_be_bytes()];
                out.run(block, &[&head.concat(), text.as_bytes()].concat());
            }
        }
        out.mark = SPACES;
        let first = out.records.len();
        for (block, spaces) in &self.spaces {
            out.count = None;
            for run in spaces.chunk_by(|a, b| a.0 + 1 == b.0 && a.1 == b.1) {
                let Space { above, below, none_between } = run[0].1;
                let numbers = [run[0].0 as u32, run.len() as u32].map(u32::to_be_bytes).concat();
                let flags = if none_between { NONE_BETWEEN } else { 0 };
                if out.records.len() == first {
                    // The last one is of the other kind.
                    out.start();
                }
                out.run(block, &[numbers, [above, below, flags].map(u16::to_be_bytes).concat()].concat());
            }
        }
        for record in &mut out.records {
            let crc = checksum(&record[HEAD..]);
            record[HEAD - 4..HEAD].copy_from_slice(&crc.to_be_bytes());
        }
        out.records
    }
}

/// The records of one kind.
struct Made {
    records: Vec<Vec<u8>>,
    mark: &'static [u8; 16],
    most: usize,
    /// Where the number of runs of the block is in the last record, if there is one.
    count: Option<usize>,
}

impl Made {
    fn start(&mut self) {
        self.records.push([&self.mark[..], &VERSION.to_be_bytes(), &[0; 4]].concat());
        self.count = None;
    }

    fn run(&mut self, block: &[u32; 3], run: &[u8]) {
        if self.records.last().is_none_or(|record| record.len() + BLOCK_HEAD + run.len() > self.most) {
            self.start();
        }
        let Some(record) = self.records.last_mut() else { return };
        let count = *self.count.get_or_insert_with(|| {
            record.extend(block.map(u32::to_be_bytes).concat());
            record.extend([0; 4]);
            record.len() - 4
        });
        let runs = long(record, count).unwrap_or(0) + 1;
        record[count..count + 4].copy_from_slice(&runs.to_be_bytes());
        record.extend(run);
    }
}

/// A block of a file: its place, its kind and its content.
pub(crate) type Block<'a> = (usize, u16, &'a [u8]);

/// What is said of a block, if it still has this length and this checksum.
struct Said<T> {
    block: [u32; 2],
    all: Vec<T>,
}

/// What the records of a file say.
#[derive(Default)]
pub(crate) struct Records<'a> {
    others: HashMap<usize, Said<Other>>,
    spaces: HashMap<usize, Said<(Range<usize>, Space)>>,
    /// Where the first record is. The blocks before it were there when it was made, and those after it are of a program that changed
    /// the document later.
    at: Option<usize>,
    before: Vec<Block<'a>>,
    text_kind: u16,
    known: Option<Known>,
}

impl<'a> Records<'a> {
    /// Looks for them in all blocks of a file. Texts are of this kind.
    pub(crate) fn find(
        blocks: impl Iterator<Item = Block<'a>> + Clone,
        text_kind: u16,
        budget: &mut Budget,
    ) -> Result<Records<'a>, Error> {
        let mut out = Records { text_kind, ..Records::default() };
        for (at, _, content) in blocks.clone() {
            budget.work(1)?;
            let mark = content.get(..16);
            if mark != Some(OTHERS) && mark != Some(SPACES) {
                continue;
            }
            // One that is damaged, or of another version, says nothing.
            if long(content, 16) != Some(VERSION) || long(content, 20) != Some(checksum(&content[HEAD..])) {
                continue;
            }
            // A character or a run is some times as large here.
            budget.work(content.len())?;
            budget.memory(content.len().saturating_mul(size_of::<Other>()))?;
            let is_whole = if mark == Some(OTHERS) {
                parse(content, others).map(|all| put(&mut out.others, all, |other| other.0..other.0 + 1))
            } else {
                parse(content, spaces).map(|all| put(&mut out.spaces, all, |run| run.0.clone()))
            };
            if is_whole.is_some() {
                out.at.get_or_insert(at);
            }
        }
        if let Some(record) = out.at {
            budget.memory(blocks.clone().count().saturating_mul(size_of::<Block<'_>>()))?;
            out.before = blocks.take_while(|block| block.0 < record).collect();
        }
        Ok(out)
    }

    fn is_later(&self, at: usize) -> bool {
        self.at.is_some_and(|record| at > record)
    }

    /// The characters and the spaces of a text.
    pub(crate) fn text(
        &mut self,
        at: usize,
        content: &[u8],
        budget: &mut Budget,
    ) -> Result<(Vec<Other>, Vec<Spaced>), Error> {
        if self.at.is_none() {
            return Ok((Vec::new(), Vec::new()));
        }
        budget.work(content.len())?;
        if !self.is_later(at) {
            budget.memory(content.len().saturating_mul(size_of::<Spaced>()))?;
            let spaces = numbered(said(&self.spaces, at, content), content.len());
            return Ok((said(&self.others, at, content).to_vec(), spaces));
        }
        if self.known.is_none() {
            self.known = Some(self.known(budget)?);
        }
        let Some(known) = &self.known else { return Ok((Vec::new(), Vec::new())) };
        budget.memory(content.len().saturating_mul(1 + size_of::<usize>()))?;
        let mut pieces = pieces(content);
        let mut others = Vec::new();
        for piece in &pieces {
            if let Some(Some(chars)) = known.others.get(&piece.bytes) {
                others.extend(chars.iter().map(|&(i, c)| (piece.places[i], c)));
            }
        }
        // What comes after the last return is no paragraph.
        pieces.pop();
        let new: Vec<_> = pieces.iter().map(|piece| &piece.bytes[..]).collect();
        let spaces = known.spaces(&new, budget)?;
        let some = spaces.into_iter().enumerate().filter(|(_, space)| *space != Space::default());
        Ok((others, some.collect()))
    }

    /// The names in a block of fonts or styles, of which `places` tells where they are. One that WriteNow wrote later has the
    /// characters of the one with the same number, if the bytes are the same.
    pub(crate) fn names(
        &self,
        (at, kind, content): Block<'_>,
        places: impl Fn(&[u8]) -> Vec<Option<Range<usize>>>,
    ) -> Vec<Option<String>> {
        let is_later = self.is_later(at);
        let earlier = self.before.iter().rfind(|block| is_later && block.1 == kind);
        let earlier = earlier.map(|&(at, _, content)| (at, content, places(content)));
        // What is said of this block, or of the one before it.
        let all = earlier.as_ref().map_or_else(
            || said(&self.others, at, content),
            |(at, before, _)| said(&self.others, *at, before),
        );
        let own = |place: &Range<usize>| -> Vec<Other> {
            let from = all.partition_point(|other| other.0 < place.start);
            all[from..]
                .iter()
                .take_while(|other| other.0 < place.end)
                .map(|o| (o.0 - place.start, o.1))
                .collect()
        };
        let name = |(number, place): (usize, &Option<Range<usize>>)| {
            let place = place.as_ref()?;
            let bytes = content.get(place.clone())?;
            let others = match &earlier {
                Some((_, before, places)) => {
                    let place = places.get(number).and_then(Option::as_ref);
                    let place = place.filter(|&place| before.get(place.clone()) == Some(bytes));
                    place.map(&own).unwrap_or_default()
                }
                None => own(place),
            };
            let mut others = others.into_iter().peekable();
            let letters = bytes.iter().enumerate().map(|(i, &byte)| {
                let other = others.next_if(|other| other.0 == i).filter(|&(_, c)| can_be(byte, c));
                other.map_or(letter(byte), |other| other.1)
            });
            Some(letters.collect())
        };
        places(content).iter().enumerate().map(name).collect()
    }

    /// The space of the styles in a sheet, by their numbers. One that WriteNow wrote later has those of the styles that have the
    /// number and the name that they had.
    pub(crate) fn styles(
        &self,
        (at, kind, content): Block<'_>,
        places: impl Fn(&[u8]) -> Vec<Option<Range<usize>>>,
    ) -> Vec<Spaced> {
        const MOST: usize = 256;
        if !self.is_later(at) {
            return numbered(said(&self.spaces, at, content), MOST);
        }
        let Some(&(at, _, before)) = self.before.iter().rfind(|block| block.1 == kind) else {
            return Vec::new();
        };
        let name = |content: &[u8], place: Option<&Option<Range<usize>>>| {
            Some(place?.as_ref().and_then(|place| content.get(place.clone())).map(<[u8]>::to_vec))
        };
        let (old, new) = (places(before), places(content));
        let mut all = numbered(said(&self.spaces, at, before), MOST);
        all.retain(|&(number, _)| {
            let is = name(content, new.get(number));
            is.is_some() && is == name(before, old.get(number))
        });
        all
    }

    /// The paragraphs of the texts that were there with the record.
    fn known(&self, budget: &mut Budget) -> Result<Known, Error> {
        let mut known = Known::default();
        for &(at, _, content) in self.before.iter().filter(|block| block.1 == self.text_kind) {
            // Each letter is there twice, and has its place.
            budget.work(content.len())?;
            budget.memory(content.len().saturating_mul(4 + size_of::<usize>()))?;
            let mut chars = said(&self.others, at, content).iter().peekable();
            let first = known.pieces.len();
            let mut pieces = pieces(content);
            for piece in &pieces {
                let mut own = Vec::new();
                for (i, &place) in piece.places.iter().enumerate() {
                    while chars.next_if(|other| other.0 < place).is_some() {}
                    // A sign of a font is there without being asked for.
                    if let Some(&(_, c)) = chars.next_if(|other| other.0 == place)
                        && matches!(piece.bytes[i], b'?' | EURO)
                    {
                        own.push((i, c));
                    }
                }
                let asks = piece.bytes.iter().any(|&b| matches!(b, b'?' | EURO));
                // A short one can be another.
                if asks && piece.bytes.len() >= own.len() + 8 {
                    let own = Some(own);
                    let there = known.others.entry(piece.bytes.clone()).or_insert_with(|| own.clone());
                    if *there != own {
                        *there = None;
                    }
                }
            }
            pieces.pop();
            known.pieces.extend(pieces.into_iter().map(|piece| (piece.bytes, Space::default())));
            known.blocks.push(first..known.pieces.len());
            for (n, space) in numbered(said(&self.spaces, at, content), known.pieces.len() - first) {
                known.pieces[first + n].1 = space;
            }
        }
        for (n, (bytes, space)) in known.pieces.iter().enumerate() {
            let entry = known.there.entry(bytes.clone());
            entry
                .and_modify(|there| *there = (None, there.1.filter(|one| one == space)))
                .or_insert((Some(n), Some(*space)));
        }
        Ok(known)
    }
}

/// The byte of the euro, and of the sign that was there before it.
pub(crate) const EURO: u8 = 0xdb;

/// Whether a byte can stand for this character: a letter can not.
pub(crate) fn can_be(byte: u8, c: char) -> bool {
    !c.is_ascii() && !c.is_control() && (byte == b'?' || byte == EURO && c == '€')
}

/// What the text of a file has there now, if it is as it was.
fn said<'s, T>(all: &'s HashMap<usize, Said<T>>, at: usize, content: &[u8]) -> &'s [T] {
    let own = all.get(&at).filter(|said| said.block == [content.len() as u32, checksum(content)]);
    own.map_or(&[], |said| &said.all)
}

fn numbered(runs: &[(Range<usize>, Space)], count: usize) -> Vec<Spaced> {
    let all = runs.iter().flat_map(|(numbers, space)| {
        (numbers.start..numbers.end.min(count)).map(move |number| (number, *space))
    });
    all.filter(|(_, space)| *space != Space::default()).collect()
}

/// What a record says of a block: its place, its length and its checksum, and the runs.
type Parsed<T> = Vec<(usize, [u32; 2], Vec<T>)>;

/// The blocks that a record is of; none if it is damaged.
fn parse<T>(content: &[u8], run: impl Fn(&[u8], &mut usize, &mut Vec<T>) -> Option<()>) -> Option<Parsed<T>> {
    let mut out = Vec::new();
    let mut at = HEAD;
    while at < content.len() {
        let [place, len, crc, runs] = [0, 4, 8, 12].map(|i| long(content, at + i));
        at += BLOCK_HEAD;
        let mut all = Vec::new();
        for _ in 0..runs? {
            run(content, &mut at, &mut all)?;
        }
        out.push((place? as usize, [len?, crc?], all));
    }
    Some(out)
}

/// A run of characters.
fn others(content: &[u8], at: &mut usize, all: &mut Vec<Other>) -> Option<()> {
    let from = long(content, *at)? as usize;
    let len = usize::from(word(content, *at + 4)?);
    *at += RUN_HEAD;
    let text = std::str::from_utf8(content.get(*at..*at + len)?).ok()?;
    *at += len;
    if all.last().is_some_and(|last| last.0 >= from) {
        return None;
    }
    all.extend(text.chars().enumerate().map(|(i, c)| (from + i, c)));
    Some(())
}

/// A run of paragraphs or styles.
fn spaces(content: &[u8], at: &mut usize, all: &mut Vec<(Range<usize>, Space)>) -> Option<()> {
    let run = content.get(*at..*at + SPACE_RUN)?;
    *at += SPACE_RUN;
    let [from, count] = [long(run, 0)? as usize, long(run, 4)? as usize];
    if all.last().is_some_and(|last| last.0.end > from) {
        return None;
    }
    let [above, below, flags] = [word(run, 8)?, word(run, 10)?, word(run, 12)?];
    let [above, below] = [above, below].map(|n| n.min(Space::MOST));
    let space = Space { above, below, none_between: flags & NONE_BETWEEN != 0 };
    all.push((from..from.saturating_add(count), space));
    Some(())
}

/// Adds what a record says to what others said before it. More of one block comes in order.
fn put<T>(to: &mut HashMap<usize, Said<T>>, parsed: Parsed<T>, place: impl Fn(&T) -> Range<usize>) {
    for (at, block, all) in parsed {
        let said = to.entry(at).or_insert(Said { block, all: Vec::new() });
        let end = said.all.last().map_or(0, |last| place(last).end);
        if said.block == block && all.first().is_some_and(|first| place(first).start >= end) {
            said.all.extend(all);
        }
    }
}

/// A paragraph of a text, or the start of a table.
#[derive(Default)]
struct Piece {
    /// Its bytes without looks and rulers, and where each of them is.
    bytes: Vec<u8>,
    places: Vec<usize>,
}

/// A table's or a cell's record has more bytes than this, and the one that ends a table has one.
const CELL: usize = 28;

/// The paragraphs of a text, and what comes after its last return. Of a picture there is only that it is there.
fn pieces(text: &[u8]) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut now = Piece::default();
    let (mut at, mut in_table) = (0, false);
    while let Some(&byte) = text.get(at) {
        let start = at;
        at += 1;
        let kept = match byte {
            b'\r' => {
                out.push(std::mem::take(&mut now));
                continue;
            }
            code::ESCAPE => {
                at += 1;
                start..at.min(text.len())
            }
            code::RECORD.. => {
                at += text[at..].iter().position(|&b| b == code::END).map_or(text.len() - at, |n| n + 1);
                if byte == code::TABLE {
                    let starts = at - start > CELL;
                    if starts && !in_table {
                        out.push(Piece { bytes: vec![byte], places: vec![start] });
                    }
                    in_table = starts;
                }
                match byte {
                    code::LOOK | code::RULER | code::TABLE => continue,
                    code::PICTURE => start..start + 1,
                    _ => start..at,
                }
            }
            _ => start..at,
        };
        now.bytes.extend(&text[kept.clone()]);
        now.places.extend(kept);
    }
    out.push(now);
    out
}

/// The paragraphs of the texts that were there with a record.
#[derive(Default)]
struct Known {
    /// By their bytes, the characters that those ask for; none if there are two that differ.
    others: HashMap<Vec<u8>, Option<Vec<Other>>>,
    /// All of them, one text after the other.
    pieces: Vec<(Vec<u8>, Space)>,
    blocks: Vec<Range<usize>>,
    /// By their bytes: the only one, if there is one only, and the space of all that have them, if it is one.
    there: HashMap<Vec<u8>, (Option<usize>, Option<Space>)>,
}

impl Known {
    /// The spaces of a text that has these paragraphs now.
    ///
    /// One that is there once, now and then, is the same. From there on those beside it are known, as long as they are the same too.
    /// Those between two of them were changed there: they have the spaces of as many that were there, or the one that all of
    /// those had. Another has that of those that are like it, and a new one that of the one above it.
    fn spaces(&self, new: &[&[u8]], budget: &mut Budget) -> Result<Vec<Space>, Error> {
        let mut times: HashMap<&[u8], usize> = HashMap::new();
        new.iter().for_each(|bytes| *times.entry(bytes).or_default() += 1);
        let once =
            |bytes: &&[u8]| self.there.get(*bytes).filter(|_| times[*bytes] == 1).and_then(|there| there.0);
        let mut was: Vec<Option<usize>> = new.iter().map(once).collect();
        let same = |n: usize, old: Option<usize>| {
            old.filter(|&old| self.pieces.get(old).is_some_and(|(bytes, _)| bytes == new[n]))
        };
        for n in 1..new.len() {
            was[n] = was[n].or_else(|| same(n, was[n - 1].map(|old| old + 1)));
        }
        for n in (1..new.len()).rev() {
            was[n - 1] = was[n - 1].or_else(|| same(n - 1, was[n].and_then(|old| old.checked_sub(1))));
        }
        let mut out: Vec<Space> = Vec::with_capacity(new.len());
        while out.len() < new.len() {
            let from = out.len();
            if let Some(old) = was[from] {
                out.push(self.pieces[old].1);
                continue;
            }
            let to = (from..new.len()).find(|&n| was[n].is_some()).unwrap_or(new.len());
            let old = self.between(from.checked_sub(1).and_then(|n| was[n]), was.get(to).copied().flatten());
            budget.work(old.len())?;
            let one = old.first().filter(|first| old.iter().all(|piece| piece.1 == first.1)).map(|p| p.1);
            let is_as_many = old.len() == to - from;
            for (n, &bytes) in new.iter().enumerate().take(to).skip(from) {
                let like = || self.there.get(bytes).and_then(|there| there.1);
                let changed = old.get(n - from).filter(|_| is_as_many).map(|piece| piece.1);
                let above = || out.last().copied();
                out.push(changed.or_else(like).or(one).or_else(above).unwrap_or_default());
            }
        }
        Ok(out)
    }

    /// Those that were between two, or from the start of a text or to its end; none if they were in another order.
    fn between(&self, before: Option<usize>, after: Option<usize>) -> &[(Vec<u8>, Space)] {
        let block = |of: usize| self.blocks.get(self.blocks.partition_point(|block| block.end <= of));
        let ends = match (before, after) {
            (Some(before), Some(after)) => Some((before + 1, after)),
            (None, Some(after)) => block(after).map(|block| (block.start, after)),
            (Some(before), None) => block(before).map(|block| (before + 1, block.end)),
            (None, None) => None,
        };
        ends.and_then(|(from, to)| self.pieces.get(from..to)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    const TEXT: u16 = 2;
    const SHEET: u16 = 5;
    const RECORD: u16 = 0x5754;

    fn budget() -> Budget {
        Budget::new(&Limits::default())
    }

    /// A text in which every character that is not there is a question mark.
    fn coded(text: &str, spaces: &[Spaced]) -> Coded {
        let mut out = Coded { spaces: spaces.to_vec(), ..Coded::default() };
        for c in text.chars() {
            if !c.is_ascii() {
                out.others.push((out.bytes.len(), c));
            }
            out.bytes.push(if c.is_ascii() { c as u8 } else { b'?' });
        }
        out
    }

    /// The text of a block after these, one after the other, with their records behind the first ones.
    fn read_after(first: Vec<Coded>, most: usize, last: &[u8]) -> (String, Vec<Spaced>) {
        let mut written = Written::default();
        let mut blocks: Vec<(usize, u16, Vec<u8>)> = Vec::new();
        for (i, coded) in first.into_iter().enumerate() {
            blocks.push((100 * i, TEXT, coded.bytes.clone()));
            written.note(100 * i as u32, coded);
        }
        for record in written.records(most) {
            assert!(record.len() <= most);
            blocks.push((100 * blocks.len(), RECORD, record));
        }
        let at = 100 * blocks.iter().position(|block| block.2 == last).unwrap_or(blocks.len());
        let all = blocks.iter().map(|(at, kind, content)| (*at, *kind, &content[..]));
        let mut budget = budget();
        let mut records = Records::find(all, TEXT, &mut budget).unwrap();
        let (others, spaces) = records.text(at, last, &mut budget).unwrap();
        let mut text: Vec<char> = last.iter().map(|&b| b as char).collect();
        others.into_iter().for_each(|(i, c)| text[i] = c);
        // Without the look that a text can have.
        let text: String = text.into_iter().collect();
        (text.replace("\u{ff}\0\0\u{c}\0\u{f7}", ""), spaces)
    }

    fn space(above: u16) -> Space {
        Space { above, ..Space::default() }
    }

    #[test]
    fn a_checksum() {
        assert_eq!(checksum(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn a_text_that_is_as_it_was() {
        let long = "łąka → €\r".repeat(400);
        let spaces: Vec<_> = (0..400).map(|n| (n, space(20 + n as u16 % 3))).collect();
        // In one record, and in many.
        for most in [usize::MAX, 200] {
            let first = || vec![coded("Żółw?\r", &[(0, space(60))]), coded(&long, &spaces)];
            let [a, b] = &first()[..] else { panic!("two") };
            assert_eq!(read_after(first(), most, &a.bytes), ("Żółw?\r".to_owned(), vec![(0, space(60))]));
            assert_eq!(read_after(first(), most, &b.bytes), (long.clone(), spaces.clone()));
        }
    }

    #[test]
    fn a_text_that_writenow_changed() {
        let was = "One\rLong enough: ł\rł\rA new one: → and more\rThe end here\r";
        let spaces: Vec<_> = (0..5).map(|n| (n, space(10 * n as u16))).collect();
        let first = vec![coded(was, &spaces)];
        // Another look, a paragraph changed, one more, and the same end.
        let now = b"One\r\xff\0\0\x0c\0\xf7Long enough: ?\r?\rA new one: ? and less\rMore\rThe end here\r";
        let (text, spaces) = read_after(first, usize::MAX, now);
        // The short one can be another, and in the changed one it is not known what it was.
        assert_eq!(text, "One\rLong enough: ł\r?\rA new one: ? and less\rMore\rThe end here\r");
        assert_eq!(spaces, [(1, space(10)), (2, space(20)), (3, space(30)), (4, space(30)), (5, space(40))]);
    }

    #[test]
    fn two_that_differ_in_those_alone() {
        let first = vec![coded("The letter is ł\rThe letter is ż\r", &[])];
        let now = b"The letter is ?\r";
        assert_eq!(read_after(first, usize::MAX, now).0, "The letter is ?\r");
        // Two that are the same are no matter.
        let first = vec![coded("The letter is ł\rThe letter is ł\r", &[])];
        assert_eq!(read_after(first, usize::MAX, now).0, "The letter is ł\r");
    }

    #[test]
    fn names_of_a_later_block() {
        let place = |content: &[u8]| {
            let (mut at, mut out) = (0, Vec::new());
            while let Some(&len) = content.get(at) {
                out.push(Some(at + 1..at + 1 + usize::from(len)));
                at += 1 + usize::from(len);
            }
            out
        };
        let mut sheet = Coded::name("Tytuł");
        sheet.append(Coded::name("Żółw"));
        sheet.spaces = vec![(0, space(5)), (1, space(7))];
        let bytes = sheet.bytes.clone();
        let mut written = Written::default();
        written.note(0, sheet);
        let records = written.records(usize::MAX);
        let mut now = Coded::name("Tytu?").bytes;
        now.extend(Coded::name("Other").bytes);
        let own = (0, SHEET, &bytes[..]);
        let blocks = [own, (100, RECORD, &records[0]), (200, RECORD, &records[1]), (300, SHEET, &now)];
        let known = Records::find(blocks.into_iter(), TEXT, &mut budget()).unwrap();
        let names = |block| known.names(block, place).into_iter().flatten().collect::<Vec<_>>();
        assert_eq!(names(own), ["Tytuł", "Żółw"]);
        assert_eq!(names(blocks[3]), ["Tytuł", "Other"]);
        assert_eq!(known.styles(own, place), [(0, space(5)), (1, space(7))]);
        assert_eq!(known.styles(blocks[3], place), [(0, space(5))]);
    }

    #[test]
    fn damaged_records_say_nothing() {
        let coded = coded("Żółw and more\r", &[(0, space(20))]);
        let bytes = coded.bytes.clone();
        let mut written = Written::default();
        written.note(0, coded);
        for record in written.records(usize::MAX) {
            for i in 0..record.len() {
                let mut bad = record.clone();
                bad[i] ^= 0x41;
                // The same with a checksum that is right again.
                let mut fits = bad.clone();
                let crc = checksum(&fits[HEAD..]);
                fits[HEAD - 4..HEAD].copy_from_slice(&crc.to_be_bytes());
                for (record, is_checked) in [(bad, true), (fits, false)] {
                    let blocks = [(0, TEXT, &bytes[..]), (100, RECORD, &record[..])];
                    let mut budget = budget();
                    let mut records = Records::find(blocks.into_iter(), TEXT, &mut budget).unwrap();
                    let (others, spaces) = records.text(0, &bytes, &mut budget).unwrap();
                    assert!(!is_checked || others.is_empty() && spaces.is_empty(), "byte {i}");
                }
            }
        }
    }
}
