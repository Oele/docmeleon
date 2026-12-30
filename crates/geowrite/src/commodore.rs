//! Documents of geoWrite on GEOS, the system for the Commodore 64 and 128. The same makers wrote it, years before the one for the
//! PC, and nothing in a file is the same: it is a list of records, and each record is a page as the program shows it.

use std::collections::{BTreeSet, HashMap};

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Rgb, What};
use docmeleon_text::{
    Alignment, Bands, Block, CharProps, Document, Field, FieldKind, Font, FontFamily, Inline, InlineKind,
    LineSpacing, Lines, ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Position,
    Section, TabKind, TabStop, Underline,
};

use crate::file::word;

/// A record is kept in as many sectors of a disk as it needs, each with room for so many bytes.
const SECTOR: usize = 254;
/// What the program that made one file of a document of GEOS wrote in the first sector, after `PRG` or `SEQ`.
const SIGN: (usize, &[u8]) = (33, b" formatted GEOS file ");
/// The class of a file, in its second sector: which program it is for, and what it is.
const CLASS: usize = 329;
const GEOWRITE: &[u8] = b"Write Image V";
/// The kind of a file that is a document of a program.
const DOCUMENT: u8 = 7;
/// Where the list of records is, and how many it can have.
const LIST: usize = 2 * SECTOR;
const RECORDS: usize = 127;
/// The first records are pages. Since version 2, two others are the header and the footer.
const PAGES: std::ops::Range<usize> = 0..61;
const OLD_PAGES: std::ops::Range<usize> = 0..64;
const HEADER: usize = 61;
const FOOTER: usize = 62;

/// What a byte below the letters says.
const TAB: u8 = 9;
const NEW_PAGE: u8 = 12;
const RETURN: u8 = 13;
const PICTURE: u8 = 16;
const RULER: u8 = 17;
const LOOK: u8 = 23;

/// How long the ruler of version 1 is, which only the begin of a page has, and the one of version 2 without its first byte.
const OLD_RULER: usize = 20;
const NEW_RULER: usize = 26;
const TABS: usize = 8;

/// The program shows and prints 80 dots per inch from left to right, and 72 from top to bottom.
const DOT: i64 = 18;
/// Its paper, in points.
const PAPER: [i64; 2] = [612, 792];

/// The fonts of the makers of the system, which stand in the guide for programmers.
const FONTS: [(u16, &str); 32] = [
    (0, "BSW"),
    (1, "University"),
    (2, "California"),
    (3, "Roma"),
    (4, "Dwinelle"),
    (5, "Cory"),
    (6, "Tolman"),
    (7, "Bubble"),
    (8, "FontKnox"),
    (9, "Harmon"),
    (10, "Mykonos"),
    (11, "Boalt"),
    (12, "Stadium"),
    (13, "Tilden"),
    (14, "Evans"),
    (15, "Durrant"),
    (16, "Telegraph"),
    (17, "Superb"),
    (18, "Bowditch"),
    (19, "Ormond"),
    (20, "Elmwood"),
    (21, "Hearst"),
    (22, "Brennens"),
    (23, "Channing"),
    (24, "Putnam"),
    (25, "LeConte"),
    (26, "Commodore"),
    (27, "LW_Roma"),
    (28, "LW_Cal"),
    (29, "LW_Greek"),
    (30, "LW_Barrows"),
    (128, "BSW 128"),
];

/// A German system has other letters in place of some signs, and does not say so. These parts of words are in most German texts and in
/// no English one.
const GERMAN: [&[u8]; 11] =
    [b"}ber", b"k|nn", b"m}ss", b"da~", b"mu~", b"gr|~", b"w}rd", b"zur}ck", b"w{hl", b"schlie~", b"f}r "];

/// What is in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A document of geoWrite.
    GeoWrite,
    /// A document of another program of the system.
    Other,
}

