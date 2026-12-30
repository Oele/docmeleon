//! From the frames of a file to a document.

mod bands;
mod sheet;

use std::collections::HashSet;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Block, CharProps, Document, Inline, InlineKind, LineSpacing, ParaProps, Paragraph, Section, Style,
    StyleId, TabStop,
};

use crate::file::{self, File};
use crate::frame::{
    FORMS, FRAMES, Frames, GRAPH, LIBRARY, Link, NUMBER_CELL, OUTLINE, SHEET, TEXT, TEXT_CELL,
};
use crate::letters::{Ruler, Sign, TAB, sign};
use crate::options::Options;
use crate::paper::Sizes;
use crate::paragraphs::{Lines, paragraphs};

/// All letters of the program are as wide. So high are they, and so much are lines apart.
const FONT: &str = "Courier New";
const SIZE: i64 = 12;
const NARROW_SIZE: i64 = 7;
const LINE: i64 = 12;
/// The lowest level that a heading can have.
const LEVELS: usize = 9;
/// Less letters are not a line.
const FEW_LETTERS: u8 = 20;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.to_bytes().len())?;
    let frames = Frames::new(file, &mut budget)?;
    let mut losses = Losses::new();
    if frames.is_damaged || file.blocks().next().is_none() {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    let sizes = Sizes::new(&Default::default(), None, None);
    let mut reader = Reader {
        frames: &frames,
        budget,
        losses,
        sizes,
        seen: HashSet::new(),
        styles: Vec::new(),
        headings: [None; LEVELS],
        blocks: Vec::new(),
        is_on_new_page: false,
        place: 0,
    };
    let document = match file.blocks().next() {
        Some(root) => reader.document(root)?,
        None => Document::default(),
    };
    for block in file.blocks() {
        let is_shown = matches!(
            block.kind,
            TEXT | GRAPH | FRAMES | FORMS | OUTLINE | SHEET | LIBRARY | TEXT_CELL | NUMBER_CELL
        );
        if is_shown && block.len > 0 && !reader.seen.contains(&block.number) {
            reader.place = block.place;
            reader.lose(What::Object, How::Dropped);
        }
    }
    Ok((document, reader.losses))
}

/// A frame, and how many others it is in.
struct Item<'a> {
    frame: file::Block<'a>,
    depth: usize,
    options: Options<'a>,
}

struct Reader<'a> {
    frames: &'a Frames<'a>,
    budget: Budget,
    losses: Losses,
    sizes: Sizes,
    /// The numbers of the blocks that were read.
    seen: HashSet<u16>,
    styles: Vec<Style>,
    headings: [Option<StyleId>; LEVELS],
    blocks: Vec<Block>,
    /// Whether what comes next begins on a new page.
    is_on_new_page: bool,
    /// Where in the file it is.
    place: usize,
}

