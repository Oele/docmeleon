//! From the parts of a file to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, Unit, What};
use docmeleon_packing::{charset, font_name::face};
use docmeleon_text::{
    Alignment, Bands, Block, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Lines,
    Page, ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Position, Section, Sides,
    TabKind, TabLeader, TabStop, Underline,
};

use crate::file::{self, Band, File, Look, Object, Piece, pieces};

/// Bits of how letters look.
const BOLD: u16 = 1;
const LIGHT: u16 = 2;
const ITALIC: u16 = 4;
const UNDERLINED: u16 = 8;
const OUTLINE: u16 = 0x10;
const SHADOW: u16 = 0x20;
const HIGHER: u16 = 0x40;
const LOWER: u16 = 0x80;
/// What a tab stop is, and where.
const STOP_KIND: u32 = 14;
const STOP_PLACE: u16 = 0x3fff;
/// A picture that is no wider or no higher than so many dots is a line.
const THIN: i32 = 8;
/// The kinds of objects that are pictures.
const METAFILE: u8 = 5;
const IMAGE: u8 = 6;
/// The letters of fonts with signs.
const SIGNS: u32 = 0xf000;
/// How far the usual tab stops are from each other: half an inch.
const HALF_INCH: Length = Length::points(36);
/// Lengths of the page are in quarters of an inch; these are the parts of one that are kept.
const PARTS: f64 = 9000.0;
const PART: Unit = Unit::per_inch(36_000);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let len = file.to_bytes().len();
    budget.work(len)?;
    // Each entry of a list takes its room in the file, and not much more here.
    budget.memory(len.saturating_mul(4))?;
    let parts = file.parts();
    let mut fonts = HashMap::new();
    for font in &parts.fonts {
        fonts.entry(font.number).or_insert_with(|| Font::parse(font.name));
    }
    let bands = file.bands();
    for band in &bands {
        // The list has the fonts of the text only.
        if !band.text.is_empty() && !band.font.is_empty() {
            fonts.entry(band.look.font.into()).or_insert_with(|| Font::parse(band.font));
        }
    }
    let mut reader = Reader {
        budget,
        losses: Losses::new(),
        pictures: Vec::new(),
        fonts,
        usual: usual(&parts.paragraphs),
    };
    if let Some(place) = parts.broken {
        reader.lose(What::Damage, How::Dropped, place);
    }
    let default_chars = reader.chars(reader.usual);
    let mut section = Section { page: paper(file, bands.map(|band| band.distance)), ..Section::default() };
    section.first_page = Some(file.first_page().into()).filter(|&first| first > 1);
    let width = section.page.width - section.page.margins.left - section.page.margins.right;
    [section.headers, section.footers] = [reader.band(&bands[0], width)?, reader.band(&bands[1], width)?];
    let mut rows = reader.rows(&parts.objects)?.into_iter().peekable();
    // How far down the text it is, and how far the pictures go that were there up to now.
    let (mut top, mut covered) = (0, 0);
    for paragraph in &parts.paragraphs {
        let middle = top + i64::from(paragraph.whole_height) / 2;
        top += i64::from(paragraph.whole_height);
        let paragraph = reader.paragraph(paragraph, width)?;
        let is_room = paragraph.inlines.is_empty() && paragraph.props.page_break_before.is_none();
        let is_below = rows.peek().is_some_and(|row| row.top < top);
        // Pictures lie on the text here. Empty paragraphs that make room for them go, now that they stand in it.
        if !is_room || !is_below && middle > covered {
            section.blocks.push(Block::Paragraph(paragraph));
        }
        while let Some(row) = rows.next_if(|row| row.top < top) {
            covered = covered.max(row.bottom);
            section.blocks.push(Block::Paragraph(row.paragraph()));
        }
    }
    section.blocks.extend(rows.map(|row| Block::Paragraph(row.paragraph())));
    if section.blocks.is_empty() {
        section.blocks.push(Block::Paragraph(Paragraph::default()));
    }
    for (place, _) in &parts.notes {
        reader.lose(What::Comment, How::Dropped, *place);
    }
    let document = Document {
        default_chars,
        default_tab: Some(HALF_INCH),
        sections: vec![section],
        pictures: reader.pictures,
        ..Document::default()
    };
    Ok((document, reader.losses))
}

