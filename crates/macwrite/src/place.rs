//! About where letters are on a line.
//!
//! MacWrite puts the page number, the date and the time as icons somewhere on a page's header or footer, and a document has
//! them in its text. To go from one to the other takes how wide letters are, which no file says. What is here is near
//! enough to find the word that an icon stands beside, and reading what was written gives the same text again.

use docmeleon_core::divide;

use crate::file::{Alignment, Look, Ruler, STYLE_BOLD};
use crate::fonts;

/// The space that leaves room for an icon: it stays at the end of a line too.
pub(crate) const ROOM: u8 = 0xca;

/// About how high an icon is.
pub(crate) const ICON: i32 = 14;

/// Lines are not taken to be less wide than this, in dots.
pub(crate) const LEAST_WIDE: i32 = 36;

/// How far below the top of a line its icons are: where MacWrite puts them in documents of the time.
pub(crate) fn above_icon(height: i32) -> i32 {
    (height - ICON + 1).max(0)
}

/// What the page number, the date and the time are taken to be where it matters how wide they are.
const SHOWN: [&[u8]; 3] = [b"10", b"Wed, Dec 30, 2026", b"12:00 PM"];

/// How wide a letter is, in thousandths of a dot. A letter has as many dots across as it has points.
fn width(byte: u8, look: &Look) -> i64 {
    let part = match byte {
        _ if fonts::is_monospaced(look.font) => 600,
        b' ' | ROOM => 330,
        b'i' | b'l' | b'.' | b',' | b':' | b';' | b'\'' | b'|' | b'!' | b'f' | b't' | b'I' | b'/' | b'j'
        | b'r' | b'(' | b')' | b'-' => 330,
        b'm' | b'w' | b'M' | b'W' | b'%' | b'@' => 850,
        b'A'..=b'Z' => 690,
        0..0x20 => 0,
        _ => 560,
    };
    let bold = if look.style & STYLE_BOLD != 0 { 60 } else { 0 };
    // No two letters are at the same dot.
    (part + bold) * i64::from(look.size.max(6))
}

/// How many spaces are as wide as an icon's text.
pub(crate) fn room(icon: usize) -> usize {
    let look = Look { size: 12, ..Look::default() };
    let shown: i64 = SHOWN[icon].iter().map(|&b| width(b, &look)).sum();
    (shown / width(ROOM, &look)) as usize + 1
}

/// How wide an icon's text is, in dots.
pub(crate) fn icon_width(icon: usize, look: &Look) -> i32 {
    SHOWN[icon].iter().map(|&b| width(b, look)).sum::<i64>() as i32 / 1000
}

/// How high a line is, in dots.
pub(crate) fn line_height(size: u8, ruler: &Ruler) -> i32 {
    let height = if ruler.six_lines { 12 } else { (4 * i32::from(size) + 1) / 3 };
    (height * (2 + i32::from(ruler.spacing.min(2))) / 2).clamp(1, 127)
}

/// Where each letter starts and the last one ends, in dots, if the text were all on one line.
pub(crate) fn places(
    text: &[u8],
    look: impl Fn(usize) -> Look,
    ruler: &Ruler,
    alignment: Alignment,
) -> Vec<i32> {
    let wide = |at: usize| width(text[at], &look(at));
    let is_left = matches!(alignment, Alignment::Left | Alignment::Justify);
    let mut places = Vec::with_capacity(text.len() + 1);
    let mut x = if is_left { 1000 * i64::from(ruler.first) } else { 0 };
    for at in 0..text.len() {
        places.push(x);
        let stops = ruler.tabs.iter().map(|&tab| (1000 * i64::from(tab).abs(), tab < 0));
        let stop = stops.filter(|stop| stop.0 > x).min().filter(|_| text[at] == b'\t' && is_left);
        x = match stop {
            Some((stop, false)) => stop,
            Some((stop, true)) => {
                // The text up to its decimal point ends there.
                let until = |b: &u8| matches!(b, b'\t' | b'.' | b'\r');
                let len = text[at + 1..].iter().position(until).unwrap_or(text.len() - at - 1);
                x.max(stop - (at + 1..at + 1 + len).map(wide).sum::<i64>())
            }
            None if text[at] == b'\t' => x + width(b' ', &look(at)),
            None => x + wide(at),
        };
    }
    places.push(x);
    let (left, right) = (1000 * i64::from(ruler.left), 1000 * i64::from(ruler.right));
    let shift = match alignment {
        Alignment::Left | Alignment::Justify => 0,
        Alignment::Center => (left + right - x) / 2,
        Alignment::Right => right - x,
    };
    places
        .into_iter()
        .map(|x| divide(i128::from(x + shift), 1000).clamp(-(1 << 30), 1 << 30) as i32)
        .collect()
}

/// A tab that brings an icon's text to its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tab {
    /// Where the tab starts. Between there and its stop there are no others.
    pub from: i32,
    /// Its stop, and whether the text ends there.
    pub to: i32,
    pub is_end: bool,
}

/// What to do to a text to have an icon's text in it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Put {
    /// Where it comes, and how many characters it takes the place of.
    pub at: usize,
    pub instead_of: usize,
    /// The tab before it, if there is one.
    pub tab: Option<Tab>,
    /// Whether a space comes before it, and after it.
    pub space: [bool; 2],
}

