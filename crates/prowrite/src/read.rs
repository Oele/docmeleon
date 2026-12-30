//! From a file of ProWrite to a document.

use std::collections::{BTreeMap, HashMap};

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, Unit, What};
use docmeleon_packing::iff::{Chunk, Dots};
use docmeleon_text::{
    Alignment, Bands, Block, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Lines,
    ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Section, Sides, TabKind, TabStop,
};

use crate::file::{CHANGE, File, Look, Para, byte, changes, tenths, word};
use crate::looks::Looks;
use crate::pages::Sheet;
use crate::planes::in_rows;

/// Tab stops are so far apart where a paragraph has none of its own.
const DEFAULT_TAB: Length = Length::points(36);
/// How many bytes say one tab stop.
const STOP: usize = 4;
/// Letters that stand for something else, in headers and footers most of all.
const PAGE_NUMBER: u8 = 0x80;
const DATE: u8 = 0x81;
const TIME: u8 = 0x82;
/// Where in a chunk `BMAP` the colours are.
const COLORS: usize = 62;
/// How a picture says that it has a bit for each dot that says whether it is there, and that it is packed.
const MASK: u8 = 1;
const PACKED: u8 = 1;
/// The dots of pictures: a screen has 640 in 8 inches.
const DOT: Unit = Unit::per_inch(80);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(2 * file.len())?;
    let survey = Survey::of(file, &mut budget)?;
    let (left, right) = survey.margins;
    let document = Document {
        default_chars: survey.looks.usual(),
        default_tab: Some(DEFAULT_TAB),
        fonts: survey.looks.known_fonts(),
        ..Document::default()
    };
    let mut reader = Reader {
        document,
        budget,
        losses: Losses::new(),
        looks: survey.looks,
        sheet: survey.sheet,
        margins: (left, right),
        part: Part::Nothing,
        para: Para { first: left, left, right, ..Para::default() },
        stops: Vec::new(),
        starts_page: false,
        pictures: Vec::new(),
        blocks: Vec::new(),
        bands: [Vec::new(), Vec::new()],
    };
    reader.chunks(file)?;
    reader.finish();
    Ok((reader.document, reader.losses))
}

/// What has to be known of the whole of a file before its first paragraph is made.
struct Survey {
    looks: Looks,
    sheet: Sheet,
    /// How far from the sides of the pages most text is, on the left and on the right.
    margins: (u16, u16),
}

impl Survey {
    fn of(file: &File<'_>, budget: &mut Budget) -> Result<Survey, Error> {
        let (mut looks, mut sheet) = (Looks::default(), Sheet::default());
        let mut para = Para::default();
        let mut counts: HashMap<Look, usize> = HashMap::new();
        let mut margins: BTreeMap<(u16, u16), usize> = BTreeMap::new();
        let mut is_body = false;
        for Chunk { name, data, .. } in file.chunks().into_iter().flatten() {
            budget.memory(4)?;
            match &name {
                b"FONT" => looks.add_font(data, budget)?,
                b"COLR" => looks.set_colors(data),
                b"PSET" => sheet.set_paper(data),
                b"DOC " => {
                    sheet.set_numbers(data);
                    is_body = true;
                }
                b"SECT" => sheet.set_section(data),
                b"HEAD" | b"FOOT" => is_body = false,
                b"PARA" => para = Para::of(data),
                b"TEXT" => {
                    *counts.entry(para.look).or_default() += data.len();
                    if is_body {
                        *margins.entry((para.left.min(para.first), para.right)).or_default() +=
                            data.len() + 1;
                    }
                }
                _ => {}
            }
        }
        looks.settle(&counts);
        let most = sheet.most_margin();
        let (left, right) = margins.into_iter().max_by_key(|(_, count)| *count).unwrap_or_default().0;
        Ok(Survey { looks, sheet, margins: (left.min(most), right.min(most)) })
    }
}

/// Where the text goes that is being read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// Before the document or in its pictures, where there is none.
    Nothing,
    Body,
    /// The headers and the footers, by a number.
    Band(usize),
}

/// A header or a footer.
struct Band {
    is_on_even: bool,
    is_on_odd: bool,
    is_on_first: bool,
    blocks: Vec<Block>,
}

/// Where a picture is, by the edges of the paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Spot {
    page: u16,
    top: u16,
    left: u16,
}

