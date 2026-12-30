//! What a program works out in the text: numbers of pages, chapters and figures, dates and the like.

use docmeleon_text::NumberKind;

use crate::zones::{Record, pascal};

/// The numbers of these series are those of pages.
pub(crate) const PAGE: u8 = 14;
pub(crate) const PAGES: u8 = 15;
/// Each of these series is within the one before it: chapters, sections, parts of these and parts of those.
const WITHIN: usize = 4;

/// Something that the program works out, where one of its signs is in the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Variable {
    /// Which series of numbers it is of: 1 to 4 are chapters and what is in them, 5 tables, 6 equations, 7 figures, 14 the number of
    /// the page and 15 how many there are. 0 if it is no number.
    pub series: u8,
    /// What the number looks like.
    pub kind: NumberKind,
    /// The text before it.
    pub prefix: Vec<u8>,
    /// What stands there: codes below 16 are the number of a series, others are letters. Empty if it is only its own number.
    pub pattern: Vec<u8>,
    /// The form of a date: 0 is short, 1 has the names of the day and the month, 2 has both in short; 0x80 leaves the day out.
    pub form: u16,
}

/// What the numbers with a code look like. Of 1 and 3 no example is known.
pub(crate) fn kind(code: u32) -> NumberKind {
    match code {
        1 => NumberKind::LowerRoman,
        2 => NumberKind::UpperRoman,
        3 => NumberKind::UpperLetter,
        4 => NumberKind::LowerLetter,
        _ => NumberKind::Decimal,
    }
}

impl Variable {
    pub(crate) fn new(record: &Record<'_>) -> Variable {
        // The others are names and notes, for which the sign says enough.
        let (is_number, is_date) = (matches!(record.number, 1 | 2), record.number == 5);
        let series = record.number(9).filter(|_| is_number);
        Variable {
            series: series.and_then(|series| u8::try_from(series).ok()).unwrap_or(0),
            kind: kind(record.number(5).unwrap_or(0)),
            prefix: record.text(2).to_vec(),
            pattern: record.value(10).map(pascal).unwrap_or_default().to_vec(),
            form: record.number(4).filter(|_| is_date).map_or(0, |form| form as u16),
        }
    }
}

/// How far each series has counted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counts([u32; 16]);

impl Counts {
    /// Counts one more of a series; what is within it begins again.
    pub(crate) fn count(&mut self, series: u8) {
        let at = usize::from(series);
        if let Some(count) = self.0.get_mut(at) {
            *count = count.saturating_add(1);
        }
        if (1..=WITHIN).contains(&at) {
            self.0[at + 1..=WITHIN].fill(0);
        }
    }

    /// The number of a series now.
    pub(crate) fn now(&self, series: u8) -> u32 {
        self.0.get(usize::from(series)).copied().unwrap_or(0).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_within_begins_again() {
        let mut counts = Counts::default();
        for series in [1, 2, 3, 3, 7, 2, 3, 1, 7, 2] {
            counts.count(series);
        }
        assert_eq!([1, 2, 3, 7, 200].map(|series| counts.now(series)), [2, 1, 1, 2, 1]);
    }
}
