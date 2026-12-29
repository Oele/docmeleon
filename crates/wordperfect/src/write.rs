//! From a document to a file of WordPerfect 5.1.
//!
//! What WordPerfect has no place for is left out, but not the words of the text. It has no paragraphs with properties: codes in the
//! text say what holds from there on, and an indent holds for one paragraph. The file says that WordPerfect still has to work out
//! where lines and pages end, so that the places that are estimated here are only for programs that do not.

mod held;
mod inlines;
mod pages;
mod paragraph;
mod shapes;
mod table;

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place as Where, Rgb, Unit, What};
use docmeleon_text::*;

use crate::codes::Code;
use crate::file::{File, Packet, Parts, Version};
use crate::looks;
use crate::packets;
use held::{Held, Ruler, put};
use pages::{Drawn, Layout};
use shapes::{Dress, Face};

/// The unit of all measures but those of fonts: 1/1200 inch.
const UNIT: Unit = Unit::per_inch(1200);

fn units(length: Length) -> i32 {
    length.in_units(UNIT).clamp(-0xffff, 0xffff) as i32
}

/// Writes a document as a file of WordPerfect 5.1, and says what of it is not in the file.
pub fn write(document: &Document, limits: &Limits) -> Result<(File<'static>, Losses), Error> {
    let mut budget = Budget::new(limits);
    let full = document.styles_in_full(&mut budget)?;
    let plain = Rc::new(Face::new(0, &Font::by_name(PLAIN), 600));
    let mut writer = Writer {
        document,
        budget,
        losses: Losses::new(),
        full,
        plain_font: plain.name.clone(),
        known_fonts: document.known_fonts(),
        faces: HashMap::new(),
        list: Vec::new(),
        pictures: Vec::new(),
        picture_places: HashMap::new(),
        written_notes: vec![false; document.notes.len()],
        counts: [0; 4],
        first: Held::of_program(plain.clone()),
        paper: 0,
        page: [0; 2],
        layout: None,
        later: None,
        beyond: None,
        starts_section: true,
        drawn: HashMap::new(),
        out: Out::new(Kind::Main, Held::of_program(plain), Frame::default()),
        after: Vec::new(),
        paragraph: 0,
        depth: 0,
        is_label: false,
    };
    docmeleon_text::tell_absent(
        document,
        &[Feature::Borders, Feature::SharedRoom],
        &mut writer.losses,
        &mut writer.budget,
    )?;
    let parts = writer.document()?;
    Ok((File::from_parts(&parts, Version::V51)?, writer.losses))
}

/// The font if a document says none: WordPerfect's own.
const PLAIN: &str = "Courier";

/// Which text is being written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Main,
    Band,
    Note,
    /// The text of a box.
    Box,
}

/// Between what a text stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct Frame {
    /// The left and the right edge, from the left edge of the paper.
    edges: [i32; 2],
    /// It is a column or a cell, which has no margins that a code could change.
    is_fixed: bool,
}

impl Frame {
    fn width(&self) -> i32 {
        self.edges[1] - self.edges[0]
    }
}

/// What has to end what is written, once it is known what comes after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Line,
    Column,
    Page,
}

/// The text that is being written.
struct Out {
    kind: Kind,
    text: Vec<u8>,
    now: Held,
    /// Something else that may hold too: WordPerfect may take back at the end of a cell what codes in it said, or not.
    also: Option<Held>,
    /// The attributes that are on, in the order in which they were put on.
    attributes: Vec<u8>,
    end: Option<End>,
    frame: Frame,
    in_cell: bool,
    has_columns: bool,
    /// The paragraphs are kept on one page.
    is_held: bool,
    /// The table that is being written is on one page with what comes after it.
    goes_on: bool,
    /// Nothing is in the last line.
    is_empty_line: bool,
    /// The room above the next paragraph is there already, below the last one.
    has_room: bool,
    /// That ends with the last paragraph, or starts with the next table.
    ends_block: bool,
    starts_block: bool,
    /// Nothing is on this page yet.
    is_fresh: bool,
    /// How high it is, about.
    height: i32,
}

impl Out {
    fn new(kind: Kind, now: Held, frame: Frame) -> Out {
        Out {
            kind,
            text: Vec::new(),
            now,
            also: None,
            attributes: Vec::new(),
            end: None,
            frame,
            in_cell: false,
            has_columns: false,
            is_held: false,
            goes_on: false,
            is_empty_line: false,
            has_room: false,
            ends_block: false,
            starts_block: false,
            is_fresh: true,
            height: 0,
        }
    }

