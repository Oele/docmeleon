//! From the lines of a text to paragraphs.

use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Losses, Place, What};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::*;

use crate::file::{File, u32_at};
use crate::items::{Item, Items, kind};
use crate::lines::{self, Lines, OTHER_HEAD, Piece, sign};
use crate::looks::{self, State};

/// Frames can have frames in them, and notes too. No document has more than a few in each other.
const DEEPEST: usize = 6;
/// Where a picture is in its piece, and where its length.
const PICTURE: usize = 100;
const PICTURE_LEN: usize = 96;
/// What a variable stands for: at this place of it.
const VARIABLE_KIND: usize = 44;
/// A number before a paragraph: which it is, and whether it is shown.
const NUMBER: usize = 8;
const NUMBER_SHOWN: usize = 16;
/// A reference to a place shows the number of its page, or else what it is and the number of that.
const SHOWS: usize = 7;
const PAGE: u8 = 2;

/// What makes a document of a file.
pub(crate) struct Reader<'f> {
    pub(crate) file: &'f File<'f>,
    pub(crate) items: &'f Items,
    /// Where the blocks of the file start.
    pub(crate) starts: Vec<usize>,
    /// The names of what is numbered, by their numbers.
    pub(crate) names: Vec<(u16, String)>,
    pub(crate) document: Document,
    pub(crate) losses: Losses,
    pub(crate) budget: Budget,
    /// The pictures that are in the document already, by the numbers of their things.
    pub(crate) pictures: Vec<(u16, PictureId)>,
    /// The fonts without a name that were told.
    pub(crate) lost_fonts: Vec<u16>,
    /// How many paragraphs of the chapters are read.
    pub(crate) paragraph: u64,
    /// The number of the chapter that is being read, and how many pages it had.
    pub(crate) chapter: (u16, u16),
    /// The number of the note that is being read, until it was found in its text, and what stands there if it is another.
    pub(crate) note_number: Option<u32>,
    pub(crate) note_mark: Option<Arc<str>>,
}

/// Which text something is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    Chapter,
    /// A header, a footer or a frame.
    Other,
    Note,
}

/// A text that is being read.
#[derive(Default)]
struct Story<'i> {
    blocks: Vec<Block>,
    /// The headers and footers that are named before the first new page.
    bands: Vec<u16>,
    pages: usize,
    state: State,
    ruler: Option<Item<'i>>,
    /// Where the next paragraph starts, if not below the last one.
    starts_on: Option<Break>,
    /// The number of the next paragraph.
    label: Option<Item<'i>>,
    /// What is read of a paragraph.
    line: Line,
}

/// A paragraph that is being made.
#[derive(Default)]
struct Line {
    inlines: Vec<Inline>,
    /// Letters that are not in it yet.
    letters: Vec<u8>,
    /// How the first of it looks, by which the paragraph stands.
    first: Option<State>,
    /// The room between lines that most of its letters have, and by how many more than the others.
    spacing: Option<(i32, usize)>,
    /// The variables in it that have no end yet: where each starts, and what it is if it is no text of the document's own.
    open: Vec<(usize, Option<Works>)>,
    /// What stands before the paragraph: the frames that hang on it.
    before: Vec<Block>,
    label: Option<Label>,
}

/// What the program works out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Works {
    /// The date of the last change, and the time.
    Date,
    Time,
    PagesOfChapter,
    Chapter,
    Pages,
    Page,
    Unknown,
}

