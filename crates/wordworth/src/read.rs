//! From a file of Wordworth to a document.

use std::collections::{BTreeMap, HashMap};

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Rgb, What};
use docmeleon_packing::iff::{Chunk, Chunks};
use docmeleon_text::{
    Alignment, Bands, Block, Break, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing,
    Lines, ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Section, Sides, TabKind,
    TabLeader, TabStop,
};

use crate::boxes::{Placed, among};
use crate::file::{CHANGE, File, Height, Look, Para, byte, changes, long, place, thousandths};
use crate::flow::{At, Flow, LINE_END};
use crate::looks::Looks;
use crate::pages::{Frame, Sheet};
use crate::styles::{Raw, Styles};

/// How many bytes say one tab stop.
const STOP: usize = 6;
/// Letters that stand for something else.
const PAGE_NUMBER: u8 = 1;
const DATE: u8 = 2;
const TIME: u8 = 3;
const PAGE_COUNT: u8 = 4;
const BOOKMARK: u8 = 5;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(2 * file.len())?;
    let chunks = file.chunks().ok_or(Error::NotThisFormat)?;
    let mut survey = Survey::default();
    survey.chunks(chunks, 0, &mut budget)?;
    survey.looks.settle(&survey.counts);
    let Survey { looks, sheet, version, .. } = survey;
    let document =
        Document { default_chars: looks.usual(), fonts: looks.known_fonts(), ..Document::default() };
    let mut reader = Reader {
        document,
        budget,
        losses: Losses::new(),
        looks,
        styles: Styles::default(),
        sheet,
        version,
        tabs: BTreeMap::new(),
        bands: [Vec::new(), Vec::new()],
    };
    reader.file(chunks)?;
    Ok((reader.document, reader.losses))
}

/// What has to be known of the whole of a file before its first paragraph is made.
struct Survey {
    version: u32,
    looks: Looks,
    sheet: Sheet,
    /// How many letters have which font, by the first letter of each paragraph.
    counts: HashMap<u8, usize>,
}

impl Default for Survey {
    fn default() -> Survey {
        Survey { version: 5, looks: Looks::default(), sheet: Sheet::default(), counts: HashMap::new() }
    }
}

impl Survey {
    fn chunks(&mut self, chunks: Chunks<'_>, depth: usize, budget: &mut Budget) -> Result<(), Error> {
        budget.depth(depth)?;
        let mut font = 0xff;
        for chunk in chunks {
            budget.work(1)?;
            match &chunk.name {
                b"WVRN" => self.version = long(chunk.data, 0),
                b"WFNT" => self.looks.add_font(chunk.data, budget)?,
                b"WKCO" => self.looks.set_colors(chunk.data),
                b"WDOC" => self.sheet = Sheet::of(chunk.data),
                b"WPAR" => font = byte(chunk.data, 21),
                b"WTXT" => *self.counts.entry(font).or_default() += chunk.data.len(),
                _ => {}
            }
            if let Some(form) = chunk.form() {
                budget.work(chunk.data.len())?;
                self.chunks(form.chunks, depth + 1, budget)?;
            }
        }
        Ok(())
    }
}

/// A header or a footer.
struct Band {
    is_on_even: bool,
    is_on_odd: bool,
    is_on_first: bool,
    blocks: Vec<Block>,
}

/// What a page or a column starts with that has not come yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    Page,
    Column,
}

/// Text that is being read: that of the pages, of a header, of a box or of a cell.
pub(crate) struct Text {
    frame: Frame,
    para: Para,
    stops: Vec<TabStop>,
    start: Option<Start>,
    /// Where paragraphs are, if somebody asks for it.
    flow: Option<Flow>,
    pub(crate) blocks: Vec<Block>,
    /// For each of them.
    pub(crate) places: Vec<At>,
    /// Whether it has any letters.
    pub(crate) has_letters: bool,
}

impl Text {
    pub(crate) fn new(frame: Frame) -> Text {
        Text {
            frame,
            para: Para { left: frame.left, first: frame.left, right: frame.right, ..Para::default() },
            stops: Vec::new(),
            start: None,
            flow: None,
            blocks: Vec::new(),
            places: Vec::new(),
            has_letters: false,
        }
    }
}

pub(crate) struct Reader {
    document: Document,
    pub(crate) budget: Budget,
    losses: Losses,
    pub(crate) looks: Looks,
    styles: Styles,
    pub(crate) sheet: Sheet,
    version: u32,
    /// How many paragraphs have their tab stops so far apart.
    tabs: BTreeMap<i64, usize>,
    bands: [Vec<Band>; 2],
}

