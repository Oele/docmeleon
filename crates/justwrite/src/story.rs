//! From the text and the codes of a document to paragraphs.

use std::collections::VecDeque;
use std::rc::Rc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment, Block, CharProps, Field, FieldKind, Inline, InlineKind, LineSpacing, Lines, ParaProps,
    Paragraph, TabKind, TabLeader, TabStop,
};

use crate::file::word;
use crate::frames::Shown;
use crate::looks::Look;
use crate::objects::{Format, Frame, Record, SectionPart, field_name, frames, twips};
use crate::outlines::{Outline, numbers};
use crate::parts::{DOCUMENT, Kind, PAGES};
use crate::read::Reader;

/// The codes that are not about letters. One holds from its place on, and so many letters follow before the next one.
mod code {
    /// Only letters. How many is where others have their value.
    pub(super) const NONE: u8 = 0x00;
    /// A frame in the line.
    pub(super) const FRAME: u8 = 0x06;
    /// A field of a database.
    pub(super) const FIELD: u8 = 0x0c;
    /// Of the end of a line: a new line, a new page, and a new section.
    pub(super) const LINE: u8 = 0x0e;
    pub(super) const PAGE: u8 = 0x10;
    pub(super) const SECTION: u8 = 0x15;
    pub(super) const TAB: u8 = 0x2a;
    /// A place that a template marks. It shows nothing.
    pub(super) const MARK: u8 = 0x2b;
    /// Something that the program fills in.
    pub(super) const STAMP: u8 = 0x30;
    /// How the next paragraph stands: these and the bits below.
    pub(super) const FORMAT: u8 = 0x40;
    pub(super) const LAST_FORMAT: u8 = 0x5f;
    pub(super) const LEVEL: u8 = 0x07;
    pub(super) const UNKNOWN: u8 = 0x08;
    pub(super) const IS_HEADLINE: u8 = 0x10;
}

/// What stands in the text where something else is shown.
const THING: u8 = 0x05;
/// How long an entry of the lists of pieces of the text and of the codes is, and how long a code.
const ENTRY: usize = 10;
const CODE: usize = 4;
/// Which bits of a paragraph's format say its alignment. The others are check boxes of the program: hyphenation, whether it may be
/// broken, and whether it stays with the next one. Which is which is not known, only what nearly all paragraphs have.
const ALIGNMENT: u8 = 0x03;
const BOXES: u8 = 0x1c;
const USUAL_BOXES: u8 = 0x18;
/// Half a line, for the room around a paragraph.
const HALF_LINE: Length = Length::points(6);
/// Tab stops are in eight twentieths of a point; the lowest four bits are their kind and what fills the room before them.
const STOP: i64 = 8;

/// A code, and the place in the text from which it holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Code {
    at: usize,
    code: u8,
    value: u16,
}

/// A text with its codes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Text {
    pub(crate) letters: Vec<u8>,
    codes: Vec<Code>,
}

/// A section of a text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Part {
    pub(crate) section: SectionPart,
    pub(crate) blocks: Vec<Block>,
}

/// A text as far as it is read.
struct Flow {
    record: Record,
    depth: usize,
    parts: Vec<Part>,
    outline: Outline,
    /// The kind of the numbers of pages.
    numbers: u16,
    look: Look,
    /// How letters with that look are said.
    chars: Option<CharProps>,
    /// The code of the paragraph, and the number of its format.
    format: (u8, u16),
    inlines: Vec<Inline>,
    /// What stands above the paragraph: frames of its own.
    above: Vec<Block>,
    is_on_new_page: bool,
    /// Frames that have a place of their own on a page, by the place in the text where the page begins.
    frames: VecDeque<(usize, Frame)>,
}

