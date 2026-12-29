//! The changes of Word 3, 4 and 5 for the Macintosh as those of Word 97, and what a page says of characters, which is no row of
//! changes there but a structure of its own.
//!
//! The codes come in the same order as in Word 6, which has more of them in between: those of paragraphs have the same number, and
//! those of characters, sections and tables a lower one. Numbers have their highest byte first.

use super::{long, word};
use crate::old::BANDS_CODE;
use crate::old::codes::put;

/// What the operand of a code is like, and what becomes of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// None; Word 97 has a byte there, which says nothing.
    Bare,
    /// One byte, the same in Word 97.
    Byte,
    /// One byte with a sign, which has two in Word 97.
    Wide,
    /// A number in two bytes.
    Word,
    /// The first cell that something is said of, and the one behind the last.
    CellsOnly,
    /// So many bytes that say nothing here.
    Skip(u8),
    /// Something with its length before it that says nothing here.
    SkipLong,
    /// The number of a style, in one byte.
    Style,
    /// The height of lines, to which Word 97 adds whether it counts in lines.
    LineHeight,
    /// Tab stops.
    Tabs,
    /// Tab stops, of which those that go have a second number on how near they are.
    NearTabs,
    /// To what the place of a frame counts.
    FramePlace,
    /// Which line stands around a paragraph in Word 3, and where.
    OldLine,
    OldLinePlace,
    /// A line, in two bytes.
    Line,
    Font,
    /// How far letters stand apart, in sixteenths of a point.
    Spacing,
    Color,
    /// The size, and how far text is raised.
    SizeAndPlace,
    /// The size with its length before it.
    LongSize,
    /// The cells of a row, with a length of two bytes.
    Cells,
    /// How dark the ground is, in hundredths of a percent; and that of each cell of a row.
    Shade,
    Shades,
    /// Lines of some cells.
    LinesOfCells,
    /// Two cells, and a width.
    CellsAndWidth,
}

use Form::{
    Bare, Byte, Cells, CellsAndWidth, CellsOnly, Color, Font, FramePlace, Line, LineHeight, LinesOfCells,
    LongSize, NearTabs, OldLine, OldLinePlace, Shade, Shades, SizeAndPlace, Skip, SkipLong, Spacing, Style,
    Tabs, Wide, Word,
};

/// The code of Word 97 that says nothing here. What has it is only passed over.
const NOTHING: u16 = 0;
/// Lines around a paragraph, from the one above on: at the left, below, at the right, between paragraphs, and beside them.
const LINES: u16 = 0x6424;
const SIZE: u16 = 0x4a43;
const RAISED: u16 = 0x4845;

/// The code of Word 97 for one of Word 4 and 5, and what its operand is like; none if it is not known.
fn known(code: u8) -> Option<(u16, Form)> {
    Some(match code {
        // Paragraphs.
        0x02 => (0x4600, Style),
        0x03 => (NOTHING, SkipLong),
        0x04 => (0x2602, Byte),
        0x05 => (0x2403, Byte),
        0x06..=0x09 => (0x2404 + u16::from(code - 0x06), Byte),
        0x0a => (NOTHING, OldLine),
        0x0b => (NOTHING, OldLinePlace),
        0x0e => (0x240c, Byte),
        0x0f => (0xc60d, Tabs),
        0x10 | 0x11 => (0x840e + u16::from(code - 0x10), Word),
        0x12 => (0x4610, Word),
        0x13 => (0x8411, Word),
        0x14 => (0x6412, LineHeight),
        0x15 | 0x16 => (0xa413 + u16::from(code - 0x15), Word),
        0x17 => (0xc615, NearTabs),
        0x18 | 0x19 => (0x2416 + u16::from(code - 0x18), Byte),
        0x1a..=0x1c => (0x8418 + u16::from(code - 0x1a), Word),
        0x1d => (0x261b, FramePlace),
        0x1e..=0x23 => (LINES + u16::from(code - 0x1e), Line),
        0x24 => (0x842f, Word),
        0x34 | 0x39 => (NOTHING, Skip(1)),
        0x38 => (0xc64d, Shade),
        // Characters.
        0x3a => (0x2a33, Bare),
        0x3b | 0x4b | 0x4d | 0x5e => (NOTHING, Skip(1)),
        0x3c..=0x43 => (0x0835 + u16::from(code - 0x3c), Byte),
        0x44 => (0x4a4f, Font),
        0x45 => (0x2a3e, Byte),
        0x46 => (SIZE, SizeAndPlace),
        0x47 => (0x8840, Spacing),
        0x48 => (NOTHING, Skip(2)),
        0x49 => (0x2a42, Color),
        0x4a => (SIZE, Wide),
        0x4c => (RAISED, Wide),
        0x4e | 0x50 | 0x53 => (NOTHING, SkipLong),
        0x4f => (SIZE, LongSize),
        // Sections.
        0x75 | 0x76 => (0x3009 + u16::from(code - 0x75), Byte),
        0x77 => (0x500b, Word),
        0x78 => (0x900c, Word),
        0x79 | 0x7a => (0x300d + u16::from(code - 0x79), Byte),
        0x7b | 0x7c => (0xb00f + u16::from(code - 0x7b), Word),
        0x7d..=0x80 => (0x3011 + u16::from(code - 0x7d), Byte),
        0x81 => (0x5015, Word),
        0x82 => (0x9016, Word),
        0x83 | 0x84 => (0xb017 + u16::from(code - 0x83), Word),
        0x85 => (0x3019, Byte),
        // Rows of tables.
        0x92 => (0x5400, Word),
        0x93 | 0x94 => (0x9601 + u16::from(code - 0x93), Word),
        0x98 => (0xd608, Cells),
        0x99 => (0x9407, Word),
        0x9a => (0xd612, Shades),
        0x9d | 0xa3 => (0xd620, LinesOfCells),
        0x9e => (0x7621, CellsAndWidth),
        0x9f => (0x5622, CellsOnly),
        0xa0 => (0x7623, CellsAndWidth),
        0xa1 | 0xa2 => (0x5624 + u16::from(code - 0xa1), CellsOnly),
        _ => return None,
    })
}

