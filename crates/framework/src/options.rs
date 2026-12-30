//! How a frame is printed.

use docmeleon_core::{Budget, Error};

use crate::file::Block;
use crate::frame::{Frames, Link};

/// What a list of options says of the paper, in lines and in letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Paper {
    pub(crate) top: Option<u16>,
    pub(crate) left: Option<u16>,
    pub(crate) width: Option<u16>,
    pub(crate) bottom: Option<u16>,
    pub(crate) lines: Option<u16>,
    pub(crate) header: Option<u16>,
    pub(crate) footer: Option<u16>,
    /// The letters are narrow.
    pub(crate) is_narrow: bool,
}

/// The options of a frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct Options<'a> {
    pub(crate) paper: Paper,
    /// The parts of the header and of the footer: left, in the middle and right.
    pub(crate) bands: [[Option<Block<'a>>; 3]; 2],
    /// It begins on a new page.
    pub(crate) is_on_new_page: bool,
    /// How many codes for the printer there are, or names of its letters.
    pub(crate) codes: usize,
    /// Whether it says something that is not known.
    pub(crate) has_more: bool,
}

impl<'a> Options<'a> {
    pub(crate) fn of(
        frame: &Block<'_>,
        frames: &Frames<'a>,
        budget: &mut Budget,
    ) -> Result<Options<'a>, Error> {
        let mut options = Options::default();
        let Some(list) = frames.linked(frame, Link::Options) else { return Ok(options) };
        let mut numbers = frames.numbers(&list);
        budget.work(numbers.len())?;
        let paper = &mut options.paper;
        while let (Some(key), Some(value)) = (numbers.next(), numbers.next()) {
            let text = || frames.get(value).filter(|block| !frames.text(block).is_empty());
            match key {
                0 => paper.top = Some(value),
                2 => paper.left = Some(value),
                4 => paper.width = Some(value),
                6 => paper.bottom = Some(value),
                8 => paper.lines = Some(value),
                10 => paper.header = Some(value),
                12 => paper.footer = Some(value),
                14 | 16 | 18 => options.bands[0][usize::from(key - 14) / 2] = text(),
                20 | 22 | 24 => options.bands[1][usize::from(key - 20) / 2] = text(),
                40 => paper.is_narrow = value != 0,
                52 => options.is_on_new_page = value != 0,
                56 | 58 | 60 => options.codes += usize::from(text().is_some()),
                _ => options.has_more |= value != 0,
            }
        }
        Ok(options)
    }

    /// Whether it says something of the pages.
    pub(crate) fn has_pages(&self) -> bool {
        self.paper != Paper::default() || self.has_bands()
    }

    pub(crate) fn has_bands(&self) -> bool {
        self.bands.as_flattened().iter().any(Option::is_some)
    }
}
