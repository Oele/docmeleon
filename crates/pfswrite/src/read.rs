//! From a file to a document.

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{Alignment, Bands, Block, Document, Paragraph, Section};

use crate::file::{Edition, File};
use crate::letters::{Cell, Finder};
use crate::lines::{LineEnd, Lines, TextLine};
use crate::pages::{EDGE, Sheet, columns};
use crate::paragraphs::{Maker, Number};

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(4 * file.text().0.len())?;

    // What has to be known of the whole text before its first paragraph is made.
    let (mut says, mut main, mut finder) = (false, None, Finder::default());
    let mut lines = Lines::of(file);
    loop {
        // The lines are read again later on: these are not kept.
        let mut spare = budget.clone();
        let Some(line) = lines.next(&mut spare, &mut Losses::new())? else { break };
        if !line.is_blank() {
            says |= line.end == LineEnd::Soft;
            main.get_or_insert(line.ruler);
        }
        finder.line(&line.cells);
    }

    let main = main.unwrap_or_else(|| lines.ruler());
    let sheet = Sheet::new(file.page());
    let free = (sheet.page(main, [0; 2]).margins.right - EDGE).max(Length::ZERO);
    let maker = Maker::new(finder.set(), main, free);
    let mut reader = Reader { budget, losses: Losses::new(), maker, blocks: Vec::new(), starts_page: false };
    reader.text(file, says)?;
    let mut number = None;
    let header = reader.band(file, false, &mut number)?;
    let footer = reader.band(file, true, &mut number)?;
    let count = |band: &Option<Vec<Block>>| band.as_ref().map_or(0, Vec::len);
    let section = Section {
        page: sheet.page(main, [count(&header), count(&footer)]),
        first_page: number.filter(|&number| number != 1),
        headers: Bands { other: header, ..Bands::default() },
        footers: Bands { other: footer, ..Bands::default() },
        blocks: reader.blocks,
        ..Section::default()
    };
    let mut document = Document {
        default_chars: reader.maker.chars.clone(),
        default_paras: reader.maker.paras.clone(),
        default_tab: Some(columns(5)),
        sections: vec![section],
        ..Document::default()
    };
    let title: String = file.description().iter().map(|&byte| reader.maker.set.character(byte)).collect();
    let title = title.trim();
    if !title.is_empty() && !title.contains(char::is_control) {
        document.info.title = Some(title.into());
    }
    Ok((document, reader.losses))
}

/// What a line of text asks for in place of being printed. The writer types it between two stars.
enum Command {
    NewPage,
    /// Another document, or a picture of PFS:Graph, comes here.
    Join,
    Graph,
}

impl Command {
    fn of(line: &TextLine) -> Option<Command> {
        let [first, inner @ .., last] = line.cells.as_slice() else { return None };
        if (first.byte, last.byte) != (b'*', b'*')
            || inner.len() > 80
            || inner.iter().any(|cell| cell.byte == b'*')
        {
            return None;
        }
        let words: String = inner.iter().map(|cell| char::from(cell.byte.to_ascii_uppercase())).collect();
        let mut words = words.split_whitespace();
        match (words.next()?, words.next(), words.next()) {
            ("NEW", Some("PAGE"), None) | ("N", None, None) => Some(Command::NewPage),
            ("JOIN" | "J", Some(_), None) => Some(Command::Join),
            ("GRAPH" | "G", Some(_), None) => Some(Command::Graph),
            _ => None,
        }
    }
}

/// Takes codes for the printer out of a line, such as `*PRINTER 27,52*`. `false` if there are none.
fn take_codes(line: &mut TextLine) -> bool {
    let mut from = 0;
    let mut has_some = false;
    while let Some(start) = line.cells[from..].iter().position(|cell| cell.byte == b'*').map(|at| from + at) {
        from = start + 1;
        let Some(end) = line.cells[from..].iter().take(120).position(|cell| cell.byte == b'*') else { break };
        let inner: Vec<u8> =
            line.cells[from..from + end].iter().map(|cell| cell.byte.to_ascii_uppercase()).collect();
        let codes = inner.strip_prefix(b"PRINTER ").or(inner.strip_prefix(b"P "));
        if codes.is_some_and(|codes| {
            codes.iter().any(u8::is_ascii_digit)
                && codes.iter().all(|byte| matches!(byte, b'0'..=b'9' | b',' | b' '))
        }) {
            line.cells.drain(start..=from + end);
            from = start;
            has_some = true;
        }
    }
    has_some
}

struct Reader {
    budget: Budget,
    losses: Losses,
    maker: Maker,
    blocks: Vec<Block>,
    /// A new page starts with the next line.
    starts_page: bool,
}

