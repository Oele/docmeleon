//! The styles of a file.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{Alignment, CharProps, LineSpacing, Lines, ParaProps, Style, StyleId, StyleKind};

use crate::file::{self, CENTERED, JUSTIFIED, Look, RIGHT, Rule, USUAL_LINES, byte, name, tenths, word};
use crate::looks::{Face, Looks};

/// Where in a chunk `PASD` things are.
const SIZE: usize = 144;
const PLACES: usize = 166;
const NAME: usize = 246;
const NUMBER: usize = 266;

/// The styles by their numbers, and what each says.
#[derive(Default)]
pub(crate) struct Styles {
    styles: Vec<Style>,
    numbers: HashMap<u8, StyleId>,
}

impl Styles {
    /// Takes a chunk `PASD`.
    pub(crate) fn add(&mut self, data: &[u8], looks: &Looks, budget: &mut Budget) -> Result<(), Error> {
        let number = byte(data, NUMBER);
        if data.len() <= NUMBER || number == 0 || self.numbers.contains_key(&number) {
            return Ok(());
        }
        budget.memory(size_of::<Style>() + 2 * data.len())?;
        let own = name(&data[..NUMBER], NAME);
        let font = name(&data[..SIZE], 0);
        let mut chars = looks.of(&Face::of(&font), word(data, SIZE), Look::default());
        if font.is_empty() {
            chars = CharProps { font: None, size: None, ..chars };
        }
        let [left, right, first] = [0, 2, 4].map(|at| word(data, PLACES + at));
        let style = Style {
            name: if own.is_empty() { format!("Style {number}") } else { own },
            kind: StyleKind::Paragraph,
            chars,
            paras: paras(&Rule { left, right, first, ..Rule::default() }),
            ..Style::default()
        };
        self.numbers.insert(number, StyleId(self.styles.len() as u32));
        self.styles.push(style);
        Ok(())
    }

    pub(crate) fn id(&self, number: u8) -> Option<StyleId> {
        self.numbers.get(&number).copied()
    }

    /// What a style says.
    pub(crate) fn get(&self, id: Option<StyleId>) -> Option<&Style> {
        self.styles.get(id?.0 as usize)
    }

    /// The styles of the document.
    pub(crate) fn finish(self) -> Vec<Style> {
        self.styles
    }
}

/// What a rule comes to.
pub(crate) fn paras(rule: &Rule) -> ParaProps {
    let some = |length: Length| Some(length).filter(|length| *length != Length::ZERO);
    ParaProps {
        alignment: match rule.alignment {
            RIGHT => Some(Alignment::Right),
            CENTERED => Some(Alignment::Center),
            JUSTIFIED => Some(Alignment::Justify),
            _ => None,
        },
        left: some(tenths(rule.left)),
        right: some(tenths(rule.right)),
        first_line: some(tenths(rule.first) - tenths(rule.left)),
        line_spacing: match rule.lines {
            file::Lines::Of(lines) if lines != USUAL_LINES => {
                Some(LineSpacing::Multiple(Lines::new(lines.into(), USUAL_LINES.into())))
            }
            _ => None,
        },
        page_break_before: rule.is_new_page.then_some(true),
        keep_with_next: rule.is_with_next.then_some(true),
        ..ParaProps::default()
    }
}
