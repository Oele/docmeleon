//! From lines to paragraphs.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{
    Alignment, Break, CharProps, Field, FieldKind, Inline, InlineKind, LineSpacing, ParaProps, Paragraph,
    StyleId, TabKind, TabLeader, TabStop,
};

use crate::commands::Ruler;
use crate::looks::{Look, PROPORTIONAL_ON, Sort, props};
use crate::pages::Grid;

/// What stands in a line for what is no letter.
pub(crate) const TAB: char = '\t';
pub(crate) const INDENT: char = '\u{b}';
pub(crate) const PAGE_END: char = '\u{c}';
pub(crate) const NUMBER: char = '\u{1}';

/// A letter, with its look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    pub(crate) letter: char,
    pub(crate) look: Look,
}

/// A line of text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextLine {
    pub(crate) cells: Vec<Cell>,
    /// The paragraph goes on in the next one.
    pub(crate) is_soft: bool,
    /// The program put a hyphen at its end.
    pub(crate) is_parted: bool,
}

impl TextLine {
    pub(crate) fn is_blank(&self) -> bool {
        self.cells.is_empty()
    }
}

/// What holds for lines from a place on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub(crate) ruler: Arc<Ruler>,
    /// How high a line is, and how far lines are apart, in thousandths of that.
    pub(crate) line: Length,
    pub(crate) spacing: i64,
    pub(crate) is_justified: bool,
    pub(crate) leader: TabLeader,
    pub(crate) has_widows: bool,
}

/// A style of the file as the document has it.
pub(crate) struct Known {
    pub(crate) id: StyleId,
    pub(crate) sort: Sort,
    pub(crate) props: CharProps,
}

/// What holds for a whole document, and how its paragraphs come from their lines.
pub(crate) struct Maker {
    pub(crate) grid: Grid,
    pub(crate) chars: CharProps,
    pub(crate) paras: ParaProps,
    /// How many letters go on a line where the file does not say it, and on those that the pages are made for.
    pub(crate) usual: u32,
    pub(crate) main: u32,
    /// How far a line may go on to the right of that.
    pub(crate) free: Length,
    pub(crate) styles: Vec<Option<Known>>,
    looks: HashMap<Look, CharProps>,
}

/// What a paragraph is beside its lines.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Also {
    pub(crate) is_centred: bool,
    /// It is on one page with the next.
    pub(crate) is_tied: bool,
}

impl Maker {
    pub(crate) fn new(grid: Grid, chars: CharProps, paras: ParaProps) -> Maker {
        Maker {
            grid,
            chars,
            paras,
            usual: 0,
            main: 0,
            free: Length::ZERO,
            styles: Vec::new(),
            looks: HashMap::new(),
        }
    }

    pub(crate) fn style(&self, look: Look) -> Option<&Known> {
        self.styles.get(usize::from(look.style).checked_sub(1)?)?.as_ref()
    }

    /// What a look comes to beyond its style, or beyond what holds for all.
    fn look(&mut self, look: Look) -> CharProps {
        if let Some(props) = self.looks.get(&look) {
            return props.clone();
        }
        let known = self.style(look);
        let nothing = CharProps::default();
        let props = props(look, known.map(|known| &known.sort))
            .beyond(known.map_or(&nothing, |known| &known.props), &self.chars);
        self.looks.insert(look, props.clone());
        props
    }

    fn columns(&self, count: u32) -> Length {
        self.grid.column.scaled(count.into(), 1)
    }

