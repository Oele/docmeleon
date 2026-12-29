//! The parts of a file.
//!
//! A file is a row of pages of 128 bytes. The first says where the parts are; then come the text, how its characters look, how
//! its paragraphs stand, and what else there is: the places of footnotes, names of places in the text, the divisions with their paper,
//! and what the document says of itself. The first Word for the Macintosh has the same, but with the highest byte of a number first, and
//! with the bits of a byte the other way round.

mod mac;

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits, What};
use docmeleon_packing::said_pages::{self as pages, Order, PAGE, fill, lengthen, long, shorten, word};

const START: u16 = 0xbe31;
const MAC_START: u16 = 0xfe32;
const TOOL: u16 = 0xab00;
/// The file was saved bit by bit, and its text is not in the order of reading.
const IN_PIECES: u16 = 0x200;
/// What files of others say that they are: as of Word 5.0, but Word works out by itself how high paragraphs are.
const VERSION: u16 = 3;
/// How long what is said of characters, of paragraphs and of divisions is at most. A paragraph has 20 places of 4 bytes for tab stops.
const LOOK: usize = 8;
const STOPS: usize = 22;
const PLACE: usize = STOPS + 80;
const RULER: usize = PLACE + 6;
const DIVISION: usize = 34;

/// A file, of which only the start is looked at; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// The computers that Word had this format on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum System {
    /// Those with DOS.
    #[default]
    Dos,
    /// The Macintosh, with Word 1.
    Macintosh,
    /// The Atari ST, whose Microsoft Write was made of that.
    AtariSt,
}

impl System {
    /// How letters look of which a file says nothing.
    pub(crate) fn look(self) -> Look {
        if self == System::Dos { Look::default() } else { mac::look(&[]) }
    }

    /// How such a paragraph stands.
    pub(crate) fn ruler(self) -> Ruler {
        if self == System::Dos { Ruler::default() } else { mac::ruler(&[]) }
    }

    /// Such a division.
    pub(crate) fn division(self) -> Division {
        if self == System::Dos { Division::default() } else { mac::division(&[]) }
    }
}

/// What is in a file. Places are bytes in the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// What it was written on, which says how to read its text and its numbers of fonts.
    pub system: System,
    /// The text, in the letters of the system, with a carriage return and a line feed after each paragraph, or on the Macintosh a
    /// carriage return. That of footnotes comes after all of the other.
    pub text: Cow<'a, [u8]>,
    /// How its characters look, and up to where each look goes.
    pub looks: Vec<(usize, Look)>,
    /// How its paragraphs stand, and up to where each goes. The last one can go beyond the text: if it starts at the end of it, the
    /// last paragraph is empty.
    pub rulers: Vec<(usize, Ruler)>,
    /// Its footnotes, in the order of the text.
    pub notes: Vec<Note>,
    /// Places with names.
    pub bookmarks: Vec<Bookmark<'a>>,
    /// Numbers that Word counts by itself.
    pub counts: Vec<Count<'a>>,
    /// Places that show a number from somewhere else.
    pub references: Vec<Reference<'a>>,
    /// Its divisions, and up to where each goes, with the mark at its end. Text after the last one is in one of the usual kind.
    pub divisions: Vec<(usize, Division)>,
    /// What the document says of itself.
    pub summary: Summary<'a>,
    /// How far tab stops are apart after a paragraph's own ones, in twips; 0 if that is not said.
    pub default_tab: u16,
    /// No single line of a paragraph is alone on a page.
    pub widow_control: bool,
    /// The number of its character set; 0 if that is not said.
    pub code_page: u16,
    /// The name of the file with its styles.
    pub style_sheet: Cow<'a, [u8]>,
    /// How many things are damaged.
    pub damaged: u32,
}

/// How characters look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    /// It is all in the style: what else is said here does not hold, but for `is_special` and `is_new`.
    pub is_styled: bool,
    /// The style, 0 to 29.
    pub style: u8,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// The number of the font. For DOS: 0 to 15 "modern", from 16 "roman", from 32 "script", from 40 "foreign", from 48 "decor", from 56
    /// "symbol". On the Macintosh it is Apple's, below 512.
    pub font: u16,
    /// The size, in half points.
    pub size: u8,
    /// Underlined.
    pub underline: bool,
    /// Underlined twice.
    pub double_underline: bool,
    /// With a line through it.
    pub strike: bool,
    /// Only the outline of the letters. DOS has no such letters.
    pub outline: bool,
    /// With a shadow. Nor has it these.
    pub shadow: bool,
    /// Typed while changes were tracked.
    pub is_new: bool,
    /// Small letters are shown as capitals.
    pub capitals: Capitals,
    /// The character is not a letter, but for instance the number of the page.
    pub is_special: bool,
    /// Not shown.
    pub hidden: bool,
    /// How much higher than the line, in half points; negative for lower. Word itself only looks whether it is higher or lower.
    pub raised: i8,
    /// The number of its colour, below 8.
    pub color: u8,
}

/// How small letters are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Capitals {
    /// As they are.
    #[default]
    None,
    /// As capitals.
    All,
    /// As smaller capitals.
    Small,
}

impl Default for Look {
    /// What holds where a file says nothing: the usual style.
    fn default() -> Look {
        Look::of(&[])
    }
}

