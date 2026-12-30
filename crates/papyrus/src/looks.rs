//! How letters and paragraphs look.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, Rgb};
use docmeleon_text::{
    Alignment, Capitals, CharProps, Font, FontFamily, LineSpacing, Lines, ParaProps, Position, Strike,
    TabKind, TabLeader, TabStop, Underline,
};

use crate::file::{Blocks, UNICODE, length, number};
use crate::tokens::{Token, code, set, short_name};

/// The bits of letters. That for 2 makes them lighter, which no document can say.
const BOLD: u32 = 1;
const ITALIC: u32 = 4;
const UNDERLINED: u32 = 8;
const OUTLINE: u32 = 0x10;
const SHADOW: u32 = 0x20;
const SUPER: u32 = 0x40;
const SUB: u32 = 0x80;
const STRUCK: u32 = 0x200;
const SMALL_CAPITALS: u32 = 0x400;
const KNOWN: u32 = BOLD | ITALIC | UNDERLINED | OUTLINE | SHADOW | SUPER | SUB | STRUCK | SMALL_CAPITALS;
/// Letters are 10 points high if nothing else is said, and lines 1.4 times as high.
const USUAL_SIZE: u32 = 3200;
const USUAL_LINES: u32 = 448;
/// Lines are in 320 parts of the size of their letters.
const LINE: u32 = 320;
/// How high a single line of today is: 1.15 of its letters, as for Arial and Times New Roman.
const SINGLE: u32 = 368;
/// Letters that are so little higher or lower are not.
const LITTLE: i32 = 64;
/// Colours have a number, or say themselves what they are, with this bit before them.
const HAS_COLOR: u32 = 0x0100_0000;

/// The colours whose numbers a manual of the program shows. It has sixteen, and may show any of them in others.
pub(crate) fn color(number: u32) -> Option<Color> {
    let rgb = |bytes: [u8; 3]| Some(Color::Rgb(Rgb::from_bytes(bytes)));
    match number {
        0 | 1 => Some(Color::Auto),
        4 => rgb([0, 0, 255]),
        6 => rgb([255, 0, 0]),
        15 => rgb([0, 128, 0]),
        _ if number >> 24 == HAS_COLOR >> 24 => {
            let [_, red, green, blue] = number.to_be_bytes();
            rgb([red, green, blue])
        }
        _ => None,
    }
}

/// How letters look, as the codes before them say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Letters {
    size: u32,
    bits: u32,
    font: u32,
    color: u32,
    raised: u32,
    language: u32,
    highlight: u32,
    /// The number of their style.
    pub(crate) style: u32,
    /// Their width and the room between them, of which we know no more.
    has_width: bool,
}

impl Default for Letters {
    fn default() -> Letters {
        Letters {
            size: USUAL_SIZE,
            bits: 0,
            font: 0,
            color: 0,
            raised: 0,
            language: 0,
            highlight: 0,
            style: 0,
            has_width: false,
        }
    }
}

impl Letters {
    /// Without all that only some letters have: what is left is what most letters of a text have.
    pub(crate) fn plain(&self) -> Letters {
        Letters { size: self.size, font: self.font, language: self.language, ..Letters::default() }
    }

    /// Any order, but always the same one.
    pub(crate) fn order(&self) -> [u32; 3] {
        [self.size, self.font, self.language]
    }
}

/// How a paragraph looks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shape<'a> {
    pub(crate) style: u32,
    alignment: u32,
    lines: u32,
    is_fixed: bool,
    first: u32,
    left: u32,
    right: u32,
    above: u32,
    below: u32,
    tabs: &'a [u8],
}

impl Default for Shape<'_> {
    fn default() -> Self {
        Shape {
            style: 0,
            alignment: 0,
            lines: USUAL_LINES,
            is_fixed: false,
            first: 0,
            left: 0,
            right: 0,
            above: 0,
            below: 0,
            tabs: &[],
        }
    }
}

/// Both, from where a text begins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct State<'a> {
    pub(crate) letters: Letters,
    pub(crate) shape: Shape<'a>,
}

