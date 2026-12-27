//! The parts of a WriteNow file.
//!
//! WriteNow has had two kinds of files: one of versions 1 and 2, and one of 3 and 4. The latter is a store of blocks, of which a
//! root says what each is. Both have the same in them, coded much alike, so both are taken apart into the same [`Parts`], as
//! WriteNow 4 has them. Nothing here fails on damage: it is left out and counted.

use std::borrow::Cow;
use std::ops::Range;

use docmeleon_core::{Budget, Error, Limits, Rgb, What};
use docmeleon_packing::charset;

use crate::items::{self, Item, Known, Look, Ruler, Space};
use crate::old;
use crate::records::{Block, Coded, Records, Written};

const SIGNATURE: &[u8] = b"WriteNow";
/// Where the blocks start, and where the place of the root is.
const CHAIN: usize = 0x30;
const ROOT_POINTER: usize = 0x14;
/// How long the head of a block is.
pub(crate) const HEAD: usize = 16;
/// In the root: where its ten slots start, and how long all of it is.
const SLOTS: usize = 0x14;
const ROOT_LENGTH: usize = 0x8c + 334;
/// The settings before the first picture in their list.
const FIRST_PICTURE: usize = 8;

/// Bits of an entry that points at a block.
mod flag {
    pub(super) const UNUSED: u32 = 0x8000_0000;
    pub(super) const USED: u32 = 0x4000_0000;
    pub(super) const CHAR_RECORDS: u32 = 0x2000_0000;
    pub(super) const PARA_RECORDS: u32 = 0x0400_0000;
    pub(super) const PAGE: u32 = 0x1000_0000;
    pub(super) const COLUMN: u32 = 0x0800_0000;
    pub(super) const KEEP: u32 = 0x0100_0000;
    pub(super) const TABLE: u32 = 0x0020_0000;
    /// Of what a marker brings in: for all pages, or for those with an odd number. Without either, those with an even one.
    pub(super) const ALL_PAGES: u32 = 0x2000_0000;
    pub(super) const ODD_PAGES: u32 = 0x0400_0000;
}

/// Kinds of blocks.
mod kind {
    pub(super) const ROOT: u16 = 0;
    pub(super) const INDEX: u16 = 1;
    pub(super) const TEXT: u16 = 2;
    pub(super) const SETTINGS: u16 = 3;
    pub(super) const COLORS: u16 = 4;
    pub(super) const STYLES: u16 = 5;
    pub(super) const FONTS: u16 = 6;
    pub(super) const NOT_KNOWN: u16 = 7;
    pub(super) const NOT_KNOWN_SETTINGS: u16 = 13;
    pub(super) const PICTURE: u16 = 14;
    pub(super) const PRINT_RECORD: u16 = 15;
    /// "WT": what WriteThen leaves there.
    pub(super) const WRITETHEN: u16 = 0x5754;
}

pub(crate) fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at.checked_add(2)?).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

pub(crate) fn long(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at.checked_add(4)?).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Which programs a file is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Version {
    /// WriteNow 2.2 and older. Their files have no signature.
    Old,
    /// WriteNow 3 and 4.
    New,
}

/// A WriteNow file, taken apart as far as its [`Version`]; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    version: Version,
}

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// The main text. A new part of it starts at a page break, at a table and where text is kept on one page.
    pub main: Vec<Text>,
    /// The header and the footer that the document starts with, and then those that [`Item::Header`] and [`Item::Footer`] in the main
    /// text bring in, in their order.
    pub bands: Vec<Text>,
    /// On which pages each of the latter is.
    pub band_pages: Vec<Pages>,
    /// The footnotes, in the order of [`Item::Note`] in the main text.
    pub notes: Vec<Text>,
    /// The fonts, which a look names by their place here.
    pub fonts: Vec<Font>,
    /// The colours, likewise.
    pub colors: Vec<Color>,
    /// The styles. That with the number 1 comes first; `None` for a number that is not used. Versions 1 and 2 have none.
    pub styles: Vec<Option<Style>>,
    /// The pictures.
    pub pictures: Vec<Cow<'a, [u8]>>,
    /// The page and the numbers.
    pub setup: Setup,
    /// The Print Manager's print record, of 120 bytes.
    pub record: Cow<'a, [u8]>,
    /// How much was left out, or was not whole.
    pub damaged: usize,
}

/// A piece of text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    /// Where it starts.
    pub start: Start,
    /// All of it is on one page. That is so for each text with a table.
    pub keep: bool,
    /// How high it is, in points, as WriteNow laid it out.
    pub height: u32,
    /// What is in it.
    pub items: Vec<Item>,
}

/// Where a piece of text starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Start {
    /// Below what comes before it.
    #[default]
    Below,
    /// On a new page.
    Page,
    /// In a new column.
    Column,
}

