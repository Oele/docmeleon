//! From a file to a document.

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment, Block, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Page,
    ParaProps, Paragraph, Section, Sides, Underline,
};

use crate::file::{Code, File, HEAD, codes};

/// The letters of the first PCs.
const DOS: u16 = 437;
/// How many letters a line has.
const LINE: usize = 70;
/// The size of Courier with ten letters to the inch, how high a line of it is, and how many of these the paper has.
const SIZE: Length = Length::points(12);
const PAPER: i64 = 66;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.text().len())?;
    let mut losses = Losses::new();
    if file.rest().iter().any(|&byte| byte != 0) {
        losses.add(What::Unknown, How::Dropped, Place::Byte(17));
    }
    let line = line_length(file.text());
    let mut reader = Reader {
        losses,
        budget,
        line,
        blocks: Vec::new(),
        inlines: Vec::new(),
        column: 0,
        has_tabs: false,
        is_bold: false,
        is_underlined: false,
        indents: [0; 3],
    };
    for (at, code) in codes(file.text()) {
        reader.code(HEAD + at, code)?;
    }
    if !reader.inlines.is_empty() || reader.blocks.is_empty() {
        reader.end_paragraph()?;
    }
    let document = Document {
        default_chars: CharProps { font: Some("Courier".into()), size: Some(SIZE), ..CharProps::default() },
        default_paras: ParaProps {
            line_spacing: Some(LineSpacing::Exactly(SIZE)),
            widow_control: Some(false),
            ..ParaProps::default()
        },
        default_tab: Some(letters(5)),
        sections: vec![Section {
            page: page(file.lines(), line),
            blocks: reader.blocks,
            ..Section::default()
        }],
        ..Document::default()
    };
    Ok((document, reader.losses))
}

/// So many letters.
fn letters(count: usize) -> Length {
    SIZE.scaled(3 * count as i64, 5)
}

/// How many letters lines have: as many as the program gives them. If one in twenty lines is a little longer, and more of them are than
/// run on, somebody ended them by hand at the edge of the screen: then as many as the longest of those.
fn line_length(text: &[u8]) -> usize {
    const SCREEN: usize = 80;
    let (mut count, mut by_hand, mut long, mut longest) = (0, 0, 0, LINE);
    let (mut column, mut filled) = (0, 0);
    let mut end = |length: usize| {
        count += usize::from(length > 0);
        if length > SCREEN {
            long += 1;
        } else if length > LINE {
            by_hand += 1;
            longest = longest.max(length);
        }
    };
    for (_, code) in codes(text) {
        match code {
            Code::Letters(letters) => {
                if let Some(last) = letters.iter().rposition(|&letter| letter != b' ') {
                    filled = column + last + 1;
                }
                column += letters.len();
            }
            Code::Return => {
                end(filled);
                (column, filled) = (0, 0);
            }
            _ => {}
        }
    }
    end(filled);
    if by_hand > long && by_hand * 20 >= count { longest } else { LINE }
}

/// Letter, with the text in the middle: the file only says how many lines and letters there are.
fn page(lines: u8, line: usize) -> Page {
    /// Letters of Courier New are a little wider than three fifths of their size.
    const SLACK: Length = Length::points(1);
    let width = Length::points(612);
    let left = (width - letters(line)).scaled(1, 2);
    let lines = i64::from(lines);
    let paper = PAPER.max(lines);
    let top = (paper - lines) / 2;
    let high = |lines| Length::points(12 * lines);
    Page {
        width,
        height: high(paper),
        margins: Sides { top: high(top), bottom: high(paper - lines - top), left, right: left - SLACK },
        ..Page::default()
    }
}

struct Reader {
    losses: Losses,
    budget: Budget,
    line: usize,
    blocks: Vec<Block>,
    /// The paragraph that is being read, and how many letters it has.
    inlines: Vec<Inline>,
    column: usize,
    has_tabs: bool,
    is_bold: bool,
    is_underlined: bool,
    /// Of the first line, at the left and at the right.
    indents: [u8; 3],
}

