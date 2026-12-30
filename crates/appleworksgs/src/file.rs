//! The parts of a file.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::charset;

/// How long the header is, and what is in it: a record of the program, sixteen colours, and how the pages are printed.
const HEADER: usize = 282;
const RECORD: u16 = 48;
const COLORS: usize = 56;
const COLORS_LEN: u16 = 64;
const PRINT: usize = 122;
const PRINT_LEN: u16 = 160;
/// Behind it are the variables of the program, with a set for each of the three texts and one more for the one that was on the screen.
const VIEW: usize = HEADER + 4;
const DATE: usize = HEADER + 6;
const TIME: usize = HEADER + 32;
const START_PAGE: usize = HEADER + 52;
const BANDS: usize = HEADER + 62;
const CURRENT: usize = HEADER + 66;
const SETS: usize = HEADER + 146;
const SET: usize = 80;
/// Within a set.
const LAST_PARAGRAPH: usize = 10;
const TOP_SPACE: usize = 14;
/// Where the texts begin.
const TEXTS: usize = 668;
const ENTRY: usize = 12;
const RULER: usize = 52;
const TABS: usize = 10;

/// A file, of which only the header has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// Whether a file is a document of the word processor of AppleWorks GS.
pub fn is_apple_works_gs(data: &[u8]) -> bool {
    let says = [(2, HEADER as u16), (4, RECORD), (COLORS - 2, COLORS_LEN), (PRINT - 2, PRINT_LEN)];
    data.len() >= TEXTS && says.iter().all(|&(at, len)| word(data, at) == len)
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of AppleWorks GS.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_apple_works_gs(data) {
            Ok(File { data: Cow::Borrowed(data) })
        } else {
            Err(Error::NotThisFormat)
        }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()) }
    }

    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    /// The sixteen colours of the screen.
    pub(crate) fn colors(&self) -> [u16; 16] {
        std::array::from_fn(|at| word(&self.data, COLORS + 2 * at))
    }

    /// The date and the time that the program showed last: texts behind their length. One digit has a space before it.
    pub(crate) fn shown(&self) -> [String; 2] {
        [(DATE, 25), (TIME, 9)].map(|(at, most)| {
            let len = usize::from(self.data[at]).min(most);
            let text = charset::mac_roman_text(&self.data[at + 1..=at + len]);
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        })
    }

    pub(crate) fn sheet(&self) -> Sheet {
        let of = |at: usize| word(&self.data, at);
        let print = |at: usize| of(PRINT + at) as i16;
        let set = self.set(0);
        Sheet {
            dots: [print(4), print(6)],
            paper: [16, 18, 20, 22].map(print),
            top: of(set + TOP_SPACE),
            bottom: of(set + TOP_SPACE + 2),
            header: of(BANDS),
            footer: of(BANDS + 2),
            start: of(START_PAGE) as i16,
        }
    }

    /// Where the variables of a text are: 0 the document, 1 the header, 2 the footer. Those of the one that was on the screen are in a set
    /// before all others, and its own set may be older.
    fn set(&self, text: usize) -> usize {
        let on_screen = match word(&self.data, VIEW) {
            0 => 0,
            1 => 1,
            _ => 2,
        };
        if on_screen == text { CURRENT } else { SETS + SET * text }
    }

    /// The three texts: that of the document, the header and the footer. The second value is where the file is damaged, if it is.
    pub(crate) fn texts(&self, budget: &mut Budget) -> Result<([Text<'_>; 3], Option<usize>), Error> {
        let mut texts = [Text::default(), Text::default(), Text::default()];
        let mut at = TEXTS;
        for (number, text) in texts.iter_mut().enumerate() {
            let count = word(&self.data, at);
            // An empty header or footer has nothing at all in the file, or only this count.
            if count == 0 || number > 0 && word(&self.data, self.set(number) + LAST_PARAGRAPH) == 0 {
                at += if count == 0 && at + 2 <= self.data.len() { 2 } else { 0 };
                continue;
            }
            let start = at;
            at += 2;
            if !text.take(&self.data, &mut at, count.into(), budget)? {
                return Ok((texts, Some(start)));
            }
        }
        Ok((texts, (at != self.data.len()).then_some(at)))
    }
}

