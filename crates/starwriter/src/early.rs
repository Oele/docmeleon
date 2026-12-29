//! Files of StarWriter 2, from before StarOffice.
//!
//! They have the same things as those of StarOffice, in records of another kind: with numbers instead of letters, lengths of three
//! bytes, and formats that are stored where they are used first. They are rewritten here as a file of StarWriter 5, as if that had
//! saved them, and then read as one. What each number means was found by comparing files of both kinds with the same text in them.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error};

use crate::attributes::id;
use crate::bytes::{Bytes, Record, Records, word_at};
use crate::file::Parts;

/// What these files begin with.
pub(crate) const MARK: &[u8] = b"SWG2";
/// Where the records begin.
const START: usize = 0x375;
/// How long a page is that says it is as wide as it can be.
const FULL: u32 = 0x7fff_ffff;
/// How far tab stops are apart if nothing says it.
const USUAL_TAB: i32 = 1136;
/// An attribute that nothing knows.
const UNKNOWN: u16 = 0x50ff;
/// Stands for no name.
const NONE: u16 = 0xffff;

/// The records of these files.
mod kind {
    pub(super) const TEXT: u8 = 0x04;
    pub(super) const DEFAULTS: u8 = 0x05;
    pub(super) const HEAD: u8 = 0x06;
    pub(super) const PAGE_LEFT: u8 = 0x07;
    pub(super) const PAGE_RIGHT: u8 = 0x08;
    pub(super) const FREE: u8 = 0x02;
    /// Formats of paragraphs, of characters, and of frames and what is around paragraphs.
    pub(super) const OF_PARAGRAPH: u8 = 0x09;
    pub(super) const OF_LETTERS: u8 = 0x0a;
    pub(super) const OF_FRAME: u8 = 0x0b;
    pub(super) const FRAME: u8 = 0x0c;
    pub(super) const BAND: u8 = 0x0e;
    pub(super) const PARAGRAPH: u8 = 0x0f;
    pub(super) const PICTURE: u8 = 0x10;
    pub(super) const OBJECT: u8 = 0x11;
    pub(super) const PAGE: u8 = 0x12;
    pub(super) const STYLES: u8 = 0x13;
    pub(super) const STYLE: u8 = 0x16;
    pub(super) const PAGES: u8 = 0x19;
    pub(super) const WORDS: u8 = 0x1a;
    pub(super) const STRETCHES: u8 = 0x1b;
    pub(super) const SET: u8 = 0x1c;
    pub(super) const PICTURE_DATA: u8 = 0x1d;
    pub(super) const MARK: u8 = 0x1f;
    pub(super) const TABLE: u8 = 0x24;
    pub(super) const LINE: u8 = 0x25;
    pub(super) const CELL: u8 = 0x26;
    pub(super) const HEADINGS: u8 = 0x28;
    pub(super) const NUMBERINGS: u8 = 0x29;
    pub(super) const LEVEL: u8 = 0x2a;
    pub(super) const NUMBERING: u8 = 0x2b;
    pub(super) const INDEX: u8 = 0x2d;
    pub(super) const PIECE: u8 = 0x32;
    pub(super) const HEADER: u8 = 0x34;
}

/// What the attributes are of that are rewritten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    Paragraph,
    Frame,
    Cell,
}

/// A record of StarWriter 5.
fn record(kind: u8, parts: &[&[u8]]) -> Vec<u8> {
    let len = parts.iter().map(|part| part.len()).sum::<usize>() + 4;
    let mut out = Vec::with_capacity(len);
    out.extend(((len as u32) << 8 | u32::from(kind)).to_le_bytes());
    for part in parts {
        out.extend_from_slice(part);
    }
    out
}

/// A record that begins with a part of a fixed length.
fn split(kind: u8, flags: u8, fixed: &[u8], rest: &[u8]) -> Vec<u8> {
    record(kind, &[&[flags | fixed.len() as u8], fixed, rest])
}

/// Letters with their length before them.
fn words(bytes: &[u8]) -> Vec<u8> {
    let bytes = &bytes[..bytes.len().min(0xffff)];
    [&(bytes.len() as u16).to_le_bytes()[..], bytes].concat()
}

/// Numbers of two bytes; a larger one is as large as they can be.
fn shorts(numbers: &[i32]) -> Vec<u8> {
    let short = |n: i32| if n < 0 { n.max(-0x8000) as i16 as u16 } else { n.min(0xffff) as u16 };
    numbers.iter().flat_map(|&n| short(n).to_le_bytes()).collect()
}

fn attribute(id: u16, data: &[u8]) -> Vec<u8> {
    split(b'A', 0, &[id.to_le_bytes(), [0; 2]].concat(), data)
}

