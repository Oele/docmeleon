//! From a file of WordStar to a document.
//!
//! A text is read line by line. A line that starts with a dot is a command; the others are text, and make a paragraph up to the first
//! line that ends with a hard return.

mod commands;
mod lines;
mod settings;

use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Rgb, What};
use docmeleon_text::{
    Alignment, Block, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Lines, Own,
    ParaProps, Paragraph, Position, Section, SectionStart, Strike, Style, StyleId, StyleKind, TabKind,
    TabLeader, TabStop, Underline,
};

use crate::codes::{Code, codes};
use crate::file::{self, File, Parts, Version};
use crate::fonts;
use crate::letters::{self, LATIN, PC};
use settings::{Look, Settings};

pub(crate) use commands::{plain_footer, width_of};
pub(crate) use settings::{ACROSS, HUNDREDTH, LEAST, LINE as HIGH, RIGHT, plain_tabs};

/// The key of a line with a command that a document has no place for, among what is WordStar's own.
pub(crate) const LINE: &str = "line";

/// The font and the size of a text that names none.
pub(crate) const FONT: &str = "Courier";
pub(crate) const SIZE: Length = Length::points(12);
/// How far tab stops are apart in WordStar if a text has none of its own: half an inch.
pub(crate) const EACH_TAB: Length = Length::points(36);
/// Two places that are not further apart are the same: half a column.
const NEAR: Length = Length::from_smallest(45_720);

pub(crate) fn is_near(a: Length, b: Length) -> bool {
    (a.smallest() - b.smallest()).abs() <= NEAR.smallest()
}

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts_within(&mut budget)?;
    let document = Document {
        default_chars: CharProps { font: Some(FONT.into()), size: Some(SIZE), ..CharProps::default() },
        default_tab: Some(EACH_TAB),
        ..Document::default()
    };
    let mut reader = Reader {
        version: parts.version,
        styles: Vec::new(),
        document,
        budget,
        losses: Losses::new(),
        place: 0,
        justified: Alignment::Left,
        last: None,
        widest: 0,
        notes_begun: [false; 2],
    };
    for _ in 0..parts.damaged {
        reader.losses.add(What::Damage, How::Dropped, Place::Document);
    }
    reader.document(&parts)?;
    Ok((reader.document, reader.losses))
}

/// A style of the file, and which one of the document it is, if it has a name.
struct Known {
    style: file::Style,
    id: Option<StyleId>,
}

struct Reader {
    version: Version,
    styles: Vec<Known>,
    document: Document,
    budget: Budget,
    losses: Losses,
    /// Where in the text the reader is.
    place: usize,
    /// How the lines of a text stand that does not say it.
    justified: Alignment,
    /// The look of the last letters, and what that comes to.
    last: Option<(Look, CharProps)>,
    /// The longest line so far, which is paid for.
    widest: usize,
    /// Whether there was a footnote yet, and an endnote.
    notes_begun: [bool; 2],
}

/// A text that is being read: the main one or that of a note.
struct Flow {
    settings: Settings,
    is_main: bool,
    blocks: Vec<Block>,
    open: Option<Open>,
    /// A new page or a new column starts with what comes next.
    new_page: bool,
    new_column: bool,
    /// Something of the pages is not as it was at the last paragraph, and the number that the next page gets.
    has_new_sheet: bool,
    page_number: Option<u32>,
    /// Commands that go with the next paragraph.
    own: Vec<Own>,
}

/// The paragraph that is being read.
#[derive(Default)]
struct Open {
    paragraph: Paragraph,
    /// What held where its text began.
    settings: Option<Box<Settings>>,
    /// How many lines without text WordStar put in since the last one with text, if that one goes on.
    soft: Option<usize>,
    /// The least of those between two lines.
    between: Option<usize>,
    /// Where WordStar let the first line begin, and the lines after it.
    first: Option<Length>,
    next: Option<Length>,
    /// There is a second line.
    has_more: bool,
    /// The last letter, and whether the next one is printed over it.
    last: Option<char>,
    is_over: bool,
    /// Where tabs went, and stops that the text has beside those of the settings.
    went: Vec<Length>,
    stops: Vec<TabStop>,
    /// How a tab at its start sets it, with where that goes and its letter.
    aligned: Option<(Alignment, Length, u8)>,
}

