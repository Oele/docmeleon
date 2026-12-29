//! What the codes say that hold for the text or the paragraphs after them.

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Color, Rgb};
use docmeleon_packing::mac_font;
use docmeleon_text::*;

use super::{NOT_SAID, letters_of, long, pascal, units, word};
use crate::build::state::{self as built, BaseFont, Ruler, Signs, State, Stop};

/// A point, in the unit of fonts.
const POINT: u16 = 50;
/// The size of text where nothing is said, in points, and the font.
const SIZE: u16 = 12;
/// The room between tab stops where nothing is said, and how many there are.
const STOPS_APART: i32 = 600;
const STOPS: i32 = 28;
/// A list with more stops than this is none.
const MOST_STOPS: usize = 400;

/// What holds where nothing is said.
pub(super) fn first() -> State {
    let name = mac_font::name(mac_font::GENEVA).map(Arc::from);
    let stop = |n| Stop { place: n * STOPS_APART, kind: TabKind::Left, leader: TabLeader::None };
    let ruler = Ruler::new((-2..STOPS).map(stop).collect(), Some(0));
    let mut state = State::new(BaseFont::new(name, SIZE * POINT, 0), ruler);
    state.alignment = Alignment::Left;
    state.more.above = Some(0);
    state
}

/// What a tab stop is, and a tab: its kind and what fills the room before it.
pub(super) fn look(flags: u8) -> (TabKind, TabLeader) {
    let kind = match flags & 15 {
        1 => TabKind::Center,
        2 => TabKind::Right,
        3 => TabKind::Decimal,
        _ => TabKind::Left,
    };
    let leader = match flags {
        0x40..0x80 => TabLeader::Line,
        0x10..0x40 => TabLeader::Dots,
        _ => TabLeader::None,
    };
    (kind, leader)
}

/// The tab stops of a list, and what comes after it. Each is a byte that says what it is, or how many more there are of the last one,
/// and a place, or how far these are apart.
fn ruler(data: &[u8]) -> Option<(Ruler, &[u8])> {
    let (&mark, mut rest) = data.split_first()?;
    let mut stops: Vec<Stop> = Vec::new();
    // Of a list without any there is only the end.
    if mark == 0xff {
        return Some((Ruler::new(stops, Some(0)), rest));
    }
    loop {
        let (&flags, after) = rest.split_first()?;
        if flags == 0xff {
            rest = after;
            break;
        }
        let place = units(long(after, 0)?);
        rest = &after[4..];
        if flags < 0x80 {
            let (kind, leader) = look(flags);
            stops.push(Stop { place, kind, leader });
        } else if let Some(&last) = stops.last() {
            let more = 1..=0x100 - i32::from(flags);
            stops.extend(
                more.map(|n| Stop { place: last.place.saturating_add(place.saturating_mul(n)), ..last }),
            );
        }
        if stops.len() > MOST_STOPS {
            return None;
        }
    }
    let goes_along = mark & 1 != 0;
    Some((Ruler::new(stops, goes_along.then_some(0)), rest))
}

/// A colour: three numbers of two bytes.
pub(super) fn color(data: &[u8], at: usize) -> Option<Rgb> {
    Some(Rgb { red: word(data, at)?, green: word(data, at + 2)?, blue: word(data, at + 4)? })
}

/// The colour of letters and lines.
pub(super) fn ink(color: Rgb) -> Color {
    if color == Rgb::BLACK { Color::Auto } else { Color::Rgb(color) }
}

/// An attribute starts or ends.
pub(super) fn change_attribute(state: &mut State, starts: bool, number: u8) {
    let bit = match number {
        0 => built::BOLD,
        1 => built::ITALIC,
        2 => built::UNDERLINE,
        3 => built::OUTLINE,
        4 => built::SHADOW,
        8 => built::REDLINE,
        9 => built::STRIKEOUT,
        10 => built::SUBSCRIPT,
        11 => built::SUPERSCRIPT,
        12 => built::DOUBLE_UNDERLINE,
        // The sizes, from extra large to fine.
        13..=17 => 1 << (number - 13),
        18 => built::SMALL_CAPS,
        _ => 0,
    };
    state.attributes = if starts { state.attributes | bit } else { state.attributes & !bit };
}

