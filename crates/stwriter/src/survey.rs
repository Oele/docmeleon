//! What has to be known of the whole of a text before its first paragraph is made.

use std::cmp::Reverse;
use std::collections::HashMap;

use docmeleon_core::{Budget, Error, Length};

use crate::file::{Code, Setting, codes};
use crate::settings::{EDGE, Edges, PAPER, Pitch, Settings, Usual};

pub(crate) struct Survey {
    /// What the text begins with.
    pub(crate) start: Settings,
    pub(crate) usual: Usual,
}

/// A line that is being gone through.
#[derive(Default)]
struct Line {
    /// How many letters wide it is so far.
    letters: usize,
    /// What it began with, if anything is in it.
    settings: Option<Settings>,
    /// Whether there is anything but blanks in it.
    has_text: bool,
    is_aligned: bool,
}

impl Survey {
    pub(crate) fn of(text: &[u8], budget: &mut Budget) -> Result<Survey, Error> {
        budget.work(text.len())?;
        let mut counts = Counts::default();
        let mut settings = Settings::default();
        let mut line = Line::default();
        let mut is_wide = false;
        // What the text had before a line of a header or a footer.
        let mut before_band = None;
        for (_, code) in codes(text) {
            match code {
                Code::Set(setting, number) => {
                    settings.set(setting, number);
                    let is_margin = matches!(setting, Setting::Left | Setting::Right);
                    counts.has_margins |= is_margin && before_band.is_none();
                }
                Code::Header | Code::Footer if !line.has_text => {
                    before_band = before_band.or(Some(settings));
                }
                Code::Center => line.is_aligned = true,
                Code::Wide => is_wide = !is_wide,
                Code::Letters(letters) => {
                    line.letters += letters.len() * if is_wide { 2 } else { 1 };
                    line.has_text |= letters.iter().any(|&letter| letter != b' ');
                    line.settings.get_or_insert(settings);
                }
                Code::Return | Code::Comment(_) | Code::Chain(_) => {
                    let line = std::mem::take(&mut line);
                    match before_band.take() {
                        Some(before) => settings = before,
                        None => counts.line(&line, budget)?,
                    }
                }
                _ => {}
            }
        }
        if before_band.is_none() {
            counts.line(&line, budget)?;
        }
        Ok(counts.end())
    }
}

/// Of all lines with letters in them.
#[derive(Default)]
struct Counts {
    /// How many letters there are between edges, and which of these were the first.
    edges: HashMap<(i32, i32, Pitch), (usize, Reverse<usize>)>,
    /// How many lines are so high.
    spacings: HashMap<i32, usize>,
    /// Where the first text in two columns begins and ends.
    columns: Option<Edges>,
    longest: usize,
    /// How far lines go to the right, and how far their letters do.
    farthest: Length,
    farthest_letter: Length,
    has_margins: bool,
}

impl Counts {
    fn line(&mut self, line: &Line, budget: &mut Budget) -> Result<(), Error> {
        let Some(settings) = line.settings.filter(|_| line.letters > 0) else { return Ok(()) };
        self.longest = self.longest.max(line.letters);
        *self.spacings.entry(settings.spacing).or_default() += 1;
        let key = (settings.left, settings.right(), settings.pitch());
        if !self.edges.contains_key(&key) {
            budget.memory(4 * size_of::<(i32, i32, Pitch, usize, usize)>())?;
        }
        let order = Reverse(self.edges.len());
        self.edges.entry(key).or_insert((0, order)).0 += line.letters;
        let edges = settings.edges(true);
        let right = edges.right;
        let has_columns = settings.sheet().columns.is_some();
        if has_columns {
            self.columns.get_or_insert(edges);
        }
        self.farthest = self.farthest.max(right);
        let is_full = line.is_aligned || has_columns;
        let own = if is_full {
            right
        } else {
            let letters = i32::try_from(line.letters).unwrap_or(i32::MAX).min(settings.width());
            settings.pitch().letters(settings.left + letters)
        };
        self.farthest_letter = self.farthest_letter.max(own);
        Ok(())
    }

    fn end(self) -> Survey {
        /// How many letters a line of the screen has, and the paper.
        const SCREEN: usize = 80;
        const ACROSS: i32 = 85;
        let mut start = Settings::default();
        let spacing = self.spacings.into_iter().max_by_key(|&(spacing, count)| (count, Reverse(spacing)));
        let spacing = spacing.map_or(start.spacing, |(spacing, _)| spacing);
        // A text that never says where lines end, and of which the lines fill the screen: somebody ended them there.
        let longest = i32::try_from(self.longest).unwrap_or(i32::MAX);
        if !self.has_margins && longest > start.width() && self.longest <= SCREEN {
            start.left = ((ACROSS - longest) / 2).min(start.left);
            start.right = start.left + longest;
            let usual = Usual {
                edges: start.edges(true),
                pitch: start.pitch(),
                spacing,
                widest: start.edges(true).right,
            };
            return Survey { start, usual };
        }
        let most = self.edges.into_iter().max_by_key(|&(_, count)| count);
        let (left, right, pitch) = most.map_or((start.left, start.right, start.pitch()), |(edges, _)| edges);
        let mut usual = start;
        (usual.left, usual.right) = (left, right);
        // Text above columns stands on the same page: what is between them is one page then.
        let Edges { left, right } = self.columns.unwrap_or(usual.edges_at(pitch));
        // Lines that end beyond the paper only say that they are not to be broken off.
        let widest = if self.farthest + EDGE <= PAPER { self.farthest } else { self.farthest_letter };
        let edges = Edges { left, right: right.min(widest).max(left) };
        Survey { start, usual: Usual { edges, pitch, spacing, widest } }
    }
}
