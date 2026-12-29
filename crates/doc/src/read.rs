//! From a file to a document.

mod info;
mod lists;
mod old_lists;
mod old_pictures;
mod paragraphs;
mod pictures;
pub(crate) mod properties;
mod sections;
mod story;
mod styles;
mod tables;
mod text;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Limits, Losses, Place, What};
use docmeleon_packing::charset;
use docmeleon_text::{Bookmark, Document, Font, NoteKind, Section};
use docmeleon_word::Lost;
use docmeleon_word::read::room::settle;

use crate::File;
use crate::bytes::{part, short, wide, word};
use crate::fib::{Part, table};
use crate::records::{Places, Records, has_number, rectangle};
use lists::{Counts, Lists};
use pictures::Pictures;
use properties::Fonts;
use story::At;
use styles::Sheet;
use text::Text;

pub(crate) use lists::BULLET;

/// Reads a file into a document, and says what was lost.
pub fn read(file: &File, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let records = Records::read(file.data(), &mut budget)?;
    let mut reader = Reader::new(&records, budget)?;
    reader.body()?;
    settle(&mut reader.document, &mut reader.budget, &mut |_, _| {})?;
    Ok((reader.document, reader.losses))
}

/// A note by its place in the text.
#[derive(Clone, Debug)]
struct NoteAt {
    kind: NoteKind,
    /// Its text.
    chars: Range<u32>,
    has_number: bool,
}

/// A drawing by its place in the text.
#[derive(Clone, Copy, Debug)]
struct ShapeAt {
    id: u32,
    /// Its width and height, in twips.
    size: [i64; 2],
}

struct Reader<'r> {
    records: &'r Records<'r>,
    budget: Budget,
    losses: Losses,
    /// What the last changes said that is lost, and has not been told yet.
    lost: Lost,
    document: Document,
    fonts: Fonts,
    sheet: Sheet,
    lists: Lists,
    pictures: Pictures,
    text: Text,
    /// The notes, drawings and ends of places with names, each at its character.
    notes: HashMap<u32, NoteAt>,
    /// The places of notes that have a mark of their own.
    marked: BTreeSet<u32>,
    shapes: HashMap<u32, ShapeAt>,
    places: BTreeMap<u32, Vec<Bookmark>>,
    /// The texts of text boxes, by the numbers of their shapes.
    boxes: HashMap<u32, Range<u32>>,
    /// The numbers of the fields that start at characters: which one it is, in whatever language the instruction is.
    fields: HashMap<u32, u8>,
    /// How many paragraphs have ended.
    count: u64,
    at: At,
    /// How far the lists have come in the main text.
    main_counts: Counts,
}

