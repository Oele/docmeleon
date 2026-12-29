//! From lines to paragraphs.

use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, Length, Rgb, Unit};
use docmeleon_text::{
    Alignment, Break, CharProps, Inline, InlineKind, LineSpacing, NoteId, ParaProps, Paragraph, Position,
    TabStop, Underline,
};

use crate::file::{Pitch, Ruler};
use crate::lines::{BOLD, ITALIC, Item, LIGHT, SUB, SUPER, TextLine, UNDERLINE};

/// The program shows and prints all letters as wide.
const FONT: &str = "Courier";
/// A line is a sixth of an inch high, whatever is on it.
const LINE: i64 = 12;
/// What is printed light.
const GREY: Color = Color::Rgb(Rgb::from_bytes([0x80; 3]));

impl Pitch {
    /// So many letters.
    pub(crate) fn letters(self, count: u32) -> Length {
        let per_inch = match self {
            Pitch::Pica => 10,
            Pitch::Elite => 12,
            Pitch::Condensed => 17,
            Pitch::Expanded => 5,
        };
        Length::new(count.into(), Unit::per_inch(per_inch))
    }

    /// The size of Courier with letters that wide, and how far they are apart beside that.
    fn size(self) -> (Length, Length) {
        match self {
            Pitch::Pica => (Length::points(12), Length::ZERO),
            Pitch::Elite => (Length::points(10), Length::ZERO),
            Pitch::Condensed => (Length::points(7), Length::ZERO),
            Pitch::Expanded => (Length::points(12), Length::twips(144)),
        }
    }
}

/// What letters are if nothing is said of them.
fn plain_chars() -> CharProps {
    CharProps {
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        color: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: Some(Length::ZERO),
        ..CharProps::default()
    }
}

/// The same for paragraphs.
fn plain_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        keep_together: Some(false),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        ..ParaProps::default()
    }
}

/// What holds for most of a document, and how its paragraphs come from their lines.
pub(crate) struct Maker {
    pub(crate) chars: CharProps,
    pub(crate) paras: ParaProps,
    /// From the left edge of the text to the right one.
    pub(crate) width: Length,
    font: Arc<str>,
}

/// What else a paragraph needs beside its lines.
pub(crate) struct Around<'a> {
    pub(crate) ruler: &'a Ruler,
    /// A footnote starts with it.
    pub(crate) is_note: bool,
    /// The numbers of the footnotes that the text has had so far.
    pub(crate) marks: &'a mut Vec<u32>,
}

impl Maker {
    /// One for texts of which most have this ruler.
    pub(crate) fn new(main: &Ruler, is_justified: bool, width: Length) -> Maker {
        let font: Arc<str> = FONT.into();
        let mut maker = Maker { chars: CharProps::default(), paras: ParaProps::default(), width, font };
        let (size, spacing) = main.pitch.size();
        let spacing = Some(spacing).filter(|&spacing| spacing != Length::ZERO);
        maker.chars =
            CharProps { font: Some(maker.font.clone()), size: Some(size), spacing, ..CharProps::default() };
        maker.paras = ParaProps {
            alignment: is_justified.then_some(Alignment::Justify),
            right: Some(maker.right(main, main.width)).filter(|&right| right != Length::ZERO),
            line_spacing: Some(LineSpacing::Exactly(Length::points(LINE))),
            tabs: Some(stops(main, main.tabs.iter().copied())),
            ..ParaProps::default()
        };
        maker
    }

    /// The right indent of lines of so many letters.
    fn right(&self, ruler: &Ruler, count: u32) -> Length {
        (self.width - ruler.pitch.letters(count)).max(Length::ZERO)
    }

    /// What a look comes to beyond what holds for most.
    pub(crate) fn look(&self, look: u8, pitch: Pitch) -> CharProps {
        let has = |bit: u8| look & bit != 0;
        let (size, spacing) = pitch.size();
        let all = CharProps {
            font: Some(self.font.clone()),
            size: Some(size),
            bold: Some(has(BOLD)),
            italic: Some(has(ITALIC)),
            underline: Some(if has(UNDERLINE) { Underline::Single } else { Underline::None }),
            color: Some(if has(LIGHT) { GREY } else { Color::Auto }),
            position: Some(match (has(SUPER), has(SUB)) {
                (true, _) => Position::Super,
                (false, true) => Position::Sub,
                (false, false) => Position::Normal,
            }),
            spacing: Some(spacing),
            ..CharProps::default()
        };
        all.beyond(&self.chars, &plain_chars())
    }

