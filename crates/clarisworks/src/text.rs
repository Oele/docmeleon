//! A text: its characters, and lists that say from which one on something holds.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

use crate::bytes::{Items, long, sized, word};
use crate::file::Version;
use crate::looks::Look;

/// A text of a document: the main one, a header, a note, or that of a frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text<'a> {
    /// Its characters, each in the letters of its font, with a 0 at the end. Those below 32 are signs for the program.
    pub text: Cow<'a, [u8]>,
    /// Which ruler or style paragraphs have.
    pub runs: Vec<Run>,
    /// How characters look, from which one on.
    pub looks: Vec<(u32, Look)>,
    /// What stands at some of the signs.
    pub tokens: Vec<Token>,
    /// The columns on its pages, as the program last had them.
    pub columns: Vec<Column>,
    /// The sections, since version 4.
    pub sections: Vec<SectionLook>,
}

/// From where on paragraphs look so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Run {
    /// The first character.
    pub from: u32,
    /// Which ruler, or since version 4 which of [`Styles::places`](crate::Styles::places).
    pub ruler: u16,
    /// The level in the higher byte, and what is before the paragraph in the five highest bits of the lower.
    pub label: u16,
}

/// What stands at a sign.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Token {
    /// Which character.
    pub at: u32,
    /// 0 a note, 1 a frame, 2 a number.
    pub kind: u16,
    /// The data set with the note or the frame. The higher half of it is what a number counts.
    pub set: u32,
    /// The form of a number.
    pub form: u16,
}

/// A column on a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Column {
    /// The first character.
    pub from: u32,
    /// How wide it is, in points.
    pub width: u16,
    /// How high it is.
    pub height: u16,
    /// How many lines are in it.
    pub lines: u16,
    /// How high those are together.
    pub used: u16,
}

/// A section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SectionLook {
    /// The first character.
    pub from: u32,
    /// How many columns there are.
    pub columns: u16,
    /// How wide each is.
    pub widths: [u16; 9],
    /// The room after each.
    pub gaps: [u16; 9],
    /// Where it starts: 0 where the last one ends, 1 on a new page, 2 on a left one, 3 on a right one.
    pub start: u16,
    /// The number of its first page.
    pub first_page: u16,
    /// The first page has no header and footer.
    pub title_page: bool,
    /// The pages are counted on from the section before.
    pub goes_on: bool,
    /// The data sets with the header of right and left pages, and the footer of those. 0 is none.
    pub bands: [u32; 4],
}

/// Takes columns: how many, the widths, and the gaps.
pub(crate) fn columns(data: &[u8], widths: usize, gaps: usize) -> Option<(u16, [u16; 9], [u16; 9])> {
    let mut of = [[0; 9]; 2];
    for (all, from) in of.iter_mut().zip([widths, gaps]) {
        for (k, one) in all.iter_mut().enumerate() {
            *one = word(data, from + 2 * k)?;
        }
    }
    Some((word(data, 0)?, of[0], of[1]))
}

impl SectionLook {
    fn of(item: &[u8]) -> Option<SectionLook> {
        let (columns, widths, gaps) = columns(item.get(12..)?, 2, 22)?;
        let [right, left, right_foot, left_foot] = [62, 66, 70, 74].map(|at| long(item, at));
        Some(SectionLook {
            from: long(item, 0)?,
            columns,
            widths,
            gaps,
            start: word(item, 52)?,
            first_page: word(item, 54)?,
            title_page: item[57] & 1 != 0,
            goes_on: item[58] != 0,
            bands: [right?, left?, right_foot?, left_foot?],
        })
    }
}

/// How long the items of a text's lists are, and where the columns are in its head.
struct Sizes {
    run: usize,
    look: usize,
    token: usize,
    head: usize,
    column: usize,
}

