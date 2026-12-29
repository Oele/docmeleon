//! What stands before the paragraphs of a style: a sign, a number or words.

use std::collections::HashMap;

use docmeleon_packing::charset;
use docmeleon_text::{Capitals, CharProps, LabelEnd, LabelPart, Level, List, ListId, NumberKind, Position};

use crate::codes::{Code, Cursor, number};
use crate::file::Node;
use crate::styles;

/// The program's signs by their numbers, from 1 on.
const SIGNS: [char; 17] =
    ['•', '●', '▪', '■', '□', '♦', '◆', '◦', '○', '✓', '📌', '❏', '❐', '☐', '☒', '➣', '➢'];

/// The outermost level that is one of an outline, and the innermost.
const LEVELS: std::ops::RangeInclusive<i64> = 1..=9;

/// The sign that a code below 0x20 stands for.
pub(crate) fn sign(code: u8) -> Option<char> {
    let at = match code {
        0x10..=0x19 => code - 0x10,
        0x07 | 0x08 => code + 3,
        0x0b..=0x0f => code + 1,
        _ => return None,
    };
    SIGNS.get(usize::from(at)).copied()
}

/// What a code below 0x20 counts with, before a paragraph.
fn number_kind(code: u8) -> Option<NumberKind> {
    Some(match code {
        0x1a => NumberKind::Decimal,
        0x1b => NumberKind::UpperRoman,
        0x1c => NumberKind::LowerRoman,
        0x1d => NumberKind::UpperLetter,
        0x1e => NumberKind::LowerLetter,
        // One star, two stars and so on.
        0x1f => NumberKind::Signs,
        _ => return None,
    })
}

/// What a style has before its paragraphs.
#[derive(Clone, Debug)]
pub(crate) struct Leading {
    /// The level of the outline, or 0.
    pub(crate) level: u8,
    /// What it counts with, if it does.
    pub(crate) kind: Option<NumberKind>,
    /// It is shown another way than in the file: its number counts with stars, or stands at the right.
    pub(crate) is_near: bool,
    /// How much room it has if the first line has no indent for it, in twips.
    pub(crate) room: i64,
    /// A tab comes after it.
    pub(crate) has_tab: bool,
    parts: Vec<Part>,
    chars: CharProps,
    /// It begins again after a paragraph of a lesser level, or of any other style.
    after_lesser: bool,
    after_other: bool,
    /// Its numbers are those of the levels around it, and then its own.
    is_legal: bool,
}

#[derive(Clone, Debug)]
enum Part {
    Text(String),
    Number(NumberKind),
}

impl Leading {
    /// What a style's tag says, if there is anything before its paragraphs.
    pub(crate) fn of(tag: &Node<'_>, set: u16) -> Option<Leading> {
        let node = tag.child("spec")?;
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut kind = None;
        let mut cursor = Cursor::new(node.words(2), 0, set);
        let mut bytes = Vec::new();
        loop {
            let code = cursor.next();
            if !matches!(code, Code::Text(_) | Code::Letter(_)) {
                text.push_str(&charset::decode(set, &bytes));
                bytes.clear();
            }
            match code {
                Code::Text(part) => {
                    bytes.extend(part.iter().map(|&byte| if byte < 0x20 { b' ' } else { byte }))
                }
                Code::Letter(byte) => bytes.push(byte),
                Code::Sign(code) => match (number_kind(code), sign(code)) {
                    (Some(of), _) => {
                        if !text.is_empty() {
                            parts.push(Part::Text(std::mem::take(&mut text)));
                        }
                        parts.push(Part::Number(of));
                        kind = Some(of);
                    }
                    (None, Some(sign)) => text.push(sign),
                    (None, None) => {}
                },
                Code::End => break,
                _ => {}
            }
        }
        // Before version 4 it was a number of a sign.
        if parts.is_empty() && text.is_empty() {
            let at = usize::try_from(node.number(0)).ok().and_then(|number| number.checked_sub(1));
            text.extend(at.and_then(|at| SIGNS.get(at)));
        }
        if !text.is_empty() {
            parts.push(Part::Text(text));
        }
        if parts.is_empty() {
            return None;
        }
        let (looks, resets) = (node.number(6), node.number(7));
        let has = |bit: i64| looks & bit != 0;
        let chars = CharProps {
            bold: has(1).then_some(true),
            italic: has(2).then_some(true),
            underline: styles::underline(looks),
            position: has(256).then_some(Position::Super),
            capitals: has(16).then_some(Capitals::All),
            ..CharProps::default()
        };
        let level = node.number(1);
        Some(Leading {
            level: if LEVELS.contains(&level) { level as u8 } else { 0 },
            kind,
            room: if (1..=7200).contains(&node.number(3)) { node.number(3) } else { 0 },
            has_tab: node.number(5) == 0 && node.values.len() > 5,
            is_near: resets & 16 != 0 || kind == Some(NumberKind::Signs),
            parts,
            chars,
            after_lesser: resets & 2 != 0,
            after_other: resets & 4 != 0,
            is_legal: resets & 8 != 0,
        })
    }