impl<'a> Bytes<'a> {
    /// A length: a number of three bytes that may be negative.
    fn length(&mut self) -> Option<i32> {
        self.take(3).map(|bytes| i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) >> 8)
    }

    /// The record that begins here, if it is of this kind.
    fn record(&mut self, kind: u8) -> Option<&'a [u8]> {
        let mut records = Records::new(self.0);
        let own = records.next().filter(|own| own.kind == kind)?;
        self.0 = records.rest;
        Some(own.body)
    }

    /// Words in a record of their own.
    fn own_words(&mut self) -> Option<&'a [u8]> {
        self.record(kind::WORDS)
    }
}

/// The first record of a kind.
fn find(data: &[u8], kind: u8) -> Option<&[u8]> {
    Records::new(data).find(|own| own.kind == kind).map(|own| own.body)
}

/// Whether the file has its records where they are expected.
pub(crate) fn is_known(data: &[u8]) -> bool {
    data.get(START..).and_then(|data| Records::new(data).next()).is_some_and(|own| own.kind == kind::HEAD)
}

/// Rewrites a file.
pub(crate) fn parts<'a>(data: &'a [u8], budget: &mut Budget) -> Result<Parts<'a>, Error> {
    budget.memory(2 * data.len())?;
    let mut old =
        Old { names: Vec::new(), formats: HashMap::new(), pictures: HashMap::new(), budget, depth: 0 };
    let mut out = Parts::default();
    let mut records = Records::new(data.get(START..).unwrap_or_default());
    let all: Vec<Record<'a>> = records.by_ref().collect();
    // Some files have something else behind the last record.
    out.is_whole = !records.is_broken() || all.last().is_some_and(|own| own.kind != kind::TEXT);
    let body = |kind: u8| all.iter().find(|own| own.kind == kind).map(|own| own.body);
    out.set = body(kind::HEAD).and_then(|head| head.get(1).copied()).unwrap_or(1);

    let styles: Vec<_> = body(kind::STYLES)
        .and_then(|own| own.get(2..))
        .map(|own| Records::new(own).filter(|own| own.kind == kind::STYLE).map(|own| own.body).collect())
        .unwrap_or_default();
    old.names = styles.iter().map(|style| find(style, kind::WORDS).unwrap_or_default()).collect();
    out.styles = old.styles(&styles, body(kind::DEFAULTS).unwrap_or_default(), out.set)?;
    out.numberings = numberings(body(kind::HEADINGS), body(kind::NUMBERINGS), out.set);

    // The first of this kind says how much there is of everything, and the one after the formats is the text.
    let before = all.iter().position(|own| own.kind == kind::DEFAULTS).unwrap_or(0);
    let texts = [&all[..before], &all[before..]].map(|part| part.iter().rfind(|own| own.kind == kind::TEXT));
    let mut text = texts[0].and_then(|own| self::counts(own.body)).unwrap_or_default();
    for own in all.iter().filter(|own| own.kind == kind::FREE) {
        // Two records are of this kind. The one before has a name in it.
        let count = word_at(own.body, 0).unwrap_or(0);
        let mut frames = Records::new(own.body.get(2..).unwrap_or_default()).peekable();
        if count > 0 && frames.peek().is_some_and(|own| own.kind == kind::FRAME) {
            let mut inside = Vec::new();
            for own in frames.filter(|own| own.kind == kind::FRAME) {
                inside.extend(old.frame(own.body)?);
            }
            text.extend(record(b'F', &[&inside]));
        }
    }
    match texts[1] {
        Some(own) => text.extend(old.nodes(own.body)?),
        None => out.is_whole = false,
    }
    out.pages = old.pages(body(kind::PAGES).unwrap_or_default(), out.set)?;
    // The names come last here, when it is known which there are.
    out.text = [old.list_of_names(out.set), text, record(b'Z', &[])].concat();
    out.pictures = old.pictures;
    Ok(out)
}

/// How many pages, words and letters there are.
fn counts(data: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = Bytes(data);
    let things = bytes.take(6)?;
    let [pages, paragraphs] = [bytes.word()?, bytes.word()?].map(u32::from);
    let [words, letters] = [bytes.length()?, bytes.length()?].map(|n| n as u32);
    let numbers: Vec<u8> =
        [pages, paragraphs, words, letters].into_iter().flat_map(u32::to_le_bytes).collect();
    Some(record(b'd', &[things, &numbers]))
}