/// A font by its name.
struct Font {
    chars: CharProps,
    has_signs: bool,
}

impl Font {
    fn parse(name: &[u8]) -> Font {
        let face = face(&letters(name, false));
        let chars = CharProps {
            font: (!face.family.is_empty()).then(|| face.family.into()),
            bold: face.is_bold.then_some(true),
            italic: face.is_italic.then_some(true),
            ..CharProps::default()
        };
        Font { chars, has_signs: face.has_signs }
    }
}

/// Pictures that are side by side, in dots.
struct Row {
    top: i64,
    bottom: i64,
    left: i32,
    right: i64,
    inlines: Vec<Inline>,
}

impl Row {
    fn paragraph(self) -> Paragraph {
        let left = Some(self.left).filter(|&left| left > 0).map(wide_dots);
        let props = ParaProps { left, ..ParaProps::default() };
        Paragraph { props, inlines: self.inlines, ..Paragraph::default() }
    }
}

struct Reader {
    budget: Budget,
    losses: Losses,
    pictures: Vec<Picture>,
    fonts: HashMap<u32, Font>,
    /// The look that most letters have.
    usual: Look,
}

impl Reader {
    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn chars(&self, look: Look) -> CharProps {
        let font = self.fonts.get(&look.font.into());
        let mut props = font.map(|font| font.chars.clone()).unwrap_or_default();
        let on = |bit: u16| (look.face & bit != 0).then_some(true);
        props.size = (1..=1000).contains(&look.size).then(|| Length::points(look.size.into()));
        props.bold = on(BOLD).or(props.bold);
        props.italic = on(ITALIC).or(props.italic);
        props.underline = on(UNDERLINED).map(|_| Underline::Single);
        props.outline = on(OUTLINE);
        props.shadow = on(SHADOW);
        props.position = match (look.face & HIGHER != 0, look.face & LOWER != 0) {
            (true, _) => Some(Position::Super),
            (false, true) => Some(Position::Sub),
            (false, false) => None,
        };
        props
    }