/// The font of a code: before the number, the flags and the name come those of the font before it.
fn font(data: &[u8]) -> (Option<Arc<str>>, Signs) {
    let (number, flags) = (word(data, 8).unwrap_or(0), word(data, 10).unwrap_or(0));
    let name = pascal(data, 12).unwrap_or_default();
    // Some programs left it empty, or filled up with this.
    let is_told = name.iter().any(|&byte| byte != 0xc0 && byte != b' ');
    let name =
        if is_told { Some(Arc::from(letters_of(name))) } else { mac_font::name(number).map(Arc::from) };
    // Only those that have a name have signs: the others come from another program, that did not know better.
    let of_name = name.as_deref().filter(|_| is_told);
    let signs = match of_name.map(|name| (name, mac_font::number(name))) {
        _ if flags == 0xffff => Signs::All,
        Some((_, Some((font, _)))) if mac_font::has_signs(font) => Signs::All,
        Some((name, _)) if name.eq_ignore_ascii_case("Wingdings") => Signs::All,
        Some((_, Some((mac_font::CHICAGO, _)))) => Signs::Keys,
        _ => Signs::None,
    };
    (name, signs)
}

/// Takes over what a code says, if it is one of those that hold for the text or the paragraphs after it. Most say first what held
/// before them.
pub(super) fn change(state: &mut State, group: u8, which: u8, data: &[u8]) -> bool {
    let measure = |at: usize| long(data, at).map(units);
    let more = &mut state.more;
    match (group, which) {
        (0xd0, 0) => {
            if let Some(height) = measure(4) {
                state.height = height.clamp(0, 0xffff) as u16;
            }
        }
        (0xd0, 1) => {
            for (at, margin) in [8, 12].into_iter().zip(&mut state.margins) {
                if let Some(new) = measure(at).filter(|_| long(data, at) != Some(NOT_SAID)) {
                    *margin = new.max(0);
                }
            }
        }
        (0xd0, 2) => {
            let spacing = long(data, 4).and_then(|spacing| u32::try_from(spacing).ok());
            more.spacing = spacing.filter(|&spacing| spacing > 0).or(more.spacing);
        }
        (0xd0, 4) => {
            if let Some((ruler, _)) = ruler(data).and_then(|(_, new)| ruler(new)) {
                state.ruler = Rc::new(ruler);
            }
        }
        (0xd0, 6) => {
            state.alignment = match data.get(1) {
                Some(1) => Alignment::Center,
                Some(2) => Alignment::Right,
                Some(3 | 4) => Alignment::Justify,
                _ => Alignment::Left,
            }
        }
        (0xd0, 9) => {
            // What is not said has only the first of its bits.
            let is_told = data.get(9).is_some_and(|flag| flag & 0x7f != 0);
            let room = |at: usize| measure(at).filter(|&room| is_told && room > 0).unwrap_or(0);
            (more.above, more.below) = (Some(room(10)), room(14));
        }
        (0xd0, 12) => more.first_line = measure(4).unwrap_or(more.first_line),
        (0xd0, 13) => state.no_lone_lines = data.get(1).is_some_and(|&flag| flag != 0),
        (0xd0, 14) => more.hyphenation = data.get(1).map(|&flag| flag != 0),
        (0xd1, 0) => {
            if let Some(color) = color(data, 6) {
                state.color = ink(color);
            }
        }
        (0xd1, 1) => {
            let (name, signs) = font(data);
            more.signs = signs;
            state.font = Rc::new(BaseFont::new(name, state.font.size, 0));
        }
        (0xd1, 2) => {
            let size = word(data, 2).filter(|&size| size > 0).unwrap_or(SIZE);
            state.font = Rc::new(BaseFont::new(state.font.name.clone(), size.saturating_mul(POINT), 0));
        }
        (0xd1, 3) => more.lead = measure(4).filter(|_| long(data, 4) != Some(NOT_SAID)).unwrap_or(0),
        (0xd1, 4) => {
            // From the smallest up.
            let percents = [0, 1, 2, 3, 4].map(|i| word(data, 12 + 2 * i).filter(|n| (1..=1000).contains(n)));
            if let [Some(fine), Some(small), Some(large), Some(very), Some(extra)] = percents {
                more.sizes = Some([extra, very, large, small, fine]);
            }
        }
        (0xd3, 1) => state.underlines = data.get(1).copied().unwrap_or(state.underlines),
        _ => return false,
    }
    true
}