/// The numberings, of which the text says the number, and that of headings.
fn numberings(headings: Option<&[u8]>, all: Option<&[u8]>, set: u8) -> Vec<u8> {
    let all: Vec<_> = all
        .and_then(|own| own.get(2..))
        .map(|own| Records::new(own).filter(|own| own.kind == kind::NUMBERING).map(|own| own.body).collect())
        .unwrap_or_default();
    let mut names = vec![set];
    names.extend((all.len() as u16).to_le_bytes());
    let mut rules = Vec::new();
    for (at, own) in all.iter().enumerate() {
        names.extend([&[0; 2][..], &words(at.to_string().as_bytes())].concat());
        rules.extend(numbering(own, at as u16));
    }
    if let Some(own) = headings.map(|own| numbering(own, NONE)).filter(|own| !own.is_empty()) {
        rules.extend(split(b'0', 0, &[], &own));
    }
    [record(b'!', &[&names]), rules, record(b'Z', &[])].concat()
}

/// A numbering; nothing if it has no levels.
fn numbering(data: &[u8], name: u16) -> Vec<u8> {
    let mut bytes = Bytes(data);
    let numbers = (|| {
        bytes.byte()?;
        let count = bytes.byte()?;
        bytes.take(count.into())
    })();
    let Some(numbers) = numbers.filter(|numbers| !numbers.is_empty()) else { return Vec::new() };
    let levels = Records::new(bytes.0).filter(|own| own.kind == kind::LEVEL);
    let levels: Vec<u8> = levels.filter_map(|own| level(own.body)).flatten().collect();
    split(b'R', 0, &name.to_le_bytes(), &[&[numbers.len() as u8], numbers, &levels].concat())
}

fn level(data: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = Bytes(data);
    let [before, behind, font] = [bytes.own_words()?, bytes.own_words()?, bytes.own_words()?];
    let mut bytes = Bytes(bytes.record(kind::HEADER)?);
    bytes.take(3)?;
    let kind = bytes.take(3)?;
    let start = bytes.take(2)?;
    bytes.byte()?;
    let edges = [bytes.length()?, bytes.length()?].map(i32::to_le_bytes).concat();
    let names = [words(before), words(behind), words(font), words(&[])].concat();
    Some(record(b'n', &[&names, &[0; 2], kind, start, &[0], &edges, &[0; 3]]))
}

/// What is known of the file while it is rewritten.
struct Old<'a, 'b> {
    /// The names of the styles of paragraphs, and after them those of pages that the text asks for.
    names: Vec<&'a [u8]>,
    /// The formats that were there already, by their kind and number.
    formats: HashMap<(u8, u16), &'a [u8]>,
    pictures: HashMap<String, &'a [u8]>,
    budget: &'b mut Budget,
    depth: usize,
}

