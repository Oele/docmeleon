//! What the codes say that hold for the text or the paragraphs after them.

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Color, Rgb};
use docmeleon_text::*;

use crate::build::state::{Ruler, State, Stop};
use crate::packets;

/// The tab stops of a code: forty places, and half a byte for the kind of each.
fn ruler(data: &[u8]) -> Option<Ruler> {
    let (places, kinds) = (data.get(100..180)?, data.get(180..200)?);
    let word = |b: &[u8]| i32::from(u16::from_le_bytes([b[0], b[1]]));
    let stops = places.chunks(2).map(word).enumerate().filter(|&(_, place)| place != 0xffff);
    let kind = |i: usize| if i.is_multiple_of(2) { kinds[i / 2] >> 4 } else { kinds[i / 2] & 15 };
    let stop = |(i, place)| Stop {
        place,
        kind: [TabKind::Left, TabKind::Center, TabKind::Right, TabKind::Decimal][usize::from(kind(i) & 3)],
        leader: if kind(i) & 4 != 0 { TabLeader::Dots } else { TabLeader::None },
    };
    let margin = data.get(202..204).map(word).filter(|&margin| margin != 0xffff);
    Some(Ruler::new(stops.map(stop).collect(), margin))
}

/// Takes over what a code says, if it is one of those that hold for the text or the paragraphs after it.
pub(super) fn change(state: &mut State, group: u8, which: u8, data: &[u8]) -> bool {
    let word = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    match (group, which) {
        (0xd0, 0) => state.height = word(2).unwrap_or(state.height),
        (0xd0, 1) => {
            if let (Some(left), Some(right)) = (word(4), word(6)) {
                state.margins = [left.into(), right.into()];
            }
        }
        (0xd0, 2) => state.spacing = word(2).filter(|&spacing| spacing > 0).unwrap_or(state.spacing),
        (0xd0, 4) => {
            if let Some(ruler) = ruler(data) {
                state.ruler = Rc::new(ruler);
            }
        }
        (0xd0, 6) => {
            state.alignment = match data.get(1) {
                Some(1) => Alignment::Justify,
                Some(2) => Alignment::Center,
                Some(3) => Alignment::Right,
                _ => Alignment::Left,
            }
        }
        (0xd1, 0) => {
            if let Some(&[red, green, blue]) = data.get(3..6) {
                let rgb = Rgb::from_bytes([red, green, blue]);
                state.color = if rgb == Rgb::BLACK { Color::Auto } else { Color::Rgb(rgb) };
            }
        }
        (0xd3, 1) => state.underlines = data.get(1).copied().unwrap_or(state.underlines),
        (0xd3, 17) => {
            let name = data.get(2..4).unwrap_or_default();
            let known = packets::LANGUAGES.iter().find(|(code, _)| *code == name);
            state.language = known.map(|(_, name)| Arc::from(*name));
        }
        (0xd9, 5) => state.leading = word(6).map_or(state.leading, |leading| leading as i16),
        _ => return false,
    }
    true
}