    fn put(&mut self, code: &Code<'_>) {
        put(code, &mut self.text);
    }

    /// It is the text of the pages itself, and not in a table.
    fn is_main(&self) -> bool {
        self.kind == Kind::Main && !self.in_cell
    }

    /// Ends the last paragraph.
    fn flush(&mut self) {
        let end = self.end.take();
        if end == Some(End::Line) {
            self.text.push(0x0a);
        }
        let ends_block = std::mem::take(&mut self.ends_block);
        let is_empty_line = std::mem::take(&mut self.is_empty_line);
        if is_empty_line && end == Some(End::Page) && self.has_columns {
            // Else it is not a line, but where the columns end.
            self.text.push(0x0a);
        }
        // A line with nothing in it is the end of the page itself.
        let is_after = is_empty_line && end == Some(End::Page) && !self.has_columns;
        if ends_block && !is_after {
            self.end_block();
        }
        match end {
            None | Some(End::Line) => {}
            Some(End::Page) => {
                // In columns this code starts a new column.
                if self.has_columns {
                    self.text.extend([0x88, 0x0c, 0x87]);
                } else {
                    self.text.push(0x0c);
                }
                if ends_block && is_after {
                    self.end_block();
                }
                self.is_fresh = true;
            }
            Some(End::Column) => {
                self.text.push(0x0c);
                self.is_fresh |= !self.has_columns;
            }
        }
    }

    /// What comes next need not be on the same page.
    fn end_block(&mut self) {
        // In columns this has another number.
        let how = if self.has_columns { 3 } else { 1 };
        self.put(&Code::Fixed(0xc5, &[how, 0, 0]));
    }

    /// The next text is on a new page or in a new column.
    fn end_with(&mut self, end: End) {
        if self.end != Some(End::Line) {
            self.flush();
        }
        self.end = Some(end);
    }

    /// Takes the attributes off that are not among these bits, and those that were put on after them.
    fn attributes_off(&mut self, keep: u16) {
        let is_kept = |number: &u8| keep & 1 << number != 0;
        let from =
            self.attributes.iter().position(|number| !is_kept(number)).unwrap_or(self.attributes.len());
        for number in self.attributes.drain(from..).rev() {
            put(&Code::Fixed(0xc4, &[number]), &mut self.text);
        }
    }

    /// Changes how characters look from here on.
    fn wear(&mut self, dress: &Dress) {
        self.attributes_off(dress.attributes);
        let to = Held {
            face: dress.face.clone(),
            color: dress.color,
            language: dress.language.or(self.now.language),
            underlines: dress.underlines.unwrap_or(self.now.underlines),
            ..self.now.clone()
        };
        self.now.put_characters(&to, self.also.as_ref(), &mut self.text);
        if let Some(also) = &mut self.also {
            also.take_characters(&to);
        }
        self.now = to;
        for number in (0..16).filter(|number| dress.attributes & 1 << number != 0) {
            if !self.attributes.contains(&number) {
                self.attributes.push(number);
                self.put(&Code::Fixed(0xc3, &[number]));
            }
        }
    }

    /// Changes how paragraphs stand from here on.
    fn stand(&mut self, to: Held) {
        self.now.put_paragraph(&to, self.also.as_ref(), &mut self.text);
        if let Some(also) = &mut self.also {
            also.take_paragraph(&to);
        }
        self.now = to;
    }
}

struct Writer<'a> {
    document: &'a Document,
    budget: Budget,
    losses: Losses,
    /// What each style comes to, without the document's defaults.
    full: Vec<(CharProps, ParaProps)>,
    plain_font: Arc<str>,
    known_fonts: KnownFonts<'a>,
    faces: HashMap<(Arc<str>, u16), Rc<Face>>,
    /// The fonts of the file, of which the first is that of the text before a code says another.
    list: Vec<Rc<Face>>,
    pictures: Vec<Arc<[u8]>>,
    picture_places: HashMap<u32, u16>,
    written_notes: Vec<bool>,
    /// How many footnotes, endnotes, boxes and tables there are so far.
    counts: [u16; 4],
    /// What holds before the text starts, and where notes and headers start with.
    first: Held,
    /// How wide the paper is, and between what the text of its pages stands.
    paper: i32,
    page: [i32; 2],
    /// What codes said of the pages so far, and what they have to say from the second page of the section on.
    layout: Option<Layout>,
    later: Option<Layout>,
    /// What comes after the last block of the section, if that is on the same page.
    beyond: Option<&'a Block>,
    /// Nothing of the section is written yet.
    starts_section: bool,
    /// The texts of headers and footers.
    drawn: HashMap<Drawn, (Rc<Vec<u8>>, i32)>,
    out: Out,
    /// Notes that come after the paragraph being written, where WordPerfect has none.
    after: Vec<&'a [Block]>,
    paragraph: u64,
    depth: usize,
    /// It is the number or the sign before an item of a list that is being written.
    is_label: bool,
}