impl<'r> Reader<'r> {
    fn new(records: &'r Records<'r>, mut budget: Budget) -> Result<Reader<'r>, Error> {
        let fonts = Fonts::new(records);
        budget.memory(records.fonts.len() * size_of::<Font>())?;
        let mut document = Document { fonts: fonts.known(records), ..Document::default() };
        let mut lost = Lost::new();
        let mut lists = Lists::read(records, &fonts, &mut lost, &mut budget)?;
        let sheet = Sheet::read(records, &fonts, &mut lists, &mut document, &mut lost, &mut budget)?;
        let pictures = Pictures::new(records, &mut budget)?;
        let text = Text::new(records, &mut budget)?;
        document.info =
            if records.fib.is_of_mac() { records.info.clone() } else { info::read(&records.summary) };
        let mut reader = Reader {
            records,
            budget,
            losses: Losses::new(),
            lost,
            document,
            fonts,
            sheet,
            lists,
            pictures,
            text,
            notes: HashMap::new(),
            marked: BTreeSet::new(),
            shapes: HashMap::new(),
            places: BTreeMap::new(),
            boxes: HashMap::new(),
            fields: HashMap::new(),
            count: 0,
            at: At::default(),
            main_counts: Counts::default(),
        };
        for (what, how) in std::mem::take(&mut reader.lost) {
            reader.losses.add(what, how, Place::Document);
        }
        if records.fib.is_of_mac() && records.fonts.iter().any(|font| font.name.is_empty()) {
            // Before Word 5 a file says only the number that a font had on its own computer.
            reader.losses.add(What::Font, How::Approximated, Place::Document);
        }
        if records.is_damaged {
            reader.losses.add(What::Damage, How::Dropped, Place::Document);
        }
        reader.settings();
        reader.find_notes()?;
        reader.find_shapes()?;
        reader.find_places()?;
        reader.find_fields()?;
        Ok(reader)
    }

    /// Counts something as lost, at the paragraph that is being read.
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.count));
    }

    /// Tells what the last changes said that is lost.
    fn tell(&mut self) {
        for (what, how) in self.lost.drain(..) {
            self.losses.add(what, how, Place::Paragraph(self.count));
        }
    }

    fn find_notes(&mut self) -> Result<(), Error> {
        for (kind, part, places, texts) in [
            (NoteKind::Footnote, Part::Footnotes, table::FOOTNOTES, table::FOOTNOTE_TEXTS),
            (NoteKind::Endnote, Part::Endnotes, table::ENDNOTES, table::ENDNOTE_TEXTS),
        ] {
            let places = Places::new(self.records.table(places), 2);
            let texts = Places::new(self.records.table(texts), 0);
            let (start, end) = self.records.fib.part(part);
            self.budget.memory(places.len * 2 * size_of::<NoteAt>())?;
            for k in 0..places.len.min(texts.len) {
                let [from, to] = [k, k + 1].map(|k| start.saturating_add(texts.start(k)).min(end));
                let note = NoteAt { kind, chars: from..to.max(from), has_number: has_number(places.item(k)) };
                if !note.has_number {
                    self.marked.insert(places.start(k));
                }
                self.notes.entry(places.start(k)).or_insert(note);
            }
        }
        Ok(())
    }

    fn find_shapes(&mut self) -> Result<(), Error> {
        if self.records.fib.is_old() {
            return self.find_old_drawings();
        }
        for (part, shapes, of_text, boxes) in [
            (Part::Main, table::SHAPES, Part::Boxes, table::BOXES),
            (Part::Bands, table::SHAPES_IN_BANDS, Part::BoxesInBands, table::BOXES_IN_BANDS),
        ] {
            let places = Places::new(self.records.table(shapes), 26);
            let texts = Places::new(self.records.table(boxes), 22);
            let start = self.records.fib.part(part).0;
            self.budget.memory((places.len + texts.len) * 2 * size_of::<ShapeAt>())?;
            for k in 0..places.len {
                let item = places.item(k);
                let id = crate::bytes::long(item, 0).unwrap_or(0);
                let sides = rectangle(item).unwrap_or_default();
                let size = [sides[2] - sides[0], sides[3] - sides[1]];
                self.shapes.insert(start.saturating_add(places.start(k)), ShapeAt { id, size });
            }
            let (start, end) = self.records.fib.part(of_text);
            for k in 0..texts.len {
                let item = texts.item(k);
                // One that is kept for a new text box has none; the last one always is.
                if word(item, 8) != Some(0) || k + 1 == texts.len {
                    continue;
                }
                let [from, to] = [k, k + 1].map(|k| start.saturating_add(texts.start(k)).min(end));
                if let Some(id) = crate::bytes::long(item, 14)
                    && from < to
                {
                    self.boxes.insert(id, from..to);
                }
            }
        }
        Ok(())
    }

    /// The drawings of Word 6 and 95: each says only how many boxes with text there are in it, and the texts come in the order of the
    /// drawings, and of the boxes in them.
    fn find_old_drawings(&mut self) -> Result<(), Error> {
        for (part, drawings, of_text, boxes) in [
            (Part::Main, table::OLD_DRAWINGS, Part::Boxes, table::BOXES),
            (Part::Bands, table::OLD_DRAWINGS_IN_BANDS, Part::BoxesInBands, table::BOXES_IN_BANDS),
        ] {
            let places = Places::new(self.records.table(drawings), 6);
            let texts = Places::new(self.records.table(boxes), 0);
            let start = self.records.fib.part(part).0;
            let (first, end) = self.records.fib.part(of_text);
            self.budget.memory(places.len * 2 * size_of::<(ShapeAt, Range<u32>)>())?;
            // The last text is none: it has only the end of the last paragraph.
            let (mut next, last) = (0, texts.len.saturating_sub(1));
            for k in 0..places.len {
                // They have no numbers. The texts of one stand behind each other, and so they are one here.
                let id = start.saturating_add(places.start(k));
                self.shapes.insert(id, ShapeAt { id, size: [0; 2] });
                let count = usize::from(word(places.item(k), 4).unwrap_or(0));
                let after = (next + count).min(last);
                let [from, to] = [next, after].map(|k| first.saturating_add(texts.start(k)).min(end));
                next = after;
                if from < to {
                    self.boxes.insert(id, from..to);
                }
            }
        }
        Ok(())
    }

    /// Finds where places with names start and end.
    fn find_places(&mut self) -> Result<(), Error> {
        let names = self.records.table(table::PLACE_NAMES);
        let starts = Places::new(self.records.table(table::PLACE_STARTS), 4);
        let ends = Places::new(self.records.table(table::PLACE_ENDS), 0);
        // Names in UTF-16 say so, with two bytes of ones before how many there are.
        let is_wide = word(names, 0) == Some(0xffff);
        let count = usize::from(word(names, if is_wide { 2 } else { 0 }).unwrap_or(0));
        let extra = usize::from(word(names, if is_wide { 4 } else { 2 }).unwrap_or(0));
        let mut at = if is_wide { 6 } else { 4 };
        self.budget.work(names.len())?;
        for k in 0..count.min(starts.len) {
            let name = if is_wide {
                let Some(len) = word(names, at).map(usize::from) else { break };
                at += 2 + 2 * len + extra;
                wide(names, at - 2 * len - extra, len)
            } else {
                let Some(len) = names.get(at).copied().map(usize::from) else { break };
                at += 1 + len + extra;
                charset::decode(1252, part(names, at - len - extra, len)).into_owned()
            };
            if matches!(name.as_str(), "" | "_GoBack") {
                continue;
            }
            self.budget.memory(name.len() + 2 * size_of::<Bookmark>() + 64)?;
            let end = short(starts.item(k), 0).and_then(|end| usize::try_from(end).ok());
            let start = starts.start(k);
            let Some(end) = end.filter(|&end| end < ends.len.max(1)).map(|end| ends.start(end)) else {
                continue;
            };
            let name: Arc<str> = name.into();
            // At one character what ends there ends first, but for a place with nothing in it.
            let of_end = self.places.entry(end.max(start)).or_default();
            if end > start {
                let before = of_end.iter().take_while(|mark| matches!(mark, Bookmark::End(_))).count();
                of_end.insert(before, Bookmark::End(name.clone()));
                self.places.entry(start).or_default().push(Bookmark::Start(name));
            } else {
                of_end.extend([Bookmark::Start(name.clone()), Bookmark::End(name)]);
            }
        }
        Ok(())
    }

    fn find_fields(&mut self) -> Result<(), Error> {
        for (part, fields) in [
            (Part::Main, table::FIELDS),
            (Part::Footnotes, table::FIELDS_IN_FOOTNOTES),
            (Part::Bands, table::FIELDS_IN_BANDS),
            (Part::Endnotes, table::FIELDS_IN_ENDNOTES),
            (Part::Boxes, table::FIELDS_IN_BOXES),
            (Part::BoxesInBands, table::FIELDS_IN_BOXES_IN_BANDS),
        ] {
            let fields = Places::new(self.records.table(fields), 2);
            let start = self.records.fib.part(part).0;
            self.budget.memory(fields.len * 16)?;
            for k in 0..fields.len {
                // The low bits say which of its three characters it is.
                if let [own, number] = *fields.item(k)
                    && own & 0x1f == 0x13
                {
                    self.fields.insert(start.saturating_add(fields.start(k)), number);
                }
            }
        }
        Ok(())
    }

    fn body(&mut self) -> Result<(), Error> {
        let (start, end) = self.records.fib.part(Part::Main);
        let count = self.records.sections.len();
        let mut at = start;
        for k in 0..count.max(1) {
            let to = self.records.sections.get(k).map_or(end, |section| section.chars.end);
            // The last one goes on to the end.
            let to = if k + 1 >= count { end } else { to.clamp(at, end) };
            if at >= to && k > 0 {
                continue;
            }
            let mut section: Section = self.section(k)?;
            section.blocks = self.story(at..to, Part::Main)?;
            self.budget.memory(size_of::<Section>())?;
            self.document.sections.push(section);
            at = to;
        }
        Ok(())
    }
}
