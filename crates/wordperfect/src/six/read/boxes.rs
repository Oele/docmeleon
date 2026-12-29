//! What the code of a box and the style of the box say.

use docmeleon_text::{Alignment, Border};

use super::table::{ink, line, single};
use crate::build::lies::Lies;
use crate::build::state::length;
use crate::build::story::{Along, Rule};
use crate::six::codes::Group;
use crate::six::file::Parts;
use crate::six::packets::{BOX_STYLE, CONTENT, TEXT, color, number, word};

/// What is in a box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Content {
    #[default]
    Nothing,
    Text,
    Image,
    Equation,
    Other,
}

/// A line that is drawn from left to right on the line of the text. There is no place for others.
pub(super) fn rule(parts: &Parts<'_>, group: &Group<'_>) -> Option<Rule> {
    let data = group.data;
    let [flags, across, down] = [*data.get(16)?, *data.get(17)?, *data.get(21)?];
    let (at, thick, long) = (number(data, 18), number(data, 24), number(data, 26));
    let (is_upright, is_on_line) = (flags & 1 != 0, down & 3 == 2);
    let along = match (across & 1, across >> 2 & 7) {
        (0, _) => Along::Places([at, at + long]),
        (_, 0) => Along::Part(Alignment::Left, long),
        (_, 1) => Along::Part(Alignment::Right, long),
        (_, 2) => Along::Part(Alignment::Center, long),
        _ => Along::All,
    };
    if is_upright || !is_on_line || long == 0 && !matches!(along, Along::All) {
        return None;
    }
    let mut look = if group.packet(0) == 0 { single() } else { line(parts, group.packet(0))? };
    if flags & 2 != 0 {
        look = Border { width: length(thick), ..look };
    }
    // It has a colour of its own, or that of its kind of line.
    if data.get(34).is_some_and(|flags| flags & 1 != 0) {
        look.color = ink(color(data, 35)?);
    }
    Some(Rule { look, along })
}

/// A box, as far as a document has a place for it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct NewBox {
    pub(super) content: Content,
    /// The packet with that, and the one with the text below it.
    pub(super) packet: u16,
    pub(super) caption: u16,
    /// How wide and how high it is; 0 for as wide or high as what is in it.
    pub(super) size: [i32; 2],
    /// It stands in a line like a letter.
    pub(super) is_letter: bool,
    /// How a picture lies in it.
    pub(super) lies: Lies,
}

fn content(kind: u8) -> Content {
    match kind {
        0 => Content::Nothing,
        1 | 2 => Content::Text,
        3 | 5 => Content::Image,
        4 => Content::Equation,
        _ => Content::Other,
    }
}

/// Goes through data that flags say the parts of.
struct Fields<'a> {
    data: &'a [u8],
}

impl<'a> Fields<'a> {
    fn take(&mut self, len: usize) -> &'a [u8] {
        let (this, rest) = self.data.split_at(len.min(self.data.len()));
        self.data = rest;
        this
    }

    fn byte(&mut self) -> u8 {
        self.take(1).first().copied().unwrap_or(0)
    }

    fn word(&mut self) -> u16 {
        word(self.take(2), 0).unwrap_or(0)
    }

    fn long(&mut self) -> i32 {
        let bytes = self.take(4);
        i32::from(word(bytes, 0).unwrap_or(0)) | i32::from(word(bytes, 2).unwrap_or(0)) << 16
    }

    /// Two numbers that are there, or none.
    fn two(&mut self, of: impl Fn(&mut Self) -> i32) -> [i32; 2] {
        [of(self), of(self)]
    }

    /// Data that start with their length.
    fn part(&mut self) -> Fields<'a> {
        let len = self.word();
        Fields { data: self.take(len.into()) }
    }
}

impl NewBox {
    /// What a code and the style that it names say.
    pub(super) fn new(parts: &Parts<'_>, group: &Group<'_>) -> NewBox {
        let mut new = NewBox { is_letter: group.which == 0, ..NewBox::default() };
        if let Some(style) = parts.packet(group.packet(0), BOX_STYLE) {
            new.style(style.after_children());
        }
        let mut data = Fields { data: group.data.get(18..).unwrap_or_default() };
        let flags = data.word();
        for bit in (13..16).rev().filter(|bit| flags & 1 << bit != 0) {
            let mut part = data.part();
            let flags = part.word();
            match bit {
                14 => new.place(flags, &mut part),
                13 if flags & 0x4000 != 0 => {
                    if flags & 0x8000 != 0 {
                        part.word();
                    }
                    new.content = content(part.byte());
                    if flags & 0x2000 != 0 {
                        let mut inside = part.part();
                        if new.content == Content::Image {
                            change(&mut new.lies, &mut inside);
                        }
                    }
                    if flags & 0x1000 != 0 {
                        align(&mut new.lies, part.byte(), part.byte());
                    }
                }
                _ => {}
            }
        }
        new.look(parts, group);
        if new.size.contains(&0) {
            // Where it stood when WordPerfect last looked: a mark, two places, the width and the height.
            let found = [number(group.rest, 6), number(group.rest, 8)];
            if number(group.rest, 0) == 0x0245 {
                for (size, found) in new.size.iter_mut().zip(found) {
                    *size = if *size == 0 { found } else { *size };
                }
            }
        }
        new
    }