impl Reader {
    fn code(&mut self, at: usize, code: Code<'_>) -> Result<(), Error> {
        let here = Place::Byte(at as u64);
        match code {
            Code::Letters(letters) => self.text(letters)?,
            Code::Return => self.end_paragraph()?,
            Code::Tab => {
                self.has_tabs = true;
                self.inline(InlineKind::Tab)?;
            }
            Code::Bold(is_on) => self.is_bold = is_on,
            Code::Underline(is_on) => self.is_underlined = is_on,
            Code::Indents { first, left, right } => self.indents = [first, left, right],
            Code::Field(9, shown) => {
                self.column += shown.len();
                self.inline(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }))?;
            }
            Code::Field(_, shown) => {
                self.losses.add(What::Field, How::Replaced, here);
                self.text(shown)?;
            }
            Code::Drawing(_) => self.losses.add(What::Picture, How::Dropped, here),
            Code::Unknown(_) => self.losses.add(What::Character, How::Dropped, here),
        }
        Ok(())
    }

    fn text(&mut self, letters: &[u8]) -> Result<(), Error> {
        self.column += letters.len();
        self.budget.memory(letters.len())?;
        let mut text = String::with_capacity(letters.len());
        for &byte in letters {
            let letter = match byte {
                0..=0x7e => char::from(byte),
                0x7f => '⌂',
                _ => charset::decode(DOS, &[byte]).chars().next().unwrap_or(charset::UNKNOWN),
            };
            self.budget.memory(letter.len_utf8() - 1)?;
            text.push(letter);
        }
        let props = self.chars();
        if let Some(Inline { props: last, kind: InlineKind::Text(before), .. }) = self.inlines.last_mut()
            && *last == props
        {
            before.push_str(&text);
            return Ok(());
        }
        self.inline(InlineKind::Text(text))
    }

    fn inline(&mut self, kind: InlineKind) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        self.inlines.push(Inline { props: self.chars(), ..Inline::new(kind) });
        Ok(())
    }

    fn chars(&self) -> CharProps {
        CharProps {
            bold: self.is_bold.then_some(true),
            underline: self.is_underlined.then_some(Underline::Single),
            ..CharProps::default()
        }
    }

    fn end_paragraph(&mut self) -> Result<(), Error> {
        self.budget.memory(size_of::<Block>())?;
        let inlines = std::mem::take(&mut self.inlines);
        let column = std::mem::take(&mut self.column);
        let has_tabs = std::mem::take(&mut self.has_tabs);
        let props = if inlines.is_empty() { ParaProps::default() } else { self.paragraph(column, has_tabs) };
        self.blocks.push(Block::Paragraph(Paragraph {
            props,
            inlines,
            mark: self.chars(),
            ..Paragraph::default()
        }));
        Ok(())
    }

    /// Where the lines of a paragraph of so many letters stand.
    fn paragraph(&self, count: usize, has_tabs: bool) -> ParaProps {
        let [first, left, right] = self.indents.map(usize::from);
        // To put a line in the middle the program indents it by half of what is left of 69 letters.
        let is_centered = first > 0
            && [left, right] == [0, 0]
            && !has_tabs
            && self.line == LINE
            && (LINE - 1).checked_sub(count).is_some_and(|rest| rest / 2 == first);
        if is_centered {
            return ParaProps { alignment: Some(Alignment::Center), ..ParaProps::default() };
        }
        // Damaged ones leave room for a few letters.
        const LEAST: usize = 10;
        let most = self.line - LEAST;
        let (first, left) = (first.min(most), left.min(most));
        let right = right.min(most - first.max(left));
        let some = |length: Length| (length != Length::ZERO).then_some(length);
        ParaProps {
            left: some(letters(left)),
            right: some(letters(right)),
            first_line: some(letters(first) - letters(left)),
            ..ParaProps::default()
        }
    }
}