impl Reader {
    /// Adds a picture to the document, from a form `ILBM`.
    pub(crate) fn add_picture(&mut self, data: Vec<u8>) -> PlacedPicture {
        let picture = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind: PictureKind::Ilbm, data: data.into() });
        PlacedPicture { picture, width: None, height: None, crop: Sides::default(), description: None }
    }

    pub(crate) fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn file(&mut self, mut chunks: Chunks<'_>) -> Result<(), Error> {
        let mut body = Text { flow: Some(Flow::new(&self.sheet)), ..Text::new(self.sheet.frame()) };
        let mut band: Option<(usize, Text)> = None;
        let mut placed = Vec::new();
        while let Some(chunk) = chunks.next() {
            let text = band.as_mut().map_or(&mut body, |(_, text)| text);
            if self.is_text(text, chunk, &mut chunks)? {
                continue;
            }
            match &chunk.name {
                b"WHED" | b"WFOT" => {
                    self.end_band(band.take());
                    let which = usize::from(chunk.name == *b"WFOT");
                    band = Some((which, self.start_band(which, chunk.data)?));
                }
                b"WSTY" => {
                    let raw = Raw::of(chunk.data, self.version);
                    let paras = self.props(&raw.para, Frame::default());
                    let paras = paras.beyond(&ParaProps::default(), &plain());
                    self.styles.add(raw, paras, &self.looks, &mut self.budget)?;
                }
                b"WSTT" => {
                    let stops = self.stops(chunk.data, 0, b' ')?;
                    self.styles.set_tabs(stops);
                }
                b"WINF" => self.set_info(chunk.data),
                b"FORM" => {
                    let Some(form) = chunk.form().filter(|form| form.name == *b"GTID") else {
                        self.lose(What::Unknown, How::Dropped, chunk.place);
                        continue;
                    };
                    self.pages_of_boxes(form.chunks, &mut placed)?;
                }
                b"WPIC" => {
                    let mut ahead = chunks;
                    match ahead.next().filter(|next| next.name == *b"BODY") {
                        Some(rows) => {
                            chunks = ahead;
                            self.picture(chunk, rows.data, &mut placed)?;
                        }
                        None => self.lose(What::Picture, How::Dropped, chunk.place),
                    }
                }
                // What was taken before, the bytes of a picture, and how the program and the screen were set.
                b"WVRN" | b"WFNT" | b"WDOC" | b"WKCO" | b"BODY" | b"WSMD" | b"WPAL" | b"WPF0" | b"WPF1"
                | b"WPF2" | b"WGRD" | b"WBUL" => {}
                // The names of bookmarks; where they stand is told.
                b"WBOK" => {}
                _ => self.lose(What::Unknown, How::Dropped, chunk.place),
            }
        }
        self.end_band(band);
        if let Some(place) = chunks.damage() {
            self.lose(What::Damage, How::Dropped, place);
        }
        self.finish(body, placed)
    }

    /// Takes a chunk if it is one of those that texts are made of.
    pub(crate) fn is_text(
        &mut self,
        text: &mut Text,
        chunk: Chunk<'_>,
        chunks: &mut Chunks<'_>,
    ) -> Result<bool, Error> {
        let Chunk { name, place, data } = chunk;
        match &name {
            b"WPAR" => {
                text.para = Para::of(data, self.version);
                text.stops.clear();
                *self.tabs.entry(text.para.tab).or_default() += 1;
                if text.para.has_more {
                    self.lose(What::ParagraphFormat, How::Dropped, place);
                }
            }
            b"WTAB" => text.stops = self.stops(data, text.frame.left, text.para.fill)?,
            b"WTXT" => {
                // What looks otherwise than the first letter is said after the text.
                let mut ahead = *chunks;
                let next = ahead.next().filter(|chunk| chunk.name == *b"WFSC");
                if next.is_some() {
                    *chunks = ahead;
                }
                self.paragraph(text, data, next.map_or(&[], |chunk| chunk.data), place)?;
            }
            b"WPAG" => {
                text.start = Some(Start::Page);
                text.flow.iter_mut().for_each(Flow::next_page);
            }
            b"WCBK" => {
                text.start = Some(if self.sheet.columns > 1 { Start::Column } else { Start::Page });
                text.flow.iter_mut().for_each(Flow::next_column);
            }
            // Which bookmark a letter is, and how the program ties boxes together.
            b"WSPC" | b"WLNK" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn start_band(&mut self, which: usize, data: &[u8]) -> Result<Text, Error> {
        self.budget.memory(size_of::<Band>())?;
        let pages = byte(data, 0);
        self.bands[which].push(Band {
            is_on_even: pages & 1 != 0,
            is_on_odd: pages & 2 != 0,
            is_on_first: pages & 3 != 0 && byte(data, 1) != 0,
            blocks: Vec::new(),
        });
        Ok(Text::new(self.sheet.frame()))
    }

    fn end_band(&mut self, band: Option<(usize, Text)>) {
        let Some((which, text)) = band.filter(|(_, text)| text.has_letters) else { return };
        if !self.sheet.has_bands {
            self.losses.add(What::Header, How::Dropped, Place::Document);
        } else if let Some(band) = self.bands[which].last_mut() {
            band.blocks = text.blocks;
        }
    }

    /// Takes a chunk `WINF`: the title, and after it the author.
    fn set_info(&mut self, data: &[u8]) {
        let of = |from: usize, to: usize| {
            let letters = data.get(from..to.min(data.len())).unwrap_or_default();
            Some(crate::file::name(letters)).filter(|name| !name.trim().is_empty())
        };
        (self.document.info.title, self.document.info.author) = (of(0, 120), of(124, 168));
    }

    /// Tab stops, from where a text begins.
    fn stops(&mut self, data: &[u8], left: i64, fill: u8) -> Result<Vec<TabStop>, Error> {
        self.budget.memory(data.len() / STOP * size_of::<TabStop>())?;
        let leader = match fill {
            b'.' => TabLeader::Dots,
            b'-' => TabLeader::Hyphens,
            b'_' => TabLeader::Line,
            b'=' => TabLeader::Equals,
            _ => TabLeader::None,
        };
        let stop = |stop: &[u8; STOP]| TabStop {
            position: thousandths(place(stop, 0) - left),
            kind: match byte(stop, 4) {
                2 => TabKind::Right,
                3 => TabKind::Center,
                4 => TabKind::Decimal,
                _ => TabKind::Left,
            },
            leader,
        };
        let mut stops: Vec<TabStop> = data.as_chunks::<STOP>().0.iter().map(stop).collect();
        stops.sort_by_key(|stop| stop.position);
        Ok(stops)
    }

    fn paragraph(&mut self, to: &mut Text, text: &[u8], said: &[u8], place: usize) -> Result<(), Error> {
        self.budget.memory(size_of::<Paragraph>() + to.stops.len() * size_of::<TabStop>())?;
        let mut paras = self.props(&to.para, to.frame);
        paras.tabs = Some(to.stops.clone());
        let style = self.styles.id(to.para.style);
        let (chars_below, paras_below) = match self.styles.get(style) {
            Some(style) => (style.chars.clone(), &style.paras),
            None => (CharProps::default(), &ParaProps::default()),
        };
        let mut props = paras.beyond(paras_below, &plain());
        let mut inlines = Vec::new();
        match to.start.take() {
            Some(Start::Page) => props.page_break_before = Some(true),
            Some(Start::Column) => inlines.push(Inline::new(InlineKind::Break(Break::Column))),
            None => {}
        }
        let (mut from, mut look) = (0, to.para.look);
        for (at, next) in changes(said, self.version) {
            if at > text.len() {
                self.lose(What::Damage, How::Dropped, place);
                continue;
            }
            // Some are said twice, from the first letter on; the last one holds.
            let at = at.max(from);
            self.budget.memory(CHANGE)?;
            self.run(&text[from..at], look, &chars_below, place + from, &mut inlines)?;
            (from, look) = (at, next);
        }
        self.run(&text[from..], look, &chars_below, place + from, &mut inlines)?;
        to.has_letters |= inlines.iter().any(|inline| !matches!(inline.kind, InlineKind::Tab));
        if let Some(flow) = &mut to.flow {
            self.budget.work(text.len())?;
            self.budget.memory(size_of::<At>())?;
            to.places.push(flow.pass(&to.para, self.looks.size(to.para.look.font), text));
        }
        let mark = self.chars(look, &chars_below);
        to.blocks.push(Block::Paragraph(Paragraph { style, props, inlines, mark, ..Paragraph::default() }));
        Ok(())
    }

    /// What a look has that is not said already.
    pub(crate) fn chars(&mut self, look: Look, below: &CharProps) -> CharProps {
        let unsaid = CharProps {
            bold: Some(false),
            italic: Some(false),
            underline: Some(Default::default()),
            color: Some(Color::Auto),
            ..self.looks.usual()
        };
        self.looks.props(look).beyond(below, &unsaid)
    }

    /// What a paragraph is like, without its tab stops. What is not said is as in [`plain`].
    fn props(&self, para: &Para, frame: Frame) -> ParaProps {
        let points = |points: u8| Some(Length::points(points.into()));
        ParaProps {
            alignment: Some(match para.alignment {
                1 => Alignment::Center,
                2 => Alignment::Right,
                3 => Alignment::Justify,
                _ => Alignment::Left,
            }),
            left: Some(thousandths(para.left - frame.left)),
            right: Some(thousandths(para.right - frame.right)),
            first_line: Some(thousandths(para.first - para.left)),
            above: points(para.above),
            below: points(para.below),
            line_spacing: Some(match para.height {
                Height::Auto => LineSpacing::Multiple(Lines::ONE),
                Height::Loose => LineSpacing::Multiple(Lines::new(7, 6)),
                Height::Points(count) => LineSpacing::Exactly(Length::points(count.into())),
            }),
            keep_together: Some(para.is_together),
            hyphenation: Some(para.is_hyphenated),
            ..ParaProps::default()
        }
    }

    /// Letters with one look.
    fn run(
        &mut self,
        text: &[u8],
        look: Look,
        below: &CharProps,
        place: usize,
        inlines: &mut Vec<Inline>,
    ) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        if look.has_more {
            self.lose(What::CharacterFormat, How::Dropped, place);
        }
        let props = self.chars(look, below);
        let mut letters = String::new();
        let mut put = |kind: InlineKind, budget: &mut Budget| -> Result<(), Error> {
            budget.memory(size_of::<Inline>())?;
            inlines.push(Inline { props: props.clone(), ..Inline::new(kind) });
            Ok(())
        };
        for (at, &byte) in text.iter().enumerate() {
            let field = |kind| InlineKind::Field(Field { kind, result: Vec::new() });
            let kind = match byte {
                b'\t' => InlineKind::Tab,
                PAGE_NUMBER => field(FieldKind::PageNumber),
                DATE => field(FieldKind::Date),
                TIME => field(FieldKind::Time),
                PAGE_COUNT => field(FieldKind::PageCount),
                LINE_END => continue,
                0..b' ' | 0x7f..=0x9f => {
                    let what = if byte == BOOKMARK { What::Bookmark } else { What::Character };
                    self.losses.add(what, How::Dropped, Place::Byte((place + at) as u64));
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

    fn finish(&mut self, body: Text, placed: Vec<Placed>) -> Result<(), Error> {
        self.budget.memory((body.blocks.len() + placed.len()) * size_of::<Block>())?;
        let mut blocks = among(body.blocks, &body.places, placed);
        if blocks.is_empty() {
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        let [mut headers, mut footers] = std::mem::take(&mut self.bands).map(Set::of);
        let has_even = headers.has_even() || footers.has_even();
        let has_first = headers.has_first() || footers.has_first();
        let tab = self.tabs.iter().filter(|(tab, _)| **tab > 0).max_by_key(|(_, count)| **count);
        self.document.default_tab = Some(tab.map_or(Length::points(36), |(tab, _)| thousandths(*tab)));
        self.document.styles = std::mem::take(&mut self.styles).finish();
        self.document.even_pages_differ = has_even;
        self.document.sections.push(Section {
            page: self.sheet.page(),
            columns: self.sheet.columns(),
            first_page: Some(self.sheet.first.into()).filter(|&first| first != 1),
            first_page_differs: has_first,
            headers: headers.bands(has_even, has_first),
            footers: footers.bands(has_even, has_first),
            blocks,
            ..Section::default()
        });
        Ok(())
    }

    /// The colour that stands for a number in the head of a box, if it is one to see on white paper.
    pub(crate) fn fill(&self, number: u32) -> Option<Color> {
        // The highest bit says that it is the number of a colour, and not that there is none.
        let color = self.looks.color(number.checked_sub(1 << 31)?)?;
        (color != Rgb::WHITE).then_some(Color::Rgb(color))
    }
}

/// What a paragraph is like of which nothing is said.
fn plain() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        above: Some(Length::ZERO),
        below: Some(Length::ZERO),
        line_spacing: Some(LineSpacing::Multiple(Lines::ONE)),
        tabs: Some(Vec::new()),
        keep_together: Some(false),
        hyphenation: Some(false),
        ..ParaProps::default()
    }
}

/// The headers or the footers of a document: on odd pages, on even pages, and on the first.
struct Set([Option<Vec<Block>>; 3]);

impl Set {
    fn of(bands: Vec<Band>) -> Set {
        let mut set = Set([None, None, None]);
        for band in bands.into_iter().filter(|band| !band.blocks.is_empty()) {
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
