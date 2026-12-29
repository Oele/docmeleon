//! From a file to a document.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Rgb, What};
use docmeleon_packing::{language, windows_font};
use docmeleon_text::{
    Alignment, Bands, Block as TextBlock, Border, BorderKind, Borders, Break, Capitals, Cell, CharProps,
    Columns, Counter, Document, Field, FieldKind, Font as KnownFont, FontFamily, Inline, InlineKind, Item,
    Label, LabelPart, Level, LineSpacing, Lines, List, ListId, NumberKind, Page, ParaProps, Paragraph,
    Picture, PictureId, PlacedPicture, Position, Row, RowHeight, Section, Sides, Strike, Style as TextStyle,
    StyleId, StyleKind, TabKind, TabLeader, TabStop, Table as TextTable, Underline,
};

use super::block::{Block, Value};
use super::file::{
    Content, EMU, File, Font, Object, Paragraph as Read, Shown, Source, Story, Style, Table, Words, object_of,
};
use crate::objects::Image;

/// The size of letters if nothing says it: the first style of all files does.
const SIZE: Length = Length::points(10);
/// The font that signs before the items of lists are of.
const SIGNS: &str = "Wingdings";
/// How much of a colour is mixed into the one behind it, in percents, by the number of the pattern. Those from 14 on are lines
/// and the like.
const PATTERNS: [u32; 14] = [0, 100, 5, 10, 20, 25, 30, 40, 50, 60, 70, 75, 80, 90];

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts_within(&mut budget)?;
    let mut losses = Losses::new();
    for _ in 0..parts.damaged {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    for _ in 0..parts.bookmarks {
        losses.add(What::Bookmark, How::Dropped, Place::Document);
    }
    let tables = parts.frames.iter().enumerate().filter(|(_, frame)| frame.number(1) == Some(12));
    let of_tables = tables.filter_map(|(at, frame)| Some((object_of(frame)?, at))).collect();
    let mut reader = Reader {
        of_tables,
        fonts: Vec::new(),
        styles: parts.styles,
        stories: parts.stories.into_iter().map(Some).collect(),
        frames: parts.frames.into_iter().map(Some).collect(),
        tables: parts.tables.into_iter().map(|table| (table.number, table)).collect(),
        shown: parts.shown.into_iter().map(|Shown { source, image }| (source, image)).collect(),
        words: parts.words.into_iter().map(|words| (words.number, words)).collect(),
        pictures: HashMap::new(),
        lists: HashMap::new(),
        counter: Counter::new(),
        last_item: None,
        last: Default::default(),
        document: Document::default(),
        losses,
        budget,
        paragraph: 0,
    };
    reader.document(&parts.document, parts.fonts)?;
    Ok((reader.document, reader.losses))
}

/// A font as text needs it.
struct Letters {
    name: Arc<str>,
    has_signs: bool,
}

/// How letters look, as it was said and as it is.
#[derive(Clone, Default)]
struct LastLook {
    said: Arc<Block>,
    /// In a paragraph of a style with this font, if it says no other.
    style: usize,
    props: CharProps,
    has_signs: bool,
}

struct Reader {
    fonts: Vec<Letters>,
    styles: Vec<Style>,
    /// What was not come by yet.
    stories: Vec<Option<Story>>,
    frames: Vec<Option<Block>>,
    /// Which of the frames are of tables, by the numbers that the text has for these.
    of_tables: HashMap<u32, usize>,
    tables: HashMap<u32, Table>,
    shown: HashMap<Source, Image>,
    words: HashMap<u32, Words>,
    /// The pictures of the document that these are already.
    pictures: HashMap<Source, PictureId>,
    /// The lists, by what stands before their items.
    lists: HashMap<u32, ListId>,
    counter: Counter,
    /// The last item that was counted, and its number.
    last_item: Option<(ListId, u32)>,
    last: LastLook,
    document: Document,
    losses: Losses,
    budget: Budget,
    paragraph: u64,
}

fn length(block: &Block, number: u8) -> Option<Length> {
    Some(Length::new((block.number(number)? as i32).into(), EMU))
}

fn color(n: u32) -> Color {
    // In the highest byte is whether it is one at all.
    let [red, green, blue, 0] = n.to_le_bytes() else { return Color::Auto };
    Color::Rgb(Rgb::from_bytes([red, green, blue]))
}

