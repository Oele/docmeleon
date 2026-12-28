//! What the codes say that hold for the text after them, and how places in a line are counted: in characters from the edge of the
//! paper, all as wide as the pitch of the font says.

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_text::*;

use crate::build::state::{
    BOLD, BaseFont, DOUBLE_UNDERLINE, ITALIC, OUTLINE, Ruler, SHADOW, STRIKEOUT, SUBSCRIPT, SUPERSCRIPT,
    State, Stop, UNDERLINE,
};
use crate::four::codes::{Code, codes};

/// How wide paper may be: Letter, the same on its side, and that of printers with paper in one long piece.
const PAPERS: [i32; 3] = [10_200, 13_200, 16_800];

/// How many characters are in an inch if no code says so.
const PITCH: u8 = 10;
/// The usual margins: the first and the last column with text.
const MARGINS: [u8; 2] = [10, 74];

/// What holds at a place in the text, in characters, as far as [`State`] does not have it.
#[derive(Clone, Debug)]
pub(super) struct Place {
    /// How wide the paper is.
    pub(super) paper: i32,
    pitch: u8,
    /// Letters have widths of their own, and the pitch is what they are on average.
    is_proportional: bool,
    margins: [u8; 2],
    /// The columns with a tab stop, and what kind each is.
    stops: Rc<Vec<(u8, u8)>>,
    /// Underlined text has two lines below it.
    is_double: bool,
    /// Where the next letter comes; at the start of a line this is not said.
    pub(super) at: Option<i32>,
    /// The attribute that only the next character has.
    pub(super) raised_next: Option<u16>,
    /// How many half lines the text is above its line, or below it.
    pub(super) raised: i8,
    /// The next character comes on top of the last one.
    pub(super) is_on_top: bool,
}

/// How wide the paper of a text has to be. No code says so.
pub(super) fn paper(text: &[u8]) -> i32 {
    let mut place = Place::new(PAPERS[0]);
    let mut state = State::new(BaseFont::new(None, 0, 0), Ruler::plain(false));
    let mut most = 0;
    for (_, code) in codes(text) {
        if matches!(code, Code::Long(0xc0 | 0xcb, _)) {
            place.change(code, &mut state);
        }
        if matches!(code, Code::Letters(_)) {
            most = most.max(place.right());
        }
    }
    PAPERS.into_iter().find(|&paper| paper >= most).unwrap_or(PAPERS[2])
}

/// The columns of a table of tab stops, and their kinds. Each bit is a column, and each half byte the kind of one of the stops.
fn stops(columns: &[u8], kinds: &[u8]) -> Vec<(u8, u8)> {
    let bits = columns.iter().flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1 != 0));
    let kinds = kinds.iter().flat_map(|byte| [byte >> 4, byte & 15]).chain(std::iter::repeat(0));
    let places = bits.enumerate().filter(|&(_, is_stop)| is_stop);
    places.zip(kinds).map(|((column, _), kind)| (column as u8, kind)).collect()
}

impl Place {
    pub(super) fn new(paper: i32) -> Place {
        Place {
            paper,
            pitch: PITCH,
            is_proportional: false,
            margins: MARGINS,
            stops: Rc::new((0..=32).map(|n| (n * 5, 0)).collect()),
            is_double: false,
            at: None,
            raised_next: None,
            raised: 0,
            is_on_top: false,
        }
    }

    /// How wide so many characters are.
    pub(super) fn columns(&self, count: usize) -> i32 {
        i32::try_from(count).unwrap_or(i32::MAX / 1200).min(i32::MAX / 1200) * 1200 / i32::from(self.pitch)
    }

    /// The left edge of a column.
    pub(super) fn place(&self, column: usize) -> i32 {
        self.columns(column)
    }

    /// The edge of the text at the right.
    fn right(&self) -> i32 {
        self.columns(usize::from(self.margins[1]) + 1)
    }

