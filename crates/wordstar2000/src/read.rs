//! From a file of WordStar 2000 to a document.

use std::collections::HashSet;
use std::mem;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment, Bands, Block, Break, CharProps, Columns, Document, Field, FieldKind, Inline, InlineKind,
    ParaProps, Paragraph, Position, Section, SectionStart, Strike, TabKind, TabLeader, TabStop, Underline,
};

use crate::file::{File, Token};
use crate::paragraphs::{Indent, Lines, Now};
use crate::settings::{Band, Ruler, Sheet, columns, number, numbers};

/// The set of letters of the IBM PC.
const PAGE: u16 = 437;
/// A font of which all letters are as wide, and one for text with more letters in a line than such a font can have.
const FIXED: &str = "Courier New";
const PROPORTIONAL: &str = "Times New Roman";
/// No name of a variable is longer.
const LONGEST_NAME: usize = 40;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.to_bytes().len())?;
    let mut reader = Reader {
        budget,
        losses: Losses::new(),
        now: Now::default(),
        sheet: Sheet::default(),
        is_numbered: false,
        has_begun: false,
        lines: Lines::default(),
        block: None,
        bands: [None, None],
        waiting: [None, None],
        sections: Vec::new(),
        start: SectionStart::Page,
        columns: 1,
        names: names(file),
    };
    let (font, size) = font(file);
    for token in file.tokens() {
        match token {
            Token::Text(place, text) => reader.text(place, text)?,
            // The end of the text. Behind it is what the program had in its memory.
            Token::Code(_, 0x01, _) => break,
            Token::Code(place, code, said) => reader.code(place, code, said)?,
            Token::Broken(place) => reader.lose(What::Damage, How::Dropped, place),
        }
    }
    reader.finish()?;
    let mut document = Document { sections: reader.sections, ..Document::default() };
    document.default_chars = CharProps { font: Some(font.into()), size: Some(size), ..CharProps::default() };
    let base = &reader.now.base;
    let stops = base.stops.iter().filter(|stop| stop.0 > base.left).map(|&(column, is_decimal)| TabStop {
        position: columns(column - base.left),
        kind: if is_decimal { TabKind::Decimal } else { TabKind::Left },
        leader: TabLeader::None,
    });
    document.default_paras = ParaProps { tabs: Some(stops.collect()), ..ParaProps::default() };
    document.default_tab = Some(columns(5));
    Ok((document, reader.losses))
}

/// The names of the variables that a file for many letters fills in.
fn names(file: &File<'_>) -> HashSet<String> {
    let mut names = HashSet::new();
    for token in file.tokens() {
        let Token::Code(_, code, said) = token else { continue };
        let words = said.split(|byte| matches!(byte, b' ' | b',' | 0xff)).filter(|word| !word.is_empty());
        let mut words = words.map(|word| String::from_utf8_lossy(word).to_lowercase());
        match code {
            // What stands in the file with the data, in its order.
            b'K' => names.extend(words),
            // One that is asked for, and one that is set to something.
            b'O' => names.extend(words.take(1)),
            b'M' => names.extend(words.next_back()),
            b'\x01' => break,
            _ => {}
        }
    }
    names
}

