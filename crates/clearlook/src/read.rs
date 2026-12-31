//! From the parts of a file to a document.

use std::collections::{BTreeMap, HashMap, HashSet};

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Alignment, Bands, Block, CharProps, Columns, Document, Inline, Note, NoteId, Page, ParaProps, Paragraph,
    Picture, PictureId, Section, SectionStart, Sides, Style, StyleId, StyleKind,
};

use crate::fields::Date;
use crate::file::{Area, Cell, Contents, File, long, name, word};
use crate::layout::{Piece, Spot, is_blank_cell, join, merged, room, usual_room};
use crate::looks::{self, Face, Look, kind};
use crate::pictures;
use crate::story::{Placed, Stand, letters};

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let contents = file.contents(&mut budget)?;
    let mut losses = Losses::new();
    if let Some(at) = contents.broken {
        losses.add(What::Damage, How::Dropped, Place::Byte(at as u64));
    }
    if contents.sort_orders() > 0 {
        losses.add(What::Own, How::Dropped, Place::Document);
    }
    let letters = letters();
    let text = |bytes: &[u8]| -> String { bytes.iter().map(|&byte| letters[usize::from(byte)]).collect() };
    let mut fonts = HashMap::new();
    budget.memory(200 * (contents.fonts.len() + contents.styles.len()))?;
    for (number, font) in &contents.fonts {
        fonts.insert(*number, text(name(font)).trim().to_owned());
    }
    let mut reader = Reader {
        budget,
        losses,
        letters,
        fonts,
        plain: CharProps::default(),
        styles: Vec::new(),
        known: HashMap::new(),
        looks: HashMap::new(),
        contents: &contents,
        pictures: Vec::new(),
        used_pictures: HashMap::new(),
        made: Date::of(long(contents.head, 0x52)),
        // The number of the language in the documents of the German version.
        is_german: contents.head[0x2e] == 4,
        notes: BTreeMap::new(),
        used_notes: HashSet::new(),
        done_notes: Vec::new(),
        is_in_note: false,
        is_new_page: false,
    };
    let usual = Look::usual(&contents, &mut reader.budget)?;
    reader.plain = usual.props(&reader.font(usual.font));
    reader.styles()?;
    let mut document = Document {
        default_chars: CharProps {
            font: reader.plain.font.clone(),
            size: reader.plain.size,
            language: reader.is_german.then(|| "de-DE".into()),
            ..CharProps::default()
        },
        ..Document::default()
    };
    reader.document(&mut document)?;
    document.styles = reader.styles;
    document.pictures = reader.pictures;
    document.notes = reader.done_notes;
    Ok((document, reader.losses))
}

/// A style as the text needs it.
struct Known {
    face: Face,
    /// As the style of a paragraph, and as that of letters once there are some in another paragraph.
    paragraph: StyleId,
    letters: Option<StyleId>,
    chars: CharProps,
}

pub(crate) struct Reader<'a> {
    pub budget: Budget,
    pub losses: Losses,
    /// What all bytes are as letters.
    pub letters: [char; 256],
    fonts: HashMap<u16, String>,
    /// What is meant where nothing is said of letters.
    plain: CharProps,
    styles: Vec<Style>,
    known: HashMap<u32, Known>,
    looks: HashMap<(Look, Option<StyleId>), (Option<StyleId>, CharProps)>,
    contents: &'a Contents<'a>,
    pictures: Vec<Picture>,
    used_pictures: HashMap<u32, Option<PictureId>>,
    /// The day on which the document was made.
    pub made: Option<Date>,
    pub is_german: bool,
    /// The notes by their numbers, and those that the text has.
    notes: BTreeMap<u32, &'a Cell<'a>>,
    used_notes: HashSet<u32>,
    done_notes: Vec<Note>,
    pub is_in_note: bool,
    /// Whether what follows begins a page, as the cell before it ends with that.
    pub is_new_page: bool,
}

