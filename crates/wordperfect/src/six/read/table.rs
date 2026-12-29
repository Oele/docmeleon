//! What the codes for tables say.

use docmeleon_core::{Color, Rgb};
use docmeleon_text::*;

use crate::build::state::length;
use crate::build::table::{Definition, TableColumn};
use crate::six::codes::Group;
use crate::six::file::{Packet, Parts};
use crate::six::packets::{BORDER, FILL, LINE, color, number, word};

/// How long the codes in the code of a row or a cell are, from 0x80 on; 0 if there is no such code, or if it says so itself.
const EMBEDDED: [usize; 14] = [5, 0, 4, 4, 9, 4, 10, 6, 5, 11, 0, 3, 3, 1];
const FORMULA: u8 = 0x81;
/// How wide WordPerfect's single line is.
const SINGLE: i32 = 16;

/// What a line of the prefix looks like. `None` for no line.
pub(super) fn line(parts: &Parts<'_>, packet: u16) -> Option<Border> {
    let area = second_area(parts.packet(packet, LINE)?)?;
    let (&count, first) = area.get(5..)?.split_first()?;
    let kind = match (count, first.get(2)? & 3, first.get(12)) {
        (2.., ..) => BorderKind::Double,
        (_, 0, Some(5)) => BorderKind::Dotted,
        // Dashes of its own, and the other lines of the program for pictures.
        (_, 1, _) | (_, 0, Some(1..)) => BorderKind::Dashed,
        _ => BorderKind::Single,
    };
    Some(Border { kind, width: length(number(first, 3)), color: ink(color(first, 7)?) })
}

/// WordPerfect's single line, which it has if nobody asked for another.
pub(super) fn single() -> Border {
    Border { kind: BorderKind::Single, width: length(SINGLE), color: Color::Auto }
}

/// The colour of a line, or of letters.
pub(super) fn ink(color: Rgb) -> Color {
    if color == Rgb::BLACK { Color::Auto } else { Color::Rgb(color) }
}

/// What comes after the name in the packet of a line, a border or a fill, with its length before it.
fn second_area<'a>(packet: &'a Packet<'_>) -> Option<&'a [u8]> {
    let data = packet.after_children();
    data.get(4 + number(data, 2) as usize..)
}

/// The lines of a border, and how far they are from what is inside.
pub(super) fn border(parts: &Parts<'_>, packet: u16) -> Option<Borders> {
    let packet = parts.packet(packet, BORDER)?;
    let area = second_area(packet)?;
    let flags = *area.get(2)?;
    let mut children = packet.children();
    let mut side =
        |bit: u8| if flags & bit != 0 { children.next().and_then(|child| line(parts, child)) } else { None };
    let (left, right, top, bottom, between) = (side(1), side(2), side(4), side(8), side(16));
    let room = |at: usize| length(number(area, at));
    Some(Borders {
        sides: Sides { top, right, bottom, left },
        between,
        room: Sides { left: room(6), right: room(8), top: room(10), bottom: room(12) },
    })
}

/// The colour of a fill. Of a pattern, or of one that changes from colour to colour, it is the first.
pub(super) fn fill(parts: &Parts<'_>, packet: u16) -> Option<Color> {
    color(second_area(parts.packet(packet, FILL)?)?, 3).map(Color::Rgb)
}

/// The table that a code starts to define.
pub(super) fn definition(parts: &Parts<'_>, group: &Group<'_>) -> Definition {
    let data = group.data;
    let place = data.get(1).copied().unwrap_or(0) & 7;
    let inner = match group.packet(2) {
        0 => Some(single()),
        packet => line(parts, packet),
    };
    let around = border(parts, group.packet(1)).map(|border| border.sides).unwrap_or_default();
    Definition {
        alignment: match place {
            1 => Alignment::Right,
            2 => Alignment::Center,
            _ => Alignment::Left,
        },
        left: if place == 4 { number(data, 2) } else { 0 },
        across: inner,
        down: inner,
        // Where there is none, the lines are those of the cells.
        around: around.map(|line| line.map(Some)),
        fill: fill(parts, group.packet(4)).unwrap_or_default(),
        ..Definition::default()
    }
}

