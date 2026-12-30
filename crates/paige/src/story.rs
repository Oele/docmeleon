//! One text of a file, with all that belongs to it.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error};

use crate::file::{BEGIN, END, File, Record, Value};
use crate::looks::{FontName, Format, Look, formats, looks};

/// What a record has, by its key.
const DOCUMENT: u16 = 0;
const TEXT: u16 = 2;
const LOOK_RUNS: u16 = 4;
const FORMAT_RUNS: u16 = 5;
const LOOKS: u16 = 6;
const FORMATS: u16 = 7;
const FONTS: u16 = 8;
const OBJECT: u16 = 20;
const PRINTS: [u16; 2] = [30, 31];

/// A text of a file: the first is the document's own, and others are notes and what is on every page.
#[derive(Debug, Default)]
pub(crate) struct Story<'a> {
    /// Where it begins in the file.
    pub(crate) place: usize,
    /// The version of the engine.
    pub(crate) version: u32,
    /// Its letters are those of Windows, and not of the Macintosh.
    pub(crate) is_windows: bool,
    /// How many dots an inch has, across.
    pub(crate) dots: i64,
    /// The parts of the text, which follow each other, and where each stands in the file.
    pub(crate) parts: Vec<(usize, &'a [u8])>,
    /// Where which look and format begins, by its number.
    pub(crate) look_runs: Vec<(usize, usize)>,
    pub(crate) format_runs: Vec<(usize, usize)>,
    pub(crate) looks: Vec<Look>,
    pub(crate) formats: Vec<Format>,
    pub(crate) fonts: Vec<FontName<'a>>,
    /// Pictures and other things in the text, by the number that a look has.
    pub(crate) objects: HashMap<i64, Object<'a>>,
    /// What the system said of the paper.
    pub(crate) print: Option<&'a [u8]>,
    /// Whether something of it is missing.
    pub(crate) is_damaged: bool,
}

/// Something that stands in the text and is no text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Object<'a> {
    pub(crate) kind: i64,
    pub(crate) size: [i64; 2],
    /// What it shows, if that is a text.
    pub(crate) shown: &'a [u8],
    pub(crate) data: &'a [u8],
}

/// All texts of a file, and whether records are missing.
pub(crate) fn stories<'a>(file: &'a File<'_>, budget: &mut Budget) -> Result<(Vec<Story<'a>>, bool), Error> {
    let mut stories: Vec<Story<'a>> = Vec::new();
    let mut is_ended = false;
    let mut last = 0;
    for record in file.records() {
        budget.work(record.data.len())?;
        last = record.place + 20 + record.data.len();
        match record.key {
            BEGIN => {
                budget.memory(size_of::<Story<'_>>())?;
                stories.push(Story {
                    place: record.place,
                    version: record.element,
                    dots: 72,
                    ..Story::default()
                });
            }
            END => is_ended = true,
            _ => {
                if let Some(story) = stories.last_mut() {
                    story.take(&record, budget)?;
                }
            }
        }
    }
    // Older versions have no record at the end, but nothing or zeros behind the last one.
    let is_cut = !is_ended && stories.last().is_some_and(|story| story.look_runs.is_empty());
    Ok((stories, is_cut || last > file.len()))
}

/// Pairs of a place in the text and a number.
fn pairs(values: &[Value<'_>]) -> Vec<(usize, usize)> {
    let whole = |value: Value<'_>| usize::try_from(value.number()).unwrap_or(usize::MAX);
    values.as_chunks().0.iter().map(|&[place, number]| (whole(place), whole(number))).collect()
}

impl<'a> Story<'a> {
    fn take(&mut self, record: &Record<'a>, budget: &mut Budget) -> Result<(), Error> {
        self.is_damaged |= !record.is_whole;
        let is_of_ours = matches!(
            record.key,
            DOCUMENT | TEXT | LOOK_RUNS | FORMAT_RUNS | LOOKS | FORMATS | FONTS | OBJECT
        );
        if PRINTS.contains(&record.key) {
            self.print = Some(record.data);
        }
        if !is_of_ours {
            return Ok(());
        }
        let values = record.values(budget)?;
        let number = |at: usize| values.get(at).map_or(0, |value| value.number());
        let count = record.element as usize;
        match record.key {
            DOCUMENT => {
                self.is_windows = number(1) >> 8 & 0xff == 1;
                // Both numbers of dots are in one.
                let at = if self.version >= 0x1_0010 { 7 } else { 4 };
                self.dots = Some(number(at) & 0xffff).filter(|dots| (36..=1200).contains(dots)).unwrap_or(72);
            }
            TEXT => self.parts.extend(values.first().map(|text| (record.place, text.bytes()))),
            LOOK_RUNS => self.look_runs = pairs(&values),
            FORMAT_RUNS => self.format_runs = pairs(&values),
            LOOKS => self.looks = looks(self.version, &values, count),
            FORMATS => match formats(self.version, &values, count, budget)? {
                Some(formats) => self.formats = formats,
                None => self.is_damaged = true,
            },
            FONTS => self.fonts = FontName::all(&values),
            _ => {
                let mut bytes = values.iter().filter(|value| matches!(value, Value::Bytes(_)));
                let shown = bytes.next().map_or(&[][..], |value| value.bytes());
                let data = bytes.next_back().map_or(&[][..], |value| value.bytes());
                let object = Object { kind: number(2), size: [number(3), number(4)], shown, data };
                self.objects.insert(number(0), object);
            }
        }
        Ok(())
    }

    /// How long the text is.
    pub(crate) fn len(&self) -> usize {
        self.parts.iter().map(|part| part.1.len()).sum()
    }
}