/// A colour with a part of it over the one behind it.
fn mixed(pattern: u32, over: Color, behind: Color) -> Color {
    let percent = match PATTERNS.get(pattern as usize) {
        Some(0) => return Color::Auto,
        Some(&percent) => percent,
        None => 50,
    };
    let of = |color: Color, auto: u8| match color {
        Color::Rgb(rgb) => rgb.to_bytes(),
        _ => [auto; 3],
    };
    let (over, behind) = (of(over, 0), of(behind, 255));
    let mix = |at: usize| {
        ((u32::from(over[at]) * percent + u32::from(behind[at]) * (100 - percent) + 50) / 100) as u8
    };
    Color::Rgb(Rgb::from_bytes([mix(0), mix(1), mix(2)]))
}

/// A line, by the number of its kind and its width; none for 0. Whether the kind is known.
fn line(kind: u32, width: Length, color: Color) -> (Option<Border>, bool) {
    let (kind, is_known) = match kind {
        0 => return (None, true),
        1 | 2 => (BorderKind::Single, true),
        3 | 4 | 10 => (BorderKind::Double, true),
        6 | 7 => (BorderKind::Dotted, true),
        5 | 8 | 9 => (BorderKind::Dashed, true),
        _ => (BorderKind::Single, false),
    };
    (Some(Border { kind, width, color }), is_known)
}

/// The name of a style of the program's own: they have the numbers of those of Word, below zero.
fn own_name(number: i32) -> String {
    match number {
        -1 => "Normal".to_owned(),
        -10..=-2 => format!("Heading {}", -1 - number),
        -32 => "Header".to_owned(),
        -33 => "Footer".to_owned(),
        -63 => "Title".to_owned(),
        -67 => "Body Text".to_owned(),
        -75 => "Subtitle".to_owned(),
        _ => format!("Own style {}", number.unsigned_abs()),
    }
}

/// Whether there is only the end of a paragraph, or of some.
fn is_blank(blocks: &[TextBlock]) -> bool {
    blocks.iter().all(|block| matches!(block, TextBlock::Paragraph(paragraph) if paragraph.is_empty()))
}

impl Reader {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    fn document(&mut self, said: &Block, fonts: Vec<Font>) -> Result<(), Error> {
        for Font { name, family } in fonts {
            let mut known = KnownFont::by_name(&name);
            let family = FontFamily::from_windows(family);
            if family != FontFamily::Unknown && family != known.family && !name.is_empty() {
                (known.family, known.is_fixed) = (family, None);
                self.document.fonts.push(known);
            }
            self.fonts.push(Letters { has_signs: windows_font::has_signs(&name), name: name.into() });
        }
        self.document.default_chars = CharProps {
            font: self.fonts.first().map(|font| font.name.clone()),
            size: Some(SIZE),
            ..CharProps::default()
        };
        self.read_styles()?;

        let mut section = Section { page: self.page(said), ..Section::default() };
        if let Some(more @ 1..=20) = said.number(8) {
            section.columns = Columns { count: more as u16 + 1, ..section.columns };
        }
        if matches!(said.get(19), Some(Value::Part(..))) {
            // A picture behind each page.
            self.losses.add(What::Picture, How::Dropped, Place::Document);
        }
        let number = |stories: &[Option<Story>], kind: u32| {
            stories.iter().position(|story| story.as_ref().is_some_and(|story| story.kind == kind))
        };
        let (main, header, footer) =
            (number(&self.stories, 1), number(&self.stories, 6), number(&self.stories, 7));
        let mut main = self.story(main, 0)?;
        self.paragraph = 0;
        let [header, footer] = [self.story(header, 0)?, self.story(footer, 0)?]
            .map(|blocks| Some(blocks).filter(|blocks| !is_blank(blocks)));
        section.headers = Bands { other: header, ..Bands::default() };
        section.footers = Bands { other: footer, ..Bands::default() };

