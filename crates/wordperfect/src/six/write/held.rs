//! What holds at a place in a text that is being written, and the codes that change it.

use std::rc::Rc;

use docmeleon_core::Rgb;
use docmeleon_text::{TabKind, TabLeader};

use super::shapes::Face;
use crate::six::codes::{Code, Group};

/// How far tab stops are apart if nothing is said: half an inch.
pub(super) const HALF_INCH: i32 = 600;
/// So many tab stops a code has.
pub(super) const MOST_STOPS: usize = 40;
/// One line, in 65536ths.
pub(super) const ONE: u32 = 0x1_0000;

/// A tab stop: how far it is from the left edge of the text, and what a code says of its kind and of what fills the room before it.
pub(super) type Stop = (i32, u8);

/// Tab stops in their order, that go along with the left margin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ruler(pub(super) Vec<Stop>);

impl Ruler {
    /// One at every so much, up to this place.
    pub(super) fn every(apart: i32, to: i32) -> Ruler {
        let count = if apart > 0 { MOST_STOPS as i32 - 1 } else { 0 };
        let places = (1..=count).map(|n| n.saturating_mul(apart)).take_while(|&place| place <= to);
        Ruler(places.map(|place| (place, 0)).collect())
    }

    /// Those up to a place.
    pub(super) fn within(&self, to: i32) -> impl Iterator<Item = Stop> {
        self.0.iter().copied().take_while(move |stop| stop.0 <= to)
    }

    /// The data of a code for it: that the stops go along with the margin of the paragraph, which is this much further than that of
    /// the page, where that is now, and one at the margin of the page itself if there is room for it.
    fn data(&self, margin: i32, indent: i32) -> Vec<u8> {
        let mut data = vec![1];
        data.extend(word(margin + indent).to_le_bytes());
        let at_margin: &[Stop] = if self.0.len() < MOST_STOPS { &[(0, 0)] } else { &[] };
        data.push((self.0.len() + at_margin.len()) as u8);
        for &(place, kind) in at_margin.iter().chain(&self.0) {
            data.push(kind);
            data.extend(word(margin + place).to_le_bytes());
        }
        data
    }
}

/// What a code has for a tab stop, and whether it is just that.
pub(super) fn stop_of(kind: TabKind, leader: TabLeader) -> (u8, bool) {
    let kind = match kind {
        TabKind::Left => 0,
        TabKind::Center => 1,
        TabKind::Right => 2,
        TabKind::Decimal => 3,
        TabKind::Bar => 4,
    };
    // Each has the bit for dots, by which the versions before 9 go.
    let (leader, is_so) = match leader {
        TabLeader::None => (0, true),
        TabLeader::Dots => (0x30, true),
        TabLeader::Hyphens => (0x50, true),
        TabLeader::Line => (0x70, true),
        TabLeader::ThickLine => (0x70, false),
        _ => (0x30, false),
    };
    (kind | leader, is_so)
}

/// A place or a length as a file has it.
pub(super) fn word(n: i32) -> u16 {
    n.clamp(0, 0xfffe) as u16
}

/// One that may go the other way.
pub(super) fn signed(n: i32) -> [u8; 2] {
    (n.clamp(-0x7fff, 0x7fff) as i16).to_le_bytes()
}

/// Puts a code of the kind that has a length. All that is put here is short enough, but for the numbers of very many packets.
pub(super) fn put(group: u8, which: u8, packets: &[u16], data: &[u8], rest: &[u8], out: &mut Vec<u8>) {
    put_with(0, group, which, packets, data, rest, out);
}

/// The same with flags.
pub(super) fn put_with(
    flags: u8,
    group: u8,
    which: u8,
    packets: &[u16],
    data: &[u8],
    rest: &[u8],
    out: &mut Vec<u8>,
) {
    let packets: Vec<u8> = packets.iter().flat_map(|number| number.to_le_bytes()).collect();
    let is_put = Code::Group(Group { group, which, flags, packets: &packets, data, rest }).put(out);
    debug_assert!(is_put, "a code that is too long");
}