impl<'a> Old<'a, '_> {
    fn list_of_names(&self, set: u8) -> Vec<u8> {
        let mut names = vec![set];
        names.extend((self.names.len() as u16).to_le_bytes());
        for name in &self.names {
            names.extend([0; 2]);
            names.extend(words(name));
        }
        record(b'!', &[&names])
    }

    /// The place of a name in the list.
    fn name(&mut self, name: &'a [u8]) -> Result<u16, Error> {
        self.budget.work(self.names.len())?;
        let at = self.names.iter().position(|own| *own == name).unwrap_or(self.names.len());
        if at == self.names.len() {
            self.names.push(name);
        }
        Ok(u16::try_from(at).unwrap_or(NONE))
    }

    /// The styles, as a stream of StarOffice 3 has them: each attribute in the style that says it, and what holds for all before
    /// them.
    fn styles(&mut self, styles: &[&'a [u8]], defaults: &'a [u8], set: u8) -> Result<Vec<u8>, Error> {
        const PARAGRAPH: u16 = 2;
        /// The number of an attribute in a list of styles, by the one that a text has for it.
        fn kind(id: u16) -> Option<u16> {
            match id {
                0x1000..0x101b => Some(id - 0x1000 + 1),
                0x4000..0x4008 => Some(id - 0x4000 + 0x1c),
                0x5000..0x5100 => Some(id - 0x5000 + 0x24),
                _ => None,
            }
        }
        let mut list = vec![0; 6];
        let mut lengths = Vec::new();
        let tab = [&[1][..], &USUAL_TAB.to_le_bytes(), &[4, b',', b' ']].concat();
        let own = [attribute(id::TABS, &tab), self.formats_in(defaults, Of::Paragraph)?].concat();
        for (id, data) in attributes(&own) {
            if let Some(kind) = kind(id) {
                list.extend([kind, 0, 0].map(u16::to_le_bytes).concat());
                list.extend(data);
                lengths.extend((data.len() as u32 + 6).to_le_bytes());
            }
        }
        list.extend([0; 2]);
        let size = (list.len() as u32).to_le_bytes();
        let count = (lengths.len() as u32).to_le_bytes();
        let mut out =
            [&[0, 0, 1, 0, 0, 0, 0, 0][..], &size, &list, &[0x33; 2], &count, &lengths, &[0xee; 4]].concat();
        out.extend([0x32, u16::from(set), styles.len() as u16].map(u16::to_le_bytes).concat());
        for (at, style) in styles.iter().enumerate() {
            let mut head = Bytes(find(style, kind::HEADER).unwrap_or_default());
            let level = head.byte().unwrap_or(NONE as u8);
            let mut name_of = || {
                let number = head.word()?.checked_sub(1)?;
                self.names.get(usize::from(number)).copied()
            };
            // Some name themselves as the one that they are based on.
            let [parent, next] = [name_of(), name_of()].map(Option::unwrap_or_default);
            let own = self.formats_in(style, Of::Paragraph)?;
            let own: Vec<_> = attributes(&own).filter_map(|(id, data)| Some((kind(id)?, data))).collect();
            for name in [self.names[at], parent, next] {
                out.extend(words(name));
            }
            out.extend([PARAGRAPH, 0].map(u16::to_le_bytes).concat());
            out.extend(words(&[]));
            out.extend([0; 4]);
            out.extend((own.len() as u16).to_le_bytes());
            for (kind, data) in own {
                out.extend([kind, 0, NONE, 0].map(u16::to_le_bytes).concat());
                out.extend((data.len() as u32).to_le_bytes());
                out.extend(data);
            }
            out.extend([0, 0, 3, 0, 0, 0, 0, 0, level]);
        }
        Ok(out)
    }

    /// What the formats in a record say: of a style, or of all.
    fn formats_in(&mut self, data: &'a [u8], of: Of) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        for kind in [kind::OF_FRAME, kind::OF_LETTERS, kind::OF_PARAGRAPH] {
            if let Some(own) = find(data, kind) {
                out.extend(self.format(own, of)?);
            }
        }
        Ok(out)
    }

    /// What a format says, as attributes.
    fn format(&mut self, data: &'a [u8], of: Of) -> Result<Vec<u8>, Error> {
        self.budget.work(data.len())?;
        self.budget.memory(2 * data.len())?;
        let mut out = Vec::new();
        for set in Records::new(data).filter(|own| own.kind == kind::SET) {
            for own in Records::new(set.body.get(2..).unwrap_or_default()) {
                if let Some((id, data)) = self.attribute(own.kind, own.body, of)? {
                    out.extend(attribute(id, &data));
                }
            }
        }
        Ok(out)
    }

    /// The styles of pages.
    fn pages(&mut self, data: &'a [u8], set: u8) -> Result<Vec<u8>, Error> {
        let all: Vec<_> = Records::new(data.get(2..).unwrap_or_default())
            .filter(|own| own.kind == kind::PAGE)
            .map(|own| own.body)
            .collect();
        let mut names = vec![set];
        names.extend((all.len() as u16).to_le_bytes());
        let mut pages = Vec::new();
        for (at, page) in all.iter().enumerate() {
            names.extend([0; 2]);
            names.extend(words(find(page, kind::WORDS).unwrap_or_default()));
            let mut head = Bytes(find(page, kind::HEADER).unwrap_or_default());
            let next = head.word().unwrap_or(0);
            let numbers = head.byte().unwrap_or(4);
            let uses = head.word().unwrap_or(3);
            let mut sides = Vec::new();
            for side in [kind::PAGE_RIGHT, kind::PAGE_LEFT] {
                let own = self.format(find(page, side).unwrap_or_default(), Of::Frame)?;
                sides.extend(record(b'S', &[&own]));
            }
            let mut fixed = [at as u16, next, 0].map(u16::to_le_bytes).concat();
            fixed.push(numbers);
            fixed.extend(uses.to_le_bytes());
            pages.extend(split(b'p', 0, &fixed, &sides));
        }
        Ok([record(b'!', &[&names]), split(b'P', 0, &[], &pages), record(b'Z', &[])].concat())
    }

    /// The paragraphs, tables and pictures of a text.
    fn nodes(&mut self, data: &'a [u8]) -> Result<Vec<u8>, Error> {
        self.budget.depth(self.depth)?;
        self.depth += 1;
        let mut out = Vec::new();
        let mut records = Records::new(data.get(4..).unwrap_or_default());
        for own in records.by_ref() {
            match own.kind {
                kind::PARAGRAPH => out.extend(self.paragraph(own.body)?),
                kind::TABLE => out.extend(self.table(own.body)?),
                kind::PICTURE => out.extend(self.picture(own.body)),
                kind::OBJECT => out.extend(record(b'O', &[&words(&[])])),
                kind::INDEX | kind::PIECE => {
                    // A part with a name: a table of contents, or a piece of text to be put in elsewhere.
                    let mut inside = Bytes(own.body);
                    let text = if own.kind == kind::INDEX {
                        find(own.body, kind::TEXT)
                    } else {
                        // Its text has no record of its own, but its head is as long.
                        inside.take(2).and_then(|_| inside.own_words()).and_then(|_| inside.own_words());
                        own.body.len().checked_sub(inside.0.len() + 2).map(|at| &own.body[at..])
                    };
                    let text = self.nodes(text.unwrap_or_default())?;
                    out.extend(record(b'I', &[&[0; 7], &text]));
                }
                _ => out.extend(record(b'?', &[])),
            }
        }
        if records.is_broken() {
            // Half a record, so that it is told.
            out.push(0);
        }
        self.depth -= 1;
        Ok(split(b'N', 0, &[0; 4], &out))
    }

    fn paragraph(&mut self, data: &'a [u8]) -> Result<Vec<u8>, Error> {
        const HAS_STYLE: u8 = 1;
        const HAS_FORMAT: [(u8, u8); 3] =
            [(2, kind::OF_FRAME), (4, kind::OF_LETTERS), (8, kind::OF_PARAGRAPH)];
        const HAS_NUMBER: u8 = 0x10;
        let mut bytes = Bytes(data);
        let flags = bytes.byte().unwrap_or(0);
        let style = if flags & HAS_STYLE != 0 { bytes.word() } else { None };
        let style = style.and_then(|style| style.checked_sub(1)).unwrap_or(NONE);
        let mut formats = Vec::new();
        for (bit, kind) in HAS_FORMAT {
            if flags & bit != 0 {
                formats.extend(bytes.word().map(|number| (kind, number)));
            }
        }
        let number = if flags & HAS_NUMBER != 0 { bytes.byte().zip(bytes.word()) } else { None };
        let mut text = &[][..];
        let mut stretches = &[][..];
        let mut rest = Vec::new();
        let mut records = Records::new(bytes.0);
        for own in records.by_ref() {
            match own.kind {
                kind::OF_FRAME | kind::OF_LETTERS | kind::OF_PARAGRAPH => {
                    if let Some(&(kind, number)) = formats.iter().find(|(kind, _)| *kind == own.kind) {
                        self.formats.insert((kind, number), own.body);
                    }
                }
                kind::WORDS => text = own.body,
                kind::STRETCHES => stretches = own.body.get(2..).unwrap_or_default(),
                kind::FRAME => rest.extend(self.frame(own.body)?),
                // Places with names that the program gave them, for tables of contents.
                kind::MARK => {}
                _ => rest.extend(record(b'?', &[])),
            }
        }
        let mut own = Vec::new();
        if let Some((level, rule)) = number {
            own.extend(attribute(0x4009, &words(rule.to_string().as_bytes())));
            rest.extend(split(b'3', 0, &[level], &[]));
        }
        for key in formats {
            if let Some(format) = self.formats.get(&key).copied() {
                own.extend(self.format(format, Of::Paragraph)?);
            }
        }
        rest.extend(record(b'S', &[&own]));
        let mut bytes = Bytes(stretches);
        while !bytes.0.is_empty() {
            let range = bytes.word().zip(bytes.word());
            let mut records = Records::new(bytes.0);
            let Some(((start, end), own)) = range.zip(records.next()) else {
                rest.push(0);
                break;
            };
            bytes.0 = records.rest;
            rest.extend(self.stretch(start, end, &own)?);
        }
        if records.is_broken() {
            rest.push(0);
        }
        self.budget.memory(rest.len() + text.len())?;
        let fixed = [style, 0xfffe].map(u16::to_le_bytes).concat();
        Ok(split(b'T', 0, &fixed, &[words(text), rest].concat()))
    }

    /// An attribute of a stretch of letters, or what stands at one.
    fn stretch(&mut self, start: u16, end: u16, own: &Record<'a>) -> Result<Vec<u8>, Error> {
        const HAS_START: u8 = 0x10;
        const HAS_END: u8 = 0x20;
        let (id, data) = match own.kind {
            0x88 => (id::FIELD, field(own.body).unwrap_or_default()),
            0x8a => (id::INDEX, Vec::new()),
            0x8b => (id::SOFT_HYPHEN, Vec::new()),
            0x8c => {
                let mut bytes = Bytes(own.body);
                let mark = bytes.own_words().unwrap_or_default();
                bytes.word();
                let text = self.nodes(bytes.record(kind::TEXT).unwrap_or_default())?;
                (id::NOTE, [&[0; 2][..], &words(mark), &text].concat())
            }
            0x8d => (id::HARD_SPACE, Vec::new()),
            _ if start == end => return Ok(Vec::new()),
            kind => match self.attribute(kind, own.body, Of::Paragraph)? {
                Some(own) => own,
                None => return Ok(Vec::new()),
            },
        };
        let mut fixed = [id, 0, start].map(u16::to_le_bytes).concat();
        let mut flags = HAS_START;
        if matches!(id, 0..id::LINK | id::INDEX) {
            flags |= HAS_END;
            fixed.extend(end.to_le_bytes());
        }
        Ok(split(b'A', flags, &fixed, &data))
    }

    /// A frame: its format, with its text in it.
    fn frame(&mut self, data: &'a [u8]) -> Result<Vec<u8>, Error> {
        let own = self.format(data, Of::Frame)?;
        Ok(split(b'l', 0, &[], &record(b'S', &[&own])))
    }

    /// The format of a table, a line or a cell, which is here or was there before.
    fn shared(&mut self, number: u16, data: &'a [u8], of: Of) -> Result<Vec<u8>, Error> {
        if let Some(own) = find(data, kind::OF_FRAME) {
            self.formats.insert((kind::OF_FRAME, number), own);
        }
        let own = self.formats.get(&(kind::OF_FRAME, number)).copied().unwrap_or_default();
        let own = self.format(own, of)?;
        Ok(split(b'f', 0, &[], &record(b'S', &[&own])))
    }

    fn table(&mut self, data: &'a [u8]) -> Result<Vec<u8>, Error> {
        let mut bytes = Bytes(data);
        let number = bytes.take(5).and_then(|_| bytes.word()).unwrap_or(NONE);
        let format = self.shared(number, bytes.0, Of::Frame)?;
        let lines = self.lines(bytes.0)?;
        Ok(split(b'E', 0, &[], &[format, lines].concat()))
    }

    fn lines(&mut self, data: &'a [u8]) -> Result<Vec<u8>, Error> {
        self.budget.depth(self.depth)?;
        self.depth += 1;
        // A line or a cell begins with the number of its format, and how much is in it.
        let head = |own: &Record<'a>| {
            let mut bytes = Bytes(own.body);
            let number = bytes.word().unwrap_or(NONE);
            bytes.word();
            (number, bytes.0)
        };
        let mut out = Vec::new();
        for line in Records::new(data).filter(|own| own.kind == kind::LINE) {
            let (number, rest) = head(&line);
            let mut own = self.shared(number, rest, Of::Frame)?;
            for cell in Records::new(rest).filter(|own| own.kind == kind::CELL) {
                let (number, rest) = head(&cell);
                let format = self.shared(number, rest, Of::Cell)?;
                let inside = match find(rest, kind::TEXT) {
                    Some(text) => self.nodes(text)?,
                    None => self.lines(rest)?,
                };
                own.extend(split(b't', 0, &[], &[format, inside].concat()));
            }
            out.extend(split(b'L', 0, &[], &own));
        }
        self.depth -= 1;
        Ok(out)
    }

    /// A picture, which is in the file, or in one of its own of which there is only the name.
    fn picture(&mut self, data: &'a [u8]) -> Vec<u8> {
        const IS_HERE: u8 = 0x10;
        let mut bytes =
            Bytes(find(data.get(4..).unwrap_or_default(), kind::PICTURE_DATA).unwrap_or_default());
        let names = bytes.own_words().zip(bytes.own_words());
        let name = format!("{}", self.pictures.len());
        let is_here = names.is_some() && !bytes.0.is_empty();
        if is_here {
            self.pictures.insert(format!("{}{name}", Parts::PICTURES), bytes.0);
        }
        split(b'G', if is_here { IS_HERE } else { 0 }, &[], &words(name.as_bytes()))
    }

    /// An attribute by its number and in the form of StarWriter 5. None if it is one that says nothing of a document.
    fn attribute(&mut self, kind: u8, data: &'a [u8], of: Of) -> Result<Option<(u16, Vec<u8>)>, Error> {
        let mut bytes = Bytes(data);
        Ok(match kind {
            0xd9 => {
                let text = bytes.record(kind::TEXT).unwrap_or_default();
                Some((id::TEXT, self.nodes(text)?))
            }
            0xda | 0xdb => {
                let id = if kind == 0xda { id::HEADER } else { id::FOOTER };
                let is_there = bytes.byte().unwrap_or(0);
                match bytes.record(kind::BAND) {
                    Some(band) => {
                        let own = self.format(band, Of::Frame)?;
                        let own = split(b'r', 0, &[], &record(b'S', &[&own]));
                        Some((id, [&[is_there][..], &own].concat()))
                    }
                    None => Some((id, vec![0])),
                }
            }
            0xe7 => {
                let name = bytes.own_words().unwrap_or_default();
                let number = bytes.word().unwrap_or(0) & 0x7fff;
                let name = if name.is_empty() { NONE } else { self.name(name)? };
                Some((0x5005, [&[0][..], &number.to_le_bytes(), &name.to_le_bytes()].concat()))
            }
            _ => match rewrite(kind, data, of) {
                // It is too short, which the reader tells of an attribute without anything in it.
                None => Some((id::FONT, Vec::new())),
                Some(own) => own,
            },
        })
    }
}

