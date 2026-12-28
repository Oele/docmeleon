//! From a document to a file, as Word 2000 has it: Word 97 reads that too.
//!
//! Styles are styles, and text says only what the document says of it, and what Word would make otherwise of its styles: a property
//! that is on in both the paragraph's and the character style is off there.

mod info;
mod lists;
mod pages;
mod pictures;
mod said;
mod sections;
mod story;
mod styles;
mod tables;

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Limits, Losses, Place as LossPlace, What};
use docmeleon_packing::charset;
use docmeleon_text::{CharProps, Document, StyleId};
use docmeleon_word::Lost;
use docmeleon_word::read::signs::has_signs;
use docmeleon_word::write::lists::{Counts, Numbers};
use docmeleon_word::write::text::{Names, USUAL_FONT, is_sign};

use crate::File;
use crate::file::MAIN;
use said::Said;
use story::{End, Within};
use styles::Styles;

/// Writes a document as a file, and says what was lost.
pub fn write(document: &Document, limits: &Limits) -> Result<(File<'static>, Losses), Error> {
    let mut budget = Budget::new(limits);
    let mut lost = Lost::new();
    let mut fonts = Fonts::default();
    let usual = document.default_chars.font.clone();
    fonts.number(usual.as_deref().unwrap_or(USUAL_FONT), &mut lost);
    fonts.usual = usual.filter(|font| !has_signs(font));
    let mut numbers = Numbers::new(document, lists::MOST, lists::HIGHEST);
    let styles = Styles::new(document, &mut numbers, &mut fonts, &mut lost, &mut budget)?;
    let mut writer = Writer {
        document,
        budget,
        losses: Losses::new(),
        lost,
        paragraph: 0,
        depth: 0,
        tables: 0,
        fields: 0,
        styles,
        numbers,
        fonts,
        data: Vec::new(),
        shapes: 0,
        names: Names::default(),
        part: Part::default(),
        notes: Default::default(),
        bands: Notes::default(),
        used_notes: 0,
        story: Story::default(),
        style: None,
        is_backward: false,
        last_said: None,
    };
    writer.tell_all();
    let sections = writer.sections()?;
    writer.finish(sections)
}

/// What text looks like: its style, whether it goes from right to left, and what it says itself.
type Look = (Option<StyleId>, bool, CharProps);

struct Writer<'a> {
    document: &'a Document,
    budget: Budget,
    losses: Losses,
    /// What was lost and has not been told yet.
    lost: Lost,
    /// The number of the paragraph being written.
    paragraph: u64,
    /// How deep tables and notes are in each other, only tables, and fields.
    depth: usize,
    tables: u32,
    fields: usize,
    styles: Styles,
    numbers: Numbers,
    fonts: Fonts,
    /// The stream with pictures and with what is long.
    data: Vec<u8>,
    /// How many pictures there are.
    shapes: u32,
    names: Names,
    /// The part of the text being written.
    part: Part,
    /// The footnotes and the endnotes.
    notes: [Notes; 2],
    /// Headers and footers.
    bands: Notes,
    used_notes: usize,
    story: Story<'a>,
    /// The style of the paragraph being written, and whether its lines go from right to left.
    style: Option<StyleId>,
    is_backward: bool,
    /// What was said of the last text, and what that looked like.
    last_said: Option<(Look, Rc<Said>)>,
}

/// What is known of the text being written: the main one, a header, a footer or a note.
#[derive(Debug, Default)]
struct Story<'a> {
    within: Within<'a>,
    counts: Counts,
    /// The places with names that have started, by their places in the part.
    open: Vec<(Arc<str>, usize)>,
}

/// A place in the text with a name.
#[derive(Clone, Debug, Default)]
struct Place {
    name: String,
    chars: Range<u32>,
}

