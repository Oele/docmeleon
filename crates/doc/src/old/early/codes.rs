//! The changes of early versions as those of Word 97, and what a page says of characters, which is no row of changes there but a
//! structure of its own.
//!
//! The codes come in the same order as in Word 6, which has more of them in between: those of paragraphs have the same number, and
//! those of characters, sections and tables a lower one. Word 3 for the Macintosh has other numbers for them.

use crate::fib::Kind;
use crate::old::BANDS_CODE;
use crate::old::codes::{line as line_of_word_6, put};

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
    /// A line, in two bytes; the same as Word 6 has it; and six of these.
    Line,
    NewLine,
    NewLines,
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
    /// So many bytes, which are the same in Word 97; and any number of them, with their length before them.
    Same(u8),
    SameLong,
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
    LongSize, NearTabs, NewLine, NewLines, OldLine, OldLinePlace, Same, SameLong, Shade, Shades,
    SizeAndPlace, Skip, SkipLong, Spacing, Style, Tabs, Wide, Word,
};

/// The code of Word 97 that says nothing here. What has it is only passed over.
const NOTHING: u16 = 0;
/// Lines around a paragraph, from the one above on: at the left, below, at the right, between paragraphs, and beside them.
const LINES: u16 = 0x6424;
const SIZE: u16 = 0x4a43;
const RAISED: u16 = 0x4845;

/// The code of Word 97 for one of Word 1 and 2 for Windows, and what its operand is like; none if it is not known. Most are those that
/// the Macintosh has too.
fn known_in_windows(kind: Kind, code: u8) -> Option<(u16, Form)> {
    Some(match code {
        0x1d => (0x261b, Same(1)),
        0x34 | 0x38 | 0x39 => return None,
        0x5f => (NOTHING, SkipLong),
        0x73 | 0x74 => (NOTHING, Skip(2)),
        0x86 => (0x301a, Byte),
        0x87 | 0x88 => (0x501b + u16::from(code - 0x87), Word),
        0x89 => (0x301d, Byte),
        0x8b..=0x8e => (0xb01f + u16::from(code - 0x8b), Word),
        0x8f | 0x90 => (0x9023 + u16::from(code - 0x8f), Word),
        0x91 => (0xb025, Word),
        0x95 | 0x96 => (0x3403 + u16::from(code - 0x95), Byte),
        _ if kind == Kind::Windows1 => return known(code),
        // What came with Word 2.
        0x25 => (0x2423, Byte),
        0x26..=0x2b => (LINES + u16::from(code - 0x26), NewLine),
        0x2d => (0x442b, Word),
        0x2e => (NOTHING, Skip(1)),
        0x2f => (0x442d, Word),
        0x30 | 0x31 => (0x842e + u16::from(code - 0x30), Word),
        0x97 => (0xd605, NewLines),
        0x98 => return None,
        0x9a => (0xd608, Cells),
        0x9b => (0xd609, SameLong),
        0x9c => (0x740a, Same(4)),
        _ => return known(code),
    })
}

/// The code of Word 97 for one of Word 4 and 5 for the Macintosh, and what its operand is like; none if it is not known.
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

