//! From a file of Paige to a document.

use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, Unit, What};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::{
    Bands, Block, Break, CharProps, Document, Field, FieldKind, Inline, InlineKind, Note, NoteId, NoteKind,
    ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Section,
};

use crate::file::File;
use crate::looks::{ALL_SMALL, BOLD, HIDDEN, ITALIC, Look, OUTLINE, OVERLINE, SHADOW, color};
use crate::story::{Object, Story, stories};

/// Kinds of things in the text: a picture of the Macintosh, and those of Mariner Write.
const PICTURE: i64 = 20;
const PAGE_NUMBER: i64 = 0x1_0019;
const NOTE: i64 = 0x9_001e;
const NOTE_NUMBER: i64 = 0x1_001f;
/// What a font is where a file has none.
const USUAL_FONT: &str = "Times New Roman";
const USUAL_SIZE: Length = Length::points(12);
const USUAL_TAB: i64 = 24;
/// The first and the last code that a font with signs has.
const SIGNS: u32 = 0xf000;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.len())?;
    let (stories, is_cut) = stories(file, &mut budget)?;
    let mut reader = Reader {
        budget,
        losses: Losses::new(),
        document: Document::default(),
        usual: CharProps::default(),
        fonts: Vec::new(),
        notes: HashMap::new(),
        inlines: Vec::new(),
        blocks: Vec::new(),
        place: 0,
    };
    if is_cut {
        reader.losses.add(What::Damage, How::Dropped, Place::Document);
    }
    // Every file has a first record, but it may be cut off behind it.
    let Some((body, others)) = stories.split_first() else { return Err(Error::NotThisFormat) };
    reader.usual = usual(body);
    let mut section = Section::default();
    if let Some([width, height]) = body.print.and_then(paper) {
        (section.page.width, section.page.height) = (width, height);
    }
    // Notes are found by their numbers.
    let mut rest = Vec::new();
    for story in others {
        match story.first_object().filter(|object| object.kind == NOTE_NUMBER) {
            Some(object) => {
                let number = digits(object.shown);
                let blocks = reader.story(story)?;
                let id = NoteId(reader.document.notes.len() as u32);
                reader.document.notes.push(Note { kind: NoteKind::Footnote, mark: None, blocks });
                reader.notes.insert(number, id);
            }
            None => rest.push(story),
        }
    }
    section.blocks = reader.story(body)?;
    for story in rest {
        // Which one it is, a file does not say in a way that is known. The one with the number of the page is below every page, and
        // another one is that of the first page.
        let has_number = story.first_object().is_some_and(|object| object.kind == PAGE_NUMBER);
        let blocks = reader.story(story)?;
        let bands = &mut section.footers;
        let is_free = if has_number { bands.other.is_none() } else { bands.first.is_none() };
        let how = if is_free { How::Approximated } else { How::Dropped };
        reader.losses.add(What::Header, how, Place::Byte(story.place as u64));
        match (is_free, has_number) {
            (true, true) => bands.other = Some(blocks),
            (true, false) => bands.first = Some(blocks),
            _ => {}
        }
    }
    match &mut section.footers {
        // The only one there is, is on all pages.
        bands @ Bands { other: None, first: Some(_), .. } => bands.other = bands.first.take(),
        bands => section.first_page_differs = bands.first.is_some(),
    }
    let tab = body.formats.first().map_or(USUAL_TAB, |format| format.tab);
    let tab = if (1..=1000).contains(&tab) { tab } else { USUAL_TAB };
    reader.document.default_tab = Some(Length::new(tab, Unit::per_inch(body.dots as u32)));
    reader.document.default_chars = reader.usual;
    reader.document.sections.push(section);
    Ok((reader.document, reader.losses))
}

/// The number that a thing in the text shows.
fn digits(shown: &[u8]) -> u32 {
    let digits = shown.iter().take_while(|byte| byte.is_ascii_digit()).take(6);
    digits.fold(0, |sum, digit| 10 * sum + u32::from(digit - b'0'))
}

