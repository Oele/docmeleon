//! The forms of a file and what is in them.

use std::borrow::Cow;

use docmeleon_core::Error;
use docmeleon_packing::iff::{Form, Name};

const TEXT: Name = *b"FTXT";
const PICTURE: Name = *b"ILBM";
/// How long what is said of the page is, and what is said of a paragraph.
const PAGE: usize = 16;
const RULER: usize = 17;
/// How many tab stops a paragraph can have.
const STOPS: usize = 11;
/// What a ruler begins with that says where a picture stands.
const FOR_PICTURE: u8 = 0xff;
/// What a code begins with.
const CODE: u8 = 0x9b;
/// The number of a page.
const NUMBER: u8 = 0x0c;

/// A document of KindWords.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// One thing of a file, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    /// The text begins, or goes on after a picture.
    Body,
    /// The header of the pages begins.
    Header,
    /// The footer begins.
    Footer,
    /// The version of what the program wrote. Older ones do not say it.
    Version(u16),
    /// The page: how many lines it has, and how many of them are free at the top and at the bottom.
    Page([u16; 3]),
    /// How the paragraphs from here on stand.
    Ruler(Ruler),
    /// Text, with codes in it.
    Text(&'a [u8]),
    /// A picture, as a file of its own.
    Picture(&'a [u8]),
    /// Something that is not known.
    Unknown,
}

/// How a paragraph stands. Places are columns from the edge of the paper, of which there are 10 to the inch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ruler {
    /// Whether it is a picture that stands there.
    pub is_for_picture: bool,
    /// Along which edge the lines are: 0 the left one, 1 neither, 2 the right one, 3 both.
    pub alignment: u8,
    /// The left edge.
    pub left: u8,
    /// The right one.
    pub right: u8,
    /// The left edge of the first line.
    pub first: u8,
    /// The tab stops; those that are 0 are none.
    pub stops: [u8; STOPS],
    /// How many lines it is from one line to the next. For a picture, how many it has.
    pub spacing: u8,
}

/// A piece of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code<'a> {
    /// Letters and tabs.
    Letters(&'a [u8]),
    /// The end of a paragraph.
    End,
    /// The number of the page.
    PageNumber,
    /// The number of the font from here on.
    Font(u8),
    /// The style from here on: bits 4 underlined, 8 bold, 0x10 italic.
    Style(u8),
    /// Something that is not known.
    Unknown,
}

/// Whether the bytes are those of a document of KindWords.
pub fn is_kindwords(data: &[u8]) -> bool {
    let first = Form::list(data).and_then(|mut list| list.chunks.next()?.form());
    let page = first.filter(|form| form.name == TEXT).and_then(|mut form| form.chunks.next());
    page.is_some_and(|chunk| chunk.name == *b"TCPP" && chunk.data.len() == PAGE)
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_kindwords(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// What is in the file, each with where it begins, and the place where the file is broken, if there is one.
    pub fn parts(&self) -> (Vec<(usize, Part<'_>)>, Option<usize>) {
        let mut parts = Vec::new();
        let Some(Form { chunks: mut forms, .. }) = Form::list(&self.data) else { return (parts, None) };
        let mut broken = None;
        for chunk in &mut forms {
            let place = chunk.place;
            match chunk.form() {
                Some(form) if form.name == TEXT => {
                    let mut chunks = form.chunks;
                    let mut begins = Some(Part::Body);
                    for chunk in &mut chunks {
                        let part = match &chunk.name {
                            b"TCHF" => Part::Header,
                            b"TCFF" => Part::Footer,
                            b"KWVR" => Part::Version(word(chunk.data, 0)),
                            b"TCPP" => Part::Page([2, 12, 14].map(|at| word(chunk.data, at))),
                            b"TCPH" if chunk.data.len() >= RULER => Part::Ruler(Ruler::parse(chunk.data)),
                            b"CHRS" => Part::Text(chunk.data),
                            _ => Part::Unknown,
                        };
                        let begun = begins.take().filter(|_| !matches!(part, Part::Header | Part::Footer));
                        parts.extend(begun.map(|part| (place, part)));
                        parts.push((chunk.place, part));
                    }
                    broken = broken.or(chunks.damage());
                }
                Some(form) if form.name == PICTURE => {
                    let from = place - 8;
                    parts.push((place, Part::Picture(&self.data[from..place + chunk.data.len()])));
                }
                _ => parts.push((place, Part::Unknown)),
            }
        }
        (parts, broken.or(forms.damage()))
    }
}

impl Ruler {
    fn parse(data: &[u8]) -> Ruler {
        let mut stops = [0; STOPS];
        stops.copy_from_slice(&data[4..4 + STOPS]);
        Ruler {
            is_for_picture: data[0] == FOR_PICTURE,
            alignment: data[0],
            left: data[1],
            right: data[2],
            first: data[3],
            stops,
            spacing: data[RULER - 1],
        }
    }
}

/// The pieces of a text, each with where it begins.
pub fn codes(text: &[u8]) -> impl Iterator<Item = (usize, Code<'_>)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let place = at;
        let rest = text.get(at..)?;
        let (code, len) = match rest {
            [] => return None,
            [CODE, code, ..] => match code {
                0x10..=0x1f | 0x80..=0x8f => (Code::Font(*code), 2),
                0x40..=0x5f => (Code::Style(code & 0x1f), 2),
                _ => (Code::Unknown, 2),
            },
            [b'\n', ..] => (Code::End, 1),
            [NUMBER, ..] => (Code::PageNumber, 1),
            _ => {
                let is_letter = |byte: &&u8| matches!(byte, b'\t' | b' '..=b'~' | 0xa0..);
                match rest.iter().take_while(is_letter).count() {
                    0 => (Code::Unknown, 1),
                    len => (Code::Letters(&rest[..len]), len),
                }
            }
        };
        at += len;
        Some((place, code))
    })
}

fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_be_bytes(*bytes))
}
