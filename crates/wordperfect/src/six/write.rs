//! From a document to a file of WordPerfect 6 and later.
//!
//! What WordPerfect has no place for is left out, but not the words of the text. Codes in the text say what holds from there on. Texts
//! that stand by themselves, such as notes and headers, are packets that a code names, and so are fonts and lines. Where lines and
//! pages end is not in the file: the program works that out.

mod held;
mod inlines;
mod pages;
mod paragraph;
mod shapes;
mod store;
mod table;

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place as Where, Unit, What};
use docmeleon_text::*;

use super::file::{File, HAS_CHILDREN, Packet, Parts};
use super::packets;
use held::{Held, Ruler, put, put_with};
use pages::{Drawn, Layout};
use shapes::{Dress, Face};
use store::{IS_IN_USE, Store};

/// The unit of all measures but those of fonts: 1/1200 inch.
const UNIT: Unit = Unit::per_inch(1200);

fn units(length: Length) -> i32 {
    length.in_units(UNIT).clamp(-0xffff, 0xffff) as i32
}

/// Writes a document as a file that WordPerfect 6 and later can open, and says what of it is not in the file.
pub fn write(document: &Document, limits: &Limits) -> Result<(File<'static>, Losses), Error> {
    let mut budget = Budget::new(limits);
    let full = document.styles_in_full(&mut budget)?;
    // The first packet is the font that the text starts with, so that this one comes later.
    let plain = Rc::new(Face::new(&Font::by_name(PLAIN), 1, 600));
    let mut writer = Writer {
        document,
        budget,
        losses: Losses::new(),
        full,
        plain_font: plain.name.clone(),
        known_fonts: document.known_fonts(),
        store: Store::default(),
        faces: HashMap::new(),
        picture_places: HashMap::new(),
        written_notes: vec![false; document.notes.len()],
        counts: [0; 2],
        tables: 0,
        first: Held::of_program(plain.clone()),
        codes: Vec::new(),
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
    let has = [
        Feature::Borders,
        Feature::Hyphenation,
        Feature::Bookmarks,
        Feature::UnevenColumns,
        Feature::PageNumbers,
        Feature::PageAlign,
        Feature::NoteNumbers,
        Feature::SharedRoom,
    ];
    docmeleon_text::tell_absent(document, &has, &mut writer.losses, &mut writer.budget)?;
    let parts = writer.document()?;
    Ok((File::from_parts(&parts)?, writer.losses))
}

/// The font if a document says none: WordPerfect's own.
const PLAIN: &str = "Times New Roman";

/// Which text is being written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Main,
    Header,
    Footer,
    Footnote,
    Endnote,
    /// That in a box in a cell, which is a table.
    Box,
}

impl Kind {
    /// The number of WordPerfect's own style for such a text.
    fn style(self) -> u8 {
        match self {
            Kind::Main => 33,
            Kind::Box => 34,
            Kind::Footnote => 36,
            Kind::Endnote => 37,
            Kind::Header => 39,
            Kind::Footer => 41,
        }
    }

    fn is_note(self) -> bool {
        matches!(self, Kind::Footnote | Kind::Endnote)
    }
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

/// What a line comes after. The last one of a text, without anything in it, is no line after a code for columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
    /// A hard return, a break or the start.
    Line,
    Table,
    /// The start or the end of columns.
    Columns,
}