/// How a paragraph stands. Lengths are twips.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ruler {
    /// It is all in the style: what else is said here does not hold, but for `band`, `from_margin` and `level`.
    pub is_styled: bool,
    /// The style, 30 to 104.
    pub style: u8,
    /// Along which edges its lines are.
    pub alignment: Alignment,
    /// All on one page.
    pub keep_together: bool,
    /// On one page with the next paragraph.
    pub keep_with_next: bool,
    /// Beside the paragraphs before or after it that say so too.
    pub side_by_side: bool,
    /// In a header or a footer: its edges are from the margins, and not from the edges of the paper.
    pub from_margin: bool,
    /// The style of its characters that say nothing.
    pub char_style: u8,
    /// Its level as a heading; 0 for text.
    pub level: u8,
    /// From the right margin to the left.
    pub right: i16,
    /// From the left margin.
    pub left: i16,
    /// Where the first line starts, from there.
    pub first: i16,
    /// From line to line: a line of six to the inch is 240, and [`Ruler::AUTO`] is as high as the letters are.
    pub spacing: i16,
    /// Room above.
    pub above: i16,
    /// Room below.
    pub below: i16,
    /// On which pages it is in the header or the footer, if it is not in the text.
    pub band: Option<Band>,
    /// It is not text but a picture: on the Macintosh. Its bytes are [`PICTURE_HEAD`] bytes and a picture of QuickDraw.
    pub is_picture: bool,
    /// The lines around it.
    pub frame: Frame,
    /// How dark it is behind it, in percents.
    pub shade: u8,
    /// The number of the colour of that.
    pub shade_color: u8,
    /// Its tab stops, from the left margin.
    pub stops: Vec<Stop>,
    /// Where it stands on the page, if not in the row of the others.
    pub place: Place,
}

impl Ruler {
    /// The line spacing that is as high as the letters are.
    pub const AUTO: i16 = -80;
    /// How many tab stops a paragraph has at most.
    pub const MOST_STOPS: usize = 19;
}

impl Default for Ruler {
    /// What holds where a file says nothing: the usual style.
    fn default() -> Ruler {
        Ruler::of(&[])
    }
}

/// How many bytes are before a picture. The first two say how many points it is to the right of where its paragraph starts.
pub const PICTURE_HEAD: usize = 6;

/// Along which edges lines are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment {
    /// The left one.
    #[default]
    Left,
    /// In the middle.
    Center,
    /// The right one.
    Right,
    /// Both.
    Justify,
}

/// What a paragraph of a header or a footer is, which Word calls a running head.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Band {
    /// Of the footer.
    pub is_footer: bool,
    /// On pages with an odd number.
    pub on_odd: bool,
    /// On pages with an even number.
    pub on_even: bool,
    /// On the first page of the division.
    pub on_first: bool,
}

/// The lines around a paragraph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Frame {
    /// Which there are.
    pub sides: FrameSides,
    /// What they look like: 0 single, 1 bold, 2 double, 3 thick.
    pub line: u8,
    /// The number of their colour.
    pub color: u8,
}

/// Which lines there are around a paragraph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FrameSides {
    /// None.
    #[default]
    None,
    /// All of them.
    Box,
    /// These: at the left, at the right, above and below.
    Lines([bool; 4]),
}

/// A tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Stop {
    /// Where, in twips.
    pub at: u16,
    /// What the text does there: 0 starts, 1 has its middle, 2 ends, 3 has its decimal point; 4 is an upright line.
    pub kind: u8,
    /// What fills the room before it: 0 nothing, 1 dots, 2 hyphens, 3 a line.
    pub leader: u8,
}

/// Where a paragraph stands on the page, as the bytes of the file: all 0 for one in the row of the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Place {
    /// From where `down` and `along` count.
    pub from: u8,
    /// The room between it and other text.
    pub room: i16,
    /// How far along the page, or a negative number for left, in the middle, right, inside or outside.
    pub along: i16,
    /// How far down the page, or a negative number for in line, at the top, in the middle or at the bottom.
    pub down: i16,
    /// How wide, or a negative number for as wide as a column and so on.
    pub width: i16,
}

/// A footnote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Note {
    /// Where it is named.
    pub at: usize,
    /// Where its text starts. It goes up to that of the next one.
    pub text: usize,
}

/// A place with a name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Bookmark<'a> {
    /// The name.
    pub name: Cow<'a, [u8]>,
    /// Where it starts.
    pub start: usize,
    /// Where it ends.
    pub end: usize,
}

/// A number that Word counts by itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Count<'a> {
    /// Where it stands.
    pub at: usize,
    /// What is counted.
    pub name: Cow<'a, [u8]>,
    /// The number here, below 8192.
    pub value: u16,
    /// What it does: 0 counts and shows, 1 counts, 2 starts from `value`.
    pub action: u8,
}

/// A place that shows a number from somewhere else.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Reference<'a> {
    /// Where it stands.
    pub at: usize,
    /// What is counted there; "page" for the number of its page.
    pub name: Cow<'a, [u8]>,
    /// The name of the place.
    pub bookmark: Cow<'a, [u8]>,
}

