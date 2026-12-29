//! A file: its text, the looks of that, and the pictures.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits, Rgb};
use docmeleon_packing::mac_file;
use docmeleon_packing::mac_resources::resources;

/// How sure it is that a file is a text to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One that can only be read, which is SimpleText's own kind.
    ReadOnly,
    /// A text of any program. It may be in a format of which the files are text, such as RTF.
    Text,
}

/// What kind of text is in the wrapper of a Macintosh file. `None` if there is no wrapper, or no text in it.
pub fn kind(data: &[u8]) -> Option<Kind> {
    match &mac_file::types(data)?[0] {
        b"ttro" => Some(Kind::ReadOnly),
        b"TEXT" => Some(Kind::Text),
        _ => None,
    }
}

/// A file in its wrapper, of which only the kind is looked at; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// The text, in the sets of characters that its fonts have.
    pub text: Vec<u8>,
    /// What the text looks like: each from its place on, in the order of the text.
    pub looks: Vec<Look>,
    /// The pictures, in QuickDraw's format. The text has a hard space where each of them is.
    pub pictures: Vec<Vec<u8>>,
    /// There is a sound with the text.
    pub has_sound: bool,
    /// Something of the file is not there, or not right.
    pub is_damaged: bool,
}

/// What text looks like from a place on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Where it starts in the text.
    pub start: usize,
    /// How high its lines are, in points.
    pub height: i16,
    /// The number of the font.
    pub font: u16,
    /// Bits: bold, italic, underlined, outline, shadow, letters closer together, letters further apart.
    pub face: u8,
    /// The size in points; 0 for the usual one.
    pub size: u16,
    /// The colour of the letters.
    pub color: Rgb,
}

/// The number of the looks among the resources, that of the first picture, and that of the sound.
const LOOKS: u16 = 128;
const FIRST_PICTURE: u16 = 1000;
const SOUND: u16 = 10_000;

impl Look {
    fn new(data: &[u8; 20]) -> Look {
        let word = |at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
        Look {
            start: usize::from(word(0)) << 16 | usize::from(word(2)),
            height: word(4).cast_signed(),
            font: word(8),
            face: data[10],
            size: word(12),
            color: Rgb { red: word(14), green: word(16), blue: word(18) },
        }
    }
}

impl<'a> File<'a> {
    /// Takes a file, if it is a text in the wrapper of a Macintosh file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        kind(data).map(|_| File { data: Cow::Borrowed(data) }).ok_or(Error::NotThisFormat)
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// What is in the file.
    pub fn parts(&self, limits: &Limits) -> Result<Parts, Error> {
        self.parts_within(&mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts, Error> {
        let file = mac_file::file(&self.data, budget)?.ok_or(Error::NotThisFormat)?;
        let text = &file.data.data;
        budget.memory(text.len())?;
        // Many files say that they are a text and are something else, which shows at the start.
        let start = &text[..text.len().min(100)];
        let is_odd = |byte: &&u8| byte.is_ascii_control() && !matches!(byte, b'\t' | b'\n' | b'\r');
        if start.iter().filter(is_odd).count() > 1 + start.len() / 16 {
            return Err(Error::NotThisFormat);
        }
        let mut parts = Parts {
            text: file.data.data.into_owned(),
            is_damaged: !(file.data.is_whole && file.resources.is_whole),
            ..Parts::default()
        };
        let all = resources(&file.resources.data, budget)?;
        budget.work(all.len())?;
        for resource in &all {
            match (&resource.kind, resource.number) {
                (b"styl", LOOKS) if parts.looks.is_empty() => {
                    let (count, looks) = resource.data.split_at_checked(2).unwrap_or_default();
                    let count = count.iter().fold(0, |count, &byte| count << 8 | usize::from(byte));
                    let looks = &looks.as_chunks().0[..count.min(looks.len() / 20)];
                    budget.memory(size_of::<Look>() * looks.len())?;
                    parts.looks = looks.iter().map(Look::new).collect();
                    parts.looks.sort_by_key(|look| look.start);
                    parts.is_damaged |= looks.len() < count;
                }
                (b"snd ", SOUND) => parts.has_sound = true,
                _ => {}
            }
        }
        // The first one that is not there is the end.
        let mut pictures: Vec<_> = all.iter().filter(|resource| resource.kind == *b"PICT").collect();
        pictures.sort_by_key(|picture| picture.number);
        pictures.dedup_by_key(|picture| picture.number);
        let is_next = |(at, number): (usize, u16)| usize::from(number) == usize::from(FIRST_PICTURE) + at;
        let from = pictures.partition_point(|picture| picture.number < FIRST_PICTURE);
        for (at, picture) in pictures[from..].iter().enumerate() {
            if !is_next((at, picture.number)) {
                break;
            }
            budget.memory(size_of::<Vec<u8>>() + picture.data.len())?;
            parts.pictures.push(picture.data.to_vec());
        }
        Ok(parts)
    }
}
