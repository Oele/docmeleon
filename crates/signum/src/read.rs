//! From letters on pages to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, Unit, What};
use docmeleon_text::{
    Alignment, Bands, Block, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Page,
    ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Position, Section, Sides, TabKind,
    TabLeader, TabStop, Underline,
};

use crate::bands::{PAGE_NUMBER, Run, runs};
use crate::file::{self, File, Placed};
use crate::letters::PARTED;
use crate::lines::{Cell, Height, TextLine};
use crate::pages::{PageText, TALL, pages};
use crate::paragraphs::{Group, Grouper, Rule, tab_room};
use crate::pictures::{size, unpack};
use crate::widths::{BLANK, Widths};

/// What places are counted in, across and down.
const ACROSS: Unit = Unit::per_inch(90);
const DOWN: Unit = Unit::per_inch(54);
/// The paper is not in the file. It is taken for A4, in those units.
const A4: [i32; 2] = [744, 631];
/// The least margin of a larger page.
const EDGE: i32 = 18;
/// The bits of a letter that is small, italic and bold.
const SMALL: u8 = 0x01;
const ITALIC: u8 = 0x04;
const BOLD: u8 = 0x08;
/// The size of letters if their widths do not tell it, and the least and the most that they may tell, in half points.
const SIZE: i64 = 20;
const SIZES: std::ops::RangeInclusive<i64> = 8..=144;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.to_bytes().len())?;
    let mut losses = Losses::new();
    let settings = file.settings();
    let widths = Widths::of(file, settings, &mut budget)?;
    let pitch = match settings.pitch {
        0 => 11,
        pitch => i32::from(pitch.clamp(4, 200)),
    };
    for chunk in file.chunks() {
        budget.work(1)?;
        if !chunk.is_whole {
            losses.add(What::Damage, How::Dropped, Place::Byte(chunk.place as u64));
        }
    }
    let pages = pages(file, &widths, pitch, &mut budget, &mut losses)?;
    if pages.is_empty() {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    let pictures = Pictures::of(file, &mut budget)?;
    let mut reader = Reader {
        budget,
        losses,
        widths,
        pitch,
        default: CharProps::default(),
        looks: HashMap::new(),
        pictures,
    };
    let mut document = reader.document(pages)?;
    let Reader { mut losses, pictures, looks, .. } = reader;
    // Those that are on no page.
    for _ in pictures.packed.iter().zip(&pictures.known).filter(|(_, known)| known.is_none()) {
        losses.add(What::Picture, How::Dropped, Place::Document);
    }
    document.pictures = pictures.done;
    // Sizes are worked out from the widths of the letters.
    for _ in 0..looks.keys().map(|look| look.0).collect::<std::collections::HashSet<_>>().len() {
        losses.add(What::Font, How::Approximated, Place::Document);
    }
    if document.sections.is_empty() {
        document.sections.push(Section { blocks: empty(), ..Section::default() });
    }
    Ok((document, losses))
}

fn empty() -> Vec<Block> {
    vec![Block::Paragraph(Paragraph::default())]
}

fn across(n: i32) -> Length {
    Length::new(n.into(), ACROSS)
}

fn down(n: i32) -> Length {
    Length::new(n.into(), DOWN)
}

/// A length that is worth saying.
fn some(length: Length) -> Option<Length> {
    Some(length).filter(|&length| length != Length::ZERO)
}

/// The font of a letter, and its bits.
type Look = (u8, u8);

struct Reader<'a> {
    budget: Budget,
    losses: Losses,
    widths: Widths,
    /// How far lines are apart where nothing else is said.
    pitch: i32,
    default: CharProps,
    /// What letters look like.
    looks: HashMap<Look, CharProps>,
    pictures: Pictures<'a>,
}

/// The pictures of a file, and what became of each.
struct Pictures<'a> {
    packed: Vec<&'a [u8]>,
    /// None if it was not looked at yet, and then none if it is damaged.
    known: Vec<Option<Option<PictureId>>>,
    done: Vec<Picture>,
}

