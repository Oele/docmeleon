//! The lines of a text.

use docmeleon_core::{Budget, Error, How, Losses, Place, What};

use crate::file::{Edition, File};
use crate::letters::{BOLD, Cell, ITALIC, OTHER, SUB, SUPER, UNDERLINE};

/// Ends the text.
const END: u8 = 0x0e;
/// Begins and ends a code, with its length beside it on both sides.
const CODE: u8 = 0x07;
/// The kinds of codes.
const FONT: u8 = 0;
const RULER: u8 = 1;

/// Who ended a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LineEnd {
    /// The file does not say.
    #[default]
    Unknown,
    /// The program, for the next word had no room.
    Soft,
    /// The writer.
    Hard,
}

/// Between which columns text stands: that of the first letter, and that after the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ruler {
    pub(crate) left: u32,
    pub(crate) right: u32,
}

/// No line has more letters.
const MOST_COLUMNS: u32 = 250;

impl Ruler {
    /// `last` is the column of the last letter.
    fn new(left: u32, last: u32) -> Ruler {
        let left = left.min(MOST_COLUMNS);
        Ruler { left, right: last.clamp(left + 9, left + MOST_COLUMNS) + 1 }
    }
}

/// A line of text.
#[derive(Clone, Debug)]
pub(crate) struct TextLine {
    /// Where in the file it begins.
    pub(crate) place: usize,
    /// How many spaces are before its text.
    pub(crate) start: u32,
    /// What is on it from there, up to the last that is seen.
    pub(crate) cells: Vec<Cell>,
    pub(crate) end: LineEnd,
    /// The lines are twice as far apart.
    pub(crate) is_double: bool,
    pub(crate) is_centred: bool,
    pub(crate) ruler: Ruler,
}

impl TextLine {
    pub(crate) fn is_blank(&self) -> bool {
        self.cells.is_empty()
    }

    /// The column after its last letter.
    pub(crate) fn width(&self) -> u32 {
        self.start + self.cells.len() as u32
    }

    /// Takes the spaces around its text away.
    pub(crate) fn trim(&mut self) {
        while self.cells.pop_if(|last| last.is_white()).is_some() {}
        let spaces = self.cells.iter().take_while(|cell| cell.is_white()).count();
        self.cells.drain(..spaces);
        self.start = if self.cells.is_empty() { 0 } else { self.start + spaces as u32 };
    }

    /// Whether its letters are in columns: then the writer placed them, and no line goes on in the next.
    fn is_in_columns(&self) -> bool {
        /// So many spaces are not between two words.
        const GAP: usize = 4;
        self.cells.windows(GAP).any(|gap| gap.iter().all(|cell| cell.is_white()))
    }

    /// Whether the paragraph of this line goes on in the next. `is_first` says whether it begins with this one, and `says` whether the
    /// lines of this file say who ended them.
    pub(crate) fn goes_on(&self, next: &TextLine, is_first: bool, says: bool) -> bool {
        /// A line that somebody made shorter later on.
        const SHORTER: u32 = 10;
        if self.is_blank()
            || next.is_blank()
            || self.is_centred != next.is_centred
            || self.ruler != next.ruler
        {
            return false;
        }
        if !is_first && self.start != next.start && !self.is_centred {
            return false;
        }
        let word = next.cells.iter().take_while(|cell| !cell.is_white()).count() as u32;
        let wide = self.width() + 1 + word;
        let room = self.ruler.right - self.ruler.left;
        match (says, self.end) {
            (true, LineEnd::Soft) => wide > room || wide + SHORTER > room && !self.is_in_columns(),
            (true, _) => false,
            (false, _) => {
                let has_words =
                    |line: &TextLine| line.cells.iter().any(|cell| cell.byte.is_ascii_alphanumeric());
                // An item of a list begins on a line of its own.
                let is_item = matches!(next.cells.as_slice(), [mark, space, ..] if mark.byte.is_ascii_punctuation() && space.is_white());
                wide > room
                    && [self, next].iter().all(|line| has_words(line) && !line.is_in_columns())
                    && !is_item
            }
        }
    }
}

/// Goes through the lines of a file.
pub(crate) struct Lines<'a> {
    data: &'a [u8],
    /// Where in the file that begins.
    base: usize,
    edition: Edition,
    at: usize,
    ruler: Ruler,
    is_over: bool,
}

