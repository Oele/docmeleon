//! From the records of a file to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::{charset, font_name::face};
use docmeleon_text::{
    Alignment, Bands, Block, Border, BorderKind, CharProps, Document, Field, FieldKind, Inline, InlineKind,
    LineSpacing, Lines, Page, ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Row,
    RowHeight, Section, Sides, TabKind, TabLeader, TabStop, Underline,
};

use crate::file::{self, File, Object, Record, word};
use crate::letters;

/// The codes in a text. The first four are followed by a byte and themselves again, the picture by four.
const FONT: u8 = 0x06;
const COLOR: u8 = 0x05;
const LOOK: u8 = 0x08;
const PICTURE: u8 = 0x0b;
const PAGE_ENDS: u8 = 0x0a;
const HYPHEN: u8 = 0x0e;
const LINE_ENDS: u8 = 0x0d;
const PAGE_NUMBER: u8 = 0x10;
/// The font that a text begins with.
const FIRST: u16 = 1;
/// Bits of a font that show nothing, and the one for a line under the letters.
const NO_LOOK: u16 = 0x0400;
const UNDERLINED: u16 = 0x0010;
/// Things on the page: a bitmap, a metafile of OS/2, and a line of text.
const BITMAP: u16 = 12;
const METAFILE: u16 = 13;
const TEXT: u16 = 14;
/// How long the head of a bitmap's file is.
const BITMAP_HEAD: usize = 14;
/// How far headers and footers are from the edges of the paper, and the usual tab stops from each other: half an inch.
const HALF_INCH: Length = Length::points(36);
/// The room beside the text in a cell, and its lines.
const CELL_ROOM: Length = Length::points(4);
const CELL_LINE: Length = Length::points(1);
/// As many letters as go in a line, about.
const LINE: usize = 80;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.to_bytes().len())?;
    let mut body: Vec<Item<'_>> = Vec::new();
    let (mut headers, mut footers, mut things) = (Vec::new(), Vec::new(), Vec::new());
    let mut broken = None;
    for record in file.records() {
        budget.memory(size_of::<Item<'_>>())?;
        match record {
            Record::Body(paragraph) => body.push(Item { paragraph, objects: Vec::new() }),
            Record::Header(paragraph) => headers.push(paragraph),
            Record::Footer(paragraph) => footers.push(paragraph),
            Record::Object(object) => match body.last_mut() {
                Some(item) if object.is_in_text => item.objects.push(object),
                _ => things.push(Thing::Object(object)),
            },
            Record::Table(table) => things.push(Thing::Table(table)),
            Record::Broken(place) => broken = Some(place),
        }
    }
    let texts = body.iter().map(|item| item.paragraph.text);
    let page = letters::page(texts.chain(headers.iter().chain(&footers).map(|paragraph| paragraph.text)));
    let mut reader =
        Reader { budget, losses: Losses::new(), fonts: HashMap::new(), page, document: Document::default() };
    if let Some(place) = broken {
        reader.lose(What::Damage, How::Dropped, place);
    }
    reader.fonts(file)?;
    reader.document.default_chars = reader.fonts.get(&FIRST).cloned().unwrap_or_default().chars;
    reader.document.default_tab = Some(HALF_INCH);
    let title = reader.letters(file.title(), false);
    reader.document.info.title = Some(title.trim().to_owned()).filter(|title| !title.is_empty());
    let mut section = Section { page: paper(file), ..Section::default() };
    section.headers = reader.band(&headers)?;
    section.footers = reader.band(&footers)?;
    section.blocks = reader.body(file, &body, things)?;
    reader.document.sections.push(section);
    Ok((reader.document, reader.losses))
}

/// A paragraph of the text, with the pictures in its lines.
struct Item<'a> {
    paragraph: file::Paragraph<'a>,
    objects: Vec<Object<'a>>,
}

