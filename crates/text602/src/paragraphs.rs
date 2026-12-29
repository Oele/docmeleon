//! From lines to paragraphs.

use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Losses, Place, What};
use docmeleon_text::{
    Alignment, CharProps, Field, FieldKind, Inline, InlineKind, LineSpacing, ParaProps, Paragraph, Position,
    TabStop, Underline,
};

use crate::lines::{BIG, BOLD, CONDENSED, ELITE, ITALIC, OWN, SUB, SUPER, TALL, TextLine, UNDERLINE, WIDE};
use crate::pages::{LINE, columns};

/// All letters of the program are as wide. This font has those of Czech and Slovak, and the lines of tables.
const FONT: &str = "Courier New";
/// How many lines go to an inch if a file says nothing.
pub(crate) const USUAL_HEIGHT: u32 = 6;

/// What holds for lines from a place on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    /// The first column, counted from 0, and the last one, counted from 1.
    pub(crate) left: u32,
    pub(crate) right: u32,
    /// How many lines go to an inch: 6, or 4 and 3 for lines further apart.
    pub(crate) height: u32,
    /// The columns to which tabs go.
    pub(crate) tabs: Arc<[u32]>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { left: 0, right: 65, height: USUAL_HEIGHT, tabs: Arc::new([]) }
    }
}

impl Settings {
    /// From line to line.
    fn line_height(&self) -> Length {
        Length::points(72).scaled(1, self.height.clamp(1, 24).into())
    }
}

/// What holds for a whole document, and how its paragraphs come from their lines.
pub(crate) struct Maker {
    pub(crate) chars: CharProps,
    pub(crate) paras: ParaProps,
    /// Between which columns the text of the pages is.
    left: u32,
    right: u32,
    pub(crate) is_justified: bool,
    /// How far a line may go on to the right of that.
    pub(crate) free: Length,
    /// The look of the last letters, and what it comes to.
    last: (u32, CharProps),
}

/// What a paragraph is beside its lines.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Also {
    /// It is the name of a chapter.
    pub(crate) is_chapter: bool,
    /// It is on one page with the next.
    pub(crate) is_tied: bool,
    /// It is in a header or a footer, where a sign stands for the number of the page.
    pub(crate) is_band: bool,
}

/// The sign for the number of the page in a header or a footer.
const NUMBER: char = '#';

