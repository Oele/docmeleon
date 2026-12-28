//! Small files of version 6 for the tests, made code by code, and what a document read from them has.

#![allow(
    dead_code,
    unreachable_pub,
    unused_imports,
    unused_macros,
    reason = "a module of tests, of which each uses some"
)]

use std::borrow::Cow;

use docmeleon_core::{How, Length, Limits, Losses, Unit, What};
use docmeleon_text::*;
use docmeleon_wordperfect::six::{Code, File, Group, Packet, Parts, open};

/// Ends of lines and pages.
pub const HRT: [u8; 1] = [0xcc];
pub const SRT: [u8; 1] = [0xcf];
pub const HPG: [u8; 1] = [0xc7];
pub const HCOL: [u8; 1] = [0xc9];

/// Puts pieces of a text after each other.
macro_rules! text {
    ($($piece:expr),* $(,)?) => {{
        let mut all: Vec<u8> = Vec::new();
        $(all.extend_from_slice($piece.as_ref());)*
        all
    }};
}
pub(crate) use text;

pub fn wpu(n: i64) -> Length {
    Length::new(n, Unit::per_inch(1200))
}

pub fn words(all: &[u16]) -> Vec<u8> {
    all.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// A word as a file has it: two bytes for each letter, and a zero after them.
pub fn wide(text: &str) -> Vec<u8> {
    text.bytes().chain([0]).flat_map(|byte| [byte, 0]).collect()
}

pub fn letters(text: &str) -> Vec<u8> {
    text.bytes().map(|byte| if byte == b' ' { 0x80 } else { byte }).collect()
}

pub fn code(group: u8, which: u8, packets: &[u16], data: &[u8], rest: &[u8]) -> Vec<u8> {
    let (packets, mut out) = (words(packets), Vec::new());
    assert!(Code::Group(Group { group, which, flags: 0, packets: &packets, data, rest }).put(&mut out));
    out
}

pub fn group(group: u8, which: u8, data: &[u8]) -> Vec<u8> {
    code(group, which, &[], data, &[])
}

/// The start or the end of an attribute.
pub fn on(attribute: u8) -> [u8; 3] {
    [0xf2, attribute, 0xf2]
}

pub fn off(attribute: u8) -> [u8; 3] {
    [0xf3, attribute, 0xf3]
}

/// A code for the end of a line, a cell or a row, with what it says.
pub fn end(which: u8, packets: &[u16], says: &[u8]) -> Vec<u8> {
    code(0xd0, which, packets, &[&[9, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0x20], says].concat(), &[])
}

pub fn packet(kind: u8, data: impl Into<Vec<u8>>) -> Packet<'static> {
    Packet { kind, data: Cow::Owned(data.into()), ..Packet::default() }
}

/// A packet that names others.
pub fn parent(kind: u8, children: &[u16], data: &[u8]) -> Packet<'static> {
    let data = [&words(&[children.len() as u16])[..], &words(children), data].concat();
    Packet { flags: 1, ..packet(kind, data) }
}

pub fn font(name: &str) -> Packet<'static> {
    let mut data = vec![0; 22];
    data.extend(words(&[2 * name.len() as u16 + 2]));
    data.extend(wide(name));
    packet(0x55, data)
}

/// A line around cells, with this width.
pub fn line(width: u16) -> Packet<'static> {
    let mut data = vec![0, 0, 21, 0, 0, 0];
    data.extend([15, 0, 0]);
    data.extend(words(&[width]));
    data.extend([1, 11, 0, 0]);
    data.extend(words(&[width, 0]));
    data.extend([255, 0, 0, 100, 0, 0]);
    packet(0x42, data[2..].to_vec())
}

pub fn file(packets: Vec<Packet<'static>>, text: Vec<u8>) -> Vec<u8> {
    File::from_parts(&Parts { packets, text: Cow::Owned(text), damaged: 0 }).unwrap().to_bytes()
}

pub fn read_file(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).expect("a document")
}

/// A table with columns of these widths.
pub fn table_on(place: u8, packets: &[u16], widths: &[u16]) -> Vec<u8> {
    let mut text = code(0xd4, 0x2a, packets, &[0, place, 0, 0, 0, 0, 0, 100, 2, 0, 0, 0], &[]);
    for width in widths {
        text.extend(group(0xd4, 0x2c, &[&[0][..], &words(&[*width, 100, 100, 0, 0, 0])].concat()));
    }
    text.extend(group(0xd4, 0x2b, &[]));
    text
}

/// Reads a text in a file with these packets, without losses.
pub fn read(packets: Vec<Packet<'static>>, text: Vec<u8>) -> Document {
    let (document, losses) = read_file(&file(packets, text));
    assert!(losses.is_empty(), "{losses:?}");
    document
}

pub fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    blocks
        .iter()
        .map(|block| match block {
            Block::Paragraph(p) => p,
            Block::Table(_) => panic!("a table"),
        })
        .collect()
}

pub fn words_of(inlines: &[Inline]) -> String {
    let word = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "^".to_owned(),
        InlineKind::LineBreak => "/".to_owned(),
        InlineKind::Picture(_) => "*".to_owned(),
        InlineKind::Field(field) => match &field.kind {
            FieldKind::Link(target) => format!("[{target}: {}]", words_of(&field.result)),
            kind => format!("[{kind:?}]"),
        },
        InlineKind::Bookmark(mark) => format!("{{{mark:?}}}"),
        InlineKind::Note(id) => format!("[{}]", id.0),
        InlineKind::NoteNumber => "[#]".to_owned(),
        InlineKind::Break(kind) => format!("[{kind:?}]"),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(word).collect()
}

/// The text of blocks, a table as its rows with `|` between the cells.
pub fn texts(blocks: &[Block]) -> Vec<String> {
    let mut all = Vec::new();
    for block in blocks {
        match block {
            Block::Paragraph(p) => all.push(words_of(&p.inlines)),
            Block::Table(table) => all.extend(table.rows.iter().map(|row| {
                let cells: Vec<_> = row.cells.iter().map(|cell| texts(&cell.blocks).join("/")).collect();
                format!("|{}|", cells.join("|"))
            })),
        }
    }
    all
}

/// The text of a document of one section without losses.
pub fn texts_of(text: Vec<u8>) -> Vec<String> {
    let document = read(Vec::new(), text);
    assert_eq!(document.sections.len(), 1);
    texts(&document.sections[0].blocks)
}

pub fn kinds(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}