/// A part of the text, with what stands at its characters.
#[derive(Debug, Default)]
struct Part {
    text: Vec<u16>,
    /// Where stretches of text end that look the same, and what is said of them.
    chars: Vec<(u32, Rc<Said>)>,
    /// Where paragraphs end, their styles, and what is said of them.
    paras: Vec<(u32, u16, Said)>,
    /// The three characters of each field, with what is said of them.
    fields: Vec<(u32, [u8; 2])>,
    places: Vec<Place>,
    /// What comes now does not belong to the last stretch, though it may look the same.
    is_apart: bool,
}

/// A part with many short texts.
#[derive(Debug, Default)]
struct Notes {
    part: Part,
    /// Where each starts.
    starts: Vec<u32>,
    /// Where each belongs in the main text, and whether it has a number.
    places: Vec<(u32, bool)>,
}

/// Names of fonts are not longer.
const LONGEST_FONT: usize = 64;
/// And both names of one, without the end of the second.
const LONGEST_FONTS: usize = 107;

/// Whether a font of signs has another sign for a letter.
fn is_letter(c: char) -> bool {
    matches!(charset::windows_west(c), Some(0x21..))
}

/// The fonts of a file.
#[derive(Debug, Default)]
struct Fonts {
    names: Vec<String>,
    known: HashMap<String, u16>,
    /// Those that have letters in the text, and those that have signs there.
    letters: HashSet<Arc<str>>,
    signs: HashSet<Arc<str>>,
    /// The font for letters whose own one has signs in their place.
    usual: Option<Arc<str>>,
}

impl Fonts {
    /// The number of a font.
    fn number(&mut self, font: &str, lost: &mut Lost) -> u16 {
        if let Some(known) = self.known.get(font) {
            return *known;
        }
        let name: String = font.chars().filter(|c| !c.is_control()).take(LONGEST_FONT).collect();
        let mut number = self.names.len();
        if number >= 0x7000 || name.is_empty() {
            lost.push((What::Font, How::Replaced));
            number = 0;
        } else {
            if name != font {
                lost.push((What::Font, How::Approximated));
            }
            self.names.push(name);
        }
        self.known.insert(font.to_owned(), number as u16);
        number as u16
    }

    /// The font that text is in in the file: another one if its own would show signs for its letters.
    fn of_letters(&mut self, text: &str, font: &Arc<str>, lost: &mut Lost) -> Arc<str> {
        if text.contains(is_sign) {
            self.signs.insert(font.clone());
        }
        if !text.contains(is_letter) {
            return font.clone();
        }
        if has_signs(font) {
            lost.push((What::Font, How::Replaced));
            return self.usual.clone().unwrap_or_else(|| USUAL_FONT.into());
        }
        if !self.letters.contains(font) {
            self.letters.insert(font.clone());
        }
        font.clone()
    }

    /// The table of them ([MS-DOC] 2.9.286).
    fn table(&self, document: &Document) -> Vec<u8> {
        let known = document.known_fonts();
        let mut out = (self.names.len() as u16).to_le_bytes().to_vec();
        out.extend([0; 2]);
        for name in &self.names {
            let is_only = self.signs.contains(&name[..]) && !self.letters.contains(&name[..]);
            let mut units: Vec<u16> = name.encode_utf16().chain([0]).collect();
            let font = known.get(name);
            // The name of the other one is in the same text.
            let mut other = 0;
            let more = font.other.iter().flat_map(|name| name.encode_utf16()).filter(|unit| *unit >= 0x20);
            let more: Vec<u16> = more.take(LONGEST_FONTS.saturating_sub(units.len())).chain([0]).collect();
            if more.len() > 1 {
                other = units.len() as u8;
                units.extend(more);
            }
            // It is of TrueType.
            let pitch = font.is_fixed.map_or(0, |is_fixed| if is_fixed { 1 } else { 2 });
            out.extend([(39 + 2 * units.len()) as u8, pitch | 0x04 | font.family.to_windows() << 4]);
            out.extend(400_u16.to_le_bytes());
            out.extend([if is_only || has_signs(name) { 2 } else { 0 }, other]);
            out.extend([0; 34]);
            out.extend(units.into_iter().flat_map(u16::to_le_bytes));
        }
        out
    }
}