/// The paper of a division and where the text stands on it. Lengths are twips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Division {
    /// It is all in the style: what else is said here does not hold.
    pub is_styled: bool,
    /// The style, 105 to 127.
    pub style: u8,
    /// How it starts: 0 on the same page, 1 in a new column, 2 on a new page, 3 on an odd one, 4 on an even one.
    pub start: u8,
    /// What its page numbers look like: 0 Arabic, 1 and 2 large and small Roman ones, 3 and 4 large and small letters.
    pub numbers: u8,
    /// Where the numbers of lines begin again: 0 on each page, 1 in the division, 2 not.
    pub lines_again: u8,
    /// How high the paper is.
    pub height: u16,
    /// How wide.
    pub width: u16,
    /// The number of the first page, if it does not go on from the division before.
    pub first_page: Option<u16>,
    /// From the top to the text.
    pub top: u16,
    /// How high the text is.
    pub text_height: u16,
    /// From the left to the text.
    pub left: u16,
    /// How wide a column of text is.
    pub text_width: u16,
    /// The left and the right margin change places on even pages.
    pub mirrored: bool,
    /// The lines are numbered.
    pub has_line_numbers: bool,
    /// Each page has its number at `number_top` and `number_left`.
    pub has_page_numbers: bool,
    /// Footnotes are at the end of the division.
    pub notes_at_end: bool,
    /// How many columns.
    pub columns: u8,
    /// From the top to the header.
    pub header: u16,
    /// From the top to where the footer ends.
    pub footer: u16,
    /// The room between two columns.
    pub gap: u16,
    /// Extra margin where the pages are bound.
    pub gutter: u16,
    /// From the top to the number of the page.
    pub number_top: u16,
    /// From the left to it.
    pub number_left: u16,
    /// From the numbers of lines to the text.
    pub lines_gap: u16,
    /// Each line whose number is so many times another has it shown.
    pub lines_each: u8,
    /// A header (1) or a footer (2) that is too high goes over the text instead of moving it.
    pub fixed: u8,
}

impl Default for Division {
    /// What holds where a file says nothing: Letter.
    fn default() -> Division {
        Division::of(&[])
    }
}

/// What a document says of itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Summary<'a> {
    /// Its title.
    pub title: Cow<'a, [u8]>,
    /// Who wrote it.
    pub author: Cow<'a, [u8]>,
    /// Who typed it.
    pub operator: Cow<'a, [u8]>,
    /// Keywords.
    pub keywords: Cow<'a, [u8]>,
    /// Remarks.
    pub comment: Cow<'a, [u8]>,
    /// Its version.
    pub version: Cow<'a, [u8]>,
}

/// Whether a file is a document of Word for DOS. Windows Write has files that start the same, but say how many pages they have. So do
/// Word's own style sheets and glossaries, which say what they are.
pub fn is_dos_word(data: &[u8]) -> bool {
    data.len() >= PAGE
        && [0, 2, 4, 96].map(|at| word(data, at)) == [Some(START), Some(0), Some(TOOL), Some(0)]
}

/// Whether a file is a document of Word 1 for the Macintosh, or of Microsoft Write for the Atari ST. Glossaries and descriptions of
/// printers start the same, but say what they are.
pub fn is_mac_word(data: &[u8]) -> bool {
    let start = [MAC_START, 0, TOOL, 0, 0, 0, 0].into_iter().flat_map(u16::to_be_bytes);
    data.len() >= PAGE && data.iter().copied().zip(start).all(|(there, wanted)| there == wanted)
}

impl<'a> File<'a> {
    /// Takes a file, if it is a document of Word for DOS, of Word 1 for the Macintosh or of Write for the Atari ST.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_dos_word(data) || is_mac_word(data) {
            Ok(File { data: Cow::Borrowed(data) })
        } else {
            Err(Error::NotThisFormat)
        }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// Takes the file apart. What is damaged is as long as the file goes, or left out, and counted. Files that Word saved
    /// bit by bit, without putting their text in order, are not known.
    pub fn parts(&self, limits: &Limits) -> Result<Parts<'_>, Error> {
        let (data, mut budget) = (&self.data[..], Budget::new(limits));
        if is_mac_word(data) {
            return mac::parts(data, budget);
        }
        let head = |at: usize| word(data, at).unwrap_or(0);
        let page = |at: usize| usize::from(head(at));
        if head(116) & IN_PIECES != 0 {
            return Err(Error::UnsupportedVersion);
        }
        let end = long(data, 14).unwrap_or(0).max(PAGE);
        let mut damaged = u32::from(end > data.len());
        let text = &data[PAGE..end.min(data.len())];
        // In pages: the paragraphs, the footnotes, the names, the divisions, what follows them, and what the document says of itself.
        let [rulers, notes, names, divisions, after, summary] = [18, 20, 22, 24, 26, 28].map(page);
        let mut said =
            |from: usize, to: usize| pages::read(data, from..to, Order::Lowest, &mut damaged, &mut budget);
        let looks = said(end.div_ceil(PAGE), rulers)?.into_iter();
        let looks = looks.map(|(end, said)| (end, Look::of(said))).collect();
        let rulers = said(rulers, notes)?.into_iter();
        let rulers = rulers.map(|(end, said)| (end, Ruler::of(said))).collect();
        let mut parts = Parts {
            text: Cow::Borrowed(text),
            looks,
            rulers,
            default_tab: head(112),
            widow_control: head(108) & 0x40 != 0,
            code_page: head(126),
            style_sheet: Cow::Borrowed(until_zero(&data[30..96])),
            ..Parts::default()
        };
        let mut tables = Tables { data, order: Order::Lowest, text: text.len(), damaged, budget };
        if notes != names {
            parts.notes = tables.notes(notes * PAGE)?;
        }
        if page(120) != 0 && page(120) != names {
            tables.names(names * PAGE, &mut parts)?;
        }
        if divisions != after {
            parts.divisions = tables.divisions(divisions * PAGE, Division::of)?;
        }
        if summary != page(106) || page(106) == 0 {
            parts.summary = Summary::of(data.get(summary * PAGE..).unwrap_or_default());
        }
        parts.damaged = tables.damaged;
        Ok(parts)
    }

    /// A file of Word for DOS with these parts.
    pub fn from_parts(parts: &Parts<'_>) -> Result<File<'static>, Error> {
        let too_big = || Error::DoesNotFit(What::Character);
        let mut data = vec![0; PAGE];
        data.extend_from_slice(&parts.text);
        let end = u32::try_from(data.len()).or(Err(too_big()))?;
        fill(&mut data);
        pages::put(&mut data, parts.looks.iter().map(|(end, look)| (*end, look.said())));
        let rulers = data.len();
        pages::put(&mut data, parts.rulers.iter().map(|(end, ruler)| (*end, ruler.said())));
        let notes = data.len();
        if !parts.notes.is_empty() {
            let last = Note { at: parts.text.len(), text: parts.text.len() };
            put_count(&mut data, parts.notes.len() + 1)?;
            for note in parts.notes.iter().chain([&last]) {
                data.extend([note.at, note.text].into_iter().flat_map(|at| (at as u32).to_le_bytes()));
            }
            fill(&mut data);
        }
        let names = data.len();
        put_names(&mut data, parts)?;
        let after_names = data.len();
        let mut starts = Vec::new();
        for (_, division) in &parts.divisions {
            starts.push(data.len() as u32);
            let said = division.said();
            data.push(said.len() as u8);
            data.extend(said);
        }
        fill(&mut data);
        let divisions = data.len();
        if !parts.divisions.is_empty() {
            put_count(&mut data, parts.divisions.len() + 1)?;
            let last = (parts.text.len() + 1, u32::MAX);
            for (end, at) in parts.divisions.iter().map(|division| division.0).zip(starts).chain([last]) {
                data.extend((end as u32).to_le_bytes());
                data.extend([0; 2]);
                data.extend(at.to_le_bytes());
            }
            fill(&mut data);
        }
        let summary = data.len();
        if parts.summary != Summary::default() {
            parts.summary.put(&mut data, parts.text.len() as u32);
            fill(&mut data);
        }
        let mut head = [0u16; PAGE / 2];
        (head[0], head[2]) = (START, TOOL);
        (head[7], head[8]) = (end as u16, (end >> 16) as u16);
        let starts = [rulers, notes, names, divisions, summary, summary, data.len(), after_names];
        for (at, start) in [9, 10, 11, 12, 13, 14, 53, 60].into_iter().zip(starts) {
            head[at] = u16::try_from(start / PAGE).or(Err(too_big()))?;
        }
        head[54] = u16::from(parts.widow_control) << 6;
        (head[56], head[58], head[63]) = (parts.default_tab, VERSION, parts.code_page);
        for (at, word) in head.iter().enumerate() {
            data[2 * at..2 * at + 2].copy_from_slice(&word.to_le_bytes());
        }
        // The name ends with a zero, and the last two bytes are Write's.
        let name = &parts.style_sheet[..parts.style_sheet.len().min(65)];
        data[30..30 + name.len()].copy_from_slice(name);
        Ok(File { data: Cow::Owned(data) })
    }
}

