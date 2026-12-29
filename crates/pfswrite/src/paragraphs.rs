//! From lines to paragraphs.

use docmeleon_core::{Budget, Error, How, Length, Losses, Place, What};
use docmeleon_text::{
    Alignment, CharProps, Field, FieldKind, Inline, InlineKind, LineSpacing, ParaProps, Paragraph, Position,
    Underline,
};

use crate::letters::{BOLD, Cell, ITALIC, OTHER, SUB, SUPER, Set, UNDERLINE};
use crate::lines::{Ruler, TextLine};
use crate::pages::{LINE, columns};

/// All letters of the programs are as wide.
const FONT: &str = "Courier New";

/// What holds for a whole document, and how its paragraphs come from their lines.
pub(crate) struct Maker {
    pub(crate) chars: CharProps,
    pub(crate) paras: ParaProps,
    pub(crate) set: Set,
    /// Between which columns the text of the pages is.
    pub(crate) main: Ruler,
    /// How far a line may go on to the right of that.
    pub(crate) free: Length,
}

/// Where the number of the page is in a line, from one letter up to another.
pub(crate) type Number = std::ops::Range<usize>;

fn props(look: u8) -> CharProps {
    let on = |bit: u8| (look & bit != 0).then_some(true);
    CharProps {
        bold: on(BOLD),
        italic: on(ITALIC),
        underline: on(UNDERLINE).map(|_| Underline::Single),
        position: match (on(SUPER), on(SUB)) {
            (Some(_), _) => Some(Position::Super),
            (_, Some(_)) => Some(Position::Sub),
            _ => None,
        },
        ..CharProps::default()
    }
}

impl Maker {
    pub(crate) fn new(set: Set, main: Ruler, free: Length) -> Maker {
        Maker {
            chars: CharProps {
                font: Some(FONT.into()),
                size: Some(Length::points(12)),
                ..CharProps::default()
            },
            paras: ParaProps {
                line_spacing: Some(LineSpacing::Exactly(Length::points(LINE))),
                ..ParaProps::default()
            },
            set,
            main,
            free,
        }
    }

    /// Letters with their looks.
    fn letters(
        &self,
        cells: impl IntoIterator<Item = Cell>,
        inlines: &mut Vec<Inline>,
        now: &mut Option<u8>,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        for Cell { byte, look } in cells {
            let letter = self.set.character(byte);
            budget.memory(letter.len_utf8())?;
            if *now == Some(look)
                && let Some(Inline { kind: InlineKind::Text(text), .. }) = inlines.last_mut()
            {
                text.push(letter);
                continue;
            }
            *now = Some(look);
            budget.memory(size_of::<Inline>())?;
            inlines.push(Inline { props: props(look), ..Inline::new(InlineKind::Text(letter.into())) });
        }
        Ok(())
    }

    /// The paragraph that lines make. One with a blank line has no text.
    pub(crate) fn paragraph(
        &self,
        lines: &[TextLine],
        budget: &mut Budget,
        losses: &mut Losses,
    ) -> Result<Paragraph, Error> {
        budget.memory(size_of::<Paragraph>())?;
        let Some(head) = lines.first() else { return Ok(Paragraph::default()) };
        let (mut inlines, mut now) = (Vec::new(), None);
        for (at, line) in lines.iter().enumerate() {
            if line.cells.iter().any(|cell| cell.look & OTHER != 0) {
                losses.add(What::CharacterFormat, How::Dropped, Place::Byte(line.place as u64));
            }
            self.letters(line.cells.iter().copied(), &mut inlines, &mut now, budget)?;
            let next = lines.get(at + 1).and_then(|line| line.cells.first());
            // A word with a hyphen of its own can be on two lines, and so can a dash of two hyphens.
            let is_joined = match line.cells.as_slice() {
                [.., a, b] if b.byte == b'-' => {
                    self.set.character(a.byte).is_alphanumeric()
                        || a.byte != b'-' && next.is_some_and(|next| next.byte == b'-')
                }
                _ => false,
            };
            if let (Some(last), Some(_), false) = (line.cells.last(), next, is_joined) {
                self.letters([Cell { byte: b' ', ..*last }], &mut inlines, &mut now, budget)?;
            }
        }
        let signed = |count: u32| columns(count.into());
        let nothing = |length: &Length| *length != Length::ZERO;
        let has_text = !head.is_blank();
        let left = lines.get(1).map_or(head.start, |line| line.start);
        // A line that is longer than the ruler says is so on paper as well.
        let width = lines.iter().map(TextLine::width).max().unwrap_or(0) + head.ruler.left;
        let edge = if lines.len() == 1 { head.ruler.right.max(width) } else { head.ruler.right };
        let base = signed(head.ruler.left) - signed(self.main.left);
        let right = (signed(self.main.right) - signed(edge)).max(-self.free);
        let mut props = ParaProps {
            left: Some(base + signed(left)).filter(|length| has_text && nothing(length)),
            right: Some(right).filter(|length| has_text && nothing(length)),
            first_line: Some(signed(head.start) - signed(left)).filter(nothing),
            line_spacing: head.is_double.then(|| LineSpacing::Exactly(Length::points(2 * LINE))),
            ..ParaProps::default()
        };
        if head.is_centred && has_text {
            props.alignment = Some(Alignment::Center);
            props.left = Some(base).filter(nothing);
            props.first_line = None;
        }
        Ok(Paragraph { props, inlines, ..Paragraph::default() })
    }

    /// A line of a header or a footer, with the number of the page if it has one.
    pub(crate) fn band(
        &self,
        cells: &[Cell],
        number: Option<Number>,
        alignment: Alignment,
        budget: &mut Budget,
    ) -> Result<Paragraph, Error> {
        budget.memory(size_of::<Paragraph>())?;
        let (mut inlines, mut now) = (Vec::new(), None);
        let number = number.unwrap_or(cells.len()..cells.len());
        let look = cells.get(number.start).map(|cell| cell.look);
        self.letters(cells[..number.start].iter().copied(), &mut inlines, &mut now, budget)?;
        if let Some(look) = look {
            budget.memory(size_of::<Inline>())?;
            let field = Field { kind: FieldKind::PageNumber, result: Vec::new() };
            inlines.push(Inline { props: props(look), ..Inline::new(InlineKind::Field(field)) });
        }
        self.letters(cells[number.end..].iter().copied(), &mut inlines, &mut now, budget)?;
        let props = ParaProps {
            alignment: Some(alignment).filter(|alignment| *alignment != Alignment::Left),
            ..ParaProps::default()
        };
        Ok(Paragraph { props, inlines, ..Paragraph::default() })
    }
}