/// The codes for these.
const HARD_RETURN: u8 = 0xcc;
const COLUMN_BREAK: u8 = 0xc9;
const PAGE_BREAK: u8 = 0xc7;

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
    /// What the last line comes after, and whether there is none yet after a table.
    after: After,
    is_after_table: bool,
    /// The room above the next paragraph is there already, below the last one.
    has_room: bool,
    /// That ends with the last paragraph, or starts with the next table.
    ends_block: bool,
    starts_block: bool,
    /// Nothing is on this page yet.
    is_fresh: bool,
    /// There is more in the text than one line without anything.
    shows: bool,
    /// It is in a link.
    in_link: bool,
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
            after: After::Line,
            is_after_table: false,
            has_room: false,
            ends_block: false,
            starts_block: false,
            is_fresh: true,
            shows: false,
            in_link: false,
        }
    }

    /// It is the text of the pages itself, and not in a table.
    fn is_main(&self) -> bool {
        self.kind == Kind::Main && !self.in_cell
    }

    /// Ends the last paragraph.
    fn flush(&mut self) {
        let end = self.end.take();
        if end == Some(End::Line) {
            self.text.push(HARD_RETURN);
        }
        let ends_block = std::mem::take(&mut self.ends_block);
        let is_break = matches!(end, Some(End::Page | End::Column));
        // A line with nothing in it is the end of the page itself.
        let is_after = std::mem::take(&mut self.is_empty_line) && is_break;
        if end.is_some() {
            self.after = After::Line;
        }
        if ends_block && !is_after {
            self.end_block();
        }
        match end {
            None | Some(End::Line) => {}
            Some(End::Page) => {
                self.text.push(PAGE_BREAK);
                self.is_fresh = true;
            }
            Some(End::Column) => {
                self.text.push(COLUMN_BREAK);
                self.is_fresh |= !self.has_columns;
            }
        }
        if ends_block && is_after {
            self.end_block();
        }
    }

    /// What comes next is on the same page as what comes after it, or need not be.
    fn start_block(&mut self) {
        put_with(1, 0xd4, 0x26, &[], &[0, 0], &[], &mut self.text);
    }

    fn end_block(&mut self) {
        put_with(1, 0xd4, 0x27, &[], &[0, 0], &[], &mut self.text);
    }

    /// The next text is on a new page or in a new column.
    fn end_with(&mut self, end: End) {
        if self.end != Some(End::Line) {
            self.flush();
        }
        self.end = Some(end);
    }

    /// Takes the attributes off that are not among these bits.
    fn attributes_off(&mut self, keep: u16) {
        let text = &mut self.text;
        self.attributes.retain(|&number| {
            let is_kept = keep & 1 << number != 0;
            if !is_kept {
                text.extend([0xf3, number, 0xf3]);
            }
            is_kept
        });
    }

    /// Changes how characters look from here on.
    fn wear(&mut self, dress: &Dress) {
        self.attributes_off(dress.attributes);
        let to = Held {
            face: dress.face.clone(),
            color: dress.color,
            background: dress.background,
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
                self.text.extend([0xf2, number, 0xf2]);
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
    store: Store,
    faces: HashMap<(Arc<str>, u16), Rc<Face>>,
    /// The packets with the pictures that are in the file already.
    picture_places: HashMap<u32, u16>,
    written_notes: Vec<bool>,
    /// How many footnotes and endnotes there are so far.
    counts: [u32; 2],
    tables: u16,
    /// What holds before the text starts, and where notes and headers start with, and the codes for that.
    first: Held,
    codes: Vec<u8>,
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
    /// The packets with the texts of headers and footers, or 0 where they show nothing.
    drawn: HashMap<Drawn, u16>,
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
        self.out.now = self.first.clone();
        self.start_text();
        self.numbers();
        self.sections(&document.sections)?;
        self.out.attributes_off(0);
        if self.out.is_after_table {
            self.plain_line();
        } else if self.out.is_empty_line && self.out.after == After::Columns {
            self.out.text.push(HARD_RETURN);
        }
        // The last line has no hard return.
        self.out.end = None;
        self.out.flush();
        if self.written_notes.contains(&false) {
            self.lose_all(What::Note, How::Dropped);
        }
        self.summary();
        let text = std::mem::take(&mut self.out.text);
        let packets = std::mem::take(&mut self.store).finish(&text, &mut self.budget)?;
        Ok(Parts { packets, text: Cow::Owned(text), damaged: 0 })
    }

    /// The line after a table, which is there though nothing says how it stands, is like the others.
    fn plain_line(&mut self) {
        let Held { face, color, background, language, underlines, .. } = self.out.now.clone();
        let plain = Held { face, color, background, language, underlines, ..self.first.clone() };
        let margins = [self.page[0], self.paper - self.page[1]];
        self.out.stand(Held { margins, ..plain });
    }

    /// The next text is on a new page or in a new column.
    fn end_with(&mut self, end: End) {
        if self.out.is_after_table {
            self.plain_line();
        }
        self.out.end_with(end);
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

    /// Works out what holds before the text starts, which is how most of its paragraphs are, and makes the packets that every file
    /// starts with.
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
        let [spacing, height, least] = paragraph::spacing(&paras);
        let height = [height as u16, least as u16];
        let first = Held {
            color: dress.color,
            language: dress.language,
            underlines: shapes::ALL,
            margins: [self.page[0], self.paper - self.page[1]],
            alignment: paragraph::alignment(paras.alignment.unwrap_or_default()),
            spacing,
            height,
            below: paragraph::below(gap, paragraph::line_height(&dress.face, height[0])),
            no_lone_lines: paras.widow_control == Some(true),
            ruler: Rc::new(Ruler::every(self.default_tab(), self.page[1] - self.page[0])),
            ..Held::of_program(dress.face)
        };
        // All that is not said is as the program has it of itself.
        let program = Held::of_program(first.face.clone());
        program.put_paragraph(&first, None, &mut self.codes);
        program.put_characters(&first, None, &mut self.codes);
        let font = with_words(&[1, first.face.packet, first.face.size]);
        self.store.add(Packet {
            kind: packets::INITIAL_FONT,
            flags: HAS_CHILDREN | IS_IN_USE,
            data: Cow::Owned(font),
            ..Packet::default()
        });
        self.store.style(Kind::Main.style(), &self.codes);
        // A time that every file has which is made from nothing.
        self.store.once(packets::TIME, IS_IN_USE, vec![0x50, 0xa5, 0x4e, 0x25, 0, 0, 0, 0, 0, 0, 8, 0]);
        self.first = first;
    }

    /// Puts what every text starts with: the style for its kind, whose codes stand here too.
    fn start_text(&mut self) {
        let style = self.out.kind.style();
        let packet = self.store.style(style, &self.codes);
        let text = &mut self.out.text;
        put_with(3, 0xdd, 0x0a, &[packet], &[2, 0, style], &[], text);
        text.extend(&self.codes);
        put_with(3, 0xdd, 0x0b, &[], &[], &[4], text);
    }

    /// How notes are counted, if that is not as the program does it.
    fn numbers(&mut self) {
        let Document { footnotes, endnotes, notes, .. } = self.document;
        for (which, kind, numbers) in [(7, NoteKind::Footnote, footnotes), (8, NoteKind::Endnote, endnotes)] {
            if notes.iter().all(|note| note.kind != kind) {
                continue;
            }
            let text = &mut self.out.text;
            if numbers.start != 1 {
                let [low, high] = (numbers.start.min(0x7fff) as u16).to_le_bytes();
                put(0xd8, which, &[], &[1, 0, low, high], &[], text);
            }
            let number = pages::number_kind(numbers.kind);
            if number != 0 {
                put(0xd9, which, &[], &[0, number], &[], text);
            }
            match numbers.again {
                NumbersAgain::Page if kind == NoteKind::Footnote => put(0xd1, 0x0b, &[], &[1], &[0], text),
                NumbersAgain::Never => {}
                _ => self.lose_all(What::Note, How::Approximated),
            }
        }
    }

    /// How far tab stops are apart after a paragraph's own ones, or 0 for none.
    fn default_tab(&self) -> i32 {
        self.document.default_tab.map_or(held::HALF_INCH, units).max(0)
    }

    /// What the document says of itself.
    fn summary(&mut self) {
        let Info { title, subject, author, keywords, comment } = &self.document.info;
        let texts = [
            (packets::NAME, title),
            (packets::AUTHOR, author),
            (packets::SUBJECT, subject),
            (packets::KEYWORDS, keywords),
            (packets::COMMENTS, comment),
        ];
        let mut data = Vec::new();
        for (field, text) in texts {
            let Some(text) = text else { continue };
            let (words, is_so) = inlines::word_string(text);
            if !is_so {
                self.losses.add(What::Character, How::Replaced, Where::Document);
            }
            // The length of all of it, which field it is, that it is a text, no name of its own, and the text.
            let len = 6 + 2 + words.len() + 2;
            let Ok(len) = u16::try_from(len) else {
                self.losses.add(What::Info, How::Dropped, Where::Document);
                continue;
            };
            data.extend(with_words(&[len, field, 1, 0]));
            data.extend(words);
            data.extend([0, 0]);
        }
        if !data.is_empty() {
            self.store.once(packets::SUMMARY, IS_IN_USE, data);
        }
    }
}

fn with_words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}