    /// The paragraphs in lines of which none is blank.
    pub(crate) fn paragraphs(
        &self,
        lines: &[TextLine],
        around: &mut Around<'_>,
        budget: &mut Budget,
        mut add: impl FnMut(Paragraph),
    ) -> Result<(), Error> {
        let width = around.ruler.width;
        let longest = lines.iter().map(TextLine::end).max().unwrap_or(0);
        // Long lines that end for good in the middle of a text come from elsewhere: a hyphen says nothing there.
        let mut before_last = lines.iter().take(lines.len().saturating_sub(1));
        let is_hard = !lines.iter().any(|line| line.is_soft)
            && before_last.any(|line| !line.may_go_on() && line.end() >= width / 4 * 3);
        let mut from = 0;
        for to in 1..=lines.len() {
            let goes_on = to < lines.len()
                && (!is_hard || lines[to - 1].is_parted())
                && lines[to - 1].goes_on(&lines[to], to - 1 == from, width, longest);
            if !goes_on {
                add(self.paragraph(&lines[from..to], around, budget)?);
                around.is_note = false;
                from = to;
            }
        }
        Ok(())
    }

    /// The paragraph that lines make. One without lines has no text.
    pub(crate) fn paragraph(
        &self,
        lines: &[TextLine],
        around: &mut Around<'_>,
        budget: &mut Budget,
    ) -> Result<Paragraph, Error> {
        budget.memory(size_of::<Paragraph>())?;
        let ruler = around.ruler;
        let empty = TextLine::default();
        let (first, last) = (lines.first().unwrap_or(&empty), lines.last().unwrap_or(&empty));
        let is_long = lines.len() > 1;
        // Where its text begins: what is before it is no text but for spaces that somebody typed on a line of its own.
        let (indent, indents) = first.indent();
        let (start, skipped, left) = match lines.get(1) {
            Some(second) => (first.natural_start(), first.start().1, second.start().0),
            None => (indent, indents, indent),
        };
        let mut place = Placed { alignment: None, left, start };
        if is_long {
            let is_justified = lines.iter().any(TextLine::is_filled)
                || ruler.is_justified == Some(true)
                    && lines[..lines.len() - 1].iter().all(|line| line.end() == ruler.width);
            place.alignment = Some(if is_justified { Alignment::Justify } else { Alignment::Left });
        } else if indents == 1 && !around.is_note {
            place.alone(first.end(), ruler);
        }

        let mut inlines = Inlines { all: Vec::new(), look: None, maker: self, pitch: ruler.pitch };
        if around.is_note {
            inlines.kind(InlineKind::NoteNumber, 0, budget)?;
            if place.left > 0 && place.start == place.left {
                place.start = 0;
                inlines.kind(InlineKind::Tab, 0, budget)?;
            } else {
                inlines.letter(' ', 0, budget)?;
            }
        }
        let mut went = Vec::new();
        for (n, line) in lines.iter().enumerate() {
            let is_last = n + 1 == lines.len();
            if n > 0 && line.starts_page {
                inlines.kind(InlineKind::Break(Break::Page), 0, budget)?;
            }
            let skipped = if n == 0 { skipped } else { line.start().1 };
            for cell in &line.cells[skipped..] {
                match cell.item {
                    Item::Letter(letter) => inlines.letter(letter, cell.look, budget)?,
                    Item::Space => inlines.letter(' ', cell.look, budget)?,
                    Item::Fixed => inlines.letter(if is_long { '\u{a0}' } else { ' ' }, cell.look, budget)?,
                    // It is seen where the line ends there, and elsewhere if there is no such line.
                    Item::Hyphen if !is_last && cell.to == line.end() => {
                        inlines.letter('\u{ad}', cell.look, budget)?
                    }
                    Item::Hyphen => inlines.letter('-', cell.look, budget)?,
                    Item::Note(number) => {
                        let id = NoteId(u32::try_from(around.marks.len()).unwrap_or(u32::MAX));
                        around.marks.push(number);
                        inlines.kind(InlineKind::Note(id), cell.look, budget)?;
                    }
                    Item::Tab => {
                        went.push((cell.from, cell.to));
                        inlines.kind(InlineKind::Tab, cell.look, budget)?;
                    }
                }
            }
            if !is_last && !line.ends_in_word() {
                let look = line.cells.last().map_or(0, |cell| cell.look);
                inlines.letter(' ', look, budget)?;
            }
        }

        let letters = |count: u32| ruler.pitch.letters(count);
        let spacing = LineSpacing::Exactly(Length::points(LINE * i64::from(first.spacing.max(1))));
        let all = ParaProps {
            alignment: place.alignment.or(self.paras.alignment),
            left: Some(letters(place.left)),
            // A line that is longer than its ruler says is so on paper as well.
            right: Some(self.right(ruler, lines.iter().map(TextLine::end).fold(ruler.width, u32::max))),
            first_line: Some(letters(place.start) - letters(place.left)),
            line_spacing: Some(spacing),
            tabs: Some(tabs(ruler, place.left, &went)),
            keep_together: Some(is_long && lines[..lines.len() - 1].iter().any(|line| line.is_tied)),
            keep_with_next: Some(last.is_tied),
            page_break_before: Some(first.starts_page),
            ..ParaProps::default()
        };
        let props = all.beyond(&self.paras, &plain_paras());
        budget.memory(size_of::<TabStop>() * props.tabs.as_ref().map_or(0, Vec::len))?;
        Ok(Paragraph { props, inlines: inlines.all, ..Paragraph::default() })
    }
}