    /// The paragraph that lines make. One without lines has no text.
    pub(crate) fn paragraph(
        &mut self,
        mut lines: Vec<TextLine>,
        settings: &Settings,
        also: Also,
        budget: &mut Budget,
    ) -> Result<Paragraph, Error> {
        budget.memory(size_of::<Paragraph>())?;
        let ruler = &settings.ruler;
        let edge = ruler.right.unwrap_or(self.usual).max(ruler.left + 1);
        let cells: usize = lines.iter().map(|line| line.cells.len()).sum();
        budget.work((cells + 1) * (ruler.stops.len() / 8 + 1))?;
        let has_text = cells > 0;
        let (start, left) = if also.is_centred { (ruler.left, ruler.left) } else { hang(&mut lines, ruler) };
        // A line that is longer than the settings say is so on paper as well, if there is room.
        let is_even = |cell: &Cell| {
            cell.look.style == 0 && !cell.look.has(PROPORTIONAL_ON) && !matches!(cell.letter, TAB | INDENT)
        };
        let is_long = lines.len() == 1 && lines[0].cells.iter().all(is_even);
        let width = if is_long { start + lines[0].cells.len() as u32 } else { 0 };
        let is_long = width > edge && width <= edge + 40;
        let right = self.columns(self.main) - self.columns(if is_long { width + 1 } else { edge });

        let base = lines.iter().flat_map(|line| &line.cells).map(|cell| self.style(cell.look));
        let height = base
            .map(|known| known.map_or(settings.line, |known| known.sort.height()))
            .max()
            .unwrap_or(settings.line);
        let spacing = LineSpacing::Exactly(height.scaled(settings.spacing, 1000).max(Length::points(1)));
        let is_more = lines.len() > 1;
        let has_tab =
            lines.iter().flat_map(|line| &line.cells).any(|cell| matches!(cell.letter, TAB | INDENT));
        let inlines = self.inlines(lines, budget)?;
        let is_usual = ruler.is_usual && settings.leader == TabLeader::None;
        let tabs = if has_tab && !is_usual {
            budget.memory(size_of::<TabStop>() * (ruler.stops.len() + 2))?;
            Some(self.tabs(settings, left, edge))
        } else {
            None
        };
        let signed = |count: u32| self.columns(count);
        let nothing = |length: &Length| *length != Length::ZERO;
        let props = ParaProps {
            alignment: match (also.is_centred, settings.is_justified && is_more) {
                (true, _) => Some(Alignment::Center),
                (_, true) => Some(Alignment::Justify),
                _ => None,
            },
            left: Some(signed(left)).filter(|length| has_text && nothing(length)),
            right: Some(right.max(-self.free)).filter(|length| has_text && nothing(length)),
            first_line: Some(signed(start) - signed(left)).filter(|length| has_text && nothing(length)),
            line_spacing: Some(spacing),
            keep_with_next: also.is_tied.then_some(true),
            widow_control: Some(settings.has_widows),
            tabs,
            ..ParaProps::default()
        };
        Ok(Paragraph { props: props.without(&self.paras), inlines, ..Paragraph::default() })
    }

    /// The stops of a ruler. The left margin is one, and the right margin is one to which text goes with its end.
    fn tabs(&self, settings: &Settings, left: u32, edge: u32) -> Vec<TabStop> {
        let ruler = &settings.ruler;
        let mut all: Vec<(u32, TabKind)> = ruler.stops.iter().copied().filter(|stop| stop.0 < edge).collect();
        for margin in [left, ruler.left] {
            if margin > 0 && all.iter().all(|stop| stop.0 != margin) {
                all.push((margin, TabKind::Left));
            }
        }
        all.push((edge, TabKind::Right));
        all.sort_by_key(|stop| stop.0);
        let stop = |(column, kind)| TabStop { position: self.columns(column), kind, leader: settings.leader };
        all.into_iter().map(stop).collect()
    }

    fn inlines(&mut self, lines: Vec<TextLine>, budget: &mut Budget) -> Result<Vec<Inline>, Error> {
        let mut inlines: Vec<Inline> = Vec::new();
        let mut now = None;
        let count = lines.len();
        for (at, line) in lines.iter().enumerate() {
            let last = line.cells.last();
            // A line that the program ended has its space at the end, but not in each version.
            let is_open =
                last.is_some_and(|last| !matches!(last.letter, ' ' | '-' | '\u{ad}' | TAB | INDENT));
            let is_open = is_open && !line.is_parted && lines[at + 1..].iter().any(|line| !line.is_blank());
            let joint = last.filter(|_| is_open && at + 1 < count).map(|last| Cell { letter: ' ', ..*last });
            for &Cell { letter, look } in line.cells.iter().chain(&joint) {
                let kind = match letter {
                    TAB | INDENT => InlineKind::Tab,
                    PAGE_END => InlineKind::Break(Break::Page),
                    NUMBER => InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }),
                    _ => {
                        budget.memory(letter.len_utf8())?;
                        if now == Some(look)
                            && let Some(Inline { kind: InlineKind::Text(text), .. }) = inlines.last_mut()
                        {
                            text.push(letter);
                            continue;
                        }
                        InlineKind::Text(letter.into())
                    }
                };
                budget.memory(size_of::<Inline>())?;
                now = Some(look);
                let style = self.style(look).map(|known| known.id);
                inlines.push(Inline { style, props: self.look(look), ..Inline::new(kind) });
            }
        }
        Ok(inlines)
    }
}