impl<'a> Lines<'a> {
    pub(crate) fn of(file: &'a File<'_>) -> Lines<'a> {
        let (data, base) = file.text();
        let [left, last] = file.columns().map(u32::from);
        Lines { data, base, edition: file.edition(), at: 0, ruler: Ruler::new(left, last), is_over: false }
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.at).copied()
    }

    /// The code that begins here, without what is around it.
    fn code(&mut self) -> Option<&'a [u8]> {
        let [CODE, len, ..] = self.data.get(self.at..)? else { return None };
        let code = self.data.get(self.at..self.at + usize::from(*len))?;
        let [CODE, _, inner @ .., last, CODE] = code else { return None };
        if last != len || inner.is_empty() {
            return None;
        }
        self.at += code.len();
        Some(inner)
    }

    /// Takes what a code says. `false` if there is something in it that the document cannot have.
    fn take(&mut self, code: &[u8]) -> bool {
        match *code {
            [RULER, 0, left, _, right, ..] if self.edition == Edition::Fine => {
                // In hundredths of an inch from both sides of the paper.
                let [left, right] = [left, right].map(|part| u32::from(part).div_ceil(10));
                self.ruler = Ruler::new(left, 85_u32.saturating_sub(right));
                true
            }
            [RULER, left, last, ..] => {
                self.ruler = Ruler::new(left.into(), last.into());
                true
            }
            // Those that stand for the usual one.
            [FONT, 0, 0] => true,
            [FONT, 0, 0, 0, 0, 12] => true,
            _ => false,
        }
    }

    /// The next line. Without it the text is over.
    pub(crate) fn next(
        &mut self,
        budget: &mut Budget,
        losses: &mut Losses,
    ) -> Result<Option<TextLine>, Error> {
        if self.is_over {
            return Ok(None);
        }
        let mut line = TextLine {
            place: self.base + self.at,
            start: 0,
            cells: Vec::new(),
            end: LineEnd::Unknown,
            is_double: false,
            is_centred: false,
            ruler: self.ruler,
        };
        budget.memory(size_of::<TextLine>())?;
        if self.edition.is_choice() {
            // Behind the end of the last line is no other.
            if self.peek() == Some(END) {
                self.at += 1;
                self.is_over = true;
                return Ok(None);
            }
            while self.choice(&mut line, budget, losses)? && !self.is_over {
                line.cells.clear();
                line.place = self.base + self.at;
                line.ruler = self.ruler;
            }
        } else {
            self.written(&mut line, budget, losses)?;
        }
        line.trim();
        Ok(Some(line))
    }

    /// A line of the first family: a byte that says who ended it, and what is on it.
    fn written(
        &mut self,
        line: &mut TextLine,
        budget: &mut Budget,
        losses: &mut Losses,
    ) -> Result<(), Error> {
        let base = self.base;
        let mut lose =
            |what: What, at: usize| losses.add(what, How::Dropped, Place::Byte((base + at) as u64));
        let mut at = self.at;
        while let Some(code) = self.code() {
            if !self.take(code) {
                lose(What::Font, at);
            }
            at = self.at;
        }
        line.ruler = self.ruler;
        if let Some(mark @ (0..=3 | b'\r')) = self.peek() {
            self.at += 1;
            line.end = match mark {
                b'\r' => LineEnd::Unknown,
                _ if mark & 1 == 0 => LineEnd::Soft,
                _ => LineEnd::Hard,
            };
            line.is_double = mark != b'\r' && mark & 2 != 0;
            if self.edition == Edition::Fine && self.peek().is_some_and(|byte| byte > b'\r') {
                self.at += 1;
            }
        }
        loop {
            let at = self.at;
            let Some(byte) = self.peek() else {
                self.is_over = true;
                lose(What::Damage, at);
                break;
            };
            let next = self.data.get(at + 1).copied().unwrap_or(0);
            match byte {
                0..=3 | b'\r' => break,
                END => {
                    self.is_over = true;
                    self.at += 1;
                    break;
                }
                CODE => match self.code() {
                    Some(code) => {
                        if !self.take(code) {
                            lose(What::Font, at);
                        }
                        continue;
                    }
                    None => lose(What::Character, at),
                },
                0..b' ' | 0x7f => lose(What::Character, at),
                // The older programs could only have these looks: another byte is a letter as well.
                0x80..
                    if next >= 0x80
                        && (next < 0x88
                            || !matches!(self.edition, Edition::Write | Edition::WritingAssistant)) =>
                {
                    let has = |bit: u8, look: u8| if next & bit != 0 { look } else { 0 };
                    let look = has(1, UNDERLINE)
                        | has(2, BOLD)
                        | has(4, ITALIC)
                        | has(8, SUPER)
                        | has(0x10, SUB)
                        | has(0x20, OTHER);
                    let byte = if next & 0x40 != 0 { byte } else { byte & 0x7f };
                    if byte < b' ' {
                        lose(What::Character, at);
                    } else {
                        push(line, Cell { byte, look }, budget)?;
                    }
                    self.at += 1;
                }
                _ => push(line, Cell { byte, look: 0 }, budget)?,
            }
            self.at += 1;
        }
        Ok(())
    }

    /// A line of First Choice: what holds for it in version 3, what is on it, and who ended it in those before. `true` if it is no text
    /// but shows the ruler.
    fn choice(
        &mut self,
        line: &mut TextLine,
        budget: &mut Budget,
        losses: &mut Losses,
    ) -> Result<bool, Error> {
        let base = self.base;
        let mut lose =
            |what: What, at: usize| losses.add(what, How::Dropped, Place::Byte((base + at) as u64));
        let mut is_ruler = false;
        if self.edition == Edition::Choice3 {
            line.end = LineEnd::Soft;
            let at = self.at;
            // Six bits in each byte, and one that says whether there is another.
            let [first, more, _, _] = groups(self.data, &mut self.at);
            line.is_double = first & 2 != 0;
            is_ruler = first & 4 != 0;
            if first & 0x11 != 0 {
                lose(What::ParagraphFormat, at);
            }
            if first & 0x20 != 0 {
                line.end = if more & 1 != 0 { LineEnd::Hard } else { LineEnd::Soft };
                line.is_centred = more & 2 != 0;
                if more & !3 != 0 {
                    lose(What::ParagraphFormat, at);
                }
            }
        }
        loop {
            let at = self.at;
            let Some(byte) = self.peek() else {
                self.is_over = true;
                lose(What::Damage, at);
                break;
            };
            self.at += 1;
            match byte {
                b'\r' | 0x0c => {
                    if self.edition == Edition::Choice {
                        line.end = if byte == b'\r' { LineEnd::Soft } else { LineEnd::Hard };
                    }
                    break;
                }
                END => {
                    self.is_over = true;
                    break;
                }
                0..b' ' | 0x7f => lose(What::Character, at),
                0x80.. if self.peek().is_some_and(|next| next >= 0x80) => {
                    let [first, second, more, _] = groups(self.data, &mut self.at);
                    let has = |bit: bool, look: u8| if bit { look } else { 0 };
                    let look = has(first & 1 != 0, UNDERLINE)
                        | has(first & 2 != 0, BOLD)
                        | has(first & 4 != 0, ITALIC)
                        | has(second & 4 != 0, SUPER)
                        | has(first & 0x30 != 0 || second & !4 != 0 || more != 0, OTHER);
                    // Version 3 has this bit where the letter is one above 7f.
                    let byte = if first & 8 != 0 { byte } else { byte & 0x7f };
                    if byte < b' ' {
                        lose(What::Character, at);
                    } else {
                        push(line, Cell { byte, look }, budget)?;
                    }
                }
                _ => push(line, Cell { byte, look: 0 }, budget)?,
            }
        }
        if is_ruler {
            // A line that shows the ruler: a sign for each column, and brackets at the margins.
            let column = |of: u8| line.cells.iter().position(|cell| cell.byte == of).map(|at| at as u32);
            if let (Some(left), Some(last)) = (column(b'['), column(b']')) {
                self.ruler = Ruler::new(left, last);
            }
        }
        Ok(is_ruler)
    }

    /// Between which columns text would stand from here on.
    pub(crate) fn ruler(&self) -> Ruler {
        self.ruler
    }

    /// Whether the text ended where the head says.
    pub(crate) fn is_whole(&self, file: &File<'_>) -> bool {
        self.at == file.len()
    }
}

fn push(line: &mut TextLine, cell: Cell, budget: &mut Budget) -> Result<(), Error> {
    if line.cells.len() == line.cells.capacity() {
        budget.memory((line.cells.len().max(64)) * size_of::<Cell>())?;
        line.cells.reserve_exact(line.cells.len().max(64));
    }
    line.cells.push(cell);
    Ok(())
}

/// A number in bytes that have six bits of it each, and a seventh if there is another: the first four of them.
fn groups(data: &[u8], at: &mut usize) -> [u8; 4] {
    let mut all = [0; 4];
    let mut count = 0;
    while let Some(&byte) = data.get(*at).filter(|&&byte| byte >= 0x80) {
        if let Some(group) = all.get_mut(count) {
            *group = byte & 0x3f;
        }
        count += 1;
        *at += 1;
        if byte & 0x40 == 0 {
            break;
        }
    }
    all
}
