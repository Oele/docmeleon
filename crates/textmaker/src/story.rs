//! Stories, which are lists of paragraphs, and the frames that stand in them and on the pages. A frame can have a story, and the cells
//! of a table have one each. Nothing says how long these are, so that all of it is read from the start on.

use docmeleon_core::{Budget, Error};

use crate::bytes::{long, nth, size, word, words};
use crate::file::Version;
use crate::letters::Text;

/// A list of paragraphs: the text of the document, of a frame or of a cell.
#[derive(Clone, Debug, Default)]
pub(crate) struct Story<'a> {
    pub(crate) paragraphs: Vec<Raw<'a>>,
    /// The first paragraph of each page after the first, when the file was saved. Only the text of the document has these.
    pub(crate) pages: Vec<usize>,
}

/// A paragraph as the file has it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Raw<'a> {
    pub(crate) place: usize,
    pub(crate) flags: u16,
    /// The numbers of its format and of its section.
    pub(crate) format: u16,
    pub(crate) section: u16,
    pub(crate) text: Text,
    /// What stands at the codes for that.
    pub(crate) frames: Vec<Frame<'a>>,
}

/// In the flags of a paragraph: it holds a table, and there are frames at its codes.
const HAS_TABLE: u16 = 1;
const HAS_FRAMES: u16 = 2;

/// Something that is not text.
#[derive(Clone, Debug)]
pub(crate) struct Frame<'a> {
    pub(crate) place: usize,
    pub(crate) flags: u16,
    /// Its left edge, its top, its width and its height.
    pub(crate) sides: [u32; 4],
    pub(crate) what: What<'a>,
}