impl<'a> State<'a> {
    /// Takes a code. Returns whether it is one that says how something looks.
    pub(crate) fn take(&mut self, token: Token<'a>) -> bool {
        let (letters, shape) = (&mut self.letters, &mut self.shape);
        match token {
            Token::Set(set::SIZE, size) => letters.size = size,
            Token::Set(set::ON, bits) => letters.bits |= bits,
            Token::Set(set::OFF, bits) => letters.bits &= !bits,
            Token::Set(set::RAISED, by) => letters.raised = by,
            Token::Set(set::COLOR, color) => letters.color = color,
            Token::Set(set::WIDTH | set::SPACING | set::MOVED, by) => letters.has_width = by != 0,
            Token::Set(set::FONT, font) => letters.font = font,
            Token::Set(set::STYLE, style) => letters.style = style,
            Token::Set(set::LANGUAGE, language) => letters.language = language,
            Token::Number(code::HIGHLIGHT, color) => letters.highlight = color,
            Token::Number(code::STYLE, style) => shape.style = style,
            Token::Number(code::ALIGNMENT, alignment) => shape.alignment = alignment,
            Token::Number(code::IS_FIXED, is) => shape.is_fixed = is != 0,
            Token::Number(code::LINES, lines) => shape.lines = lines,
            Token::Number(code::FIRST, first) => shape.first = first,
            Token::Number(code::LEFT, left) => shape.left = left,
            Token::Number(code::RIGHT, right) => shape.right = right,
            Token::Number(code::ABOVE, above) => shape.above = above,
            Token::Number(code::BELOW, below) => shape.below = below,
            Token::Bytes(code::TABS, tabs) => shape.tabs = tabs,
            _ => return false,
        }
        true
    }
}

/// Numbers with a sign have fourteen bits.
fn signed(number: u32) -> i32 {
    let number = (number & 0x3fff) as i32;
    if number >= 0x2000 { number - 0x4000 } else { number }
}

/// The fonts of a file by their numbers, and what each look comes to.
#[derive(Default)]
pub(crate) struct Looks {
    fonts: HashMap<u32, Arc<str>>,
    known: HashMap<Letters, Arc<CharProps>>,
}

impl Looks {
    pub(crate) fn of(blocks: &Blocks<'_>, budget: &mut Budget) -> Result<Looks, Error> {
        let mut looks = Looks::default();
        let mut add = |number: u32, name: String| -> Result<(), Error> {
            // A font has a sign before its name if the computer did not have it, or if it is of a kind of its own.
            let name = name.trim_start_matches(|letter: char| !letter.is_alphanumeric());
            // `SWISS_*` is the name of a file for any size, and `ArialRegular` has the face in it.
            let name = name.trim_end_matches('*').trim_end_matches('_');
            let name = name.strip_suffix("Regular").filter(|name| !name.ends_with(' ')).unwrap_or(name);
            if !name.is_empty() {
                budget.memory(2 * name.len() + 64)?;
                looks.fonts.entry(number).or_insert_with(|| name.into());
            }
            Ok(())
        };
        if blocks.version >= UNICODE {
            let Some(block) = blocks.get(b"FONT") else { return Ok(looks) };
            let mut at = 2;
            for _ in 0..blocks.order.word(block.data, 0) {
                let Some(number) = number(block.data, &mut at) else { break };
                let Some(name) = short_name(block.data, &mut at, false) else { break };
                add(number, name)?;
            }
        } else if let Some(block) = blocks.get(b"EFNT") {
            // A bit for each number that a font has here, and the names in that order.
            let has = |number: &u32| {
                let byte = block.data.get(*number as usize / 8).copied().unwrap_or(0);
                byte >> (number % 8) & 1 != 0
            };
            let mut at = 32;
            for number in (0..256).filter(has) {
                let Some(name) = short_name(block.data, &mut at, true) else { break };
                add(number, name)?;
            }
        }
        Ok(looks)
    }

    /// What letters look like, all of it.
    pub(crate) fn letters(&mut self, look: &Letters, budget: &mut Budget) -> Result<Arc<CharProps>, Error> {
        if let Some(props) = self.known.get(look) {
            return Ok(props.clone());
        }
        budget.memory(size_of::<Letters>() + size_of::<CharProps>())?;
        let has = |bit: u32| look.bits & bit != 0;
        let raised = signed(look.raised);
        let props = CharProps {
            font: self.fonts.get(&look.font).cloned(),
            size: Some(length(look.size.clamp(LINE, 1000 * LINE))),
            bold: Some(has(BOLD)),
            italic: Some(has(ITALIC)),
            underline: Some(if has(UNDERLINED) { Underline::Single } else { Underline::None }),
            strike: Some(if has(STRUCK) { Strike::Single } else { Strike::None }),
            outline: Some(has(OUTLINE)),
            shadow: Some(has(SHADOW)),
            capitals: Some(if has(SMALL_CAPITALS) { Capitals::Small } else { Capitals::None }),
            color: Some(color(look.color).unwrap_or(Color::Auto)),
            background: Some(color(look.highlight).unwrap_or(Color::Auto)),
            position: Some(if has(SUPER) {
                Position::Super
            } else if has(SUB) {
                Position::Sub
            } else if raised.abs() < LITTLE {
                Position::Normal
            } else {
                Position::Raised(length(raised))
            }),
            language: match look.language {
                1 => Some("de-DE".into()),
                4 => Some("en-US".into()),
                _ => None,
            },
            ..CharProps::default()
        };
        let props = Arc::new(props);
        self.known.insert(*look, props.clone());
        Ok(props)
    }