/// On which pages a header or a footer is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pages {
    /// On all.
    #[default]
    All,
    /// On those with an odd number.
    Odd,
    /// On those with an even number.
    Even,
}

/// A font.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Font {
    /// Apple's number for it.
    pub number: u16,
    /// Its name, of at most 255 characters.
    pub name: String,
}

/// A colour.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Color {
    /// The colour itself.
    pub rgb: Rgb,
    /// Its name; the eight that every document has are without. Characters that Mac OS Roman does not have are lost here.
    pub name: String,
}

/// A style.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// Its name, if the file has it: those of [`crate::STYLES`] go by their numbers, but for the last.
    pub name: Option<String>,
    /// The key that gives it: a digit or a capital letter, or 0xe0 and more for a function key. 0 for none.
    pub key: u8,
    /// The number of the style that it is based on; 0 for none.
    pub base: u8,
    /// The number of the style of a paragraph that is typed after it.
    pub next: u8,
    /// What it says itself, and what it says with those that it is based on.
    pub sets: Says,
    /// See `sets`.
    pub defines: Says,
    /// How its characters look.
    pub look: Look,
    /// What it takes away of the text's own bold, italic and so on, in the bits that [`Look`] has them in.
    pub takes: [u8; 3],
    /// How its paragraphs stand; none for a style of characters.
    pub ruler: Option<Ruler>,
    /// The space around its paragraphs, which WriteNow does not have.
    pub space: Space,
}

/// What a style says something of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Says {
    /// Bits for characters; see [`says`].
    pub chars: u32,
    /// Bits for paragraphs.
    pub paras: u16,
}

/// The bits of [`Says`].
pub mod says {
    /// The font.
    pub const FONT: u32 = 0x80;
    /// The size.
    pub const SIZE: u32 = 0x40;
    /// Bold, italic, lines and the like, all together.
    pub const LOOK: u32 = 0xff80_7e00;
    /// The colour.
    pub const COLOR: u32 = 0x20;
    /// How far characters are raised.
    pub const SHIFT: u32 = 0x10;
    /// All of these.
    pub const ALL_CHARS: u32 = 0xff80_7ef0;
    /// The left margin.
    pub const LEFT: u16 = 0x8000;
    /// The right margin.
    pub const RIGHT: u16 = 0x4000;
    /// The start of the first line.
    pub const FIRST: u16 = 0x2000;
    /// The alignment.
    pub const ALIGNMENT: u16 = 0x0100;
    /// The line spacing.
    pub const SPACING: u16 = 0x1200;
    /// The tab stops.
    pub const TABS: u16 = 0x0080;
    /// All of these.
    pub const ALL_PARAS: u16 = 0xf380;
}

/// The page and the numbers of pages and notes. Lengths are in points, those from left to right in parts of an inch of which there
/// are [`Setup::across`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// How wide the page is, without the two binding margins.
    pub width: u16,
    /// How high it is.
    pub height: u16,
    /// The binding margins at the left and the right.
    pub binding: [u16; 2],
    /// On even pages they change places.
    pub alternate: bool,
    /// How far the paper reaches above and left of what the printer does, and from there down and to the right.
    pub reach: [i16; 4],
    /// How many columns there are.
    pub columns: u8,
    /// How high the room for the header is, from the top of the paper.
    pub header: u16,
    /// How high the room for the footer is.
    pub footer: u16,
    /// These heights were set, and do not grow with the text.
    pub fixed: bool,
    /// The Page Wrap Factor: with 7 more, the least room between the text and the headers and footers together.
    pub wrap: u16,
    /// How large the ruler shows, in percent.
    pub ruler: u16,
    /// The number of the first page.
    pub first_page: u16,
    /// The number of the first footnote.
    pub first_note: u16,
    /// Footnotes have their numbers.
    pub numbered: bool,
    /// Letters are as wide as the printer has them, and not in whole points.
    pub fractional: bool,
    /// In how many parts an inch goes from left to right: 72 but in very old documents.
    pub across: u16,
}

impl Default for Setup {
    /// That of a new document.
    fn default() -> Setup {
        Setup {
            width: 612,
            height: 792,
            binding: [0; 2],
            alternate: false,
            reach: [31, 30, 761, 582],
            columns: 1,
            header: 65,
            footer: 65,
            fixed: false,
            wrap: 24,
            ruler: 100,
            first_page: 1,
            first_note: 1,
            numbered: true,
            fractional: false,
            across: 72,
        }
    }
}

impl Setup {
    /// How wide a column is.
    pub fn column(&self) -> u16 {
        self.width / u16::from(self.columns.max(1))
    }
}

/// Whether these bytes are a WriteNow document, and of which kind. Those of WriteNow 1 and 2 have no signature: eight zeros, and then
/// places that lead to lists of texts.
pub fn version(data: &[u8]) -> Option<Version> {
    if data.starts_with(SIGNATURE) {
        return root(data).map(|_| Version::New);
    }
    old::is_old(data).then_some(Version::Old)
}