/// The column where a line ends that begins in another.
fn walk(cells: &[Cell], start: u32, ruler: &Ruler) -> u32 {
    let mut column = start;
    for cell in cells {
        column = match cell.letter {
            TAB | INDENT => ruler.next(column).unwrap_or(column + 1),
            _ => column.saturating_add(1),
        };
    }
    column
}

/// Where the first line of a paragraph begins, and where the others do. The tabs that only brought the lines there go.
fn hang(lines: &mut [TextLine], ruler: &Ruler) -> (u32, u32) {
    let Some((first, others)) = lines.split_first_mut() else { return (0, 0) };
    // What is left of the left margin on the first line stands beside the paragraph.
    let mut start = 0;
    let is_tab = |cell: Option<&Cell>| cell.is_some_and(|cell| matches!(cell.letter, TAB | INDENT));
    if ruler.left > 0 && is_tab(first.cells.first()) && ruler.next(0) == Some(ruler.left) {
        first.cells.remove(0);
        start = ruler.left;
    }
    let mut left = ruler.left;
    if let Some(at) = first.cells.iter().rposition(|cell| cell.letter == INDENT) {
        let before = &first.cells[..=at];
        left = walk(before, start, ruler);
        if before.iter().all(|cell| matches!(cell.letter, TAB | INDENT | ' ')) {
            first.cells.drain(..=at);
            start = left;
        }
    }
    if left > 0 {
        for line in others {
            let mut column = 0;
            let tabs = line.cells.iter().take_while(|cell| {
                let is_one = matches!(cell.letter, TAB | INDENT) && column < left;
                column = ruler.next(column).unwrap_or(column + 1);
                is_one
            });
            let count = tabs.count();
            line.cells.drain(..count);
        }
    }
    (start, left)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> TextLine {
        let cell = |letter| Cell { letter, look: Look::default() };
        TextLine { cells: text.chars().map(cell).collect(), is_soft: true, is_parted: false }
    }

    fn hung(texts: &[&str], ruler: &[u8]) -> (u32, u32, Vec<String>) {
        let mut lines: Vec<TextLine> = texts.iter().map(|text| line(text)).collect();
        let (start, left) = hang(&mut lines, &Ruler::of(ruler));
        (start, left, lines.iter().map(|line| line.cells.iter().map(|cell| cell.letter).collect()).collect())
    }

    #[test]
    fn where_lines_begin() {
        let is = |texts: &[&str], ruler: &[u8], start, left, expected: &[&str]| {
            assert_eq!(hung(texts, ruler), (start, left, expected.iter().map(|&text| text.into()).collect()));
        };
        is(&["\tfirst", "second"], b"--!---R", 0, 0, &["\tfirst", "second"]);
        is(&["A :\tfirst", "\tsecond"], b"-----L-!--R", 0, 6, &["A :\tfirst", "second"]);
        is(&["\tfirst", "\tsecond"], b"-----L-!--R", 6, 6, &["first", "second"]);
        is(&["\t*\tfirst", "\t\tsecond"], b"--!--L----R", 0, 6, &["\t*\tfirst", "second"]);
        is(&["\t*\u{b}first", "\t\u{b}second"], b"--!--!----R", 0, 6, &["\t*\u{b}first", "second"]);
        is(&["\t\u{b}first", "\t\u{b}\tsecond"], b"--!--!--!--R", 6, 6, &["first", "\tsecond"]);
    }
}
