//! The parts of a file.
//!
//! A file is a row of pages of 128 bytes. The first says where the parts are; then come the text, how its characters look, how
//! its paragraphs stand, the paper, where the printed pages began, and the names of the fonts.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits, What};

const PAGE: usize = 128;
/// How a file starts: without objects of other programs, and with them.
const PLAIN: u16 = 0xbe31;
const WITH_OBJECTS: u16 = 0xbe32;
const TOOL: u16 = 0xab00;
/// On a page with looks: where the first entry is, how long each is, and where their number is.
const ENTRIES: usize = 4;
const ENTRY: usize = 6;
const COUNT: usize = PAGE - 1;
/// An entry that says nothing says this.
const NOTHING: u16 = 0xffff;
/// How long what is said of characters and of paragraphs is at most: a paragraph has 14 tab stops of 4 bytes.
const LOOK: usize = 6;
const STOPS: usize = 22;
const RULER: usize = STOPS + Ruler::MOST_STOPS * 4;

/// A file, of which only the start is looked at; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// The text, in the letters of Windows, with a carriage return and a line feed after each paragraph. Pictures stand in it with
    /// all their bytes.
    pub text: Cow<'a, [u8]>,
    /// How its characters look, and up to where in the text each look goes.
    pub looks: Vec<(usize, Look)>,
    /// How its paragraphs stand, and up to where in the text each goes. The last one can go beyond the text: if it starts at
    /// the end of it, the last paragraph is empty.
    pub rulers: Vec<(usize, Ruler)>,
    /// The paper.
    pub paper: Paper,
    /// The fonts that looks name by their number here.
    pub fonts: Vec<Font<'a>>,
    /// Whether there may be objects of other programs, which only the Write of Windows 3.1 knows.
    pub has_objects: bool,
    /// How many things are damaged.
    pub damaged: u32,
}

/// How characters look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// The letter with code 1 is the number of the page.
    pub is_page_number: bool,
    /// The number of the font, below 512.
    pub font: u16,
    /// The size, in half points.
    pub size: u8,
    /// How much higher than the line, in half points; negative for lower.
    pub raised: i8,
}

impl Default for Look {
    /// What holds where a file says nothing.
    fn default() -> Look {
        Look {
            bold: false,
            italic: false,
            underline: false,
            is_page_number: false,
            font: 0,
            size: 24,
            raised: 0,
        }
    }
}

/// How a paragraph stands. Lengths are twips.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ruler {
    /// Along which edges its lines are.
    pub alignment: Alignment,
    /// From the right margin to the left; in a header or a footer from the edge of the paper.
    pub right: i16,
    /// From the left margin; in a header or a footer from the edge of the paper.
    pub left: i16,
    /// Where the first line starts, from there.
    pub first: i16,
    /// From line to line: 240 for each line of space.
    pub spacing: i16,
    /// Whether it is in the header or the footer.
    pub band: Option<Band>,
    /// It is a picture.
    pub is_picture: bool,
    /// Its tab stops, from the left margin.
    pub stops: Vec<Stop>,
}

impl Ruler {
    /// How many tab stops a paragraph has at most.
    pub const MOST_STOPS: usize = 14;
}

impl Default for Ruler {
    /// What holds where a file says nothing.
    fn default() -> Ruler {
        Ruler {
            alignment: Alignment::Left,
            right: 0,
            left: 0,
            first: 0,
            spacing: 240,
            band: None,
            is_picture: false,
            stops: Vec::new(),
        }
    }
}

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

/// What a paragraph of a header or a footer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Band {
    /// Of the footer.
    pub is_footer: bool,
    /// On the first page too.
    pub on_first_page: bool,
}

/// A tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Stop {
    /// Where, in twips.
    pub at: u16,
    /// Text has its decimal point there; otherwise it starts there.
    pub is_decimal: bool,
}

/// The paper and where the text stands on it, in twips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Paper {
    /// How high it is.
    pub height: u16,
    /// How wide.
    pub width: u16,
    /// The number of the first page, if it is said.
    pub first_page: Option<u16>,
    /// From the top to the text.
    pub top: u16,
    /// How high the text is.
    pub text_height: u16,
    /// From the left to the text.
    pub left: u16,
    /// How wide the text is.
    pub text_width: u16,
    /// From the top to the header.
    pub header: u16,
    /// From the top to where the footer ends.
    pub footer: u16,
}