/// The font that a document is most likely for. A file has numbers of the fonts of its printer, and no names, but its lines are
/// broken for them.
fn font(file: &File<'_>) -> (&'static str, Length) {
    let mut width = Ruler::default().right;
    let mut count = 0;
    // How full the lines are that the program broke, and those that somebody ended, in hundredths.
    let mut full = [Vec::new(), Vec::new()];
    for token in file.tokens() {
        match token {
            Token::Text(_, text) => {
                for (at, line) in text.split(|&byte| byte == b'\n').enumerate() {
                    if at > 0 {
                        full[1].push(100 * count / width);
                        count = 0;
                    }
                    count += line.iter().map(|&byte| if byte == b'\t' { 5 } else { 1 }).sum::<i64>();
                }
            }
            Token::Code(_, b'[', said) => {
                if let Some(ruler) = Ruler::new(said) {
                    width = ruler.right - ruler.left + 1;
                }
            }
            Token::Code(_, 0x03, _) => {
                full[0].push(100 * count / width);
                count = 0;
            }
            Token::Code(_, 0x01, _) => break,
            _ => {}
        }
    }
    let [mut full, mut ended] = full;
    full.retain(|&part| part > 0);
    full.sort_unstable();
    match full.get(full.len() / 2) {
        Some(..=110) => (FIXED, Length::points(12)),
        Some(111..=124) => (FIXED, Length::points(10)),
        Some(125..) => (PROPORTIONAL, Length::points(12)),
        // Without paragraphs that go on it is a list, which has to fit.
        None => match few_are_wider(&mut ended) {
            ..=100 => (FIXED, Length::points(12)),
            wide => (FIXED, Length::points((1200 / wide).max(6))),
        },
    }
}

/// How full lines are, but for the few that are wider than all others: text that somebody took in goes over the edge.
fn few_are_wider(full: &mut Vec<i64>) -> i64 {
    full.retain(|&part| part > 0);
    full.sort_unstable();
    full.get(full.len() * 49 / 50).copied().unwrap_or(0)
}

/// The text of a header, a footer or a remark that is being read, with what was read before it.
struct Part {
    code: u8,
    place: usize,
    before: Lines,
    /// What held before it holds behind it again.
    now: Now,
}

/// A header or a footer, and how high it is.
type Shown = Option<(Vec<Block>, Band)>;

struct Reader {
    budget: Budget,
    losses: Losses,
    now: Now,
    sheet: Sheet,
    /// Pages have a number, if there is no footer that says something else.
    is_numbered: bool,
    /// The format is behind us.
    has_begun: bool,
    lines: Lines,
    block: Option<Part>,
    /// The header and the footer of this section, and those that are for the next page.
    bands: [Shown; 2],
    waiting: [Shown; 2],
    sections: Vec<Section>,
    /// How the section that is being read starts, and how many columns it has.
    start: SectionStart,
    columns: u16,
    names: HashSet<String>,
}

impl Reader {
    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn put(&mut self, kind: InlineKind, width: usize, place: usize) -> Result<(), Error> {
        let inline = Inline { props: self.now.looks.clone(), ..Inline::new(kind) };
        if self.lines.put(&self.now, inline, width, &mut self.budget)? {
            self.lose(What::ParagraphFormat, How::Approximated, place);
        }
        Ok(())
    }

    fn text(&mut self, place: usize, text: &[u8]) -> Result<(), Error> {
        // Between the codes of the format there can be ends of lines, which are no text.
        if !self.has_begun && self.block.is_none() {
            if text.iter().all(u8::is_ascii_whitespace) {
                return Ok(());
            }
            self.has_begun = true;
        }
        self.budget.memory(text.len())?;
        let mut from = 0;
        while from < text.len() {
            let at = place + from;
            let byte = text[from];
            from += 1;
            match byte {
                b'\n' => self.lines.end(&self.now, &mut self.budget)?,
                b'\r' => {}
                b'\t' => self.lines.tab(&self.now, &mut self.budget)?,
                0x0c => self.new_page()?,
                // The next letter is printed over the last one: here it stands behind it.
                0x08 => self.lose(What::Character, How::Approximated, at),
                0..0x20 => self.lose(What::Character, How::Dropped, at),
                b'&' if let Some(length) = self.variable(&text[from..], at)? => from += length,
                _ => {
                    let rest = &text[from..];
                    let end = rest.iter().position(|&byte| byte < 0x20 || byte == b'&').unwrap_or(rest.len());
                    let letters = &text[from - 1..from + end];
                    from += end;
                    let letters = charset::decode(PAGE, letters).into_owned();
                    self.put(InlineKind::Text(letters), end + 1, at)?;
                }
            }
        }
        Ok(())
    }