/// The number that a style has here for the one that the file has. Word's own count down from the last one there: the headings first,
/// as they are in Word 97 too. In Windows there is another one before these.
pub(super) fn style(kind: Kind, own: u8) -> u16 {
    const HEADINGS: u16 = 9;
    match own {
        0 => 0,
        255 if !kind.is_of_mac() => HEADINGS + 1,
        246..255 if !kind.is_of_mac() => 255 - u16::from(own),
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

/// A kind of tab stop of the Macintosh, whose bits are the other way round in Word 97.
fn tab(byte: u8) -> u8 {
    byte >> 5 | (byte >> 2 & 7) << 3
}

/// A row of changes as Word 97 has them.
pub(super) struct Translator<'o> {
    pub(super) kind: Kind,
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
            let known = match self.kind {
                Kind::Mac3 => of_word_3(*code, of).and_then(known),
                Kind::Mac => known(*code),
                kind => known_in_windows(kind, *code),
            };
            let Some((new, form)) = known else { return false };
            let (from, len) = match form {
                Bare => (0, 0),
                Byte | Wide | Style | FramePlace | OldLine | OldLinePlace | Spacing | Color => (0, 1),
                Word | LineHeight | Line | NewLine | Font | CellsOnly => (0, 2),
                SizeAndPlace => (0, 3),
                CellsAndWidth => (0, 4),
                LinesOfCells => (0, 5),
                NewLines => (0, 12),
                Skip(len) | Same(len) => (0, usize::from(len)),
                Cells => (2, usize::from(self.kind.word(after, 0).unwrap_or(0)).saturating_sub(1)),
                SkipLong | SameLong | Tabs | NearTabs | LongSize | Shade | Shades => {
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
        let kind = self.kind;
        let word = |at: usize| kind.word(operand, at).unwrap_or(0);
        let number = word(0);
        let out = &mut *self.out;
        match form {
            Bare => put(new, &[0], out),
            FramePlace => put(new, &[(byte >> 2 & 3) << 4 | (byte & 3) << 6], out),
            Byte => put(new, &[byte], out),
            Wide => put(new, &i16::from(byte as i8).to_le_bytes(), out),
            Word => put(new, &number.to_le_bytes(), out),
            CellsOnly | Same(_) | SameLong => put(new, operand, out),
            Style => put(new, &style(kind, byte).to_le_bytes(), out),
            LineHeight => put(new, &[number.to_le_bytes(), [0; 2]].concat(), out),
            Tabs => put_tabs(kind, new, operand, 1, out),
            NearTabs => put_tabs(kind, new, operand, 2, out),
            Line => put(new, &line(number), out),
            NewLine => put(new, &line_of_word_6(number), out),
            NewLines => {
                let lines: Vec<u8> = (0..6).flat_map(|k| line_of_word_6(word(2 * k))).collect();
                put(new, &lines, out);
            }
            Font => {
                let font = (self.font)(number).to_le_bytes();
                (new..new + 3).for_each(|code| put(code, &font, self.out));
            }
            Spacing => put(new, &spacing(kind, byte).to_le_bytes(), out),
            Color => put(new, &[color(kind, byte)], out),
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
                let width = word(2).to_le_bytes();
                put(new, &[operand[0], operand[1], width[0], width[1]], out);
            }
            LinesOfCells => {
                let mut all = operand[..3].to_vec();
                all.extend(line_of_cell(kind, word(3)));
                put(new, &all, out);
            }
            Cells => put_cells(kind, new, operand, out),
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
        let look = Look::of(self.kind, bytes);
        for (k, _) in (0..8).zip(look.is).filter(|(_, is)| *is) {
            put(0x0835 + k, &[OPPOSITE], self.out);
        }
        // What was taken out, and what came in, while changes were kept.
        for (code, _) in [0x0800, 0x0801].into_iter().zip(look.is_revised).filter(|(_, is)| *is) {
            put(code, &[1], self.out);
        }
        if let Some(font) = look.font {
            let font = (self.font)(font).to_le_bytes();
            (0x4a4f..0x4a52).for_each(|code| put(code, &font, self.out));
        }
        if let Some(size) = look.size.filter(|size| *size != 0) {
            put(SIZE, &[size, 0], self.out);
        }
        if let Some(line) = look.line {
            put(0x2a3e, &[line], self.out);
        }
        if let Some(raised) = look.raised {
            put(RAISED, &raised.to_le_bytes(), self.out);
        }
        if let Some(room) = look.spacing {
            put(0x8840, &spacing(self.kind, room).to_le_bytes(), self.out);
        }
        if let Some(number) = look.color {
            put(0x2a42, &[color(self.kind, number)], self.out);
        }
        if let Some(language) = look.language {
            put(0x486d, &language.to_le_bytes(), self.out);
        }
        if look.is_special {
            match picture {
                Some(at) => put(0x6a03, &at.to_le_bytes(), self.out),
                None => put(0x0855, &[1], self.out),
            }
        }
    }
}

/// What a page or a style says of characters. What it does not say is none.
#[derive(Debug, Default)]
struct Look {
    /// Bold, italic, struck through, outlined, with a shadow, in small capitals, in capitals, hidden: whether each is the other way
    /// round as in the style.
    is: [bool; 8],
    /// Whether it was taken out, and whether it came in.
    is_revised: [bool; 2],
    /// The character stands for something else.
    is_special: bool,
    font: Option<u16>,
    /// In half points.
    size: Option<u8>,
    /// The kind of line below.
    line: Option<u8>,
    /// How far it is raised, in half points.
    raised: Option<i16>,
    spacing: Option<u8>,
    color: Option<u8>,
    language: Option<u16>,
    /// Where the picture is that the character stands for.
    picture: u32,
}

impl Look {
    fn of(kind: Kind, bytes: &[u8]) -> Look {
        let mut all = [0; 18];
        for (to, from) in all.iter_mut().zip(bytes) {
            *to = *from;
        }
        let word = |at: usize| kind.word(&all, at).unwrap_or(0);
        // The first byte of the four is something else.
        let picture = |at: usize| kind.long(&all, at).unwrap_or(0) & 0xff_ffff;
        let raised = |byte: u8| i16::from(byte as i8);
        if kind.is_of_mac() {
            let says = |bit: u8| all[1] & bit != 0;
            return Look {
                is: std::array::from_fn(|k| all[0] & 0x80 >> k != 0),
                is_revised: [false; 2],
                is_special: says(0x40),
                font: says(0x10).then(|| word(2)),
                size: says(0x08).then_some(all[4]),
                line: says(0x04).then_some(all[7] >> 1 & 7),
                raised: says(0x02).then(|| raised(all[5])),
                spacing: says(0x01).then_some(all[6]),
                color: says(0x20).then_some(all[7] >> 4),
                language: None,
                picture: picture(8),
            };
        }
        let is = |bit: u8| all[0] & bit != 0;
        // Text that was taken out is struck through in Word 1, and nothing tells the two apart.
        let is_2 = kind == Kind::Windows2;
        let is_struck = if is_2 { all[1] & 4 != 0 } else { is(0x04) };
        let own = Look {
            is: [is(0x01), is(0x02), is_struck, is(0x08), false, is(0x20), is(0x40), is(0x80)],
            is_revised: [is_2 && is(0x04), all[1] & 1 != 0],
            is_special: all[1] & 2 != 0,
            ..Look::default()
        };
        if !is_2 {
            let says = |bit: u8| all[1] & bit != 0;
            return Look {
                font: says(0x08).then(|| word(2)),
                size: says(0x10).then_some(all[4]),
                line: says(0x20).then_some(all[7] >> 4 & 7),
                raised: says(0x40).then(|| raised(all[5])),
                spacing: says(0x80).then_some(all[6]),
                color: says(0x04).then_some(all[7] & 15),
                picture: picture(8),
                ..own
            };
        }
        let says = |bit: u8| all[2] & bit != 0;
        Look {
            font: says(0x02).then(|| word(4)),
            size: says(0x04).then_some(all[6]),
            line: says(0x08).then_some(all[9] >> 5),
            raised: says(0x10).then(|| raised(all[10])),
            spacing: says(0x20).then_some(all[8]),
            color: says(0x01).then_some(all[9] & 31),
            language: says(0x40).then(|| word(12)),
            picture: picture(14),
            ..own
        }
    }
}

/// Where the picture is that a character stands for, by what is said of that.
pub(super) fn picture_at(kind: Kind, look: &[u8]) -> Option<u32> {
    let look = Look::of(kind, look);
    Some(look.picture).filter(|at| look.is_special && *at > 0)
}

/// How far letters stand apart, in twips: on the Macintosh it is said in sixteenths of a point, and in Windows in quarters, in six bits,
/// of which those from 57 on are less than none.
fn spacing(kind: Kind, byte: u8) -> i16 {
    if kind.is_of_mac() {
        return i16::from(byte as i8) * 5 / 4;
    }
    let quarters = i16::from(byte & 63);
    5 * if quarters >= 57 { quarters - 64 } else { quarters }
}

/// The number that Word 97 has for a colour. On the Macintosh it is one more, for its first one is for text that has none.
fn color(kind: Kind, number: u8) -> u8 {
    match number {
        1..=7 if kind.is_of_mac() => number + 1,
        1..=16 if !kind.is_of_mac() => number,
        _ => 0,
    }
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
fn put_tabs(kind: Kind, new: u16, operand: &[u8], numbers: usize, out: &mut Vec<u8>) {
    let mut all = operand.to_vec();
    let turn = |all: &mut [u8]| all.as_chunks_mut::<2>().0.iter_mut().for_each(|pair| pair.swap(0, 1));
    let gone = usize::from(operand.first().copied().unwrap_or(0)) * 2 * numbers;
    let Some(&come) = operand.get(1 + gone) else { return };
    let kinds = 2 + gone + 2 * usize::from(come);
    if kinds + usize::from(come) > all.len() {
        return;
    }
    if kind.is_of_mac() {
        turn(&mut all[1..1 + gone]);
        turn(&mut all[2 + gone..kinds]);
        all[kinds..].iter_mut().for_each(|kind| *kind = tab(*kind));
    }
    put(new, &all, out);
}

/// The line of a cell.
fn line_of_cell(kind: Kind, bits: u16) -> [u8; 4] {
    if kind == Kind::Windows2 { line_of_word_6(bits) } else { line(bits) }
}

fn put_cells(kind: Kind, new: u16, operand: &[u8], out: &mut Vec<u8>) {
    const CELL: usize = 10;
    let count = usize::from(operand.first().copied().unwrap_or(0));
    let edges = (1 + 2 * (count + 1)).min(operand.len());
    let mut all = operand[..1.min(edges)].to_vec();
    for at in (1..edges).step_by(2) {
        all.extend(kind.word(&operand[..edges], at).unwrap_or(0).to_le_bytes());
    }
    // The end of the last one is missing where it is zero.
    for cell in operand[edges..].chunks(CELL).take(count) {
        let mut own = [0; CELL];
        own[..cell.len()].copy_from_slice(cell);
        // Whether it is the first of some that are one, or goes on with that.
        let joined = if kind.is_of_mac() { own[0] >> 7 | own[0] >> 5 & 2 } else { own[0] & 3 };
        all.extend([joined, 0, 0, 0]);
        all.extend((0..4).flat_map(|k| line_of_cell(kind, kind.word(&own, 2 + 2 * k).unwrap_or(0))));
    }
    put(new, &all, out);
}