impl<'f> Reader<'f> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    /// The paragraphs of a text that is no chapter.
    pub(crate) fn other(&mut self, item: &Item<'_>, of: Of, depth: usize) -> Result<Vec<Block>, Error> {
        let Some(piece) = item.piece().filter(|_| depth < DEEPEST) else {
            self.lose(What::Damage, How::Dropped);
            return Ok(Vec::new());
        };
        self.text(piece, OTHER_HEAD, of, depth).map(|text| text.0)
    }

    /// The paragraphs of a text, and the headers and footers that it names on its first page.
    pub(crate) fn text(
        &mut self,
        piece: u16,
        head: usize,
        of: Of,
        depth: usize,
    ) -> Result<(Vec<Block>, Vec<u16>), Error> {
        let file = self.file;
        let bytes = file.piece(piece, &self.starts, &mut self.budget)?;
        self.budget.work(bytes.len())?;
        let mut story: Story<'f> = Story::default();
        let mut lines = Lines::new(&bytes, head);
        for line in &mut lines {
            self.flush_if(&mut story, line.state.is_some() || line.look.is_some())?;
            if !story.state.start(&line) {
                self.lose(What::Unknown, How::Dropped);
            }
            let mut text = line.text;
            while let Some((next, rest)) = lines::piece(text) {
                text = rest;
                match next {
                    Piece::Letters(letters) => story.line.letters.extend(letters),
                    Piece::High(letter) => story.line.letters.push(letter),
                    Piece::Sign(sign, number) => {
                        self.flush(&mut story)?;
                        self.sign(sign, number, of, depth, &mut story)?;
                    }
                }
            }
        }
        if !lines.is_whole {
            self.lose(What::Damage, How::Dropped);
        }
        self.flush(&mut story)?;
        if !story.line.inlines.is_empty() || !story.line.before.is_empty() || story.blocks.is_empty() {
            self.end_paragraph(of, &mut story)?;
        }
        Ok((story.blocks, story.bands))
    }

    fn flush_if(&mut self, story: &mut Story<'f>, changes: bool) -> Result<(), Error> {
        if changes { self.flush(story) } else { Ok(()) }
    }

    /// Puts the letters that were read into the paragraph.
    fn flush(&mut self, story: &mut Story<'f>) -> Result<(), Error> {
        if story.line.letters.is_empty() {
            return Ok(());
        }
        let bytes = std::mem::take(&mut story.line.letters);
        let spacing = story.state.spacing;
        story.line.spacing = Some(match story.line.spacing {
            Some((most, more)) if most == spacing => (most, more.saturating_add(bytes.len())),
            Some((most, more)) if more >= bytes.len() => (most, more - bytes.len()),
            Some((_, more)) => (spacing, bytes.len() - more),
            None => (spacing, bytes.len()),
        });
        self.budget.memory(bytes.len())?;
        let mut text = self.letters(&bytes, story.state.font);
        if story.state.has(looks::SMALL_LETTERS) {
            text = text.to_lowercase();
        }
        self.put(InlineKind::Text(text), story)
    }

    fn letters(&mut self, bytes: &[u8], font: u16) -> String {
        let mut text = String::new();
        if mac_font::has_signs(font) {
            let of_sign = |&byte: &u8| match byte {
                0 | b' ' => ' ',
                _ => char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN),
            };
            return bytes.iter().map(of_sign).collect();
        }
        let page = mac_font::page(font).unwrap_or(charset::MAC_ROMAN);
        let is_control = |byte: &u8| *byte < b' ' || *byte == 0x7f;
        for part in bytes.split_inclusive(is_control) {
            let (letters, last) = match part.split_last() {
                Some((last, letters)) if is_control(last) => (letters, Some(*last)),
                _ => (part, None),
            };
            text += &charset::mac_text(page, letters);
            match last {
                Some(0) => text.push(' '),
                Some(code @ 0x11..=0x14) => text.push(mac_font::CHICAGO_SIGNS[usize::from(code) - 0x11]),
                Some(_) => self.lose(What::Character, How::Dropped),
                None => {}
            }
        }
        if text.contains(charset::UNKNOWN) {
            self.lose(What::Character, How::Replaced);
        }
        text
    }

    /// Puts something into the paragraph that looks as the text does there.
    fn put(&mut self, kind: InlineKind, story: &mut Story<'f>) -> Result<(), Error> {
        let state = &story.state;
        story.line.first.get_or_insert(*state);
        if mac_font::name(state.font).is_none() && !self.lost_fonts.contains(&state.font) {
            self.budget.memory(2)?;
            self.budget.work(self.lost_fonts.len())?;
            self.lost_fonts.push(state.font);
            self.lose(What::Font, How::Dropped);
        }
        let props = state.chars().beyond(&self.document.default_chars, &looks::plain());
        let len = story.line.inlines.len();
        let is_apart = story.line.open.last().is_some_and(|open| open.0 >= len);
        if let InlineKind::Text(text) = &kind
            && !is_apart
            && let Some(Inline { props: last_props, kind: InlineKind::Text(last), .. }) =
                story.line.inlines.last_mut()
            && *last_props == props
        {
            last.push_str(text);
            return Ok(());
        }
        self.budget.memory(size_of::<Inline>())?;
        story.line.inlines.push(Inline { props, ..Inline::new(kind) });
        Ok(())
    }

    fn put_text(&mut self, text: &str, story: &mut Story<'f>) -> Result<(), Error> {
        self.budget.memory(text.len())?;
        self.put(InlineKind::Text(text.to_owned()), story)
    }

    fn sign(
        &mut self,
        sign: u8,
        number: u32,
        of: Of,
        depth: usize,
        story: &mut Story<'f>,
    ) -> Result<(), Error> {
        let items = self.items;
        let item = items.get(number as u16);
        let of_kind = |kind: u8| item.filter(|item| item.kind == kind);
        match sign {
            sign::PARAGRAPH | sign::NUMBERED_PARAGRAPH => {
                let label = story.label.take().filter(|_| sign == sign::NUMBERED_PARAGRAPH);
                if let Some(label) = label.filter(|label| label.byte(NUMBER_SHOWN) != 0) {
                    let props = story.state.chars().beyond(&self.document.default_chars, &looks::plain());
                    let text = format!("{}. ", label.word(NUMBER));
                    let inlines = vec![Inline { props, ..Inline::text(text) }];
                    self.budget.memory(size_of::<Inline>())?;
                    story.line.label = Some(Label { inlines, item: None });
                    self.lose(What::List, How::Approximated);
                }
            }
            sign::PARAGRAPH_END => self.end_paragraph(of, story)?,
            sign::NEW_PAGE | sign::NEW_COLUMN => {
                self.end_paragraph(of, story)?;
                story.pages += usize::from(sign == sign::NEW_PAGE);
                story.starts_on = Some(if sign == sign::NEW_PAGE { Break::Page } else { Break::Column });
            }
            sign::NUMBER_NEXT => {
                self.end_paragraph(of, story)?;
                story.label = of_kind(kind::NUMBER);
            }
            sign::TAB => self.put(InlineKind::Tab, story)?,
            sign::NEW_LINE => self.put(InlineKind::LineBreak, story)?,
            sign::HARD_SPACE => self.put_text("\u{a0}", story)?,
            sign::HYPHEN => self.put_text("-", story)?,
            // Those that the program put there itself are left to the program that shows the document.
            sign::SOFT_HYPHEN if story.state.has(looks::HYPHENATION) => {}
            sign::SOFT_HYPHEN => self.put_text("\u{ad}", story)?,
            sign::RULER => {
                // It ends the paragraph before it as well, if there is anything in that.
                if !story.line.inlines.is_empty() || story.line.label.is_some() {
                    self.end_paragraph(of, story)?;
                }
                story.ruler = of_kind(kind::RULER);
            }
            // What a look or an entry of the contents changes stands in the text as well.
            sign::LOOK | sign::ENTRY => {}
            sign::FOR_CONTENTS => self.lose(What::Own, How::Dropped),
            sign::HEADER | sign::FOOTER if of == Of::Chapter && story.pages == 0 => {
                self.budget.memory(2)?;
                story.bands.push(number as u16);
            }
            sign::HEADER | sign::FOOTER => self.lose(What::Header, How::Dropped),
            sign::REMARK => self.lose(What::Comment, How::Dropped),
            sign::FOOTNOTE | sign::ENDNOTE => match item.filter(|_| of != Of::Note) {
                Some(item) => {
                    let kind = if sign == sign::ENDNOTE { NoteKind::Endnote } else { NoteKind::Footnote };
                    let note = self.note(&item, kind, depth)?;
                    self.put(InlineKind::Note(note), story)?;
                    // The file does not say that its number is raised.
                    if let Some(sign) = story.line.inlines.last_mut() {
                        sign.props.position.get_or_insert(Position::Super);
                    }
                }
                None => self.lose(What::Note, How::Dropped),
            },
            sign::FRAME | sign::OTHER_FRAME => match item {
                Some(item) => {
                    self.lose(What::Object, How::Approximated);
                    let blocks = self.other(&item, Of::Other, depth + 1)?;
                    self.budget.memory(blocks.len() * size_of::<Block>())?;
                    story.line.before.extend(blocks);
                }
                None => self.lose(What::Object, How::Dropped),
            },
            sign::PICTURE => self.put_picture(of_kind(kind::PICTURE), story)?,
            sign::TARGET => {
                let name: Arc<str> = target_name(number as u16).into();
                self.budget.memory(2 * size_of::<Inline>() + name.len())?;
                for end in [Bookmark::Start(name.clone()), Bookmark::End(name)] {
                    story.line.inlines.push(Inline::new(InlineKind::Bookmark(end)));
                }
            }
            sign::REFERENCE => self.reference(of_kind(kind::REFERENCE), story)?,
            sign::VARIABLE => {
                let of = of_kind(kind::USE).and_then(|used| items.get(used.word(0)));
                if let Some(picture) = of.filter(|of| of.kind == kind::PICTURE) {
                    self.put_picture(Some(picture), story)?;
                }
                self.budget.memory(16)?;
                let works = of.filter(|of| of.kind == kind::VARIABLE).and_then(|of| works(&of));
                story.line.open.push((story.line.inlines.len(), works));
            }
            sign::VARIABLE_END => self.end_variable(story)?,
            sign::HIDDEN_LABEL_END if of == Of::Note => self.note_label(story)?,
            _ => {
                let before = story.state;
                match story.state.sign(sign, number) {
                    true => {
                        if let Some(what) = story.state.lost_since(&before) {
                            self.lose(what, How::Dropped);
                        }
                    }
                    false => self.lose(What::Unknown, How::Dropped),
                }
            }
        }
        Ok(())
    }

    fn end_paragraph(&mut self, of: Of, story: &mut Story<'f>) -> Result<(), Error> {
        let mut line = std::mem::take(&mut story.line);
        let mut state = line.first.unwrap_or(story.state);
        state.spacing = line.spacing.map_or(state.spacing, |spacing| spacing.0);
        let mut props = story.ruler.as_ref().map(looks::paras).unwrap_or_default();
        let tabs = story.ruler.as_ref().map(looks::tabs).unwrap_or_default();
        self.budget.memory(size_of::<Block>() + tabs.len() * size_of::<TabStop>())?;
        self.budget.work(1 + tabs.len())?;
        props.tabs = Some(tabs).filter(|tabs| !tabs.is_empty());
        props.alignment = Some(state.alignment()).filter(|&edges| edges != Alignment::Left);
        props.line_spacing = Some(state.line_spacing()).filter(|&spacing| spacing != LineSpacing::default());
        props.hyphenation = state.has(looks::HYPHENATION).then_some(true);
        if line.open.iter().any(|open| open.1.is_some()) {
            self.lose(What::Field, How::Replaced);
        }
        let mut paragraph = Paragraph {
            props,
            label: line.label,
            inlines: line.inlines,
            mark: story.state.chars().beyond(&self.document.default_chars, &looks::plain()),
            ..Paragraph::default()
        };
        let first = match line.before.first_mut() {
            Some(Block::Paragraph(first)) => first,
            _ => &mut paragraph,
        };
        match story.starts_on.take() {
            Some(Break::Page) => first.props.page_break_before = Some(true),
            Some(Break::Column) => {
                self.budget.memory(size_of::<Inline>())?;
                first.inlines.insert(0, Inline::new(InlineKind::Break(Break::Column)));
            }
            None => {}
        }
        story.blocks.append(&mut line.before);
        story.blocks.push(Block::Paragraph(paragraph));
        self.paragraph += u64::from(of == Of::Chapter);
        Ok(())
    }

    /// A variable ends: what it showed becomes what the field showed, if the program works it out.
    fn end_variable(&mut self, story: &mut Story<'f>) -> Result<(), Error> {
        let Some((start, Some(works))) = story.line.open.pop() else { return Ok(()) };
        let mut shown = story.line.inlines.split_off(start.min(story.line.inlines.len()));
        let (chapter, pages) = self.chapter;
        // A document counts its sections, and there may be one with the contents before the first chapter.
        let is_section = self.document.sections.len() + 1 == usize::from(chapter);
        if shown.is_empty() && matches!(works, Works::Chapter | Works::PagesOfChapter) {
            self.budget.memory(size_of::<Inline>() + 8)?;
            shown.push(Inline::text(if works == Works::Chapter { chapter } else { pages }.to_string()));
        }
        let text = || {
            shown
                .iter()
                .filter_map(|inline| if let InlineKind::Text(t) = &inline.kind { Some(&**t) } else { None })
        };
        let kind = match works {
            Works::Date if is_long_date(&text().collect::<String>()) => {
                FieldKind::Word("SAVEDATE \\@ \"dddd, MMMM d, yyyy\"".to_owned())
            }
            Works::Date => FieldKind::Word("SAVEDATE".to_owned()),
            Works::Time => FieldKind::Word("SAVEDATE \\@ \"h:mm AM/PM\"".to_owned()),
            Works::PagesOfChapter => FieldKind::Word("SECTIONPAGES".to_owned()),
            Works::Chapter if is_section => FieldKind::SectionNumber,
            Works::Pages => FieldKind::PageCount,
            Works::Page => FieldKind::PageNumber,
            Works::Chapter | Works::Unknown => {
                self.lose(What::Field, How::Replaced);
                story.line.inlines.extend(shown);
                return Ok(());
            }
        };
        self.put(InlineKind::Field(Field { kind, result: shown }), story)
    }

    /// A reference to a place: the number of its page, or what it is and its number.
    fn reference(&mut self, item: Option<Item<'_>>, story: &mut Story<'f>) -> Result<(), Error> {
        let target = item.and_then(|item| self.items.of_kind(item.word(0), kind::TARGET));
        let (Some(item), Some(target)) = (item, target) else {
            self.lose(What::Field, How::Dropped);
            return Ok(());
        };
        if item.byte(SHOWS) == PAGE {
            let kind = FieldKind::Word(format!("PAGEREF {} \\h", target_name(target.number)));
            let result = vec![Inline::text(target.word(4).to_string())];
            self.put_text("page ", story)?;
            return self.put(InlineKind::Field(Field { kind, result }), story);
        }
        self.lose(What::Field, How::Replaced);
        self.budget.work(self.names.len())?;
        let name = self.names.iter().find(|name| name.0 == target.word(0)).map_or("", |name| &name.1);
        let text = format!("{name} {}", target.word(6));
        self.put_text(text.trim_start(), story)
    }

    fn note(&mut self, item: &Item<'_>, kind: NoteKind, depth: usize) -> Result<NoteId, Error> {
        self.budget.work(self.document.notes.len())?;
        self.budget.memory(size_of::<Note>())?;
        let before = self.document.notes.iter().filter(|note| note.kind == kind && note.mark.is_none());
        self.note_number = Some(before.count() as u32 + 1);
        let mut blocks = self.other(item, Of::Note, depth + 1)?;
        // Every note was seen to begin with its number. One without shows it all the same.
        if self.note_number.take().is_some()
            && let Some(Block::Paragraph(first)) = blocks.first_mut()
        {
            first.inlines.splice(0..0, [Inline::new(InlineKind::NoteNumber), Inline::text(" ")]);
        }
        let id = NoteId(self.document.notes.len() as u32);
        self.document.notes.push(Note { kind, mark: self.note_mark.take(), blocks });
        Ok(id)
    }

    /// The label of a note ends: its number becomes one that is worked out.
    fn note_label(&mut self, story: &mut Story<'f>) -> Result<(), Error> {
        let Some(number) = self.note_number.take() else { return Ok(()) };
        let is_label =
            |inline: &Inline| matches!(&inline.kind, InlineKind::Text(text) if !text.trim().is_empty());
        let Some(at) = story.line.inlines.iter().position(is_label) else {
            self.note_number = Some(number);
            return Ok(());
        };
        let label = &mut story.line.inlines[at];
        let InlineKind::Text(text) = &label.kind else { return Ok(()) };
        let shown = text.trim().trim_end_matches('.');
        if shown != number.to_string() {
            self.note_mark = Some(shown.into());
            return Ok(());
        }
        let (before, after) = text.split_once(shown).unwrap_or_default();
        let [before, after] =
            [before, after].map(|text| Inline { props: label.props.clone(), ..Inline::text(text) });
        self.budget.memory(2 * size_of::<Inline>() + 8)?;
        label.kind = InlineKind::NoteNumber;
        let parts = [(at + 1, after), (at, before)];
        for (at, part) in parts.into_iter().filter(|part| part.1.kind != InlineKind::Text(String::new())) {
            story.line.inlines.insert(at, part);
        }
        Ok(())
    }

    fn put_picture(&mut self, item: Option<Item<'_>>, story: &mut Story<'f>) -> Result<(), Error> {
        match item.map(|item| self.picture(&item)).transpose()?.flatten() {
            Some(picture) => self.put(InlineKind::Picture(picture), story),
            None => {
                self.lose(What::Picture, How::Dropped);
                Ok(())
            }
        }
    }

    fn picture(&mut self, item: &Item<'_>) -> Result<Option<PlacedPicture>, Error> {
        let known = self.pictures.binary_search_by_key(&item.number, |known| known.0);
        let id = match known {
            Ok(at) => self.pictures[at].1,
            Err(at) => {
                let Some(piece) = item.piece() else { return Ok(None) };
                let file = self.file;
                let bytes = file.piece(piece, &self.starts, &mut self.budget)?;
                let len = u32_at(&bytes, PICTURE_LEN).unwrap_or(0) as usize;
                let rest = bytes.get(PICTURE..).unwrap_or_default();
                let data = &rest[..len.min(rest.len())];
                if data.len() <= 10 {
                    return Ok(None);
                }
                self.budget.memory(size_of::<Picture>() + data.len() + 8)?;
                let id = PictureId(self.document.pictures.len() as u32);
                self.document.pictures.push(Picture { kind: PictureKind::Pict, data: data.into() });
                self.pictures.insert(at, (item.number, id));
                id
            }
        };
        let side = |to: usize, from: usize| {
            let length = i64::from(item.word(to).cast_signed()) - i64::from(item.word(from).cast_signed());
            (length > 0).then(|| Length::points(length))
        };
        Ok(Some(PlacedPicture { width: side(50, 46), height: side(48, 44), ..PlacedPicture::new(id) }))
    }
}

/// The name of a place that references name.
fn target_name(number: u16) -> String {
    format!("place_{number}")
}

/// What the program works out for a variable; none for one with a text of its own.
fn works(variable: &Item<'_>) -> Option<Works> {
    Some(match variable.byte(VARIABLE_KIND) {
        0 => return None,
        2 => Works::Date,
        3 => Works::Time,
        4 => Works::PagesOfChapter,
        5 => Works::Chapter,
        6 => Works::Pages,
        7 => Works::Page,
        _ => Works::Unknown,
    })
}

/// Whether a date is written as in "Sunday, October 28, 1990".
fn is_long_date(text: &str) -> bool {
    let parts: Vec<&str> = text.trim().splitn(4, ", ").collect();
    matches!(parts[..], [day, _, year]
        if day.chars().all(char::is_alphabetic) && year.len() == 4 && year.bytes().all(|byte| byte.is_ascii_digit()))
}