/// What a row of changes is said of. The codes of Word 3 for what is no paragraph are lower ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Of {
    /// Paragraphs, characters and tables.
    Text,
    Sections,
}

/// The code of Word 4 for one of Word 3.
fn of_word_3(code: u8, of: Of) -> Option<u8> {
    match of {
        Of::Text if code < 0x1c => Some(code),
        Of::Text => code.checked_add(0x1e).filter(|code| *code < 0x53),
        Of::Sections => code.checked_add(0x3f).filter(|code| (0x75..0x86).contains(code)),
    }
}

/// The number that a style has here for the one that the file has. Word's own count down from the last one there: the headings first.
pub(super) fn style(own: u8) -> u16 {
    match own {
        0 => 0,
        super::FIRST_KNOWN.. => 256 - u16::from(own),
        _ => super::KNOWN + u16::from(own),
    }
}

/// A line in two bytes: how wide it is, how wide the room beside it and the second line of a double one, in points; how far it stands
/// from the text, and whether it has a shadow. Word 97 has four bytes for it.
fn line(bits: u16) -> [u8; 4] {
    let (second, first) = (bits & 7, bits >> 6 & 7);
    let (kind, eighths) = match (first, second) {
        (0, _) => return [0; 4],
        (_, 1..) => (3, 8),
        (6, _) => (6, 8),
        // As thin as the printer can.
        (7, _) => (1, 2),
        (width, _) => (1, 8 * width),
    };
    [eighths as u8, kind, 0, (bits >> 9 & 31) as u8 | (bits >> 9 & 0x20) as u8]
}

/// A kind of tab stop, whose bits are the other way round in Word 97.
fn tab(byte: u8) -> u8 {
    byte >> 5 | (byte >> 2 & 7) << 3
}

/// A row of changes as Word 97 has them.
pub(super) struct Translator<'o> {
    pub(super) is_word_3: bool,
    /// Gives the place of a font by its number.
    pub(super) font: &'o mut dyn FnMut(u16) -> u16,
    pub(super) out: &'o mut Vec<u8>,
}