    /// Something that is filled in: `&name&`, of which the first sign is behind us. Returns how long it is, if it is one.
    fn variable(&mut self, rest: &[u8], place: usize) -> Result<Option<usize>, Error> {
        let Some(end) = rest.iter().take(LONGEST_NAME).position(|&byte| byte == b'&') else {
            return Ok(None);
        };
        let name = charset::decode(PAGE, &rest[..end]).to_lowercase();
        // Those of the program have names in the language of the program; Italian ones were seen.
        let kind = match name.as_str() {
            "%page" | "%pagina" => FieldKind::PageNumber,
            "%date" | "%data" => FieldKind::Date,
            "%time" => FieldKind::Time,
            "%filename" => FieldKind::Word("FILENAME".into()),
            name if self.names.contains(name) => FieldKind::Word(format!("MERGEFIELD \"{name}\"")),
            _ => return Ok(None),
        };
        let mut result = Vec::new();
        if let FieldKind::Word(field) = &kind
            && field.starts_with("MERGE")
        {
            let text = charset::decode(PAGE, &rest[..end]);
            result.push(Inline { props: self.now.looks.clone(), ..Inline::text(format!("«{text}»")) });
        }
        self.put(InlineKind::Field(Field { kind, result }), end + 2, place)?;
        Ok(Some(end + 1))
    }

    fn code(&mut self, place: usize, code: u8, said: &[u8]) -> Result<(), Error> {
        let value = number(said);
        match code {
            // Looks: the same code switches them on and off.
            0x04..=0x06 | 0x08..=0x0a => self.switch(code),
            // The end of a line that is not one of a paragraph.
            0x03 => {}
            0x1f => self.put(InlineKind::Text('\u{ad}'.into()), 0, place)?,
            // A place where the program could part a word, but did not. Before a word it says nothing.
            0x1e => {
                if !self.lines.is_at_start() && self.lines.ends_with_letter() {
                    self.put(InlineKind::Text('\u{ad}'.into()), 0, place)?;
                }
            }
            0x10 => self.put(InlineKind::Text('\u{a0}'.into()), 1, place)?,
            0x11 => self.lines.over(),
            0x13 => self.lines.align(&self.now, Alignment::Center, &mut self.budget)?,
            b'?' => self.lines.align(&self.now, Alignment::Right, &mut self.budget)?,
            0x14 => self.now.indent.all = self.now.indent.all.saturating_add(1).min(20),
            b'(' => self.now.indent.hanging = 1,
            b')' => self.now.indent.first = 1,
            0x17 => self.now.indent = Indent::default(),
            b'[' => {
                if let Some(ruler) = Ruler::new(said) {
                    self.now.ruler = ruler;
                    if !self.has_begun {
                        self.now.base = self.now.ruler.clone();
                    }
                }
            }
            // The number of the font and the colour before, and that from here on. The first one is what the printer has by itself.
            0x1c if value != Some(0) => self.lose(What::Font, How::Dropped, place),
            0x1d if value != Some(0) => self.lose(What::CharacterFormat, How::Dropped, place),
            b'i' if value != Some(0) => self.lose(What::ParagraphFormat, How::Dropped, place),
            0x1c | 0x1d | b'i' => {}
            b'a' => self.sheet.length = value.unwrap_or(self.sheet.length),
            b'^' | b'z' => self.set(|sheet| &mut sheet.top, value)?,
            b'_' | b'{' => self.set(|sheet| &mut sheet.bottom, value)?,
            // There is one for odd pages and one for even ones; they were the same in all files.
            b'\\' | b']' | b'x' | b'w' => self.set(|sheet| &mut sheet.offset, value)?,
            // Whether lines were filled before, and whether they are from here on.
            b'b' => self.now.alignment = (said.last() == Some(&b'1')).then_some(Alignment::Justify),
            b'g' => self.is_numbered = said.last() == Some(&b'1'),
            b'v' => self.has_begun = true,
            b'I' => match value {
                Some(255) => self.new_page()?,
                Some(254) => {
                    self.put(InlineKind::Break(Break::Column), 0, place)?;
                }
                // So many lines stay on one page.
                _ => self.lose(What::ParagraphFormat, How::Dropped, place),
            },
            b'Z' => {
                let count = numbers(said).nth(1).unwrap_or(1).clamp(1, 9) as u16;
                if count != self.columns {
                    self.new_section(SectionStart::Continuous)?;
                    self.columns = count;
                }
            }
            b'B' | b'E' | b'F' => self.block(place, code, said)?,
            // Letters to many: what is asked, compared, set and taken from another file, and the end of one letter.
            b'J'..=b'P' | b'R'..=b'U' => self.lose(What::Field, How::Dropped, place),
            // A tray of the printer, and a line for the contents.
            b'3' => self.lose(What::Own, How::Dropped, place),
            b'4' => self.lose(What::Field, How::Dropped, place),
            // What the program wrote of itself, of the printer and of where its pages end.
            b' '..=b'2' | b':' | b'H' | b'X' | b'`' | b'e'..=b'h' | b'j' | b's' | b'u' | 0x18 | 0x0e => {}
            _ => self.lose(What::Unknown, How::Dropped, place),
        }
        Ok(())
    }