/// The paper in a print record of the Macintosh: the dots of an inch, and the edges of the paper in them.
fn paper(record: &[u8]) -> Option<[Length; 2]> {
    let word = |at: usize| record.get(at..at + 2).map(|two| i16::from_be_bytes([two[0], two[1]]));
    let side = |dots: usize, from: usize, to: usize| {
        let dots = word(dots).filter(|dots| (36..=1200).contains(dots))?;
        let len = i64::from(word(to)?) - i64::from(word(from)?);
        let inch = i64::from(dots);
        (2 * inch..=50 * inch).contains(&len).then(|| Length::new(len, Unit::per_inch(dots as u32)))
    };
    Some([side(6, 18, 22)?, side(4, 16, 20)?])
}

/// The look that most letters have.
fn usual(story: &Story<'_>) -> CharProps {
    let mut counts = HashMap::new();
    for (at, &(from, look)) in story.look_runs.iter().enumerate() {
        let to = story.look_runs.get(at + 1).map_or(from, |next| next.0);
        if let Some(look) = story.looks.get(look) {
            *counts.entry((look.font, look.size())).or_insert(0) += to.saturating_sub(from);
        }
    }
    let most = counts.into_iter().max_by_key(|&(look, count)| (count, std::cmp::Reverse(look)));
    let (font, size) = most.map_or((0, None), |(look, _)| look);
    let name = story.fonts.get(font).map(|font| font.known(story.is_windows).0);
    let name = name.filter(|name| !name.is_empty()).unwrap_or_else(|| USUAL_FONT.to_owned());
    CharProps { font: Some(name.into()), size: Some(size.unwrap_or(USUAL_SIZE)), ..CharProps::default() }
}

/// A font of the text that is read: its name if it is not the usual one, its letters, and whether these are signs.
struct Font {
    name: Option<Arc<str>>,
    page: u16,
    has_signs: bool,
    is_of_menus: bool,
}

struct Reader {
    budget: Budget,
    losses: Losses,
    document: Document,
    usual: CharProps,
    /// The fonts of the text that is read now.
    fonts: Vec<Font>,
    /// The notes by the numbers they show.
    notes: HashMap<u32, NoteId>,
    /// The paragraph that is not whole yet, and the ones before it.
    inlines: Vec<Inline>,
    blocks: Vec<Block>,
    /// Where in the file it is.
    place: usize,
}

impl Story<'_> {
    /// The first thing in it that is no text.
    fn first_object(&self) -> Option<&Object<'_>> {
        let looks = self.look_runs.iter().filter_map(|&(_, look)| self.looks.get(look));
        looks.filter_map(|look| self.objects.get(&look.object?)).next()
    }
}