impl<'a> Pictures<'a> {
    fn of(file: &'a File<'_>, budget: &mut Budget) -> Result<Pictures<'a>, Error> {
        let mut packed = Vec::new();
        for picture in file.pictures() {
            budget.memory(size_of::<(&[u8], Option<Option<PictureId>>, Picture)>())?;
            packed.push(picture);
        }
        Ok(Pictures { known: vec![None; packed.len()], packed, done: Vec::new() })
    }

    /// One of them, and its size in dots.
    fn get(&mut self, at: u16, budget: &mut Budget) -> Result<Option<(PictureId, [u16; 2])>, Error> {
        let at = usize::from(at);
        let (Some(packed), Some(known)) = (self.packed.get(at), self.known.get_mut(at)) else {
            return Ok(None);
        };
        if known.is_none() {
            let data = unpack(packed, budget)?;
            *known = Some(data.map(|data| {
                self.done.push(Picture { kind: PictureKind::Dib, data: data.into() });
                PictureId(self.done.len() as u32 - 1)
            }));
        }
        Ok(known.flatten().map(|id| (id, size(packed))))
    }
}

impl Reader<'_> {
    fn document(&mut self, mut pages: Vec<PageText>) -> Result<Document, Error> {
        let mut document = Document::default();
        let mut counts: HashMap<Look, usize> = HashMap::new();
        for cell in pages.iter().flat_map(|page| &page.body).flat_map(|line| &line.cells) {
            *counts.entry((cell.font, cell.look)).or_default() += 1;
        }
        let most = counts.into_iter().max_by_key(|&((font, look), count)| (count, !font, !look));
        if let Some((look, _)) = most {
            self.default = self.look(look);
        }
        document.default_chars = self.default.clone();
        document.default_paras.line_spacing = Some(self.spacing(self.pitch, self.size(&self.default)));
        document.default_tab = Some(Length::points(36));
        let runs = runs(&pages, &mut self.budget)?;
        let has_bands = runs.iter().any(|run| !run.is_empty());
        let mut runs = runs.into_iter().peekable();
        // The number that the next page has if nothing is said.
        let mut number = 1;
        while let Some(run) = runs.next() {
            // One page with another header is the first page of the pages behind it.
            let next = runs
                .next_if(|next| run.pages.len() == 1 && next.number.checked_sub(1) == Some(run.number))
                .filter(|_| has_bands);
            let range = run.pages.start..next.as_ref().unwrap_or(&run).pages.end;
            let texts: Vec<PageText> = pages[range.clone()].iter_mut().map(std::mem::take).collect();
            let first = texts[0].page;
            let mut section = Section {
                page: paper(&first),
                first_page: Some(run.number).filter(|&said| said != number),
                first_page_differs: next.is_some(),
                ..Section::default()
            };
            number = run.number.saturating_add(range.len() as u32);
            if has_bands {
                section.headers = self.bands(&run, next.as_ref(), &first, |run| &run.header)?;
                section.footers = self.bands(&run, next.as_ref(), &first, |run| &run.footer)?;
            }
            let groups = Grouper::new(self.rule(&first)).groups(texts.into_iter(), &mut self.budget)?;
            for group in &groups {
                let paragraph = if group.pictures.is_empty() {
                    self.paragraph(group, &first)?
                } else {
                    self.shown(group, &first)?
                };
                section.blocks.push(Block::Paragraph(paragraph));
            }
            document.sections.push(section);
        }
        Ok(document)
    }

    fn rule(&self, page: &file::Page) -> Rule {
        let [left, right] = margins(page);
        Rule { pitch: self.pitch, left, right }
    }

    /// The header or the footer of a section.
    fn bands(
        &mut self,
        run: &Run,
        next: Option<&Run>,
        page: &file::Page,
        lines: impl Fn(&Run) -> &[TextLine],
    ) -> Result<Bands, Error> {
        let mut band = |run: &Run| self.band(lines(run), page).map(Some);
        Ok(match next {
            Some(next) => Bands { first: band(run)?, other: band(next)?, even: None },
            None => Bands { other: band(run)?, ..Bands::default() },
        })
    }

    fn band(&mut self, lines: &[TextLine], page: &file::Page) -> Result<Vec<Block>, Error> {
        if lines.is_empty() {
            return Ok(empty());
        }
        let mut grouper = Grouper::new(self.rule(page));
        let mut blocks = Vec::new();
        let mut last: Option<i32> = None;
        for line in lines {
            let far = last.map_or(self.pitch, |last| line.y.saturating_sub(last));
            last = Some(line.y);
            let mut paragraph = self.paragraph(&grouper.alone(line.clone()), page)?;
            if far != self.pitch {
                let exact = LineSpacing::Exactly(down(far.clamp(2, 200)));
                paragraph.props.line_spacing = Some(exact);
            }
            blocks.push(Block::Paragraph(paragraph));
        }
        Ok(blocks)
    }

    /// What letters of a font look like with some bits.
    fn look(&mut self, (font, bits): Look) -> CharProps {
        let widths = &self.widths;
        let make = || {
            let half_points = widths.size(font).map_or(SIZE, |size| i64::from(size) * 16 / 100);
            let half_points = half_points.clamp(*SIZES.start(), *SIZES.end());
            let size = Length::new(half_points, Unit::HALF_POINT);
            let (part, whole) = match bits & (TALL | Cell::WIDE) {
                0 if bits & SMALL != 0 => (7, 10),
                0 => (1, 1),
                TALL | Cell::WIDE => (3, 2),
                _ => (2, 1),
            };
            let size = Length::new(size.scaled(part, whole).in_units(Unit::HALF_POINT), Unit::HALF_POINT);
            let name = widths.fonts.get(usize::from(font)).map(|font| font.name.as_str());
            CharProps {
                font: name.filter(|name| !name.is_empty()).map(Into::into),
                size: Some(size),
                bold: (bits & BOLD != 0).then_some(true),
                italic: (bits & ITALIC != 0).then_some(true),
                ..CharProps::default()
            }
        };
        self.looks.entry((font, bits)).or_insert_with(make).clone()
    }

    fn size(&self, props: &CharProps) -> Length {
        props.size.unwrap_or_default()
    }

    /// Lines that are so far apart. If letters are larger than that, a line is higher.
    fn spacing(&self, far: i32, size: Length) -> LineSpacing {
        let far = down(far);
        if size <= far { LineSpacing::Exactly(far) } else { LineSpacing::AtLeast(far) }
    }

    fn paragraph(&mut self, group: &Group, page: &file::Page) -> Result<Paragraph, Error> {
        self.budget.memory(size_of::<Paragraph>())?;
        let [left, right] = margins(page);
        let shape = group.shape;
        let mut props = ParaProps {
            alignment: Some(shape.alignment).filter(|&alignment| alignment != Alignment::Left),
            left: some(across(shape.left - left)),
            first_line: some(across(shape.first - shape.left)),
            right: some(across(right - shape.right)),
            above: some(down(group.above)),
            page_break_before: group.starts_page.then_some(true),
            ..ParaProps::default()
        };
        let mut inlines = Inlines::default();
        let mut largest = Length::ZERO;
        for (at, line) in group.lines.iter().enumerate() {
            self.budget.work(line.cells.len())?;
            let next = group.lines.get(at + 1);
            self.line(line, next, left, right, &mut inlines, &mut props)?;
            for cells in line.cells.chunk_by(|one, next| (one.font, one.look) == (next.font, next.look)) {
                largest = largest.max(self.look((cells[0].font, cells[0].look)).size.unwrap_or_default());
            }
        }
        let far = match group.lines.as_slice() {
            [first, second, ..] if second.y > first.y => (second.y - first.y).max(self.pitch / 2),
            _ => self.pitch,
        };
        if far != self.pitch || largest > down(far) {
            props.line_spacing = Some(self.spacing(far, largest));
        }
        inlines.end();
        let mark = match group.lines.first().and_then(|line| line.cells.first()) {
            Some(cell) => self.look((cell.font, cell.look)).without(&self.default),
            None => CharProps::default(),
        };
        Ok(Paragraph { props, inlines: inlines.done, mark, ..Paragraph::default() })
    }

    /// A paragraph of pictures.
    fn shown(&mut self, group: &Group, page: &file::Page) -> Result<Paragraph, Error> {
        self.budget.memory(size_of::<Paragraph>())?;
        let [left, right] = margins(page);
        let mut inlines = Inlines::default();
        let mut tabs = Vec::new();
        let mut start = None;
        for picture in &group.pictures {
            let placed = picture.placed;
            let Some(shown) = self.placed(&placed)? else {
                self.losses.add(What::Picture, How::Dropped, Place::Byte(placed.place as u64));
                continue;
            };
            if picture.is_among {
                self.losses.add(What::Picture, How::Approximated, Place::Byte(placed.place as u64));
            }
            self.budget.memory(2 * size_of::<Inline>() + size_of::<TabStop>())?;
            let x = i32::from(placed.x);
            if start.is_some() {
                let position = across(x - left);
                tabs.push(TabStop { position, kind: TabKind::Left, leader: TabLeader::None });
                inlines.push(InlineKind::Tab);
            }
            start = start.or(Some(x));
            inlines.push(InlineKind::Picture(shown));
        }
        let end =
            group.pictures.last().map_or(0, |last| i32::from(last.placed.x) + i32::from(last.placed.width));
        let start = start.unwrap_or(left);
        let is_centred = group.pictures.len() == 1 && ((start + end) - (left + right)).abs() <= 6;
        let props = ParaProps {
            alignment: is_centred.then_some(Alignment::Center),
            left: some(across(start - left)).filter(|_| !is_centred),
            above: some(down(group.above)),
            // It has to be as high as the pictures.
            line_spacing: Some(LineSpacing::AtLeast(down(self.pitch))),
            page_break_before: group.starts_page.then_some(true),
            tabs: Some(tabs).filter(|tabs| !tabs.is_empty()),
            ..ParaProps::default()
        };
        Ok(Paragraph { props, inlines: inlines.done, ..Paragraph::default() })
    }

    /// A picture in the size that it has on its page, or nothing if it is not there.
    fn placed(&mut self, placed: &Placed) -> Result<Option<PlacedPicture>, Error> {
        let Some((id, size)) = self.pictures.get(placed.picture, &mut self.budget)? else { return Ok(None) };
        let [left, top, wide, high] = placed.shown.map(i64::from);
        let [all_wide, all_high] = size.map(i64::from);
        let [width, height] = [(placed.width, 90), (placed.height, 108)]
            .map(|(length, per_inch)| Length::new(length.into(), Unit::per_inch(per_inch)));
        if width <= Length::ZERO || height <= Length::ZERO {
            return Ok(Some(PlacedPicture::new(id)));
        }
        let cut = |from: i64, len: i64, all: i64, shown: Length| {
            let is_part = len > 0 && from + len <= all;
            if is_part {
                [from, all - from - len].map(|dots| shown.scaled(dots, len))
            } else {
                [Length::ZERO; 2]
            }
        };
        let [left, right] = cut(left, wide, all_wide, width);
        let [top, bottom] = cut(top, high, all_high, height);
        Ok(Some(PlacedPicture {
            width: Some(width),
            height: Some(height),
            crop: Sides { top, right, bottom, left },
            ..PlacedPicture::new(id)
        }))
    }

    /// Adds a line to a paragraph. `next` is the one that it goes on in.
    fn line(
        &mut self,
        line: &TextLine,
        next: Option<&TextLine>,
        left: i32,
        right: i32,
        inlines: &mut Inlines,
        props: &mut ParaProps,
    ) -> Result<(), Error> {
        let tab = tab_room(line);
        let starts: Vec<usize> =
            (1..line.cells.len()).filter(|&at| line.cells[at - 1].room(&line.cells[at]) >= tab).collect();
        let mut starts = starts.into_iter().peekable();
        let mut look = None;
        for (at, cell) in line.cells.iter().enumerate() {
            let now = (cell.font, cell.look, cell.height, cell.is_underlined);
            let new = if look == Some(now) { None } else { Some(self.props(cell)) };
            if starts.next_if_eq(&at).is_some() {
                let end = starts.peek().map(|&next| line.cells[next - 1].end);
                self.budget.memory(size_of::<Inline>() + size_of::<TabStop>())?;
                props.tabs.get_or_insert_default().push(stop([cell.x, line.end()], end, [left, right]));
                inlines.push(InlineKind::Tab);
            } else if at > 0 && line.cells[at - 1].room(cell) >= BLANK {
                inlines.text.push(' ');
            }
            if let Some(new) = new {
                self.budget.memory(size_of::<Inline>())?;
                inlines.end();
                inlines.props = new;
                look = Some(now);
            }
            match cell.letter {
                PAGE_NUMBER => {
                    let field = Field { kind: FieldKind::PageNumber, result: Vec::new() };
                    inlines.push(InlineKind::Field(field));
                }
                PARTED if at + 1 == line.cells.len() && next.is_some() => {}
                PARTED => inlines.text.push('-'),
                letter => inlines.text.push(letter),
            }
        }
        if let Some(next) = next
            && !joins(line, next)
        {
            inlines.text.push(' ');
        }
        Ok(())
    }

    fn props(&mut self, cell: &Cell) -> CharProps {
        // Small letters above or below the line are what a program makes of those itself.
        let look = if cell.height == Height::On { cell.look } else { cell.look & !SMALL };
        let mut props = self.look((cell.font, look)).without(&self.default);
        let has = |props: &CharProps| (props.bold, props.italic);
        let (bold, italic) = has(&self.default);
        props.bold = props.bold.or((bold == Some(true) && look & BOLD == 0).then_some(false));
        props.italic = props.italic.or((italic == Some(true) && look & ITALIC == 0).then_some(false));
        props.position = match cell.height {
            Height::On => None,
            Height::Above => Some(Position::Super),
            Height::Below => Some(Position::Sub),
        };
        props.underline = cell.is_underlined.then_some(Underline::Single);
        props
    }
}