struct Reader {
    document: Document,
    budget: Budget,
    losses: Losses,
    looks: Looks,
    sheet: Sheet,
    margins: (u16, u16),
    part: Part,
    para: Para,
    stops: Vec<TabStop>,
    /// A new page starts with the next paragraph.
    starts_page: bool,
    blocks: Vec<Block>,
    bands: [Vec<Band>; 2],
    /// Those that were read, and where they are.
    pictures: Vec<(Spot, Paragraph)>,
}

impl Reader {
    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn chunks(&mut self, file: &File<'_>) -> Result<(), Error> {
        let Some(mut chunks) = file.chunks() else { return Err(Error::NotThisFormat) };
        while let Some(Chunk { name, place, data }) = chunks.next() {
            match &name {
                b"DOC " => self.part = Part::Body,
                b"HEAD" => self.start_band(0, data)?,
                b"FOOT" => self.start_band(1, data)?,
                b"PCTS" => self.part = Part::Nothing,
                b"PARA" => {
                    self.para = Para::of(data);
                    if self.para.other != 0 {
                        self.lose(What::ParagraphFormat, How::Dropped, place);
                    }
                }
                b"TABS" => self.set_tabs(data)?,
                b"PAGE" => {
                    if self.starts_page {
                        self.paragraph(&[], &[], place)?;
                    }
                    self.starts_page = self.part == Part::Body;
                }
                b"TEXT" => {
                    // What looks otherwise than the first letter is said after the text.
                    let mut ahead = chunks;
                    let next = ahead.next().filter(|chunk| chunk.name == *b"FSCC");
                    if next.is_some() {
                        chunks = ahead;
                    }
                    self.paragraph(data, next.map_or(&[], |chunk| chunk.data), place)?;
                }
                b"PINF" => {
                    let mut ahead = chunks;
                    match ahead.next().filter(|next| next.name == *b"BODY") {
                        Some(rows) => {
                            chunks = ahead;
                            let colors = self.looks.all_colors();
                            let (width, height) = (word(data, 0), word(data, 2));
                            let (clear, colors, rows) = (byte(data, 12).into(), &colors, rows.data);
                            let dots = Dots {
                                width,
                                height,
                                planes: 3,
                                packing: byte(data, 11),
                                clear,
                                colors,
                                rows,
                                ..Dots::default()
                            };
                            self.picture(data, dots, None, place)?;
                        }
                        None => self.lose(What::Picture, How::Dropped, place),
                    }
                }
                b"BMAP" => self.bitmap(data, place)?,
                // What was taken before, what belongs to a picture, and how the program and the printer were set.
                b"FONT" | b"COLR" | b"PSET" | b"SECT" | b"BODY" | b"PNAM" | b"INFO" | b"PREC" => {}
                _ => self.lose(What::Unknown, How::Dropped, place),
            }
        }
        if self.starts_page {
            self.part = Part::Body;
            self.paragraph(&[], &[], file.len())?;
        }
        if let Some(place) = chunks.damage() {
            self.lose(What::Damage, How::Dropped, place);
        }
        Ok(())
    }

    /// A picture of newer versions, with its dots and its colours in one chunk. It may stand on the page in another size.
    fn bitmap(&mut self, data: &[u8], place: usize) -> Result<(), Error> {
        let planes = word(data, 16).min(8) as u8;
        // Four bits each for red, green and blue.
        let colors = (0..1 << planes.min(5)).map(|number| {
            let color = word(data, COLORS + 2 * number);
            [color >> 8, color >> 4, color].map(|part| (part & 15) as u8 * 17)
        });
        let colors: Vec<[u8; 3]> = colors.collect();
        let (width, height) = (word(data, 12), word(data, 14));
        // Of two bytes each, and one more of them if a bit says where it has holes.
        let row = usize::from(width).div_ceil(16) * 2;
        let layers = usize::from(planes) + usize::from(byte(data, 10) == MASK);
        let rows = data.get(COLORS + 2 * colors.len()..).unwrap_or_default();
        let len = row.saturating_mul(height.into()).saturating_mul(layers);
        // Packed ones cannot be more than that.
        let len = len.min(rows.len().saturating_add(2).saturating_mul(64));
        self.budget.memory(len.saturating_mul(2))?;
        self.budget.work(len)?;
        let rows = in_rows(rows, byte(data, 11) == PACKED, row, height.into(), layers.max(1));
        let Some(rows) = rows.filter(|_| planes > 0) else {
            self.lose(What::Picture, How::Dropped, place);
            return Ok(());
        };
        let dots = Dots { width, height, planes, colors: &colors, rows: &rows, ..Dots::default() };
        let size = [word(data, 0), word(data, 2)].map(|dots| Length::new(dots.into(), DOT));
        self.picture(data, dots, Some(size), place)
    }