impl<'a> File<'a> {
    /// Takes the bytes of a data fork for a WriteNow file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        let version = version(data).ok_or(Error::NotThisFormat)?;
        Ok(File { data: Cow::Borrowed(data), version })
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// Which programs it is of.
    pub fn version(&self) -> Version {
        self.version
    }

    /// What is in it.
    pub fn parts(&self, limits: &Limits) -> Result<Parts<'_>, Error> {
        self.parts_within(&mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts<'_>, Error> {
        match self.version {
            Version::New => new_parts(&self.data, budget),
            Version::Old => old::parts(&self.data, budget),
        }
    }

    /// Makes a file of these parts, as one that WriteNow 4 saved once and closed.
    ///
    /// One of [`Version::New`] without styles has those of a new document. One of [`Version::Old`] has no colours, styles, names of
    /// fonts, new columns, lines through text and parts of pictures, which are left out, and no tables: those are an error.
    pub fn from_parts(parts: &Parts<'_>, version: Version) -> Result<File<'static>, Error> {
        let data = match version {
            Version::New => put_parts(parts)?,
            Version::Old => old::put_parts(parts)?,
        };
        Ok(File { data: Cow::Owned(data), version })
    }
}

/// The content of the block at a place, if it is of this kind.
fn block(data: &[u8], at: u32, kind: u16) -> Option<&[u8]> {
    let at = at as usize;
    let len = long(data, at)? as usize;
    if len < HEAD || at < CHAIN || word(data, at + 12)? != kind {
        return None;
    }
    data.get(at + HEAD..at.checked_add(len)?)
}

fn root(data: &[u8]) -> Option<&[u8]> {
    block(data, long(data, ROOT_POINTER)?, kind::ROOT).filter(|root| root.len() >= SLOTS + 12)
}

/// All blocks of a file, one after the other.
fn chain(data: &[u8]) -> impl Iterator<Item = Block<'_>> + Clone {
    let next = |&(at, _, content): &Block<'_>| read_block(data, at + HEAD + content.len());
    std::iter::successors(read_block(data, CHAIN), next)
}

fn read_block(data: &[u8], at: usize) -> Option<Block<'_>> {
    let len = long(data, at)? as usize;
    Some((at, word(data, at + 12)?, data.get(at + HEAD..at.checked_add(len)?)?))
}

/// The records of a table: the flags of each, and where it starts.
fn records(table: &[u8]) -> impl Iterator<Item = (u32, Option<usize>)> {
    let count = long(table, 0).unwrap_or(0) as usize;
    let entries = table.get(8..).unwrap_or(&[]).as_chunks::<8>().0;
    entries.iter().take(count).enumerate().map(|(i, entry)| {
        let [flags, offset] = [0, 4].map(|at| long(entry, at).unwrap_or(0));
        let at = (8 + 8 * i).checked_add(offset as usize);
        (flags, at.filter(|&at| at < table.len()))
    })
}

/// Where the letters of a name are, after a byte that says how many there are.
fn pascal(data: &[u8], at: usize) -> Option<Range<usize>> {
    let letters = at + 1..at + 1 + usize::from(*data.get(at)?);
    data.get(letters.clone()).map(|_| letters)
}

/// Where the names in a table of fonts are.
fn font_names(table: &[u8]) -> Vec<Option<Range<usize>>> {
    records(table).map(|(_, at)| pascal(table, at? + 12)).collect()
}

/// The same for a table of styles.
fn style_names(table: &[u8]) -> Vec<Option<Range<usize>>> {
    let place = |(_, at): (u32, Option<usize>)| {
        let at = at?;
        let name = word(table, at + 0x1c).filter(|&name| name > 0)?;
        pascal(table, at + usize::from(name))
    };
    // A style's number is a byte.
    records(table).take(256).map(place).collect()
}