fn until_zero(data: &[u8]) -> &[u8] {
    data.split(|&b| b == 0).next().unwrap_or_default()
}

/// Two bytes with a number, and the same again for how many there is room for.
fn put_count(data: &mut Vec<u8>, count: usize) -> Result<(), Error> {
    let count = u16::try_from(count).ok().filter(|&n| n < 0x8000).ok_or(Error::DoesNotFit(What::Note))?;
    data.extend([count; 2].into_iter().flat_map(u16::to_le_bytes));
    Ok(())
}

/// Tables with places in the text.
struct Tables<'a> {
    data: &'a [u8],
    order: Order,
    /// How long the text is.
    text: usize,
    damaged: u32,
    budget: Budget,
}

impl<'a> Tables<'a> {
    /// The entries of a table that starts here with their number; the last one only says where the text ends.
    fn entries(&mut self, at: usize, size: usize) -> Result<&'a [u8], Error> {
        let count = usize::from(self.order.word(self.data, at).unwrap_or(0)).saturating_sub(1);
        let there = self.data.get(at + 4..).unwrap_or_default();
        let len = count * size;
        self.damaged += u32::from(len > there.len());
        let len = len.min(there.len() / size * size);
        self.budget.work(len)?;
        self.budget.memory(len.saturating_mul(4))?;
        Ok(&there[..len])
    }

    /// Whether a place comes after the last one and is in the text.
    fn is_next(&mut self, at: usize, last: usize) -> bool {
        let is_next = (last..=self.text).contains(&at);
        self.damaged += u32::from(!is_next);
        is_next
    }

    fn notes(&mut self, at: usize) -> Result<Vec<Note>, Error> {
        let mut notes: Vec<Note> = Vec::new();
        for entry in self.entries(at, 8)?.as_chunks::<8>().0 {
            let place = |at: usize| self.order.long(entry, at).unwrap_or(usize::MAX);
            let note = Note { at: place(0), text: place(4) };
            let last = notes.last().map_or(Note::default(), |last| Note { at: last.at + 1, ..*last });
            if self.is_next(note.at, last.at) && self.is_next(note.text, last.text) {
                notes.push(note);
            }
        }
        // Notes are named before the first of them starts.
        let first = notes.first().map_or(0, |first| first.text);
        let count = notes.len();
        notes.retain(|note| note.at < first);
        self.damaged += (count - notes.len()) as u32;
        Ok(notes)
    }

    fn divisions(&mut self, at: usize, of: fn(&[u8]) -> Division) -> Result<Vec<(usize, Division)>, Error> {
        let mut divisions: Vec<(usize, Division)> = Vec::new();
        for entry in self.entries(at, 10)?.as_chunks::<10>().0 {
            let end = self.order.long(entry, 0).unwrap_or(usize::MAX);
            let last = divisions.last().map_or(0, |last| last.0);
            if end <= last || !self.is_next(end, last) {
                continue;
            }
            let said = match self.order.long(entry, 6) {
                Some(0xffff_ffff) | None => &[][..],
                Some(at) => {
                    let said = self.data.get(at..).unwrap_or_default();
                    let len = said.first().map_or(0, |&len| 1 + usize::from(len));
                    self.damaged += u32::from(len == 0 || len > said.len());
                    said.get(1..len.min(said.len())).unwrap_or_default()
                }
            };
            divisions.push((end, of(said)));
        }
        Ok(divisions)
    }

    /// A table of places, each with something of a size of its own: how many, that size, the places with one more, and the things.
    fn places(&mut self, at: &mut usize) -> Result<Vec<(usize, &'a [u8])>, Error> {
        let count = usize::from(word(self.data, *at).unwrap_or(0));
        let size = usize::from(word(self.data, *at + 2).unwrap_or(0));
        let start = *at + 4;
        *at = start + 4 * (count + 1) + count * size;
        if *at > self.data.len() {
            self.damaged += 1;
            return Ok(Vec::new());
        }
        self.budget.work(count)?;
        self.budget.memory(count * size_of::<(usize, &[u8])>())?;
        let things = start + 4 * (count + 1);
        let place = |n: usize| long(self.data, start + 4 * n).unwrap_or(usize::MAX);
        Ok((0..count).map(|n| (place(n), &self.data[things + n * size..things + (n + 1) * size])).collect())
    }

    /// The places with names, and the numbers that Word counts.
    fn names(&mut self, at: usize, parts: &mut Parts<'a>) -> Result<(), Error> {
        let there = word(self.data, at).unwrap_or(0);
        let mut at = at + 2;
        let mut table = |bit: u16| if there & bit != 0 { self.places(&mut at) } else { Ok(Vec::new()) };
        let (starts, ends) = (table(1)?, table(1)?);
        let (counts, references) = (table(2)?, table(4)?);
        let mut names: Vec<&[u8]> = Vec::new();
        if there & 8 != 0 {
            let count = word(self.data, at).unwrap_or(0);
            at += 2;
            for _ in 1..count {
                let Some(&len) = self.data.get(at) else { break };
                let name = self.data.get(at + 1..at + 1 + usize::from(len)).unwrap_or_default();
                self.budget.memory(size_of::<&[u8]>())?;
                names.push(name);
                at += 1 + usize::from(len);
            }
        }
        let name = |thing: &[u8], at: usize| {
            let number = usize::from(word(thing, at)?);
            Some(Cow::Borrowed(*names.get(number.checked_sub(1)?)?))
        };
        let in_text = |at: usize| (at <= self.text).then_some(at);
        let all = starts.len() + counts.len() + references.len();
        parts.bookmarks.extend(starts.iter().filter_map(|&(start, thing)| {
            let end = ends.get(usize::from(word(thing, 2)?))?.0;
            Some(Bookmark { name: name(thing, 0)?, start: in_text(start)?, end: in_text(end.max(start))? })
        }));
        parts.counts.extend(counts.iter().filter_map(|&(at, thing)| {
            let value = word(thing, 2)?;
            let action = (value >> 13) as u8;
            Some(Count { at: in_text(at)?, name: name(thing, 0)?, value: value & 0x1fff, action })
        }));
        parts.references.extend(references.iter().filter_map(|&(at, thing)| {
            Some(Reference { at: in_text(at)?, name: name(thing, 0)?, bookmark: name(thing, 2)? })
        }));
        self.damaged += (all - parts.bookmarks.len() - parts.counts.len() - parts.references.len()) as u32;
        Ok(())
    }
}