/// How a paragraph stands, in columns.
struct Placed {
    alignment: Option<Alignment>,
    left: u32,
    /// Where its first line starts.
    start: u32,
}

impl Placed {
    /// A line alone may be in the middle: the program has one indent before it then, which goes by the first tab stop.
    fn alone(&mut self, end: u32, ruler: &Ruler) {
        let indent = self.left;
        let next = ruler.tabs.iter().find(|&&stop| stop > 0).copied();
        let free = ruler.width.saturating_sub(end - indent);
        if next == Some(indent) || end > ruler.width {
            return;
        }
        self.alignment = if (2 * indent).abs_diff(free) <= 2 {
            Some(Alignment::Center)
        } else if indent == free && next.is_some_and(|next| indent > next) {
            Some(Alignment::Right)
        } else {
            return;
        };
        (self.left, self.start) = (0, 0);
    }
}

/// The tab stops of a paragraph whose tabs went from one column to another. They are those of its ruler, unless it was
/// typed below another one.
fn tabs(ruler: &Ruler, left: u32, went: &[(u32, u32)]) -> Vec<TabStop> {
    let next = |from: u32| ruler.tabs.iter().copied().chain([left]).filter(|&stop| stop > from).min();
    if went.iter().all(|&(from, to)| next(from) == Some(to)) {
        return stops(ruler, ruler.tabs.iter().copied());
    }
    let is_passed = |stop: u32| went.iter().any(|&(from, to)| from < stop && stop < to);
    let mut all: Vec<u32> = ruler.tabs.iter().copied().filter(|&stop| !is_passed(stop)).collect();
    all.extend(went.iter().map(|&(_, to)| to));
    all.sort_unstable();
    all.dedup();
    stops(ruler, all.into_iter())
}

/// How many tab stops a paragraph has at most.
const MOST_STOPS: usize = 60;

fn stops(ruler: &Ruler, columns: impl Iterator<Item = u32>) -> Vec<TabStop> {
    let stop = |column: u32| TabStop { position: ruler.pitch.letters(column), ..TabStop::default() };
    columns.take(MOST_STOPS).map(stop).collect()
}

/// What a paragraph consists of, as it is made.
pub(crate) struct Inlines<'a> {
    pub(crate) all: Vec<Inline>,
    /// The look of the last, if that is text.
    pub(crate) look: Option<u8>,
    pub(crate) maker: &'a Maker,
    pub(crate) pitch: Pitch,
}

impl Inlines<'_> {
    pub(crate) fn letter(&mut self, letter: char, look: u8, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(letter.len_utf8())?;
        if self.look == Some(look)
            && let Some(Inline { kind: InlineKind::Text(text), .. }) = self.all.last_mut()
        {
            text.push(letter);
            return Ok(());
        }
        self.kind(InlineKind::Text(letter.into()), look, budget)?;
        self.look = Some(look);
        Ok(())
    }

    pub(crate) fn kind(&mut self, kind: InlineKind, look: u8, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(size_of::<Inline>())?;
        self.look = None;
        self.all.push(Inline { props: self.maker.look(look, self.pitch), ..Inline::new(kind) });
        Ok(())
    }
}