/// A column that a code adds to it.
pub(super) fn column(data: &[u8]) -> TableColumn {
    TableColumn {
        width: number(data, 1),
        padding: Sides { left: number(data, 3), right: number(data, 5), ..Sides::default() },
        attributes: word(data, 7).unwrap_or(0),
        place: data.get(11).copied().unwrap_or(0) & 7,
    }
}

/// What the code before a cell says of it, and of the row if it is the first one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct NewCell {
    pub(super) height: RowHeight,
    pub(super) is_heading: bool,
    /// The attributes of its text, and where that stands, if it does not do as its column.
    pub(super) attributes: Option<u16>,
    pub(super) place: Option<u8>,
    pub(super) align: VerticalAlign,
    /// How many columns it takes, whether it takes other rows below it, and whether it is in a cell that started above it.
    pub(super) columns: usize,
    pub(super) has_more_rows: bool,
    pub(super) is_below: bool,
    /// The packets with its lines above, left, below and right, and the one with what is behind it.
    pub(super) lines: [u16; 4],
    pub(super) pattern: u16,
    pub(super) fill: Option<Color>,
    /// The colour of its lines, if it is not that of the lines themselves.
    pub(super) ink: Option<Color>,
    /// For the left, the right, the top and the bottom a bit: there is no line. Else it is the table's, if it has none here.
    pub(super) bare: u8,
}

/// The cell is in one that started above it. A cell in one that started at the left of it has no code.
const IS_BELOW: u8 = 0x80;

/// What the code for the end of a line, a row or a cell says, after what WordPerfect worked out itself, which has its length.
pub(super) fn embedded(data: &[u8]) -> &[u8] {
    data.get(2 + number(data, 0) as usize..).unwrap_or_default()
}

impl NewCell {
    pub(super) fn new(group: &Group<'_>) -> NewCell {
        let lines = [0, 1, 2, 3].map(|i| group.packet(i));
        let mut cell = NewCell { columns: 1, lines, pattern: group.packet(4), ..NewCell::default() };
        let mut rest = embedded(group.data);
        while let Some(&code) = rest.first() {
            let len = match code {
                FORMULA => number(rest, 1) as usize,
                _ => EMBEDDED.get(usize::from(code.wrapping_sub(0x80))).copied().unwrap_or(0),
            };
            let Some((this, after)) = rest.split_at_checked(len).filter(|_| len > 0) else { break };
            rest = after;
            match code {
                0x80 => {
                    let height = length(number(this, 2));
                    cell.height = if this[1] & 2 != 0 { RowHeight::Exactly(height) } else { RowHeight::Auto };
                    cell.is_heading = this[1] & 4 != 0;
                }
                0x84 => {
                    cell.attributes = (this[1] & 1 != 0).then(|| word(this, 4).unwrap_or(0));
                    cell.place = (this[1] & 2 != 0).then_some(this[2] & 7);
                    cell.align = match this[3] & 3 {
                        1 => VerticalAlign::Middle,
                        2 => VerticalAlign::Bottom,
                        _ => VerticalAlign::Top,
                    };
                }
                0x85 => {
                    cell.columns = usize::from(this[1] & !IS_BELOW).max(1);
                    cell.is_below = (this[1] | this[2]) & IS_BELOW != 0;
                    cell.has_more_rows = !cell.is_below && this[2] > 1;
                }
                0x86 => cell.fill = color(this, 1).map(Color::Rgb),
                0x87 => cell.ink = color(this, 1).map(ink),
                0x8b => cell.bare = this[1],
                _ => {}
            }
        }
        cell
    }
}

impl Parts<'_> {
    /// The packet with this number, if it is of this kind.
    pub(in crate::six) fn packet(&self, number: u16, kind: u8) -> Option<&Packet<'_>> {
        self.packets.get(usize::from(number).checked_sub(1)?).filter(|packet| packet.kind == kind)
    }
}