fn new_parts<'d>(data: &'d [u8], budget: &mut Budget) -> Result<Parts<'d>, Error> {
    let root = root(data).unwrap_or(&[]);
    let mut damaged = 0;
    let mut slot = |number: usize, kind: u16| -> Block<'d> {
        const NONE: Block<'_> = (0, 0, &[]);
        let entry = SLOTS + 12 * number;
        if long(root, entry).is_none_or(|flags| flags & flag::UNUSED != 0) {
            return NONE;
        }
        let at = long(root, entry + 4);
        let found = at.and_then(|at| Some((at as usize, kind, block(data, at, kind)?)));
        damaged += usize::from(found.is_none());
        found.unwrap_or(NONE)
    };
    let main = slot(0, kind::INDEX).2;
    let bands = slot(1, kind::INDEX).2;
    let notes = slot(2, kind::INDEX).2;
    let settings = slot(4, kind::SETTINGS).2;
    let [colors, styles, fonts] =
        [(5, kind::COLORS), (6, kind::STYLES), (7, kind::FONTS)].map(|(number, kind)| slot(number, kind));

    let mut known = Records::find(chain(data), kind::TEXT, budget)?;
    let names_of_fonts = known.names(fonts, font_names);
    let names_of_styles = known.names(styles, style_names);
    let spaces_of_styles = known.styles(styles, style_names);
    // Texts do not overlap: together they are no longer than the file.
    let mut left = data.len();
    let mut texts = |index: &[u8]| -> Result<Vec<Text>, Error> {
        let mut out = Vec::new();
        for entry in index.as_chunks::<16>().0 {
            let [flags, at, _, height] = [0, 4, 8, 12].map(|at| long(entry, at).unwrap_or(0));
            if flags & flag::UNUSED != 0 {
                continue;
            }
            let Some(bytes) = block(data, at, kind::TEXT).filter(|bytes| bytes.len() <= left) else {
                damaged += 1;
                continue;
            };
            left -= bytes.len();
            let beside = known.text(at as usize, bytes, budget)?;
            let (items, lost) = items::parse(bytes, Known::new(&beside), budget)?;
            damaged += lost;
            let start = match (flags & flag::PAGE != 0, flags & flag::COLUMN != 0) {
                (_, true) => Start::Column,
                (true, false) => Start::Page,
                (false, false) => Start::Below,
            };
            budget.memory(size_of::<Text>())?;
            out.push(Text { start, keep: flags & flag::KEEP != 0, height, items });
        }
        Ok(out)
    };
    let (main_texts, bands, notes) = (texts(main)?, texts(bands)?, texts(notes)?);
    // What markers bring in is listed after the text that they are in, and does not count as used.
    let attached = main.as_chunks::<16>().0.iter().filter_map(|entry| {
        let flags = long(entry, 0)?;
        let is_band = flags & flag::UNUSED != 0 && flags & flag::USED != 0 && matches!(flags & 0xff, 2 | 3);
        is_band.then_some(match (flags & flag::ALL_PAGES != 0, flags & flag::ODD_PAGES != 0) {
            (true, _) => Pages::All,
            (false, true) => Pages::Odd,
            (false, false) => Pages::Even,
        })
    });
    let band_pages = attached.collect();

    let mut out_fonts = Vec::new();
    let fonts = fonts.2;
    for ((_, at), name) in records(fonts).zip(names_of_fonts) {
        let font = at.and_then(|at| Some(Font { number: word(fonts, at)?, name: name? }));
        damaged += usize::from(font.is_none());
        budget.memory(size_of::<Font>() + 256)?;
        // The numbers of the others stay.
        out_fonts.push(font.unwrap_or_default());
    }
    let mut out_colors = Vec::new();
    let colors = colors.2;
    for (_, at) in records(colors) {
        let color = at.and_then(|at| {
            let [red, green, blue] = [word(colors, at)?, word(colors, at + 2)?, word(colors, at + 4)?];
            let name = pascal(colors, at + 8).and_then(|name| colors.get(name)).unwrap_or(&[]);
            Some(Color { rgb: Rgb { red, green, blue }, name: charset::mac_roman_text(name) })
        });
        damaged += usize::from(color.is_none());
        budget.memory(size_of::<Color>() + 256)?;
        out_colors.push(color.unwrap_or_default());
    }
    let mut out_styles = Vec::new();
    let styles = styles.2;
    let mut spaces = spaces_of_styles.into_iter().peekable();
    // The first two entries are the same style; a style's number is a byte.
    for (number, ((flags, at), name)) in records(styles).zip(names_of_styles).enumerate().skip(1) {
        let is_used = flags & flag::UNUSED == 0;
        while spaces.next_if(|space| space.0 < number).is_some() {}
        let space = spaces.next_if(|space| space.0 == number).map_or(Space::default(), |space| space.1);
        let record = at.filter(|_| is_used).and_then(|at| styles.get(at..));
        let style = record.and_then(|record| style(record, name, space));
        damaged += usize::from(is_used && style.is_none());
        budget.memory(size_of::<Option<Style>>() + 256)?;
        out_styles.push(style);
    }
    let setting = |number: usize, kind: u16| {
        let entry = 8 + 12 * number;
        let flags = long(settings, entry)?;
        (flags & flag::UNUSED == 0).then(|| block(data, long(settings, entry + 4)?, kind)).flatten()
    };
    let count = (long(settings, 0).unwrap_or(0) as usize).min(settings.len().saturating_sub(8) / 12);
    let mut pictures = Vec::new();
    for number in FIRST_PICTURE..count {
        let picture = setting(number, kind::PICTURE).and_then(|picture| picture.get(8..));
        budget.memory(size_of::<Cow<'_, [u8]>>())?;
        pictures.push(Cow::Borrowed(picture.unwrap_or(&[])));
    }
    let record = setting(0, kind::PRINT_RECORD).and_then(|record| record.get(8..)).unwrap_or(&[]);
    Ok(Parts {
        main: main_texts,
        bands,
        band_pages,
        notes,
        fonts: out_fonts,
        colors: out_colors,
        styles: out_styles,
        pictures,
        setup: setup(root),
        record: Cow::Borrowed(&record[..record.len().min(120)]),
        damaged,
    })
}