impl Kind {
    /// What the bytes of a file are, if they are a document of the system.
    pub fn of(data: &[u8]) -> Option<Kind> {
        let is_at = |at: usize, sign: &[u8]| data.get(at..).is_some_and(|rest| rest.starts_with(sign));
        if !is_at(SIGN.0, SIGN.1) || data.get(22) != Some(&DOCUMENT) {
            return None;
        }
        Some(if is_at(CLASS, GEOWRITE) { Kind::GeoWrite } else { Kind::Other })
    }
}

/// A file as it is: its records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: &'a [u8],
    records: Vec<Option<&'a [u8]>>,
}

impl<'a> File<'a> {
    /// Finds the records.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        match Kind::of(data) {
            None => return Err(Error::NotThisFormat),
            Some(Kind::Other) => return Err(Error::NoText),
            Some(Kind::GeoWrite) => {}
        }
        let Some(list) = data.get(LIST..LIST + SECTOR) else { return Err(Error::NotThisFormat) };
        let mut at = LIST + SECTOR;
        let records = list.as_chunks::<2>().0.iter().take(RECORDS).map(|&[sectors, last]| {
            // A record without a sector is none, or an empty one.
            let before = usize::from(sectors).checked_sub(1)? * SECTOR;
            let start = at;
            at += before + SECTOR;
            let rest = data.get(start..).unwrap_or_default();
            Some(&rest[..rest.len().min(before + usize::from(last).saturating_sub(1))])
        });
        Ok(File { data, records: records.collect() })
    }

    /// Which version the pages are of: `1`, or `2` and later.
    pub fn version(&self) -> [u8; 2] {
        let at = CLASS + GEOWRITE.len();
        [at, at + 2].map(|at| self.data.get(at).copied().unwrap_or_default())
    }

    /// The name of the document.
    pub fn name(&self) -> &'a [u8] {
        let name = self.data.get(3..19).unwrap_or_default();
        name.split(|&byte| byte == 0xa0 || byte == 0).next().unwrap_or_default()
    }

    /// What its user wrote about it.
    pub fn notes(&self) -> &'a [u8] {
        let notes = self.data.get(412..LIST).unwrap_or_default();
        notes.split(|&byte| byte == 0).next().unwrap_or_default()
    }

    /// The bytes of a record, if it is there.
    pub fn record(&self, number: usize) -> Option<&'a [u8]> {
        self.records.get(number).copied().flatten()
    }

    /// Something of the whole document: a word in its second sector.
    fn fact(&self, at: usize) -> u16 {
        word(self.data, SECTOR - 2 + at)
    }
}

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let version = file.version();
    let is_old = version[0] == b'1';
    let all = || (0..RECORDS / 2).filter_map(|number| file.record(number));
    let mut budget = Budget::new(limits);
    budget.work(all().map(|record| record.len() * GERMAN.len()).sum())?;
    let is_german =
        all().any(|record| GERMAN.iter().any(|part| record.windows(part.len()).any(|own| own == *part)));
    let mut maker = Maker {
        file,
        is_old,
        is_german,
        budget,
        losses: Losses::new(),
        pictures: Vec::new(),
        shown: HashMap::new(),
        fonts: BTreeSet::new(),
    };

    let pages: Vec<&[u8]> =
        if is_old { OLD_PAGES } else { PAGES }.filter_map(|number| file.record(number)).collect();
    let mut text = maker.text(&pages)?;
    if text.is_empty() {
        text.push(Made::default());
    }
    let mut document = Document::default();
    let mut section = Section::default();

    // Up to version 2.0 a page is 6 inches wide, and later 8, in the middle of the paper. The margins are those of the widest text.
    let edge = if version == *b"21" { 18 } else { 90 };
    let width = PAPER[0] - 2 * edge;
    let rulers = || text.iter().filter_map(|own| own.ruler.as_ref());
    let left = rulers().map(|ruler| ruler.left.min(ruler.first)).min().unwrap_or_default().max(0);
    let right = rulers().map(|ruler| ruler.right).max().unwrap_or(i64::MAX).min(width * 20 / DOT);
    let right = if right > left { right } else { width * 20 / DOT };
    // A printer leaves out as much above as below.
    let height = i64::from(file.fact(144));
    let above = if (480..=PAPER[1]).contains(&height) { (PAPER[1] - height) / 2 } else { 20 };
    let band = |at: usize| if is_old { 0 } else { i64::from(file.fact(at)).min(PAPER[1] / 3) };
    let page = &mut section.page;
    [page.width, page.height] = PAPER.map(Length::points);
    page.margins.left = Length::points(edge) + dots(left);
    page.margins.right = Length::points(edge + width) - dots(right);
    page.margins.top = Length::points(above + band(140));
    page.margins.bottom = Length::points(above + band(142));
    page.header = Length::points(above);
    page.footer = Length::points(above);

    if !is_old {
        for (number, bands) in [(HEADER, &mut section.headers), (FOOTER, &mut section.footers)] {
            let Some(record) = file.record(number) else { continue };
            let made = maker.text(&[record])?;
            if made.iter().any(|own| !own.paragraph.inlines.is_empty()) {
                let blocks = made.into_iter().map(|own| fields(own).block([left, right])).collect();
                *bands = Bands { other: Some(blocks), ..Bands::default() };
            }
        }
        section.first_page_differs = file.fact(139) & 0x80 != 0;
        section.first_page = Some(u32::from(file.fact(137))).filter(|number| *number > 1);
    }
    section.blocks = text.into_iter().map(|own| own.block([left, right])).collect();
    document.sections.push(section);

    let said = |bytes: &[u8]| {
        let text: String = bytes.iter().map(|&byte| maker.letter(byte).unwrap_or(' ')).collect();
        Some(text.trim().to_owned()).filter(|text| !text.is_empty())
    };
    document.info.title = said(file.name());
    document.info.comment = said(file.notes());
    let about = |&number: &u16| Font {
        name: name(number).unwrap_or_default().into(),
        family: FontFamily::Unknown,
        is_fixed: None,
        other: None,
    };
    document.fonts = maker.fonts.iter().map(about).collect();
    document.pictures = maker.pictures;
    Ok((document, maker.losses))
}