    /// The level of a list that it makes, where it is that of this place.
    fn level(&self, at: u8) -> Level {
        let mut level = Level {
            kind: self.kind.unwrap_or(NumberKind::None),
            after: LabelEnd::Nothing,
            chars: self.chars.clone(),
            ..Level::default()
        };
        let numbers = self.parts.iter().filter(|part| matches!(part, Part::Number(_))).count();
        let mut left = numbers;
        for part in &self.parts {
            level.label.push(match part {
                Part::Text(text) => LabelPart::Text(text.clone()),
                Part::Number(_) => {
                    left -= 1;
                    let above = if self.is_legal { left as u8 } else { 0 };
                    LabelPart::Number(at.saturating_sub(above))
                }
            });
        }
        let is_plain = |part: &Part| !matches!(part, Part::Number(kind) if *kind != NumberKind::Decimal);
        level.has_plain_numbers = numbers > 1 && self.parts.iter().all(is_plain);
        level
    }
}

/// The lists that styles make, and for each style which one it is in and at what level. Styles of an outline are levels of one
/// list, as long as each has a level of its own.
pub(crate) fn lists(styles: &[Option<Leading>]) -> (Vec<List>, Vec<Option<(ListId, u8)>>) {
    let mut lists: Vec<List> = Vec::new();
    // For each level the list of the next style that has it.
    let mut outlines: Vec<ListId> = Vec::new();
    let mut used = [0usize; 10];
    let mut places = Vec::with_capacity(styles.len());
    for style in styles {
        let Some(leading) = style else {
            places.push(None);
            continue;
        };
        let at = leading.level.saturating_sub(1);
        let id = if leading.level == 0 {
            lists.push(List::default());
            ListId(lists.len() as u32 - 1)
        } else {
            let turn = &mut used[usize::from(leading.level)];
            if *turn == outlines.len() {
                outlines.push(ListId(lists.len() as u32));
                lists.push(List::default());
            }
            *turn += 1;
            outlines[*turn - 1]
        };
        let levels = &mut lists[id.0 as usize].levels;
        let nothing = || Level { kind: NumberKind::None, after: LabelEnd::Nothing, ..Level::default() };
        if levels.len() <= usize::from(at) {
            levels.resize_with(usize::from(at) + 1, nothing);
        }
        levels[usize::from(at)] = leading.level(at);
        places.push(Some((id, at)));
    }
    (lists, places)
}

/// How far the numbers of each style have come.
#[derive(Clone, Debug, Default)]
pub(crate) struct Counts {
    /// By style: its last number, and the number of the paragraph that had it.
    last: HashMap<usize, (u32, u64)>,
    /// How many paragraphs there were.
    paragraphs: u64,
    /// For each level the last paragraph that was of a lesser one.
    lesser: [u64; 10],
}

impl Counts {
    /// Counts a paragraph; its number, if it has one.
    pub(crate) fn count(&mut self, style: usize, leading: Option<&Leading>, level: u8) -> Option<u32> {
        self.paragraphs += 1;
        if level > 0 {
            for lesser in self.lesser.iter_mut().skip(usize::from(level) + 1) {
                *lesser = self.paragraphs;
            }
        }
        let leading = leading.filter(|leading| leading.kind.is_some())?;
        let (number, at) = self.last.get(&style).copied().unwrap_or_default();
        let begins = leading.after_other && at + 1 != self.paragraphs
            || leading.after_lesser && self.lesser[usize::from(leading.level)] > at;
        let number = if begins { 1 } else { number.saturating_add(1) };
        self.last.insert(style, (number, self.paragraphs));
        Some(number)
    }
}

/// The level of the outline that a style has.
pub(crate) fn outline_level(tag: &Node<'_>) -> u8 {
    let level = tag.child("spec").map_or(0, |node| node.values.get(1).map_or(0, |line| number(line)));
    if LEVELS.contains(&level) { level as u8 } else { 0 }
}