fn style(record: &[u8], name: Option<String>, space: Space) -> Option<Style> {
    let [name_at, chars, paras] =
        [word(record, 0x1c)?, word(record, 0x1e)?, word(record, 0x20)?].map(usize::from);
    if name_at > 0 && name.is_none() {
        return None;
    }
    let fields = record.get(chars..chars.checked_add(16)?)?;
    let look = Look::parse(&[&fields[..10], &[0; 4]].concat())?;
    let ruler = match paras {
        0 => None,
        _ => {
            let len = usize::from(word(record, paras)?);
            Some(Ruler::parse(record.get(paras + 2..paras.checked_add(len)?)?)?)
        }
    };
    let says =
        |chars: usize, paras: usize| Some(Says { chars: long(record, chars)?, paras: word(record, paras)? });
    Some(Style {
        name,
        key: record[1],
        base: record[2],
        next: record[3],
        sets: says(0x0c, 0x14)?,
        defines: says(0x10, 0x16)?,
        look,
        takes: [fields[10], fields[11], fields[12]],
        ruler,
        space,
    })
}

/// Where the root has the page and the numbers.
mod at {
    pub(super) const FOOTER: usize = 0x11e;
    pub(super) const HEADER: usize = 0x120;
    pub(super) const DOWN: usize = 0x12c;
    pub(super) const ACROSS: usize = 0x12e;
    pub(super) const FIRST_PAGE: usize = 0x130;
    pub(super) const FLAGS: usize = 0x132;
    pub(super) const WRAP: usize = 0x134;
    pub(super) const HEIGHT: usize = 0x136;
    pub(super) const WIDTH: usize = 0x138;
    pub(super) const REACH: usize = 0x13a;
    pub(super) const RULER: usize = 0x142;
    pub(super) const FIRST_NOTE: usize = 0x144;
    pub(super) const LEFT_BINDING: usize = 0x146;
    pub(super) const RIGHT_BINDING: usize = 0x14a;
    /// The room for footers and headers once more. WriteNow takes it from here when it lays out the text anew.
    pub(super) const SET_FOOTER: usize = 0x14e;
    pub(super) const SET_HEADER: usize = 0x152;
    pub(super) const COLUMNS: usize = 0x168;
    pub(super) const COLUMN: usize = 0x16a;
}
const NUMBERED: u16 = 0x8000;
const FRACTIONAL: u16 = 0x4000;
const ALTERNATE: u16 = 0x1000;
const FIXED: u16 = 0x0400;

fn setup(root: &[u8]) -> Setup {
    let new = Setup::default();
    let said = |at: usize| word(root, at).filter(|&n| n > 0);
    let flags = word(root, at::FLAGS).unwrap_or(NUMBERED);
    let reach = [0, 2, 4, 6].map(|i| word(root, at::REACH + i).unwrap_or(0) as i16);
    Setup {
        width: said(at::WIDTH).unwrap_or(new.width),
        height: said(at::HEIGHT).unwrap_or(new.height),
        binding: [at::LEFT_BINDING, at::RIGHT_BINDING].map(|at| word(root, at).unwrap_or(0)),
        alternate: flags & ALTERNATE != 0,
        reach: if reach == [0; 4] { new.reach } else { reach },
        columns: root.get(at::COLUMNS).copied().unwrap_or(1).max(1),
        header: word(root, at::HEADER).unwrap_or(new.header),
        footer: word(root, at::FOOTER).unwrap_or(new.footer),
        fixed: flags & FIXED != 0,
        wrap: said(at::WRAP).unwrap_or(new.wrap),
        ruler: said(at::RULER).unwrap_or(new.ruler),
        first_page: word(root, at::FIRST_PAGE).unwrap_or(new.first_page),
        first_note: word(root, at::FIRST_NOTE).unwrap_or(0).saturating_add(1),
        numbered: flags & NUMBERED != 0,
        fractional: flags & FRACTIONAL != 0,
        across: said(at::ACROSS).filter(|n| (36..=300).contains(n)).unwrap_or(new.across),
    }
}

// Writing.

/// The place and the length of a block.
type At = [u32; 2];

struct Out(Vec<u8>, Written);

