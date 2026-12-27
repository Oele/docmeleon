//! From a WriteNow file to a document.

mod shapes;
mod table;

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place as Where, Unit, What};
use docmeleon_packing::{charset, mac_font, print_record};
use docmeleon_text::{
    Bands, Block, Break, CharProps, Columns, Document, Field, FieldKind, Inline, InlineKind, Note, NoteId,
    NoteKind, Own, Page, ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Section,
    SectionStart, Sides,
};

use crate::file::{File, Pages, Parts, Start, Style, Text, put_setup_bytes};
use crate::items::{self, Item, Look, Placed, Ruler, Space};
use crate::places::{self, Piece};
use crate::style::{BODY, FOOTER, HEADER, NOTE};
use shapes::Shapes;

/// The keys of what is WriteNow's own: of a section the print record and the rest of the page setup, and of a style the key that
/// gives it.
pub(crate) const RECORD: &str = "print record";
pub(crate) const SETUP: &str = "page setup";
pub(crate) const KEY: &str = "key";

/// Text is not less wide or high than this, or the page is damaged.
const LEAST_ROOM: Length = Length::points(36);
/// WriteNow has no tab stops but those of the ruler. So far they are apart that there are none.
pub(crate) const NO_TABS: Length = Length::twips(31_680);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts_within(&mut budget)?;
    let mut losses = Losses::new();
    for _ in 0..parts.damaged {
        losses.add(What::Damage, How::Dropped, Where::Document);
    }
    let mut document = Document { default_tab: Some(NO_TABS), ..Document::default() };
    let first = first_state(&parts, BODY);
    let most = Most::of(&parts, &first, &mut budget)?;
    let shapes = Shapes::new(&parts, &most, &mut document, &mut budget)?;
    let mut reader = Reader {
        parts: &parts,
        shapes,
        last: None,
        pictures: HashMap::new(),
        notes: 0,
        held: Held::default(),
        document,
        losses,
        budget,
        paragraph: 0,
    };
    reader.document()?;
    Ok((reader.document, reader.losses))
}

/// What holds where the reader is.
#[derive(Clone)]
struct State {
    ruler: Ruler,
    look: Look,
}

/// What headers and footers said last of how text looks and stands: it holds from the one to the next, whichever they are. So
/// it does with footnotes.
#[derive(Default)]
struct Held {
    ruler: Option<Ruler>,
    look: Option<Look>,
}

impl Held {
    /// How the next one of them begins, if this is its style.
    fn begin(&self, parts: &Parts<'_>, style: u8) -> State {
        let first = first_state(parts, style);
        State { ruler: self.ruler.clone().unwrap_or(first.ruler), look: self.look.unwrap_or(first.look) }
    }

    /// After a text that ended so.
    fn end(&mut self, text: &Text, State { ruler, look }: State) {
        if text.items.iter().any(|item| matches!(item, Item::Ruler(_))) {
            self.ruler = Some(ruler);
        }
        if text.items.iter().any(|item| matches!(item, Item::Look(_))) {
            self.look = Some(look);
        }
    }
}

/// How a kind of text begins: as its style says.
fn first_state(parts: &Parts<'_>, style: u8) -> State {
    let own = parts.styles.get(usize::from(style) - 1).and_then(Option::as_ref);
    let new = || crate::style::of_new_document().swap_remove(usize::from(style) - 1);
    let Style { look, ruler, .. } = own.cloned().or_else(new).unwrap_or_default();
    State { ruler: Ruler { style: 0, ..ruler.unwrap_or_else(crate::style::first_ruler) }, look }
}
/// What most of the main text has.
struct Most {
    look: Look,
    ruler: Ruler,
}