impl Default for Paper {
    /// What holds where a file says nothing: Letter.
    fn default() -> Paper {
        Paper {
            height: 15_840,
            width: 12_240,
            first_page: None,
            top: 1440,
            text_height: 12_960,
            left: 1800,
            text_width: 8640,
            header: 1080,
            footer: 14_760,
        }
    }
}

/// A font.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Font<'a> {
    /// What sort of letters it has, as Windows numbers them: 0x10 with serifs, 0x20 without, 0x30 all as wide, and so on.
    pub family: u8,
    /// Its name.
    pub name: Cow<'a, [u8]>,
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// Whether a file is a document of Write. Word for DOS has files that start the same, but for the number of their pages.
pub fn is_write(data: &[u8]) -> bool {
    data.len() >= PAGE
        && matches!(word(data, 0), Some(PLAIN | WITH_OBJECTS))
        && word(data, 4) == Some(TOOL)
        && word(data, 96) != Some(0)
}

impl<'a> File<'a> {
    /// Takes a file, if it is a document of Write.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_write(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// Takes the file apart. What is damaged is as long as the file goes, or left out, and counted.
    pub fn parts(&self, limits: &Limits) -> Result<Parts<'_>, Error> {
        let (data, mut budget) = (&self.data[..], Budget::new(limits));
        // In pages: the paragraphs, the footnotes, the paper, the sections, the printed pages and the fonts.
        let [rulers, notes, paper, sections, _, fonts] =
            [18, 20, 22, 24, 26, 28].map(|at| usize::from(word(data, at).unwrap_or(0)));
        let end = long(data, 14).unwrap_or(0).max(PAGE);
        let mut damaged = u32::from(end > data.len());
        let text = &data[PAGE..end.min(data.len())];
        let mut pages = |from: usize, to: usize| -> Result<Vec<(usize, &[u8])>, Error> {
            let mut all = Vec::new();
            let mut last = 0;
            for page in from..to {
                let Some(page) = data.get(page * PAGE..(page + 1) * PAGE) else {
                    damaged += 1;
                    break;
                };
                budget.work(PAGE)?;
                let said = &page[ENTRIES..COUNT];
                for entry in said.as_chunks::<ENTRY>().0.iter().take(page[COUNT].into()) {
                    let end = long(entry, 0).unwrap_or(0).saturating_sub(PAGE);
                    let what = word(entry, 4).unwrap_or(NOTHING);
                    if end <= last {
                        // A file without any text says how nothing looks.
                        damaged += u32::from(end < last || !text.is_empty());
                        continue;
                    }
                    let what = if what == NOTHING {
                        &[][..]
                    } else {
                        let from = said.get(usize::from(what)..).unwrap_or_default();
                        damaged += u32::from(from.is_empty());
                        let len = from.first().map_or(0, |&len| usize::from(len));
                        &from[from.len().min(1)..from.len().min(1 + len)]
                    };
                    budget.memory(size_of::<(usize, Ruler)>() + what.len())?;
                    all.push((end, what));
                    last = end;
                }
            }
            Ok(all)
        };
        let looks = pages(end.div_ceil(PAGE), rulers)?.into_iter();
        let looks = looks.map(|(end, said)| (end, Look::of(said))).collect();
        let rulers = pages(rulers, notes)?.into_iter();
        let rulers = rulers.map(|(end, said)| (end, Ruler::of(said))).collect();
        let paper = if paper == sections { Paper::default() } else { Paper::of(data, paper * PAGE) };
        let names = data.get(fonts * PAGE..).unwrap_or_default();
        let fonts = Font::all(names, &mut damaged, &mut budget)?;
        let has_objects = word(data, 0) == Some(WITH_OBJECTS);
        Ok(Parts { text: Cow::Borrowed(text), looks, rulers, paper, fonts, has_objects, damaged })
    }

    /// A file with these parts.
    pub fn from_parts(parts: &Parts<'_>) -> Result<File<'static>, Error> {
        let mut data = vec![0; PAGE];
        data.extend_from_slice(&parts.text);
        let end = u32::try_from(data.len()).or(Err(Error::DoesNotFit(What::Picture)))?;
        fill(&mut data);
        let looks = parts.looks.iter().map(|(end, look)| (*end, look.said()));
        put_pages(&mut data, looks);
        let mut starts = vec![data.len()];
        put_pages(&mut data, parts.rulers.iter().map(|(end, ruler)| (*end, ruler.said())));
        // There are no footnotes.
        starts.extend([data.len(); 2]);
        if parts.paper != Paper::default() {
            let paper = data.len();
            data.extend(parts.paper.said());
            fill(&mut data);
            starts.push(data.len());
            // Two sections: all of the text, and one that only ends the table.
            data.extend([2, 0, 2, 0]);
            for (end, paper) in [(end - PAGE as u32, paper as u32), (end - PAGE as u32 + 1, u32::MAX)] {
                data.extend(end.to_le_bytes());
                data.extend([0, 0]);
                data.extend(paper.to_le_bytes());
            }
            fill(&mut data);
        } else {
            starts.push(data.len());
        }
        // Where the printed pages began is not known.
        starts.extend([data.len(); 2]);
        Font::put(&parts.fonts, &mut data)?;
        starts.push(data.len());
        let mut head = [0u16; PAGE / 2];
        (head[0], head[2]) = (if parts.has_objects { WITH_OBJECTS } else { PLAIN }, TOOL);
        (head[7], head[8]) = (end as u16, (end >> 16) as u16);
        for (at, start) in (9..15).chain([48]).zip(starts) {
            head[at] = u16::try_from(start / PAGE).or(Err(Error::DoesNotFit(What::Character)))?;
        }
        for (at, word) in head.iter().enumerate() {
            data[2 * at..2 * at + 2].copy_from_slice(&word.to_le_bytes());
        }
        Ok(File { data: Cow::Owned(data) })
    }
}