impl Out {
    /// A block of which the bytes do not tell all.
    fn coded(&mut self, kind: u16, coded: Coded) -> Result<At, Error> {
        let at = self.block(kind, &coded.bytes)?;
        self.1.note(at[0], coded);
        Ok(at)
    }

    fn block(&mut self, kind: u16, content: &[u8]) -> Result<At, Error> {
        let too_long = Error::DoesNotFit(What::Unknown);
        let at = u32::try_from(self.0.len()).map_err(|_| too_long)?;
        let len = u32::try_from(HEAD + content.len()).map_err(|_| too_long)?;
        self.0.extend(len.to_be_bytes());
        // Two numbers that WriteNow does not need.
        self.0.extend([0; 8]);
        self.0.extend([kind, 0].map(u16::to_be_bytes).concat());
        self.0.extend(content);
        Ok([at, len])
    }
}

fn entry(flags: u32, [at, len]: At) -> Vec<u8> {
    [flags, at, len].map(u32::to_be_bytes).concat()
}

fn put_parts(parts: &Parts<'_>) -> Result<Vec<u8>, Error> {
    let mut out = Out([SIGNATURE, &[0, 2, 0, 1], &[0; CHAIN - 12]].concat(), Written::default());
    let mut put = |texts: &[Text]| -> Result<Vec<(Vec<u8>, At)>, Error> {
        let mut entries = Vec::new();
        for text in texts {
            let at = out.coded(kind::TEXT, items::bytes(&text.items))?;
            let has = |is: fn(&Item) -> bool, bit: u32| if text.items.iter().any(is) { bit } else { 0 };
            let flags = flag::USED
                | has(|item| matches!(item, Item::Look(_)), flag::CHAR_RECORDS)
                | has(|item| matches!(item, Item::Ruler(_)), flag::PARA_RECORDS)
                | has(|item| matches!(item, Item::Table(_)), flag::TABLE)
                | if text.keep { flag::KEEP } else { 0 }
                | match text.start {
                    Start::Below => 0,
                    Start::Page => flag::PAGE,
                    Start::Column => flag::PAGE | flag::COLUMN,
                };
            entries.push(([entry(flags, at), text.height.to_be_bytes().to_vec()].concat(), at));
        }
        Ok(entries)
    };
    let (main, bands, notes) = (put(&parts.main)?, put(&parts.bands)?, put(&parts.notes)?);
    // WriteNow needs to have what markers bring in listed right after the text that they are in.
    let mut index = Vec::new();
    let mut later_bands =
        bands.iter().skip(2).zip(parts.band_pages.iter().chain(std::iter::repeat(&Pages::All)));
    let mut later_notes = notes.iter();
    for ((entry_of_text, _), text) in main.iter().zip(&parts.main) {
        index.extend(entry_of_text);
        for item in &text.items {
            let (kind, at, pages) = match item {
                Item::Note => (1, later_notes.next().map(|note| note.1), Pages::Even),
                Item::Header | Item::Footer => {
                    let band = later_bands.next();
                    let pages = band.map_or(Pages::All, |band| *band.1);
                    (if *item == Item::Header { 2 } else { 3 }, band.map(|band| band.0.1), pages)
                }
                _ => continue,
            };
            let pages = match pages {
                Pages::All => flag::ALL_PAGES,
                Pages::Odd => flag::ODD_PAGES,
                Pages::Even => 0,
            };
            if let Some(at) = at {
                index.extend(entry(flag::UNUSED | flag::USED | pages | kind, at));
                index.extend([0; 4]);
            }
        }
    }
    let all =
        |entries: Vec<(Vec<u8>, At)>| entries.into_iter().flat_map(|entry| entry.0).collect::<Vec<u8>>();
    let first_text = main.first().map_or([CHAIN as u32, 0], |main| main.1);
    let main = out.block(kind::INDEX, &index)?;
    let bands = out.block(kind::INDEX, &all(bands))?;
    let notes = out.block(kind::INDEX, &all(notes))?;

    let mut record = vec![0; 8 + 120];
    let known = &parts.record[..parts.record.len().min(120)];
    record[8..8 + known.len()].copy_from_slice(known);
    let record = out.block(kind::PRINT_RECORD, &record)?;
    let mut not_known = [0; 20];
    (not_known[11], not_known[15]) = (12, 12);
    let not_known = out.block(kind::NOT_KNOWN_SETTINGS, &not_known)?;
    const EMPTY: u32 = flag::UNUSED | flag::USED;
    let count = FIRST_PICTURE + parts.pictures.len();
    let too_many = |_| Error::DoesNotFit(What::Picture);
    // A picture's number is a word.
    u16::try_from(count).map_err(too_many)?;
    let mut settings = [count as u32, 0].map(u32::to_be_bytes).concat();
    settings.extend(entry(flag::USED, record));
    settings.extend(entry(flag::USED, not_known));
    (2..FIRST_PICTURE).for_each(|_| settings.extend(entry(EMPTY, [0; 2])));
    for picture in &parts.pictures {
        let at = out.block(kind::PICTURE, &[&[0; 8], &picture[..]].concat())?;
        settings.extend(entry(flag::USED, at));
    }
    let settings = out.block(kind::SETTINGS, &settings)?;
    let colors = parts.colors.iter().map(|Color { rgb, name }| {
        let rgb = [rgb.red, rgb.green, rgb.blue, 0].map(u16::to_be_bytes).concat();
        (0x0300_0000, Coded::from([rgb, Coded::name(name).bytes].concat()))
    });
    let colors = out.block(kind::COLORS, &table(colors.collect()).bytes)?;
    let new;
    let styles = if parts.styles.is_empty() {
        new = crate::style::of_new_document();
        &new
    } else {
        &parts.styles
    };
    let spaces = styles.iter().enumerate().flat_map(|(i, style)| Some((i + 1, style.as_ref()?.space)));
    let mut styles: Vec<_> =
        styles.iter().enumerate().map(|(i, style)| put_style(i + 1, style.as_ref())).collect();
    // The number 0 is the first style too.
    styles.insert(0, styles[0].clone());
    let mut sheet = table(styles);
    let spaces = spaces.filter(|space| space.1 != Space::default());
    sheet.spaces = spaces.collect();
    let styles = out.coded(kind::STYLES, sheet)?;
    let fonts = parts.fonts.iter().map(|Font { number, name }| {
        let mut record = Coded::from([&number.to_be_bytes()[..], &[0; 10]].concat());
        record.append(Coded::name(name));
        (0, record)
    });
    let fonts = out.coded(kind::FONTS, table(fonts.collect()))?;
    let not_known = out.block(kind::NOT_KNOWN, &[0; 8])?;
    for record in out.1.records(usize::MAX) {
        out.block(kind::WRITETHEN, &record)?;
    }

    let mut root = entry(flag::USED, [0; 2]);
    root.extend([0; 8]);
    // The settings and the fonts have one more bit in every document.
    const MORE: u32 = flag::USED | 0x2000_0000;
    for (flags, at) in [
        (flag::USED, main),
        (flag::USED, bands),
        (flag::USED, notes),
        (EMPTY, [0; 2]),
        (MORE, settings),
        (flag::USED, colors),
        (flag::USED, styles),
        (MORE, fonts),
        (flag::USED, not_known),
        (EMPTY, [0; 2]),
    ] {
        root.extend(entry(flags, at));
    }
    root.resize(ROOT_LENGTH, 0);
    let end =
        u32::try_from(out.0.len() + HEAD + ROOT_LENGTH).map_err(|_| Error::DoesNotFit(What::Unknown))?;
    put_setup(&parts.setup, first_text[0], end, &mut root);
    let [at, len] = out.block(kind::ROOT, &root)?;
    let mut data = out.0;
    // Its own place is in the root's head, as in one that WriteNow writes: other programs look at it.
    data[at as usize + 4..][..4].copy_from_slice(&at.to_be_bytes());
    data[ROOT_POINTER - 4..][..12].copy_from_slice(&entry(flag::USED, [at, len]));
    Ok(data)
}