    /// Tells what depends on how wide characters are.
    pub(super) fn tell(&self, state: &mut State) {
        let left = self.place(self.margins[0].into());
        state.margins = [left, self.paper - self.right().max(left + self.columns(1)).min(self.paper)];
        let stop = |&(column, kind): &(u8, u8)| Stop {
            place: self.place(column.into()),
            kind: match kind & 3 {
                1 => TabKind::Center,
                2 => TabKind::Right,
                3 => TabKind::Decimal,
                _ => TabKind::Left,
            },
            leader: if kind & 4 != 0 { TabLeader::Dots } else { TabLeader::None },
        };
        state.ruler = Rc::new(Ruler::new(self.stops.iter().map(stop).collect(), None));
        // Only what WordPerfect knows of the printer says which font it is. Of one with letters of 1/10 inch the size is 12 points.
        let pitch = u16::from(self.pitch);
        let (name, size) = if self.is_proportional {
            ("Times New Roman", (7800 / pitch).min(600))
        } else {
            ("Courier New", 6000 / pitch)
        };
        state.font = Rc::new(BaseFont::new(Some(Arc::from(name)), size, 0));
    }

    /// Takes over how far the text is above or below its line.
    pub(super) fn raise(&self, state: &mut State) {
        state.attributes &= !(SUPERSCRIPT | SUBSCRIPT);
        state.attributes |= match self.raised {
            1.. => SUPERSCRIPT,
            0 => 0,
            _ => SUBSCRIPT,
        };
    }

    /// Takes over what a code says, if it is one of those that hold for the text or the paragraphs after it.
    pub(super) fn change(&mut self, code: Code<'_>, state: &mut State) -> bool {
        match code {
            Code::Single(byte) => self.single(byte, state),
            Code::Long(code, data) => self.long(code, data, state),
            _ => false,
        }
    }

    fn single(&mut self, byte: u8, state: &mut State) -> bool {
        let mut turn = |bits: u16, on: bool| {
            state.attributes = if on { state.attributes | bits } else { state.attributes & !bits };
        };
        match byte {
            0x81 => state.alignment = Alignment::Justify,
            0x82 => state.alignment = Alignment::Left,
            0x8a | 0x8b => state.no_lone_lines = byte == 0x8a,
            0x92 | 0x93 => turn(STRIKEOUT, byte == 0x92),
            0x94 => turn(if self.is_double { DOUBLE_UNDERLINE } else { UNDERLINE }, true),
            0x95 => turn(DOUBLE_UNDERLINE | UNDERLINE, false),
            0x9c | 0x9d => turn(BOLD, byte == 0x9d),
            0xb2 | 0xb3 => turn(ITALIC, byte == 0xb2),
            0xb4 | 0xb5 => turn(SHADOW, byte == 0xb4),
            0xb6 | 0xb7 => turn(OUTLINE, byte == 0xb6),
            0xbc | 0xbd => self.raised_next = Some(if byte == 0xbc { SUPERSCRIPT } else { SUBSCRIPT }),
            _ => return false,
        }
        true
    }

    fn long(&mut self, code: u8, data: &[u8], state: &mut State) -> bool {
        let byte = |at: usize| data.get(at).copied().unwrap_or(0);
        match code {
            0xc0 => {
                self.margins = [byte(2), byte(3)];
                self.tell(state);
            }
            0xc1 => {
                // In half lines.
                let spacing = if byte(1) == 0 { 2 } else { u16::from(byte(1)) };
                state.spacing = spacing * 128;
            }
            0xc9 | 0xf1 => {
                let (_, new) = data.split_at(data.len() / 2);
                let (columns, kinds) = new.split_at(new.len().min(if code == 0xf1 { 32 } else { 20 }));
                self.stops = Rc::new(stops(columns, kinds));
                self.tell(state);
            }
            0xcb => {
                let pitch = byte(2).cast_signed();
                if pitch != 0 {
                    (self.pitch, self.is_proportional) = (pitch.unsigned_abs().clamp(2, 60), pitch < 0);
                    self.tell(state);
                }
            }
            0xd5 => state.height = if byte(1) == 8 { 150 } else { 200 },
            0xda => {
                self.is_double = byte(1) & 1 != 0;
                state.underlines = if byte(1) & 2 != 0 { 3 } else { 1 };
            }
            0xf4 if byte(1) > 0 => {
                // Points, which only WordPerfect for the Macintosh has.
                let size = u16::from(byte(1)) * 50;
                state.font = Rc::new(BaseFont::new(state.font.name.clone(), size, 0));
            }
            // Where words may be broken, and the character that numbers stand on.
            0xc5 | 0xd8 => {}
            _ => return false,
        }
        true
    }
}