/// How many places of tabs a paragraph may have.
const MOST_STOPS: usize = 64;

impl Reader {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Byte(self.place as u64));
    }

    fn document(&mut self, parts: &Parts<'_>) -> Result<(), Error> {
        self.justified = self.look_at_lines(&parts.text)?;
        self.known_styles(parts)?;
        let mut flow = Flow::new(true, self.version);
        // The header is before the text.
        let start = if parts.version == Version::Old { 0 } else { 128 };
        self.text(&parts.text, start, &mut flow)?;
        let has_rest = flow.new_page || flow.new_column || !flow.own.is_empty();
        if has_rest || self.document.sections.is_empty() {
            self.start(&mut flow)?;
            self.finish(&mut flow)?;
        } else if flow.has_new_sheet {
            let sheet = self.sheet(&flow.settings)?;
            if !self.is_last_sheet(&sheet) {
                self.lose(What::Section, How::Dropped);
            }
        }
        self.last_section().blocks = flow.blocks;
        self.edges()
    }

    /// The last section, but for its text, start and page number if it is compared with a new one.
    fn last_section(&mut self) -> &mut Section {
        if self.document.sections.is_empty() {
            self.document.sections.push(Section::default());
        }
        let last = self.document.sections.len() - 1;
        &mut self.document.sections[last]
    }

    /// Whether the pages of the last section are the same, however it starts.
    fn is_last_sheet(&mut self, sheet: &Section) -> bool {
        let last = self.last_section();
        let Section { page, columns, headers, footers, .. } = sheet;
        (page, columns, headers, footers) == (&last.page, &last.columns, &last.headers, &last.footers)
    }

    /// Whether WordStar filled the lines of a text: then it put spaces in most of those that go on.
    fn look_at_lines(&mut self, text: &[u8]) -> Result<Alignment, Error> {
        self.budget.work(text.len())?;
        let [mut lines, mut filled] = [0usize; 2];
        let (mut has_text, mut is_filled) = (false, false);
        for (_, code) in codes(text, self.version) {
            match code {
                Code::Letter(byte) => has_text |= byte != b' ',
                Code::Extended(_) => has_text = true,
                Code::SoftSpace => is_filled |= has_text,
                Code::Return { soft } => {
                    lines += usize::from(soft && has_text);
                    filled += usize::from(soft && is_filled);
                    (has_text, is_filled) = (false, false);
                }
                _ => {}
            }
        }
        Ok(if filled * 2 > lines { Alignment::Justify } else { Alignment::Left })
    }

    /// Makes the styles of the document.
    fn known_styles(&mut self, parts: &Parts<'_>) -> Result<(), Error> {
        for style in &parts.styles {
            self.budget.memory(size_of::<Style>() + size_of::<Known>() + 256)?;
            let name: String = style.name.iter().map(|&byte| letters::character(byte, PC)).collect();
            let id = (!name.is_empty()).then_some(StyleId(self.document.styles.len() as u32));
            if id.is_some() {
                let (chars, paras) = settings::of_style(style);
                let kind = StyleKind::Paragraph;
                self.document.styles.push(Style { name, kind, chars, paras, ..Style::default() });
            }
            self.styles.push(Known { style: style.clone(), id });
        }
        Ok(())
    }

    /// Goes through a text that starts at this place of the file.
    fn text(&mut self, text: &[u8], start: usize, flow: &mut Flow) -> Result<(), Error> {
        let mut line: Vec<(usize, Code<'_>)> = Vec::new();
        let mut from = 0;
        let mut all = codes(text, self.version);
        loop {
            let next = all.next();
            let end = match next {
                Some((_, end @ (Code::Return { .. } | Code::Overprint))) => Some(end),
                None => None,
                Some((at, code)) => {
                    line.push((at, code));
                    continue;
                }
            };
            let to = next.map_or(all.place(), |(at, _)| at);
            self.place = start + from;
            if line.len() > self.widest {
                // The buffer grows by doubling.
                self.budget.memory(2 * (line.len() - self.widest) * size_of::<(usize, Code<'_>)>())?;
                self.widest = line.len();
            }
            self.budget.work(1 + line.len())?;
            // The last line has no return, and is none if nothing is in it.
            if end.is_some() || !line.is_empty() {
                match self.command_of(&line) {
                    Some(name) => self.command(name, &text[from..to], &line, start, flow)?,
                    None => self.line(&line, end, start, flow)?,
                }
            }
            line.clear();
            from = all.place();
            if end.is_none() {
                break;
            }
        }
        if flow.open.is_some() {
            self.finish(flow)?;
        }
        Ok(())
    }

    /// What letters look like, beyond what the style says.
    fn chars(&mut self, look: Look) -> Result<CharProps, Error> {
        if let Some((_, props)) = self.last.as_ref().filter(|last| last.0 == look) {
            return Ok(props.clone());
        }
        self.budget.work(16)?;
        let base = self.document.chars_at(&CharProps::default(), None, look.style);
        let props = look.props().beyond(&base, &Look::plain());
        self.last = Some((look, props.clone()));
        Ok(props)
    }

    /// Works out the right edges, now that it is known where most lines end: a paragraph has the place where its own do.
    fn edges(&mut self) -> Result<(), Error> {
        let mut first = None;
        let has_even = self.document.even_pages_differ;
        for number in 0..self.document.sections.len() {
            let section = &mut self.document.sections[number];
            // If they differ somewhere they are said everywhere.
            for bands in [&mut section.headers, &mut section.footers] {
                if has_even && bands.even.is_none() {
                    let blocks = bands.other.iter().flatten().count();
                    self.budget.memory(blocks * 4 * size_of::<Paragraph>())?;
                    bands.even = bands.other.clone();
                }
            }
            let ends = |block: &Block| match block {
                Block::Paragraph(p) if !p.inlines.is_empty() => p.props.right,
                _ => None,
            };
            let mut all: Vec<Length> = section.blocks.iter().filter_map(ends).collect();
            self.budget.work(8 * all.len())?;
            all.sort_unstable();
            let most = all.chunk_by(|a, b| a == b).max_by_key(|same| same.len()).map(|same| same[0]);
            let count = i64::from(section.columns.count.max(1));
            let gaps = section.columns.gap.scaled(count - 1, 1);
            let room = section.page.width - section.page.margins.left - gaps;
            // No further than there is paper, in whole hundredths of an inch.
            let hundredth = Length::PER_INCH / 100;
            let all = Length::from_smallest(room.smallest() / count / hundredth * hundredth);
            let edge = most.unwrap_or(RIGHT).min(all);
            section.page.margins.right = (room - edge.scaled(count, 1)).max(Length::ZERO);
            first.get_or_insert(edge);
            let mut blocks = std::mem::take(&mut section.blocks);
            self.paragraphs(&mut blocks, edge)?;
            self.document.sections[number].blocks = blocks;
        }
        let edge = first.unwrap_or(RIGHT);
        for style in &mut self.document.styles {
            style.paras.right = style.paras.right.map(|right| edge - right);
        }
        for number in 0..self.document.notes.len() {
            let mut blocks = std::mem::take(&mut self.document.notes[number].blocks);
            self.paragraphs(&mut blocks, edge)?;
            self.document.notes[number].blocks = blocks;
        }
        Ok(())
    }

    /// Leaves of the properties what the styles do not say, with the right edge from that of the text.
    fn paragraphs(&mut self, blocks: &mut [Block], edge: Length) -> Result<(), Error> {
        let plain = settings::plain_paras();
        for block in blocks {
            self.budget.work(16)?;
            let Block::Paragraph(p) = block else { continue };
            let mut base = self.document.paras_at(&ParaProps::default(), p.style);
            base.right = base.right.map(|right| edge - right);
            let page_break_before = p.props.page_break_before;
            p.props.right = p.props.right.map(|right| edge - right);
            p.props = ParaProps { page_break_before, ..p.props.beyond(&base, &plain) };
        }
        Ok(())
    }
}

impl Open {
    fn is_after_break(&self) -> bool {
        matches!(self.paragraph.inlines.last(), Some(Inline { kind: InlineKind::Break(_), .. }))
    }
}

impl Flow {
    fn new(is_main: bool, version: Version) -> Flow {
        Flow {
            settings: Settings::new(version),
            is_main,
            blocks: Vec::new(),
            open: None,
            new_page: false,
            new_column: false,
            has_new_sheet: is_main,
            page_number: None,
            own: Vec::new(),
        }
    }
}