impl Most {
    fn of(parts: &Parts<'_>, first: &State, budget: &mut Budget) -> Result<Most, Error> {
        // In the order that they come in: the first of those with as much text counts.
        let mut looks: Counts<Look> = Counts::default();
        let mut rulers: Counts<Ruler> = Counts::default();
        let State { mut ruler, look } = first.clone();
        let (mut look, mut in_table, mut letters) = (look, false, 0);
        for item in parts.main.iter().flat_map(|text| &text.items) {
            budget.work(1)?;
            match item {
                Item::Letters(text) if !in_table => {
                    looks.add(look, text.len());
                    letters += text.len();
                }
                Item::Other { .. } if !in_table => {
                    looks.add(look, 1);
                    letters += 1;
                }
                Item::Look(next) => look = Look { font: next.font, size: next.size, ..Look::default() },
                Item::Ruler(next) => {
                    budget.memory(size_of::<Ruler>() + size_of_val(&next.tabs[..]))?;
                    let next = Ruler { style: 0, ..next.clone() };
                    rulers.add(std::mem::replace(&mut ruler, next), std::mem::take(&mut letters));
                }
                Item::Table(_) => in_table = true,
                Item::EndTable => in_table = false,
                _ => {}
            }
        }
        rulers.add(ruler, letters);
        // For the margins, text of which none are to be seen in the page counts for nothing.
        let width = i32::from(parts.setup.column());
        let has_room = |ruler: &Ruler| {
            let [left, right] = [ruler.left, ruler.right].map(i32::from);
            left >= 0 && right >= 0 && width - left - right >= 36
        };
        let ruler = rulers.most(has_room).unwrap_or_else(|| {
            let side = (width / 8).min(72) as i16;
            Ruler { left: side, right: side, ..crate::style::first_ruler() }
        });
        Ok(Most { look: looks.most(|_| true).unwrap_or(first.look), ruler })
    }
}

/// How much text has what.
struct Counts<T> {
    found: Vec<(T, usize)>,
    places: HashMap<T, usize>,
}

impl<T> Default for Counts<T> {
    fn default() -> Counts<T> {
        Counts { found: Vec::new(), places: HashMap::new() }
    }
}

impl<T: Clone + Eq + std::hash::Hash> Counts<T> {
    fn add(&mut self, what: T, count: usize) {
        let at = *self.places.entry(what.clone()).or_insert_with(|| {
            self.found.push((what, 0));
            self.found.len() - 1
        });
        self.found[at].1 += count;
    }

    fn most(&self, is_good: impl Fn(&T) -> bool) -> Option<T> {
        let good = self.found.iter().rev().filter(|(what, count)| *count > 0 && is_good(what));
        good.max_by_key(|(_, count)| *count).map(|(what, _)| what.clone())
    }
}

struct Reader<'p> {
    parts: &'p Parts<'p>,
    shapes: Shapes,
    /// The last look and paragraph style that something was put in with, and what that comes to.
    last: Option<(Look, u8, Dress)>,
    /// The pictures that are in the document.
    pictures: HashMap<u16, PictureId>,
    /// How many footnotes there were so far, and what they said last.
    notes: usize,
    held: Held,
    document: Document,
    losses: Losses,
    budget: Budget,
    paragraph: u64,
}

/// How something in the text looks.
#[derive(Clone, Default)]
struct Dress {
    style: Option<docmeleon_text::StyleId>,
    props: CharProps,
}

/// A paragraph of which the end is still to come.
#[derive(Default)]
struct Open {
    inlines: Vec<Inline>,
    /// The number of its style, once there is something in it.
    style: Option<u8>,
    start: Start,
    space: Space,
    /// What is between its tabs, for leaders.
    pieces: Vec<Piece>,
}

/// A text with all of its paragraphs.
#[derive(Default)]
struct Story {
    /// The number of its own style.
    style: u8,
    is_note: bool,
    blocks: Vec<Block>,
    open: Open,
    table: Option<OpenTable>,
    /// Which blocks have a mark that brings in a header, or a footer (true).
    marks: Vec<(usize, bool)>,
}

struct OpenTable {
    ruler: Ruler,
    start: Start,
    cells: Vec<(items::Cell, Vec<Block>)>,
}