/// Where the page and the numbers are in the root.
const SETUP: std::ops::Range<usize> = at::FOOTER..at::COLUMN + 4;

/// The page and the numbers, as a root has them.
pub(crate) fn put_setup_bytes(setup: &Setup) -> Vec<u8> {
    let mut root = vec![0; ROOT_LENGTH];
    put_setup(setup, 0, 0, &mut root);
    root[SETUP].to_vec()
}

/// The same back.
pub(crate) fn setup_of_bytes(bytes: &[u8]) -> Option<Setup> {
    let mut root = vec![0; ROOT_LENGTH];
    root[SETUP].copy_from_slice(bytes.get(..SETUP.len())?);
    Some(setup(&root))
}

/// The rest of the root: the page and the numbers, a window at the start of the text with the insertion point there, and the
/// end of the file. What is not known is as in a document that WriteNow saved.
fn put_setup(setup: &Setup, first_text: u32, end: u32, root: &mut [u8]) {
    let mut put = |at: usize, words: &[u16]| {
        for (i, word) in words.iter().enumerate() {
            root[at + 2 * i..][..2].copy_from_slice(&word.to_be_bytes());
        }
    };
    let long = |n: u32| [(n >> 16) as u16, n as u16];
    put(0xbc, &long(says::ALL_CHARS));
    put(0xc0, &[says::ALL_PARAS]);
    put(0xec, &[0x0900]);
    // The window: from the start of the text, as high and wide as many were.
    let top = setup.header.saturating_add(20);
    put(0x10a, &[top, 0, top.saturating_add(511), 612]);
    put(at::FOOTER, &[setup.footer]);
    put(at::HEADER, &[setup.header]);
    put(at::DOWN, &[72, setup.across, setup.first_page]);
    let flags = [
        (setup.numbered, NUMBERED),
        (setup.fractional, FRACTIONAL),
        (setup.alternate, ALTERNATE),
        (setup.fixed, FIXED),
    ];
    put(at::FLAGS, &[flags.iter().filter(|flag| flag.0).map(|flag| flag.1).sum()]);
    // WriteNow does not open a file without a page's height and width.
    put(at::WRAP, &[setup.wrap, setup.height.max(1), setup.width.max(1)]);
    put(at::REACH, &setup.reach.map(|n| n as u16));
    put(at::RULER, &[setup.ruler, setup.first_note.saturating_sub(1), setup.binding[0]]);
    put(at::RIGHT_BINDING, &[setup.binding[1]]);
    put(at::SET_FOOTER, &[setup.footer]);
    put(at::SET_HEADER, &[setup.header]);
    let columns = setup.columns.max(1);
    put(at::COLUMNS, &[u16::from(columns) << 8]);
    put(at::COLUMN, &[setup.column(), if columns > 1 { setup.column() } else { 0 }]);
    put(0x18a, &[0x4000]);
    // The two ends of the selection: a text, a place in it, and where that is on the page.
    for at in [0x18e, 0x1a2] {
        put(at, &long(first_text));
        put(at + 4, &[0, HEAD as u16, 89, 89, 0, 16]);
    }
    put(0x19e, &[0x4000]);
    put(0x1b6, &[0x0300]);
    (0..3).for_each(|i| put(0x1ca + 4 * i, &long(end)));
    // The room for the blocks, in pieces of 32 KB.
    put(0x1d6, &long((end / 0x8000).saturating_add(1).saturating_mul(0x8000)));
}