/// Whether no blank is between a line and the next one: a word is parted there, or it has a hyphen of its own.
fn joins(line: &TextLine, next: &TextLine) -> bool {
    match line.cells.as_slice() {
        [.., Cell { letter: PARTED, .. }] => true,
        [.., before, Cell { letter: '-', .. }] if before.letter.is_alphabetic() => {
            let word: String =
                next.parts(BLANK).next().unwrap_or_default().iter().map(|cell| cell.letter).collect();
            // The first of two words that share an end: "Vor- und Nachname".
            word.starts_with(char::is_alphabetic)
                && !matches!(word.as_str(), "und" | "oder" | "bzw." | "en" | "of" | "and" | "or")
        }
        _ => false,
    }
}

/// The tab stop for letters that stand at a place of their own. `end` is where they end if there are others behind them.
fn stop([start, line_end]: [i32; 2], end: Option<i32>, [left, right]: [i32; 2]) -> TabStop {
    const SAME: i32 = 3;
    let middle = (left + right) / 2;
    let (place, kind) = match end {
        Some(end) if ((start + end) / 2 - middle).abs() <= SAME => (middle, TabKind::Center),
        None if (line_end - right).abs() <= SAME => (right, TabKind::Right),
        _ => (start, TabKind::Left),
    };
    TabStop { position: across(place - left), kind, leader: TabLeader::None }
}

