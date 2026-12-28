//! What the codes say that hold for the text or the paragraphs after them.

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::Rgb;
use docmeleon_text::*;

use super::table::ink;
use crate::build::state::{Ruler, State, Stop};
use crate::six::codes::Group;
use crate::six::packets::{LANGUAGES, number, signed, word};

/// Of a tab stop: how many times the one before it comes again, each so much further.
const AGAIN: u8 = 0x80;
/// No more tab stops than this are read. WordPerfect has 40.
const MOST_STOPS: usize = 200;
/// More lines than this are not between paragraphs, and not in one line.
const MOST_LINES: u32 = 100 * ONE;
/// One line.
const ONE: u32 = 0x1_0000;

/// The tab stops of a code.
fn ruler(data: &[u8]) -> Option<Ruler> {
    let (&flags, count) = (data.first()?, *data.get(3)?);
    let margin = word(data, 1).filter(|&margin| flags & 1 != 0 && margin != 0xffff).map(i32::from);
    let mut stops: Vec<Stop> = Vec::new();
    for &[kind, low, high] in data.get(4..)?.as_chunks::<3>().0.iter().take(count.into()) {
        let place = i32::from(u16::from_le_bytes([low, high]));
        if kind & AGAIN != 0 {
            let Some(&last) = stops.last() else { continue };
            let again =
                (1..=i32::from(kind & !AGAIN)).map(|n| Stop { place: last.place + n * place, ..last });
            stops.extend(again.take_while(|stop| stop.place <= 0xffff));
            continue;
        }
        stops.push(Stop {
            place,
            kind: match kind & 15 {
                1 => TabKind::Center,
                2 => TabKind::Right,
                3 => TabKind::Decimal,
                4 => TabKind::Bar,
                _ => TabKind::Left,
            },
            leader: match kind >> 5 & 3 {
                2 => TabLeader::Hyphens,
                3 => TabLeader::Line,
                _ if kind & 0x30 != 0 => TabLeader::Dots,
                _ => TabLeader::None,
            },
        });
    }
    stops.truncate(MOST_STOPS);
    Some(Ruler::new(stops, margin))
}

/// Takes over what a code says, if it is one of these.
pub(super) fn change(state: &mut State, group: &Group<'_>) -> bool {
    let data = group.data;
    let first = data.first().copied().unwrap_or(0);
    let lines = data.first_chunk().map(|&lines| u32::from_le_bytes(lines)).filter(|&n| n <= MOST_LINES);
    let more = &mut state.more;
    match (group.group, group.which) {
        (0xd1, 0x06) => state.no_lone_lines = first & 1 != 0,
        // One that is wider than any paper is a mistake.
        (0xd2, which @ (0 | 1)) => {
            if let Some(margin) = word(data, 0).filter(|&margin| margin < 0x8000) {
                state.margins[usize::from(which)] = margin.into();
            }
        }
        (0xd3, 0x00) => {
            state.height = word(data, 0).unwrap_or(0);
            more.least = word(data, 2).unwrap_or(0);
        }
        (0xd3, 0x01) => {
            if let Some(lines) = lines.filter(|&lines| lines > 0) {
                (state.spacing, more.spacing) = ((lines >> 8) as u16, Some(lines));
            }
        }
        (0xd3, 0x04) => {
            if let Some(ruler) = ruler(data) {
                state.ruler = Rc::new(ruler);
            }
        }
        (0xd3, 0x05) => {
            state.alignment = match first {
                1 | 4 => Alignment::Justify,
                2 => Alignment::Center,
                3 => Alignment::Right,
                _ => Alignment::Left,
            }
        }
        (0xd3, 0x06) => {
            more.hyphenation = Some(first & 1 != 0).filter(|&on| on || more.hyphenation.is_some())
        }
        (0xd3, 0x07) => state.leading = signed(data, 0) as i16,
        (0xd3, 0x0a) => {
            more.lines_below = lines.map_or(0, |lines| lines.saturating_sub(ONE));
            more.below = number(data, 4);
        }
        (0xd3, 0x0b) => more.first_line = signed(data, 0),
        (0xd3, which @ (0x0c | 0x0d)) => more.indents[usize::from(which - 0x0c)] = signed(data, 0),
        (0xd3, 0x18) => more.is_right_to_left = first != 0,
        (0xd4, 0x02) => state.underlines = state.underlines & !1 | first & 1,
        (0xd4, 0x03) => state.underlines = state.underlines & !2 | (first & 1) << 1,
        (0xd4, 0x18) => {
            if let Some(&rgb) = data.first_chunk::<3>() {
                state.color = ink(Rgb::from_bytes(rgb));
            }
        }
        (0xd4, 0x1c) => {
            let name = data.get(..2).unwrap_or_default();
            let known = LANGUAGES.iter().find(|(code, _)| *code == name);
            state.language = known.map(|(_, name)| Arc::from(*name));
        }
        _ => return false,
    }
    true
}