impl<'a> Reader<'a> {
    /// The name of a font. In the list of the file their numbers are doubled, and one more.
    pub(crate) fn font(&self, number: u16) -> String {
        let name = number.checked_mul(2).and_then(|number| self.fonts.get(&(number + 1)));
        name.filter(|name| !name.is_empty()).map_or("Times New Roman", |name| name).to_owned()
    }

    fn styles(&mut self) -> Result<(), Error> {
        let mut names = HashSet::new();
        for bytes in &self.contents.styles {
            let (number, name, face, is_known) = looks::style(bytes);
            if !is_known {
                self.losses.add(What::Style, How::Approximated, Place::Document);
            }
            let name: String = name.iter().map(|&byte| self.letters[usize::from(byte)]).collect();
            let name = if name.trim().is_empty() { "Style".to_owned() } else { name.trim().to_owned() };
            // There can be some with the same name.
            let mut own = name.clone();
            for n in 2.. {
                self.budget.work(1)?;
                if names.insert(own.clone()) {
                    break;
                }
                own = format!("{name} {n}");
            }
            let said = Look::default().with(&face).props(&self.font(face.font_or(0)));
            let chars = face.of(&said);
            let paras = ParaProps {
                alignment: face.alignment().map(|_| Look::default().with(&face).alignment()),
                ..ParaProps::default()
            };
            let paragraph = StyleId(self.styles.len() as u32);
            self.budget.memory(2 * size_of::<Style>())?;
            self.styles.push(Style { name: own, chars: chars.clone(), paras, ..Style::default() });
            self.known.insert(number, Known { face, paragraph, letters: None, chars });
        }
        Ok(())
    }

    /// The look with what its style says.
    pub(crate) fn whole(&self, look: Look) -> Look {
        self.known.get(&look.style).map_or(look, |style| look.with(&style.face))
    }

    pub(crate) fn paragraph_style(&self, number: u32) -> Option<StyleId> {
        self.known.get(&number).map(|style| style.paragraph)
    }

    pub(crate) fn alignment_of(&self, style: Option<StyleId>) -> Option<Alignment> {
        let own = style.and_then(|id| self.styles.get(id.0 as usize)?.paras.alignment);
        Some(own.unwrap_or_default())
    }

    fn chars_of(&self, style: Option<StyleId>) -> CharProps {
        style
            .and_then(|id| self.styles.get(id.0 as usize))
            .map_or_else(CharProps::default, |style| style.chars.clone())
    }

    /// All that is to be said of letters in a paragraph of this style.
    pub(crate) fn props(&self, look: Look, paragraph: Option<StyleId>) -> CharProps {
        let look = self.whole(look);
        look.props(&self.font(look.font)).beyond(&self.chars_of(paragraph), &self.plain)
    }

    /// The style and the look of letters in a paragraph of this style.
    pub(crate) fn chars(
        &mut self,
        look: Look,
        paragraph: Option<StyleId>,
    ) -> Result<(Option<StyleId>, CharProps), Error> {
        if let Some(known) = self.looks.get(&(look, paragraph)) {
            return Ok(known.clone());
        }
        self.budget.memory(400)?;
        let mut style = None;
        if self.paragraph_style(look.style) != paragraph
            && let Some(known) = self.known.get_mut(&look.style)
        {
            if known.letters.is_none() {
                self.budget.memory(size_of::<Style>())?;
                known.letters = Some(StyleId(self.styles.len() as u32));
                let name = format!("{} (letters)", self.styles[known.paragraph.0 as usize].name);
                let chars = known.chars.clone();
                self.styles.push(Style { name, kind: StyleKind::Character, chars, ..Style::default() });
            }
            style = known.letters;
        }
        let whole = self.whole(look);
        if let Some(how) = whole.lost() {
            self.losses.add(What::CharacterFormat, how, Place::Document);
        }
        if whole.is_marked {
            self.losses.add(What::Own, How::Dropped, Place::Document);
        }
        let base = self.chars_of(style).over(&self.chars_of(paragraph));
        let props = whole.props(&self.font(whole.font)).beyond(&base, &self.plain);
        self.looks.insert((look, paragraph), (style, props.clone()));
        Ok((style, props))
    }