impl Maker {
    pub(crate) fn new(main: &Settings, is_justified: bool, free: Length) -> Maker {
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
            left: main.left,
            right: main.right,
            is_justified,
            free,
            last: (0, CharProps::default()),
        }
    }

    /// What a look comes to beyond what holds for all.
    fn look(&mut self, look: u32) -> &CharProps {
        if self.last.0 != look {
            let has = |bits: u32| look & bits != 0;
            let on = |bits: u32| has(bits).then_some(true);
            // In points; a letter of Courier is six tenths of that wide.
            let size = match (has(CONDENSED), has(ELITE)) {
                (true, _) => 7,
                (_, true) => 10,
                _ => 12,
            };
            let width = |of: Length| of.scaled(6, 10);
            let own = Length::points(size);
            let (is_wide, is_tall) = (has(WIDE | BIG), has(TALL | BIG));
            // Letters that are higher and not wider come closest if they are a sixth larger and closer together.
            let (size, wanted) = match (is_wide, is_tall) {
                (true, true) => (own.scaled(2, 1), width(own).scaled(2, 1)),
                (true, false) => (own, width(own).scaled(2, 1)),
                (false, true) => (own.scaled(7, 6), width(own)),
                (false, false) => (own, width(own)),
            };
            let spacing = wanted - width(size);
            let props = CharProps {
                size: (size != Length::points(12)).then_some(size),
                bold: on(BOLD),
                italic: on(ITALIC),
                underline: has(UNDERLINE).then_some(Underline::Single),
                position: match (has(SUPER), has(SUB)) {
                    (true, _) => Some(Position::Super),
                    (_, true) => Some(Position::Sub),
                    _ => None,
                },
                spacing: (spacing != Length::ZERO).then_some(spacing),
                ..CharProps::default()
            };
            self.last = (look, props);
        }
        &self.last.1
    }

    /// The paragraph that lines make. One without lines, or with a blank one, has no text.
    pub(crate) fn paragraph(
        &mut self,
        lines: &[TextLine],
        settings: &Settings,
        also: Also,
        (budget, losses, place): (&mut Budget, &mut Losses, usize),
    ) -> Result<Paragraph, Error> {
        budget.memory(size_of::<Paragraph>())?;
        let mut inlines: Vec<Inline> = Vec::new();
        let mut now = None;
        let ends = lines.iter().take(lines.len().saturating_sub(1)).map(TextLine::end);
        let longest = ends.clone().max().unwrap_or(0);
        // The program filled lines that end below each other.
        let is_justified =
            self.is_justified && 2 * ends.filter(|&end| end == longest).count() >= lines.len() - 1;
        let is_justified = is_justified && lines.len() > 1;
        let mut has_tab = false;
        for (at, line) in lines.iter().enumerate() {
            let is_last = at + 1 == lines.len();
            let mut add = |letter: char, look: u32, budget: &mut Budget| -> Result<(), Error> {
                let kind = match letter {
                    '\t' => InlineKind::Tab,
                    NUMBER if also.is_band => {
                        InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() })
                    }
                    _ => {
                        budget.memory(letter.len_utf8())?;
                        if now == Some(look)
                            && let Some(Inline { kind: InlineKind::Text(text), .. }) = inlines.last_mut()
                        {
                            text.push(letter);
                            return Ok(());
                        }
                        InlineKind::Text(letter.into())
                    }
                };
                budget.memory(size_of::<Inline>())?;
                if now != Some(look) && look & (WIDE | TALL) != 0 {
                    losses.add(What::CharacterFormat, How::Approximated, Place::Byte(place as u64));
                }
                if now != Some(look) && look & OWN != 0 {
                    losses.add(What::CharacterFormat, How::Dropped, Place::Byte(place as u64));
                }
                now = Some(look);
                inlines.push(Inline { props: self.look(look).clone(), ..Inline::new(kind) });
                Ok(())
            };
            let mut before = '\0';
            for cell in &line.cells {
                // The program put more than one space between words to fill the line.
                if is_justified && !is_last && (cell.letter, before) == (' ', ' ') {
                    continue;
                }
                has_tab |= cell.letter == '\t';
                before = cell.letter;
                add(cell.letter, cell.look, budget)?;
            }
            if let (Some(last), false) = (line.cells.last(), is_last) {
                let is_joined = matches!(line.cells.as_slice(), [.., a, b] if a.letter.is_alphanumeric() && b.letter == '-');
                if line.is_parted {
                    add('\u{ad}', last.look, budget)?;
                } else if !is_joined {
                    add(' ', last.look, budget)?;
                }
            }
        }

        let first = lines.first().map_or(0, |line| line.start);
        let left = lines.get(1).map_or(first, |line| line.start);
        let has_text = lines.first().is_some_and(|line| !line.is_blank());
        let signed = |count: u32| columns(count.into());
        let nothing = |length: &Length| *length != Length::ZERO;
        // A line that is longer than the settings say is so on paper as well.
        let width = lines.iter().map(TextLine::width).max().unwrap_or(0);
        let edge = if width >= settings.right && lines.len() == 1 { width + 1 } else { settings.right };
        let right = (signed(self.right) - signed(edge)).max(-self.free);
        let is_high = lines.iter().flat_map(|line| &line.cells).any(|cell| cell.look & (TALL | BIG) != 0);
        let height = settings.line_height();
        let spacing = if is_high { LineSpacing::AtLeast(height) } else { LineSpacing::Exactly(height) };
        let tabs = has_tab.then(|| {
            let stop = |&column: &u32| TabStop {
                position: signed(column) - signed(self.left),
                ..TabStop::default()
            };
            settings.tabs.iter().filter(|&&column| column > self.left).map(stop).collect::<Vec<_>>()
        });
        budget.memory(size_of::<TabStop>() * tabs.as_ref().map_or(0, Vec::len))?;
        let props = ParaProps {
            alignment: is_justified.then_some(Alignment::Justify),
            left: Some(signed(left) - signed(self.left)).filter(|length| has_text && nothing(length)),
            right: Some(right).filter(|length| has_text && nothing(length)),
            first_line: Some(signed(first) - signed(left)).filter(nothing),
            line_spacing: Some(spacing).filter(|spacing| Some(spacing) != self.paras.line_spacing.as_ref()),
            keep_with_next: also.is_tied.then_some(true),
            outline_level: also.is_chapter.then(|| level(lines)),
            tabs,
            ..ParaProps::default()
        };
        Ok(Paragraph { props, inlines, ..Paragraph::default() })
    }
}

/// The level of a chapter, by the numbers before its name.
fn level(lines: &[TextLine]) -> u8 {
    let letters = lines.iter().take(1).flat_map(|line| &line.cells).map(|cell| cell.letter);
    let number: String = letters.take_while(|&letter| letter.is_ascii_digit() || letter == '.').collect();
    let parts = number.split('.').filter(|part| !part.is_empty()).count();
    u8::try_from(parts.clamp(1, 9)).unwrap_or(1)
}