impl<'a> Writer<'a> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    fn lose_all(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Document);
    }

    fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)
    }

    fn document(&mut self) -> Result<Parts<'static>, Error> {
        let document = self.document;
        self.left_out();
        self.set_up();
        let first = self.first.clone();
        let mut codes = Vec::new();
        first.put_paragraph(&first, Some(&nothing_like(&first)), &mut codes);
        first.put_characters(&first, Some(&nothing_like(&first)), &mut codes);
        // What a user has set otherwise than WordPerfect had it is not known, so the text says that too.
        self.out.also = Some(Held::of_program(first.face.clone()));
        self.out.now = first.clone();
        self.out.now.put_face(&first.face, &mut self.out.text);

        self.sections(&document.sections)?;
        self.out.attributes_off(0);
        // The last line has no hard return, but where columns end one without anything is no line.
        self.out.end = None;
        let ends_columns = self.out.has_columns && self.out.is_empty_line;
        if ends_columns {
            self.out.text.push(0x0a);
        }
        self.out.flush();
        if ends_columns {
            self.out.text.push(0x88);
        }
        if self.written_notes.contains(&false) {
            self.lose_all(What::Note, How::Dropped);
        }
        let mut packets = Vec::new();
        let mut packet = |kind: u16, data: Vec<u8>| packets.push(Packet { kind, data: Cow::Owned(data) });
        if let Some(summary) = self.summary() {
            packet(packets::SUMMARY, summary);
        }
        // The text has to be formatted; the quality of printing; what marks changed text; how wide letters are on the screen.
        packet(6, vec![0x08, 0x33, 0x7c, 0, 0x78, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let (names, fonts) = self.fonts();
        packet(packets::FONT_NAMES, names);
        packet(packets::FONTS, fonts);
        // No printer that WordPerfect would know, but the font that the document starts with.
        let mut printer = vec![0; 50];
        printer.extend(first.face.describe());
        printer.resize(87, 0);
        printer.extend(first.face.size.to_le_bytes());
        printer.push(first.face.flags());
        packet(packets::PRINTER, printer);
        packet(packets::FIRST_CODES, codes);
        self.budget.memory(self.pictures.iter().map(|data| data.len()).sum())?;
        let pictures =
            self.pictures.iter().map(|data| Cow::Owned(data[crate::WPG_HEAD.len()..].to_vec())).collect();
        let text = Cow::Owned(std::mem::take(&mut self.out.text));
        Ok(Parts { packets, pictures, text, damaged: 0 })
    }

    /// Counts what is of the document as a whole and has no place in the file.
    fn left_out(&mut self) {
        let document = self.document;
        if document.mirrored_margins {
            self.lose_all(What::Section, How::Dropped);
        }
        let of_sections = document.sections.iter().flat_map(|section| &section.own);
        let of_styles = document.styles.iter().flat_map(|style| &style.own);
        for own in document.own.iter().chain(of_sections).chain(of_styles) {
            if own.format != crate::NAME {
                self.lose_all(What::Own, How::Dropped);
            }
        }
        // They hang on what the text looks like now.
        for _ in &document.styles {
            self.lose_all(What::Style, How::Replaced);
        }
    }

    /// Works out what holds before the text starts: how most of its paragraphs are.
    fn set_up(&mut self) {
        let document = self.document;
        let mut counts = vec![0usize; self.full.len() + 1];
        for block in document.sections.iter().flat_map(|section| &section.blocks) {
            if let Block::Paragraph(p) = block {
                let at = p.style.map_or(self.full.len(), |id| (id.0 as usize).min(self.full.len()));
                counts[at] += 1;
            }
        }
        let most = (0..counts.len()).rev().max_by_key(|&at| counts[at]).unwrap_or(0);
        let (chars, paras) = self.full.get(most).cloned().unwrap_or_default();
        let chars = chars.over(&document.default_chars);
        let paras = paras.over(&document.default_paras);
        let dress = self.dress(&chars, false);
        let nothing = Section::default();
        let section = document.sections.first().unwrap_or(&nothing);
        self.set_page(section);
        let gap = [paras.above, paras.below].into_iter().flatten().map(units).sum();
        let (spacing, height) = self.spacing(&paras, dress.face.height());
        self.first = Held {
            color: dress.color,
            language: dress.language,
            underlines: shapes::ALL,
            margins: [self.page[0], self.paper - self.page[1]],
            alignment: paragraph::alignment(paras.alignment.unwrap_or_default()),
            spacing,
            height,
            leading: held::word(gap),
            no_lone_lines: paras.widow_control == Some(true),
            ruler: Rc::new(Ruler::every(self.default_tab(), self.page)),
            ..Held::of_program(dress.face)
        };
    }

    /// How far tab stops are apart after a paragraph's own ones, or 0 for none.
    fn default_tab(&self) -> i32 {
        self.document.default_tab.map_or(held::HALF_INCH, units).max(0)
    }

    /// The names of the fonts, and the fonts.
    fn fonts(&self) -> (Vec<u8>, Vec<u8>) {
        let (mut names, mut fonts) = (Vec::new(), Vec::new());
        let mut places: HashMap<&str, u16> = HashMap::new();
        for face in &self.list {
            let place = *places.entry(&face.name).or_insert_with(|| {
                let place = names.len() as u16;
                let is_plain = |c: &char| matches!(c, ' '..='~');
                names.extend(face.name.chars().map(|c| if is_plain(&c) { c as u8 } else { b'?' }).take(200));
                names.push(0);
                place
            });
            // What is not said here WordPerfect takes from its printer.
            let mut font = vec![0; 18];
            font.extend(place.to_le_bytes());
            font.push(1);
            font.extend(face.check().to_le_bytes());
            font.extend(face.describe());
            font.extend(face.size.to_le_bytes());
            font.push(face.flags());
            // No other fonts for attributes, characters and paper that lies on its side.
            font.resize(86, 0xff);
            fonts.extend(font);
        }
        (names, fonts)
    }

    /// What the document says of itself: texts that each end with a zero, of which some have to be as long as they can be.
    fn summary(&mut self) -> Option<Vec<u8>> {
        let info = &self.document.info;
        let Info { title, subject, author, keywords, comment } = info;
        if [title, subject, author, keywords, comment].into_iter().all(Option::is_none) {
            return None;
        }
        let mut data = vec![b' '; 25];
        data.push(0);
        let nothing = None;
        let texts = [
            (title, 68, true),
            (&nothing, 20, true),
            (subject, 160, false),
            (author, 60, false),
            // Who typed it.
            (&nothing, 60, false),
            (comment, 780, false),
            // An account.
            (&nothing, 160, false),
            (keywords, 160, false),
        ];
        for (i, (text, most, is_filled)) in texts.into_iter().enumerate() {
            let start = data.len();
            for (mut code, mut is_so) in inlines::codes_of(text.as_deref().unwrap_or_default()) {
                if code.is_empty() {
                    // The end of a line.
                    (code, is_so) = (vec![0x0a], true);
                }
                if data.len() - start + code.len() > most {
                    self.losses.add(What::Info, How::Approximated, Where::Document);
                    break;
                }
                if !is_so {
                    self.losses.add(What::Character, How::Replaced, Where::Document);
                }
                data.extend(code);
            }
            if is_filled {
                data.resize(start + most, b' ');
            }
            // Only the name has no zero after it.
            if i > 0 {
                data.push(0);
            }
        }
        // It is a summary as WordPerfect 5.1 has it, and does not say when it was made.
        data.push(0xff);
        data.extend([0; 10]);
        data.push(0xff);
        Some(data)
    }
}

/// Something that has all otherwise, so that all codes are put.
fn nothing_like(held: &Held) -> Held {
    let face = Face { size: held.face.size.wrapping_add(1), ..(*held.face).clone() };
    Held {
        face: Rc::new(face),
        color: Rgb { red: held.color.red ^ 1, ..held.color },
        language: held.language.map(|language| [language[0] ^ 1, language[1]]),
        underlines: held.underlines ^ 1,
        margins: held.margins.map(|margin| margin + 1),
        alignment: held.alignment ^ 1,
        spacing: held.spacing ^ 1,
        height: held.height ^ 1,
        leading: held.leading ^ 1,
        no_lone_lines: !held.no_lone_lines,
        ruler: Rc::new(Ruler { stops: Vec::new(), margin: Some(-1) }),
    }
}