    pub(crate) fn picture(&mut self, number: u32) -> Result<Option<PictureId>, Error> {
        if let Some(known) = self.used_pictures.get(&number) {
            return Ok(*known);
        }
        let bytes =
            self.contents.pictures.iter().find(|picture| picture.0 == number).map(|picture| picture.2);
        let picture = match bytes {
            Some(bytes) => pictures::dib(bytes, &mut self.budget)?,
            None => None,
        };
        let id = picture.map(|picture| {
            self.pictures.push(picture);
            PictureId(self.pictures.len() as u32 - 1)
        });
        self.used_pictures.insert(number, id);
        Ok(id)
    }

    /// The note that a number in the text is of.
    pub(crate) fn note(&mut self, number: u32) -> Result<Option<NoteId>, Error> {
        let Some(&cell) = self.notes.get(&number).filter(|_| self.used_notes.insert(number)) else {
            return Ok(None);
        };
        let is_new_page = std::mem::replace(&mut self.is_new_page, false);
        self.is_in_note = true;
        let story = self.story(cell, Stand::default(), 0);
        self.is_in_note = false;
        self.is_new_page = is_new_page;
        self.budget.memory(size_of::<Note>())?;
        let blocks = story?.into_iter().map(|one| Block::Paragraph(one.what)).collect();
        self.done_notes.push(Note { blocks, ..Note::default() });
        Ok(Some(NoteId(self.done_notes.len() as u32 - 1)))
    }

    /// Finds the notes: the cells of the areas behind that of the text, each by the number that it begins with.
    fn find_notes(&mut self) -> Vec<&'a Cell<'a>> {
        let mut others = Vec::new();
        for cell in self.contents.areas.iter().skip(1).flat_map(|area| area.rows.iter().flatten()) {
            let mark = |kind: u8| {
                let marks = cell.texts.first()?.marks();
                marks.take_while(|mark| mark.at == 0).filter(|mark| mark.kind == kind).last()
            };
            let number = mark(kind::NOTE).filter(|_| mark(kind::VALUE).is_some_and(|mark| mark.value == 15));
            match number.map(|mark| mark.value & 0xfff) {
                Some(number) if !self.notes.contains_key(&number) => {
                    self.notes.insert(number, cell);
                }
                _ => others.push(cell),
            }
        }
        others
    }

    fn document(&mut self, document: &mut Document) -> Result<(), Error> {
        let contents = self.contents;
        self.budget.memory(contents.areas.len() * 8)?;
        let others = self.find_notes();
        let Some(area) = contents.areas.first() else {
            // Some documents have no text at all.
            document.sections.push(Section {
                page: self.page(None),
                blocks: vec![empty()],
                ..Section::default()
            });
            return Ok(());
        };
        let spot = Spot::of(area);
        if spot.has_border() || spot.has_shade() {
            // What is around and behind the text of all pages.
            self.losses.add(What::Section, How::Dropped, Place::Byte(area.place as u64));
        }
        let usual = usual_room(area);
        let mut repeated = Vec::new();
        let mut single: BTreeMap<usize, Vec<&Area<'a>>> = BTreeMap::new();
        for area in &area.areas {
            self.budget.memory(64)?;
            let spot = Spot::of(area);
            if spot.repeats() {
                repeated.push(area);
            } else if spot.is_on(spot.page() as i64) {
                single.entry(spot.page()).or_default().push(area);
            } else {
                // It is on no page.
                self.losses.add(What::Object, How::Dropped, Place::Byte(area.place as u64));
            }
        }
        let width = spot.width - usual[0] - usual[1];
        let pieces = self.rows(area, -usual[0], width, true)?;
        self.is_new_page = false;
        let is_blank = area.rows.iter().flatten().all(is_blank_cell);
        let pieces = if single.is_empty() {
            pieces
        } else {
            self.losses.add(What::Object, How::Approximated, Place::Document);
            self.put_in(pieces, single, -usual[0], width, spot.height, is_blank)?
        };
        self.sections(document, pieces, &repeated, usual, spot)?;
        for cell in others.into_iter().chain(self.unused_notes()) {
            let is_blank = |letter: &u8| matches!(letter, b' ' | b'\r' | 0xff);
            if !cell.texts.iter().all(|text| text.letters.iter().all(is_blank)) {
                self.losses.add(What::Note, How::Dropped, Place::Byte(cell.place as u64));
            }
        }
        for (number, place, _) in &contents.pictures {
            if !self.used_pictures.contains_key(number) {
                self.losses.add(What::Picture, How::Dropped, Place::Byte(*place as u64));
            }
        }
        Ok(())
    }