impl Reader<'_> {
    /// The text that a record names.
    pub(crate) fn text(&mut self, (kind, owner): (Kind, u16)) -> Result<Rc<Text>, Error> {
        if let Some(place) = self.parts.place((kind, owner, 1)) {
            self.place = place;
        }
        if let Some(text) = self.texts.get(&(kind, owner)) {
            return Ok(text.clone());
        }
        let mut text = Text::default();
        let list = self.data((kind, owner, 1))?.unwrap_or_default();
        let entries = |from: usize, count: u16| {
            let entries = list.get(from..).unwrap_or_default().as_chunks::<ENTRY>().0.iter();
            entries.take(count.into()).map(|entry| (word(entry, 0), usize::from(word(entry, 4))))
        };
        let mut is_whole = true;
        for (number, len) in entries(ENTRY, word(&list, 4)) {
            let piece = self.data((kind, owner, number))?.unwrap_or_default();
            is_whole &= len <= piece.len();
            self.budget.memory(len)?;
            text.letters.extend(&piece[..len.min(piece.len())]);
        }
        let mut at = 0usize;
        for (number, count) in entries(word(&list, 6).into(), word(&list, 8)) {
            let piece = self.data((kind, owner, number))?.unwrap_or_default();
            is_whole &= count <= piece.len() / CODE;
            self.budget.memory(count.min(piece.len()) * size_of::<Code>())?;
            for &[code, count, low, high] in piece.as_chunks::<CODE>().0.iter().take(count) {
                let value = u16::from_le_bytes([low, high]);
                text.codes.push(Code { at, code, value });
                at = at.saturating_add(if code == code::NONE { value.into() } else { count.into() });
            }
        }
        // The last code is that of the end, which is no letter.
        if !is_whole || at != text.letters.len() + 1 {
            self.lose(What::Damage, How::Dropped);
        }
        let text = Rc::new(text);
        self.texts.insert((kind, owner), text.clone());
        Ok(text)
    }

    /// A document in the file: the main text, a header, a footer or what is in a frame.
    pub(crate) fn story(&mut self, id: u16, depth: usize, numbers: u16) -> Result<Vec<Part>, Error> {
        self.budget.depth(depth)?;
        let Some(record) = self.data((DOCUMENT, id, 1))?.filter(|_| self.shown.insert(id)) else {
            self.lose(What::Damage, How::Dropped);
            return Ok(Vec::new());
        };
        self.read.insert(id);
        let record = Record::of(&record);
        let text = self.text(record.text)?;
        let place = self.place;
        let mut flow = Flow {
            record,
            depth,
            parts: vec![Part::default()],
            outline: Outline::default(),
            numbers,
            look: Look { font: self.usual.font, size: self.usual.size, ..Look::default() },
            chars: None,
            format: (code::FORMAT, 0),
            inlines: Vec::new(),
            above: Vec::new(),
            is_on_new_page: false,
            frames: self.frames_of(&record)?,
        };
        let (mut has_section, mut has_format) = (false, false);
        let mut codes = text.codes.iter().copied().peekable();
        let mut at = 0;
        loop {
            let (mut end, mut thing) = (None, None);
            while let Some(code) = codes.next_if(|code| code.at <= at) {
                self.budget.work(1)?;
                self.place = place;
                match code.code {
                    // The first two are how the text begins.
                    code::SECTION if !has_section => {
                        has_section = true;
                        self.begin(&mut flow, code.value, true)?;
                    }
                    code::FORMAT..=code::LAST_FORMAT if !has_format => {
                        has_format = true;
                        flow.format = (code.code, code.value);
                    }
                    code::SECTION | code::PAGE | code::LINE | code::FORMAT..=code::LAST_FORMAT => {
                        end = Some(code);
                    }
                    code::FRAME | code::FIELD | code::STAMP => thing = Some(code),
                    code::NONE | code::TAB => {}
                    code::MARK => self.lose(What::Own, How::Dropped),
                    kind => {
                        if flow.look.take(kind, code.value) {
                            flow.chars = None;
                        } else {
                            self.lose(What::Unknown, How::Dropped);
                        }
                    }
                }
            }
            let Some(&letter) = text.letters.get(at) else { break };
            let next = codes.peek().map_or(text.letters.len(), |code| code.at.min(text.letters.len()));
            self.place = place;
            if let Some(thing) = thing.filter(|_| letter != THING) {
                // A frame may only be at a letter, not in its place.
                self.thing(&mut flow, thing)?;
            }
            match (letter, thing) {
                (b'\r', _) => self.end(&mut flow, at, end)?,
                (b'\t', _) => self.put(&mut flow, InlineKind::Tab)?,
                (THING, Some(thing)) => self.thing(&mut flow, thing)?,
                (..b' ', _) => self.lose(What::Character, How::Dropped),
                _ => {
                    let len = text.letters[at..next].iter().take_while(|&&byte| byte >= b' ').count();
                    self.budget.memory(len * 3)?;
                    self.budget.work(len)?;
                    let letters = self.letters(&text.letters[at..at + len], &flow.look);
                    if letters.contains([charset::UNKNOWN]) {
                        self.lose(What::Character, How::Replaced);
                    }
                    let letters = letters.replace(char::is_control, "");
                    self.put(&mut flow, InlineKind::Text(letters))?;
                    at += len - 1;
                }
            }
            at += 1;
        }
        self.finish(&mut flow, usize::MAX)?;
        Ok(flow.parts)
    }

    /// The frames with a place on a page, in the order of the pages and from the top of each.
    fn frames_of(&mut self, record: &Record) -> Result<VecDeque<(usize, Frame)>, Error> {
        /// Where a page says which is next, where its text begins, and which lists of frames it has.
        const NEXT: usize = 0;
        const START: usize = 14;
        const LISTS: std::ops::Range<usize> = 8..12;
        let mut all = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut known = std::collections::BTreeSet::new();
        let mut number = 1;
        let (PAGES, owner) = record.pages else { return Ok(VecDeque::new()) };
        while seen.insert(number)
            && let Some(page) = self.data((PAGES, owner, number))?
        {
            let word = |at: usize| word(&page, 2 * at);
            for list in LISTS.map(word) {
                let Some(list) = self.data((record.objects.0, record.objects.1, list))? else { continue };
                for number in frames(&list).filter(|number| known.insert(*number)) {
                    self.budget.work(1)?;
                    let object = self.data((record.objects.0, record.objects.1, number))?;
                    if let Some(frame) = object.and_then(|object| Frame::of(&object)) {
                        self.budget.memory(2 * size_of::<(usize, Frame)>())?;
                        all.push((usize::from(word(START)), number, frame));
                    }
                }
            }
            number = word(NEXT);
        }
        // Those in a line are in the lists as well.
        let text = self.text(record.text)?;
        for code in text.codes.iter().filter(|code| code.code == code::FRAME) {
            known.remove(&code.value);
        }
        all.retain(|(_, number, _)| known.contains(number));
        all.sort_by_key(|(start, _, frame)| (*start, frame.y, frame.x));
        Ok(all.into_iter().map(|(start, _, frame)| (start, frame)).collect())
    }

    /// Begins a section.
    fn begin(&mut self, flow: &mut Flow, number: u16, is_first: bool) -> Result<(), Error> {
        /// Bits of a section: its outline begins anew.
        const HAS_NEW_OUTLINE: u16 = 0x0040;
        let objects = flow.record.objects;
        let Some(section) =
            self.data((objects.0, objects.1, number))?.and_then(|data| SectionPart::of(&data))
        else {
            // A frame may name one that is not there; all of a frame is one section anyway.
            if flow.depth == 0 {
                self.lose(What::Section, How::Dropped);
            }
            return Ok(());
        };
        if is_first || section.bits & HAS_NEW_OUTLINE != 0 {
            flow.outline = self.outline(objects, section.outline)?;
        }
        if flow.depth == 0 {
            flow.numbers = section.numbers;
        }
        self.budget.memory(size_of::<Part>())?;
        match flow.parts.last_mut().filter(|_| is_first) {
            Some(part) => part.section = section,
            None => flow.parts.push(Part { section, blocks: Vec::new() }),
        }
        Ok(())
    }

    /// An end of a line in the text, and what its code says.
    fn end(&mut self, flow: &mut Flow, at: usize, end: Option<Code>) -> Result<(), Error> {
        match end {
            Some(Code { code: code::LINE, .. }) => return self.put(flow, InlineKind::LineBreak),
            Some(Code { code: code::PAGE, .. }) => {
                self.finish_before_break(flow, at)?;
                flow.is_on_new_page = true;
            }
            Some(Code { code: code::SECTION, value, .. }) => {
                self.finish_before_break(flow, at)?;
                self.begin(flow, value, false)?;
            }
            Some(Code { code, value, .. }) => {
                self.finish(flow, at)?;
                flow.format = (code, value);
            }
            None => {
                self.lose(What::Damage, How::Replaced);
                self.finish(flow, at)?;
            }
        }
        Ok(())
    }

    /// The end of a paragraph before a new page or section. An empty one there is only the line that the break itself has.
    fn finish_before_break(&mut self, flow: &mut Flow, at: usize) -> Result<(), Error> {
        let has_blocks = flow.parts.last().is_some_and(|part| !part.blocks.is_empty());
        let is_bare = flow.inlines.is_empty() && flow.above.is_empty() && !flow.is_on_new_page;
        let has_frame = flow.frames.front().is_some_and(|(start, _)| *start <= at);
        if is_bare && has_blocks && !has_frame { Ok(()) } else { self.finish(flow, at) }
    }

    /// The end of a paragraph, at this place in the text.
    fn finish(&mut self, flow: &mut Flow, at: usize) -> Result<(), Error> {
        while flow.frames.front().is_some_and(|(start, _)| *start <= at)
            && let Some((_, frame)) = flow.frames.pop_front()
        {
            match self.frame(&frame, flow.depth, flow.numbers)? {
                Some(Shown::Picture(picture)) => {
                    self.lose(What::Picture, How::Approximated);
                    let inlines = vec![Inline::new(InlineKind::Picture(picture))];
                    flow.above.push(Block::Paragraph(Paragraph { inlines, ..Paragraph::default() }));
                }
                Some(Shown::Blocks(blocks, what)) => {
                    self.lose(what, How::Approximated);
                    flow.above.extend(blocks);
                }
                None => {}
            }
        }
        self.budget.memory(size_of::<Block>())?;
        let mut props = self.stand(flow)?;
        let mark = self.props(&flow.look);
        let (code, _) = flow.format;
        let mut label = None;
        if let Some(level) = (code & code::LEVEL).checked_sub(1) {
            let is_headline = code & code::IS_HEADLINE != 0;
            label = self.headline(&mut flow.outline, level, is_headline, &mut props, &mark)?;
        }
        if code & code::UNKNOWN != 0 {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        props.page_break_before = std::mem::take(&mut flow.is_on_new_page).then_some(true);
        let inlines = std::mem::take(&mut flow.inlines);
        if let Some(part) = flow.parts.last_mut() {
            part.blocks.append(&mut flow.above);
            part.blocks.push(Block::Paragraph(Paragraph {
                props,
                label,
                inlines,
                mark,
                ..Paragraph::default()
            }));
        }
        Ok(())
    }

    /// How a paragraph stands.
    fn stand(&mut self, flow: &Flow) -> Result<ParaProps, Error> {
        let (kind, owner) = flow.record.formats;
        let format = self.data((kind, owner, flow.format.1))?.and_then(|data| Format::of(&data));
        let Some(format) = format else {
            self.lose(What::ParagraphFormat, How::Dropped);
            return Ok(ParaProps::default());
        };
        if format.bits & BOXES != USUAL_BOXES || format.bits & !(BOXES | ALIGNMENT) != 0 {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        let some = |count: i16| Some(twips(count)).filter(|length| *length != Length::ZERO);
        let halves = |count: u8| (count != 0).then(|| HALF_LINE.scaled(count.into(), 1));
        let stops: Vec<TabStop> = format.stops.iter().filter_map(|&stop| stop_of(stop)).collect();
        self.budget.memory(stops.len() * size_of::<TabStop>())?;
        Ok(ParaProps {
            alignment: match format.bits & ALIGNMENT {
                0 => None,
                1 => Some(Alignment::Center),
                2 => Some(Alignment::Right),
                _ => Some(Alignment::Justify),
            },
            left: some(format.left),
            first_line: some(format.first_line),
            right: some(format.right),
            above: halves(format.above),
            below: halves(format.below),
            line_spacing: (!matches!(format.spacing, 0 | 2))
                .then(|| LineSpacing::Multiple(Lines::new(format.spacing.into(), 2))),
            tabs: (!stops.is_empty()).then_some(stops),
            ..ParaProps::default()
        })
    }

    /// Something that the text only has a place for.
    fn thing(&mut self, flow: &mut Flow, Code { code, value, .. }: Code) -> Result<(), Error> {
        match code {
            code::FRAME => {
                let (kind, owner) = flow.record.objects;
                let object = self.data((kind, owner, value))?;
                let Some(frame) = object.and_then(|object| Frame::of(&object)) else {
                    self.lose(What::Object, How::Dropped);
                    return Ok(());
                };
                match self.frame(&frame, flow.depth, flow.numbers)? {
                    Some(Shown::Picture(picture)) => self.put(flow, InlineKind::Picture(picture))?,
                    Some(Shown::Blocks(blocks, what)) => {
                        self.lose(what, How::Approximated);
                        flow.above.extend(blocks);
                    }
                    None => {}
                }
            }
            code::FIELD => {
                let names = match self.names {
                    Some(key) => self.data(key)?,
                    None => None,
                };
                let name = names.as_deref().and_then(|names| field_name(names, value));
                let Some(name) = name.map(|name| charset::decode(charset::WINDOWS_WEST, name)) else {
                    self.lose(What::Field, How::Dropped);
                    return Ok(());
                };
                let name = name.replace(|c: char| c.is_control() || c == '"', "");
                let kind = FieldKind::Word(format!("MERGEFIELD \"{name}\""));
                self.field(flow, kind, &format!("«{name}»"))?;
            }
            _ => self.stamp(flow, value)?,
        }
        Ok(())
    }

    /// What the program fills in. These are in the order of its menu; files have the numbers of a page and of all pages, the date and
    /// who it is.
    fn stamp(&mut self, flow: &mut Flow, value: u16) -> Result<(), Error> {
        let author = self.document.info.author.clone().unwrap_or_default();
        let (kind, shown) = match value {
            2 => {
                // What stands around a number belongs to its kind.
                let kind = numbers(flow.numbers);
                let (before, after) = kind.map_or(("", ""), |kind| (kind.before, kind.after));
                for (text, is_first) in [(before, true), (after, false)] {
                    if !text.is_empty() {
                        self.put(flow, InlineKind::Text(text.to_owned()))?;
                    }
                    if is_first {
                        self.field(flow, FieldKind::PageNumber, "")?;
                    }
                }
                return Ok(());
            }
            3 => (FieldKind::PageCount, ""),
            4 => (FieldKind::Time, ""),
            7 => (FieldKind::Date, ""),
            _ => {
                let (word, shown) = match value {
                    0 => ("FILENAME", ""),
                    1 => ("FILENAME \\p", ""),
                    5 => ("CREATEDATE \\@ \"HH:mm\"", ""),
                    6 => ("SAVEDATE \\@ \"HH:mm\"", ""),
                    8 => ("CREATEDATE", ""),
                    9 => ("SAVEDATE", ""),
                    10 => ("USERNAME", ""),
                    11 => ("AUTHOR", &author[..]),
                    12 => ("LASTSAVEDBY", ""),
                    _ => {
                        self.lose(What::Field, How::Dropped);
                        return Ok(());
                    }
                };
                (FieldKind::Word(word.to_owned()), shown)
            }
        };
        self.field(flow, kind, shown)
    }

    fn field(&mut self, flow: &mut Flow, kind: FieldKind, shown: &str) -> Result<(), Error> {
        self.budget.memory(shown.len() + size_of::<Inline>())?;
        let result = if shown.is_empty() {
            Vec::new()
        } else {
            vec![Inline { props: self.props(&flow.look), ..Inline::text(shown) }]
        };
        self.put(flow, InlineKind::Field(Field { kind, result }))
    }

    fn put(&mut self, flow: &mut Flow, kind: InlineKind) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        let props = match &flow.chars {
            Some(chars) => chars.clone(),
            None => flow.chars.insert(self.chars(&flow.look)).clone(),
        };
        if let (InlineKind::Text(more), Some(Inline { props: last, kind: InlineKind::Text(text), .. })) =
            (&kind, flow.inlines.last_mut())
            && *last == props
        {
            text.push_str(more);
            return Ok(());
        }
        flow.inlines.push(Inline { props, ..Inline::new(kind) });
        Ok(())
    }
}

/// A tab stop: where it is, what the text does there, and what fills the room before it.
fn stop_of(stop: u16) -> Option<TabStop> {
    let position = twips(i64::from(stop >> 4) * STOP);
    (position > Length::ZERO).then_some(TabStop {
        position,
        kind: match stop & 3 {
            0 => TabKind::Left,
            1 => TabKind::Center,
            2 => TabKind::Right,
            _ => TabKind::Decimal,
        },
        leader: match stop >> 2 & 3 {
            0 => TabLeader::None,
            1 => TabLeader::Dots,
            _ => TabLeader::Line,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_stops() {
        let stop = |stop| {
            stop_of(stop).map(|stop| {
                (stop.position.in_units(docmeleon_core::Unit::per_inch(1440)), stop.kind, stop.leader)
            })
        };
        assert_eq!(stop(0x4922), Some((9360, TabKind::Right, TabLeader::None)));
        assert_eq!(stop(0x3dea), Some((7920, TabKind::Right, TabLeader::Line)));
        assert_eq!(stop(0x3c76), Some((7736, TabKind::Right, TabLeader::Dots)));
        assert_eq!(stop(0x3b11), Some((7560, TabKind::Center, TabLeader::None)));
        assert_eq!(stop(0x000f), None);
    }
}
