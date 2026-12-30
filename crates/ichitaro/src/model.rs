//! What both formats say, before a document is made of it: lines of pieces that stand at columns.

use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Losses, Place, What};
use docmeleon_text::{Alignment, Border, CharProps, Info, Page, PictureKind};

/// A column: a quarter of the room of a full letter, the smallest that both formats know.
pub(crate) type Column = u32;
/// How many columns a letter of half the width takes.
pub(crate) const HALF: Column = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Thing {
    Text(String),
    Tab,
    /// Rules that go up and down from the middle of a sign.
    Upright(Option<Border>, Option<Border>),
    /// A rule over the whole width, through the middle of the line of text.
    Across(Border),
    /// The same, but below the text.
    Below(Border),
    /// A place on the web or in a file, and the text for it.
    Link(String, String),
    /// The note with this number.
    Note(u32),
    /// The number of the page.
    PageNumber,
}

impl Thing {
    pub(crate) fn is_rule(&self) -> bool {
        matches!(self, Thing::Upright(..) | Thing::Across(_) | Thing::Below(_))
    }
}

/// Something on a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    pub(crate) at: Column,
    pub(crate) width: Column,
    /// Its place in [`Book::looks`].
    pub(crate) look: usize,
    pub(crate) thing: Thing,
}

/// What ends with a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum End {
    #[default]
    Paragraph,
    Page,
    /// A note.
    Note,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) alignment: Option<Alignment>,
    /// Where its first line starts, and where the others do.
    pub(crate) indents: Option<(Column, Column)>,
    /// How far it is to the next line, if it says so.
    pub(crate) pitch: Option<Length>,
    pub(crate) end: End,
}

/// All that a file has.
#[derive(Debug)]
pub(crate) struct Book {
    pub(crate) info: Info,
    pub(crate) page: Page,
    pub(crate) first_page: Option<u32>,
    pub(crate) font: Option<Arc<str>>,
    pub(crate) size: Length,
    /// From line to line.
    pub(crate) pitch: Length,
    /// How wide a column is.
    pub(crate) column: Length,
    pub(crate) looks: Vec<CharProps>,
    pub(crate) lines: Vec<Line>,
    pub(crate) header: Vec<Line>,
    /// Notes by their numbers.
    pub(crate) notes: Vec<(u32, Vec<Line>)>,
    /// The texts of frames.
    pub(crate) frames: Vec<Vec<Line>>,
    /// Pictures, with their sizes.
    pub(crate) pictures: Vec<(PictureKind, Vec<u8>, Option<[Length; 2]>)>,
    pub(crate) losses: Losses,
}

/// Puts pieces on lines.
#[derive(Debug, Default)]
pub(crate) struct Writer {
    pub(crate) lines: Vec<Line>,
    line: Line,
    at: Column,
}

impl Writer {
    /// Where the next piece comes.
    pub(crate) fn at(&self) -> Column {
        self.at
    }

    /// Goes on at another place in the line.
    pub(crate) fn go(&mut self, at: Column) {
        self.at = at;
    }

    pub(crate) fn line(&mut self) -> &mut Line {
        &mut self.line
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.line.pieces.is_empty()
    }

    pub(crate) fn text(
        &mut self,
        text: &str,
        width: Column,
        look: usize,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        budget.memory(text.len())?;
        let at = self.at;
        self.at = at.saturating_add(width);
        if let Some(Piece { at: start, width: own, look: before, thing: Thing::Text(written) }) =
            self.line.pieces.last_mut()
            && *before == look
            && start.saturating_add(*own) == at
        {
            written.push_str(text);
            *own = own.saturating_add(width);
            return Ok(());
        }
        budget.memory(size_of::<Piece>())?;
        self.line.pieces.push(Piece { at, width, look, thing: Thing::Text(text.to_owned()) });
        Ok(())
    }

    pub(crate) fn thing(
        &mut self,
        thing: Thing,
        width: Column,
        look: usize,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        budget.memory(size_of::<Piece>())?;
        self.line.pieces.push(Piece { at: self.at, width, look, thing });
        self.at = self.at.saturating_add(width);
        Ok(())
    }

    /// A rule from one column to another.
    pub(crate) fn across(
        &mut self,
        from: Column,
        to: Column,
        rule: impl Fn(Border) -> Thing,
        border: Border,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        let thing = rule(border);
        if let Some(last) = self.line.pieces.last_mut()
            && last.thing == thing
            && last.at.saturating_add(last.width) == from
        {
            last.width = to.saturating_sub(last.at);
            return Ok(());
        }
        budget.memory(size_of::<Piece>())?;
        self.line.pieces.push(Piece { at: from, width: to.saturating_sub(from), look: 0, thing });
        Ok(())
    }

    /// Ends the line.
    pub(crate) fn end(&mut self, end: End, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(size_of::<Line>())?;
        let mut line = std::mem::take(&mut self.line);
        line.end = end;
        self.lines.push(line);
        self.at = 0;
        Ok(())
    }

    /// All lines. What stands behind the last end is a line too.
    pub(crate) fn finish(mut self, budget: &mut Budget) -> Result<Vec<Line>, Error> {
        if !self.is_empty() {
            self.end(End::Paragraph, budget)?;
        }
        Ok(self.lines)
    }
}

/// Counts what is lost while a file is read.
#[derive(Debug, Default)]
pub(crate) struct Teller {
    pub(crate) losses: Losses,
}

impl Teller {
    pub(crate) fn lose(&mut self, what: What, how: How, at: usize) {
        self.losses.add(what, how, Place::Byte(at as u64));
    }
}