    fn unused_notes(&self) -> Vec<&'a Cell<'a>> {
        self.notes
            .iter()
            .filter(|(number, _)| !self.used_notes.contains(number))
            .map(|(_, cell)| *cell)
            .collect()
    }

    /// Puts the areas that are on one page before or after the text of that page. Where the text is blank, they are all there is, with the
    /// room between them.
    fn put_in(
        &mut self,
        pieces: Vec<Piece>,
        areas: BTreeMap<usize, Vec<&Area<'a>>>,
        x: i64,
        width: i64,
        height: i64,
        is_blank: bool,
    ) -> Result<Vec<Piece>, Error> {
        if is_blank {
            let mut blocks = Vec::new();
            for (n, (_, areas)) in areas.into_iter().enumerate() {
                let mut made = self.areas(&areas, x, width, Some(0), 0)?;
                if n > 0 {
                    begin_page(&mut made);
                }
                join(&mut blocks, made, 0);
            }
            let blocks = blocks.into_iter().map(|what| Placed { what, from: 0, to: 0 }).collect();
            return Ok(vec![Piece { columns: 1, gap: 0, blocks }]);
        }
        let mut pieces = pieces;
        for (page, areas) in areas {
            let is_above = |area: &&Area<'a>| Spot::of(area).is_in_upper_half(height);
            let (above, below): (Vec<_>, Vec<_>) = areas.into_iter().partition(is_above);
            // Those below first, as they stand behind.
            for (areas, is_above) in [(below, false), (above, true)] {
                if areas.is_empty() {
                    continue;
                }
                let made = self.areas(&areas, x, width, None, 0)?;
                self.budget.work(pieces.iter().map(|piece| piece.blocks.len()).sum())?;
                insert(&mut pieces, made, page, is_above);
            }
        }
        Ok(pieces)
    }

    fn page(&self, usual: Option<([i64; 2], Spot)>) -> Page {
        let head = self.contents.head;
        let side = |at: usize| i64::from(long(head, at).cast_signed()).clamp(0, 100_000);
        let [width, height] = [side(0xc), side(0x10)];
        if width == 0 || height == 0 {
            return Page::default();
        }
        let [left, right] = usual.map_or([60; 2], |usual| usual.0);
        Page {
            width: Length::twips(width),
            height: Length::twips(height),
            margins: Sides {
                top: Length::twips(side(0x18)),
                right: Length::twips(side(0x1c) + right),
                bottom: Length::twips(side(0x20)),
                left: Length::twips(side(0x14) + left),
            },
            ..Page::default()
        }
    }

