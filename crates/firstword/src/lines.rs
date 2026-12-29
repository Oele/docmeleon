//! What stands on a line of text, each thing with the column where it is.

use docmeleon_core::{How, Losses, Place, What};

use crate::file::number;
use crate::letters::character;

/// Codes in a text.
const KEEP: u8 = 0x0b;
const NEW_PAGE: u8 = 0x0c;
const NOTE: u8 = 0x18;
const HYPHEN: u8 = 0x19;
const LOOK: u8 = 0x1b;
const STRETCH: u8 = 0x1c;
const INDENT: u8 = 0x1d;
const SPACE: u8 = 0x1e;

/// How letters look, as the bits after 1B.
pub(crate) const BOLD: u8 = 0x01;
pub(crate) const LIGHT: u8 = 0x02;
pub(crate) const ITALIC: u8 = 0x04;
pub(crate) const UNDERLINE: u8 = 0x08;
pub(crate) const SUPER: u8 = 0x10;
pub(crate) const SUB: u8 = 0x20;
const LOOKS: u8 = 0x3f;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Letter(char),
    /// A space that is as wide as a letter and where no line ends.
    Fixed,
    /// A space between words. Those that fill a line are part of it.
    Space,
    /// Goes on at a tab stop.
    Tab,
    /// Parts a word at the end of a line.
    Hyphen,
    /// The number of a footnote.
    Note(u32),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Cell {
    pub(crate) item: Item,
    pub(crate) from: u32,
    pub(crate) to: u32,
    pub(crate) look: u8,
}

impl Cell {
    fn is_white(&self) -> bool {
        matches!(self.item, Item::Fixed | Item::Space | Item::Tab)
    }

    /// Whether there is something on the paper.
    fn is_seen(&self) -> bool {
        !self.is_white() || self.look & UNDERLINE != 0
    }
}

/// A line of text.
#[derive(Clone, Debug, Default)]
pub(crate) struct TextLine {
    /// What is on it, up to the last that is seen.
    pub(crate) cells: Vec<Cell>,
    /// A new page starts with it.
    pub(crate) starts_page: bool,
    /// It stays on one page with the lines after it, so many in all.
    pub(crate) keep: usize,
    /// And with the next one.
    pub(crate) is_tied: bool,
    /// How many lines it takes with those that the program put below it.
    pub(crate) spacing: u8,
    /// It ends with a space, as one does that goes on in the next.
    pub(crate) is_soft: bool,
    /// Spaces were made wider to fill it.
    pub(crate) is_stretched: bool,
}

/// How a text is read.
pub(crate) struct Letters<'a> {
    pub(crate) is_acorn: bool,
    /// The look of the last letter: it holds for the lines after it as well.
    pub(crate) look: u8,
    pub(crate) losses: &'a mut Losses,
}

impl Letters<'_> {
    /// Reads a line, which is so many bytes into the file.
    pub(crate) fn line(&mut self, bytes: &[u8], place: usize) -> TextLine {
        let mut line = TextLine { spacing: 1, ..TextLine::default() };
        let mut column = 0;
        let mut at = 0;
        while let Some(&byte) = bytes.get(at) {
            let rest = &bytes[at + 1..];
            let here = Place::Byte((place + at) as u64);
            at += 1;
            let item = match byte {
                KEEP => {
                    at += 1;
                    // What is below 80 is 10 more than it means; what is above it is so much less than 100. The page
                    // ended here then.
                    line.keep = match rest.first() {
                        Some(&lines @ 0x80..) => 0x100 - usize::from(lines),
                        lines => usize::from(lines.map_or(0, |lines| lines.saturating_sub(0x10))),
                    };
                    continue;
                }
                NEW_PAGE => {
                    line.starts_page = true;
                    continue;
                }
                LOOK => {
                    at += 1;
                    match rest.first() {
                        Some(&look @ 0x80..) => self.look = look & LOOKS,
                        // Written for a printer.
                        _ => self.losses.add(What::Unknown, How::Dropped, here),
                    }
                    continue;
                }
                STRETCH => {
                    if let Some(last) = line.cells.last_mut() {
                        column += 1;
                        last.to = column;
                        line.is_stretched |= last.item == Item::Space;
                        continue;
                    }
                    Item::Tab
                }
                NOTE => {
                    // How many lines the note takes, and its number.
                    let mark = rest.iter().take(12).position(|&byte| byte == NOTE).map(|end| &rest[..end]);
                    let comma =
                        mark.and_then(|mark| Some(mark.split_at(mark.iter().position(|&b| b == b',')?)));
                    match comma.and_then(|(lines, id)| Some((number(lines)?, number(&id[1..])?))) {
                        Some((_, number)) => {
                            at += mark.map_or(0, |mark| mark.len() + 1);
                            Item::Note(number)
                        }
                        None => {
                            self.losses.add(What::Character, How::Dropped, here);
                            continue;
                        }
                    }
                }
                HYPHEN => Item::Hyphen,
                0 => {
                    if at < 2 || bytes[at - 2] != 0 {
                        self.losses.add(What::Damage, How::Dropped, here);
                    }
                    continue;
                }
                b'\t' | INDENT => Item::Tab,
                SPACE => Item::Space,
                b' ' => Item::Fixed,
                _ => match character(byte, self.is_acorn) {
                    Some(letter) => Item::Letter(letter),
                    None => {
                        self.losses.add(What::Character, How::Dropped, here);
                        continue;
                    }
                },
            };
            line.cells.push(Cell { item, from: column, to: column + 1, look: self.look });
            column += 1;
        }
        line.is_soft = line.cells.pop_if(|last| last.item == Item::Space).is_some();
        while line.cells.pop_if(|last| !last.is_seen()).is_some() {}
        line
    }
}