/// So many dots from left to right.
fn dots(count: i64) -> Length {
    Length::twips(count * DOT)
}

fn name(font: u16) -> Option<&'static str> {
    FONTS.iter().find(|(number, _)| *number == font).map(|(_, name)| *name)
}

/// What the program shows above a text. Places are dots from the left edge of the page.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ruler {
    left: i64,
    right: i64,
    /// Where the first line of a paragraph begins.
    first: i64,
    tabs: [u16; TABS],
    how: u8,
}

impl Ruler {
    fn of(own: &[u8], is_old: bool) -> Ruler {
        let dots = |at: usize| i64::from(word(own, at));
        Ruler {
            left: dots(0),
            right: dots(2),
            first: dots(if is_old { 0 } else { 20 }),
            tabs: std::array::from_fn(|n| word(own, 4 + 2 * n)),
            how: if is_old { 0 } else { own.get(22).copied().unwrap_or_default() },
        }
    }

    /// What it makes of a paragraph, between the edges of the text of the document.
    fn props(&self, [left, right]: [i64; 2]) -> ParaProps {
        let mut tabs: Vec<TabStop> = self
            .tabs
            .iter()
            .map(|&tab| (i64::from(tab & 0x7fff), tab & 0x8000 != 0))
            // Those that are not used stand at the right edge.
            .filter(|&(place, _)| place > 0 && place < self.right)
            .map(|(place, is_decimal)| TabStop {
                position: dots(place - left),
                kind: if is_decimal { TabKind::Decimal } else { TabKind::Left },
                ..TabStop::default()
            })
            .collect();
        tabs.sort_by_key(|tab| tab.position);
        tabs.dedup_by_key(|tab| tab.position);
        let is_right = self.right > self.left;
        ParaProps {
            left: Some(dots(self.left - left)).filter(|side| *side != Length::ZERO),
            right: Some(dots(right - self.right)).filter(|side| is_right && *side > Length::ZERO),
            first_line: Some(dots(self.first - self.left)).filter(|side| *side != Length::ZERO),
            alignment: [None, Some(Alignment::Center), Some(Alignment::Right), Some(Alignment::Justify)]
                [usize::from(self.how & 3)],
            line_spacing: match self.how >> 2 & 3 {
                1 => Some(LineSpacing::Multiple(Lines::new(3, 2))),
                2 => Some(LineSpacing::Multiple(Lines::new(2, 1))),
                _ => None,
            },
            tabs: Some(tabs).filter(|tabs| !tabs.is_empty()),
            ..ParaProps::default()
        }
    }
}