impl Reader {
    fn text(&mut self, file: &File<'_>, says: bool) -> Result<(), Error> {
        let mut lines = Lines::of(file);
        // The lines of the paragraph that is being read.
        let mut held: Vec<TextLine> = Vec::new();
        let mut before_is_double = false;
        while let Some(mut line) = lines.next(&mut self.budget, &mut self.losses)? {
            // Text of Professional Write with lines twice as far apart has an empty line after each.
            let is_filler =
                before_is_double && line.is_double && line.is_blank() && !file.edition().is_choice();
            before_is_double = line.is_double && !line.is_blank();
            if is_filler {
                continue;
            }
            let place = Place::Byte(line.place as u64);
            if take_codes(&mut line) {
                line.trim();
                self.losses.add(What::CharacterFormat, How::Dropped, place);
            }
            match Command::of(&line) {
                Some(Command::NewPage) => {
                    self.finish(&mut held)?;
                    if self.starts_page {
                        // A page with nothing on it.
                        self.add(Paragraph::default());
                    }
                    self.starts_page = true;
                    continue;
                }
                Some(Command::Join) => self.losses.add(What::Object, How::Dropped, place),
                Some(Command::Graph) => self.losses.add(What::Picture, How::Dropped, place),
                None => {}
            }
            if !held.last().is_some_and(|last| last.goes_on(&line, held.len() == 1, says)) {
                self.finish(&mut held)?;
            }
            held.push(line);
        }
        self.finish(&mut held)?;
        if self.blocks.is_empty() {
            self.blocks.push(Block::Paragraph(Paragraph::default()));
        }
        if !lines.is_whole(file) {
            self.losses.add(What::Damage, How::Dropped, Place::Document);
        }
        Ok(())
    }

    /// Makes a paragraph of the lines that were read.
    fn finish(&mut self, lines: &mut Vec<TextLine>) -> Result<(), Error> {
        if !lines.is_empty() {
            let paragraph = self.maker.paragraph(lines, &mut self.budget, &mut self.losses)?;
            lines.clear();
            self.add(paragraph);
        }
        Ok(())
    }

    fn add(&mut self, mut paragraph: Paragraph) {
        if std::mem::take(&mut self.starts_page) && !self.blocks.is_empty() {
            paragraph.props.page_break_before = Some(true);
        }
        self.blocks.push(Block::Paragraph(paragraph));
    }

    /// The header or the footer. The number that the first page gets comes with it.
    fn band(
        &mut self,
        file: &File<'_>,
        is_footer: bool,
        first: &mut Option<u32>,
    ) -> Result<Option<Vec<Block>>, Error> {
        let is_old = matches!(file.edition(), Edition::Write | Edition::WritingAssistant);
        let alignment = match file.band_place(is_footer) {
            b'L' => Alignment::Left,
            b'R' => Alignment::Right,
            _ => Alignment::Center,
        };
        let mut lines = file.band(is_footer).map(|(bytes, _)| {
            let len = bytes.iter().position(|&byte| byte <= 1).unwrap_or(bytes.len());
            let end = bytes.get(len).copied();
            // The old programs left what was in memory where no text is.
            let is_text = bytes[..len].iter().all(|&byte| byte >= b' ') && (!is_old || end == Some(1));
            let bytes = if is_text { bytes[..len].trim_ascii() } else { &[] };
            bytes.iter().map(|&byte| Cell { byte, look: 0 }).collect::<Vec<_>>()
        });
        self.budget.memory(200 * size_of::<Cell>())?;
        let (mut numbers, mut has_number) = ([None, None], false);
        for (cells, number) in lines.iter().zip(&mut numbers).rev() {
            let found = match (is_old, is_footer) {
                (false, _) => starred(cells),
                // The last one of both lines.
                (true, true) if !has_number => last_number(cells),
                (true, _) => None,
            };
            if let Some((place, value)) = found {
                has_number = true;
                first.get_or_insert(value);
                *number = Some(place);
            }
        }
        let used = lines.iter().rposition(|line| !line.is_empty()).map_or(0, |last| last + 1);
        let mut blocks = Vec::new();
        for (cells, number) in lines.iter_mut().zip(numbers).take(used) {
            let paragraph = self.maker.band(cells, number, alignment, &mut self.budget)?;
            blocks.push(Block::Paragraph(paragraph));
        }
        Ok(Some(blocks).filter(|blocks| !blocks.is_empty()))
    }
}

fn value(cells: &[Cell]) -> u32 {
    cells.iter().take(5).fold(0, |all, cell| all * 10 + u32::from(cell.byte.saturating_sub(b'0')))
}

/// The number of the first page between two stars.
fn starred(cells: &[Cell]) -> Option<(Number, u32)> {
    let is_digit = |cell: &Cell| cell.byte.is_ascii_digit();
    (0..cells.len()).filter(|&at| cells[at].byte == b'*').find_map(|start| {
        let digits = cells[start + 1..].iter().take_while(|cell| is_digit(cell)).count();
        let end = start + 1 + digits;
        (1..=5).contains(&digits).then_some(())?;
        (cells.get(end)?.byte == b'*').then(|| (start..end + 1, value(&cells[start + 1..end])))
    })
}

/// The last number of a line, which the old programs took for that of the first page.
fn last_number(cells: &[Cell]) -> Option<(Number, u32)> {
    let end = cells.iter().rposition(|cell| cell.byte.is_ascii_digit())? + 1;
    let start = cells[..end].iter().rposition(|cell| !cell.byte.is_ascii_digit()).map_or(0, |at| at + 1);
    (end - start <= 5).then(|| (start..end, value(&cells[start..end])))
}
