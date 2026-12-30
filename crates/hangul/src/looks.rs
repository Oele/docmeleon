//! How letters and paragraphs look, as both versions have it.

use std::collections::HashMap;

use docmeleon_core::{Budget, Color, Error, Length, Rgb};
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, CharProps, ParaProps, Position, Sides, Strike, Underline,
};

/// How many kinds of letters there are, each with a font of its own.
pub(crate) const CLASSES: usize = 7;
/// Those that a paragraph starts with.
pub(crate) const KOREAN: usize = 0;
const LATIN: usize = 1;
const CHINESE: usize = 2;
const JAPANESE: usize = 3;
const OTHER: usize = 4;
const SIGNS: usize = 5;
const OWN: usize = 6;

/// Which kind of letters a letter is of; none if it goes with those before it.
pub(crate) fn class(letter: char) -> Option<usize> {
    Some(match u32::from(letter) {
        ..=0x20 | 0xa0 | 0x3000 => return None,
        ..=0x24f => LATIN,
        0x1100..=0x11ff | 0x3130..=0x318f | 0xa960..=0xa97f | 0xac00..=0xd7ff => KOREAN,
        0x2e80..=0x2fdf | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x3ffff => CHINESE,
        0x3040..=0x30ff | 0x31f0..=0x31ff => JAPANESE,
        0xe000..=0xf8ff | 0xf0000.. => OWN,
        0x2000..=0x33ff | 0xfe00..=0xffff => SIGNS,
        _ => OTHER,
    })
}

/// The number of a look in [`Looks`].
pub(crate) type LookId = u32;

/// All looks of letters that a document has, each once.
#[derive(Default)]
pub(crate) struct Looks {
    all: Vec<CharProps>,
    ids: HashMap<CharProps, LookId>,
}

impl Looks {
    /// The number of a look.
    pub(crate) fn id(&mut self, look: CharProps, budget: &mut Budget) -> Result<LookId, Error> {
        if let Some(&id) = self.ids.get(&look) {
            return Ok(id);
        }
        budget.memory(4 * size_of::<CharProps>())?;
        let id = self.all.len() as LookId;
        self.all.push(look.clone());
        self.ids.insert(look, id);
        Ok(id)
    }

    pub(crate) fn get(&self, id: LookId) -> CharProps {
        self.all.get(id as usize).cloned().unwrap_or_default()
    }
}

/// What letters are of which nothing is said. The font and the size are always said.
pub(crate) fn usual_chars() -> CharProps {
    CharProps {
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        outline: Some(false),
        shadow: Some(false),
        color: Some(Color::Auto),
        background: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: Some(Length::ZERO),
        kerning: Some(Length::ZERO),
        ..CharProps::default()
    }
}

/// How paragraphs are of which nothing is said.
pub(crate) fn usual_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        above: Some(Length::ZERO),
        below: Some(Length::ZERO),
        tabs: Some(Vec::new()),
        keep_together: Some(false),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        widow_control: Some(false),
        outline_level: Some(0),
        borders: Some(Borders::default()),
        background: Some(Color::Auto),
        ..ParaProps::default()
    }
}

/// The edges of a paragraph. The first line of one that hangs out starts at its left margin, and the others further on.
pub(crate) fn indents(left: Length, first: Length) -> [Length; 2] {
    if first < Length::ZERO { [left - first, first] } else { [left, first] }
}

/// So many percents of a colour on white.
pub(crate) fn shade(percents: u8, color: Rgb) -> Rgb {
    let mix = |part: u16| {
        let missing = u32::from(u16::MAX - part) * u32::from(percents.min(100)) / 100;
        u16::MAX - missing as u16
    };
    Rgb { red: mix(color.red), green: mix(color.green), blue: mix(color.blue) }
}

/// The same line on all sides.
pub(crate) fn around(kind: BorderKind, width: Length) -> Sides<Option<Border>> {
    let line = Some(Border { kind, width, color: Color::Auto });
    Sides { top: line, right: line, bottom: line, left: line }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_have_a_class() {
        let of = |text: &str| text.chars().map(class).collect::<Vec<_>>();
        assert_eq!(
            of("가a 漢あ※\u{e001}д"),
            [
                Some(KOREAN),
                Some(LATIN),
                None,
                Some(CHINESE),
                Some(JAPANESE),
                Some(SIGNS),
                Some(OWN),
                Some(OTHER)
            ]
        );
    }

    #[test]
    fn shades() {
        assert_eq!(shade(0, Rgb::BLACK), Rgb::WHITE);
        assert_eq!(shade(100, Rgb::from_bytes([1, 2, 3])), Rgb::from_bytes([1, 2, 3]));
        assert_eq!(shade(50, Rgb::BLACK).to_bytes(), [128; 3]);
    }

    #[test]
    fn a_paragraph_that_hangs_out() {
        let points = Length::points;
        assert_eq!(indents(points(10), points(5)), [points(10), points(5)]);
        assert_eq!(indents(points(10), points(-5)), [points(15), points(-5)]);
    }
}