    fn sections(
        &mut self,
        document: &mut Document,
        pieces: Vec<Piece>,
        repeated: &[&Area<'a>],
        usual: [i64; 2],
        spot: Spot,
    ) -> Result<(), Error> {
        let head = self.contents.head;
        if long(head, 0x24) != 0 || long(head, 0x28) != 0 {
            // Every second page can have more margin at the left and above.
            self.losses.add(What::Section, How::Approximated, Place::Document);
        }
        let mut page = self.page(Some((usual, spot)));
        let first_page = word(head, 0x2c);
        self.is_new_page = false;
        let width = spot.width - usual[0] - usual[1];
        let mut bands = [Bands::default(), Bands::default()];
        let mut first_page_differs = false;
        for (n, bands) in bands.iter_mut().enumerate() {
            let is_footer = n == 1;
            let is_here = |area: &&&Area<'a>| Spot::of(area).is_in_upper_half(spot.height) != is_footer;
            let areas: Vec<&Area<'a>> = repeated.iter().filter(is_here).copied().collect();
            if areas.is_empty() {
                continue;
            }
            // From the third page on all is as on every later page, unless something begins later.
            let is_odd = !first_page.is_multiple_of(2);
            let on = |page: i64| -> Vec<&Area<'a>> {
                areas.iter().filter(|area| Spot::of(area).is_on(page)).copied().collect()
            };
            let of = |page: i64| {
                let later = || {
                    let pages = areas.iter().map(|area| Spot::of(area).page() as i64);
                    pages.filter(|other| *other > page && (other - page) % 2 == 0).min()
                };
                let there = on(page);
                if there.is_empty() { later().map(on).unwrap_or_default() } else { there }
            };
            let (first, odd, even) = (on(0), of(if is_odd { 2 } else { 3 }), of(if is_odd { 3 } else { 2 }));
            if areas.iter().any(|area| Spot::of(area).page() > 2) {
                self.losses.add(What::Header, How::Approximated, Place::Document);
            }
            for area in &areas {
                if ![&first, &odd, &even]
                    .iter()
                    .any(|some| some.iter().any(|other| other.place == area.place))
                {
                    self.losses.add(What::Header, How::Dropped, Place::Byte(area.place as u64));
                }
            }
            let same = |a: &[&Area<'a>], b: &[&Area<'a>]| {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.place == b.place)
            };
            let mut band = |areas: &[&Area<'a>]| -> Result<Vec<Block>, Error> {
                let made = self.areas(areas, -usual[0], width, None, 0)?;
                Ok(if made.is_empty() { vec![empty()] } else { made })
            };
            bands.other = Some(band(&odd)?);
            if !same(&odd, &even) {
                bands.even = Some(band(&even)?);
            }
            if !same(&first, if is_odd { &odd } else { &even }) {
                bands.first = Some(band(&first)?);
            }
            // The text goes around them.
            let spots = || areas.iter().map(|area| Spot::of(area)).filter(|area| 2 * area.width > spot.width);
            let most = Length::twips(spot.height * 2 / 5);
            if is_footer {
                let edge = spots().map(|area| spot.height - area.y).max().unwrap_or(0);
                let end = areas.iter().map(|area| Spot::of(area)).map(|area| area.y + area.height).max();
                page.footer = page.margins.bottom + Length::twips((spot.height - end.unwrap_or(0)).max(0));
                page.margins.bottom = page.margins.bottom + Length::twips(edge.max(0)).min(most);
            } else {
                let edge = spots().map(|area| area.y + area.height).max().unwrap_or(0);
                let start = areas.iter().map(|area| Spot::of(area).y).min().unwrap_or(0);
                page.header = page.margins.top + Length::twips(start.max(0));
                page.margins.top = page.margins.top + Length::twips(edge.max(0)).min(most);
            }
        }
        // Where one of them has its own for some pages, so has the other.
        let has = |of: fn(&Bands) -> bool, bands: &[Bands; 2]| bands.iter().any(of);
        let (has_first, has_even) = (has(|b| b.first.is_some(), &bands), has(|b| b.even.is_some(), &bands));
        let is_odd = !first_page.is_multiple_of(2);
        for bands in &mut bands {
            self.budget
                .memory(bands.other.iter().chain(&bands.even).map(|blocks| 2 * weight(blocks)).sum())?;
            if has_even && bands.even.is_none() {
                bands.even.clone_from(&bands.other);
            }
            if has_first && bands.first.is_none() {
                bands.first.clone_from(if is_odd { &bands.other } else { &bands.even });
                bands.first = bands.first.take().or_else(|| bands.other.clone());
            }
        }
        document.even_pages_differ = has_even;
        first_page_differs |= has_first;
        let mut bands = Some(bands);
        let mut pieces = pieces;
        if pieces.is_empty() {
            pieces.push(Piece { columns: 1, gap: 0, blocks: Vec::new() });
        }
        for (n, piece) in pieces.into_iter().enumerate() {
            self.budget.memory(size_of::<Section>())?;
            let [headers, footers] = bands.take().unwrap_or_default();
            let mut blocks = merged(piece.blocks.into_iter().map(|one| one.what).collect());
            if !matches!(blocks.last(), Some(Block::Paragraph(_))) {
                blocks.push(empty());
            }
            document.sections.push(Section {
                start: if n == 0 { SectionStart::Page } else { SectionStart::Continuous },
                page,
                columns: Columns {
                    count: piece.columns.clamp(1, 45) as u16,
                    gap: if piece.columns > 1 { Length::twips(piece.gap) } else { Columns::default().gap },
                    ..Columns::default()
                },
                first_page: Some(first_page.into()).filter(|&number| n == 0 && number > 1),
                first_page_differs: n == 0 && first_page_differs,
                headers,
                footers,
                blocks,
                ..Section::default()
            });
        }
        Ok(())
    }
}

