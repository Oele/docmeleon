//! Headers and footers. A file has them on each page, as they are printed. Pages on which they are the same but for a number that goes
//! up with that of the page have the same one.

use docmeleon_core::{Budget, Error};

use crate::lines::{Cell, TextLine};
use crate::pages::PageText;

/// Stands in a line for the number of the page.
pub(crate) const PAGE_NUMBER: char = '\u{1}';

/// What a header and a footer are made of: letters, and numbers with where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Letter(char, u8),
    Number(u32),
    LineEnd,
}

/// What a number of a header is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meaning {
    /// Only one page was seen.
    Unknown,
    Number,
    PageNumber,
}

/// Pages with the same header and footer.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    /// Which pages.
    pub pages: std::ops::Range<usize>,
    /// The number of its first page, as its header or footer has it, or as the file has it.
    pub number: u32,
    pub header: Vec<TextLine>,
    pub footer: Vec<TextLine>,
    tokens: Vec<Token>,
    meanings: Vec<Meaning>,
}

impl Run {
    fn new(at: usize, page: &PageText) -> Run {
        let tokens: Vec<Token> =
            [&page.header, &page.footer].into_iter().flat_map(|lines| tokens(lines)).collect();
        Run {
            pages: at..at + 1,
            number: page.page.number.into(),
            header: page.header.clone(),
            footer: page.footer.clone(),
            meanings: vec![Meaning::Unknown; tokens.len()],
            tokens,
        }
    }

    /// Whether there is anything in its header and its footer.
    pub(crate) fn is_empty(&self) -> bool {
        self.header.is_empty() && self.footer.is_empty()
    }

    /// Takes the next page if it has the same.
    fn take(&mut self, next: &Run) -> bool {
        if self.tokens.len() != next.tokens.len() || self.number + self.pages.len() as u32 != next.number {
            return false;
        }
        let far = self.pages.len() as u32;
        let mut meanings = Vec::with_capacity(self.meanings.len());
        for ((&one, &other), &meaning) in self.tokens.iter().zip(&next.tokens).zip(&self.meanings) {
            meanings.push(match (one, other, meaning) {
                (Token::Number(one), Token::Number(other), Meaning::Unknown | Meaning::Number)
                    if one == other =>
                {
                    Meaning::Number
                }
                (Token::Number(one), Token::Number(other), Meaning::Unknown | Meaning::PageNumber)
                    if one.checked_add(far) == Some(other) =>
                {
                    Meaning::PageNumber
                }
                (Token::Number(_), _, _) => return false,
                _ if one == other => Meaning::Unknown,
                _ => return false,
            });
        }
        self.meanings = meanings;
        self.pages.end = next.pages.end;
        true
    }

    /// Puts marks where the number of the page is.
    fn finish(&mut self) {
        // On one page alone it is the last number that is that of the page.
        if self.pages.len() == 1
            && let Some(at) = self.tokens.iter().rposition(|&token| token == Token::Number(self.number))
        {
            self.meanings[at] = Meaning::PageNumber;
        }
        // All that go up with the pages are taken for their numbers, by the last of them.
        let mut said = None;
        let mut found = self.tokens.iter().zip(&self.meanings).filter_map(|(token, meaning)| match token {
            Token::Number(number) => Some((*number, *meaning == Meaning::PageNumber)),
            _ => None,
        });
        for line in self.header.iter_mut().chain(&mut self.footer) {
            let mut cells: Vec<Cell> = Vec::with_capacity(line.cells.len());
            for part in line.cells.chunk_by(is_one_number) {
                match (part, part[0].letter.is_ascii_digit().then(|| found.next()).flatten()) {
                    ([first, .., last] | [first @ last], Some((number, true))) => {
                        said = Some(number);
                        cells.push(Cell { letter: PAGE_NUMBER, end: last.end, ..*first });
                    }
                    _ => cells.extend(part),
                }
            }
            line.cells = cells;
        }
        self.number = said.unwrap_or(self.number);
    }
}

fn is_one_number(one: &Cell, next: &Cell) -> bool {
    /// Digits farther apart are of two numbers.
    const NEAR: i32 = 3;
    one.letter.is_ascii_digit()
        && next.letter.is_ascii_digit()
        && one.font == next.font
        && one.look == next.look
        && next.x - one.end < NEAR
}

fn tokens(lines: &[TextLine]) -> impl Iterator<Item = Token> {
    lines.iter().flat_map(|line| {
        let parts = line.cells.chunk_by(is_one_number).map(|part| {
            let digit = |sum: u32, cell: &Cell| {
                sum.saturating_mul(10).saturating_add(cell.letter.to_digit(10).unwrap_or_default())
            };
            if part[0].letter.is_ascii_digit() {
                Token::Number(part.iter().fold(0, digit))
            } else {
                Token::Letter(part[0].letter, part[0].font)
            }
        });
        parts.chain([Token::LineEnd])
    })
}

/// Finds which pages have the same header and footer.
pub(crate) fn runs(pages: &[PageText], budget: &mut Budget) -> Result<Vec<Run>, Error> {
    let mut runs: Vec<Run> = Vec::new();
    for (at, page) in pages.iter().enumerate() {
        let lines = page.header.iter().chain(&page.footer);
        let letters: usize = lines.map(|line| line.cells.len() + 1).sum();
        budget.memory(size_of::<Run>() + letters * (size_of::<Cell>() + size_of::<Token>()))?;
        let next = Run::new(at, page);
        if !runs.last_mut().is_some_and(|last| last.take(&next)) {
            runs.push(next);
        }
    }
    runs.iter_mut().for_each(Run::finish);
    Ok(runs)
}