    fn switch(&mut self, code: u8) {
        let looks = &mut self.now.looks;
        let flip = |on: &mut Option<bool>| *on = if on.is_none() { Some(true) } else { None };
        match code {
            0x04 => flip(&mut looks.italic),
            0x05 => flip(&mut looks.bold),
            0x06 => looks.underline = if looks.underline.is_none() { Some(Underline::Single) } else { None },
            0x0a => looks.strike = if looks.strike.is_none() { Some(Strike::Single) } else { None },
            _ => {
                let position = if code == 0x08 { Position::Sub } else { Position::Super };
                looks.position = if looks.position == Some(position) { None } else { Some(position) };
            }
        }
    }

    /// Sets something of the pages. If there is text already, that holds from a new page on.
    fn set(&mut self, of: impl Fn(&mut Sheet) -> &mut i64, value: Option<i64>) -> Result<(), Error> {
        let Some(value) = value.filter(|&value| value != *of(&mut self.sheet)) else { return Ok(()) };
        if self.block.is_none() && !self.lines.is_empty() {
            self.new_section(SectionStart::Page)?;
        }
        *of(&mut self.sheet) = value;
        Ok(())
    }

    fn new_page(&mut self) -> Result<(), Error> {
        if self.block.is_some() {
            return Ok(());
        }
        if self.waiting.iter().any(Option::is_some) {
            return self.new_section(SectionStart::Page);
        }
        if self.lines.is_at_start() {
            // One right behind another is a page with nothing on it.
            if self.lines.starts_page {
                self.lines.end(&self.now, &mut self.budget)?;
            }
            self.lines.starts_page = true;
        } else {
            let page = Inline::new(InlineKind::Break(Break::Page));
            self.lines.put(&self.now, page, 0, &mut self.budget)?;
        }
        Ok(())
    }

    /// A header, a footer or a remark begins or ends: both have the same code.
    fn block(&mut self, place: usize, code: u8, said: &[u8]) -> Result<(), Error> {
        let Some(part) = self.block.take_if(|part| part.code == code) else {
            if self.block.is_some() {
                self.lose(What::Damage, How::Dropped, place);
            } else {
                self.budget.memory(size_of::<Part>())?;
                self.block =
                    Some(Part { code, place, before: mem::take(&mut self.lines), now: self.now.clone() });
                self.now.indent = Indent::default();
                self.now.looks = CharProps::default();
            }
            return Ok(());
        };
        if !self.lines.is_at_start() {
            self.lines.end(&self.now, &mut self.budget)?;
        }
        let blocks = mem::replace(&mut self.lines, part.before).blocks;
        self.now = part.now;
        if code == b'F' {
            self.lose(What::Comment, How::Dropped, part.place);
            return Ok(());
        }
        let height = blocks.len() as i64;
        // The footer that the program puts there itself has another number behind it than the lines that are left for text.
        let is_usual = numbers(said).last() == Some(999);
        let band = Some((blocks, if is_usual { Band::InMargin(height) } else { Band::InText(height) }));
        let which = usize::from(code == b'E');
        if self.lines.is_empty() {
            self.bands[which] = band;
        } else {
            self.waiting[which] = band;
        }
        Ok(())
    }