/// A paragraph, and the ruler above it.
#[derive(Default)]
struct Made {
    paragraph: Paragraph,
    ruler: Option<Ruler>,
}

impl Made {
    fn block(mut self, edges: [i64; 2]) -> Block {
        if let Some(ruler) = self.ruler {
            let page_break_before = self.paragraph.props.page_break_before;
            self.paragraph.props = ParaProps { page_break_before, ..ruler.props(edges) };
        }
        Block::Paragraph(self.paragraph)
    }
}

/// Whether bytes are nothing but text, with here and there a 0.
fn is_text(mut bytes: &[u8]) -> bool {
    let is_any = bytes.first().is_some_and(|byte| *byte != 0);
    while let [byte, rest @ ..] = bytes {
        let more = match *byte {
            RULER => NEW_RULER,
            LOOK => 3,
            PICTURE => 4,
            0 if rest.first() == Some(&0) => return false,
            0 | TAB | NEW_PAGE | RETURN | 0x20..=0x7e => 0,
            _ => return false,
        };
        bytes = rest.get(more..).unwrap_or_default();
    }
    is_any
}

struct Maker<'a> {
    file: &'a File<'a>,
    is_old: bool,
    is_german: bool,
    budget: Budget,
    losses: Losses,
    pictures: Vec<Picture>,
    /// Which picture of the document each record is, if it can be read.
    shown: HashMap<u8, Option<PictureId>>,
    /// The fonts that the text has.
    fonts: BTreeSet<u16>,
}