/// The paper and how the text stands on it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sheet {
    /// How many dots there are in an inch, down and across.
    pub(crate) dots: [i16; 2],
    /// Where the paper begins and ends, from the page that can be printed on: above, left, below, right.
    pub(crate) paper: [i16; 4],
    /// What is left free above and below, and how high the header and the footer are.
    pub(crate) top: u16,
    pub(crate) bottom: u16,
    pub(crate) header: u16,
    pub(crate) footer: u16,
    /// What is added to the numbers of the pages.
    pub(crate) start: i16,
}

/// One of the three texts.
#[derive(Clone, Debug, Default)]
pub(crate) struct Text<'a> {
    pub(crate) entries: Vec<Entry>,
    pub(crate) rulers: Vec<Ruler>,
    /// Paragraphs are in blocks of bytes, each with where in the file it is.
    pub(crate) blocks: Vec<(usize, &'a [u8])>,
}

/// Where a paragraph is, and what the program knows of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    block: u16,
    offset: u16,
    /// It is no paragraph, but the end of a page.
    pub(crate) is_break: bool,
    pub(crate) ruler: u16,
}

/// How paragraphs stand, in dots of the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ruler {
    pub(crate) bits: u16,
    pub(crate) left: i16,
    pub(crate) first: i16,
    pub(crate) right: i16,
    /// Tab stops: where, and which kind.
    pub(crate) tabs: Vec<(i16, u16)>,
}

impl<'a> Text<'a> {
    /// Takes a text from its place in the file. Returns whether it is whole.
    fn take(
        &mut self,
        data: &'a [u8],
        at: &mut usize,
        count: usize,
        budget: &mut Budget,
    ) -> Result<bool, Error> {
        let Some(entries) = data.get(*at..*at + ENTRY * count) else { return Ok(false) };
        *at += entries.len();
        budget.memory(count * size_of::<Entry>())?;
        self.entries.extend(entries.as_chunks::<ENTRY>().0.iter().map(|entry| Entry {
            block: word(entry, 0),
            offset: word(entry, 2),
            is_break: word(entry, 4) & 1 != 0,
            ruler: word(entry, 6),
        }));
        // Nothing says how many rulers there are, but the paragraphs that have them.
        let rulers =
            self.entries.iter().filter(|entry| !entry.is_break).map(|entry| usize::from(entry.ruler) + 1);
        let len = RULER * rulers.max().unwrap_or(0);
        let Some(rulers) = data.get(*at..*at + len) else { return Ok(false) };
        *at += len;
        budget.memory(len)?;
        self.rulers.extend(rulers.as_chunks::<RULER>().0.iter().map(|ruler| Ruler::of(ruler)));
        let blocks = self.entries.iter().map(|entry| usize::from(entry.block) + 1).max().unwrap_or(0);
        for _ in 0..blocks {
            let Some(head) = data.get(*at..*at + 4) else { return Ok(false) };
            let len = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
            *at += 4;
            let Some(block) = data.get(*at..at.saturating_add(len)) else { return Ok(false) };
            budget.memory(size_of::<(usize, &[u8])>())?;
            self.blocks.push((*at, block));
            *at += len;
        }
        Ok(true)
    }

    /// The bytes of a paragraph with all that is behind it in its block, and where they are.
    pub(crate) fn paragraph(&self, entry: &Entry) -> Option<(usize, &'a [u8])> {
        let (place, block) = self.blocks.get(usize::from(entry.block))?;
        let offset = usize::from(entry.offset);
        block.get(offset..).filter(|data| data.len() > PARAGRAPH).map(|data| (place + offset, data))
    }
}

/// How long the header of a paragraph is: the font, the style, the size and the colour of its first letter, and two bytes of nothing.
pub(crate) const PARAGRAPH: usize = 7;

impl Ruler {
    fn of(data: &[u8]) -> Ruler {
        let place = |at: usize| word(data, at) as i16;
        let count = usize::from(word(data, 10)).min(TABS);
        Ruler {
            bits: word(data, 2),
            left: place(4),
            first: place(6),
            right: place(8),
            tabs: (0..count).map(|tab| (place(12 + 4 * tab), word(data, 14 + 4 * tab))).collect(),
        }
    }
}

/// Two bytes as a number, the lower one first; 0 if they are not there.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(<[u8]>::first_chunk).map_or(0, |bytes| u16::from_le_bytes(*bytes))
}