/// All that codes in a text change for what comes after them, but for attributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Held {
    pub(super) face: Rc<Face>,
    pub(super) color: Rgb,
    /// The colour behind the letters.
    pub(super) background: Option<Rgb>,
    /// None if nothing says it: that of the program.
    pub(super) language: Option<[u8; 2]>,
    /// Bit 0: spaces are underlined too; bit 1: and tabs.
    pub(super) underlines: u8,
    /// From the left and from the right edge of the paper.
    pub(super) margins: [i32; 2],
    /// How much further in a paragraph is than those, and how much further than that its first line.
    pub(super) indents: [i32; 2],
    pub(super) first_line: i32,
    /// 0 left, 1 both, 2 in the middle, 3 right.
    pub(super) alignment: u8,
    /// From line to line and from paragraph to paragraph, in 65536ths of a line.
    pub(super) spacing: u32,
    pub(super) below: (u32, i32),
    /// How high a line is, or 0 for as high as the letters, and how high at least.
    pub(super) height: [u16; 2],
    pub(super) no_lone_lines: bool,
    pub(super) is_hyphenated: bool,
    pub(super) is_right_to_left: bool,
    pub(super) ruler: Rc<Ruler>,
    /// The packets with the lines around paragraphs and with what is behind them.
    pub(super) around: [u16; 2],
}

impl Held {
    /// What holds in WordPerfect as it comes, but with this font.
    pub(super) fn of_program(face: Rc<Face>) -> Held {
        Held {
            face,
            color: Rgb::BLACK,
            background: None,
            language: None,
            underlines: 1,
            margins: [2 * HALF_INCH; 2],
            indents: [0; 2],
            first_line: 0,
            alignment: 0,
            spacing: ONE,
            below: (ONE, 0),
            height: [0; 2],
            no_lone_lines: false,
            is_hyphenated: false,
            is_right_to_left: false,
            ruler: Rc::new(Ruler::every(HALF_INCH, 0xffff)),
            around: [0; 2],
        }
    }

    /// Puts the codes for all that `to` has otherwise than this about paragraphs, or otherwise than `also`. After what is new each
    /// code has what held before it: the program goes back through a text too.
    pub(super) fn put_paragraph(&self, to: &Held, also: Option<&Held>, out: &mut Vec<u8>) {
        macro_rules! differs {
            ($field:ident) => {
                self.$field != to.$field || also.is_some_and(|also| also.$field != to.$field)
            };
        }
        let of_height = |[height, least]: [u16; 2]| match least {
            0 => height.to_le_bytes().to_vec(),
            // Only version 9 and later have this second word.
            least => [height, least].map(u16::to_le_bytes).concat(),
        };
        let mut pair = |group: u8, which: u8, new: &[u8], old: &[u8]| put(group, which, &[], new, old, out);
        for side in 0..2 {
            if differs!(margins) {
                let [new, old] = [to, self].map(|held| word(held.margins[side]).to_le_bytes());
                pair(0xd2, side as u8, &new, &old);
            }
        }
        for side in 0..2 {
            if differs!(indents) {
                pair(0xd3, 0x0c + side as u8, &signed(to.indents[side]), &signed(self.indents[side]));
            }
        }
        if differs!(first_line) {
            pair(0xd3, 0x0b, &signed(to.first_line), &signed(self.first_line));
        }
        if differs!(spacing) {
            pair(0xd3, 0x01, &to.spacing.to_le_bytes(), &self.spacing.to_le_bytes());
        }
        if differs!(height) {
            pair(0xd3, 0x00, &of_height(to.height), &of_height(self.height));
        }
        if differs!(below) {
            let has_room = to.below.1 != 0 || self.below.1 != 0;
            let [new, old] = [to, self].map(|held| {
                let (lines, room) = held.below;
                let room = signed(room);
                [&lines.to_le_bytes()[..], if has_room { &room } else { &[] }].concat()
            });
            pair(0xd3, 0x0a, &new, &old);
        }
        // The stops go along with the margin of the paragraph, and here they are from that of the page.
        if differs!(ruler) || differs!(margins) || differs!(indents) {
            pair(
                0xd3,
                0x04,
                &to.ruler.data(to.margins[0], to.indents[0]),
                &self.ruler.data(self.margins[0], self.indents[0]),
            );
        }
        if differs!(alignment) {
            pair(0xd3, 0x05, &[to.alignment], &[self.alignment]);
        }
        if differs!(no_lone_lines) {
            pair(0xd1, 0x06, &[to.no_lone_lines.into()], &[self.no_lone_lines.into()]);
        }
        if differs!(is_hyphenated) {
            pair(0xd3, 0x06, &[to.is_hyphenated.into()], &[self.is_hyphenated.into()]);
        }
        if differs!(is_right_to_left) {
            pair(0xd3, 0x18, &[to.is_right_to_left.into()], &[self.is_right_to_left.into()]);
        }
        if differs!(around) {
            // Nothing is otherwise than in the packets.
            let mut data = [0; 18];
            data[14] = 2;
            put(0xd3, 0x0f, &to.around, &data, &[], out);
        }
    }