    /// Keeps a picture until all text is read. Its head says how it is packed, its page, and where it is there.
    fn picture(
        &mut self,
        head: &[u8],
        dots: Dots<'_>,
        size: Option<[Length; 2]>,
        place: usize,
    ) -> Result<(), Error> {
        if dots.width == 0 || dots.height == 0 {
            self.lose(What::Picture, How::Dropped, place);
            return Ok(());
        }
        self.lose(What::Picture, How::Approximated, place);
        self.budget.memory(size_of::<(Spot, Paragraph, Picture)>() + dots.rows.len() + 200)?;
        let dots = Dots { masking: byte(head, 10), ..dots };
        let picture = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind: PictureKind::Ilbm, data: dots.to_bytes().into() });
        let [width, height] =
            [0, 1].map(|side| size.map(|size| size[side]).filter(|length| *length != Length::ZERO));
        let placed = PlacedPicture { picture, width, height, crop: Sides::default(), description: None };
        let spot = Spot { page: word(head, 4), top: word(head, 8), left: word(head, 6) };
        let left = (tenths(spot.left) - tenths(self.margins.0)).max(Length::ZERO);
        let props =
            ParaProps { left: Some(left).filter(|left| *left != Length::ZERO), ..ParaProps::default() };
        let inlines = vec![Inline::new(InlineKind::Picture(placed))];
        self.pictures.push((spot, Paragraph { props, inlines, ..Paragraph::default() }));
        Ok(())
    }

    fn start_band(&mut self, which: usize, data: &[u8]) -> Result<(), Error> {
        self.budget.memory(size_of::<Band>())?;
        if std::mem::take(&mut self.starts_page) {
            self.paragraph(&[], &[], 0)?;
        }
        let pages = byte(data, 0);
        self.bands[which].push(Band {
            is_on_even: pages & 1 != 0,
            is_on_odd: pages & 2 != 0,
            is_on_first: pages & 3 != 0 && byte(data, 1) != 0,
            blocks: Vec::new(),
        });
        self.part = Part::Band(which);
        Ok(())
    }

    fn set_tabs(&mut self, data: &[u8]) -> Result<(), Error> {
        self.budget.memory(data.len() / STOP * size_of::<TabStop>())?;
        let stop = |stop: &[u8; STOP]| TabStop {
            position: tenths(word(stop, 0)) - tenths(self.margins.0),
            kind: match byte(stop, 2) {
                1 => TabKind::Center,
                2 => TabKind::Right,
                3 => TabKind::Decimal,
                _ => TabKind::Left,
            },
            ..TabStop::default()
        };
        self.stops = data.as_chunks::<STOP>().0.iter().map(stop).collect();
        self.stops.sort_by_key(|stop| stop.position);
        Ok(())
    }

    fn paragraph(&mut self, text: &[u8], said: &[u8], place: usize) -> Result<(), Error> {
        self.budget.memory(size_of::<Paragraph>())?;
        let mut inlines = Vec::new();
        let (mut from, mut look) = (0, self.para.look);
        for (at, next) in changes(said) {
            // Of two for one letter the last holds.
            if at < from || at > text.len() {
                self.lose(What::Damage, How::Dropped, place);
                continue;
            }
            self.budget.memory(CHANGE)?;
            self.run(&text[from..at], look, place + from, &mut inlines)?;
            (from, look) = (at, next);
        }
        self.run(&text[from..], look, place + from, &mut inlines)?;
        let mark = self.looks.props(look).0.clone();
        let paragraph = Paragraph { props: self.props()?, inlines, mark, ..Paragraph::default() };
        match self.part {
            Part::Body => self.blocks.push(Block::Paragraph(paragraph)),
            Part::Band(which) => {
                if let Some(band) = self.bands[which].last_mut() {
                    band.blocks.push(Block::Paragraph(paragraph));
                }
            }
            Part::Nothing => self.lose(What::Unknown, How::Dropped, place),
        }
        Ok(())
    }

    fn props(&mut self) -> Result<ParaProps, Error> {
        let Para { first, left, right, spacing, alignment, .. } = self.para;
        let nothing = |length: &Length| *length != Length::ZERO;
        let lines = |halves| Some(LineSpacing::Multiple(Lines::new(halves, 2)));
        self.budget.memory(self.stops.len() * size_of::<TabStop>())?;
        Ok(ParaProps {
            alignment: match alignment {
                1 => Some(Alignment::Center),
                2 => Some(Alignment::Right),
                3 => Some(Alignment::Justify),
                _ => None,
            },
            left: Some(tenths(left) - tenths(self.margins.0)).filter(nothing),
            right: Some(tenths(right) - tenths(self.margins.1)).filter(nothing),
            first_line: Some(tenths(first) - tenths(left)).filter(nothing),
            line_spacing: match spacing {
                0 => None,
                0x08 => lines(3),
                _ => lines(4),
            },
            tabs: (!self.stops.is_empty()).then(|| self.stops.clone()),
            page_break_before: std::mem::take(&mut self.starts_page).then_some(true),
            ..ParaProps::default()
        })
    }

    /// Letters with one look.
    fn run(&mut self, text: &[u8], look: Look, place: usize, inlines: &mut Vec<Inline>) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        let (props, is_extended) = self.looks.props(look);
        let props = props.clone();
        if is_extended {
            self.lose(What::CharacterFormat, How::Dropped, place);
        }
        let mut letters = String::new();
        let mut put = |kind: InlineKind, budget: &mut Budget| -> Result<(), Error> {
            budget.memory(size_of::<Inline>())?;
            inlines.push(Inline { props: CharProps::clone(&props), ..Inline::new(kind) });
            Ok(())
        };
        for (at, &byte) in text.iter().enumerate() {
            let field = |kind| InlineKind::Field(Field { kind, result: Vec::new() });
            let kind = match byte {
                b'\t' => InlineKind::Tab,
                b'\n' | b'\r' => InlineKind::LineBreak,
                PAGE_NUMBER => field(FieldKind::PageNumber),
                DATE => field(FieldKind::Date),
                TIME => field(FieldKind::Time),
                0..b' ' | 0x7f..=0x9f => {
                    self.losses.add(What::Character, How::Dropped, Place::Byte((place + at) as u64));
                    continue;
                }
                _ => {
                    letters.push(byte.into());
                    continue;
                }
            };
            if !letters.is_empty() {
                self.budget.memory(letters.len())?;
                put(InlineKind::Text(std::mem::take(&mut letters)), &mut self.budget)?;
            }
            put(kind, &mut self.budget)?;
        }
        if !letters.is_empty() {
            self.budget.memory(letters.len())?;
            put(InlineKind::Text(letters), &mut self.budget)?;
        }
        Ok(())
    }

    fn finish(&mut self) {
        // It is known where they are on their pages, but not where these begin in the text.
        self.pictures.sort_by_key(|(spot, _)| *spot);
        self.blocks.extend(self.pictures.drain(..).map(|(_, paragraph)| Block::Paragraph(paragraph)));
        if self.blocks.is_empty() {
            self.blocks.push(Block::Paragraph(Paragraph::default()));
        }
        let [mut headers, mut footers] = std::mem::take(&mut self.bands).map(Set::of);
        let has_even = headers.has_even() || footers.has_even();
        let has_first = headers.has_first() || footers.has_first();
        let (left, right) = self.margins;
        self.document.even_pages_differ = has_even;
        self.document.mirrored_margins = self.sheet.has_gutter();
        self.document.sections.push(Section {
            page: self.sheet.page(left, right),
            columns: self.sheet.columns(),
            first_page: Some(self.sheet.first.into()).filter(|&first| first != 1),
            page_numbers: self.sheet.numbers(),
            first_page_differs: has_first,
            headers: headers.bands(has_even, has_first),
            footers: footers.bands(has_even, has_first),
            blocks: std::mem::take(&mut self.blocks),
            ..Section::default()
        });
    }
}

/// The headers or the footers of a document: on odd pages, on even pages, and on the first.
struct Set([Option<Vec<Block>>; 3]);

impl Set {
    fn of(bands: Vec<Band>) -> Set {
        let mut set = Set([None, None, None]);
        for band in bands {
            let has_text = |block: &Block| matches!(block, Block::Paragraph(p) if !p.inlines.is_empty());
            if !band.blocks.iter().any(has_text) {
                continue;
            }
            let on = [band.is_on_odd, band.is_on_even, band.is_on_first];
            for (own, _) in set.0.iter_mut().zip(on).filter(|(_, is_on)| *is_on) {
                *own = Some(band.blocks.clone());
            }
        }
        set
    }

    fn has_even(&self) -> bool {
        self.0[0] != self.0[1]
    }

    fn has_first(&self) -> bool {
        self.0[0] != self.0[2]
    }

    fn bands(&mut self, has_even: bool, has_first: bool) -> Bands {
        let [odd, even, first] = std::mem::take(&mut self.0);
        Bands { other: odd, even: even.filter(|_| has_even), first: first.filter(|_| has_first) }
    }
}