/// The inlines of a paragraph, of which the last text may go on.
#[derive(Default)]
struct Inlines {
    done: Vec<Inline>,
    text: String,
    props: CharProps,
}

impl Inlines {
    /// Ends the text.
    fn end(&mut self) {
        if self.text.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.text);
        match self.done.last_mut() {
            Some(Inline { kind: InlineKind::Text(last), props, .. }) if *props == self.props => {
                last.push_str(&text);
            }
            _ => self.done.push(Inline { props: self.props.clone(), ..Inline::new(InlineKind::Text(text)) }),
        }
    }

    fn push(&mut self, kind: InlineKind) {
        self.end();
        self.done.push(Inline { props: self.props.clone(), ..Inline::new(kind) });
    }
}

/// The margins of a page, from the left edge.
fn margins(page: &file::Page) -> [i32; 2] {
    /// If a page has none that can be.
    const USUAL: i32 = 567;
    let [left, right] = [page.left, page.right].map(i32::from);
    if (left + 45..=2000).contains(&right) { [left, right] } else { [0, USUAL] }
}

/// The paper and its margins. A file has the page without the edges that are not printed, and they are taken for the same on both sides.
fn paper(page: &file::Page) -> Page {
    let [left, right] = margins(page);
    let [height, header, footer] = [page.height, page.header, page.footer].map(i32::from);
    let height = if (100..=2000).contains(&height) && header + footer < height { height } else { 561 };
    let (header, footer) = if height == i32::from(page.height) { (header, footer) } else { (0, 0) };
    let [wide, high] = [(right + left, A4[0]), (height, A4[1])]
        .map(|(used, paper)| if used + 2 * EDGE > paper { used + 2 * EDGE } else { paper });
    let [beside, over] = [(wide - right - left) / 2, (high - height) / 2];
    let is_a4 = [wide, high] == A4;
    Page {
        // A4 is not whole in these units.
        width: if is_a4 { Length::from_smallest(210 * MILLIMETRE) } else { across(wide) },
        height: if is_a4 { Length::from_smallest(297 * MILLIMETRE) } else { down(high) },
        margins: Sides {
            left: across(beside + left),
            right: across(wide - beside - right),
            top: down(over + header),
            bottom: down(over + footer),
        },
        gutter: Length::ZERO,
        header: down(over),
        footer: down(over),
    }
}

const MILLIMETRE: i64 = 36_000;