/// The flags and the record of a style.
fn put_style(number: usize, style: Option<&Style>) -> (u32, Coded) {
    let Some(style) = style else { return (flag::UNUSED, Coded::default()) };
    let is_own = number <= crate::STYLES.len();
    let is_table = number == crate::STYLES.len();
    let (flags, not_known) = match (is_table, is_own) {
        (true, _) => (0x0400_0000, number as u8),
        (_, true) => (0x0200_0000, 0),
        _ => (0, 0),
    };
    let what = match (&style.ruler, is_own) {
        (Some(_), _) => 0x30,
        (None, true) => 0x10,
        (None, false) => 0x20,
    };
    let mut coded = Coded::default();
    let out = &mut coded.bytes;
    out.extend([what, style.key, style.base, style.next, not_known, 0, 0, 0, 0, 0, 0, 0]);
    out.extend([style.sets.chars, style.defines.chars].map(u32::to_be_bytes).concat());
    out.extend([style.sets.paras, style.defines.paras, 0, 0].map(u16::to_be_bytes).concat());
    let name = style.name.as_deref().map(Coded::name).unwrap_or_default();
    let mut chars = style.look.bytes()[..10].to_vec();
    chars.extend(style.takes);
    chars.extend([0; 3]);
    const NAME: usize = 0x24;
    let chars_at = NAME + name.bytes.len().next_multiple_of(4);
    let paras_at = if style.ruler.is_some() { chars_at + chars.len() } else { 0 };
    let name_at = if name.bytes.is_empty() { 0 } else { NAME };
    out.extend([name_at, chars_at, paras_at, 0].map(|at| (at as u16).to_be_bytes()).concat());
    coded.append(name);
    let out = &mut coded.bytes;
    out.resize(chars_at, 0);
    out.extend(chars);
    if let Some(ruler) = &style.ruler {
        let fields = ruler.bytes();
        out.extend(((2 + fields.len()) as u16).to_be_bytes());
        out.extend(fields);
    }
    (flags, coded)
}

/// A table of records: how many there are, for each its flags and how far its record is from there, and the records, from a multiple of
/// four on. One without a record leads to the end.
fn table(records: Vec<(u32, Coded)>) -> Coded {
    let index = 8 + 8 * records.len();
    let mut out = Coded::from([records.len() as u32, 0].map(u32::to_be_bytes).concat());
    let end = records.iter().map(|record| record.1.bytes.len().next_multiple_of(4)).sum::<usize>();
    let mut at = index;
    for (i, (flags, record)) in records.iter().enumerate() {
        let to = if record.bytes.is_empty() { index + end } else { at };
        out.bytes.extend([*flags, (to - (8 + 8 * i)) as u32].map(u32::to_be_bytes).concat());
        at += record.bytes.len().next_multiple_of(4);
    }
    for (_, record) in records {
        out.append(record);
        out.bytes.resize(out.bytes.len().next_multiple_of(4), 0);
    }
    out
}
