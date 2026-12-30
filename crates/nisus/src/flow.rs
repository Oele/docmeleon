//! From a stretch of a text to paragraphs.

use std::ops::Range;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Losses, Place, What};
use docmeleon_packing::charset;
use docmeleon_text::*;

use crate::looks::{self, Font};
use crate::numbers::{Counts, PAGE, PAGES, Variable};
use crate::parts::{Look, Parts, Placed, Story};

/// The signs in a text that are no letters.
mod sign {
    pub(super) const PICTURE: u8 = 0x01;
    pub(super) const TAB: u8 = 0x09;
    pub(super) const LINE_FEED: u8 = 0x0a;
    pub(super) const NEW_LINE: u8 = 0x0b;
    pub(super) const DATE: u8 = 0x0f;
    pub(super) const TIME: u8 = 0x10;
    pub(super) const NAME: u8 = 0x11;
    pub(super) const PAGE_NUMBER: u8 = 0x12;
    pub(super) const NOTE: u8 = 0x1c;
    pub(super) const NUMBER: u8 = 0x1d;
    /// Those that a [`Variable`](crate::Variable) says more of.
    pub(super) const WORKED_OUT: [u8; 6] = [DATE, TIME, NAME, PAGE_NUMBER, NOTE, NUMBER];
}
/// A new page.
pub(crate) const NEW_PAGE: u8 = 0x0c;

/// The font of the picture in a line.
const PICTURE_FONT: u16 = 0xff01;
/// What a [`NamedLook`](crate::NamedLook) is: a look, or the name of a mark that text refers to.
const LOOK: u16 = 0;
const REFERENCE: u16 = 2;
/// The marks for lists, such as the index, are among the bits that a look has.
const LISTED: u16 = 1;

/// Which text of [`Parts::stories`] something is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    Text,
    Bands,
    Notes,
}

/// A look as the model has it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Drawn {
    pub(crate) font: Font,
    chars: CharProps,
    style: Option<StyleId>,
}

impl Drawn {
    /// That of text of which nothing is said.
    fn plain() -> Drawn {
        Drawn { font: Font { page: Some(charset::MAC_ROMAN), ..Font::default() }, ..Drawn::default() }
    }
}

/// A text with where its paragraphs start and which of its signs are worked out how.
#[derive(Debug, Default)]
pub(crate) struct Lines {
    starts: Vec<usize>,
    variables: Vec<u32>,
}

impl Lines {
    pub(crate) fn new(story: &Story, looks: &[Look], budget: &mut Budget) -> Result<Lines, Error> {
        let Story { text, runs, .. } = story;
        budget.work(text.len() + 4 * runs.len())?;
        let ends = || text.iter().enumerate().filter(|(_, byte)| **byte == b'\r').map(|(at, _)| at + 1);
        budget.memory(size_of::<usize>() * (1 + ends().count()) + 4 * runs.len())?;
        let of_sign = |&(at, look): &(usize, u16)| {
            text.get(at).filter(|byte| sign::WORKED_OUT.contains(byte))?;
            looks.get(usize::from(look))?.variable
        };
        let mut variables: Vec<u32> = runs.iter().filter_map(of_sign).collect();
        variables.sort_unstable();
        variables.dedup();
        Ok(Lines { starts: std::iter::once(0).chain(ends()).collect(), variables })
    }

    /// The paragraph that has this place.
    pub(crate) fn paragraph(&self, at: usize) -> usize {
        self.starts.partition_point(|&start| start <= at).saturating_sub(1)
    }

    /// Where a paragraph starts; none behind the last one.
    pub(crate) fn start(&self, paragraph: u32) -> Option<usize> {
        self.starts.get(paragraph as usize).copied()
    }
}

/// What makes paragraphs of the text.
pub(crate) struct Reader<'p> {
    pub(crate) parts: &'p Parts,
    pub(crate) document: Document,
    pub(crate) losses: Losses,
    pub(crate) budget: Budget,
    pub(crate) lines: [Lines; 3],
    pub(crate) looks: Vec<Drawn>,
    /// The set of characters that names are in: that of most of the text.
    pub(crate) page: Option<u16>,
    /// The style of each look with a name, and of each ruler with one.
    pub(crate) look_styles: Vec<Option<StyleId>>,
    pub(crate) ruler_styles: Vec<(Vec<u8>, StyleId)>,
    /// How wide the text is in each of the three.
    pub(crate) widths: [Length; 3],
    pub(crate) counts: Counts,
    /// How many paragraphs of the text are read.
    pub(crate) paragraph: u64,
    pub(crate) next_mark: usize,
    pub(crate) next_note: usize,
    /// The pictures that are in the document already, by their numbers.
    pub(crate) pictures: Vec<(u16, PictureId)>,
}