/// Where an icon's text goes that stood `across`, in a text whose letters are at `places`. `from` is where the icon before
/// it ends.
pub(crate) fn put(
    icon: usize,
    across: i32,
    from: i32,
    text: &[u8],
    places: &[i32],
    ruler: &Ruler,
    look: &Look,
) -> Put {
    let room = room(icon);
    let plain = Put { at: 0, instead_of: 0, tab: None, space: [false; 2] };
    // As this library writes them: the icon stands right at the room that was left for it.
    let starts = places.partition_point(|&x| x < across);
    if places.get(starts) == Some(&across) && text[starts..].starts_with(&vec![ROOM; room]) {
        return Put { at: starts, instead_of: room, ..plain };
    }
    let end = places[text.len()];
    // How far off a place can be: more the further it is from the last tab.
    let anchor =
        |at: usize| text[..at].iter().rposition(|&b| b == b'\t').map_or(places[0], |tab| places[tab + 1]);
    let off = |at: usize| 9 + (places[at] - anchor(at)).max(0) / 8;
    let tab_to = |at: usize, from: i32| {
        let from = from.max(places[at]);
        let is_far = across + icon_width(icon, look) > i32::from(ruler.right);
        let to = if is_far { i32::from(ruler.right) } else { across };
        // In a narrow text there may be no room for one.
        let tab = (to > from.max(0)).then_some(Tab { from, to, is_end: is_far });
        Put { at, tab, ..plain }
    };
    let is_gap = |at: usize| text[at] == b'\t' && places[at] + 9 < across && across + 9 < places[at + 1];
    if let Some(gap) = (0..text.len()).find(|&at| is_gap(at)) {
        return tab_to(gap, from);
    }
    let is_word = |b: &u8| !matches!(b, b' ' | b'\t' | b'\r' | &ROOM);
    let last_is_word = text.last().is_some_and(is_word);
    if across >= end {
        if across - end > 2 * off(text.len()) && ruler.left <= ruler.right {
            return tab_to(text.len(), from);
        }
        return Put { at: text.len(), space: [last_is_word, false], ..plain };
    }
    // Room between words that was left for it, or else the end of a word.
    let is_space = |b: &u8| matches!(b, b' ' | &ROOM);
    let mut best: Option<(i32, Put)> = None;
    let mut at = 0;
    while at < text.len() {
        let len = text[at..].iter().take_while(|b| is_space(b)).count();
        if len == 0 {
            at += 1;
            continue;
        }
        let is_wide = len > 1;
        let distance = (places[at] - across).max(across - places[at + len]).max(0);
        let distance = if is_wide { (distance - off(at)).max(0) } else { distance };
        if best.as_ref().is_none_or(|best| distance < best.0) {
            let guards =
                [at > 0 && is_word(&text[at - 1]), text.get(at + len).is_some_and(is_word)].map(usize::from);
            let free = len.saturating_sub(guards[0] + guards[1]);
            let instead_of = room.min(free);
            let near = at + places[at..at + len].partition_point(|&x| x < across);
            let last = at + guards[0].min(len) + free - instead_of;
            let to = near.clamp((at + guards[0]).min(last), last);
            best = Some((
                distance,
                Put { at: to, instead_of, space: [false, guards[1] == 1 && len < 2], ..plain },
            ));
        }
        at += len;
    }
    if places[0] - across >= 0 || best.is_none() {
        let is_first = across - places[0] < end - across;
        let at = if is_first { 0 } else { text.len() };
        let is_empty = text.is_empty();
        return Put {
            at,
            space: [!is_first && last_is_word, is_first && !is_empty && is_word(&text[0])],
            ..plain
        };
    }
    best.map_or(plain, |best| best.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_in(text: &[u8], tabs: &[i16], icon: usize, across: i32) -> Put {
        let ruler = Ruler { left: 10, first: 10, right: 480, tabs: tabs.to_vec(), ..Ruler::default() };
        let look = Look { size: 12, font: 3, ..Look::default() };
        let places = places(text, |_| look, &ruler, Alignment::Left);
        put(icon, across, 0, text, &places, &ruler, &look)
    }

    #[test]
    fn beside_the_word() {
        // At the end, after a word or in room that was left.
        let at_end = put_in(b"Manual\tPage", &[420], 0, 450);
        assert_eq!((at_end.at, at_end.tab, at_end.space), (11, None, [true, false]));
        // Between two words.
        let between = put_in(b"Note 1\tpage       of 1\tTitle", &[211, -470], 0, 240);
        assert!((12..18).contains(&between.at), "{between:?}");
        assert_eq!((between.tab, between.instead_of > 0), (None, true));
        // By itself, and far from the text.
        let to = |put: Put| put.tab.map(|tab| (tab.to, tab.is_end));
        assert_eq!(to(put_in(b"", &[], 0, 238)), Some((238, false)));
        let far = put_in(b"Name", &[100, 200], 1, 300);
        assert_eq!((far.at, far.instead_of, far.space), (4, 0, [false; 2]));
        assert!(matches!(far.tab, Some(Tab { from: 35..50, to: 300, is_end: false })), "{far:?}");
        // In the room that a tab makes, and too near the right margin.
        assert_eq!(put_in(b"Name\tpage", &[425], 1, 222).at, 4);
        assert_eq!(to(put_in(b"Name", &[], 0, 470)), Some((480, true)));
    }
}