/// Names, each once, as a file has them: a number for how many, and each with its length.
#[derive(Default)]
struct Names<'a>(Vec<&'a [u8]>);

impl<'a> Names<'a> {
    /// The number of a name, from 1.
    fn number(&mut self, name: &'a [u8]) -> u16 {
        // The names of a document are few.
        let at = self.0.iter().position(|known| *known == name).unwrap_or_else(|| {
            self.0.push(name);
            self.0.len() - 1
        });
        at as u16 + 1
    }
}

/// Writes places in the text, each with two numbers, or none. After them comes the end of the text.
fn put_places(data: &mut Vec<u8>, places: &[(usize, Option<[u16; 2]>)], end: usize) -> Result<(), Error> {
    let count = u16::try_from(places.len()).or(Err(Error::DoesNotFit(What::Bookmark)))?;
    let has_things = places.iter().any(|place| place.1.is_some());
    data.extend(count.to_le_bytes());
    data.extend([if has_things { 4 } else { 0 }, 0]);
    for at in places.iter().map(|place| place.0).chain([end]) {
        data.extend((at as u32).to_le_bytes());
    }
    data.extend(places.iter().filter_map(|place| place.1).flatten().flat_map(u16::to_le_bytes));
    Ok(())
}

/// Writes the places with names and the numbers that Word counts, if there are any.
fn put_names(data: &mut Vec<u8>, parts: &Parts<'_>) -> Result<(), Error> {
    let Parts { bookmarks, counts, references, .. } = parts;
    if bookmarks.is_empty() && counts.is_empty() && references.is_empty() {
        return Ok(());
    }
    let mut names = Names::default();
    let end = parts.text.len();
    // Starts and ends are each in the order of the text.
    let mut starts: Vec<&Bookmark<'_>> = bookmarks.iter().collect();
    starts.sort_by_key(|bookmark| bookmark.start);
    let mut ends: Vec<(usize, usize)> = starts.iter().map(|bookmark| bookmark.end).zip(0..).collect();
    ends.sort();
    let mut numbers = vec![0; ends.len()];
    for (number, &(_, start)) in ends.iter().enumerate() {
        numbers[start] = number as u16;
    }
    let starts = starts.iter().zip(numbers);
    let starts: Vec<_> = starts.map(|(b, end)| (b.start, Some([names.number(&b.name), end]))).collect();
    let ends: Vec<_> = ends.iter().map(|&(at, _)| (at, None)).collect();
    let value = |count: &Count<'_>| count.value & 0x1fff | u16::from(count.action) << 13;
    let counts: Vec<_> =
        counts.iter().map(|count| (count.at, Some([names.number(&count.name), value(count)]))).collect();
    let references = references.iter().map(|r| {
        let of = names.number(&r.name);
        (r.at, Some([of, names.number(&r.bookmark)]))
    });
    let references: Vec<_> = references.collect();
    let bits = [(&starts, 1), (&counts, 2), (&references, 4)];
    let bits: u16 = bits.into_iter().filter(|(places, _)| !places.is_empty()).map(|(_, bit)| bit).sum();
    data.extend((bits | 8).to_le_bytes());
    for places in [&starts, &ends, &counts, &references].into_iter().filter(|places| !places.is_empty()) {
        put_places(data, places, end)?;
    }
    data.extend((names.0.len() as u16 + 1).to_le_bytes());
    for name in names.0 {
        let len = u8::try_from(name.len()).or(Err(Error::DoesNotFit(What::Bookmark)))?;
        data.push(len);
        data.extend(name);
    }
    fill(data);
    Ok(())
}