impl Sizes {
    fn of(version: Version) -> Sizes {
        let [run, look, token, head, column] = match version {
            Version::One => [6, 10, 32, 48, 24],
            Version::Two => [8, 10, 32, 54, 28],
            Version::Four | Version::Five => [8, 12, 32, 54, 30],
            Version::Six => [8, 18, 36, 54, 30],
        };
        Sizes { run, look, token, head, column }
    }
}

/// The entry of a piece of the text in the list that is before them.
const ENTRY: usize = 10;

impl<'a> Text<'a> {
    /// Takes the lists after the head of a data set, and says where the next one is. The last thing is whether all of it was there.
    pub(crate) fn of(
        data: &'a [u8],
        head: &[u8],
        mut at: usize,
        version: Version,
        budget: &mut Budget,
    ) -> Result<(Text<'a>, usize, bool), Error> {
        let sizes = Sizes::of(version);
        let mut text = Text::default();
        let mut lists: [&[u8]; 4] = [&[]; 4];
        for list in &mut lists {
            let Some((bytes, next)) = sized(data, at) else { return Ok((text, at, false)) };
            (*list, at) = (bytes, next);
        }
        let [runs, looks, tokens, entries] = lists;
        budget.work(lists.iter().map(|list| list.len() / 4).sum())?;
        budget.memory(runs.len() / sizes.run * size_of::<Run>())?;
        text.runs.extend(runs.chunks_exact(sizes.run).filter_map(|item| {
            // The first version has no labels.
            Some(Run { from: long(item, 0)?, ruler: word(item, 4)?, label: word(item, 6).unwrap_or(0) })
        }));
        budget.memory(looks.len() / sizes.look * size_of::<(u32, Look)>())?;
        let looks = looks.chunks_exact(sizes.look);
        text.looks.extend(looks.filter_map(|item| Some((long(item, 0)?, Look::of(&item[4..])?))));
        budget.memory(tokens.len() / sizes.token * size_of::<Token>())?;
        text.tokens.extend(tokens.chunks_exact(sizes.token).filter_map(|item| {
            Some(Token {
                at: long(item, 0)?,
                kind: word(item, 4)?,
                set: long(item, 6)?,
                form: word(item, 8)?,
            })
        }));
        let columns = head.get(sizes.head..).unwrap_or_default().chunks_exact(sizes.column);
        let columns = columns.take(word(head, 0).unwrap_or(0).into());
        budget.memory(columns.len() * size_of::<Column>())?;
        text.columns.extend(columns.filter_map(|item| {
            let [width, height, lines, used] = [4, 6, 12, 14].map(|at| word(item, at).unwrap_or(0));
            Some(Column { from: long(item, 0)?, width, height, lines, used })
        }));
        // The text is in pieces, which have nothing to do with how it looks.
        budget.work(entries.len() / ENTRY)?;
        let mut is_whole = true;
        for (number, entry) in entries.as_chunks::<ENTRY>().0.iter().enumerate() {
            let Some((piece, next)) = sized(data, at) else {
                is_whole = false;
                break;
            };
            at = next;
            // There is room for more than is in it.
            let len = usize::from(word(entry, 4).unwrap_or(0));
            is_whole &= len <= piece.len();
            let piece = &piece[..len.min(piece.len())];
            if number == 0 {
                text.text = Cow::Borrowed(piece);
            } else {
                budget.memory(if number == 1 { text.text.len() } else { 0 } + piece.len())?;
                text.text.to_mut().extend(piece);
            }
        }
        // The first version has nothing after them, and the second an empty list.
        if is_whole && version != Version::One {
            match sized(data, at) {
                Some((list, next)) => {
                    at = next;
                    let sections = Items::of(list).unwrap_or_default();
                    budget.memory(sections.iter().count() * size_of::<SectionLook>())?;
                    if sections.size() >= SECTION {
                        text.sections.extend(sections.iter().filter_map(SectionLook::of));
                    }
                }
                None => is_whole = false,
            }
        }
        Ok((text, at, is_whole))
    }
}

/// How long the item of a section is.
const SECTION: usize = 78;