#[derive(Clone, Debug)]
pub(crate) enum What<'a> {
    Text(Story<'a>),
    Table(Grid<'a>),
    /// The file of a picture.
    Picture(&'a [u8]),
    /// Frames that belong together.
    Group(Vec<Frame<'a>>),
    /// A line or a box.
    Drawn,
    /// A box to tick, with the letters beside it.
    Tick(Vec<u16>),
    /// Words to choose one from, each with a nought behind it.
    Choices(&'a [u8]),
}

impl What<'_> {
    /// Whether it can stand in a line of text.
    pub(crate) fn is_in_line(&self) -> bool {
        matches!(self, What::Picture(_) | What::Tick(_) | What::Choices(_))
    }
}

/// A table.
#[derive(Clone, Debug, Default)]
pub(crate) struct Grid<'a> {
    /// In the first version the lines are here and not at the cells: four around the table, and those within.
    pub(crate) lines: &'a [u8],
    pub(crate) rows: Vec<GridRow<'a>>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GridRow<'a> {
    /// How high it is at least.
    pub(crate) height: u16,
    pub(crate) cells: Vec<GridCell<'a>>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GridCell<'a> {
    /// The number of its lines and its shade.
    pub(crate) look: u16,
    pub(crate) left: u16,
    pub(crate) width: u16,
    /// At the left, above, at the right and below.
    pub(crate) padding: [u16; 4],
    /// None if it is one with the cell above it.
    pub(crate) story: Option<Story<'a>>,
}

/// Kinds of frames.
const TEXT: u16 = 1;
const TABLE: u16 = 2;
const PICTURE: u16 = 3;
const LINE: u16 = 4;
const BOX: u16 = 5;
const GROUP: u16 = 7;
const RULE: u16 = 9;
const TICK: u16 = 10;
const CHOICES: u16 = 11;

/// How many bytes a frame has before what is in it, by the version; 0 if that was never seen. The three last versions have the same.
const HEADS: [(u16, [usize; 5]); 9] = [
    (TEXT, [66, 107, 119, 157, 209]),
    (TABLE, [24, 27, 27, 65, 117]),
    (PICTURE, [84, 99, 115, 153, 0]),
    (LINE, [18, 21, 23, 61, 0]),
    (BOX, [38, 51, 51, 89, 0]),
    (GROUP, [0, 37, 37, 75, 0]),
    (RULE, [0, 37, 37, 75, 127]),
    (TICK, [0, 0, 0, 0, 121]),
    (CHOICES, [0, 31, 31, 69, 0]),
];
/// Where the head of a picture says how long it is.
const PICTURE_SIZE: [usize; 5] = [80, 85, 99, 137, 0];

/// Reads what comes after each other from a place in the file on.
#[derive(Debug)]
pub(crate) struct Stories<'a> {
    data: &'a [u8],
    at: usize,
    version: Version,
    /// Something was not as it has to be, and where the next thing begins is not known.
    is_lost: bool,
    /// Where this was, if it was.
    pub(crate) damage: Option<usize>,
    /// The bytes that were read and not paid for.
    steps: usize,
}

impl<'a> Stories<'a> {
    pub(crate) fn new(data: &'a [u8], at: usize, version: Version) -> Stories<'a> {
        Stories { data, at, version, is_lost: false, damage: None, steps: 0 }
    }

    /// Whether nothing more can be read.
    pub(crate) fn is_lost(&self) -> bool {
        self.is_lost
    }

    pub(crate) fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let bytes = self.data.get(self.at..).and_then(|rest| rest.get(..len));
        if bytes.is_none() {
            self.lose();
        }
        self.at += bytes?.len();
        self.steps += len;
        bytes
    }

    fn lose(&mut self) {
        self.is_lost = true;
        self.damage.get_or_insert(self.at);
    }

    fn pay(&mut self, budget: &mut Budget) -> Result<(), Error> {
        budget.work(std::mem::take(&mut self.steps))
    }

    /// A list of paragraphs, as far as it can be read.
    pub(crate) fn story(
        &mut self,
        is_main: bool,
        depth: usize,
        budget: &mut Budget,
    ) -> Result<Story<'a>, Error> {
        budget.depth(depth)?;
        let mut story = Story::default();
        let is_first = self.version == Version::First;
        let Some(head) = self.take(if is_first { 6 } else { 16 }) else { return Ok(story) };
        let (count, pages) = (nth(head, 0), nth(head, 1));
        // Where the pages begin, and for the main text a list of where each paragraph does.
        let end = (!is_first).then(|| (size(head, 6), size(head, 10)));
        for number in 0..usize::from(count) {
            budget.memory(size_of::<Raw<'_>>())?;
            if let Some(paragraph) = self.paragraph(depth, budget)? {
                story.paragraphs.push(paragraph);
            }
            self.pay(budget)?;
            if !self.is_lost {
                continue;
            }
            // Only here a paragraph after damage can be found.
            let next = end.filter(|_| is_main && number + 1 < count.into());
            let next = next.map(|(end, list)| (end, size(self.data, list.saturating_add(4 * (number + 1)))));
            match next.filter(|&(end, next)| next < end && next < self.data.len()) {
                Some((_, next)) => (self.at, self.is_lost) = (next, false),
                None => break,
            }
        }
        if let Some((end, _)) = end
            && end != self.at
        {
            self.lose();
            if end > self.at && end <= self.data.len() {
                (self.at, self.is_lost) = (end, false);
            }
        }
        if self.is_lost {
            return Ok(story);
        }
        budget.memory(size_of::<usize>() * usize::from(pages))?;
        for page in 0..pages {
            let len = match self.version {
                Version::First => 28,
                version if version.is_wide() => 42,
                _ => 30,
            };
            let Some(record) = self.take(len) else { break };
            if page > 0 {
                let first = if self.version.is_wide() { size(record, 0) } else { nth(record, 0).into() };
                story.pages.push(first);
            }
        }
        if is_main && !is_first {
            self.take(4 * usize::from(count));
        }
        self.pay(budget)?;
        Ok(story)
    }

    fn paragraph(&mut self, depth: usize, budget: &mut Budget) -> Result<Option<Raw<'a>>, Error> {
        let place = self.at;
        let len = match self.version {
            Version::First => 12,
            Version::Second | Version::Third | Version::Fourth => 14,
            Version::Fifth | Version::Sixth => 16,
            Version::Seventh => 20,
        };
        let Some(head) = self.take(len) else { return Ok(None) };
        let mut paragraph = Raw { place, flags: nth(head, 0), ..Raw::default() };
        let is_wide = self.version.is_wide();
        let (len, lines, count);
        if self.version == Version::Seventh {
            (len, lines, count) = (size(head, 2).saturating_mul(2), 0, size(head, 14));
            (paragraph.format, paragraph.section) = (word(head, 6), word(head, 8));
        } else {
            len = usize::from(nth(head, 1)) * if is_wide { 2 } else { 1 };
            (lines, count) = (nth(head, 2), nth(head, 7).into());
            (paragraph.format, paragraph.section) = (nth(head, 3), nth(head, 4));
        }
        let Some(bytes) = self.take(len) else { return Ok(Some(paragraph)) };
        budget.memory(2 * len)?;
        paragraph.text = if is_wide {
            Text::wide(bytes, count, self.version < Version::Seventh)
        } else {
            Text::narrow(bytes)
        };
        if paragraph.text.is_damaged {
            self.damage.get_or_insert(place);
        }
        // How the lines were on the page when the file was saved. Nothing of them is used.
        let lines = 28 * usize::from(lines);
        if self.version == Version::First && self.take(lines).is_none() {
            return Ok(Some(paragraph));
        }
        let frames = match paragraph.flags {
            flags if is_wide && flags & HAS_TABLE != 0 => 1,
            flags if flags & (HAS_TABLE | HAS_FRAMES) != 0 => paragraph.text.objects(),
            _ => 0,
        };
        for _ in 0..frames {
            let Some(frame) = self.frame(depth + 1, budget)? else { break };
            let is_table = matches!(frame.what, What::Table(_));
            paragraph.frames.push(frame);
            // A table has a code for each of its rows or cells.
            if is_table || self.is_lost {
                break;
            }
        }
        if self.version != Version::First && !self.is_lost {
            self.take(lines);
        }
        Ok(Some(paragraph))
    }

    /// A frame, as far as it can be read.
    pub(crate) fn frame(&mut self, depth: usize, budget: &mut Budget) -> Result<Option<Frame<'a>>, Error> {
        budget.depth(depth)?;
        budget.memory(size_of::<Frame<'_>>())?;
        self.pay(budget)?;
        let place = self.at;
        // There is a byte before it that says nothing.
        let from = usize::from(self.version != Version::First);
        let rest = self.data.get(place..).unwrap_or_default();
        let kind = word(rest, from);
        let version = (self.version as usize).min(4);
        let head = HEADS.iter().find(|head| head.0 == kind).map_or(0, |head| head.1[version]);
        if head == 0 {
            self.lose();
            return Ok(None);
        }
        let Some(head) = self.take(head) else { return Ok(None) };
        let is_long = self.version.is_wide() && kind != TEXT;
        let side = |n| if is_long { long(head, from + 4 + 4 * n) } else { nth(&head[from + 4..], n).into() };
        let what = match kind {
            TEXT => What::Text(self.story(false, depth, budget)?),
            TABLE => What::Table(self.grid(depth, budget)?),
            PICTURE => {
                let len = size(head, PICTURE_SIZE[version]);
                let Some(picture) = self.take(len) else { return Ok(None) };
                What::Picture(picture)
            }
            GROUP => {
                let mut frames = Vec::new();
                for _ in 0..word(head, head.len() - 12) {
                    let Some(frame) = self.frame(depth + 1, budget)? else { break };
                    frames.push(frame);
                    if self.is_lost {
                        break;
                    }
                }
                What::Group(frames)
            }
            TICK => {
                let len = self.take(2).map_or(0, |len| 2 * usize::from(word(len, 0)));
                budget.memory(len)?;
                What::Tick(words(self.take(len).unwrap_or_default()).collect())
            }
            CHOICES => {
                // How many there are, and how long all of them.
                let len = self.take(4).map_or(0, |head| word(head, 2).into());
                What::Choices(self.take(len).unwrap_or_default())
            }
            _ => What::Drawn,
        };
        Ok(Some(Frame { place, flags: word(head, from + 2), sides: [0, 1, 2, 3].map(side), what }))
    }

    fn grid(&mut self, depth: usize, budget: &mut Budget) -> Result<Grid<'a>, Error> {
        let mut grid = Grid::default();
        let is_wide = self.version.is_wide();
        let Some(head) = self.take(if is_wide { 34 } else { 4 }) else { return Ok(grid) };
        if self.version == Version::First {
            grid.lines = self.take(44).unwrap_or_default();
        }
        let len = if is_wide { 20 } else { 14 };
        let Some(rows) = self.take(len * usize::from(nth(head, 0))) else { return Ok(grid) };
        for row in rows.chunks_exact(len) {
            budget.memory(size_of::<GridRow<'_>>())?;
            grid.rows.push(GridRow { height: nth(row, if is_wide { 3 } else { 4 }), cells: Vec::new() });
            for _ in 0..nth(row, 0) {
                budget.memory(size_of::<GridCell<'_>>())?;
                let Some(record) = self.take(if is_wide { 36 } else { 18 }) else { return Ok(grid) };
                let padding = |at| [at, at + 1, at + 2, at + 3].map(|n| nth(record, n));
                let (mut cell, has_story);
                if is_wide {
                    let (left, width) = (nth(record, 10), nth(record, 11));
                    cell = GridCell { look: nth(record, 0), left, width, padding: padding(1), story: None };
                    has_story = nth(record, 7) != 0;
                } else {
                    let (left, width) = (nth(record, 2), nth(record, 3));
                    cell = GridCell { look: nth(record, 1), left, width, padding: padding(5), story: None };
                    has_story = nth(record, 0) & 1 != 0;
                }
                if has_story {
                    cell.story = Some(self.story(false, depth + 1, budget)?);
                }
                if let Some(row) = grid.rows.last_mut() {
                    row.cells.push(cell);
                }
                if self.is_lost {
                    return Ok(grid);
                }
            }
        }
        Ok(grid)
    }
}
