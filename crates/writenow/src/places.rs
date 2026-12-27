//! About where text is on a line.
//!
//! WriteNow has leaders on a tab in the text, and the model, as other programs, on the tab stop that it goes to. Which that is
//! depends on how wide the letters are, which no file says: it is estimated, in the same way for reading and for writing.

use docmeleon_packing::mac_font;
use docmeleon_text::TabLeader;

use crate::items::{Ruler, TabKind};

/// What is between two tabs of a paragraph, or before the first or after the last.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Piece {
    /// What fills the room of the tab before it.
    pub(crate) leader: Option<u8>,
    /// How wide it is, in thousandths of a point.
    pub(crate) width: i64,
}

/// Adds something so wide to the last piece.
pub(crate) fn add(pieces: &mut Vec<Piece>, width: i64) {
    if pieces.is_empty() {
        pieces.push(Piece::default());
    }
    if let Some(last) = pieces.last_mut() {
        last.width = last.width.saturating_add(width);
    }
}

/// A tab comes next.
pub(crate) fn add_tab(pieces: &mut Vec<Piece>, leader: Option<u8>) {
    if pieces.is_empty() {
        pieces.push(Piece::default());
    }
    pieces.push(Piece { leader, width: 0 });
}

/// How wide a letter is, in thousandths of a point, in a font with this number of Apple's.
pub(crate) fn wide(byte: u8, font: u16, size: u16, is_bold: bool) -> i64 {
    i64::from(mac_font::rough_width(byte, mac_font::is_monospaced(font), is_bold)) * i64::from(size)
}

/// How wide the lines of a ruler are in a column so wide, both in points.
pub(crate) fn line(ruler: &Ruler, width: i64) -> i64 {
    (width - i64::from(ruler.left) - i64::from(ruler.right)).max(36)
}

/// Which tab stop of the ruler each tab goes to, in a column so many points wide. The stops are in order.
pub(crate) fn stops(pieces: &[Piece], ruler: &Ruler, width: i64) -> Vec<Option<usize>> {
    let points = |n: i64| n * 1000;
    let left = points(ruler.left.into());
    let line = points(line(ruler, width));
    let places: Vec<_> = ruler.tabs.iter().map(|tab| (points(tab.position.into()), tab.kind)).collect();
    // Text that does not fit goes on at the left margin of the next line.
    let wrapped = |x: i64| if x > left + line { left + (x - left) % line } else { x };
    let mut x =
        wrapped(points(ruler.first.into()).saturating_add(pieces.first().map_or(0, |piece| piece.width)));
    let mut out = Vec::with_capacity(pieces.len());
    for piece in pieces.iter().skip(1) {
        let found = Some(places.partition_point(|stop| stop.0 <= x)).filter(|&at| at < places.len());
        x = wrapped(match found.map(|at| places[at]) {
            Some((stop, TabKind::Left)) => stop.saturating_add(piece.width),
            Some((stop, TabKind::Center)) => (stop + piece.width / 2).max(x.saturating_add(piece.width)),
            Some((stop, TabKind::Right | TabKind::Decimal)) => stop.max(x.saturating_add(piece.width)),
            None => x.saturating_add(piece.width),
        });
        out.push(found);
    }
    out
}

/// The leader of a letter in Mac OS Roman, and whether it is just that.
pub(crate) fn leader(letter: u8) -> (TabLeader, bool) {
    match letter {
        b'.' => (TabLeader::Dots, true),
        // A dot in the middle.
        0xe1 => (TabLeader::MiddleDots, true),
        b'-' => (TabLeader::Hyphens, true),
        b'_' => (TabLeader::Line, true),
        b'=' => (TabLeader::Equals, true),
        b' ' | 0xca => (TabLeader::None, true),
        0xd0 | 0xd1 => (TabLeader::Hyphens, false),
        _ => (TabLeader::Dots, false),
    }
}

/// The letter of a leader, and whether it is just that.
pub(crate) fn letter(leader: TabLeader) -> Option<(u8, bool)> {
    Some(match leader {
        TabLeader::None => return None,
        TabLeader::Dots => (b'.', true),
        TabLeader::MiddleDots => (0xe1, true),
        TabLeader::Hyphens => (b'-', true),
        TabLeader::Line => (b'_', true),
        TabLeader::Equals => (b'=', true),
        _ => (b'_', false),
    })
}