impl Maker<'_> {
    fn letter(&self, byte: u8) -> Option<char> {
        Some(match byte {
            b'[' if self.is_german => 'Ä',
            b'\\' if self.is_german => 'Ö',
            b']' if self.is_german => 'Ü',
            b'{' if self.is_german => 'ä',
            b'|' if self.is_german => 'ö',
            b'}' if self.is_german => 'ü',
            b'~' if self.is_german => 'ß',
            0x20..=0x7e => char::from(byte),
            _ => return None,
        })
    }

    /// The paragraphs on some pages. One that does not end on its page goes on on the next one.
    fn text(&mut self, pages: &[&[u8]]) -> Result<Vec<Made>, Error> {
        let mut all = Vec::new();
        let mut made = Made::default();
        let mut ruler = None;
        let mut look = CharProps::default();
        let mut text = String::new();
        let mut starts = false;
        for &page in pages {
            self.budget.work(page.len())?;
            self.budget.memory(2 * page.len())?;
            let mut at = 0;
            if self.is_old {
                ruler = Some(Ruler::of(page, true));
                at = OLD_RULER;
            }
            while let Some(&byte) = page.get(at) {
                at += 1;
                if byte == 0 {
                    // The end, but for files that someone has damaged.
                    self.budget.work(page.len())?;
                    if !is_text(&page[at..]) {
                        break;
                    }
                    self.losses.add(What::Damage, How::Dropped, Place::Document);
                    continue;
                }
                if made.ruler.is_none() && byte != RULER {
                    made.ruler.clone_from(&ruler);
                }
                if let Some(c) = self.letter(byte) {
                    text.push(c);
                    continue;
                }
                self.budget.memory(2 * size_of::<Inline>())?;
                if !text.is_empty() {
                    let kind = InlineKind::Text(std::mem::take(&mut text));
                    made.paragraph.inlines.push(Inline { props: look.clone(), ..Inline::new(kind) });
                }
                let own = page.get(at..).unwrap_or_default();
                match byte {
                    TAB => {
                        let tab = Inline::new(InlineKind::Tab);
                        made.paragraph.inlines.push(Inline { props: look.clone(), ..tab });
                    }
                    RETURN | NEW_PAGE => {
                        let is_empty = made.paragraph.inlines.is_empty();
                        // What ends a page stands on a line of its own: that is no paragraph.
                        if byte == RETURN || !is_empty || starts {
                            self.budget.memory(size_of::<Made>() + TABS * size_of::<TabStop>())?;
                            if std::mem::take(&mut starts) {
                                made.paragraph.props.page_break_before = Some(true);
                            }
                            made.paragraph.mark = look.clone();
                            all.push(std::mem::take(&mut made));
                        }
                        starts |= byte == NEW_PAGE;
                        made.ruler = None;
                    }
                    RULER => {
                        ruler = Some(Ruler::of(own, false));
                        at += NEW_RULER;
                    }
                    LOOK => {
                        look = self.look(word(own, 0), own.get(2).copied().unwrap_or_default());
                        at += 3;
                    }
                    PICTURE => {
                        at += 4;
                        let picture = match own.first_chunk::<4>() {
                            Some(&[.., number]) => self.picture(number)?,
                            None => None,
                        };
                        match picture {
                            Some(id) => {
                                let width = Some(dots(8 * i64::from(own[0])));
                                let height = Some(Length::points(word(own, 1).into()));
                                let placed = PlacedPicture { width, height, ..PlacedPicture::new(id) };
                                made.paragraph.inlines.push(Inline::new(InlineKind::Picture(placed)));
                            }
                            None => self.losses.add(What::Picture, How::Dropped, Place::Document),
                        }
                    }
                    _ => {
                        self.losses.add(What::Character, How::Replaced, Place::Document);
                        text.push(char::REPLACEMENT_CHARACTER);
                    }
                }
            }
        }
        if !text.is_empty() {
            let kind = InlineKind::Text(text);
            made.paragraph.inlines.push(Inline { props: look.clone(), ..Inline::new(kind) });
        }
        if !made.paragraph.inlines.is_empty() {
            made.paragraph.props.page_break_before = starts.then_some(true);
            made.paragraph.mark = look;
            all.push(made);
        }
        Ok(all)
    }

    /// What letters look like: their font and size in one word, and bits.
    fn look(&mut self, font: u16, bits: u8) -> CharProps {
        let (number, size) = (font >> 6, font & 63);
        let is = |bit: u8| (bits & bit != 0).then_some(true);
        let black = Color::Rgb(Rgb::from_bytes([0; 3]));
        let white = Color::Rgb(Rgb::from_bytes([255; 3]));
        let mut look = CharProps {
            size: (size > 0).then_some(Length::points(size.into())),
            bold: is(0x40),
            italic: is(0x10),
            outline: is(0x08),
            underline: is(0x80).map(|_| Underline::Single),
            position: is(0x04).map(|_| Position::Super).or(is(0x02).map(|_| Position::Sub)),
            color: is(0x20).map(|_| white),
            background: is(0x20).map(|_| black),
            ..CharProps::default()
        };
        match name(number) {
            Some(name) => {
                self.fonts.insert(number);
                look.font = Some(name.into());
            }
            None => self.losses.add(What::Font, How::Dropped, Place::Document),
        }
        look
    }

    /// The picture in a record.
    fn picture(&mut self, number: u8) -> Result<Option<PictureId>, Error> {
        if let Some(&known) = self.shown.get(&number) {
            return Ok(known);
        }
        let made = match self.file.record(number.into()) {
            Some(record) if usize::from(number) >= PAGES.end => bitmap(record, &mut self.budget)?,
            _ => None,
        };
        let id = made.map(|(data, has_colors)| {
            if has_colors {
                self.losses.add(What::Picture, How::Approximated, Place::Document);
            }
            self.pictures.push(Picture { kind: PictureKind::Dib, data: data.into() });
            PictureId(self.pictures.len() as u32 - 1)
        });
        self.shown.insert(number, id);
        Ok(id)
    }
}