impl Reader {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Byte(self.place as u64));
    }

    /// The paragraphs of a text.
    fn story(&mut self, story: &Story<'_>) -> Result<Vec<Block>, Error> {
        self.place = story.place;
        if story.is_damaged {
            self.lose(What::Damage, How::Dropped);
        }
        let usual = self.usual.font.clone();
        self.fonts = story
            .fonts
            .iter()
            .map(|font| {
                let (name, page, has_signs) = font.known(story.is_windows);
                let is_said = !name.is_empty() && usual.as_deref() != Some(&*name);
                let is_of_menus = !story.is_windows && name == "Chicago";
                Font { name: is_said.then(|| name.into()), page, has_signs, is_of_menus }
            })
            .collect();
        let formats = story.formats.iter().map(|format| (format.props(story.dots), format.has_more()));
        let formats = formats.collect::<Vec<_>>();
        self.budget.work(story.len() + story.look_runs.len() + story.format_runs.len())?;

        let mut looks = story.look_runs.iter().copied().peekable();
        let mut paras = story.format_runs.iter().copied().peekable();
        let (mut look, mut props) = (Look::default(), CharProps::default());
        let (mut format, mut start, mut is_placed) = (ParaProps::default(), 0, false);
        for &(place, part) in &story.parts {
            let mut at = 0;
            while at < part.len() {
                self.place = place + at;
                // The look that holds here, and the one of the paragraph.
                while let Some((_, number)) = looks.next_if(|run| run.0 <= start + at) {
                    look = story.looks.get(number).cloned().unwrap_or_default();
                    props = self.props(&look);
                    is_placed = false;
                }
                while let Some((_, number)) = paras.next_if(|run| run.0 <= start + at) {
                    let (props, has_more) = formats.get(number).cloned().unwrap_or_default();
                    format = props;
                    if has_more {
                        self.lose(What::ParagraphFormat, How::Dropped);
                    }
                }
                let next = looks.peek().map_or(part.len(), |run| run.0 - start).min(part.len());
                let is_letter = |byte: &u8| *byte >= b' ' && *byte != 0x7f;
                let letters = part[at..next].iter().take_while(|byte| is_letter(byte)).count();
                if let Some(object) = look.object.and_then(|object| story.objects.get(&object)) {
                    // Two letters stand for it, which may be in two parts of the text.
                    if !mem::replace(&mut is_placed, true) {
                        self.object(object, story, &props)?;
                    }
                    at = next.max(at + 1);
                } else if letters > 0 {
                    self.letters(&part[at..at + letters], &look, &props)?;
                    at += letters;
                } else {
                    let around = [at.checked_sub(1).map(|at| &part[at]), part.get(at + 1)];
                    self.sign(part[at], around, &look, &format, &props)?;
                    at += 1;
                }
            }
            start += part.len();
        }
        if !self.inlines.is_empty() || self.blocks.is_empty() {
            self.end(&format, &props)?;
        }
        Ok(mem::take(&mut self.blocks))
    }

    /// How letters look, beyond what is usual.
    fn props(&mut self, look: &Look) -> CharProps {
        let on = |effect: usize| look.has(effect).then_some(true);
        let props = CharProps {
            font: self.fonts.get(look.font).and_then(|font| font.name.clone()),
            size: look.size().filter(|&size| self.usual.size != Some(size)),
            bold: on(BOLD),
            italic: on(ITALIC),
            outline: on(OUTLINE),
            shadow: on(SHADOW),
            hidden: on(HIDDEN),
            underline: look.underline(),
            strike: look.strike(),
            capitals: look.capitals(),
            position: look.position(),
            spacing: look.spacing(),
            color: color(look.color, 0),
            background: color(look.back, 0xffff),
            ..CharProps::default()
        };
        // Bold and shadowed letters come with a point less between them, for the point that the Macintosh makes them wider.
        let is_wide = look.has(BOLD) || look.has(SHADOW);
        if look.extra != 0 && !is_wide || look.has(OVERLINE) || look.has(ALL_SMALL) {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        if look.underlines() > 1 {
            self.lose(What::CharacterFormat, How::Approximated);
        }
        props
    }

    /// Letters that look the same.
    fn letters(&mut self, bytes: &[u8], look: &Look, props: &CharProps) -> Result<(), Error> {
        let font = self.fonts.get(look.font);
        let (page, has_signs) = font.map_or((charset::MAC_ROMAN, false), |font| (font.page, font.has_signs));
        let sign = |&byte: &u8| match byte {
            b' ' => ' ',
            _ => char::from_u32(SIGNS + u32::from(byte)).unwrap_or(charset::UNKNOWN),
        };
        let text = match page {
            _ if has_signs => bytes.iter().map(sign).collect(),
            charset::MAC_ROMAN => charset::mac_roman_text(bytes),
            10_001..=10_100 => charset::mac_text(page, bytes).into_owned(),
            _ => charset::decode(page, bytes).into_owned(),
        };
        if text.contains(charset::UNKNOWN) {
            self.lose(What::Character, How::Replaced);
        }
        self.budget.memory(text.len())?;
        if let Some(Inline { props: last, kind: InlineKind::Text(said), .. }) = self.inlines.last_mut()
            && last == props
        {
            said.push_str(&text);
            return Ok(());
        }
        self.put(InlineKind::Text(text), props)
    }

    /// A code below those of letters.
    fn sign(
        &mut self,
        byte: u8,
        [before, after]: [Option<&u8>; 2],
        look: &Look,
        format: &ParaProps,
        props: &CharProps,
    ) -> Result<(), Error> {
        match byte {
            b'\r' => self.end(format, props),
            // The lines of another system end with two.
            b'\n' if before == Some(&b'\r') => Ok(()),
            b'\n' => self.put(InlineKind::LineBreak, props),
            b'\t' => self.put(InlineKind::Tab, props),
            0x0c => self.put(InlineKind::Break(Break::Page), props),
            // Tables of Mariner Write: the end of a cell, and that of a row behind its last cell. How wide cells are is not known.
            0x07 => {
                self.lose(What::Table, How::Approximated);
                if after == Some(&0x06) { Ok(()) } else { self.put(InlineKind::Tab, props) }
            }
            0x06 => self.end(format, props),
            // Signs that only the font of the menus has.
            0x11..=0x14 if self.fonts.get(look.font).is_some_and(|font| font.is_of_menus) => {
                let sign = mac_font::CHICAGO_SIGNS[usize::from(byte - 0x11)];
                self.put(InlineKind::Text(sign.to_string()), props)
            }
            // A place where a word may be parted.
            0x1f => self.put(InlineKind::Text("\u{ad}".to_owned()), props),
            _ => {
                self.lose(What::Character, How::Dropped);
                Ok(())
            }
        }
    }

    /// Something that stands in place of the letters.
    fn object(&mut self, object: &Object<'_>, story: &Story<'_>, props: &CharProps) -> Result<(), Error> {
        match object.kind {
            PICTURE if object.data.len() > 10 => {
                self.budget.memory(object.data.len() + size_of::<Picture>())?;
                let id = PictureId(self.document.pictures.len() as u32);
                self.document.pictures.push(Picture { kind: PictureKind::Pict, data: object.data.into() });
                let side = |dots: i64| {
                    (1..=10_000).contains(&dots).then(|| Length::new(dots, Unit::per_inch(story.dots as u32)))
                };
                let [width, height] = object.size.map(side);
                self.put(
                    InlineKind::Picture(PlacedPicture { width, height, ..PlacedPicture::new(id) }),
                    props,
                )
            }
            PAGE_NUMBER => {
                // Two numbers are that of the page and how many there are.
                let field = |kind| InlineKind::Field(Field { kind, result: Vec::new() });
                self.put(field(FieldKind::PageNumber), props)?;
                let shown = object.shown.split(|&byte| byte == 0).next().unwrap_or_default();
                if let Some(at) = shown.iter().position(|byte| !byte.is_ascii_digit()) {
                    let between = shown[at..].iter().take_while(|byte| !byte.is_ascii_digit());
                    let between = between.copied().collect::<Vec<_>>();
                    let is_last = at + between.len() == shown.len();
                    self.put(InlineKind::Text(charset::mac_roman_text(&between)), props)?;
                    if !is_last {
                        self.put(field(FieldKind::PageCount), props)?;
                    }
                }
                Ok(())
            }
            NOTE if self.notes.contains_key(&digits(object.shown)) => {
                let id = self.notes[&digits(object.shown)];
                // A note hangs at one place.
                self.notes.remove(&digits(object.shown));
                self.put(InlineKind::Note(id), props)
            }
            NOTE_NUMBER => self.put(InlineKind::NoteNumber, props),
            _ => {
                let is_picture = object.size[1] > 0;
                self.lose(if is_picture { What::Picture } else { What::Object }, How::Dropped);
                Ok(())
            }
        }
    }

    fn put(&mut self, kind: InlineKind, props: &CharProps) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        self.inlines.push(Inline { props: props.clone(), ..Inline::new(kind) });
        Ok(())
    }

    /// The end of a paragraph.
    fn end(&mut self, format: &ParaProps, props: &CharProps) -> Result<(), Error> {
        self.budget.memory(size_of::<Block>())?;
        let inlines = mem::take(&mut self.inlines);
        let paragraph =
            Paragraph { props: format.clone(), inlines, mark: props.clone(), ..Paragraph::default() };
        self.blocks.push(Block::Paragraph(paragraph));
        Ok(())
    }
}