/// Goes on to the next page.
fn fill(data: &mut Vec<u8>) {
    data.resize(data.len().next_multiple_of(PAGE), 0);
}

/// Writes pages with what is said of stretches of the text. What several of them say is on a page once.
fn put_pages(data: &mut Vec<u8>, all: impl Iterator<Item = (usize, Vec<u8>)>) {
    let mut start = PAGE as u32;
    let mut entries: Vec<(u32, usize)> = Vec::new();
    // What is said is at the end of the page, the last first.
    let mut said: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut put = |start: &mut u32, entries: &mut Vec<(u32, usize)>, said: &mut Vec<(usize, Vec<u8>)>| {
        let mut page = [0; PAGE];
        page[..ENTRIES].copy_from_slice(&start.to_le_bytes());
        for (i, (end, at)) in entries.iter().enumerate() {
            let entry = &mut page[ENTRIES + i * ENTRY..][..ENTRY];
            entry[..4].copy_from_slice(&end.to_le_bytes());
            entry[4..].copy_from_slice(&((at - ENTRIES) as u16).to_le_bytes());
            *start = *end;
        }
        for (at, what) in said.iter() {
            page[*at] = what.len() as u8;
            page[at + 1..at + 1 + what.len()].copy_from_slice(what);
        }
        page[COUNT] = entries.len() as u8;
        data.extend(page);
        entries.clear();
        said.clear();
    };
    for (end, what) in all {
        let end = (end + PAGE) as u32;
        let known = said.iter().find(|(_, other)| *other == what).map(|(at, _)| *at);
        let lowest = said.last().map_or(COUNT, |(at, _)| *at);
        let room = lowest - (ENTRIES + (entries.len() + 1) * ENTRY).min(lowest);
        let (at, is_new) = match known {
            Some(at) if lowest >= ENTRIES + (entries.len() + 1) * ENTRY => (at, false),
            None if room > what.len() => (lowest - what.len() - 1, true),
            _ => {
                put(&mut start, &mut entries, &mut said);
                (COUNT - what.len() - 1, true)
            }
        };
        if is_new {
            said.push((at, what));
        }
        entries.push((end, at));
    }
    put(&mut start, &mut entries, &mut said);
}

/// The bytes up to the last one that is not as usual, and at least one: a reader takes the others as usual.
fn shorten(mut said: Vec<u8>, usual: &[u8]) -> Vec<u8> {
    while said.len() > 1 && said.last() == usual.get(said.len() - 1) {
        said.pop();
    }
    said
}

/// What is said, with the usual after it.
fn lengthen<const N: usize>(said: &[u8], mut usual: [u8; N]) -> [u8; N] {
    let len = said.len().min(N);
    usual[..len].copy_from_slice(&said[..len]);
    usual
}