/// Unpacks bytes until there are so many. A part that is said to be there more than once is packed itself.
fn unpack(mut packed: &[u8], most: usize, is_part: bool) -> Vec<u8> {
    let mut out = Vec::new();
    while let [count, rest @ ..] = packed
        && out.len() < most
    {
        let count = usize::from(*count);
        packed = match (count, rest) {
            (_, []) => break,
            (0..128, [byte, rest @ ..]) => {
                out.resize(out.len() + count, *byte);
                rest
            }
            (221.., [times, rest @ ..]) if !is_part => {
                let (part, rest) = rest.split_at(rest.len().min(count - 220));
                let part = unpack(part, most, true);
                for _ in 0..*times {
                    out.extend(&part);
                }
                rest
            }
            _ => {
                let (part, rest) = rest.split_at(rest.len().min(count - 128));
                out.extend(part);
                rest
            }
        };
    }
    out.truncate(most);
    out
}

/// A picture as a bitmap of Windows, and whether it has other colors than most: these are lost. None if some of it is not there.
fn bitmap(record: &[u8], budget: &mut Budget) -> Result<Option<(Vec<u8>, bool)>, Error> {
    let [width, low, high, packed @ ..] = record else { return Ok(None) };
    let (width, height) = (usize::from(*width), usize::from(u16::from_le_bytes([*low, *high])));
    let len = width * height;
    // One byte can become 127, or 255 times as many if it is in a part.
    if len == 0 || len > packed.len().saturating_mul(127 * 255) {
        return Ok(None);
    }
    let row = width.next_multiple_of(4);
    budget.memory(2 * len + row * height)?;
    budget.work(2 * len)?;
    let all = unpack(packed, len + len / 8, false);
    if all.len() < len {
        return Ok(None);
    }
    let (rows, colors) = all.split_at(len);
    // Light grey with dark grey on it is what the system has if its user chose no colors.
    let has_colors = colors.iter().any(|&color| color != 0xbf);

    let mut out = Vec::new();
    for number in [40, 8 * width as u32, height as u32, 1 | 1 << 16] {
        out.extend(number.to_le_bytes());
    }
    out.resize(40, 0);
    out.extend([255, 255, 255, 0, 0, 0, 0, 0]);
    for own in rows.rchunks_exact(width) {
        out.extend(own);
        out.resize(out.len() + row - width, 0);
    }
    Ok(Some((out, has_colors)))
}

/// In headers and footers, these words in capitals are the number of the page, the day and the time. The other ones are German.
fn fields(mut made: Made) -> Made {
    const WORDS: [(&str, FieldKind); 6] = [
        ("PAGE", FieldKind::PageNumber),
        ("SEITE", FieldKind::PageNumber),
        ("DATE", FieldKind::Date),
        ("DATUM", FieldKind::Date),
        ("TIME", FieldKind::Time),
        ("ZEIT", FieldKind::Time),
    ];
    let mut inlines = Vec::new();
    for inline in made.paragraph.inlines {
        let InlineKind::Text(text) = &inline.kind else {
            inlines.push(inline);
            continue;
        };
        let mut rest = text.as_str();
        let mut push = |kind: InlineKind| inlines.push(Inline { kind, ..inline.clone() });
        loop {
            let found = WORDS
                .iter()
                .filter_map(|(word, kind)| Some((rest.find(word)?, *word, kind)))
                .min_by_key(|f| f.0);
            let Some((at, word, kind)) = found else { break };
            if at > 0 {
                push(InlineKind::Text(rest[..at].into()));
            }
            let result = vec![Inline { kind: InlineKind::Text(word.into()), ..inline.clone() }];
            push(InlineKind::Field(Field { kind: kind.clone(), result }));
            rest = &rest[at + word.len()..];
        }
        if !rest.is_empty() {
            push(InlineKind::Text(rest.into()));
        }
    }
    made.paragraph.inlines = inlines;
    made
}