    /// Puts the code for the font, after one of this size.
    pub(super) fn put_font(&self, old: u16, out: &mut Vec<u8>) {
        put(0xd4, 0x1a, &[self.face.packet], &self.font_words(old), &[], out);
    }

    fn font_words(&self, old: u16) -> Vec<u8> {
        [old, 0, 0, self.face.size].map(u16::to_le_bytes).concat()
    }

    /// Puts the codes after which characters look like the other says, whatever of the two holds now.
    pub(super) fn put_characters(&self, to: &Held, also: Option<&Held>, out: &mut Vec<u8>) {
        macro_rules! differs {
            ($field:ident) => {
                self.$field != to.$field || also.is_some_and(|also| also.$field != to.$field)
            };
        }
        let size_of = |held: &Held| held.face.size;
        let has_other_size =
            size_of(self) != size_of(to) || also.is_some_and(|also| size_of(also) != size_of(to));
        if has_other_size {
            put(0xd4, 0x1b, &[self.face.packet], &to.font_words(to.face.size), &[], out);
        }
        let packet_of = |held: &Held| held.face.packet;
        // Some programs take the font that the code for a size names.
        if has_other_size
            || packet_of(self) != packet_of(to)
            || also.is_some_and(|also| packet_of(also) != packet_of(to))
        {
            to.put_font(self.face.size, out);
        }
        if differs!(color) {
            put(0xd4, 0x18, &[], &to.color.to_bytes(), &self.color.to_bytes(), out);
        }
        if differs!(background) {
            let mut mark = |code: u8, color: Rgb| {
                let [red, green, blue] = color.to_bytes();
                out.extend([code, red, green, blue, 100, code]);
            };
            if let Some(old) = self.background {
                mark(0xfc, old);
            }
            if let Some(new) = to.background {
                mark(0xfb, new);
            }
        }
        if let Some(language) = to.language.filter(|_| differs!(language)) {
            put(0xd4, 0x1c, &[], &language, &[], out);
        }
        if differs!(underlines) {
            for bit in 0..2 {
                let [new, old] = [to, self].map(|held| held.underlines >> bit & 1);
                put(0xd4, 0x02 + bit, &[], &[new], &[old], out);
            }
        }
    }

    /// Takes over what the other says about paragraphs.
    pub(super) fn take_paragraph(&mut self, from: &Held) {
        let Held { face, color, background, language, underlines, .. } = self.clone();
        *self = Held { face, color, background, language, underlines, ..from.clone() };
    }

    /// The same for characters.
    pub(super) fn take_characters(&mut self, from: &Held) {
        let Held { face, color, background, language, underlines, .. } = from.clone();
        *self = Held { face, color, background, language, underlines, ..self.clone() };
    }
}