    /// The pictures among the objects, from the top to the bottom.
    fn rows(&mut self, objects: &[Object<'_>]) -> Result<Vec<Row>, Error> {
        self.budget.memory(size_of_val(objects))?;
        let mut objects: Vec<&Object<'_>> = objects.iter().collect();
        objects.sort_by_key(|object| (object.edges[1], object.edges[0]));
        let mut rows: Vec<Row> = Vec::new();
        for object in objects {
            let [left, top, width, height] = object.edges;
            // Some programs draw a line as a picture.
            let is_line = width <= THIN || height <= THIN;
            let (what, how) = match object.kind {
                // The rest of an image is in another file.
                IMAGE => (What::Picture, How::Dropped),
                METAFILE if !is_line => (What::Picture, How::Approximated),
                _ => (What::Object, How::Dropped),
            };
            self.lose(what, how, object.place);
            if how == How::Dropped {
                continue;
            }
            self.budget.memory(size_of::<(Row, Picture, Paragraph)>() + object.data.len())?;
            let picture = PictureId(self.pictures.len() as u32);
            self.pictures.push(Picture { kind: PictureKind::Gem, data: object.data.into() });
            let placed = PlacedPicture {
                picture,
                width: Some(wide_dots(width)),
                height: Some(wide_dots(height)),
                crop: Sides::default(),
                description: None,
            };
            let inline = Inline::new(InlineKind::Picture(placed));
            let [right, bottom] =
                [(left, width), (top, height)].map(|(at, size)| i64::from(at) + i64::from(size));
            let top = i64::from(top);
            match rows.last_mut() {
                Some(row) if top < row.bottom && i64::from(left) >= row.right => {
                    (row.right, row.bottom) = (right, row.bottom.max(bottom));
                    row.inlines.push(inline);
                }
                _ => rows.push(Row { top, bottom, left, right, inlines: vec![inline] }),
            }
        }
        Ok(rows)
    }

    /// The header or the footer: what is at the left, in the middle and at the right are parted by tabs.
    fn band(&mut self, band: &Band<'_>, width: Length) -> Result<Bands, Error> {
        if band.text.is_empty() {
            return Ok(Bands::default());
        }
        let mut parts = [const { Vec::new() }; 3];
        let (mut part, mut from) = (0, 0);
        let props = self.chars(band.look).over(&CharProps::default()).without(&self.chars(self.usual));
        let has_signs = self.fonts.get(&band.look.font.into()).is_some_and(|font| font.has_signs);
        let ends = (0..band.text.len()).filter(|&at| band.text[at] == b'#').chain([band.text.len()]);
        for end in ends {
            let code = band.text.get(end + 1);
            let next = match code {
                Some(b'L') => Some(0),
                Some(b'C') => Some(1),
                Some(b'R') => Some(2),
                Some(b'P') => None,
                None if end == band.text.len() => None,
                // Any other sign is one of the text.
                _ => continue,
            };
            if end < from {
                continue;
            }
            let text = letters(&band.text[from..end], has_signs);
            if !text.is_empty() {
                parts[part].push(InlineKind::Text(text));
            }
            if code == Some(&b'P') {
                parts[part]
                    .push(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }));
            }
            part = next.unwrap_or(part);
            from = end + 2;
        }
        let last = parts.iter().rposition(|part| !part.is_empty()).unwrap_or(0);
        let mut inlines = Vec::new();
        for (at, part) in parts.into_iter().enumerate().take(last + 1) {
            if at > 0 {
                inlines.push(InlineKind::Tab);
            }
            inlines.extend(part);
        }
        let stop = |position, kind| TabStop { position, kind, leader: TabLeader::None };
        let stops = [stop(width.scaled(1, 2), TabKind::Center), stop(width, TabKind::Right)];
        let paragraph = Paragraph {
            props: ParaProps { tabs: (last > 0).then(|| stops.into()), ..ParaProps::default() },
            inlines: inlines
                .into_iter()
                .map(|kind| Inline { props: props.clone(), ..Inline::new(kind) })
                .collect(),
            ..Paragraph::default()
        };
        Ok(Bands { other: Some(vec![Block::Paragraph(paragraph)]), ..Bands::default() })
    }

    fn paragraph(&mut self, paragraph: &file::Paragraph<'_>, width: Length) -> Result<Paragraph, Error> {
        self.budget.memory(size_of::<Paragraph>())?;
        let mut look = paragraph.look;
        let mut fields = paragraph.fields.iter();
        let mut inlines = Vec::new();
        let usual = self.chars(self.usual);
        let mut props = self.chars(look).without(&usual);
        let mark = props.clone();
        for (at, piece) in pieces(paragraph.text) {
            let place = paragraph.place + at;
            let kinds = match piece {
                Piece::Look(new) => {
                    look = new;
                    props = self.chars(look).without(&usual);
                    continue;
                }
                Piece::Letters(text) => {
                    let has_signs = self.fonts.get(&look.font.into()).is_some_and(|font| font.has_signs);
                    if look.face & LIGHT != 0 {
                        self.lose(What::CharacterFormat, How::Dropped, place);
                    }
                    let mut kinds = Vec::new();
                    for (at, text) in text.split(|&byte| byte == b'\t').enumerate() {
                        if at > 0 {
                            kinds.push(InlineKind::Tab);
                        }
                        let text = letters(text, has_signs);
                        if text.contains(charset::UNKNOWN) {
                            self.lose(What::Character, How::Replaced, place);
                        }
                        if !text.is_empty() {
                            self.budget.memory(text.len())?;
                            kinds.push(InlineKind::Text(text));
                        }
                    }
                    kinds
                }
                Piece::Field => {
                    let Some(field) = fields.next() else {
                        self.lose(What::Field, How::Dropped, place);
                        continue;
                    };
                    let name = letters(field.name, false).replace(['"', '\\'], "");
                    let result = vec![Inline::text(format!("«{name}»"))];
                    let kind = FieldKind::Word(format!("MERGEFIELD \"{name}\""));
                    vec![InlineKind::Field(Field { kind, result })]
                }
                Piece::Unknown => {
                    self.lose(What::Unknown, How::Dropped, place);
                    continue;
                }
            };
            self.budget.memory(kinds.len() * size_of::<Inline>())?;
            inlines
                .extend(kinds.into_iter().map(|kind| Inline { props: props.clone(), ..Inline::new(kind) }));
        }
        Ok(Paragraph { props: self.props(paragraph, width), inlines, mark, ..Paragraph::default() })
    }

    fn props(&mut self, paragraph: &file::Paragraph<'_>, width: Length) -> ParaProps {
        let some = |length: Length| Some(length).filter(|&length| length != Length::ZERO);
        let [first, left, right] = [paragraph.first, paragraph.left, paragraph.right].map(dots);
        let mut props = ParaProps {
            left: some(left),
            first_line: some(first - left),
            // What is less than a dot comes of the numbers being whole ones.
            right: Some(width - right).filter(|&right| right > dots(1) || right < dots(-1)),
            page_break_before: paragraph.is_on_new_page.then_some(true),
            ..ParaProps::default()
        };
        props.alignment = match paragraph.alignment {
            0 | 1 => None,
            2 => Some(Alignment::Right),
            4 => Some(Alignment::Center),
            8 => Some(Alignment::Justify),
            _ => {
                self.lose(What::ParagraphFormat, How::Dropped, paragraph.place);
                None
            }
        };
        let height = dots(i16::try_from(paragraph.height).unwrap_or(0));
        props.line_spacing = match (paragraph.spacing, paragraph.leading) {
            (0 | 1, 0) => None,
            (2, 0) => Some(LineSpacing::Multiple(Lines::new(3, 2))),
            // The height that the program worked out has the points that are more or less in it.
            (_, 1..) if height > Length::ZERO => Some(LineSpacing::AtLeast(height)),
            (_, ..=-1) if height > Length::ZERO => Some(LineSpacing::Exactly(height)),
            _ => {
                self.lose(What::ParagraphFormat, How::Dropped, paragraph.place);
                None
            }
        };
        if paragraph.has_new_page {
            self.lose(What::ParagraphFormat, How::Dropped, paragraph.place);
        }
        if !paragraph.stops.is_empty() {
            let stop = |&stop: &u16| TabStop {
                position: dots((stop & STOP_PLACE) as i16),
                kind: match stop >> STOP_KIND {
                    1 => TabKind::Right,
                    2 => TabKind::Center,
                    3 => TabKind::Decimal,
                    _ => TabKind::Left,
                },
                leader: TabLeader::None,
            };
            let mut tabs: Vec<TabStop> = paragraph.stops.iter().map(stop).collect();
            tabs.sort_by_key(|tab| tab.position);
            tabs.dedup_by_key(|tab| tab.position);
            props.tabs = Some(tabs);
        }
        props
    }
}

