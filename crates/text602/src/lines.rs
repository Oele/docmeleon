//! What stands on a line of text, each letter with its look.

use docmeleon_core::{How, Losses, Place, What};

use crate::file::{Command, HARD_SPACE};
use crate::letters::Set;

/// The codes between letters. Each starts a look, and ends it where it comes again, on that line or a later one.
pub(crate) const ELITE: u32 = 1 << 0x01;
pub(crate) const BOLD: u32 = 1 << 0x02;
pub(crate) const CONDENSED: u32 = 1 << 0x03;
pub(crate) const ITALIC: u32 = 1 << 0x04;
pub(crate) const WIDE: u32 = 1 << 0x0f;
pub(crate) const TALL: u32 = 1 << 0x10;
pub(crate) const UNDERLINE: u32 = 1 << 0x13;
pub(crate) const SUPER: u32 = 1 << 0x14;
pub(crate) const SUB: u32 = 1 << 0x16;
pub(crate) const BIG: u32 = 1 << 0x1d;
/// Looks that a printer has beyond these, such as outlines or shadows: which they are, the file does not say.
pub(crate) const OWN: u32 = 1 << 0x15 | 1 << 0x17 | 1 << 0x18;
const LOOKS: u32 = OWN | ELITE | BOLD | CONDENSED | ITALIC | WIDE | TALL | UNDERLINE | SUPER | SUB | BIG;

/// Parts the lines of a header.
const NEW_LINE: u8 = 0x0b;
/// Parts a word at the end of a line that the program ended. Elsewhere it is a letter.
const HYPHEN: u8 = 0xad;

fn is_look(byte: u8) -> bool {
    byte < 0x20 && LOOKS & 1 << byte != 0
}

/// A letter with its look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    /// The letter; a tab is one too.
    pub(crate) letter: char,
    pub(crate) look: u32,
}

impl Cell {
    /// A space of which nothing is seen.
    fn is_white(self) -> bool {
        matches!(self.letter, ' ' | '\u{a0}') && self.look & UNDERLINE == 0
    }

    /// How many hundredths of a usual letter it is wide.
    fn width(self) -> u32 {
        let pitch = match self.look {
            look if look & CONDENSED != 0 => 59,
            look if look & ELITE != 0 => 83,
            _ => 100,
        };
        if self.look & (WIDE | BIG) == 0 { pitch } else { 2 * pitch }
    }
}

/// A line of text.
#[derive(Clone, Debug, Default)]
pub(crate) struct TextLine {
    /// Where its text begins.
    pub(crate) start: u32,
    /// What is on it from there, up to the last that is seen.
    pub(crate) cells: Vec<Cell>,
    /// The program ended it.
    pub(crate) is_soft: bool,
    /// And parted a word there.
    pub(crate) is_parted: bool,
}

/// How letters are read.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Letters {
    pub(crate) set: Set,
    /// The look of the last one, which holds up to the code that ends it.
    pub(crate) look: u32,
}

impl Letters {
    /// The command in a line. The codes before it count as well.
    pub(crate) fn command<'a>(&mut self, line: &'a [u8]) -> Option<Command<'a>> {
        let codes = line.iter().take_while(|&&byte| is_look(byte)).count();
        let command = Command::of(&line[codes..])?;
        for &code in &line[..codes] {
            self.look ^= 1 << code;
        }
        Some(command)
    }

    /// Reads a line, which is so many bytes into the file.
    pub(crate) fn line(
        &mut self,
        bytes: &[u8],
        is_soft: bool,
        place: usize,
        losses: &mut Losses,
    ) -> TextLine {
        let mut line = TextLine { is_soft, ..TextLine::default() };
        // Codes can stand on both sides of the hyphen.
        let last = |bytes: &[u8]| bytes.iter().rposition(|&byte| !is_look(byte));
        let hyphen = last(bytes).filter(|&at| {
            is_soft && bytes[at] == HYPHEN && last(&bytes[..at]).is_some_and(|before| bytes[before] > b' ')
        });
        line.is_parted = hyphen.is_some();
        for (at, &byte) in bytes.iter().enumerate() {
            if hyphen == Some(at) {
                continue;
            }
            let letter = match byte {
                b'\t' => '\t',
                _ if is_look(byte) => {
                    self.look ^= 1 << byte;
                    continue;
                }
                // What a PC shows for bytes that are no code of the program.
                0x07 => '•',
                0x1e => '▲',
                0x1f => '▼',
                0..0x20 | 0x7f => {
                    losses.add(What::Character, How::Dropped, Place::Byte((place + at) as u64));
                    continue;
                }
                HARD_SPACE => '\u{a0}',
                _ => self.set.character(byte),
            };
            let cell = Cell { letter, look: self.look };
            if line.cells.is_empty() && cell.is_white() {
                line.start += 1;
            } else {
                line.cells.push(cell);
            }
        }
        while line.cells.pop_if(|last| last.is_white()).is_some() {}
        if line.cells.is_empty() {
            line.start = 0;
        }
        line
    }

    /// The lines of a header or a footer.
    pub(crate) fn band(&mut self, bytes: &[u8], place: usize, losses: &mut Losses) -> Vec<TextLine> {
        bytes.split(|&byte| byte == NEW_LINE).map(|line| self.line(line, false, place, losses)).collect()
    }
}

impl TextLine {
    pub(crate) fn is_blank(&self) -> bool {
        self.cells.is_empty()
    }

    /// The column after its last letter, as the program counts: each letter is one.
    pub(crate) fn end(&self) -> u32 {
        self.start + self.cells.len() as u32 + u32::from(self.is_parted)
    }

    /// How many usual letters it is wide on paper, rounded up.
    pub(crate) fn width(&self) -> u32 {
        self.start + self.cells.iter().map(|cell| cell.width()).sum::<u32>().div_ceil(100)
    }

    /// Whether its letters are in columns: then the writer placed them, and no line goes on in the next.
    fn is_in_columns(&self) -> bool {
        /// So many spaces are not put in to fill a line.
        const GAP: usize = 5;
        let is_drawn = |cell: &Cell| matches!(cell.letter, '\u{2500}'..='\u{259f}');
        self.cells.windows(GAP).any(|gap| gap.iter().all(|cell| cell.is_white()))
            || self.cells.first().is_some_and(is_drawn)
            || self.cells.last().is_some_and(is_drawn)
    }

    /// Whether the paragraph of this line goes on in the next. `is_first` says whether it begins with this one, and `right` which is
    /// the last column.
    pub(crate) fn goes_on(&self, next: &TextLine, is_first: bool, right: u32) -> bool {
        if !self.is_soft || self.is_blank() || next.is_blank() {
            return false;
        }
        if self.is_parted {
            return true;
        }
        // An item of a list begins on a line of its own.
        let is_item = |cells: &[Cell]| matches!(cells, [mark, space, ..] if !mark.letter.is_alphanumeric() && space.is_white());
        let word = next.cells.iter().take_while(|cell| !cell.is_white()).count() as u32;
        let is_full = self.end() + 1 + word > right;
        // A line that somebody made shorter later on.
        let is_long = self.end() * 5 >= right * 3 && !is_item(&next.cells);
        (is_first || self.start == next.start) && (is_full || is_long) && !self.is_in_columns()
    }

    /// Whether spaces between its words were doubled to fill it.
    pub(crate) fn has_doubled(&self) -> bool {
        self.cells.windows(2).any(|two| two.iter().all(|cell| cell.letter == ' '))
    }
}
