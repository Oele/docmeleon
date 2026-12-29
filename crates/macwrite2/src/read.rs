//! From a MacWrite II file to a document.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Rgb, Unit, What};
use docmeleon_packing::{charset, mac_font as fonts};
use docmeleon_text::{
    Alignment, Block, Break, Capitals, CharProps, Columns, Document, Field, FieldKind, Inline, InlineKind,
    LineSpacing, Lines, Note, NoteId, Page as Paper, ParaProps, Paragraph, Picture, PictureId, PictureKind,
    PlacedPicture, Position, Section, Sides, Strike, Style, StyleKind, TabKind, TabLeader, TabStop,
    Underline,
};

use crate::file::{File, Frame, Look, PICTURE_SIGN, Page, Parts, Room, Ruler, Story, Tab};

/// How much larger the paper and its margins are in a file than they are.
const MORE_PAPER: Length = Length::new(5, Unit::HALF_POINT);
const MORE_MARGIN: Length = Length::new(1, Unit::HALF_POINT);

/// Bits of a look's style.
const HOLDS: u16 = 0x80;
const SMALL_LETTERS: u16 = 0x4000;

/// The characters that end a paragraph.
const RETURN: u8 = 0x0d;
const COLUMN_BREAK: u8 = 0x0b;
const PAGE_BREAK: u8 = 0x0c;

/// The colours by their numbers, as the Macintosh had them for a long time.
const COLORS: [[u8; 3]; 8] = [
    [0xff, 0xff, 0xff],
    [0, 0, 0],
    [0xdd, 0x08, 0x06],
    [0x1f, 0xb7, 0x14],
    [0, 0, 0xd4],
    [0x02, 0xab, 0xea],
    [0xf2, 0x08, 0x84],
    [0xfc, 0xf3, 0x05],
];
const BLACK: u8 = 1;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts_within(&mut budget)?;
    let mut reader = Reader {
        file,
        plain: Look { font: fonts::GENEVA, size: 48, ..Look::default() },
        parts: &parts,
        looks: Vec::new(),
        rulers: Vec::new(),
        document: Document { default_tab: Some(Length::points(36)), ..Document::default() },
        losses: Losses::new(),
        budget,
        paragraph: 0,
        last: 0,
        notes: 0,
    };
    reader.document()?;
    Ok((reader.document, reader.losses))
}

struct Reader<'a> {
    file: &'a File<'a>,
    parts: &'a Parts,
    /// The font and the size that most of the text has.
    plain: Look,
    /// What each look says beyond that, and one for those that are not there.
    looks: Vec<Chars>,
    /// What each ruler says.
    rulers: Vec<Paras>,
    document: Document,
    losses: Losses,
    budget: Budget,
    paragraph: u64,
    /// The look of the last character.
    last: usize,
    /// How many notes the text has named.
    notes: usize,
}

/// What a look comes to.
#[derive(Clone, Default)]
struct Chars {
    look: Look,
    props: CharProps,
    /// The number that the font would have on every Macintosh.
    font: Option<u16>,
    loses: Vec<(What, How)>,
}

/// What a ruler comes to.
#[derive(Clone, Default)]
struct Paras {
    props: ParaProps,
    /// The room above and below, where it is in lines.
    lines: [Option<i32>; 2],
    loses: bool,
}

/// Which text is read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of {
    Main,
    Band,
    Note,
}

/// Stretches of a text, for asking what holds at one place after another.
struct Runs<'a> {
    runs: &'a [(u16, u32)],
    at: usize,
    /// Where the stretch ends.
    end: u64,
}

impl Runs<'_> {
    fn new(runs: &[(u16, u32)]) -> Runs<'_> {
        Runs { runs, at: 0, end: runs.first().map_or(0, |run| run.1.into()) }
    }

    /// The number that holds at a place. It is not before the one asked for last.
    fn number(&mut self, place: usize) -> Option<usize> {
        while self.end <= place as u64 && self.at + 1 < self.runs.len() {
            self.at += 1;
            self.end += u64::from(self.runs[self.at].1);
        }
        self.runs.get(self.at).map(|run| run.0.into())
    }
}