    /// Whether letters have something that a document cannot say, or that we do not know.
    pub(crate) fn has_more(look: &Letters) -> bool {
        look.bits & !KNOWN != 0
            || look.has_width
            || color(look.color).is_none()
            || color(look.highlight).is_none()
    }

    /// What is known of the fonts, for a computer that does not have them.
    pub(crate) fn known_fonts(&self) -> Vec<Font> {
        let mut names: Vec<&Arc<str>> = self.fonts.values().collect();
        names.sort();
        names.dedup();
        let known = names.into_iter().filter_map(|name| {
            // The program came with fonts of its own, which are like those that everybody has.
            let like = match name.split([' ', '_']).next()? {
                "Dutch" | "TIMES" => (FontFamily::Roman, "Times New Roman"),
                "Swiss" | "SWISS" => (FontFamily::Swiss, "Arial"),
                _ => return None,
            };
            let (family, other) = like;
            Some(Font { name: name.clone(), family, is_fixed: Some(false), other: Some(other.into()) })
        });
        known.collect()
    }
}

/// What a paragraph looks like, all of it. Its places are measured from the edges of the text.
pub(crate) fn paras(shape: &Shape<'_>, is_old: bool, budget: &mut Budget) -> Result<ParaProps, Error> {
    let (tabs, _) = stops(shape.tabs, is_old);
    budget.memory(tabs.len() * size_of::<TabStop>())?;
    let most = |number: u32| number.min(LINE * 10_000);
    Ok(ParaProps {
        alignment: Some(match shape.alignment {
            1 => Alignment::Justify,
            2 => Alignment::Center,
            3 => Alignment::Right,
            _ => Alignment::Left,
        }),
        left: Some(length(most(shape.left))),
        right: Some(length(most(shape.right))),
        first_line: Some(length(most(shape.first)) - length(most(shape.left))),
        above: Some(length(most(shape.above))),
        below: Some(length(most(shape.below))),
        line_spacing: Some(if shape.is_fixed {
            LineSpacing::Exactly(length(most(shape.lines)))
        } else {
            LineSpacing::Multiple(Lines::new(shape.lines.clamp(LINE / 10, LINE * 100), SINGLE))
        }),
        tabs: Some(tabs),
        ..ParaProps::default()
    })
}

/// The tab stops in a code, and whether something is wrong with it.
pub(crate) fn stops(data: &[u8], is_old: bool) -> (Vec<TabStop>, bool) {
    const CENTER: u32 = 8;
    const RIGHT: u32 = 0x10;
    const DECIMAL: u32 = 0x40;
    const FILLED: u32 = 0x100;
    let mut stops = Vec::new();
    let mut at = 1;
    for _ in 0..data.first().copied().unwrap_or(0) {
        let Some(stop) = number(data, &mut at) else { return (stops, true) };
        // The bits stand above the place.
        let bits = stop >> 21;
        let has = |bit: u32| bits & bit != 0;
        // Old files say no more than that.
        let is_filled = has(FILLED) && !is_old;
        // The sign that numbers stand around.
        at += usize::from(has(DECIMAL) && !is_old);
        // What fills the room: thin, middling and thick lines, and the same with dots. Two bytes more follow.
        let filling = data.get(at).copied().unwrap_or(0);
        at += if is_filled { 3 } else { 0 };
        stops.push(TabStop {
            position: length(stop & 0x1f_ffff),
            kind: if has(DECIMAL) {
                TabKind::Decimal
            } else if has(RIGHT) {
                TabKind::Right
            } else if has(CENTER) {
                TabKind::Center
            } else {
                TabKind::Left
            },
            leader: match filling {
                _ if !is_filled => TabLeader::None,
                0x13 => TabLeader::ThickLine,
                0x10..0x20 => TabLeader::Line,
                _ => TabLeader::Dots,
            },
        });
    }
    stops.sort_by_key(|stop| stop.position);
    (stops, at > data.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_by_number_and_by_themselves() {
        assert_eq!(color(1), Some(Color::Auto));
        assert_eq!(color(0x01ff_ffc0), Some(Color::Rgb(Rgb::from_bytes([255, 255, 192]))));
        assert_eq!((color(12), color(0x0200_0000)), (None, None));
    }

    #[test]
    fn numbers_with_a_sign() {
        assert_eq!([signed(213), signed(16_206), signed(0)], [213, -178, 0]);
    }
}