        let [mut before, after] = self.floating()?;
        if !before.is_empty() && is_blank(&main) {
            main.clear();
        }
        self.budget.memory((before.len() + after.len()) * size_of::<TextBlock>())?;
        before.append(&mut main);
        before.extend(after);
        section.blocks = before;
        // What nothing pointed at.
        for number in 0..self.stories.len() {
            let mut more = self.story(Some(number), 0)?;
            if !is_blank(&more) {
                self.lose(What::Object, How::Approximated);
                section.blocks.append(&mut more);
            }
        }
        if section.blocks.is_empty() {
            section.blocks.push(TextBlock::Paragraph(Paragraph::default()));
        }
        self.document.sections.push(section);
        Ok(())
    }

    fn page(&self, said: &Block) -> Page {
        let mut page = Page::default();
        let side = |number: u8, usual: Length| {
            length(said, number).filter(|&side| side >= Length::ZERO).unwrap_or(usual)
        };
        (page.width, page.height) = (side(0, page.width), side(1, page.height));
        page.margins = Sides {
            top: side(2, page.margins.top),
            left: side(3, page.margins.left),
            bottom: side(4, page.margins.bottom),
            right: side(5, page.margins.right),
        };
        for frame in self.frames.iter().flatten() {
            let place = length(frame, 5).zip(length(frame, 7));
            match (frame.number(1), place) {
                (Some(6), Some((top, _))) => page.header = top,
                (Some(7), Some((top, height))) => page.footer = page.height - top - height,
                _ => {}
            }
        }
        for place in [&mut page.header, &mut page.footer] {
            if *place < Length::ZERO || *place > page.height {
                *place = Page::default().header;
            }
        }
        page
    }

    fn read_styles(&mut self) -> Result<(), Error> {
        for number in 0..self.styles.len() {
            self.budget.memory(size_of::<TextStyle>())?;
            let style = &self.styles[number];
            let name = if style.name.is_empty() { own_name(style.number) } else { style.name.clone() };
            let level =
                u8::try_from(-1 - i64::from(style.number)).ok().filter(|level| matches!(level, 1..=9));
            let (letters, stand) = (style.letters.clone(), style.stand.clone());
            let (chars, _) = self.chars(&letters)?;
            let mut paras = self.paras(&stand, None)?;
            paras.outline_level = level;
            self.document.styles.push(TextStyle {
                name,
                kind: StyleKind::Paragraph,
                based_on: (number > 0).then_some(StyleId(0)),
                chars,
                paras,
                ..TextStyle::default()
            });
        }
        Ok(())
    }

    /// The text with a number, if it is not somewhere else already.
    fn story(&mut self, number: Option<usize>, depth: usize) -> Result<Vec<TextBlock>, Error> {
        let story = number.and_then(|number| self.stories.get_mut(number)?.take());
        self.blocks(story.map(|story| story.paragraphs).unwrap_or_default(), depth)
    }

    fn blocks(&mut self, paragraphs: Vec<Read>, depth: usize) -> Result<Vec<TextBlock>, Error> {
        // Another text does not count on.
        self.last_item = None;
        let mut out = Vec::new();
        for paragraph in &paragraphs {
            self.push(paragraph, &mut out, depth)?;
        }
        if let Some(TextBlock::Table(_)) = out.last() {
            out.push(TextBlock::Paragraph(Paragraph::default()));
        }
        Ok(out)
    }

    /// Adds a paragraph, and the tables that stand in it between what is around them.
    fn push(&mut self, read: &Read, out: &mut Vec<TextBlock>, depth: usize) -> Result<(), Error> {
        self.budget.memory(size_of::<TextBlock>())?;
        let style = read.stand.number(25).unwrap_or(0) as usize;
        let style = if style < self.styles.len() { style } else { 0 };
        let mut paragraph = Paragraph {
            style: (!self.styles.is_empty()).then_some(StyleId(style as u32)),
            props: self.paras(&read.stand, Some(style))?,
            ..Paragraph::default()
        };
        self.look(&read.end, style)?;
        paragraph.mark = self.last.props.clone();
        paragraph.label = self.label(&read.stand, &paragraph.mark)?;
        let mut has_table = false;
        for piece in &read.pieces {
            self.look(&piece.look, style)?;
            match &piece.content {
                Content::Text(text) => self.text(text, &mut paragraph)?,
                Content::Field => self.field(&piece.look, &mut paragraph)?,
                Content::Object(Some(Object { kind: 3, number, .. })) => {
                    if !paragraph.inlines.is_empty() {
                        let (inlines, label) =
                            (std::mem::take(&mut paragraph.inlines), paragraph.label.take());
                        out.push(TextBlock::Paragraph(Paragraph { inlines, label, ..paragraph.clone() }));
                    }
                    if let Some(table) = self.table(*number, depth + 1)? {
                        self.budget.memory(size_of::<TextBlock>())?;
                        out.push(TextBlock::Table(table));
                        has_table = true;
                    }
                }
                Content::Object(Some(object)) => {
                    self.picture(Source::Object(object.number), object.size.map(Some), &mut paragraph)?;
                }
                Content::Object(None) => self.lose(What::Object, How::Dropped),
            }
        }
        self.paragraph += 1;
        if !has_table || !paragraph.inlines.is_empty() {
            out.push(TextBlock::Paragraph(paragraph));
        }
        Ok(())
    }

