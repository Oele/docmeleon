//! From a file of DeScribe to a document.

use std::collections::HashMap;
use std::mem;
use std::ops::Range;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::charset::{self, WINDOWS_WEST};
use docmeleon_text::{
    Block, Border, Cell, CharProps, Columns, Document, Field, FieldKind, Inline, InlineKind, Page, Paragraph,
    Row, RowHeight, Section, SectionStart, Sides, StyleId, StyleKind,
};

use crate::file::{File, Part, long};
use crate::frame::{Frame, Sign, TEXT_ENDS, Unit};
use crate::style::{Style, length, until_nought};
use crate::table::{BOTTOM, LEFT, RIGHT, TOP, Table};

/// The kinds of parts that a file has.
const STYLES: u16 = 3;
const PAPER: u16 = 4;
const FRAME: u16 = 5;
const PAGES: u16 = 6;
const ON_PAGES: u16 = 7;
const ABOUT: u16 = 22;
/// How long the record of a style is.
const STYLE: usize = 416;
/// What a text has at the end of a line, of a paragraph, and of the last one of a page.
const LINE: u8 = 0x07;
const PARAGRAPH: u8 = 0x14;
const PAGE: u8 = 0x15;
/// The letters of OS/2, and what it shows for the codes below them.
const OS2: u16 = 850;
const LOW: &str = "\u{a0}☺☻♥♦♣♠•◘○◙♂♀♪♫☼►◄↕‼¶§▬↨↑↓→←∟↔▲▼";
/// The first code that a font with signs has.
const SIGNS: u32 = 0xf000;
/// Frames that only touch are not on each other.
const TOUCH: Length = Length::points(3);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut reader = Reader {
        budget: Budget::new(limits),
        losses: Losses::new(),
        document: Document::default(),
        styles: Vec::new(),
        ids: HashMap::new(),
        looks: Vec::new(),
        place: 0,
        page: None,
        pages: 0,
        cell: [Length::ZERO; 2],
    };
    reader.budget.work(file.to_bytes().len())?;
    let parts: Vec<Part<'_>> = file.parts().collect();
    let find = |kind: u16| parts.iter().find(|part| part.kind == kind).copied().unwrap_or_default();
    if parts.iter().any(|part| !part.is_whole) {
        reader.losses.add(What::Damage, How::Dropped, Place::Document);
    }
    let styles = find(STYLES).data.as_chunks::<STYLE>().0.iter();
    reader.budget.memory(styles.len() * size_of::<Style>())?;
    reader.styles = styles.map(|style| Style::parse(style)).collect();
    reader.about(&find(ABOUT));

    let mut frames = Vec::new();
    for part in parts.iter().filter(|part| part.kind == FRAME) {
        let frame = Frame::parse(file, part, &mut reader.budget)?;
        if frame.is_damaged {
            reader.losses.add(What::Damage, How::Dropped, Place::Byte(frame.place as u64));
        }
        frames.push(frame);
    }
    let pages = on_pages(&find(PAGES), &find(ON_PAGES), &mut reader.budget)?;
    reader.pages = pages.len();
    reader.document(&frames, &pages, &find(PAPER))?;
    Ok((reader.document, reader.losses))
}

/// The numbers of the frames that are on each page.
fn on_pages(pages: &Part<'_>, frames: &Part<'_>, budget: &mut Budget) -> Result<Vec<Vec<u32>>, Error> {
    budget.memory(pages.data.len() * 4 + frames.data.len())?;
    let all: Vec<u32> = frames.data.as_chunks::<4>().0.iter().map(|number| long(number, 0)).collect();
    let mut all_pages = Vec::new();
    for page in pages.data.as_chunks::<8>().0 {
        let [from, count] = [0, 4].map(|at| long(page, at) as usize);
        let frames = all.get(from..).unwrap_or_default();
        let frames = &frames[..count.min(frames.len())];
        budget.memory(size_of::<Vec<u32>>() + frames.len() * 4)?;
        all_pages.push(frames.to_vec());
    }
    Ok(all_pages)
}

/// What a stack of styles comes to: its look, the style of the document that is its lowest one with a name, and the look of that.
struct Look {
    style: Style,
    chars: CharProps,
    id: Option<StyleId>,
    named: Style,
}

/// A part of the text with its own columns.
struct Stretch {
    columns: (u16, Length),
    is_on_new_page: bool,
    blocks: Vec<Block>,
}