/// Text with its length before it.
fn put_text(out: &mut Vec<u8>, text: &str) {
    let units: Vec<u16> = text.encode_utf16().collect();
    out.extend((units.len() as u16).to_le_bytes());
    out.extend(units.into_iter().flat_map(u16::to_le_bytes));
}

impl Writer<'_> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, LossPlace::Paragraph(self.paragraph));
    }

    /// Tells what was lost of the last properties.
    fn tell(&mut self) {
        for (what, how) in self.lost.drain(..) {
            self.losses.add(what, how, LossPlace::Paragraph(self.paragraph));
        }
    }

    /// The same of what holds for the document as a whole.
    fn tell_all(&mut self) {
        for (what, how) in self.lost.drain(..) {
            self.losses.add(what, how, LossPlace::Document);
        }
    }

    /// Puts characters in the text.
    fn put(&mut self, units: &[u16], said: &Rc<Said>) -> Result<(), Error> {
        if units.is_empty() {
            return Ok(());
        }
        // They stand here, and then in the file.
        self.budget.memory(4 * units.len())?;
        let part = &mut self.part;
        part.text.extend(units);
        let end = part.text.len() as u32;
        let is_apart = std::mem::take(&mut part.is_apart);
        match part.chars.last_mut().filter(|(_, last)| !is_apart && last == said) {
            Some(last) => last.0 = end,
            None => {
                part.chars.push((end, said.clone()));
                self.budget.memory(64)?;
            }
        }
        Ok(())
    }

    /// Ends the paragraph at the end of the text.
    fn end_said(&mut self, style: u16, said: Said) -> Result<(), Error> {
        self.budget.memory(64 + 2 * said.0.len())?;
        self.part.paras.push((self.part.text.len() as u32, style, said));
        Ok(())
    }

    /// Puts an empty paragraph where a file has to have one.
    fn put_guard(&mut self) -> Result<(), Error> {
        self.put(&[0x0d], &Rc::default())?;
        self.end_said(0, Said::default())
    }

    /// Writes all of the text. Where each section ends, and what is said of it.
    fn sections(&mut self) -> Result<Vec<(u32, Said)>, Error> {
        let document = self.document;
        // The lines between the text and the notes are as Word has them.
        self.bands.starts = vec![0; 6];
        let mut sections = Vec::new();
        let last = document.sections.len().saturating_sub(1);
        for (i, section) in document.sections.iter().enumerate() {
            self.budget.memory(256)?;
            let said = self.section(section)?;
            let blocks: Vec<_> = section.blocks.iter().collect();
            self.blocks(&blocks, if i < last { End::Section } else { End::Paragraph })?;
            sections.push((self.part.text.len() as u32, said));
        }
        if sections.is_empty() {
            self.blocks(&[], End::Paragraph)?;
            sections.push((self.part.text.len() as u32, Said::default()));
        }
        self.end_story();
        if document.notes.len() > self.used_notes {
            self.lose(What::Note, How::Dropped);
        }
        for own in document.own.iter().chain(document.sections.iter().flat_map(|section| &section.own)) {
            if own.format != crate::NAME && own.format != docmeleon_word::NAME {
                self.losses.add(What::Own, How::Dropped, LossPlace::Document);
            }
        }
        Ok(sections)
    }

    /// Puts all streams together.
    fn finish(mut self, sections: Vec<(u32, Said)>) -> Result<(File<'static>, Losses), Error> {
        let (main, table) = self.streams(&sections)?;
        self.tell_all();
        let mut streams = vec![(MAIN, main), ("1Table", table)];
        if !self.data.is_empty() {
            streams.push(("Data", self.data));
        }
        streams.push(("\u{5}SummaryInformation", info::stream(&self.document.info)));
        // The file is as long as they are together.
        self.budget.memory(streams.iter().map(|(_, data)| data.len() * 2).sum())?;
        Ok((File::from_streams(streams)?, self.losses))
    }
}