    /// The table that is the object with a number.
    fn table(&mut self, number: u32, depth: usize) -> Result<Option<TextTable>, Error> {
        self.budget.depth(depth)?;
        let frame = self.of_tables.get(&number);
        match frame.and_then(|&at| self.frames.get_mut(at)?.take()) {
            Some(frame) => self.table_in(&frame, depth),
            None => {
                self.lose(What::Table, How::Dropped);
                Ok(None)
            }
        }
    }

    fn table_in(&mut self, frame: &Block, depth: usize) -> Result<Option<TextTable>, Error> {
        let story = frame.number(24).and_then(|number| self.stories.get_mut(number as usize)?.take());
        let Some(story) = story else {
            self.lose(What::Table, How::Dropped);
            return Ok(None);
        };
        let looks = frame.number(42).and_then(|number| self.tables.remove(&number)).unwrap_or_default();
        let columns = frame.number(44).unwrap_or(1).max(1) as usize;
        let mut paragraphs = story.paragraphs.into_iter();
        let mut done = 0;
        let ends = if story.cells.is_empty() { vec![paragraphs.len()] } else { story.cells };
        let columns = columns.min(ends.len());
        let usual = length(frame, 6).unwrap_or(Length::ZERO).scaled(1, columns as i64);
        let mut table = TextTable::default();
        for (number, end) in ends.into_iter().enumerate() {
            let own: Vec<Read> = paragraphs.by_ref().take(end.saturating_sub(done)).collect();
            done = done.max(end);
            let look = looks.cells.get(number).cloned().unwrap_or_default();
            if number % columns == 0 {
                self.budget.memory(size_of::<Row>())?;
                let room = |number: u8| length(&look, number).filter(|&room| room > Length::ZERO);
                let height = room(5).map_or(RowHeight::Auto, RowHeight::AtLeast);
                let [top, left, bottom, right] = [6, 7, 8, 9].map(|side| room(side).unwrap_or(Length::ZERO));
                table.rows.push(Row {
                    height,
                    padding: Sides { top, right, bottom, left },
                    ..Row::default()
                });
            }
            let cell = self.cell(own, &look, usual, depth)?;
            if let Some(row) = table.rows.last_mut() {
                row.cells.push(cell);
            }
        }
        Ok(Some(table))
    }

    fn cell(&mut self, own: Vec<Read>, look: &Block, usual: Length, depth: usize) -> Result<Cell, Error> {
        self.budget.memory(size_of::<Cell>())?;
        let mut blocks = self.blocks(own, depth)?;
        if blocks.is_empty() {
            blocks.push(TextBlock::Paragraph(Paragraph::default()));
        }
        let said = |number: u8| look.number(number).unwrap_or(0);
        let mut side = |first: u8| {
            let width = Length::twips(said(first + 2).into());
            let (line, is_known) = line(said(first + 1), width, color(said(first)));
            if !is_known {
                self.losses.add(What::Table, How::Approximated, Place::Paragraph(self.paragraph));
            }
            line
        };
        let borders = Sides { top: side(32), left: side(35), right: side(38), bottom: side(41) };
        Ok(Cell {
            width: length(look, 4).filter(|&width| width > Length::ZERO).unwrap_or(usual),
            borders,
            fill: mixed(said(31), color(said(29)), color(look.number(30).unwrap_or(u32::MAX))),
            blocks,
            ..Cell::default()
        })
    }