struct Reader {
    budget: Budget,
    losses: Losses,
    document: Document,
    styles: Vec<Style>,
    /// The styles that the document has, by their numbers.
    ids: HashMap<u32, StyleId>,
    /// The looks of the runs of the frame that is read now.
    looks: Vec<Arc<Look>>,
    /// Where in the file it is.
    place: usize,
    /// The page that it is on, if this is a header or a footer.
    page: Option<usize>,
    pages: usize,
    /// How far a table that is read now is in, left and right.
    cell: [Length; 2],
}

impl Reader {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Byte(self.place as u64));
    }

    /// The title and the author.
    fn about(&mut self, part: &Part<'_>) {
        let text = |at: Range<usize>| {
            let text = charset::decode(OS2, until_nought(part.data.get(at)?)).trim().to_owned();
            (!text.is_empty()).then_some(text)
        };
        (self.document.info.title, self.document.info.author) = (text(2..102), text(102..202));
    }

    fn document(&mut self, frames: &[Frame], pages: &[Vec<u32>], paper: &Part<'_>) -> Result<(), Error> {
        // Most of the text is in one frame, and the others are around it.
        let main = frames.iter().rev().max_by_key(|frame| frame.first_text());
        let mut section = Section { page: page(paper, main), ..Section::default() };
        let mut stretches = match main {
            Some(main) => self.frame(main, 0..main.text.len(), None)?,
            None => Vec::new(),
        };
        let place = main.and_then(|main| main.boxes.first()).copied().unwrap_or_default();
        for frame in frames.iter().filter(|frame| main.is_none_or(|main| !std::ptr::eq(*frame, main))) {
            self.place = frame.place;
            if frame.has_picture {
                self.lose(What::Picture, How::Dropped);
            }
            let is_empty = frame.text.iter().all(|unit| matches!(unit.sign, Sign::End(_)));
            if is_empty {
                continue;
            }
            let on: Vec<usize> =
                (0..pages.len()).filter(|&page| pages[page].contains(&frame.number)).collect();
            self.budget.work(pages.iter().map(Vec::len).sum())?;
            let own = frame.boxes.first().copied().unwrap_or_default();
            let is_above = own.bottom <= place.top + TOUCH;
            if !is_above && own.top + TOUCH < place.bottom || frame.boxes.is_empty() {
                // One that stands beside the text or in it.
                self.lose(What::Object, How::Approximated);
                for stretch in self.frame(frame, 0..frame.text.len(), None)? {
                    match stretches.last_mut() {
                        Some(last) => last.blocks.extend(stretch.blocks),
                        None => stretches.push(stretch),
                    }
                }
                continue;
            }
            let page = on.first().copied().unwrap_or(0);
            let blocks = self.frame(frame, 0..frame.first_text(), Some(page))?;
            let blocks = blocks.into_iter().flat_map(|stretch| stretch.blocks);
            let bands = if is_above {
                section.page.header = own.top.max(Length::ZERO);
                &mut section.headers
            } else {
                section.page.footer = (section.page.height - own.bottom).max(Length::ZERO);
                &mut section.footers
            };
            let is_first = pages.len() > 1 && on == [0];
            let is_even = pages.len() > 2 && !on.is_empty() && on.iter().all(|page| page % 2 == 1);
            let band = if is_first {
                &mut bands.first
            } else if is_even {
                &mut bands.even
            } else {
                &mut bands.other
            };
            band.get_or_insert_default().extend(blocks);
            section.first_page_differs |= is_first || !is_even && page > 0;
            self.document.even_pages_differ |= is_even;
        }
        if stretches.is_empty() {
            stretches.push(Stretch { columns: (1, Length::ZERO), is_on_new_page: true, blocks: Vec::new() });
        }
        for (at, stretch) in stretches.into_iter().enumerate() {
            let (count, gap) = stretch.columns;
            let start = if stretch.is_on_new_page { SectionStart::Page } else { SectionStart::Continuous };
            let next = Section { page: section.page, ..Section::default() };
            let now = if at == 0 { mem::replace(&mut section, next) } else { section.clone() };
            self.budget.memory(size_of::<Section>())?;
            let columns = Columns { count, gap, ..Columns::default() };
            self.document.sections.push(Section { start, columns, blocks: stretch.blocks, ..now });
        }
        Ok(())
    }

    /// The look of a stack of styles.
    fn look(&mut self, stack: &[u32]) -> Look {
        let mut style = Style::default();
        let mut named: Option<(u32, Style)> = None;
        for (at, &number) in stack.iter().enumerate() {
            let Some(own) = self.styles.get(number as usize) else {
                self.lose(What::Style, How::Dropped);
                continue;
            };
            let has_name = !own.name.is_empty();
            style = own.clone().over(&style);
            // The lowest one is below all text, and the next one with a name is what a paragraph is.
            if at == 0 || has_name && named.as_ref().is_some_and(|(number, _)| *number == stack[0]) {
                named = Some((number, style.clone()));
            }
        }
        let (id, named) = match named {
            Some((number, named)) => (Some(self.style(number, stack[0], &named)), named),
            None => (None, Style::default()),
        };
        Look { chars: style.chars(), style, id, named }
    }

    /// The style of the document for one of the file, which lies on the one below all text.
    fn style(&mut self, number: u32, base: u32, look: &Style) -> StyleId {
        if let Some(&id) = self.ids.get(&number) {
            return id;
        }
        let below = if number == base { None } else { self.styles.get(base as usize).cloned() };
        let based_on = below.as_ref().map(|below| self.style(base, base, below));
        let below = below.unwrap_or_default();
        let id = StyleId(self.document.styles.len() as u32);
        self.document.styles.push(docmeleon_text::Style {
            name: look.name.clone(),
            kind: StyleKind::Paragraph,
            based_on,
            chars: look.chars().without(&below.chars()),
            paras: look.paras().without(&below.paras()),
            ..docmeleon_text::Style::default()
        });
        self.ids.insert(number, id);
        id
    }

    /// The text of a frame, or some of it, in stretches with the same columns. `page` is the one of a header or a footer.
    fn frame(
        &mut self,
        frame: &Frame,
        range: Range<usize>,
        page: Option<usize>,
    ) -> Result<Vec<Stretch>, Error> {
        (self.page, self.place) = (page, frame.place);
        self.looks.clear();
        let mut known: HashMap<&[u32], Arc<Look>> = HashMap::new();
        for stack in &frame.stacks {
            let look = match known.get(&stack[..]) {
                Some(look) => look.clone(),
                None => {
                    self.budget.memory(size_of::<Look>())?;
                    let look = Arc::new(self.look(stack));
                    known.insert(stack, look.clone());
                    look
                }
            };
            self.looks.push(look);
        }
        let mut stretches = Vec::new();
        let mut at = range.start;
        for table in &frame.tables {
            if table.from < at || table.from >= range.end {
                continue;
            }
            self.paragraphs(&frame.text[at..table.from], &mut stretches)?;
            at = table.from.saturating_add(table.len).min(range.end);
            let block = self.table(table, &frame.text[table.from..at])?;
            stretch(&mut stretches, None).blocks.push(block);
        }
        self.paragraphs(&frame.text[at..range.end], &mut stretches)?;
        Ok(stretches)
    }

    fn table(&mut self, table: &Table, text: &[Unit]) -> Result<Block, Error> {
        let mut rest = text;
        let mut rows = Vec::new();
        // The margins of paragraphs are around the table and not in its cells.
        let look = text.first().and_then(|unit| self.looks.get(unit.run as usize));
        let margins = look.map(|look| [look.style.left, look.style.right]).unwrap_or_default();
        self.cell = margins.map(|margin| margin.unwrap_or(Length::ZERO));
        let left = table.left + self.cell[0];
        let border = |edges: u16, edge: u16| {
            let width = if table.line > Length::ZERO { table.line } else { Length::points(1) };
            (edges & edge != 0).then_some(Border { width, ..Border::default() })
        };
        let [beside, above] = table.room;
        for cells in table.cells.chunks(table.columns.len().max(1)) {
            let mut row = Row {
                left,
                height: match table.height {
                    Length::ZERO => RowHeight::Auto,
                    height => RowHeight::AtLeast(height),
                },
                padding: Sides { top: above, right: beside, bottom: above, left: beside },
                ..Row::default()
            };
            self.budget.memory(size_of::<Row>() + cells.len() * size_of::<Cell>())?;
            for (&(len, edges), &width) in cells.iter().zip(&table.columns) {
                let (own, others) = rest.split_at(len.min(rest.len()));
                rest = others;
                let mut stretches = Vec::new();
                self.paragraphs(own, &mut stretches)?;
                let borders = Sides {
                    top: border(edges, TOP),
                    right: border(edges, RIGHT),
                    bottom: border(edges, BOTTOM),
                    left: border(edges, LEFT),
                };
                let blocks = stretches.into_iter().flat_map(|stretch| stretch.blocks).collect();
                row.cells.push(Cell { width, borders, blocks, ..Cell::default() });
            }
            rows.push(row);
        }
        self.cell = [Length::ZERO; 2];
        if !rest.is_empty() {
            self.lose(What::Table, How::Dropped);
        }
        Ok(Block::Table(docmeleon_text::Table { rows }))
    }

    /// The paragraphs of a text.
    fn paragraphs(&mut self, text: &[Unit], stretches: &mut Vec<Stretch>) -> Result<(), Error> {
        let is_end = |unit: &Unit| matches!(unit.sign, Sign::End(PARAGRAPH | PAGE | TEXT_ENDS));
        let mut is_on_new_page = false;
        self.budget.work(text.len())?;
        // Paragraphs below each other with the same lines are in them together.
        let sides = |text: Option<&[Unit]>| {
            let look = text.and_then(|text| self.looks.get(text[0].run as usize));
            look.map(|look| look.style.sides)
        };
        let mut all = text.split_inclusive(is_end).peekable();
        let mut above = None;
        let mut around = Vec::new();
        while let Some(paragraph) = all.next() {
            let own = sides(Some(paragraph));
            let is_other = [above != own, sides(all.peek().copied()) != own];
            around.push(is_other);
            above = own;
        }
        for (paragraph, is_other) in text.split_inclusive(is_end).zip(around) {
            let last = paragraph[paragraph.len() - 1];
            // Behind the last paragraph is the end of the text.
            let is_only_end = paragraph.len() == 1 && last.sign == Sign::End(TEXT_ENDS);
            if is_only_end && !stretches.is_empty() {
                continue;
            }
            self.paragraph(paragraph, is_on_new_page, is_other, stretches)?;
            is_on_new_page = last.sign == Sign::End(PAGE);
        }
        Ok(())
    }

    fn paragraph(
        &mut self,
        text: &[Unit],
        is_on_new_page: bool,
        [is_first, is_last]: [bool; 2],
        stretches: &mut Vec<Stretch>,
    ) -> Result<(), Error> {
        self.budget.work(text.len())?;
        self.budget.memory(size_of::<Block>())?;
        let look = self.looks.get(text[0].run as usize).cloned();
        let look = look.unwrap_or_else(|| Arc::new(self.look(&[])));
        let mut paragraph = Paragraph { style: look.id, ..Paragraph::default() };
        let mut style = look.style.clone();
        for run in text.chunk_by(|one, other| one.run == other.run) {
            self.place = run[0].place as usize;
            let own = self.looks.get(run[0].run as usize).cloned().unwrap_or_else(|| look.clone());
            let props = own.chars.without(&look.named.chars());
            // The highest letters say how high a line is.
            style.height = style.height.max(own.style.height);
            if own.style.has_more {
                self.lose(What::CharacterFormat, How::Dropped);
            }
            self.run(run, &own.style, &props, &mut paragraph.inlines)?;
            paragraph.mark = props;
        }
        if style.has_shadow() {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        for (margin, around) in [&mut style.left, &mut style.right].into_iter().zip(self.cell) {
            *margin = margin.map(|margin| margin - around);
        }
        let [_, _, above, below] = style.sides.map(|side| side.more_room());
        for (room, is_there, more) in
            [(&mut style.above, is_first, above), (&mut style.below, is_last, below)]
        {
            if is_there && more > Length::ZERO {
                *room = Some(room.unwrap_or(Length::ZERO) + more);
            }
        }
        paragraph.props = style.paras().without(&look.named.paras());
        let stretch = stretch(stretches, Some((style.columns.unwrap_or((1, Length::ZERO)), is_on_new_page)));
        if is_on_new_page && !(stretch.is_on_new_page && stretch.blocks.is_empty()) {
            paragraph.props.page_break_before = Some(true);
        }
        stretch.blocks.push(Block::Paragraph(paragraph));
        Ok(())
    }

    /// Letters that look the same.
    fn run(
        &mut self,
        run: &[Unit],
        style: &Style,
        props: &CharProps,
        inlines: &mut Vec<Inline>,
    ) -> Result<(), Error> {
        let mut put = |budget: &mut Budget, kind: InlineKind| {
            budget.memory(size_of::<Inline>())?;
            inlines.push(Inline { props: props.clone(), ..Inline::new(kind) });
            Ok::<(), Error>(())
        };
        if style.is_filled_in == Some(true) {
            match self.filled_in(run) {
                Some(kind) => {
                    return put(&mut self.budget, InlineKind::Field(Field { kind, result: Vec::new() }));
                }
                None => self.lose(What::Field, How::Replaced),
            }
        }
        let has_signs = style.has_signs == Some(true);
        let is_letter = |unit: &Unit| matches!(unit.sign, Sign::Letter(_) | Sign::Windows(_));
        for units in run.chunk_by(|one, other| is_letter(one) && is_letter(other)) {
            self.place = units[0].place as usize;
            match units[0].sign {
                Sign::Tab => put(&mut self.budget, InlineKind::Tab)?,
                Sign::End(LINE) => put(&mut self.budget, InlineKind::LineBreak)?,
                Sign::End(PARAGRAPH | PAGE | TEXT_ENDS) => {}
                Sign::End(_) => self.lose(What::Character, How::Dropped),
                Sign::Letter(_) | Sign::Windows(_) => {
                    let text: String = units.iter().map(|unit| letter(unit.sign, has_signs)).collect();
                    if text.contains(charset::UNKNOWN) {
                        self.lose(What::Character, How::Replaced);
                    }
                    self.budget.memory(text.len())?;
                    put(&mut self.budget, InlineKind::Text(text))?;
                }
            }
        }
        Ok(())
    }

    /// Which word the program filled in, if it is known: in a header or a footer the number of the page, or how many there are.
    fn filled_in(&self, run: &[Unit]) -> Option<FieldKind> {
        let page = self.page?;
        let number = run.iter().try_fold(0usize, |sum, unit| match unit.sign {
            Sign::Letter(digit @ b'0'..=b'9') | Sign::Windows(digit @ b'0'..=b'9') if sum < 100_000 => {
                Some(10 * sum + usize::from(digit - b'0'))
            }
            _ => None,
        })?;
        match number {
            0 => None,
            _ if number == self.pages && number != page + 1 => Some(FieldKind::PageCount),
            _ => Some(FieldKind::PageNumber),
        }
    }
}