/// A paragraph that is being made.
#[derive(Default)]
struct Line {
    inlines: Vec<Inline>,
}

impl<'p> Reader<'p> {
    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    /// What the looks of a table come to.
    pub(crate) fn draw(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        self.budget.memory(parts.looks.len() * size_of::<Drawn>())?;
        self.budget.work(parts.looks.len().saturating_mul(1 + parts.fonts.len()))?;
        let nothing = CharProps::default();
        let plain = looks::plain();
        for look in &parts.looks {
            let font = looks::font(look.font, &parts.fonts);
            let is_look = |named: &u16| {
                parts.named_looks.get(usize::from(*named)).is_some_and(|named| named.kind == LOOK)
            };
            // The last one is the one that was chosen last.
            let named = look.named.iter().rev().find(|named| is_look(named));
            let style = named.and_then(|&named| self.look_styles[usize::from(named)]);
            let below = style.and_then(|id| self.document.styles.get(id.0 as usize));
            let base = below.map_or(&nothing, |style| &style.chars).over(&self.document.default_chars);
            let chars = looks::chars(look, &font).beyond(&base, &plain);
            self.looks.push(Drawn { font, chars, style });
        }
        Ok(())
    }

    /// The paragraphs of a stretch of one of the texts. It ends behind the end of a paragraph, or behind the start of a new page.
    pub(crate) fn blocks(&mut self, of: Of, range: Range<usize>) -> Result<Vec<Block>, Error> {
        let parts = self.parts;
        let story = &parts.stories[of as usize];
        let mut blocks = Vec::new();
        let mut at = range.start;
        let mut number = self.lines[of as usize].paragraph(at);
        let mut ruler = story.rulers.partition_point(|ruler| (ruler.0 as usize) < number + 1);
        let mut placed = story.placed.partition_point(|placed| (placed.paragraph as usize) < number);
        if self.lines[of as usize].starts.get(number) != Some(&at) {
            placed = story.placed.partition_point(|placed| (placed.paragraph as usize) <= number);
        }
        let mut run = story.runs.partition_point(|run| run.0 <= at).saturating_sub(1);
        loop {
            let next = self.lines[of as usize].starts.get(number + 1).copied();
            let end = next.map_or(story.text.len(), |next| next - 1).min(range.end);
            let is_cut = next.is_none_or(|next| next > range.end);
            // A new page after which a section starts is that section's.
            let stop =
                if is_cut && end > at && range.end < story.text.len() && story.text[end - 1] == NEW_PAGE {
                    end - 1
                } else {
                    end
                };
            let from = placed;
            while story.placed.get(placed).is_some_and(|placed| placed.paragraph as usize <= number) {
                placed += 1;
            }
            self.placed(&story.placed[from..placed], &mut blocks)?;
            // Nothing but the new page is there of this paragraph.
            if stop == at && stop < end && !blocks.is_empty() {
                return Ok(blocks);
            }
            let mut line = Line::default();
            loop {
                while story.runs.get(run + 1).is_some_and(|run| run.0 <= at) {
                    run += 1;
                }
                if of == Of::Text {
                    self.marks(at, &mut line)?;
                }
                if at >= stop {
                    break;
                }
                let mut to = story.runs.get(run + 1).map_or(stop, |run| run.0.min(stop));
                if of == Of::Text
                    && let Some(mark) = parts.marks.get(self.next_mark)
                {
                    to = to.min(mark.at);
                }
                let look = story.runs.get(run).filter(|run| run.0 <= at).map(|run| usize::from(run.1));
                self.stretch(of, &story.text[at..to], look, &mut line)?;
                at = to;
            }
            while story.rulers.get(ruler).is_some_and(|ruler| ruler.0 as usize <= number) {
                ruler += 1;
            }
            let (style, props) = self.paras(ruler.checked_sub(1).map(|at| &story.rulers[at].1), of);
            let mark = story.runs.get(run).filter(|run| run.0 <= at).map(|run| usize::from(run.1));
            let mark = mark.and_then(|look| self.looks.get(look)).map(|look| look.chars.clone());
            self.budget.memory(size_of::<Block>() + props.tabs.as_ref().map_or(0, Vec::len) * 24)?;
            blocks.push(Block::Paragraph(Paragraph {
                style,
                props,
                inlines: line.inlines,
                mark: mark.unwrap_or_default(),
                ..Paragraph::default()
            }));
            if of == Of::Text {
                self.paragraph += 1;
            }
            at = end + 1;
            number += 1;
            if at >= range.end {
                return Ok(blocks);
            }
        }
    }