impl Translator<'_> {
    /// Puts a row of changes behind others. Whether all of it is known.
    pub(super) fn changes(&mut self, bytes: &[u8], of: Of) -> bool {
        // The line around a paragraph in Word 3: which, and where.
        let mut old_line = (0, None);
        let is_whole = self.each(bytes, of, &mut old_line);
        if let (kind, Some(place)) = old_line {
            self.old_line(kind, place);
        }
        is_whole
    }

    fn each(&mut self, bytes: &[u8], of: Of, old_line: &mut (u8, Option<u8>)) -> bool {
        let mut rest = bytes;
        while let [code, after @ ..] = rest {
            // A row can have a zero behind it, so that its length is even.
            if *code == 0 {
                return rest.iter().all(|&byte| byte == 0);
            }
            let code = if self.is_word_3 { of_word_3(*code, of) } else { Some(*code) };
            let Some((new, form)) = code.and_then(known) else { return false };
            let (from, len) = match form {
                Bare => (0, 0),
                Byte | Wide | Style | FramePlace | OldLine | OldLinePlace | Spacing | Color => (0, 1),
                Word | LineHeight | Line | Font | CellsOnly => (0, 2),
                SizeAndPlace => (0, 3),
                CellsAndWidth => (0, 4),
                LinesOfCells => (0, 5),
                Skip(len) => (0, usize::from(len)),
                Cells => (2, usize::from(word(after, 0).unwrap_or(0)).saturating_sub(1)),
                SkipLong | Tabs | NearTabs | LongSize | Shade | Shades => {
                    (1, after.first().copied().map_or(0, usize::from))
                }
            };
            let end = from + len;
            // Files that WriteNow wrote for Word 4 miss the last byte of tab stops.
            let filled;
            let operand = if form == Tabs && !after.is_empty() && end == after.len() + 1 {
                filled = [&after[from..], &[0]].concat();
                &filled[..]
            } else {
                let Some(operand) = after.get(from..end) else { return false };
                operand
            };
            rest = after.get(end..).unwrap_or_default();
            match form {
                OldLine => old_line.0 = operand[0],
                OldLinePlace => old_line.1 = Some(operand[0]),
                _ => self.one(new, form, operand),
            }
        }
        true
    }

    fn one(&mut self, new: u16, form: Form, operand: &[u8]) {
        let byte = operand.first().copied().unwrap_or(0);
        let number = word(operand, 0).unwrap_or(0);
        let out = &mut *self.out;
        match form {
            Bare => put(new, &[0], out),
            FramePlace => put(new, &[(byte >> 2 & 3) << 4 | (byte & 3) << 6], out),
            Byte => put(new, &[byte], out),
            Wide => put(new, &i16::from(byte as i8).to_le_bytes(), out),
            Word => put(new, &number.to_le_bytes(), out),
            CellsOnly => put(new, operand, out),
            Style => put(new, &style(byte).to_le_bytes(), out),
            LineHeight => put(new, &[number.to_le_bytes(), [0; 2]].concat(), out),
            Tabs => put_tabs(new, operand, 1, out),
            NearTabs => put_tabs(new, operand, 2, out),
            Line => put(new, &line(number), out),
            Font => {
                let font = (self.font)(number).to_le_bytes();
                (new..new + 3).for_each(|code| put(code, &font, self.out));
            }
            Spacing => put(new, &spacing(byte).to_le_bytes(), out),
            Color => put(new, &[color(byte)], out),
            SizeAndPlace => {
                if byte != 0 {
                    put(SIZE, &[byte, 0], out);
                }
                if operand[2] != 0x80 {
                    put(RAISED, &i16::from(operand[2] as i8).to_le_bytes(), out);
                }
            }
            LongSize => put(new, &number.to_le_bytes(), out),
            CellsAndWidth => {
                let width = word(operand, 2).unwrap_or(0).to_le_bytes();
                put(new, &[operand[0], operand[1], width[0], width[1]], out);
            }
            LinesOfCells => {
                let mut all = operand[..3].to_vec();
                all.extend(line(word(operand, 3).unwrap_or(0)));
                put(new, &all, out);
            }
            Cells => put_cells(new, operand, out),
            Shade => put(new, &shade(number), out),
            Shades => {
                // Word 97 has them in stretches of so many cells.
                const STRETCH: usize = 22;
                for (cells, code) in operand.chunks(2 * STRETCH).zip([new, 0xd616, 0xd60c]) {
                    let all = cells.as_chunks::<2>().0.iter().map(|cell| shade(u16::from_be_bytes(*cell)));
                    put(code, all.collect::<Vec<_>>().as_flattened(), out);
                }
            }
            Skip(_) | SkipLong | OldLine | OldLinePlace => {}
        }
    }

    /// Word 3 has one kind of line for a paragraph, and a number for where it is.
    fn old_line(&mut self, kind: u8, place: u8) {
        let own = match kind {
            1 => [16, 1, 0, 0],
            2 => [8, 3, 0, 0],
            3 => [8, 1, 0, 0x20],
            _ => [8, 1, 0, 0],
        };
        for (which, bits) in [1, 4, 2, 8, 0, 16].into_iter().enumerate() {
            if place & bits != 0 {
                put(LINES + which as u16, &own, self.out);
            }
        }
    }

    /// What a page or a style says of characters: first a bit for each thing that is so or not, then bits for which of the rest is said,
    /// and that. Its end is missing where it is zero. A thing that is so in the style is not so with the bit.
    pub(super) fn look(&mut self, bytes: &[u8], picture: Option<u32>) {
        const OPPOSITE: u8 = 0x81;
        let mut all = [0; 12];
        for (to, from) in all.iter_mut().zip(bytes) {
            *to = *from;
        }
        for k in 0..8 {
            if all[0] & 0x80 >> k != 0 {
                put(0x0835 + k, &[OPPOSITE], self.out);
            }
        }
        let says = |bit: u8| all[1] & bit != 0;
        if says(0x10) {
            self.one(0x4a4f, Font, &all[2..4]);
        }
        if says(0x08) && all[4] != 0 {
            put(SIZE, &[all[4], 0], self.out);
        }
        if says(0x04) {
            put(0x2a3e, &[all[7] >> 1 & 7], self.out);
        }
        if says(0x02) {
            self.one(RAISED, Wide, &all[5..6]);
        }
        if says(0x01) {
            self.one(0x8840, Spacing, &all[6..7]);
        }
        if says(0x20) {
            put(0x2a42, &[color(all[7] >> 4)], self.out);
        }
        if says(0x40) {
            match picture {
                Some(at) => put(0x6a03, &at.to_le_bytes(), self.out),
                None => put(0x0855, &[1], self.out),
            }
        }
    }
}