/// What stands on a page.
enum Thing<'a> {
    Object(Object<'a>),
    Table(file::Table<'a>),
}

/// A font as the document has it.
#[derive(Clone, Debug, Default)]
struct Font {
    chars: CharProps,
    has_signs: bool,
    /// Whether it has a look that is not known.
    has_more: bool,
}

/// How the letters of a text look from here on: the number of their font, and whether they have a color or a look that is not known.
#[derive(Clone, Copy)]
struct Now {
    font: u16,
    has_more: [bool; 2],
}

impl Default for Now {
    fn default() -> Now {
        Now { font: FIRST, has_more: [false; 2] }
    }
}

struct Reader {
    budget: Budget,
    losses: Losses,
    fonts: HashMap<u16, Font>,
    /// Which letters the bytes are.
    page: u16,
    document: Document,
}

impl Reader {
    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn fonts(&mut self, file: &File<'_>) -> Result<(), Error> {
        for font in file.fonts() {
            self.budget.memory(size_of::<Font>())?;
            self.fonts.insert(font.number, font_of(&font));
        }
        Ok(())
    }

    fn letters(&self, text: &[u8], has_signs: bool) -> String {
        text.iter().map(|&byte| letters::letter(byte, self.page, has_signs)).collect()
    }

    /// The header or the footer of all pages.
    fn band(&mut self, paragraphs: &[file::Paragraph<'_>]) -> Result<Bands, Error> {
        if paragraphs.iter().all(|paragraph| paragraph.text.is_empty()) {
            return Ok(Bands::default());
        }
        let mut now = Now::default();
        let mut blocks = Vec::new();
        for paragraph in paragraphs {
            blocks.push(Block::Paragraph(self.paragraph(paragraph, &[], &mut now)?.0));
        }
        Ok(Bands { other: Some(blocks), ..Bands::default() })
    }

    /// The text, and what stands on its pages between its paragraphs.
    fn body(
        &mut self,
        file: &File<'_>,
        body: &[Item<'_>],
        things: Vec<Thing<'_>>,
    ) -> Result<Vec<Block>, Error> {
        let mut places = places(file, body, things).into_iter().peekable();
        let mut blocks = Vec::new();
        let mut now = Now::default();
        let mut is_on_new_page = false;
        for (at, item) in body.iter().enumerate() {
            while let Some((_, thing)) = places.next_if(|(place, _)| *place <= at) {
                blocks.extend(self.thing(thing)?);
            }
            let (mut paragraph, ends_page) = self.paragraph(&item.paragraph, &item.objects, &mut now)?;
            // One with nothing but the end of the page is no line of the text.
            if ends_page && paragraph.inlines.is_empty() && !is_on_new_page {
                is_on_new_page = true;
                continue;
            }
            if is_on_new_page {
                paragraph.props.page_break_before = Some(true);
            }
            is_on_new_page = ends_page;
            blocks.push(Block::Paragraph(paragraph));
        }
        for (_, thing) in places {
            blocks.extend(self.thing(thing)?);
        }
        if blocks.is_empty() || matches!(blocks.last(), Some(Block::Table(_))) {
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        Ok(blocks)
    }

    /// Something that stands on a page, as a paragraph or a table of its own.
    fn thing(&mut self, thing: Thing<'_>) -> Result<Option<Block>, Error> {
        let object = match thing {
            Thing::Object(object) => object,
            Thing::Table(table) => return self.table(&table).map(Some),
        };
        let inline = match object.kind {
            BITMAP | METAFILE => self.picture(&object)?.map(Inline::new),
            TEXT => {
                let font = object.font.map(|font| font_of(&font)).unwrap_or_default();
                let text = object.data.split(|&byte| byte == 0).next().unwrap_or_default();
                let text = self.letters(text, font.has_signs);
                self.budget.memory(text.len())?;
                let props = font.chars.without(&self.document.default_chars);
                (!text.is_empty()).then(|| Inline { props, ..Inline::new(InlineKind::Text(text)) })
            }
            _ => {
                self.lose(What::Object, How::Dropped, object.place);
                None
            }
        };
        let Some(inline) = inline else { return Ok(None) };
        self.lose(What::Object, How::Approximated, object.place);
        let left = Length::twips(object.edges[0].min(object.edges[2]).max(0).into());
        let props =
            ParaProps { left: Some(left).filter(|&left| left > Length::ZERO), ..ParaProps::default() };
        Ok(Some(Block::Paragraph(Paragraph { props, inlines: vec![inline], ..Paragraph::default() })))
    }

    fn picture(&mut self, object: &Object<'_>) -> Result<Option<InlineKind>, Error> {
        if object.kind != BITMAP || !object.data.starts_with(b"BM") || object.data.len() < BITMAP_HEAD + 12 {
            self.lose(What::Picture, How::Dropped, object.place);
            return Ok(None);
        }
        let data = &object.data[BITMAP_HEAD..];
        self.budget.memory(data.len())?;
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind: PictureKind::Dib, data: data.into() });
        let [left, top, right, bottom] = object.edges.map(i64::from);
        let size = |one: i64, other: i64| {
            Some(Length::twips((one - other).abs())).filter(|&size| size > Length::ZERO)
        };
        Ok(Some(InlineKind::Picture(PlacedPicture {
            picture: id,
            width: size(left, right),
            height: size(top, bottom),
            crop: Sides::default(),
            description: None,
        })))
    }

    fn table(&mut self, table: &file::Table<'_>) -> Result<Block, Error> {
        self.lose(What::Table, How::Approximated, table.place);
        let line = Border { kind: BorderKind::Single, width: CELL_LINE, ..Border::default() };
        let mut rows = Vec::new();
        for (cells, &height) in table.cells.chunks(table.columns.len().max(1)).zip(&table.rows) {
            self.budget.memory(size_of::<Row>() + cells.len() * size_of::<docmeleon_text::Cell>())?;
            let mut row = Row {
                left: Length::twips(table.edges[0].max(0).into()),
                height: RowHeight::AtLeast(Length::twips(height.max(0).into())),
                padding: Sides { left: CELL_ROOM, right: CELL_ROOM, ..Sides::default() },
                ..Row::default()
            };
            for (cell, &width) in cells.iter().zip(&table.columns) {
                let mut now = Now { font: cell.font, ..Now::default() };
                let paragraph = file::Paragraph { place: cell.place, text: cell.text, ..Default::default() };
                let (mut paragraph, _) = self.paragraph(&paragraph, &[], &mut now)?;
                // The number of a cell's font is a guess. By it all cells of the only table that was seen are underlined, which
                // nobody does.
                for inline in &mut paragraph.inlines {
                    inline.props.underline = None;
                }
                row.cells.push(docmeleon_text::Cell {
                    width: Length::twips(width.max(0).into()),
                    borders: Sides {
                        top: Some(line),
                        right: Some(line),
                        bottom: Some(line),
                        left: Some(line),
                    },
                    blocks: vec![Block::Paragraph(paragraph)],
                    ..Default::default()
                });
            }
            rows.push(row);
        }
        Ok(Block::Table(docmeleon_text::Table { rows }))
    }

    /// A paragraph, and whether the page ends with it.
    fn paragraph(
        &mut self,
        paragraph: &file::Paragraph<'_>,
        objects: &[Object<'_>],
        now: &mut Now,
    ) -> Result<(Paragraph, bool), Error> {
        self.budget.memory(size_of::<Paragraph>())?;
        let mut objects = objects.iter();
        let mut inlines = Vec::new();
        let mut ends_page = false;
        let mut at = 0;
        while let Some(&byte) = paragraph.text.get(at) {
            let rest = &paragraph.text[at..];
            let place = paragraph.place + at;
            at += 1;
            let kind = match (byte, rest) {
                (FONT | COLOR | LOOK, [_, value, end, ..]) if *end == byte => {
                    at += 2;
                    match byte {
                        FONT => now.font = (*value).into(),
                        COLOR => now.has_more[0] = *value != 0,
                        _ => now.has_more[1] = *value != 0,
                    }
                    continue;
                }
                (PICTURE, [_, _, _, _, _, PICTURE, ..]) => {
                    at += 5;
                    let picture = match objects.next() {
                        Some(object) => self.picture(object)?,
                        None => {
                            self.lose(What::Picture, How::Dropped, place);
                            None
                        }
                    };
                    let Some(picture) = picture else { continue };
                    picture
                }
                (PAGE_ENDS, _) => {
                    // What follows would be on the next page; none was seen.
                    ends_page = true;
                    continue;
                }
                (PAGE_NUMBER, _) => {
                    InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() })
                }
                (b'\t', _) => InlineKind::Tab,
                (LINE_ENDS, _) => InlineKind::LineBreak,
                (HYPHEN | b' '.., _) => {
                    let len = rest.iter().take_while(|&&byte| byte == HYPHEN || byte >= b' ').count();
                    at += len - 1;
                    let has_signs = self.fonts.get(&now.font).is_some_and(|font| font.has_signs);
                    let letter = |&byte: &u8| match byte {
                        HYPHEN => '\u{ad}',
                        _ => letters::letter(byte, self.page, has_signs),
                    };
                    let text: String = rest[..len].iter().map(letter).collect();
                    if text.contains(charset::UNKNOWN) {
                        self.lose(What::Character, How::Replaced, place);
                    }
                    self.budget.memory(text.len())?;
                    InlineKind::Text(text)
                }
                _ => {
                    self.lose(What::Unknown, How::Dropped, place);
                    continue;
                }
            };
            self.budget.memory(size_of::<Inline>())?;
            let font = self.fonts.get(&now.font);
            let has_more = now.has_more.contains(&true) || font.is_some_and(|font| font.has_more);
            let props = font.map(|font| font.chars.without(&self.document.default_chars)).unwrap_or_default();
            if has_more && !matches!(kind, InlineKind::Tab) {
                self.lose(What::CharacterFormat, How::Dropped, place);
            }
            inlines.push(Inline { props, ..Inline::new(kind) });
        }
        // Pictures that no letter stands for.
        for object in objects {
            inlines.extend(self.picture(object)?.map(Inline::new));
        }
        let props = self.props(paragraph)?;
        Ok((Paragraph { props, inlines, ..Paragraph::default() }, ends_page))
    }

    fn props(&mut self, paragraph: &file::Paragraph<'_>) -> Result<ParaProps, Error> {
        let twips = |twips: i16| Length::twips(twips.into());
        let some = |length: Length| Some(length).filter(|&length| length != Length::ZERO);
        let [first, left] = paragraph.left.map(twips);
        let mut props = ParaProps {
            left: some(left),
            first_line: some(first - left),
            right: some(paragraph.right.map(twips).unwrap_or_default()),
            ..ParaProps::default()
        };
        props.alignment = match paragraph.alignment {
            0 => None,
            1 => Some(Alignment::Right),
            2 => Some(Alignment::Center),
            3 => Some(Alignment::Justify),
            _ => {
                self.lose(What::ParagraphFormat, How::Dropped, paragraph.place);
                None
            }
        };
        props.line_spacing = match paragraph.spacing {
            0 => None,
            halves @ 1..=2 => Some(LineSpacing::Multiple(Lines::new(u32::from(halves) + 2, 2))),
            _ => {
                self.lose(What::ParagraphFormat, How::Dropped, paragraph.place);
                None
            }
        };
        if let Some(stops) = paragraph.stops {
            self.budget.memory(stops.len() / 4 * size_of::<TabStop>())?;
            let stop = |stop: &[u8; 4]| TabStop {
                position: twips(word(stop, 2) as i16),
                kind: match word(stop, 0) {
                    1 => TabKind::Right,
                    2 => TabKind::Center,
                    3 => TabKind::Decimal,
                    _ => TabKind::Left,
                },
                leader: TabLeader::None,
            };
            let mut tabs: Vec<TabStop> = stops.as_chunks::<4>().0.iter().map(stop).collect();
            tabs.sort_by_key(|tab| tab.position);
            tabs.dedup_by_key(|tab| tab.position);
            props.tabs = Some(tabs);
        }
        Ok(props)
    }
}

fn font_of(font: &file::Font<'_>) -> Font {
    let face = face(&charset::decode(letters::WEST, font.name));
    let on = |is_on: bool| is_on.then_some(true);
    let chars = CharProps {
        font: (!font.name.is_empty()).then(|| face.family.into()),
        size: (1..=1000).contains(&font.size).then(|| Length::points(font.size.into())),
        bold: on(face.is_bold),
        italic: on(face.is_italic),
        underline: (font.look & UNDERLINED != 0).then_some(Underline::Single),
        ..CharProps::default()
    };
    Font { chars, has_signs: face.has_signs, has_more: font.look & !(NO_LOOK | UNDERLINED) != 0 }
}

/// Before which paragraph things stand that are on a page. A file says the page and not the paragraph, and where a page begins is only
/// known where one was made to end: so by how much text there is, as far as the ends of pages do not say better.
fn places<'a>(file: &File<'_>, body: &[Item<'_>], things: Vec<Thing<'a>>) -> Vec<(usize, Thing<'a>)> {
    let [_, height, _, top, _, bottom] = file.paper().map(i64::from);
    let height = (height - top - bottom).max(1);
    let pages = i64::from(file.pages()).max(1);
    let mut lines = vec![0];
    let mut ends = Vec::new();
    for (at, item) in body.iter().enumerate() {
        lines.push(lines[at] + 1 + (item.paragraph.text.len() / LINE) as i64);
        if item.paragraph.text.contains(&PAGE_ENDS) {
            ends.push(at);
        }
    }
    let all = lines[body.len()];
    let place = |thing: Thing<'a>| {
        let (page, edges) = match &thing {
            Thing::Object(object) => (object.page, object.edges),
            Thing::Table(table) => (table.page, table.edges),
        };
        let from = i64::from(edges[1].min(edges[3])).clamp(0, height);
        // In parts of a page, of which there are as many as twips in its height.
        let before = |&line: &i64| line * pages * height < all * (i64::from(page) * height + from);
        let at = lines.partition_point(before);
        // The page after this one begins behind the end of a page.
        (ends.get(usize::from(page)).map_or(at, |&end| at.min(end)), thing)
    };
    let mut places: Vec<_> = things.into_iter().map(place).collect();
    places.sort_by_key(|(place, _)| *place);
    places
}

/// The paper and the margins.
fn paper(file: &File<'_>) -> Page {
    let [width, height, left, top, right, bottom] = file.paper().map(|twips| Length::twips(twips.into()));
    let mut page = Page { header: HALF_INCH, footer: HALF_INCH, ..Page::default() };
    let is_good = |size: Length| (Length::points(72)..=Length::points(4000)).contains(&size);
    if is_good(width) && is_good(height) {
        (page.width, page.height) = (width, height);
    }
    let fit = |one: Length, other: Length, whole: Length| {
        one >= Length::ZERO && other >= Length::ZERO && one + other < whole
    };
    if fit(left, right, page.width) && fit(top, bottom, page.height) {
        page.margins = Sides { top, right, bottom, left };
    }
    page
}