    /// Ends a section, and starts the next one.
    fn new_section(&mut self, start: SectionStart) -> Result<(), Error> {
        if !self.lines.is_at_start() {
            self.lines.end(&self.now, &mut self.budget)?;
        }
        if !self.lines.is_empty() {
            self.end_section()?;
            self.start = start;
        }
        for (band, waiting) in self.bands.iter_mut().zip(&mut self.waiting) {
            if start == SectionStart::Page && waiting.is_some() {
                *band = waiting.take();
            }
        }
        Ok(())
    }

    fn end_section(&mut self) -> Result<(), Error> {
        self.budget.memory(size_of::<Section>())?;
        let mut lines = mem::take(&mut self.lines);
        // A break behind which nothing comes in this section belongs to the next one.
        let starts_page = mem::take(&mut lines.starts_page);
        self.lines.starts_page = starts_page;
        let is_first = self.sections.is_empty();
        let [header, footer] = &self.bands;
        let height = |band: &Shown| band.as_ref().map_or(Band::None, |band| band.1);
        let (above, below) = (height(header), height(footer));
        let shown =
            |band: &Shown| Bands { other: band.as_ref().map(|band| band.0.clone()), ..Bands::default() };
        let size = |band: &Shown| band.as_ref().map_or(0, |band| band.0.len() * size_of::<Block>());
        self.budget.memory(size(header) + size(footer))?;
        let (headers, mut footers) = (shown(header), shown(footer));
        let mut below = below;
        if is_first && footers.other.is_none() && self.is_numbered {
            let field = Field { kind: FieldKind::PageNumber, result: Vec::new() };
            let number = Paragraph {
                props: ParaProps { alignment: Some(Alignment::Center), ..ParaProps::default() },
                inlines: vec![Inline::new(InlineKind::Field(field))],
                ..Paragraph::default()
            };
            let blocks = vec![Block::Paragraph(number)];
            (footers.other, below) = (Some(blocks.clone()), Band::InMargin(1));
            self.bands[1] = Some((blocks, below));
        }
        let blocks =
            if lines.blocks.is_empty() { vec![Block::Paragraph(Paragraph::default())] } else { lines.blocks };
        self.sections.push(Section {
            start: self.start,
            page: self.sheet.page(&self.now.base, above, below),
            columns: Columns { count: self.columns, ..Columns::default() },
            headers,
            footers,
            blocks,
            ..Section::default()
        });
        Ok(())
    }

    fn finish(&mut self) -> Result<(), Error> {
        // One without an end is text all the same.
        if let Some(part) = self.block.take() {
            self.lose(What::Damage, How::Replaced, part.place);
            let rest = mem::replace(&mut self.lines, part.before);
            self.lines.take(rest);
        }
        if !self.lines.is_at_start() {
            self.lines.end(&self.now, &mut self.budget)?;
        }
        // What was said last is for a page that does not come: it is for this one if there is none here.
        for which in 0..2 {
            if let Some(band) = self.waiting[which].take() {
                let is_free = self.bands[which].is_none();
                self.losses.add(
                    What::Header,
                    if is_free { How::Approximated } else { How::Dropped },
                    Place::Document,
                );
                self.bands[which].get_or_insert(band);
            }
        }
        if !self.lines.is_empty() || self.sections.is_empty() {
            self.end_section()?;
        }
        Ok(())
    }
}