    /// What stands on pages by itself: that of the first page, which goes before the text, and that of others.
    fn floating(&mut self) -> Result<[Vec<TextBlock>; 2], Error> {
        let mut frames: Vec<Block> = self.frames.iter_mut().filter_map(Option::take).collect();
        frames.sort_by_cached_key(|frame| {
            let place = |number: u8| length(frame, number).unwrap_or(Length::ZERO);
            (frame.number(0).unwrap_or(0), place(5), place(4))
        });
        let mut out = [Vec::new(), Vec::new()];
        for frame in frames {
            if frame.get(16).is_some() {
                // Around it are small pictures, again and again.
                self.lose(What::Picture, How::Dropped);
            }
            // Those of headers and footers are done, and one that only gives a page its name shows nothing.
            if matches!(frame.number(1), Some(4 | 6 | 7)) {
                continue;
            }
            let out = &mut out[usize::from(frame.number(0).unwrap_or(0) != 0)];
            self.budget.memory(size_of::<TextBlock>())?;
            let source = match (frame.number(1), frame.get(12)) {
                (Some(9), _) => {
                    let mut blocks = self.story(frame.number(24).map(|number| number as usize), 0)?;
                    if !is_blank(&blocks) {
                        self.lose(What::Object, How::Approximated);
                        out.append(&mut blocks);
                    }
                    continue;
                }
                (Some(12), _) => {
                    if let Some(table) = self.table_in(&frame, 1)? {
                        self.lose(What::Table, How::Approximated);
                        out.push(TextBlock::Table(table));
                        out.push(TextBlock::Paragraph(Paragraph::default()));
                    }
                    continue;
                }
                (Some(3), Some(Value::Part([b'P', b'I', b'C', b'T'], number))) => {
                    Some(Source::Picture(*number))
                }
                (Some(8), _) => object_of(&frame).map(Source::Object),
                _ => None,
            };
            let Some(source) = source else {
                self.lose(What::Object, How::Dropped);
                continue;
            };
            let mut paragraph = Paragraph::default();
            self.look(&Arc::default(), 0)?;
            self.picture(source, [6, 7].map(|side| length(&frame, side)), &mut paragraph)?;
            if let Some(Inline { kind, .. }) = paragraph.inlines.first() {
                if matches!(kind, InlineKind::Picture(_)) {
                    self.lose(What::Picture, How::Approximated);
                }
                out.push(TextBlock::Paragraph(paragraph));
            }
        }
        Ok(out)
    }

    /// Adds a picture, or what an object shows.
    fn picture(
        &mut self,
        source: Source,
        size: [Option<Length>; 2],
        to: &mut Paragraph,
    ) -> Result<(), Error> {
        let Some(image) = self.shown.get(&source) else {
            if let Source::Object(number) = source
                && let Some(words) = self.words.remove(&number)
            {
                return self.drawn(&words, to);
            }
            self.lose(What::Object, How::Dropped);
            return Ok(());
        };
        let natural = image.size;
        let picture = match self.pictures.get(&source) {
            Some(&picture) => picture,
            None => {
                self.budget.memory(size_of::<Picture>())?;
                let picture = PictureId(self.document.pictures.len() as u32);
                self.document.pictures.push(Picture { kind: image.kind, data: image.data.clone() });
                self.pictures.insert(source, picture);
                picture
            }
        };
        if image.is_shown {
            self.lose(What::Object, How::Replaced);
        }
        let side = |at: usize| size[at].filter(|&side| side > Length::ZERO).or(natural[at]);
        let placed = PlacedPicture { width: side(0), height: side(1), ..PlacedPicture::new(picture) };
        self.inline(InlineKind::Picture(placed), to)
    }

    /// Adds words that are drawn as a picture, as text.
    fn drawn(&mut self, words: &Words, to: &mut Paragraph) -> Result<(), Error> {
        self.lose(What::Object, How::Approximated);
        let look = self.last.clone();
        self.last.has_signs = windows_font::has_signs(&words.font);
        self.last.props.font = Some(words.font.as_str().into());
        self.text(&words.text.replace("\r\n", "\n"), to)?;
        self.last = look;
        Ok(())
    }