impl TextLine {
    pub(crate) fn is_blank(&self) -> bool {
        self.cells.is_empty()
    }

    /// Whether the program put this below a line whose text is set wider.
    pub(crate) fn is_between(bytes: &[u8]) -> bool {
        bytes == [INDENT, STRETCH]
    }

    /// Where its text begins, and which thing that is.
    pub(crate) fn start(&self) -> (u32, usize) {
        let at = self.cells.iter().position(|cell| !cell.is_white()).unwrap_or(0);
        (self.cells.get(at).map_or(0, |cell| cell.from), at)
    }

    /// Where its text ends.
    pub(crate) fn end(&self) -> u32 {
        self.cells.last().map_or(0, |cell| cell.to)
    }

    /// Where the indents at its start end, and how many there are.
    pub(crate) fn indent(&self) -> (u32, usize) {
        let count = self.cells.iter().take_while(|cell| cell.item == Item::Tab).count();
        (count.checked_sub(1).map_or(0, |last| self.cells[last].to), count)
    }

    /// Where its text begins if the spaces before it are not made wider.
    pub(crate) fn natural_start(&self) -> u32 {
        let before = &self.cells[..self.start().1];
        let last = before.iter().rposition(|cell| cell.item == Item::Tab);
        last.map_or(0, |last| before[last].to) + (before.len() - last.map_or(0, |last| last + 1)) as u32
    }

    /// Whether this one was filled as far as its text goes on.
    pub(crate) fn is_filled(&self) -> bool {
        self.is_soft && self.is_stretched
    }

    /// Whether the program parted a word at its end.
    pub(crate) fn is_parted(&self) -> bool {
        matches!(self.cells.last(), Some(Cell { item: Item::Hyphen, .. }))
    }

    /// Whether this one may go on in the next.
    pub(crate) fn may_go_on(&self) -> bool {
        self.is_soft || self.ends_in_word()
    }

    /// Whether the next line goes on without a space.
    pub(crate) fn ends_in_word(&self) -> bool {
        match *self.cells.as_slice() {
            _ if self.is_parted() => true,
            [.., Cell { item: Item::Letter(before), .. }, Cell { item: Item::Letter('-'), .. }] => {
                !self.is_soft && before.is_alphanumeric()
            }
            _ => false,
        }
    }

    /// Whether the paragraph of this line goes on in the next. `is_first` says whether it begins with this one, `width` how
    /// many letters go on a line, and `longest` how many the longest of the lines near it has.
    pub(crate) fn goes_on(&self, next: &TextLine, is_first: bool, width: u32, longest: u32) -> bool {
        let (start, at) = next.start();
        // The program sets the lines after the first below each other, with indents. Some people did it with spaces.
        let is_below = start == self.start().0;
        if !self.may_go_on() || !(is_below || is_first && at == next.indent().1) {
            return false;
        }
        if self.is_parted() {
            return true;
        }
        // A text that comes from elsewhere has the other kind of spaces, and ends of lines that stay.
        let count = |item: Item| self.cells[self.start().1..].iter().filter(|cell| cell.item == item).count();
        if !self.is_soft && count(Item::Space) <= count(Item::Fixed) {
            return false;
        }
        // The first word of the next line had no room on this one.
        let word = next.cells[at..].iter().take_while(|cell| !cell.is_white());
        let hyphen = word.clone().skip(1).position(|cell| cell.item == Item::Letter('-'));
        let word = word.count();
        let word = hyphen.map_or(word, |hyphen| word.min(hyphen + 2));
        let end = self.end() + u32::from(self.is_soft) + u32::try_from(word).unwrap_or(u32::MAX / 2);
        // Some lines were set for a ruler that was a little narrower.
        end + 3 >= width || self.end() >= width / 4 * 3 && (end > longest || self.is_filled())
    }
}