impl Reader<'_> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    fn damage(&mut self, count: usize) {
        for _ in 0..count {
            self.losses.add(What::Damage, How::Dropped, Place::Document);
        }
    }

    fn document(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        self.damage(parts.damaged);
        // How odd and even pages are, and then those that there are.
        let (kinds, pages) = parts.pages.split_at(parts.pages.len().min(2));
        let first = pages.first().map_or(&[][..], |page| &page.frames);
        let main = match first.first().and_then(|frame| frame.story) {
            Some(block) => Some(block),
            None => self.file.longest_story(&mut self.budget)?,
        };
        let main = match main {
            Some(block) => self.file.story_within(block, &mut self.budget)?,
            None => {
                self.damage(1);
                Story::default()
            }
        };
        self.damage(main.damaged);
        self.looks(&main)?;
        self.rulers()?;
        let mut section = Section { page: self.paper(kinds.first()), ..Section::default() };
        section.columns = Columns {
            count: parts.columns.clamp(1, 60),
            gap: parts.gap.max(Length::ZERO),
            ..section.columns
        };
        section.first_page = Some(parts.first_page.into()).filter(|&number| number != 1);
        let mut bands = [[None, None], [None, None]];
        for (page, bands) in kinds.iter().zip(&mut bands) {
            let Some((place, frames)) = page.frames.split_first() else { continue };
            for frame in frames {
                let Some(block) = frame.story else { continue };
                bands[usize::from(!is_above(frame, place))] = Some(self.story(block, Of::Band)?);
            }
        }
        section.first_page_differs = parts.title_page && bands != [[None, None], [None, None]];
        // Most documents have only those of odd pages, for all pages.
        let [mut odd, mut even] = bands;
        if even != [None, None] {
            self.document.even_pages_differ = true;
            for (even, odd) in even.iter_mut().zip(&odd) {
                if even.is_none() {
                    even.clone_from(odd);
                }
            }
            // The program goes by where a page is, and a document by its number.
            if parts.first_page.is_multiple_of(2) {
                std::mem::swap(&mut odd, &mut even);
            }
        }
        [section.headers.other, section.footers.other] = odd;
        [section.headers.even, section.footers.even] = even;
        for (number, page) in pages.iter().enumerate() {
            // The first frame is that of the main text.
            for block in page.frames.iter().skip(1).filter_map(|frame| frame.story) {
                self.paragraph = 0;
                let blocks = self.story(block, Of::Note)?;
                self.put_notes(blocks, number)?;
            }
        }
        self.paragraph = 0;
        section.blocks = self.blocks(&main, Of::Main)?;
        // A note without a place in the text.
        for _ in self.notes..self.document.notes.len() {
            self.losses.add(What::Note, How::Dropped, Place::Document);
        }
        self.document.notes.truncate(self.notes);
        self.document.sections.push(section);
        Ok(())
    }

    /// The paper, with headers and footers in its margins.
    fn paper(&mut self, kind: Option<&Page>) -> Paper {
        let parts = self.parts;
        let [width, height] = [parts.width, parts.height].map(|side| side - MORE_PAPER);
        let [top, bottom, left, right] = parts.margins.map(|margin| margin - MORE_MARGIN);
        let [mut above, mut below] = [Length::ZERO; 2];
        if let Some((place, bands)) = kind.and_then(|page| page.frames.split_first()) {
            for band in bands {
                let room = if is_above(band, place) { &mut above } else { &mut below };
                *room = (*room).max(band.edges[2] - band.edges[0]);
            }
        }
        let margins = Sides { top: top + above, right, bottom: bottom + below, left };
        let is_paper = |side: Length, margins: Length| {
            (Length::points(36)..=Length::points(72 * 200)).contains(&side) && side - margins > Length::ZERO
        };
        let is_known = is_paper(width, left + right) && is_paper(height, margins.top + margins.bottom);
        if !is_known || margins.map(|margin| margin < -MORE_MARGIN) != Sides::default() {
            self.losses.add(What::Section, How::Replaced, Place::Document);
            return Paper::default();
        }
        Paper { width, height, margins, gutter: Length::ZERO, header: top, footer: bottom }
    }

    /// Finds the font and the size that most of the text has, and what each look says beyond them.
    fn looks(&mut self, main: &Story) -> Result<(), Error> {
        self.budget.work(main.looks.len())?;
        self.budget.memory(self.parts.looks.len().saturating_mul(size_of::<Chars>()))?;
        // No size is that of the system's font.
        let sized = |look: &Look| Look { size: if look.size == 0 { 48 } else { look.size }, ..*look };
        let looks: Vec<Look> = self.parts.looks.iter().map(sized).collect();
        let mut counts: HashMap<(u16, u16), u64> = HashMap::new();
        for &(number, count) in &main.looks {
            if let Some(look) = looks.get(usize::from(number)) {
                *counts.entry((look.font, look.size)).or_default() += u64::from(count);
            }
        }
        let most = counts.iter().max_by_key(|&(&key, &count)| (count, std::cmp::Reverse(key)));
        if let Some((&(font, size), _)) = most {
            self.plain = Look { font, size, ..Look::default() };
        }
        let names: HashMap<u16, &str> = self
            .parts
            .fonts
            .iter()
            .rev()
            .filter(|font| !font.name.is_empty())
            .map(|font| (font.number, &font.name[..]))
            .collect();
        let name = |number: u16| names.get(&number).copied().or_else(|| fonts::name(number));
        self.document.default_chars = CharProps {
            font: Some(name(self.plain.font).unwrap_or("Geneva").into()),
            size: Some(size(self.plain.size)),
            ..CharProps::default()
        };
        self.looks = looks.iter().map(|&look| chars(look, self.plain, name(look.font))).collect();
        // For text with a look that is not there.
        let mut none = chars(self.plain, self.plain, Some(""));
        none.loses.push((What::Damage, How::Dropped));
        self.looks.push(none);
        self.budget.memory(self.parts.styles.len().saturating_mul(size_of::<Style>()))?;
        let styles = self.parts.styles.iter().map(|style| Style {
            name: style.name.clone(),
            kind: StyleKind::Character,
            chars: chars(
                sized(&style.look),
                Look::default(),
                Some(name(style.look.font).unwrap_or("Geneva")),
            )
            .props,
            ..Style::default()
        });
        self.document.styles = styles.collect();
        Ok(())
    }

    fn rulers(&mut self) -> Result<(), Error> {
        let rulers = &self.parts.rulers;
        let tabs: usize = rulers.iter().map(|ruler| ruler.tabs.len()).sum();
        self.budget.memory(rulers.len() * size_of::<Paras>() + tabs * size_of::<TabStop>())?;
        self.rulers = rulers.iter().map(paras).collect();
        Ok(())
    }

    fn story(&mut self, block: i16, of: Of) -> Result<Vec<Block>, Error> {
        let story = self.file.story_within(block, &mut self.budget)?;
        self.damage(story.damaged);
        self.blocks(&story, of)
    }

    /// Takes the text of the notes of a page apart: each starts with its own number.
    fn put_notes(&mut self, blocks: Vec<Block>, page: usize) -> Result<(), Error> {
        let mut is_first = true;
        for block in blocks {
            let starts = |block: &Block| {
                matches!(block, Block::Paragraph(p) if matches!(p.inlines.first(),
                    Some(Inline { kind: InlineKind::NoteNumber, .. })))
            };
            if is_first && !starts(&block) {
                // Whatever this is, it is no note.
                self.losses.add(What::Unknown, How::Dropped, Place::Paragraph(page as u64));
                return Ok(());
            }
            is_first = false;
            if starts(&block) {
                self.budget.memory(size_of::<Note>())?;
                self.document.notes.push(Note::default());
            }
            if let Some(note) = self.document.notes.last_mut() {
                note.blocks.push(block);
            }
        }
        Ok(())
    }

    /// The paragraphs of a text.
    fn blocks(&mut self, story: &Story, of: Of) -> Result<Vec<Block>, Error> {
        self.budget.work(story.text.len() + story.looks.len() + story.rulers.len())?;
        let (mut looks, mut rulers) = (Runs::new(&story.looks), Runs::new(&story.rulers));
        let mut pictures = story.pictures.iter();
        let mut signs = story.signs.iter().peekable();
        let mut blocks: Vec<Block> = Vec::new();
        // Where the next paragraph starts.
        let mut start: Option<Break> = None;
        let mut from = 0;
        loop {
            let rest = &story.text[from..];
            let is_end = |byte: &u8| [RETURN, COLUMN_BREAK, PAGE_BREAK].contains(byte);
            let length = rest.iter().position(is_end).unwrap_or(rest.len());
            let end = rest.get(length).copied();
            let next = match end {
                Some(COLUMN_BREAK) if self.parts.columns > 1 => Some(Break::Column),
                Some(COLUMN_BREAK | PAGE_BREAK) => Some(Break::Page),
                _ => None,
            }
            .filter(|_| of == Of::Main);
            // A line with nothing but the break itself is no paragraph, unless a page or a column is empty with it.
            if length > 0 || next.is_none() || start.is_some() || blocks.is_empty() {
                let ruler = rulers.number(from);
                let mut paragraph = Paragraph::default();
                for (at, &byte) in rest[..length].iter().enumerate() {
                    let look = looks.number(from + at);
                    let value = signs.next_if(|sign| sign.code == byte).map_or(0, |sign| sign.value);
                    self.character(byte, look, of, value, &mut pictures, &mut paragraph)?;
                }
                let look = looks.number(from + length).and_then(|look| self.looks.get(look));
                paragraph.mark = look.map(|look| look.props.clone()).unwrap_or_default();
                self.stand(ruler, &mut paragraph)?;
                match start {
                    Some(Break::Page) => paragraph.props.page_break_before = Some(true),
                    Some(Break::Column) => {
                        let props = paragraph.inlines.first().map_or(&paragraph.mark, |first| &first.props);
                        let kind = InlineKind::Break(Break::Column);
                        let inline = Inline { props: props.clone(), ..Inline::new(kind) };
                        paragraph.inlines.insert(0, inline);
                    }
                    None => {}
                }
                self.budget.memory(size_of::<Block>())?;
                blocks.push(Block::Paragraph(paragraph));
                self.paragraph += 1;
            }
            start = next;
            if end.is_none() {
                return Ok(blocks);
            }
            from += length + 1;
        }
    }

    /// Says how a paragraph stands.
    fn stand(&mut self, ruler: Option<usize>, paragraph: &mut Paragraph) -> Result<(), Error> {
        let Some(paras) = ruler.and_then(|ruler| self.rulers.get(ruler)) else {
            self.damage(1);
            return Ok(());
        };
        let tabs = paras.props.tabs.as_ref().map_or(0, Vec::len);
        self.budget.memory(tabs * size_of::<TabStop>())?;
        let (lines, loses) = (paras.lines, paras.loses);
        paragraph.props = paras.props.clone();
        let props = &mut paragraph.props;
        let is_picture = |inline: &Inline| matches!(inline.kind, InlineKind::Picture(_));
        if let Some(LineSpacing::Exactly(height)) = props.line_spacing
            && paragraph.inlines.iter().any(is_picture)
        {
            // Else a program of today shows only a strip of the picture.
            props.line_spacing = Some(LineSpacing::AtLeast(height));
        }
        if lines != [None; 2] {
            // A line is a fifth higher than its letters.
            let first = paragraph.inlines.first().map_or(&paragraph.mark, |first| &first.props);
            let size = first.size.unwrap_or(size(self.plain.size));
            let room = |lines: i32| size.scaled(i64::from(lines) * 6, 5 << 16);
            props.above = lines[0].map(room).or(props.above);
            props.below = lines[1].map(room).or(props.below);
        }
        if loses || lines != [None; 2] {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        Ok(())
    }

    fn character<'p>(
        &mut self,
        byte: u8,
        look: Option<usize>,
        of: Of,
        value: u32,
        pictures: &mut impl Iterator<Item = &'p crate::Picture>,
        to: &mut Paragraph,
    ) -> Result<(), Error> {
        let number = look.unwrap_or(usize::MAX).min(self.looks.len() - 1);
        let Chars { look, font, .. } = self.looks[number];
        let field = |kind| InlineKind::Field(Field { kind, result: Vec::new() });
        let letter = match byte {
            b'\t' => return self.inline(InlineKind::Tab, number, to),
            0x02 => return self.inline(field(FieldKind::PageNumber), number, to),
            0x03 if of == Of::Note => return self.inline(InlineKind::NoteNumber, number, to),
            PICTURE_SIGN => {
                let Some(kind) = pictures.next().and_then(|picture| self.picture(picture)) else {
                    self.lose(What::Picture, How::Dropped);
                    return Ok(());
                };
                self.budget.memory(size_of::<Picture>())?;
                return self.inline(kind, number, to);
            }
            0x05 if of == Of::Main && self.notes < self.document.notes.len() => {
                self.notes += 1;
                return self.inline(InlineKind::Note(NoteId(self.notes as u32 - 1)), number, to);
            }
            0x03 | 0x05 => {
                self.lose(What::Note, How::Dropped);
                return Ok(());
            }
            0x07 => return self.inline(InlineKind::LineBreak, number, to),
            // A date can be written in five ways.
            0x15..=0x1a => {
                let is_time = byte == 0x1a;
                let kind = if value > 0 {
                    self.lose(What::Field, How::Replaced);
                    InlineKind::Text(moment(value, is_time))
                } else {
                    field(if is_time { FieldKind::Time } else { FieldKind::Date })
                };
                return self.inline(kind, number, to);
            }
            0x1f => '\u{ad}',
            b' ' if look.style & HOLDS != 0 => '\u{a0}',
            b'-' if look.style & HOLDS != 0 => '\u{2011}',
            0x11..=0x14 if font == Some(fonts::CHICAGO) => fonts::CHICAGO_SIGNS[usize::from(byte - 0x11)],
            _ if byte.is_ascii_control() => {
                self.lose(What::Character, How::Dropped);
                return Ok(());
            }
            // Codes that only the font can show.
            _ if byte != b' ' && font.is_some_and(fonts::has_signs) => {
                char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN)
            }
            _ => charset::old_mac_roman(byte),
        };
        if let Some(Inline { props, kind: InlineKind::Text(text), .. }) = to.inlines.last_mut()
            && *props == self.looks[number].props
        {
            text.push(letter);
            if self.last != number {
                self.lose_of(number);
            }
            return Ok(());
        }
        self.inline(InlineKind::Text(letter.to_string()), number, to)
    }

    /// Adds something with this look.
    fn inline(&mut self, kind: InlineKind, look: usize, to: &mut Paragraph) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        self.lose_of(look);
        to.inlines.push(Inline { props: self.looks[look].props.clone(), ..Inline::new(kind) });
        Ok(())
    }

    /// Says what is lost of a look.
    fn lose_of(&mut self, look: usize) {
        for &(what, how) in &self.looks[look].loses {
            self.losses.add(what, how, Place::Paragraph(self.paragraph));
        }
        self.last = look;
    }

    fn picture(&mut self, picture: &crate::Picture) -> Option<InlineKind> {
        let [top, left, bottom, right] = picture.frame.map(i64::from);
        let (width, height) = (right - left, bottom - top);
        if width <= 0 || height <= 0 || picture.data.is_empty() {
            return None;
        }
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind: PictureKind::Pict, data: Arc::from(&picture.data[..]) });
        let [width, height] = [width, height].map(|side| Some(Length::points(side)));
        Some(InlineKind::Picture(PlacedPicture { width, height, ..PlacedPicture::new(id) }))
    }
}