const USUAL_LOOK: [u8; LOOK] = [1, 0, 24, 0, 0, 0];

impl Look {
    fn of(said: &[u8]) -> Look {
        let [_, first, size, second, font, raised] = lengthen(said, USUAL_LOOK);
        Look {
            bold: first & 1 != 0,
            italic: first & 2 != 0,
            underline: second & 1 != 0,
            is_page_number: second & 0x40 != 0,
            font: u16::from(first >> 2) | u16::from(font & 7) << 6,
            size,
            raised: raised as i8,
        }
    }

    fn said(&self) -> Vec<u8> {
        let first = u8::from(self.bold) | u8::from(self.italic) << 1 | (self.font << 2) as u8;
        let second = u8::from(self.underline) | u8::from(self.is_page_number) << 6;
        let said = vec![1, first, self.size, second, (self.font >> 6) as u8 & 7, self.raised as u8];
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
        let stops = said[STOPS..].as_chunks::<4>().0.iter();
        let stops = stops.map(|b| Stop { at: u16::from_le_bytes([b[0], b[1]]), is_decimal: b[2] & 7 == 3 });
        Ruler {
            alignment: match said[1] & 3 {
                0 => Alignment::Left,
                1 => Alignment::Center,
                2 => Alignment::Right,
                _ => Alignment::Justify,
            },
            right: twips(4),
            left: twips(6),
            first: twips(8),
            spacing: twips(10),
            band: (said[16] & 6 != 0)
                .then_some(Band { is_footer: said[16] & 1 != 0, on_first_page: said[16] & 8 != 0 }),
            is_picture: said[16] & 0x10 != 0,
            stops: stops.take_while(|stop| stop.at != 0).collect(),
        }
    }

    fn said(&self) -> Vec<u8> {
        let mut said = USUAL_RULER.to_vec();
        said[1] = self.alignment as u8;
        for (at, twips) in [(4, self.right), (6, self.left), (8, self.first), (10, self.spacing)] {
            said[at..at + 2].copy_from_slice(&twips.to_le_bytes());
        }
        if let Some(band) = self.band {
            said[16] = 6 | u8::from(band.is_footer) | u8::from(band.on_first_page) << 3;
        }
        said[16] |= u8::from(self.is_picture) << 4;
        for (stop, said) in self.stops.iter().zip(said[STOPS..].as_chunks_mut::<4>().0) {
            said[..2].copy_from_slice(&stop.at.to_le_bytes());
            said[2] = if stop.is_decimal { 3 } else { 0 };
        }
        shorten(said, &USUAL_RULER)
    }
}

impl Paper {
    /// Whether there can be such paper: an inch to 22 inches, with the text on it.
    pub(crate) fn is_sound(&self) -> bool {
        let sides = [(self.height, self.top, self.text_height), (self.width, self.left, self.text_width)];
        let fits = |(side, before, text): (u16, u16, u16)| {
            (1440..=31_680).contains(&side) && text > 0 && u32::from(before) + u32::from(text) <= side.into()
        };
        sides.into_iter().all(fits) && self.header <= self.height && self.footer <= self.height
    }

    fn of(data: &[u8], at: usize) -> Paper {
        let len = data.get(at).map_or(0, |&len| usize::from(len));
        let usual = Paper::default();
        // What comes after the length that is said is as usual.
        let word = |from: usize, usual: u16| word(data, at + from).filter(|_| from < len).unwrap_or(usual);
        Paper {
            height: word(3, usual.height),
            width: word(5, usual.width),
            first_page: Some(word(7, u16::MAX)).filter(|&number| number != u16::MAX),
            top: word(9, usual.top),
            text_height: word(11, usual.text_height),
            left: word(13, usual.left),
            text_width: word(15, usual.text_width),
            header: word(19, usual.header),
            footer: word(21, usual.footer),
        }
    }

    fn said(&self) -> Vec<u8> {
        let Paper { height, width, first_page, top, text_height, left, text_width, header, footer } = *self;
        let first_page = first_page.unwrap_or(u16::MAX);
        // What Write itself has at the places without a meaning for it: one column, half an inch between two, and a place
        // for a page number.
        let rest = [256, header, footer, 720, 0, 720, width.saturating_sub(1800)];
        let words =
            [0x200, height, width, first_page, top, text_height, left, text_width].into_iter().chain(rest);
        let mut said = vec![0];
        said.extend(words.flat_map(u16::to_le_bytes));
        said[0] = said.len() as u8 - 1;
        said
    }
}