/// The attributes in a row of records.
fn attributes(data: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    Records::new(data).filter_map(|own| {
        let mut split = own.split()?;
        Some((split.fixed.word()?, split.rest.0))
    })
}

/// An attribute that has nothing in it that has to be rewritten. `None` if it is too short, `Some(None)` if a document does not
/// have it. Those of stretches of letters have other numbers than those of formats.
fn rewrite(kind: u8, data: &[u8], of: Of) -> Option<Option<(u16, Vec<u8>)>> {
    /// A colour that is not one of sixteen.
    const PARTS: [u8; 2] = [0, 0x80];
    let mut bytes = Bytes(data);
    let first = |bytes: &mut Bytes<'_>| bytes.byte().map(|byte| vec![byte]);
    Some(Some(match kind {
        0x40 => (0x1000, first(&mut bytes)?),
        0x42 | 0x61 => (0x1002, [&PARTS[..], bytes.take(6)?].concat()),
        0x43 | 0x62 => (0x1003, first(&mut bytes)?),
        // The letter that strikes them through comes first.
        0x44 | 0x63 => (0x1004, vec![(bytes.take(3)?[2] != 0).into()]),
        0x46 | 0x64 => (id::FONT, [bytes.take(3)?, &words(bytes.own_words()?), &words(&[])].concat()),
        0x47 | 0x65 => (0x1007, shorts(&[bytes.length()?])),
        0x49 | 0x81 => {
            let rise = bytes.take(2)?;
            (0x1005, [&[bytes.take(3)?[2]][..], rise].concat())
        }
        0x4a | 0x67 => (0x1009, bytes.take(2)?.to_vec()),
        0x4c | 0x69 => (0x100a, vec![if bytes.byte()? != 0 { 2 } else { 0 }]),
        0x4e | 0x6b => (0x100c, first(&mut bytes)?),
        0x4f | 0x6c => (0x100d, first(&mut bytes)?),
        // 4 is as usual, and 6 is bold.
        0x50 | 0x6d => (0x100e, vec![if bytes.byte()? > 5 { 8 } else { 5 }]),
        0x87 if data == [0] => return Some(None),
        0xa0 => {
            // Two numbers of which one is a part of the other.
            let (over, under) = (bytes.length()?, bytes.length()?);
            let rule = bytes.take(2)?;
            let leading = bytes.word()?.min(127) as u8;
            let percent = (100 * i64::from(over) / i64::from(under.max(1))).clamp(0, 255) as u8;
            (0x4000, [&[percent, leading, 0][..], bytes.take(2)?, rule].concat())
        }
        0xa2 => (0x4001, first(&mut bytes)?),
        0xa3 => (0x4002, first(&mut bytes)?),
        0xa4 => (0x4003, first(&mut bytes)?),
        0xa5 => (0x4004, first(&mut bytes)?),
        0xa6 => {
            let count = bytes.word()?.min(255) as u8;
            let mut out = vec![count];
            for _ in 0..count {
                out.extend(bytes.length()?.to_le_bytes());
                out.extend(bytes.take(3)?);
            }
            (id::TABS, out)
        }
        0xa7 => (0x4006, first(&mut bytes)?),
        0xa8 => (0x4007, [&[0; 2][..], bytes.take(2)?].concat()),
        // How large a paragraph is comes from what is around it.
        0xd1 | 0xe0 | 0xe1 | 0xe3 if of == Of::Paragraph => return Some(None),
        0xd1 => {
            let kind = bytes.byte()?;
            let [width, height] = [bytes.long()?, bytes.long()?];
            let [width, height] = match of {
                // The width of a cell is a part of that of its table, and stands where others have their height.
                Of::Cell => [height >> 16, 0],
                _ if width > FULL / 2 => [0xffff, height],
                _ => [width, height],
            };
            (id::SIZE, [&[kind][..], &width.to_le_bytes(), &height.to_le_bytes()].concat())
        }
        // 1 before it, 2 after it.
        0xd2 => (0x5006, vec![[0, 4, 5][usize::from(bytes.byte()?.min(2))]]),
        0xd7 => {
            let [left, right, first] = [bytes.length()?, bytes.length()?, bytes.length()?];
            (id::BESIDE, shorts(&[left + first.min(0), 100, right, 100, first, 100, left]))
        }
        0xd8 => {
            let [above, below] = [bytes.length()?, bytes.length()?];
            (id::ABOVE, shorts(&[above, 100, below, 100]))
        }
        0xe0 | 0xe1 => {
            let id = if kind == 0xe0 { id::DOWN } else { id::ACROSS };
            (id, [&bytes.length()?.to_le_bytes()[..], bytes.take(2)?].concat())
        }
        0xe3 => {
            /// It stands on a page.
            const ON_PAGE: u8 = 1;
            let kind = bytes.byte()?;
            let page = bytes.take(2)?;
            (id::ANCHOR, if kind == ON_PAGE { [&[2], page].concat() } else { vec![0] })
        }
        0xe4 => {
            let [is_there, pattern, is_clear] = [bytes.byte()?, bytes.byte()?, bytes.byte()?];
            let [front, back] = [bytes.take(6)?, bytes.take(6)?];
            let is_clear = u8::from(is_there == 0 || is_clear != 0);
            let pattern = if is_there == 0 { 0 } else { pattern };
            (id::BACKGROUND, [&[is_clear][..], &PARTS, front, &PARTS, back, &[pattern]].concat())
        }
        0xe5 => {
            const FIRST: u8 = 0x20;
            const END: u8 = 4;
            let mut out = bytes.take(2)?.to_vec();
            for own in Records::new(bytes.0).filter(|own| (FIRST..FIRST + END).contains(&own.kind)) {
                out.push(own.kind - FIRST);
                out.extend(PARTS);
                out.extend(own.body.get(..12)?);
            }
            out.push(END);
            (id::BORDERS, out)
        }
        0xe6 => (0x5013, first(&mut bytes)?),
        0xe9 => (0x5016, first(&mut bytes)?),
        0xea => {
            // Where the number of columns stands, and then of each its width and the room at its sides.
            let head = bytes.take(25)?;
            let count = bytes.take(2)?;
            let mut out = [&[0; 3][..], &head[2..4], &head[4..6], &[0; 9], count].concat();
            while let Some(own) = bytes.take(12) {
                let part = |at: usize| [own[at], own[at + 1]];
                out.extend([part(0), part(4), [0; 2], part(8), [0; 2]].concat());
            }
            (id::COLUMNS, out)
        }
        // How boxes are filled, where the paper comes from, the names of frames, whether they are printed, how text goes around
        // them, and how a picture is shown.
        0xd0 | 0xd3..=0xd6 | 0xdc..=0xdf | 0xe2 | 0xe8 | 0xf0..=0xff => return Some(None),
        _ => (UNKNOWN, Vec::new()),
    }))
}