/// A date or a time, so many seconds from the start of 1904, in a form that every country reads in the same way.
fn moment(seconds: u32, is_time: bool) -> String {
    if is_time {
        return format!("{}:{:02}", seconds / 3600 % 24, seconds / 60 % 60);
    }
    let mut days = seconds / 86_400;
    let mut year = 1904;
    let length = |year: u32| if year.is_multiple_of(4) { 366 } else { 365 };
    while days >= length(year) {
        days -= length(year);
        year += 1;
    }
    let mut month = 0;
    // The seconds end in 2040, and 2000 was a leap year.
    let months = [31, length(year) - 337, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    while days >= months[month] {
        days -= months[month];
        month += 1;
    }
    format!("{year}-{:02}-{:02}", month + 1, days + 1)
}

/// Whether a header or a footer stands above the main text.
fn is_above(band: &Frame, main: &Frame) -> bool {
    band.edges[0] < main.edges[0]
}

fn size(quarters: u16) -> Length {
    Length::new(quarters.into(), Unit::QUARTER_POINT)
}

/// What a look says beyond the plain one. `name` is that of its font.
fn chars(look: Look, plain: Look, name: Option<&str>) -> Chars {
    let on = |bit: u16| look.style & bit != 0;
    let said = |bit: u16| on(bit).then_some(true);
    let mut loses = Vec::new();
    if name.is_none() {
        loses.push((What::Font, How::Replaced));
    }
    // Capitals shown as small letters.
    if on(SMALL_LETTERS) {
        loses.push((What::CharacterFormat, How::Dropped));
    }
    // These letters keep their size, unlike those of notes' marks. How far they move is a guess.
    let moved = size(look.size).scaled(1, 3);
    let color = COLORS.get(usize::from(look.color)).filter(|_| look.color != BLACK);
    if look.color >= COLORS.len() as u8 {
        loses.push((What::CharacterFormat, How::Dropped));
    }
    let props = CharProps {
        font: (look.font != plain.font).then(|| name.unwrap_or("Geneva").into()),
        size: (look.size != plain.size).then(|| size(look.size)),
        bold: said(0x01),
        italic: said(0x02),
        underline: [(0x2000, Underline::Double), (0x1000, Underline::Words), (0x04, Underline::Single)]
            .into_iter()
            .find_map(|(bit, line)| on(bit).then_some(line)),
        strike: on(0x0200).then_some(Strike::Single),
        outline: said(0x08),
        shadow: said(0x10),
        capitals: [(0x0400, Capitals::All), (0x0800, Capitals::Small)]
            .into_iter()
            .find_map(|(bit, capitals)| on(bit).then_some(capitals)),
        color: color.map(|&color| Color::Rgb(Rgb::from_bytes(color))),
        position: [
            (0x0100, Position::Super),
            (0x20, Position::Raised(moved)),
            (0x40, Position::Raised(-moved)),
        ]
        .into_iter()
        .find_map(|(bit, position)| on(bit).then_some(position)),
        ..CharProps::default()
    };
    let own = name.and_then(fonts::number).filter(|own| own.1).map(|own| own.0);
    Chars { look, props, font: own, loses }
}

fn paras(ruler: &Ruler) -> Paras {
    let said = |length: Length| Some(length).filter(|&length| length != Length::ZERO);
    let room = |room: Room| match room {
        Room::Length(length) => (said(length), None),
        Room::Lines(lines) => (None, Some(lines).filter(|&lines| lines != 0)),
    };
    let ((above, lines_above), (below, lines_below)) = (room(ruler.above), room(ruler.below));
    let mut loses = false;
    let mut tabs: Vec<TabStop> = Vec::with_capacity(ruler.tabs.len());
    for tab in &ruler.tabs {
        if tabs.iter().all(|other| other.position != tab.position) {
            let (tab, is_whole) = tab_stop(tab);
            loses |= !is_whole;
            tabs.push(tab);
        }
    }
    tabs.sort_by_key(|tab| tab.position);
    let alignment = match ruler.alignment {
        0 => None,
        1 => Some(Alignment::Center),
        2 => Some(Alignment::Right),
        3 => Some(Alignment::Justify),
        _ => {
            loses = true;
            None
        }
    };
    let props = ParaProps {
        alignment,
        left: said(ruler.left),
        right: said(ruler.right),
        first_line: said(ruler.first),
        above,
        below,
        line_spacing: match ruler.spacing {
            Room::Length(height) => (height > Length::ZERO).then_some(LineSpacing::Exactly(height)),
            Room::Lines(more) => {
                let lines = u32::try_from((1 << 16) + i64::from(more)).unwrap_or(0);
                (more != 0 && lines > 0).then_some(LineSpacing::Multiple(Lines::new(lines, 1 << 16)))
            }
        },
        tabs: Some(tabs).filter(|tabs| !tabs.is_empty()),
        keep_together: ruler.keep_together.then_some(true),
        keep_with_next: ruler.keep_with_next.then_some(true),
        ..ParaProps::default()
    };
    Paras { props, lines: [lines_above, lines_below], loses }
}

/// A tab stop, and whether that is all of it.
fn tab_stop(tab: &Tab) -> (TabStop, bool) {
    let (kind, is_kind) = match tab.kind {
        0 => (TabKind::Left, true),
        1 => (TabKind::Center, true),
        2 => (TabKind::Right, true),
        3 => (TabKind::Decimal, matches!(tab.character, b'.' | b',')),
        _ => (TabKind::Left, false),
    };
    let (leader, is_leader) = match tab.leader {
        0 | b' ' => (TabLeader::None, true),
        b'.' => (TabLeader::Dots, true),
        // A bullet, and a dot at half height.
        0xa5 | 0xe1 => (TabLeader::MiddleDots, true),
        b'-' => (TabLeader::Hyphens, true),
        b'_' => (TabLeader::Line, true),
        b'=' => (TabLeader::Equals, true),
        _ => (TabLeader::Dots, false),
    };
    (TabStop { position: tab.position, kind, leader }, is_kind && is_leader)
}

#[cfg(test)]
mod tests {
    use super::moment;

    #[test]
    fn moments() {
        assert_eq!(moment(0, false), "1904-01-01");
        assert_eq!(moment(2_767_968_988, false), "1991-09-17");
        assert_eq!(moment(2_767_968_988, true), "16:16");
        let days = [3_034_627_199, 3_034_627_200, 3_034_713_600].map(|n| moment(n, false));
        assert_eq!(days, ["2000-02-28", "2000-02-29", "2000-03-01"]);
        assert_eq!(moment(u32::MAX, false), "2040-02-06");
    }
}