    fn field(&mut self, look: &Block, to: &mut Paragraph) -> Result<(), Error> {
        let kind = match (look.number(0), look.number(34).map(|number| number as i32)) {
            (Some(5), Some(-1)) => FieldKind::PageNumber,
            (Some(5), Some(-4)) => FieldKind::Date,
            (Some(5), Some(-5)) => FieldKind::Time,
            _ => {
                self.lose(What::Field, How::Dropped);
                return Ok(());
            }
        };
        if look.get(35).is_some() {
            // How a date is written.
            self.lose(What::Field, How::Approximated);
        }
        self.inline(InlineKind::Field(Field { kind, result: Vec::new() }), to)
    }

    /// What stands before a paragraph.
    fn label(&mut self, stand: &Block, mark: &CharProps) -> Result<Option<Label>, Error> {
        let kind = stand.number(20).unwrap_or(0);
        let number = match kind & 0xffff {
            2 => NumberKind::Decimal,
            3 => NumberKind::LowerLetter,
            4 => NumberKind::UpperLetter,
            5 => NumberKind::LowerRoman,
            6 => NumberKind::UpperRoman,
            1 | 0x21..=0xffff if kind <= 0xffff => NumberKind::None,
            0 => return Ok(None),
            _ => {
                self.lose(What::List, How::Dropped);
                return Ok(None);
            }
        };
        let list = match self.lists.get(&kind) {
            Some(&list) => list,
            None => {
                self.budget.memory(size_of::<List>() + size_of::<Level>())?;
                let mut level = Level { kind: number, ..Level::default() };
                if number == NumberKind::None {
                    let sign = if stand.number(3) == Some(1) && (0x21..=0xff).contains(&kind) {
                        level.chars.font = Some(SIGNS.into());
                        char::from_u32(0xf000 + kind)
                    } else {
                        char::from_u32(kind).filter(|_| kind > 1)
                    };
                    level.label = vec![LabelPart::Text(sign.unwrap_or('•').to_string())];
                } else {
                    let (open, close) = match kind >> 16 {
                        0 => ("", ")"),
                        1 => ("(", ")"),
                        2 => ("", "."),
                        _ => ("", ""),
                    };
                    let text = |text: &str| (!text.is_empty()).then(|| LabelPart::Text(text.to_owned()));
                    let parts = [text(open), Some(LabelPart::Number(0)), text(close)];
                    level.label = parts.into_iter().flatten().collect();
                }
                let list = ListId(self.document.lists.len() as u32);
                self.document.lists.push(List { levels: vec![level], own: Vec::new() });
                self.lists.insert(kind, list);
                list
            }
        };
        let mut item = Item { list, level: 0, start: None };
        if number != NumberKind::None {
            // Each says its own number, but the first.
            let n = stand.number(21).unwrap_or(1);
            if self.last_item != Some((list, n.wrapping_sub(1))) {
                item.start = Some(n);
            }
            self.last_item = Some((list, n));
        }
        let of = &self.document.lists[list.0 as usize];
        self.counter.count(of, item);
        let inlines = self.counter.show(of, item, mark, None);
        self.budget.memory(inlines.len() * size_of::<Inline>())?;
        Ok(Some(Label { inlines, item: Some(item) }))
    }