/// Dots of the screen, of which 640 are 7 inches.
fn dots(dots: i16) -> Length {
    wide_dots(dots.into())
}

fn wide_dots(dots: i32) -> Length {
    Length::points(504).scaled(dots.into(), 640)
}

fn letters(text: &[u8], has_signs: bool) -> String {
    let letter = |&byte: &u8| match byte {
        b' ' => ' ',
        ..b' ' | 0x7f => charset::UNKNOWN,
        _ if has_signs => char::from_u32(SIGNS + u32::from(byte)).unwrap_or(charset::UNKNOWN),
        _ => charset::atari_st(byte),
    };
    text.iter().map(letter).collect()
}

/// The look that most of the letters have.
fn usual(paragraphs: &[file::Paragraph<'_>]) -> Look {
    let mut counts: HashMap<Look, usize> = HashMap::new();
    for paragraph in paragraphs {
        let mut look = paragraph.look;
        for (_, piece) in pieces(paragraph.text) {
            match piece {
                Piece::Look(new) => look = new,
                Piece::Letters(text) => *counts.entry(Look { face: 0, ..look }).or_default() += text.len(),
                Piece::Field | Piece::Unknown => {}
            }
        }
    }
    let first = paragraphs.first().map(|paragraph| Look { face: 0, ..paragraph.look }).unwrap_or_default();
    counts.into_iter().max_by_key(|&(look, count)| (count, look)).map_or(first, |(look, _)| look)
}

/// The paper and the margins, with how far the header and the footer are from the edges.
fn paper(file: &File<'_>, bands: [f64; 2]) -> Page {
    // Not finite ones become 0.
    let length = |quarters: f64| Length::new((quarters * PARTS) as i64, PART);
    let [width, height, left, right, top, bottom] = file.page().map(length);
    let [header, footer] = bands.map(length);
    let mut page = Page { header, footer, ..Page::default() };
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
    if !fit(header, footer, page.height) {
        [page.header, page.footer] = [HALF_INCH; 2];
    }
    page
}