/// Where the picture is that a character stands for, by what is said of that.
pub(super) fn picture_at(look: &[u8]) -> Option<u32> {
    let mut all = [0; 12];
    for (to, from) in all.iter_mut().zip(look) {
        *to = *from;
    }
    // The first byte of the four is something else.
    (all[1] & 0x40 != 0).then(|| long(&all, 8).unwrap_or(0) & 0xff_ffff).filter(|at| *at > 0)
}

/// Sixteenths of a point as twips.
fn spacing(byte: u8) -> i16 {
    let sixteenths = i16::from(byte as i8);
    sixteenths * 5 / 4
}

/// The number that Word 97 has for a colour: one more, for its first one is for text that has none.
fn color(number: u8) -> u8 {
    if matches!(number, 1..=7) { number + 1 } else { 0 }
}

/// Says that a section has one header, for all its pages.
pub(super) fn put_bands(out: &mut Vec<u8>) {
    put(BANDS_CODE, &[2], out);
}

/// A ground as Word 97 has it: a colour on another one, and how much of it.
fn shade(hundredths: u16) -> [u8; 10] {
    const WHOLE: u32 = 10_000;
    const NONE: [u8; 4] = [0, 0, 0, 0xff];
    let light = 255 - (u32::from(hundredths).min(WHOLE) * 255 + WHOLE / 2) / WHOLE;
    let ground = if hundredths == 0 { NONE } else { [light as u8, light as u8, light as u8, 0] };
    let mut all = [0; 10];
    all[..4].copy_from_slice(&NONE);
    all[4..8].copy_from_slice(&ground);
    all
}

/// Tab stops that go, each with so many numbers, and those that come.
fn put_tabs(new: u16, operand: &[u8], numbers: usize, out: &mut Vec<u8>) {
    let mut all = operand.to_vec();
    let turn = |all: &mut [u8]| all.as_chunks_mut::<2>().0.iter_mut().for_each(|pair| pair.swap(0, 1));
    let gone = usize::from(operand.first().copied().unwrap_or(0)) * 2 * numbers;
    let Some(&come) = operand.get(1 + gone) else { return };
    let kinds = 2 + gone + 2 * usize::from(come);
    if kinds + usize::from(come) > all.len() {
        return;
    }
    turn(&mut all[1..1 + gone]);
    turn(&mut all[2 + gone..kinds]);
    all[kinds..].iter_mut().for_each(|kind| *kind = tab(*kind));
    put(new, &all, out);
}

fn put_cells(new: u16, operand: &[u8], out: &mut Vec<u8>) {
    let count = usize::from(operand.first().copied().unwrap_or(0));
    let edges = (1 + 2 * (count + 1)).min(operand.len());
    let mut all = operand[..edges].to_vec();
    if let Some(edges) = all.get_mut(1..) {
        edges.as_chunks_mut::<2>().0.iter_mut().for_each(|pair| pair.swap(0, 1));
    }
    for cell in operand[edges..].as_chunks::<10>().0.iter().take(count) {
        // Whether it is the first of some that are one, or goes on with that.
        all.extend([cell[0] >> 7 | cell[0] >> 5 & 2, 0, 0, 0]);
        all.extend((0..4).flat_map(|k| line(word(cell, 2 + 2 * k).unwrap_or(0))));
    }
    put(new, &all, out);
}