impl<'a> Reader<'a> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Byte(self.place as u64));
    }

    /// The block with a number, once. Noughts and odd numbers stand for none.
    fn take(&mut self, number: u16) -> Result<Option<file::Block<'a>>, Error> {
        self.budget.work(1)?;
        if number == 0 || number % 2 == 1 {
            return Ok(None);
        }
        let block = self.frames.get(number).filter(|_| self.seen.insert(number));
        if block.is_none() {
            self.lose(What::Damage, How::Dropped);
        }
        self.budget.memory(2 * size_of::<u16>())?;
        Ok(block)
    }

    fn document(&mut self, root: file::Block<'a>) -> Result<Document, Error> {
        let items = self.outline(root)?;
        let first = items.iter().find(|item| item.options.has_pages());
        let options = first.map(|item| item.options.clone()).unwrap_or_default();
        let (width, tab) = self.usual(&items)?;
        self.sizes = Sizes::new(&options.paper, width, tab);

        let mut document = Document {
            default_chars: CharProps {
                font: Some(FONT.into()),
                size: Some(Length::points(if options.paper.is_narrow { NARROW_SIZE } else { SIZE })),
                ..CharProps::default()
            },
            default_paras: ParaProps {
                line_spacing: Some(LineSpacing::Exactly(Length::points(LINE))),
                ..ParaProps::default()
            },
            default_tab: Some(self.sizes.letters(self.sizes.tab.into())),
            ..Document::default()
        };
        let mut section = Section { page: self.sizes.page, ..Section::default() };
        let [header, footer] = options.bands;
        section.headers.other = self.band(header)?;
        section.footers.other = self.band(footer)?;
        for item in &items {
            self.place = item.frame.place;
            if item.options.has_pages() {
                if item.options.paper != options.paper {
                    self.lose(What::Section, How::Dropped);
                }
                let parts = item.options.bands.as_flattened().iter().flatten();
                self.budget.work(parts.map(|part| usize::from(part.len)).sum())?;
                let text = |band: Option<file::Block<'a>>| band.map(|block| self.frames.text(&block));
                let texts = |options: &Options<'a>| options.bands.map(|parts| parts.map(text));
                if item.options.has_bands() && texts(&item.options) != texts(&options) {
                    self.lose(What::Header, How::Dropped);
                }
            }
            if item.depth == 0 {
                document.info.title = self.title(&item.frame)?;
            }
            self.frame(item)?;
        }
        section.blocks = std::mem::take(&mut self.blocks);
        document.styles = std::mem::take(&mut self.styles);
        document.sections.push(section);
        Ok(document)
    }

    /// All frames in their order, each before those that are in it.
    fn outline(&mut self, root: file::Block<'a>) -> Result<Vec<Item<'a>>, Error> {
        self.seen.insert(root.number);
        let mut items = Vec::new();
        let mut waiting = vec![(root, 0)];
        while let Some((frame, depth)) = waiting.pop() {
            self.budget.depth(depth)?;
            self.budget.memory(size_of::<Item<'_>>())?;
            self.place = frame.place;
            if matches!(frame.kind, FRAMES | OUTLINE | LIBRARY) {
                let numbers = self.frames.numbers(&frame);
                let first = waiting.len();
                for number in numbers {
                    if let Some(inner) = self.take(number)? {
                        self.budget.memory(size_of::<(file::Block<'_>, usize)>())?;
                        waiting.push((inner, depth + 1));
                    }
                }
                waiting[first..].reverse();
            }
            let options = Options::of(&frame, self.frames, &mut self.budget)?;
            items.push(Item { frame, depth, options });
        }
        Ok(items)
    }

    /// The last column of most letters, and how far tab stops are apart for most tabs.
    fn usual(&mut self, items: &[Item<'a>]) -> Result<(Option<u8>, Option<u8>), Error> {
        let (mut widths, mut tabs) = ([0_u32; 256], [0_u32; 256]);
        for Item { frame, .. } in items.iter().filter(|item| item.frame.kind == TEXT) {
            let mut rest = self.frames.text(frame);
            self.budget.work(rest.len())?;
            let (ruler, tab) = self.frames.rulers(frame);
            let mut ruler = ruler.unwrap_or_default();
            while !rest.is_empty() {
                let (sign, len) = sign(rest, self.frames.is_early);
                match sign {
                    Sign::Paragraph(next) => ruler = next,
                    Sign::Letter(letter) => {
                        widths[usize::from(ruler.right)] += 1;
                        let tab = if ruler.tab > 0 { ruler.tab } else { tab };
                        tabs[usize::from(tab)] += u32::from(letter == TAB);
                    }
                    _ => {}
                }
                rest = &rest[len..];
            }
        }
        let most = |counts: &[u32; 256], is_right: &dyn Fn(u8) -> bool| {
            let counts = (0..=255).zip(counts).filter(|&(n, &count)| count > 0 && is_right(n));
            counts.max_by_key(|&(n, &count)| (count, n)).map(|(n, _)| n)
        };
        Ok((most(&widths, &|n| (FEW_LETTERS..255).contains(&n)), most(&tabs, &|n| n > 0)))
    }

    /// The paragraphs of a block, which has the ruler that is given at its beginning.
    fn paragraphs(
        &mut self,
        block: &file::Block<'a>,
        text: &'a [u8],
        ruler: Option<Ruler>,
    ) -> Result<Vec<Lines>, Error> {
        paragraphs(text, ruler, self.frames.is_early, block.place, &mut self.budget, &mut self.losses)
    }

    /// The lines of a name.
    fn label(&mut self, frame: &file::Block<'a>) -> Result<Vec<Lines>, Error> {
        let Some(label) = self.frames.linked(frame, Link::Label) else { return Ok(Vec::new()) };
        self.paragraphs(&label, self.frames.text(&label), None)
    }

    fn title(&mut self, root: &file::Block<'a>) -> Result<Option<String>, Error> {
        let mut title = String::new();
        for lines in self.label(root)? {
            for inline in lines.inlines {
                match inline.kind {
                    InlineKind::Text(text) => title.push_str(&text),
                    _ => title.push(' '),
                }
            }
            title.push(' ');
        }
        let title = title.trim();
        Ok((!title.is_empty()).then(|| title.to_owned()))
    }

    fn has_program(&self, frame: &file::Block<'a>) -> bool {
        self.frames.linked(frame, Link::Program).is_some_and(|program| program.len > 0)
    }

    fn frame(&mut self, item: &Item<'a>) -> Result<(), Error> {
        let Item { frame, depth, options } = item;
        self.is_on_new_page |= options.is_on_new_page;
        if options.has_more {
            self.lose(What::Section, How::Dropped);
        }
        for _ in 0..options.codes {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        if self.has_program(frame) {
            self.lose(What::Field, How::Dropped);
        }
        if *depth > 0 {
            self.heading(frame, *depth)?;
        }
        match frame.kind {
            TEXT => self.text(frame),
            SHEET => self.sheet(frame),
            GRAPH => {
                self.lose(What::Picture, How::Dropped);
                Ok(())
            }
            FRAMES | OUTLINE | LIBRARY => Ok(()),
            _ => {
                self.lose(What::Unknown, How::Dropped);
                Ok(())
            }
        }
    }

    /// The name of a frame, as a heading.
    fn heading(&mut self, frame: &file::Block<'a>, depth: usize) -> Result<(), Error> {
        let mut inlines = Vec::new();
        for lines in self.label(frame)? {
            if !inlines.is_empty() {
                inlines.push(Inline::new(InlineKind::LineBreak));
            }
            inlines.extend(lines.inlines);
        }
        let is_seen = |inline: &Inline| match &inline.kind {
            InlineKind::Text(text) => !text.trim().is_empty(),
            _ => false,
        };
        if !inlines.iter().any(is_seen) {
            return Ok(());
        }
        let level = depth.min(LEVELS);
        let id = match self.headings[level - 1] {
            Some(id) => id,
            None => {
                let id = StyleId(self.styles.len() as u32);
                self.styles.push(Style {
                    name: format!("Heading {level}"),
                    chars: CharProps { bold: Some(true), ..CharProps::default() },
                    paras: ParaProps {
                        outline_level: Some(level as u8),
                        keep_with_next: Some(true),
                        ..ParaProps::default()
                    },
                    ..Style::default()
                });
                self.headings[level - 1] = Some(id);
                id
            }
        };
        self.push(Paragraph { style: Some(id), inlines, ..Paragraph::default() })
    }

    fn push(&mut self, mut paragraph: Paragraph) -> Result<(), Error> {
        self.budget.memory(size_of::<Block>())?;
        if std::mem::take(&mut self.is_on_new_page) && !self.blocks.is_empty() {
            paragraph.props.page_break_before = Some(true);
        }
        self.blocks.push(Block::Paragraph(paragraph));
        Ok(())
    }

    fn text(&mut self, frame: &file::Block<'a>) -> Result<(), Error> {
        let text = self.frames.text(frame);
        if text.is_empty() {
            return Ok(());
        }
        let (ruler, tab) = self.frames.rulers(frame);
        for lines in self.paragraphs(frame, text, ruler)? {
            let ruler = lines.ruler.map(|ruler| if ruler.tab > 0 { ruler } else { Ruler { tab, ..ruler } });
            let props = ruler.map(|ruler| self.sizes.props(ruler, lines.has_tabs())).unwrap_or_default();
            self.budget.memory(props.tabs.as_ref().map_or(0, |tabs| tabs.len() * size_of::<TabStop>()))?;
            self.push(Paragraph { props, inlines: lines.inlines, ..Paragraph::default() })?;
        }
        Ok(())
    }
}