/// The last stretch, or a new one if the text goes on in other columns.
fn stretch(stretches: &mut Vec<Stretch>, next: Option<((u16, Length), bool)>) -> &mut Stretch {
    let columns = stretches.last().map(|stretch| stretch.columns);
    let new = match next {
        Some((next, is_on_new_page)) if columns != Some(next) => {
            Some((next, is_on_new_page || columns.is_none()))
        }
        None if columns.is_none() => Some(((1, Length::ZERO), true)),
        _ => None,
    };
    if let Some((columns, is_on_new_page)) = new {
        stretches.push(Stretch { columns, is_on_new_page, blocks: Vec::new() });
    }
    let last = stretches.len() - 1;
    &mut stretches[last]
}

/// The letter that a code stands for.
fn letter(sign: Sign, has_signs: bool) -> char {
    let (byte, page) = match sign {
        Sign::Windows(byte) => (byte, WINDOWS_WEST),
        Sign::Letter(byte) => (byte, OS2),
        Sign::Tab | Sign::End(_) => return ' ',
    };
    match byte {
        0..b' ' => LOW.chars().nth(byte.into()).unwrap_or(charset::UNKNOWN),
        b' '..=b'~' if !has_signs => char::from(byte),
        b' ' => ' ',
        _ if has_signs => char::from_u32(SIGNS + u32::from(byte)).unwrap_or(charset::UNKNOWN),
        0x7f => '⌂',
        _ => charset::decode(page, &[byte]).chars().next().unwrap_or(charset::UNKNOWN),
    }
}

/// The paper, and the margins, which are around the frame with the text.
fn page(paper: &Part<'_>, main: Option<&Frame>) -> Page {
    let side = |at: usize| {
        length(long(paper.data, at) as i32)
            .filter(|side| (Length::points(72)..=Length::points(4000)).contains(side))
    };
    let mut page = Page::default();
    if let (Some(height), Some(width)) = (side(0), side(4)) {
        (page.width, page.height) = (width, height);
    }
    if let Some(place) = main.and_then(|main| main.boxes.first()) {
        let margins = Sides {
            top: place.top,
            right: page.width - place.right,
            bottom: page.height - place.bottom,
            left: place.left,
        };
        let is_good = |sides: [Length; 2], whole: Length| {
            sides.iter().all(|&side| side >= Length::ZERO) && sides[0] + sides[1] + Length::points(36) < whole
        };
        if is_good([margins.left, margins.right], page.width)
            && is_good([margins.top, margins.bottom], page.height)
        {
            page.margins = margins;
        }
    }
    page
}