const USUAL_LOOK: [u8; LOOK] = [1, 0, 24, 0, 0, 0, 0, 0];

impl Look {
    fn of(said: &[u8]) -> Look {
        let [style, first, size, second, _, raised, color, _] = lengthen(said, USUAL_LOOK);
        Look {
            is_styled: style & 1 != 0,
            style: style >> 1,
            bold: first & 1 != 0,
            italic: first & 2 != 0,
            font: (first >> 2).into(),
            size,
            underline: second & 1 != 0,
            strike: second & 2 != 0,
            outline: false,
            shadow: false,
            double_underline: second & 4 != 0,
            is_new: second & 8 != 0,
            capitals: match second >> 4 & 3 {
                0 => Capitals::None,
                2 => Capitals::Small,
                _ => Capitals::All,
            },
            is_special: second & 0x40 != 0,
            hidden: second & 0x80 != 0,
            raised: raised as i8,
            color: color & 7,
        }
    }

    fn said(&self) -> Vec<u8> {
        let bit = |is: bool, at: u8| u8::from(is) << at;
        let first = bit(self.bold, 0) | bit(self.italic, 1) | (self.font as u8) << 2;
        let second = bit(self.underline, 0) | bit(self.strike, 1) | bit(self.double_underline, 2);
        let capitals = (self.capitals as u8) << 4;
        let second = second | bit(self.is_new, 3) | capitals | bit(self.is_special, 6) | bit(self.hidden, 7);
        let style = bit(self.is_styled, 0) | self.style << 1;
        let said = vec![style, first, self.size, second, 0, self.raised as u8, self.color & 7, 0];
        shorten(said, &USUAL_LOOK)
    }
}

const USUAL_RULER: [u8; RULER] = {
    let mut usual = [0; RULER];
    (usual[0], usual[2], usual[10]) = (61, 30, 240);
    usual
};

impl Ruler {
    fn of(said: &[u8]) -> Ruler {
        let said = lengthen(said, USUAL_RULER);
        let twips = |at: usize| i16::from_le_bytes([said[at], said[at + 1]]);
        let bit = |at: usize, bit: u8| said[at] >> bit & 1 != 0;
        let stops = said[STOPS..PLACE].as_chunks::<4>().0.iter();
        let stops = stops.map(|b| Stop {
            at: u16::from_le_bytes([b[0], b[1]]),
            kind: b[2] & 7,
            leader: b[2] >> 3 & 7,
        });
        // One that is on no page is none.
        let band =
            Band { is_footer: bit(16, 0), on_odd: bit(16, 1), on_even: bit(16, 2), on_first: bit(16, 3) };
        Ruler {
            is_styled: bit(0, 0),
            style: said[0] >> 1,
            alignment: match said[1] & 3 {
                0 => Alignment::Left,
                1 => Alignment::Center,
                2 => Alignment::Right,
                _ => Alignment::Justify,
            },
            keep_together: bit(1, 2),
            keep_with_next: bit(1, 3),
            side_by_side: bit(1, 4),
            from_margin: bit(1, 5),
            char_style: said[2] & 0x7f,
            level: said[3] & 0x7f,
            right: twips(4),
            left: twips(6),
            first: twips(8),
            spacing: twips(10),
            above: twips(12),
            below: twips(14),
            band: (said[16] & 0xe != 0).then_some(band),
            is_picture: false,
            frame: Frame {
                sides: match said[16] >> 4 & 3 {
                    0 => FrameSides::None,
                    1 => FrameSides::Box,
                    _ => FrameSides::Lines([0, 1, 2, 3].map(|at| bit(17, at))),
                },
                line: said[16] >> 6,
                color: said[17] >> 4 & 7,
            },
            shade: said[18] & 0x7f,
            shade_color: said[19] >> 4 & 7,
            stops: stops.take_while(|stop| stop.at != 0).take(Ruler::MOST_STOPS).collect(),
            place: Place {
                from: said[19] & 0xf,
                room: twips(20),
                along: twips(PLACE),
                down: twips(PLACE + 2),
                width: twips(PLACE + 4),
            },
        }
    }