/// A field. None if it is too short.
fn field(data: &[u8]) -> Option<Vec<u8>> {
    const DATABASE: u8 = 0;
    const OF_THE_USER: u8 = 1;
    const PAGE: u8 = 0x06;
    const COUNTS: u8 = 0x09;
    const COUNTED: u8 = 0x0b;
    const DATE: u8 = 0x0f;
    const TIME: u8 = 0x10;
    let mut bytes = Bytes(data);
    let kind = bytes.byte()?;
    let format = bytes.take(3)?[1];
    let head = |kind: u8| [kind, 0, format, 0, 0, 0];
    // One that shows words, whatever they come from.
    let shown = |shown: &[u8]| [&head(DATABASE)[..], &[0; 7], &words(shown)].concat();
    Some(match kind {
        DATABASE | OF_THE_USER => {
            bytes.own_words()?;
            shown(bytes.own_words()?)
        }
        // How many pages further it is.
        PAGE => [&head(kind)[..], &[0; 2], bytes.take(2)?].concat(),
        COUNTS => [&head(kind)[..], bytes.take(2)?].concat(),
        DATE | TIME => [&head(kind)[..], bytes.take(4)?].concat(),
        COUNTED => {
            bytes.take(2)?;
            let name = bytes.own_words()?;
            bytes.byte()?;
            let (sum, result) = (bytes.own_words()?, bytes.own_words()?);
            if sum.strip_suffix(b"+1") == Some(name) {
                [&head(kind)[..], &words(sum), &[0; 4], &words(result)].concat()
            } else {
                shown(result)
            }
        }
        _ => head(kind).to_vec(),
    })
}