impl Reader<'_> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    fn document(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        let setup = &parts.setup;
        let has_facing = parts.band_pages.iter().any(|&pages| pages != Pages::All);
        self.document.even_pages_differ = has_facing;
        self.document.mirrored_margins = setup.alternate;
        if print_record::scale(&parts.record) != 100 {
            self.losses.add(What::Section, How::Approximated, Where::Document);
        }

        let mut state = first_state(parts, BODY);
        let story = Story { style: BODY, ..Story::default() };
        let Story { blocks, marks, .. } = self.story(&parts.main, story, &mut state)?;
        if self.notes < parts.notes.len() {
            self.losses.add(What::Note, How::Dropped, Where::Document);
        }
        if self.notes > 0 && (!setup.numbered || setup.first_note != 1) {
            self.losses.add(What::Note, How::Approximated, Where::Document);
        }

        let mut held = Held::default();
        let mut bands = Vec::new();
        for (i, text) in parts.bands.iter().enumerate() {
            let is_footer = if i < 2 { i == 1 } else { marks.get(i - 2).is_some_and(|mark| mark.1) };
            let style = if is_footer { FOOTER } else { HEADER };
            let mut state = held.begin(parts, style);
            let story = Story { style, ..Story::default() };
            let blocks = self.story(std::slice::from_ref(text), story, &mut state)?.blocks;
            held.end(text, state);
            bands.push((blocks, text.height));
        }
        if marks.len() + 2 < bands.len() {
            self.losses.add(What::Header, How::Dropped, Where::Document);
        }

        let mut section = self.first_section();
        for (i, is_footer) in [(0, false), (1, true)] {
            if let Some(band) = bands.get(i).filter(|band| shows(&band.0)) {
                self.put_band(&mut section, is_footer, Pages::Odd, Some(band))?;
                self.put_band(&mut section, is_footer, Pages::Even, Some(band))?;
            }
        }
        self.sections(section, blocks, &marks, &bands)
    }

    fn first_section(&mut self) -> Section {
        let setup = &self.parts.setup;
        let across = |n: i64| Length::new(n, self.shapes.across);
        let [left, right] = self.shapes.origin;
        let columns = u16::from(setup.columns.max(1));
        let binding = setup.binding.map(|n| across(n.into()));
        // The text is in the middle of the room between the header and the footer.
        let apart = Length::new((i64::from(setup.wrap) + 7).min(1000), Unit::HALF_POINT);
        let height = Length::points(setup.height.into());
        let top = (Length::points(setup.header.into()) + apart).min((height - LEAST_ROOM).max(Length::ZERO));
        let bottom = Length::points(setup.footer.into()) + apart;
        let page = Page {
            width: across(setup.width.into()) + binding[0] + binding[1],
            height,
            margins: Sides {
                top,
                right: right + binding[1] + across((setup.width - columns * setup.column()).into()),
                bottom: bottom.min((height - LEAST_ROOM - top).max(Length::ZERO)),
                left,
            },
            gutter: binding[0],
            header: Length::ZERO,
            footer: Length::ZERO,
        };
        let own = |key, data: &[u8]| Own { format: crate::NAME, key, data: Arc::from(data) };
        let mut all = vec![own(SETUP, &put_setup_bytes(setup))];
        if self.parts.record.iter().any(|&b| b != 0) {
            all.push(own(RECORD, &self.parts.record));
        }
        Section {
            page,
            columns: match columns {
                1 => Columns::default(),
                count => Columns { count, gap: left + right, ..Columns::default() },
            },
            first_page: Some(u32::from(setup.first_page)).filter(|&n| n != 1),
            own: all,
            ..Section::default()
        }
    }

    /// Gives a section a header or a footer, one with its height in points, for odd pages or for even ones.
    fn put_band(
        &mut self,
        section: &mut Section,
        is_footer: bool,
        pages: Pages,
        band: Option<&(Vec<Block>, u32)>,
    ) -> Result<(), Error> {
        let Bands { other, even, .. } = if is_footer { &mut section.footers } else { &mut section.headers };
        let place = match pages {
            Pages::Even if !self.document.even_pages_differ => return Ok(()),
            Pages::Even => even,
            _ => other,
        };
        let Some((blocks, height)) = band else {
            // An empty one, in place of that of the section before.
            *place =
                (!self.document.sections.is_empty()).then(|| vec![Block::Paragraph(Paragraph::default())]);
            return Ok(());
        };
        let inlines = |block: &Block| match block {
            Block::Paragraph(p) => 1 + p.inlines.len(),
            Block::Table(table) => 1 + 8 * table.rows.len(),
        };
        self.budget.memory(size_of::<Block>().saturating_mul(blocks.iter().map(inlines).sum()))?;
        *place = Some(blocks.clone());
        if is_footer {
            // It starts at the top of its room, and in the model it is known where it ends.
            let room = i64::from(self.parts.setup.footer) - i64::from(*height);
            section.page.footer = Length::points(room.max(0));
        }
        Ok(())
    }

    /// Parts the main text where marks bring in headers and footers. A mark holds from the page on that it is on, wherever on
    /// the page that is, and a section where it starts.
    fn sections(
        &mut self,
        first: Section,
        mut blocks: Vec<Block>,
        marks: &[(usize, bool)],
        bands: &[(Vec<Block>, u32)],
    ) -> Result<(), Error> {
        let mut section = first;
        // Which header and which footer hold, on odd pages and on even ones; none if there is nothing to see of it.
        let number = |i: usize| Some(i).filter(|&i| bands.get(i).is_some_and(|band| shows(&band.0)));
        let mut now = [[number(0); 2], [number(1); 2]];
        let mut has_even = false;
        // How many blocks are in the sections that are done.
        let mut done = 0;
        let mut at = 0;
        while let Some(&(place, _)) = marks.get(at) {
            let mut then = now;
            // On which pages this place brought in one already.
            let mut is_new = [[false; 2]; 2];
            while let Some(&(_, is_footer)) = marks.get(at).filter(|mark| mark.0 == place) {
                let sides = match self.parts.band_pages.get(at).copied().unwrap_or_default() {
                    Pages::All => 0..2,
                    Pages::Odd => 0..1,
                    Pages::Even => 1..2,
                };
                at += 1;
                if at + 1 >= bands.len() {
                    self.losses.add(What::Header, How::Dropped, Where::Document);
                    continue;
                }
                let kind = usize::from(is_footer);
                let was = then[kind];
                then[kind][sides.clone()].fill(number(at + 1));
                // Of two for the same pages the last counts.
                let is_gone = |side: usize| {
                    is_new[kind][side] && was[side].is_some_and(|i| !then[kind].contains(&Some(i)))
                };
                if is_gone(0) || is_gone(1) {
                    self.losses.add(What::Header, How::Dropped, Where::Document);
                }
                is_new[kind][sides].fill(true);
            }
            let mut differs = [[false; 2]; 2];
            for (kind, side) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let [was, is] = [now[kind][side], then[kind][side]].map(|i| i.map(|i| &bands[i].0));
                self.budget.work(1 + is.map_or(0, |blocks| blocks.len()))?;
                differs[kind][side] = was != is;
            }
            if differs == [[false; 2]; 2] {
                continue;
            }
            if place > done {
                self.budget.memory(size_of::<Section>())?;
                let rest = blocks.split_off(place - done);
                section.blocks = std::mem::replace(&mut blocks, rest);
                done = place;
                let is_only_start = starts_table(&blocks);
                let start = blocks.first_mut().map_or(SectionStart::Continuous, take_start);
                if is_only_start {
                    // Now the section says how the table starts.
                    blocks.remove(0);
                    done += 1;
                }
                if start != SectionStart::Page {
                    self.losses.add(What::Header, How::Approximated, Where::Document);
                }
                let next = Section {
                    start,
                    page: section.page,
                    columns: section.columns.clone(),
                    ..Section::default()
                };
                self.document.sections.push(std::mem::replace(&mut section, next));
            }
            for (kind, is_footer) in [(0, false), (1, true)] {
                for (side, pages) in [Pages::Odd, Pages::Even].into_iter().enumerate() {
                    if differs[kind][side] {
                        let band = then[kind][side].and_then(|i| bands.get(i));
                        self.put_band(&mut section, is_footer, pages, band)?;
                    }
                }
            }
            now = then;
            has_even |= now.iter().any(|&[odd, even]| odd.map(|i| &bands[i].0) != even.map(|i| &bands[i].0));
        }
        if self.document.even_pages_differ && !has_even {
            // They could, but do not.
            self.document.even_pages_differ = false;
            for section in self.document.sections.iter_mut().chain([&mut section]) {
                (section.headers.even, section.footers.even) = (None, None);
            }
        }
        section.blocks = blocks;
        self.document.sections.push(section);
        Ok(())
    }

    /// The paragraphs and tables of a text, which may be in several pieces.
    fn story(&mut self, texts: &[Text], mut story: Story, state: &mut State) -> Result<Story, Error> {
        let setup = &self.parts.setup;
        let around = [setup.header, setup.footer, setup.wrap, 7].map(u32::from).iter().sum();
        let page = u32::from(setup.height).saturating_sub(around);
        let mut kept = Vec::new();
        for text in texts {
            if text.start != Start::Below {
                if story.open.inlines.is_empty() {
                    story.open.start = text.start;
                } else {
                    let kind = if text.start == Start::Page { Break::Page } else { Break::Column };
                    self.inline(InlineKind::Break(kind), &mut story, state)?;
                }
            }
            let from = story.blocks.len();
            for item in &text.items {
                self.budget.work(1)?;
                self.item(item, &mut story, state)?;
            }
            if text.keep {
                kept.push((from, story.blocks.len(), text.height > page));
            }
        }
        if story.table.is_some() {
            self.end_table(&mut story)?;
        }
        // Each paragraph has a carriage return. What comes after the last one is a paragraph only if it has something in it.
        if !story.open.inlines.is_empty() || story.open.start != Start::Below || story.blocks.is_empty() {
            self.end_paragraph(&mut story, state)?;
        }
        for (from, to, is_high) in kept {
            let to = to.min(story.blocks.len());
            keep(&mut story.blocks[from.min(to)..to], is_high);
        }
        Ok(story)
    }

    fn item(&mut self, item: &Item, story: &mut Story, state: &mut State) -> Result<(), Error> {
        let kind = match item {
            Item::Letters(letters) => return self.letters(letters, story, state),
            Item::Other { shown, character } => return self.other(*shown, *character, story, state),
            Item::Space(space) => {
                story.open.space = *space;
                return Ok(());
            }
            Item::SoftHyphen => return self.letter('\u{ad}', 0, story, state),
            Item::Look(look) => {
                if usize::from(look.font) >= self.parts.fonts.len() {
                    self.lose(What::Font, How::Replaced);
                }
                // Grey and dark grey lines, which other programs do not have.
                if look.style & 4 == 0 && matches!(look.underline, 8 | 16) {
                    self.lose(What::CharacterFormat, How::Approximated);
                }
                state.look = *look;
                return Ok(());
            }
            Item::Ruler(ruler) => {
                self.budget.memory(size_of_val(&ruler.tabs[..]))?;
                state.ruler = ruler.clone();
                // Of two stops at one place the first counts.
                state.ruler.tabs.sort_by_key(|tab| tab.position);
                state.ruler.tabs.dedup_by_key(|tab| tab.position);
                return Ok(());
            }
            Item::Note => match self.note(story)? {
                Some(note) => InlineKind::Note(note),
                None => {
                    self.lose(What::Note, How::Dropped);
                    return Ok(());
                }
            },
            Item::Header | Item::Footer => {
                let is_main = story.style == BODY && !story.is_note;
                if is_main {
                    story.marks.push((story.blocks.len(), *item == Item::Footer));
                } else {
                    self.lose(What::Header, How::Dropped);
                }
                return Ok(());
            }
            Item::Field(3) if story.is_note => InlineKind::NoteNumber,
            Item::Field(what @ 0..=2) => {
                let kind =
                    [FieldKind::PageNumber, FieldKind::Date, FieldKind::Time][usize::from(*what)].clone();
                InlineKind::Field(Field { kind, result: Vec::new() })
            }
            Item::Field(_) => {
                self.lose(What::Field, How::Dropped);
                return Ok(());
            }
            Item::Leader(letter) => {
                self.inline(InlineKind::Tab, story, state)?;
                if let Some(piece) = story.open.pieces.last_mut() {
                    piece.leader = Some(*letter);
                }
                return Ok(());
            }
            Item::Picture(placed) => match self.picture(placed)? {
                Some(picture) => {
                    let wide = i64::from(placed.shown[3]) - i64::from(placed.shown[1]);
                    self.inline(InlineKind::Picture(picture), story, state)?;
                    places::add(&mut story.open.pieces, wide * 1000);
                    return Ok(());
                }
                None => {
                    self.lose(What::Picture, How::Dropped);
                    return Ok(());
                }
            },
            Item::Table(_) => {
                if story.table.is_some() {
                    self.end_table(story)?;
                }
                if !story.open.inlines.is_empty() {
                    self.end_paragraph(story, state)?;
                }
                let start = std::mem::take(&mut story.open.start);
                if std::mem::take(&mut story.open.space) != Space::default() {
                    self.lose(What::Table, How::Approximated);
                }
                story.table = Some(OpenTable { ruler: state.ruler.clone(), start, cells: Vec::new() });
                return Ok(());
            }
            Item::Cell(cell) => {
                if story.table.is_none() {
                    self.lose(What::Damage, How::Dropped);
                    return Ok(());
                }
                self.end_cell(story, state)?;
                self.budget.memory(size_of::<(items::Cell, Vec<Block>)>())?;
                let table = story.table.as_mut().expect("just seen");
                table.cells.push((*cell, Vec::new()));
                return Ok(());
            }
            Item::EndTable => {
                self.end_cell(story, state)?;
                return self.end_table(story);
            }
            Item::Unknown(_) => {
                self.lose(What::Unknown, How::Dropped);
                return Ok(());
            }
        };
        self.inline(kind, story, state)
    }

    fn letters(&mut self, letters: &[u8], story: &mut Story, state: &State) -> Result<(), Error> {
        // As many bytes of UTF-8 as a letter can have.
        self.budget.memory(letters.len().saturating_mul(3))?;
        self.budget.work(letters.len())?;
        let font = self.shapes.font(state.look.font);
        let (number, is_bold) = (font.number, state.look.style & 1 != 0);
        let size = self.shapes.size(state.look.size);
        for &byte in letters {
            let c = match byte {
                b'\r' => {
                    self.end_paragraph(story, state)?;
                    continue;
                }
                b'\t' => {
                    self.inline(InlineKind::Tab, story, state)?;
                    continue;
                }
                // What Chicago shows for codes that are no letters elsewhere.
                0x11..=0x14 if number == mac_font::CHICAGO => {
                    mac_font::CHICAGO_SIGNS[usize::from(byte) - 0x11]
                }
                _ if byte.is_ascii_control() => {
                    self.lose(What::Character, How::Dropped);
                    continue;
                }
                // Codes that only the font can show.
                _ if byte != b' ' && mac_font::has_signs(number) => {
                    char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN)
                }
                _ => charset::old_mac_roman(byte),
            };
            self.letter(c, places::wide(byte, number, size, is_bold), story, state)?;
        }
        Ok(())
    }

    /// A character that WriteNow does not have.
    fn other(&mut self, shown: u8, c: char, story: &mut Story, state: &State) -> Result<(), Error> {
        let number = self.shapes.font(state.look.font).number;
        if c == '€' && mac_font::has_signs(number) {
            // That byte is a sign of this font.
            return self.letters(&[shown], story, state);
        }
        self.budget.memory(c.len_utf8())?;
        let is_bold = state.look.style & 1 != 0;
        self.letter(c, places::wide(shown, number, self.shapes.size(state.look.size), is_bold), story, state)
    }

    /// Adds a letter so wide, in thousandths of a point.
    fn letter(&mut self, c: char, wide: i64, story: &mut Story, state: &State) -> Result<(), Error> {
        places::add(&mut story.open.pieces, wide);
        self.dress(story, state);
        if let Some(Inline { props, style, kind: InlineKind::Text(text), .. }) = story.open.inlines.last_mut()
            && let Some((.., dress)) = &self.last
            && (&*props, *style) == (&dress.props, dress.style)
        {
            text.push(c);
            return Ok(());
        }
        self.inline(InlineKind::Text(c.to_string()), story, state)
    }

    /// The number of the style of the paragraph that is open.
    fn style_of(&self, story: &mut Story, state: &State) -> u8 {
        *story.open.style.get_or_insert_with(|| self.shapes.paragraph_style(state.ruler.style, story.style))
    }

    /// Finds out how what comes next looks, if that is not known.
    fn dress(&mut self, story: &mut Story, state: &State) {
        let style = self.style_of(story, state);
        let is_same = self.last.as_ref().is_some_and(|(look, of, _)| *look == state.look && *of == style);
        if !is_same {
            let (style_of_chars, props) = self.shapes.dress(&state.look, style);
            self.last = Some((state.look, style, Dress { style: style_of_chars, props }));
        }
    }

    fn inline(&mut self, kind: InlineKind, story: &mut Story, state: &State) -> Result<(), Error> {
        self.dress(story, state);
        let dress = self.last.as_ref().map(|last| last.2.clone()).unwrap_or_default();
        if kind == InlineKind::Tab {
            places::add_tab(&mut story.open.pieces, None);
        }
        self.budget.memory(size_of::<Inline>() + size_of::<Piece>())?;
        story.open.inlines.push(Inline { style: dress.style, props: dress.props, ..Inline::new(kind) });
        Ok(())
    }

    fn end_paragraph(&mut self, story: &mut Story, state: &State) -> Result<(), Error> {
        let style = self.style_of(story, state);
        let open = std::mem::take(&mut story.open);
        let cell = story.table.as_ref().and_then(|table| table.cells.last()).map(|cell| cell.0);
        let mut props = self.shapes.paras(&state.ruler, &open.space, cell.is_some());
        if open.pieces.iter().any(|piece| piece.leader.is_some()) {
            self.budget.work(open.pieces.len().saturating_mul(state.ruler.tabs.len() + 1))?;
            let width = match &cell {
                Some(cell) => i64::from(cell.place[3]) - i64::from(cell.place[1]),
                None if matches!(story.style, HEADER | FOOTER) => self.parts.setup.width.into(),
                None => self.parts.setup.column().into(),
            };
            let tabs = props.tabs.get_or_insert_default();
            let mut all = true;
            for (piece, stop) in
                open.pieces.iter().skip(1).zip(places::stops(&open.pieces, &state.ruler, width))
            {
                let Some(letter) = piece.leader else { continue };
                let (leader, is_same) = places::leader(letter);
                match stop.and_then(|at| tabs.get_mut(at)) {
                    Some(tab) => tab.leader = leader,
                    None => all = false,
                }
                all &= is_same;
            }
            if !all {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
        }
        let mut paragraph = Paragraph {
            style: self.shapes.id(style),
            props: self.shapes.beyond_style(&props, style),
            inlines: open.inlines,
            mark: self.shapes.mark(&state.look, style),
            ..Paragraph::default()
        };
        put_start(open.start, &mut paragraph);
        self.budget.memory(size_of::<Block>() + 16 * state.ruler.tabs.len())?;
        self.paragraph += 1;
        let to = match story.table.as_mut().and_then(|table| table.cells.last_mut()) {
            Some(cell) => &mut cell.1,
            None => &mut story.blocks,
        };
        to.push(Block::Paragraph(paragraph));
        Ok(())
    }

    /// The end of a cell, or of what comes before the first one.
    fn end_cell(&mut self, story: &mut Story, state: &State) -> Result<(), Error> {
        let is_empty =
            story.table.as_ref().is_some_and(|t| t.cells.last().is_some_and(|cell| cell.1.is_empty()));
        if is_empty || !story.open.inlines.is_empty() {
            self.end_paragraph(story, state)?;
        }
        story.open = Open::default();
        Ok(())
    }

    fn end_table(&mut self, story: &mut Story) -> Result<(), Error> {
        let Some(OpenTable { ruler, start, cells }) = story.table.take() else {
            self.lose(What::Damage, How::Dropped);
            return Ok(());
        };
        if cells.is_empty() {
            return Ok(());
        }
        let mut table = table::table(cells, &ruler, &self.shapes, &mut self.budget)?;
        let first = table.rows.first_mut().and_then(|row| row.cells.first_mut()?.blocks.first_mut());
        self.budget.memory(2 * size_of::<Block>())?;
        match (start, first) {
            (Start::Page, Some(Block::Paragraph(first))) => put_start(start, first),
            (Start::Column, _) => {
                // A table cannot say so itself.
                let mut paragraph = Paragraph::default();
                put_start(start, &mut paragraph);
                story.blocks.push(Block::Paragraph(paragraph));
            }
            _ => {}
        }
        story.blocks.push(Block::Table(table));
        Ok(())
    }

    /// The next footnote.
    fn note(&mut self, story: &Story) -> Result<Option<NoteId>, Error> {
        let is_main = story.style == BODY && !story.is_note;
        let Some(text) = self.parts.notes.get(self.notes).filter(|_| is_main) else { return Ok(None) };
        self.notes += 1;
        let mut state = self.held.begin(self.parts, NOTE);
        let story = Story { style: NOTE, is_note: true, ..Story::default() };
        let blocks = self.story(std::slice::from_ref(text), story, &mut state)?.blocks;
        self.held.end(text, state);
        self.budget.memory(size_of::<Note>())?;
        let id = NoteId(self.document.notes.len() as u32);
        self.document.notes.push(Note { kind: NoteKind::Footnote, blocks, ..Note::default() });
        Ok(Some(id))
    }

    fn picture(&mut self, placed: &Placed) -> Result<Option<PlacedPicture>, Error> {
        let data = self.parts.pictures.get(usize::from(placed.picture)).filter(|data| !data.is_empty());
        let ([top, left, bottom, right], shown) = (placed.drawn.map(i64::from), placed.shown.map(i64::from));
        let [height, width] = [shown[2] - shown[0], shown[3] - shown[1]];
        let Some(data) = data.filter(|_| width > 0 && height > 0 && bottom > top && right > left) else {
            return Ok(None);
        };
        let picture = match self.pictures.get(&placed.picture) {
            Some(&picture) => picture,
            None => {
                self.budget.memory(data.len() + size_of::<Picture>())?;
                let picture = PictureId(self.document.pictures.len() as u32);
                self.document.pictures.push(Picture { kind: PictureKind::Pict, data: Arc::from(&data[..]) });
                self.pictures.insert(placed.picture, picture);
                picture
            }
        };
        let crop = Sides {
            top: shown[0] - top,
            right: right - shown[3],
            bottom: bottom - shown[2],
            left: shown[1] - left,
        };
        Ok(Some(PlacedPicture {
            picture,
            width: Some(Length::points(width)),
            height: Some(Length::points(height)),
            crop: Sides {
                top: Length::points(crop.top),
                right: Length::points(crop.right),
                bottom: Length::points(crop.bottom),
                left: Length::points(crop.left),
            },
            description: None,
        }))
    }
}