    fn said(&self) -> Vec<u8> {
        let mut said = USUAL_RULER.to_vec();
        let bit = |is: bool, at: u8| u8::from(is) << at;
        let Ruler { place, frame, .. } = self;
        said[0] = bit(self.is_styled, 0) | self.style << 1;
        said[1] = self.alignment as u8 | bit(self.keep_together, 2) | bit(self.keep_with_next, 3);
        said[1] |= bit(self.side_by_side, 4) | bit(self.from_margin, 5);
        (said[2], said[3]) = (self.char_style & 0x7f, self.level & 0x7f);
        if let Some(band) = self.band {
            said[16] = bit(band.is_footer, 0) | bit(band.on_odd, 1) | bit(band.on_even, 2);
            said[16] |= bit(band.on_first, 3);
        }
        let (kind, sides) = match frame.sides {
            FrameSides::None => (0, [false; 4]),
            FrameSides::Box => (1, [false; 4]),
            FrameSides::Lines(sides) => (2, sides),
        };
        said[16] |= kind << 4 | frame.line << 6;
        said[17] = (0..4).map(|at| bit(sides[usize::from(at)], at)).sum::<u8>() | (frame.color & 7) << 4;
        (said[18], said[19]) = (self.shade & 0x7f, place.from & 0xf | (self.shade_color & 7) << 4);
        let twips = [
            (4, self.right),
            (6, self.left),
            (8, self.first),
            (10, self.spacing),
            (12, self.above),
            (14, self.below),
            (20, place.room),
            (PLACE, place.along),
            (PLACE + 2, place.down),
            (PLACE + 4, place.width),
        ];
        for (at, twips) in twips {
            said[at..at + 2].copy_from_slice(&twips.to_le_bytes());
        }
        let stops = said[STOPS..PLACE].as_chunks_mut::<4>().0;
        for (stop, said) in self.stops.iter().take(Ruler::MOST_STOPS).zip(stops) {
            said[..2].copy_from_slice(&stop.at.to_le_bytes());
            said[2] = stop.kind & 7 | (stop.leader & 7) << 3;
        }
        shorten(said, &USUAL_RULER)
    }
}

/// Letter with an inch above and below the text and one and a quarter beside it, as Word has it without a style sheet.
const USUAL_DIVISION: [u8; DIVISION] = {
    let words: [u16; DIVISION / 2] = [
        0x2d3, 15_840, 12_240, 0xffff, 1440, 12_960, 1800, 8640, 0x100, 720, 15_120, 720, 0, 720, 10_440,
        576, 1,
    ];
    let mut usual = [0; DIVISION];
    let mut at = 0;
    while at < words.len() {
        [usual[2 * at], usual[2 * at + 1]] = words[at].to_le_bytes();
        at += 1;
    }
    usual
};

impl Division {
    /// Whether there can be such paper: an inch to 22 inches, with some of the text on it.
    pub(crate) fn is_sound(&self) -> bool {
        let sides = [(self.height, self.top, self.text_height), (self.width, self.left, self.text_width)];
        sides
            .into_iter()
            .all(|(side, before, text)| (1440..=31_680).contains(&side) && text > 0 && before < side)
    }

    fn of(said: &[u8]) -> Division {
        // Half of a number is not said.
        let said =
            lengthen(&said[..if said.len() > 1 { said.len() & !1 } else { said.len() }], USUAL_DIVISION);
        let word = |at: usize| u16::from_le_bytes([said[at], said[at + 1]]);
        let bit = |bit: u8| said[16] >> bit & 1 != 0;
        Division {
            is_styled: said[0] & 1 != 0,
            style: said[0] >> 1,
            start: said[1] & 7,
            numbers: said[1] >> 3 & 7,
            lines_again: said[1] >> 6,
            height: word(2),
            width: word(4),
            first_page: Some(word(6)).filter(|&number| number != u16::MAX),
            top: word(8),
            text_height: word(10),
            left: word(12),
            text_width: word(14),
            mirrored: bit(4),
            has_line_numbers: bit(5),
            has_page_numbers: bit(6),
            notes_at_end: bit(7),
            columns: said[17],
            header: word(18),
            footer: word(20),
            gap: word(22),
            gutter: word(24),
            number_top: word(26),
            number_left: word(28),
            lines_gap: word(30),
            lines_each: said[32],
            fixed: said[33] & 3,
        }
    }

    fn said(&self) -> Vec<u8> {
        let bit = |is: bool, at: u8| u8::from(is) << at;
        let mut said = vec![
            bit(self.is_styled, 0) | self.style << 1,
            self.start & 7 | (self.numbers & 7) << 3 | self.lines_again << 6,
        ];
        let first_page = self.first_page.unwrap_or(u16::MAX);
        let before =
            [self.height, self.width, first_page, self.top, self.text_height, self.left, self.text_width];
        said.extend(before.into_iter().flat_map(u16::to_le_bytes));
        let flags = bit(self.mirrored, 4) | bit(self.has_line_numbers, 5) | bit(self.has_page_numbers, 6);
        said.extend([flags | bit(self.notes_at_end, 7), self.columns]);
        let numbers = [self.number_top, self.number_left, self.lines_gap];
        let after = [self.header, self.footer, self.gap, self.gutter].into_iter().chain(numbers);
        said.extend(after.flat_map(u16::to_le_bytes));
        said.extend([self.lines_each, self.fixed & 3]);
        said
    }
}

impl<'a> Summary<'a> {
    /// How long what is said of a document can be: the title, the author, who typed it, the keywords, the remarks and the version.
    const MOST: [usize; 6] = [40, 40, 40, 80, 220, 10];