    /// The style and what a paragraph says beyond it.
    fn paras(&self, ruler: Option<&crate::parts::Ruler>, of: Of) -> (Option<StyleId>, ParaProps) {
        let Some(ruler) = ruler else { return (None, ParaProps::default()) };
        let own = looks::paras(ruler, self.widths[of as usize]);
        let named = self.ruler_styles.iter().find(|(name, _)| !name.is_empty() && *name == ruler.name);
        let Some(&(_, id)) = named else { return (None, own) };
        let base = &self.document.styles[id.0 as usize].paras;
        (Some(id), own.beyond(base, &looks::plain_paras()))
    }

    /// The marks that are at a place.
    fn marks(&mut self, at: usize, line: &mut Line) -> Result<(), Error> {
        while let Some(mark) = self.parts.marks.get(self.next_mark).filter(|mark| mark.at <= at) {
            self.next_mark += 1;
            let name: Arc<str> = looks::text(&mark.name, self.page).into();
            let bookmark = if mark.is_end { Bookmark::End(name) } else { Bookmark::Start(name) };
            self.budget.memory(size_of::<Inline>() + 3 * mark.name.len())?;
            line.inlines.push(Inline::new(InlineKind::Bookmark(bookmark)));
        }
        Ok(())
    }

    /// Text that has one look.
    fn stretch(
        &mut self,
        of: Of,
        mut text: &[u8],
        look: Option<usize>,
        line: &mut Line,
    ) -> Result<(), Error> {
        let parts = self.parts;
        let own = look.and_then(|look| parts.looks.get(look));
        let drawn = look.and_then(|look| self.looks.get(look)).cloned().unwrap_or_else(Drawn::plain);
        if let Some(own) = own {
            if drawn.font.is_lost {
                self.lose(What::Font, How::Replaced);
            }
            if looks::has_lines(own) {
                self.lose(What::CharacterFormat, How::Dropped);
            }
            if own
                .named
                .iter()
                .any(|&at| parts.named_looks.get(usize::from(at)).is_some_and(|n| n.kind == LISTED))
            {
                self.lose(What::Own, How::Dropped);
            }
        }
        self.budget.work(text.len())?;
        while let Some(&byte) = text.first() {
            let len = text.iter().position(u8::is_ascii_control).unwrap_or(text.len());
            if len > 0 {
                let letters = self.letters(&text[..len], &drawn.font);
                self.put(InlineKind::Text(letters), &drawn, line)?;
                text = &text[len..];
                continue;
            }
            text = &text[1..];
            let kind = match byte {
                sign::TAB => InlineKind::Tab,
                sign::NEW_LINE => InlineKind::LineBreak,
                // Text of another computer has one at the start of each line.
                sign::LINE_FEED if line.inlines.is_empty() => continue,
                sign::LINE_FEED => InlineKind::LineBreak,
                NEW_PAGE => InlineKind::Break(Break::Page),
                sign::DATE => field(self.date(self.variable(of, own).map_or(0, |date| date.form))),
                sign::TIME => field(FieldKind::Time),
                sign::NAME => field(FieldKind::Word("FILENAME".to_owned())),
                sign::PICTURE => match own.filter(|own| own.font == PICTURE_FONT) {
                    Some(own) => match self.picture(own.picture, own.edges)? {
                        Some(picture) => InlineKind::Picture(picture),
                        None => continue,
                    },
                    None => {
                        self.lose(What::Picture, How::Dropped);
                        continue;
                    }
                },
                sign::NOTE if of == Of::Notes => InlineKind::NoteNumber,
                sign::NOTE => match self.note(of)? {
                    Some(note) => InlineKind::Note(note),
                    None => continue,
                },
                sign::PAGE_NUMBER | sign::NUMBER => {
                    self.number(of, byte, own, &drawn, line)?;
                    continue;
                }
                _ => {
                    self.lose(What::Character, How::Dropped);
                    continue;
                }
            };
            self.put(kind, &drawn, line)?;
        }
        Ok(())
    }