    /// Takes the packets by their kinds: which of them are there depends on more flags than are read here.
    fn look(&mut self, parts: &Parts<'_>, group: &Group<'_>) {
        let kind =
            |number: u16| parts.packets.get(usize::from(number).wrapping_sub(1)).map(|packet| packet.kind);
        let all = (1..=group.packets.len() / 2).map(|i| group.packet(i));
        let mut content = 0;
        let mut texts = Vec::new();
        for number in all {
            match kind(number) {
                Some(CONTENT) if content == 0 => content = number,
                Some(TEXT) => texts.push(number),
                _ => {}
            }
        }
        if content != 0 && self.content != Content::Text {
            (self.packet, self.caption) = (content, texts.first().copied().unwrap_or(0));
        } else if self.content == Content::Text || self.content == Content::Equation {
            (self.packet, self.caption) =
                (texts.first().copied().unwrap_or(0), texts.get(1).copied().unwrap_or(0));
        } else {
            (self.packet, self.caption) = (0, texts.first().copied().unwrap_or(0));
        }
    }

    /// Where it stands and how large it is, as a code says it.
    fn place(&mut self, flags: u16, part: &mut Fields<'_>) {
        for bit in (10..16).rev().filter(|bit| flags & 1 << bit != 0) {
            match bit {
                15 => {
                    part.take(2);
                }
                14 => {
                    let (mask, value) = (part.byte(), part.byte());
                    if mask & 7 != 0 {
                        self.is_letter = value & 7 == 2;
                    }
                }
                13 => {
                    part.take(5);
                }
                12 => {
                    part.take(3);
                }
                bit => {
                    let is_automatic = part.byte() & 1 != 0;
                    let size = i32::from(part.word());
                    self.size[usize::from(bit == 10)] = if is_automatic { 0 } else { size };
                }
            }
        }
    }

    /// What the style says of the same: parts in a fixed order, each with its length.
    fn style(&mut self, data: &[u8]) {
        let mut data = Fields { data };
        data.word();
        // The name and the counter.
        data.part();
        data.part();
        let place = data.part().data;
        let byte = |at: usize| place.get(at).copied().unwrap_or(0);
        for (i, at) in [10, 13].into_iter().enumerate() {
            self.size[i] = if byte(at) & 1 != 0 { 0 } else { number(place, at + 1) };
        }
        let inside = data.part().data;
        self.content = content(inside.get(1).copied().unwrap_or(0));
        if self.content == Content::Image {
            self.lies = lies(&mut Fields { data: inside.get(2..).unwrap_or_default() });
        }
    }
}

/// The bits of a picture that is without what is painted, in other colours, or turned over.
const OTHER: u8 = 0xcf;

/// How a picture lies in its box, as the style of the box says it.
fn lies(data: &mut Fields<'_>) -> Lies {
    let mut lies = Lies::default();
    align(&mut lies, 0xff, data.byte());
    let mut data = data.part();
    if data.data.len() < 26 {
        return lies;
    }
    data.byte();
    lies.own = data.two(|data| data.word().into());
    let is_changed = data.byte() & OTHER != 0;
    (lies.scale, lies.moved) = (data.two(Fields::long), data.two(Fields::long));
    let is_turned = data.long() != 0;
    // From what light on something is white counts only if there is black and white.
    data.byte();
    lies.is_other = is_changed || is_turned || data.two(Fields::long) != [0; 2];
    lies
}

/// What a code says that is not as in the style: the parts that flags name.
fn change(lies: &mut Lies, data: &mut Fields<'_>) {
    let flags = data.word();
    for bit in (7..16).rev().filter(|bit| flags & 1 << bit != 0) {
        match bit {
            15 => {
                data.word();
            }
            14 => lies.own = data.two(|data| data.word().into()),
            13 => lies.is_other |= data.byte() & data.byte() & OTHER != 0,
            12 => lies.scale = data.two(Fields::long),
            11 => lies.moved = data.two(Fields::long),
            9 => {
                data.byte();
            }
            _ => lies.is_other |= data.long() != 0,
        }
    }
}

/// Where it lies if there is room beside it, and whether it keeps its form, as far as `mask` says.
fn align(lies: &mut Lies, mask: u8, value: u8) {
    for (i, side) in lies.sides.iter_mut().enumerate() {
        if mask >> (2 * i) & 3 != 0 {
            *side = value >> (2 * i) & 3;
        }
    }
    if mask & 0x10 != 0 {
        lies.is_stretched = value & 0x10 != 0;
    }
}