/// Whether there is something to see of a header or a footer. All documents have both, of four empty lines.
fn shows(blocks: &[Block]) -> bool {
    blocks.iter().any(|block| match block {
        Block::Paragraph(p) => !p.inlines.is_empty(),
        Block::Table(_) => true,
    })
}

fn put_start(start: Start, paragraph: &mut Paragraph) {
    match start {
        Start::Below => {}
        Start::Page => paragraph.props.page_break_before = Some(true),
        Start::Column => paragraph.inlines.insert(0, Inline::new(InlineKind::Break(Break::Column))),
    }
}

/// Takes the break before a block away, for the section that starts with it.
fn take_start(block: &mut Block) -> SectionStart {
    let paragraph = match block {
        Block::Paragraph(p) => p,
        Block::Table(table) => {
            let first = table.rows.first_mut().and_then(|row| row.cells.first_mut()?.blocks.first_mut());
            match first {
                Some(Block::Paragraph(p)) => p,
                _ => return SectionStart::Continuous,
            }
        }
    };
    if paragraph.props.page_break_before.take() == Some(true) {
        SectionStart::Page
    } else if matches!(paragraph.inlines.first(), Some(Inline { kind: InlineKind::Break(Break::Column), .. }))
    {
        paragraph.inlines.remove(0);
        SectionStart::Column
    } else {
        SectionStart::Continuous
    }
}