    fn letters(&mut self, bytes: &[u8], font: &Font) -> String {
        let of_sign = |&byte: &u8| match byte {
            b' ' => ' ',
            _ => char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN),
        };
        let text =
            if font.has_signs { bytes.iter().map(of_sign).collect() } else { looks::text(bytes, font.page) };
        if text.contains(charset::UNKNOWN) {
            self.lose(What::Character, How::Replaced);
        }
        text
    }

    fn put(&mut self, kind: InlineKind, drawn: &Drawn, line: &mut Line) -> Result<(), Error> {
        if let InlineKind::Text(text) = &kind {
            self.budget.memory(text.len())?;
            if let Some(Inline { style, props, kind: InlineKind::Text(last), .. }) = line.inlines.last_mut()
                && (*style, &*props) == (drawn.style, &drawn.chars)
            {
                last.push_str(text);
                return Ok(());
            }
        }
        self.budget.memory(size_of::<Inline>())?;
        line.inlines.push(Inline { style: drawn.style, props: drawn.chars.clone(), ..Inline::new(kind) });
        Ok(())
    }

    /// The next note, if the file has one.
    fn note(&mut self, of: Of) -> Result<Option<NoteId>, Error> {
        let at = self.next_note;
        let Some(&end) = self.parts.notes.get(at).filter(|_| of == Of::Text) else {
            self.lose(What::Note, How::Dropped);
            return Ok(None);
        };
        self.next_note += 1;
        let first = at.checked_sub(1).map_or(0, |before| self.parts.notes[before]);
        let lines = &self.lines[Of::Notes as usize];
        let len = self.parts.stories[Of::Notes as usize].text.len();
        let (from, to) = (lines.start(first), lines.start(end).unwrap_or(len));
        let blocks = match from.filter(|&from| from < to) {
            Some(from) => self.blocks(Of::Notes, from..to)?,
            None => {
                self.lose(What::Note, How::Dropped);
                return Ok(None);
            }
        };
        self.budget.memory(size_of::<Note>())?;
        let id = NoteId(self.document.notes.len() as u32);
        self.document.notes.push(Note { blocks, ..Note::default() });
        Ok(Some(id))
    }

    /// What the file says of the sign with a look.
    fn variable(&self, of: Of, look: Option<&Look>) -> Option<&'p Variable> {
        let place = self.lines[of as usize].variables.binary_search(&look?.variable?).ok()?;
        self.parts.stories[of as usize].variables.get(place)
    }

    /// A date. How the Macintosh wrote it is known for English only.
    fn date(&self, form: u16) -> FieldKind {
        let form = match (form & 0x0f, form & 0x80 != 0) {
            _ if self.page != Some(charset::MAC_ROMAN) => return FieldKind::Date,
            (1, false) => "dddd, MMMM d, yyyy",
            (1, true) => "MMMM d, yyyy",
            (2, false) => "ddd, MMM d, yyyy",
            (2, true) => "MMM d, yyyy",
            _ => return FieldKind::Date,
        };
        FieldKind::Word(format!("DATE \\@ \"{form}\""))
    }

    /// A number that the program works out: of a page, or of a series, which is text here.
    fn number(
        &mut self,
        of: Of,
        byte: u8,
        look: Option<&Look>,
        drawn: &Drawn,
        line: &mut Line,
    ) -> Result<(), Error> {
        let parts = self.parts;
        let variable = self.variable(of, look);
        let page = Variable { series: PAGE, ..Variable::default() };
        let Some(variable) = variable.or((byte == sign::PAGE_NUMBER).then_some(&page)) else {
            self.lose(What::Field, How::Dropped);
            return Ok(());
        };
        if of == Of::Text && variable.series < PAGE {
            self.counts.count(variable.series);
            self.lose(What::Field, How::Replaced);
        }
        let reference = look.and_then(|look| {
            let mut named = look.named.iter().filter_map(|&at| parts.named_looks.get(usize::from(at)));
            named.rfind(|named| named.kind == REFERENCE && !named.name.is_empty())
        });
        if !variable.prefix.is_empty() {
            let prefix = self.letters(&variable.prefix, &drawn.font);
            self.put(InlineKind::Text(prefix), drawn, line)?;
        }
        let own = [variable.series];
        for &code in if variable.pattern.is_empty() { &own[..] } else { &variable.pattern } {
            let kind = match code {
                PAGE => match reference {
                    Some(mark) => {
                        let name = looks::text(&mark.name, self.page).replace(['"', '\\'], "");
                        field(FieldKind::Word(format!("PAGEREF \"{name}\" \\h")))
                    }
                    None => field(self.page_number(variable.kind)),
                },
                PAGES => field(FieldKind::PageCount),
                0..PAGE => {
                    let same = |other: &&Variable| other.series == code;
                    let of_series = parts.series.iter().find(same).map_or(NumberKind::Decimal, |v| v.kind);
                    let kind = if code == variable.series { variable.kind } else { of_series };
                    InlineKind::Text(kind.show(self.counts.now(code), None))
                }
                _ => InlineKind::Text(self.letters(&[code], &drawn.font)),
            };
            self.put(kind, drawn, line)?;
        }
        Ok(())
    }

    /// The field for the number of a page. Where numbers begin again it is said what they look like, and otherwise only here.
    fn page_number(&self, kind: NumberKind) -> FieldKind {
        let look = match kind {
            _ if !self.parts.restarts.is_empty() => return FieldKind::PageNumber,
            NumberKind::UpperRoman => "ROMAN",
            NumberKind::LowerRoman => "roman",
            NumberKind::UpperLetter => "ALPHABETIC",
            NumberKind::LowerLetter => "alphabetic",
            _ => return FieldKind::PageNumber,
        };
        FieldKind::Word(format!("PAGE \\* {look}"))
    }

    /// Pictures that hang on a paragraph: in a paragraph before it.
    pub(crate) fn placed(&mut self, placed: &[Placed], blocks: &mut Vec<Block>) -> Result<(), Error> {
        let mut inlines = Vec::new();
        let mut left = Length::ZERO;
        for one in placed {
            let Some(picture) = self.picture(one.picture, one.edges)? else { continue };
            self.lose(What::Picture, How::Approximated);
            if inlines.is_empty() {
                left = Length::points(one.edges[1].max(0).into());
            }
            self.budget.memory(size_of::<Inline>())?;
            inlines.push(Inline::new(InlineKind::Picture(picture)));
        }
        if !inlines.is_empty() {
            self.budget.memory(size_of::<Block>())?;
            let props = ParaProps { left: (left > Length::ZERO).then_some(left), ..ParaProps::default() };
            blocks.push(Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() }));
        }
        Ok(())
    }

    /// A picture by its number, as large as its edges say.
    fn picture(&mut self, number: u16, edges: [i16; 4]) -> Result<Option<PlacedPicture>, Error> {
        let [top, left, bottom, right] = edges.map(i64::from);
        let known = self.pictures.binary_search_by_key(&number, |known| known.0);
        let id = match known {
            Ok(at) => self.pictures[at].1,
            Err(at) => {
                let pictures = &self.parts.pictures;
                let found = pictures.binary_search_by_key(&number, |picture| picture.0);
                let Some((_, data)) =
                    found.ok().map(|at| &pictures[at]).filter(|picture| picture.1.len() > 10)
                else {
                    self.lose(What::Picture, How::Dropped);
                    return Ok(None);
                };
                self.budget.memory(size_of::<Picture>() + data.len() + 8)?;
                let id = PictureId(self.document.pictures.len() as u32);
                self.document.pictures.push(Picture { kind: PictureKind::Pict, data: data[..].into() });
                self.pictures.insert(at, (number, id));
                id
            }
        };
        let side = |length: i64| (length > 0).then(|| Length::points(length));
        let (width, height) = (side(right - left), side(bottom - top));
        Ok(Some(PlacedPicture { width, height, ..PlacedPicture::new(id) }))
    }

    /// The edges of a picture as it says them itself.
    pub(crate) fn own_edges(&self, number: u16) -> [i16; 4] {
        let pictures = &self.parts.pictures;
        let found = pictures.binary_search_by_key(&number, |picture| picture.0);
        let data = found.map_or(&[][..], |at| &pictures[at].1);
        let side = |at: usize| data.get(at..).and_then(<[u8]>::first_chunk).copied().unwrap_or_default();
        [2, 4, 6, 8].map(|at| i16::from_be_bytes(side(at)))
    }
}

fn field(kind: FieldKind) -> InlineKind {
    InlineKind::Field(Field { kind, result: Vec::new() })
}