impl<'a> Font<'a> {
    /// Reads the fonts: how many, and then each with its length, its family and its name.
    fn all(data: &'a [u8], damaged: &mut u32, budget: &mut Budget) -> Result<Vec<Font<'a>>, Error> {
        let mut fonts = Vec::new();
        let mut at = 2;
        let count = word(data, 0).unwrap_or(0);
        for _ in 0..count {
            budget.work(4)?;
            let mut len = word(data, at);
            if len == Some(u16::MAX) {
                at = (at / PAGE + 1) * PAGE;
                len = word(data, at);
            }
            // Many files have fewer than they say, and end with none.
            if len == Some(0) {
                break;
            }
            let found = len.and_then(|len| data.get(at + 2..at + 2 + usize::from(len)));
            let Some(found) = found else {
                *damaged += 1;
                break;
            };
            let name = found[1..].split(|&b| b == 0).next().unwrap_or_default();
            budget.memory(size_of::<Font<'_>>())?;
            fonts.push(Font { family: found[0], name: Cow::Borrowed(name) });
            at += 2 + found.len();
        }
        Ok(fonts)
    }

    fn put(fonts: &[Font<'_>], data: &mut Vec<u8>) -> Result<(), Error> {
        let start = data.len();
        let count = u16::try_from(fonts.len()).or(Err(Error::DoesNotFit(What::Font)))?;
        data.extend(count.to_le_bytes());
        for font in fonts {
            // A font with its name is on one page, and so is what says that the next page goes on.
            let len = font.name.len() + 2;
            if len + 4 > PAGE {
                return Err(Error::DoesNotFit(What::Font));
            }
            let used = (data.len() - start) % PAGE;
            if used + len + 4 > PAGE {
                data.extend([0xff; 2]);
                fill(data);
            }
            data.extend((len as u16).to_le_bytes());
            data.push(font.family);
            data.extend_from_slice(&font.name);
            data.push(0);
        }
        data.extend([0; 2]);
        fill(data);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// More of everything than one page has, with the same said again and again.
    #[test]
    fn many_pages() {
        let look = |n: usize| Look { size: (n % 3) as u8 + 20, font: (n % 300) as u16, ..Look::default() };
        let stops =
            |n: usize| (0..n % 15).map(|i| Stop { at: (i * n + 1) as u16, is_decimal: i % 2 == 0 }).collect();
        let ruler = |n: usize| Ruler { stops: stops(n / 5), ..Ruler::default() };
        let parts = Parts {
            text: vec![b'a'; 1000].into(),
            looks: (1..=1000).map(|n| (n, look(n / 4))).collect(),
            rulers: (1..=500).map(|n| (2 * n, ruler(n))).collect(),
            paper: Paper { first_page: Some(1), ..Paper::default() },
            fonts: (0..300)
                .map(|n| Font { family: 0x20, name: format!("Font {n}").into_bytes().into() })
                .collect(),
            has_objects: true,
            damaged: 0,
        };
        let file = File::from_parts(&parts).unwrap();
        assert_eq!(file.parts(&Limits::default()).unwrap(), parts);
        let small = Limits { memory: 10_000, ..Limits::default() };
        assert!(matches!(file.parts(&small), Err(Error::Limit(_))));
        // A page has at most twenty entries, for there is no room for more.
        let data = file.to_bytes();
        let pages = |from: usize, to: usize| {
            (word(&data, from).unwrap()..word(&data, to).unwrap())
                .map(|page| data[usize::from(page) * PAGE + COUNT])
        };
        assert!(pages(18, 20).all(|count| (1..=20).contains(&count)));
        let long = Font { family: 0, name: vec![b'a'; 200].into() };
        let parts = Parts { fonts: vec![long], ..Parts::default() };
        assert_eq!(File::from_parts(&parts), Err(Error::DoesNotFit(What::Font)));
    }

    #[test]
    fn what_is_as_usual_is_not_said() {
        assert_eq!(Look::default().said(), [1]);
        assert_eq!(Look { bold: true, ..Look::default() }.said(), [1, 1]);
        assert_eq!(Ruler::default().said(), [61]);
        assert_eq!(Look::of(&[]), Look::default());
        assert_eq!(Ruler::of(&[]), Ruler::default());
    }
}