    /// How a paragraph or a style stands. `style` is the number of that of a paragraph.
    fn paras(&mut self, stand: &Block, style: Option<usize>) -> Result<ParaProps, Error> {
        let mut props = ParaProps::default();
        let (mut has_borders, mut has_shade, mut is_known) = (false, false, true);
        for (number, value) in stand.iter() {
            let len = || length(stand, number);
            match number {
                2 | 3 | 20 | 21 | 25 => {}
                4 => {
                    props.alignment = Some(match value {
                        Value::Number(1) => Alignment::Right,
                        Value::Number(2) => Alignment::Center,
                        Value::Number(3) => Alignment::Justify,
                        _ => Alignment::Left,
                    });
                }
                12 => props.first_line = len(),
                13 => props.left = len(),
                14 => props.right = len(),
                18 => props.above = len(),
                19 => props.below = len(),
                24 => props.keep_with_next = Some(*value == Value::Flag(true)),
                30..=34 => has_borders = true,
                35..=37 => has_shade = true,
                50 => props.tabs = Some(self.tabs(stand)?),
                // How the next is meant: in lines, in all files that were seen.
                51 if *value == Value::Number(2) => {}
                52 => {
                    // The lowest bits are something else.
                    let parts = stand.number(number).unwrap_or(0) / 5080;
                    props.line_spacing = Some(LineSpacing::Multiple(Lines::new(parts, 240)));
                }
                _ => is_known = false,
            }
        }
        // These are made of several values, some of which the style may say.
        let of_style = style.and_then(|style| self.styles.get(style));
        let said = |number: u8| stand.number(number).or_else(|| of_style?.stand.number(number));
        if has_borders {
            let sides = said(30).unwrap_or(0);
            let width = Length::new(said(33).unwrap_or(0).into(), EMU);
            let (border, is_line_known) =
                line(said(32).unwrap_or(1), width, color(said(31).unwrap_or(u32::MAX)));
            is_known &= is_line_known || sides & 15 == 0;
            let side = |bit: u32| border.filter(|_| sides & bit != 0);
            let room = Length::new(said(34).unwrap_or(0).into(), EMU);
            let sides = Sides { top: side(1), bottom: side(2), left: side(4), right: side(8) };
            if style.is_none()
                || sides != Sides::default()
                || of_style.is_some_and(|style| style.stand.get(30).is_some())
            {
                let room = Sides { top: room, right: room, bottom: room, left: room };
                props.borders = Some(Borders { sides, between: None, room });
            }
        }
        if has_shade {
            let pattern = said(37).unwrap_or(0);
            is_known &= (pattern as usize) < PATTERNS.len();
            let part = |number: u8| color(said(number).unwrap_or(u32::MAX));
            props.background = Some(mixed(pattern, part(35), part(36)));
        }
        if !is_known {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        Ok(props)
    }

    fn tabs(&mut self, stand: &Block) -> Result<Vec<TabStop>, Error> {
        let (all, _) = stand.inner(50, &mut self.budget)?;
        let (said, is_whole) = all.inner(40, &mut self.budget)?;
        let mut out: Vec<TabStop> = Vec::new();
        // For each stop eight numbers, of which three are used.
        let mut stops: BTreeMap<u8, TabStop> = BTreeMap::new();
        for (number, value) in said.iter() {
            let stop = stops.entry(number >> 3).or_default();
            match (number & 7, value) {
                (0, Value::Number(at)) => stop.position = Length::new((*at as i32).into(), EMU),
                (1, Value::Number(kind)) => {
                    stop.kind = [TabKind::Left, TabKind::Right, TabKind::Center, TabKind::Decimal]
                        [*kind as usize & 3];
                }
                (2, Value::Number(sign)) => {
                    stop.leader = match u8::try_from(*sign) {
                        Ok(0) => TabLeader::None,
                        Ok(b'.') => TabLeader::Dots,
                        Ok(b'-') => TabLeader::Hyphens,
                        Ok(b'=') => TabLeader::Equals,
                        _ => TabLeader::Line,
                    };
                }
                _ => {}
            }
        }
        if !is_whole {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        for stop in stops.into_values() {
            if out.iter().all(|other| other.position != stop.position) {
                self.budget.memory(size_of::<TabStop>())?;
                out.push(stop);
            }
        }
        out.sort_by_key(|stop| stop.position);
        Ok(out)
    }

    /// Makes what comes next look so, in a paragraph of a style.
    fn look(&mut self, said: &Arc<Block>, style: usize) -> Result<(), Error> {
        if self.last.style == style && (Arc::ptr_eq(&self.last.said, said) || self.last.said == *said) {
            return Ok(());
        }
        let (props, has_signs) = self.chars(said)?;
        let has_signs = has_signs.unwrap_or_else(|| {
            let font = self.document.styles.get(style).and_then(|style| style.chars.font.as_deref());
            font.is_some_and(windows_font::has_signs)
        });
        self.last = LastLook { said: said.clone(), style, props, has_signs };
        Ok(())
    }

    /// How letters look; and whether their font is one of signs, if a font is said.
    fn chars(&mut self, look: &Block) -> Result<(CharProps, Option<bool>), Error> {
        let mut props = CharProps::default();
        let (mut has_signs, mut is_known) = (None, true);
        for (number, value) in look.iter() {
            let flag = || Some(*value == Value::Flag(true));
            let n = if let Value::Number(n) = value { *n } else { 0 };
            match number {
                // What it is; the field and how it shows a date.
                0 | 34 | 35 => {}
                2 => props.bold = flag(),
                3 => props.italic = flag(),
                4 => props.outline = flag(),
                5 => props.shadow = flag(),
                12 => props.size = length(look, 12).filter(|&size| size > Length::ZERO),
                15 => {
                    props.position = Some(match n {
                        1 => Position::Super,
                        2 => Position::Sub,
                        _ => Position::Normal,
                    });
                }
                16 => {
                    props.strike =
                        Some(if n == 0 && flag() != Some(true) { Strike::None } else { Strike::Single })
                }
                18 => props.language = language::name(n as u16).map(Arc::from),
                19 | 20 if *value == Value::Flag(true) => {
                    props.capitals = Some(if number == 19 { Capitals::Small } else { Capitals::All });
                }
                19 | 20 => props.capitals = Some(props.capitals.unwrap_or_default()),
                24 => props.kerning = length(look, 24),
                27 => props.spacing = length(look, 27),
                30 => {
                    // As Word counts them.
                    props.underline = Some(match n {
                        0 => Underline::None,
                        1 => Underline::Single,
                        2 => Underline::Words,
                        3 => Underline::Double,
                        4 => Underline::Dotted,
                        6 => Underline::Thick,
                        7 => Underline::Dashed,
                        9 => Underline::DashDot,
                        10 => Underline::DashDotDot,
                        11 => Underline::Wave,
                        _ => {
                            is_known = false;
                            Underline::Single
                        }
                    });
                }
                36 => {
                    // One for each kind of script, that of Latin letters first. If that is not there, it stays what it is.
                    let (fonts, _) = look.inner(36, &mut self.budget)?;
                    if let Some(number) = fonts.number(0) {
                        match self.fonts.get(number as usize) {
                            Some(font) => {
                                (props.font, has_signs) = (Some(font.name.clone()), Some(font.has_signs))
                            }
                            None => self.lose(What::Font, How::Replaced),
                        }
                    }
                }
                46 => props.color = Some(color(n)),
                _ => is_known = false,
            }
        }
        if !is_known {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        Ok((props, has_signs))
    }

    fn text(&mut self, text: &str, to: &mut Paragraph) -> Result<(), Error> {
        self.budget.work(text.len())?;
        self.budget.memory(3 * text.len())?;
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let kind = match first {
                '\t' => InlineKind::Tab,
                '\n' | '\u{b}' => InlineKind::LineBreak,
                '\u{c}' => InlineKind::Break(Break::Page),
                '\u{e}' => InlineKind::Break(Break::Column),
                _ => {
                    let is_other = |c: char| matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\u{e}');
                    let (letters, after) = rest.split_at(rest.find(is_other).unwrap_or(rest.len()));
                    rest = after;
                    self.letters_in(letters, to)?;
                    continue;
                }
            };
            rest = &rest[first.len_utf8()..];
            self.inline(kind, to)?;
        }
        Ok(())
    }

    fn letters_in(&mut self, letters: &str, to: &mut Paragraph) -> Result<(), Error> {
        let mut out = String::with_capacity(letters.len());
        let mut lost = 0;
        for c in letters.chars() {
            out.push(match c {
                '\u{1e}' => '\u{2011}',
                '\u{1f}' => '\u{ad}',
                '\u{fffc}'..='\u{ffff}' => {
                    lost += 1;
                    continue;
                }
                _ if c.is_control() => {
                    lost += 1;
                    continue;
                }
                // Codes that only the font can show.
                '!'..='\u{ff}' if self.last.has_signs => char::from_u32(0xf000 + u32::from(c)).unwrap_or(c),
                _ => c,
            });
        }
        for _ in 0..lost {
            self.lose(What::Character, How::Dropped);
        }
        if let Some(Inline { props, kind: InlineKind::Text(text), .. }) = to.inlines.last_mut()
            && *props == self.last.props
        {
            text.push_str(&out);
            return Ok(());
        }
        if out.is_empty() { Ok(()) } else { self.inline(InlineKind::Text(out), to) }
    }

    /// Adds something with the look of [`Reader::last`].
    fn inline(&mut self, kind: InlineKind, to: &mut Paragraph) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        to.inlines.push(Inline { props: self.last.props.clone(), ..Inline::new(kind) });
        Ok(())
    }
}