/// Whether a paragraph, about which nothing else is said, is there only to have the table after it start a column.
pub(crate) fn starts_table(blocks: &[Block]) -> bool {
    let [Block::Paragraph(p), Block::Table(_), ..] = blocks else { return false };
    let ParaProps { keep_together, keep_with_next, .. } = p.props;
    let props = ParaProps { keep_together, keep_with_next, ..ParaProps::default() };
    let inlines = vec![Inline::new(InlineKind::Break(Break::Column))];
    *p == Paragraph { props, inlines, ..Paragraph::default() }
}

/// Says of blocks that they are kept on one page.
fn keep(blocks: &mut [Block], is_high: bool) {
    let blocks = if starts_table(blocks) { &mut blocks[1..] } else { blocks };
    // A table and the paragraph after it are so without being asked to.
    let tables = blocks.iter().filter(|block| matches!(block, Block::Table(_))).count();
    let starts = matches!(blocks.first(), Some(Block::Table(_)));
    if starts && tables == 1 && (blocks.len() <= 2 || is_high) {
        return;
    }
    let last = blocks.len().saturating_sub(1);
    let put = |props: &mut ParaProps, with_next: bool| {
        props.keep_together = Some(true);
        props.keep_with_next = with_next.then_some(true);
    };
    for (i, block) in blocks.iter_mut().enumerate() {
        match block {
            Block::Paragraph(p) => put(&mut p.props, i < last),
            Block::Table(table) => {
                let cells = table.rows.iter_mut().flat_map(|row| &mut row.cells);
                for block in cells.flat_map(|cell| &mut cell.blocks) {
                    if let Block::Paragraph(p) = block {
                        put(&mut p.props, i < last);
                    }
                }
            }
        }
    }
}

/// Black is what text has of itself.
fn color(rgb: docmeleon_core::Rgb) -> Color {
    if rgb == docmeleon_core::Rgb::BLACK { Color::Auto } else { Color::Rgb(rgb) }
}