    fn of(data: &'a [u8]) -> Summary<'a> {
        let mut number = 0;
        let mut next = || {
            let at = word(data, 2 * number).map_or(0, usize::from);
            let most = Self::MOST[number];
            number += 1;
            // Text can only come after the places of all of it.
            let there = data.get(at..).filter(|_| at >= 18).unwrap_or_default();
            Cow::Borrowed(until_zero(&there[..there.len().min(most)]))
        };
        let [title, author, operator, keywords, comment, version] = [(); 6].map(|()| next());
        Summary { title, author, operator, keywords, comment, version }
    }

    fn put(&self, data: &mut Vec<u8>, letters: u32) {
        let start = data.len();
        data.extend([0; 18]);
        let texts = [&self.title, &self.author, &self.operator, &self.keywords, &self.comment, &self.version];
        let texts = texts.into_iter().zip(Self::MOST).map(|(text, most)| {
            let text = until_zero(text);
            [&text[..text.len().min(most)], &[0]].concat()
        });
        // When it was made and changed last is not known.
        let rest = [vec![b' '; 8], vec![b' '; 8], letters.to_le_bytes().to_vec()];
        for (number, text) in texts.chain(rest).enumerate() {
            let at = (data.len() - start) as u16;
            data[start + 2 * number..][..2].copy_from_slice(&at.to_le_bytes());
            data.extend(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything that a file can have comes back.
    #[test]
    fn all_of_it() {
        let look = Look {
            is_styled: false,
            style: 7,
            bold: true,
            italic: true,
            font: 50,
            size: 9,
            underline: true,
            double_underline: true,
            strike: true,
            outline: false,
            shadow: false,
            is_new: true,
            capitals: Capitals::Small,
            is_special: true,
            hidden: true,
            raised: -12,
            color: 5,
        };
        let stops = (1..=19).map(|n| Stop { at: 300 * n, kind: n as u8 % 5, leader: n as u8 % 4 }).collect();
        let band = |on_first| Some(Band { is_footer: true, on_odd: true, on_even: false, on_first });
        let ruler = Ruler {
            is_styled: false,
            style: 88,
            alignment: Alignment::Justify,
            keep_together: true,
            keep_with_next: true,
            side_by_side: true,
            from_margin: true,
            char_style: 31,
            level: 3,
            right: -4,
            left: 7,
            first: -9,
            spacing: Ruler::AUTO,
            above: 100,
            below: 200,
            band: band(true),
            is_picture: false,
            frame: Frame { sides: FrameSides::Lines([true, false, true, true]), line: 3, color: 6 },
            shade: 100,
            shade_color: 2,
            stops,
            place: Place { from: 9, room: 144, along: -81, down: -70, width: 3000 },
        };
        let division = Division {
            is_styled: false,
            style: 105,
            start: 4,
            numbers: 3,
            lines_again: 2,
            first_page: Some(0),
            mirrored: true,
            has_line_numbers: true,
            has_page_numbers: true,
            notes_at_end: true,
            columns: 3,
            gutter: 99,
            lines_each: 5,
            fixed: 3,
            ..Division::default()
        };
        let name = |name: &'static [u8]| Cow::Borrowed(name);
        let framed = Ruler { frame: Frame { sides: FrameSides::Box, line: 1, color: 0 }, ..Ruler::default() };
        let parts = Parts {
            system: System::Dos,
            text: vec![b'a'; 700].into(),
            looks: (1..=70).map(|n| (10 * n, if n % 2 == 0 { look } else { Look::default() })).collect(),
            rulers: (1..=35)
                .map(|n| (20 * n, if n % 3 == 0 { ruler.clone() } else { framed.clone() }))
                .collect(),
            notes: vec![Note { at: 3, text: 600 }, Note { at: 9, text: 640 }],
            bookmarks: vec![
                Bookmark { name: name(b"one"), start: 5, end: 90 },
                Bookmark { name: name(b"two"), start: 6, end: 80 },
            ],
            counts: vec![Count { at: 30, name: name(b"figure"), value: 8191, action: 2 }],
            references: vec![Reference { at: 60, name: name(b"page"), bookmark: name(b"two") }],
            divisions: vec![(300, division), (500, Division { is_styled: true, ..Division::default() })],
            summary: Summary { title: name(b"A title"), comment: name(b"Remarks"), ..Summary::default() },
            default_tab: 567,
            widow_control: true,
            code_page: 850,
            style_sheet: name(b"C:\\WORD\\NORMAL.STY"),
            damaged: 0,
        };
        let limits = Limits::default();
        let file = File::from_parts(&parts).unwrap();
        assert_eq!(file.parts(&limits).unwrap(), parts);
        assert!(is_dos_word(&file.to_bytes()));
        assert_eq!(File::parse(&file.to_bytes()).unwrap(), file);
        // With as little as there can be.
        let least = Parts {
            looks: vec![(2, Look::default())],
            rulers: vec![(2, Ruler::default())],
            ..Parts::default()
        };
        let least = Parts { text: name(b"\r\n"), ..least };
        let file = File::from_parts(&least).unwrap();
        assert_eq!(file.parts(&limits).unwrap(), least);
        // One that was saved bit by bit, a style sheet, and a file of Write.
        let mut data = file.to_bytes();
        data[117] = 2;
        assert_eq!(File::parse(&data).unwrap().parts(&limits), Err(Error::UnsupportedVersion));
        data[117] = 0;
        for (at, byte) in [(2, 2), (96, 9)] {
            let mut data = data.clone();
            data[at] = byte;
            assert_eq!(File::parse(&data), Err(Error::NotThisFormat));
        }
    }

    #[test]
    fn what_is_as_usual_is_not_said() {
        assert_eq!(Look::default().said(), [1]);
        assert_eq!(Look { bold: true, ..Look::default() }.said(), [1, 1]);
        assert_eq!(Ruler::default().said(), [61]);
        assert_eq!(Division::default().said().len(), DIVISION);
        assert_eq!(Division::of(&Division::default().said()), Division::default());
    }
}