fn empty() -> Block {
    Block::Paragraph(Paragraph::default())
}

/// About how much memory blocks take.
fn weight(blocks: &[Block]) -> usize {
    let one = |block: &Block| match block {
        Block::Paragraph(paragraph) => {
            size_of::<Paragraph>() + paragraph.inlines.len() * (size_of::<Inline>() + 80)
        }
        Block::Table(table) => {
            table.rows.iter().flat_map(|row| &row.cells).map(|cell| 200 + weight(&cell.blocks)).sum()
        }
    };
    blocks.iter().map(one).sum()
}

/// Lets the first of these begin a page.
fn begin_page(blocks: &mut Vec<Block>) {
    if !matches!(blocks.first(), Some(Block::Paragraph(_))) {
        blocks.insert(0, Block::Paragraph(room(0)));
    }
    if let Some(Block::Paragraph(first)) = blocks.first_mut() {
        first.props.page_break_before = Some(true);
    }
}

/// Puts blocks before or after the text of a page.
fn insert(pieces: &mut Vec<Piece>, mut made: Vec<Block>, page: usize, is_above: bool) {
    // The first that begins on that page, or else on a later one.
    let is_later = |one: &Placed<Block>| if is_above { one.from >= page } else { one.from > page };
    let mut place = None;
    for (n, piece) in pieces.iter().enumerate() {
        if let Some(at) = piece.blocks.iter().position(is_later) {
            place = Some((n, at));
            break;
        }
    }
    let is_found = place.is_some();
    let last = pieces.len() - 1;
    let (n, mut at) = place.unwrap_or((last, pieces[last].blocks.len()));
    if pieces[n].columns > 1 {
        // It is wider than a column.
        let blocks = made.into_iter().map(|what| Placed { what, from: page, to: page }).collect();
        let n = if is_above && at == 0 { n } else { n + 1 };
        pieces.insert(n, Piece { columns: 1, gap: 0, blocks });
        return;
    }
    let blocks = &mut pieces[n].blocks;
    // What goes on on the next page would take them along.
    if !is_above && at > 0 && blocks[at - 1].to > page && blocks[at - 1].from == page {
        at -= 1;
    }
    if is_above
        && is_found
        && let Some(Block::Paragraph(next)) = blocks.get_mut(at).map(|one| &mut one.what)
        && next.props.page_break_before == Some(true)
    {
        next.props.page_break_before = None;
        begin_page(&mut made);
    }
    // Tables do not touch those that were there.
    let is_table = |one: Option<&Block>| matches!(one, Some(Block::Table(_)));
    if is_table(made.first()) && at > 0 && is_table(blocks.get(at - 1).map(|one| &one.what)) {
        made.insert(0, Block::Paragraph(room(0)));
    }
    if is_table(made.last()) && is_table(blocks.get(at).map(|one| &one.what)) {
        made.push(Block::Paragraph(room(0)));
    }
    let made = made.into_iter().map(|what| Placed { what, from: page, to: page });
    blocks.splice(at..at, made);
}
