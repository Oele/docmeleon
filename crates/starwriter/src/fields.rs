//! Fields: what a program works out, such as the number of a page.

use docmeleon_core::How;
use docmeleon_text::FieldKind;

use crate::bytes::{Bytes, word_at};
use crate::file::Version;
use crate::letters;

/// What a field comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// A field, and what it showed last. It may be only nearly the same.
    Field { kind: FieldKind, result: String, is_near: bool },
    /// What it showed. The document has that as text.
    Text(String),
    /// A field of the user, by the place of its name.
    User(u16),
    /// The next number of those with this name, and what it showed last, if the file has that.
    Count { name: String, shown: Option<String> },
    /// It is gone, or not known.
    Lost(How),
}

impl Shown {
    fn field(kind: FieldKind, count: Option<u32>) -> Shown {
        let result = count.map(|count| count.to_string()).unwrap_or_default();
        Shown::Field { kind, result, is_near: false }
    }
}

/// How many pages, words and letters the file says there are.
pub(crate) type Counts = [Option<u32>; 3];

/// Reads what the file says of how much is in it.
pub(crate) fn counts(data: &[u8], version: Version) -> Counts {
    let mut bytes = Bytes(data);
    // Tables, pictures and objects come first.
    bytes.take(6);
    let mut number = |is_long: bool| if is_long { bytes.long() } else { bytes.word().map(u32::from) };
    let is_five = version == Version::Five;
    let pages = number(is_five);
    number(is_five);
    [pages, number(true), number(true)]
}

/// Reads a field. None if it is too short.
pub(crate) fn field<'a>(data: &'a [u8], version: Version, set: u8, counts: Counts) -> Option<Shown> {
    let mut bytes = Bytes(data);
    let text = |words: &[u8]| letters::text(set, words);
    let kind = bytes.word()?;
    let is_five = version == Version::Five;
    // How it shows what it does.
    let format = if is_five { bytes.long()? } else { bytes.word()?.into() };
    Some(match kind {
        // From a database: the place of its name, or that itself, and what it showed.
        0 if is_five => {
            bytes.take(7)?;
            Shown::Text(text(bytes.words()?))
        }
        0 => {
            /// What may stand behind it.
            const MOST: usize = 3;
            let of = |mut bytes: Bytes<'a>, is_name: bool| {
                if is_name {
                    bytes.words()?
                } else {
                    bytes.take(2)?
                };
                bytes.words().filter(|_| bytes.0.len() <= MOST)
            };
            let words = (format == 0).then_some(bytes).and_then(|bytes| of(bytes, true));
            Shown::Text(text(words.or_else(|| of(bytes, false))?))
        }
        1 => {
            if is_five {
                bytes.word()?;
            }
            Shown::User(bytes.word()?)
        }
        4 => Shown::field(FieldKind::Date, None),
        5 => Shown::field(FieldKind::Time, None),
        6 => {
            /// It shows words, if there is such a page.
            const WORDS: u32 = 6;
            if is_five {
                bytes.word()?;
            }
            let further = bytes.word()?;
            if format == WORDS && further != 0 {
                if !is_five {
                    bytes.word()?;
                }
                return Some(Shown::Text(text(bytes.words()?)));
            }
            // As the numbers of the pages are themselves, or Arabic.
            let is_near = further != 0 || format < 4;
            Shown::Field { kind: FieldKind::PageNumber, result: String::new(), is_near }
        }
        9 => match bytes.word()? {
            0 => Shown::field(FieldKind::PageCount, counts[0]),
            2 => Shown::field(FieldKind::Word("NUMWORDS".to_owned()), counts[1]),
            3 => Shown::field(FieldKind::Word("NUMCHARS".to_owned()), counts[2]),
            _ => Shown::Lost(How::Dropped),
        },
        0x0b => {
            // The number is stored as a sum: the name, and one more.
            let words = data.windows(2).enumerate().skip(4).find_map(|(at, two)| {
                let n = usize::from(u16::from_le_bytes([two[0], two[1]]));
                let words = data.get(at + 2..at + 2 + n)?;
                Some((words.strip_suffix(b"+1")?, at + 2 + n))
            });
            let Some((name, behind)) = words else { return Some(Shown::Lost(How::Dropped)) };
            let mut behind = Bytes(&data[behind..]);
            let number = if is_five { behind.long().map(|number| number & 0xffff) } else { None };
            let words = behind.words().map(text).filter(|words| !words.is_empty() && words != "0");
            Shown::Count { name: text(name), shown: words.or(number.map(|number| number.to_string())) }
        }
        0x0c => {
            if is_five {
                bytes.word()?;
            }
            bytes.words()?;
            Shown::Text(text(bytes.words()?))
        }
        0x0f => match date(bytes.long()?) {
            Some(date) => Shown::Text(date),
            None => Shown::Lost(How::Dropped),
        },
        0x10 => {
            // Hours, minutes and seconds, each with two digits, and the same of a second.
            let time = bytes.long()?;
            Shown::Text(format!("{:02}:{:02}", time / 1_000_000 % 100, time / 10_000 % 100))
        }
        0x17 => {
            // What it works out, in a table.
            bytes.words()?;
            Shown::Text(text(bytes.words()?))
        }
        0x19 | 0x1e => match last_words(bytes.0) {
            Some(words) if is_five => Shown::Text(text(words)),
            _ => Shown::Lost(How::Dropped),
        },
        0x21 => {
            let address = text(bytes.words()?);
            let words = text(bytes.words()?);
            let result = if words.is_empty() { address.clone() } else { words };
            Shown::Field { kind: FieldKind::Link(address), result, is_near: false }
        }
        0x22 => {
            // Where somebody has to write something.
            if is_five {
                bytes.word()?;
            }
            Shown::Text(format!("<{}>", text(bytes.words()?)))
        }
        0x24 => {
            /// It is that of today.
            const TODAY: u16 = 2;
            let own = bytes.word()?;
            let days = bytes.take(8)?;
            let days = f64::from_le_bytes(days.try_into().ok()?);
            if own & TODAY != 0 {
                Shown::field(FieldKind::Date, None)
            } else {
                day(days).map_or(Shown::Lost(How::Dropped), Shown::Text)
            }
        }
        _ => Shown::Lost(How::Dropped),
    })
}

/// Words that go up to the end.
fn last_words(data: &[u8]) -> Option<&[u8]> {
    let at = (0..data.len())
        .find(|&at| word_at(data, at).is_some_and(|n| n > 0 && at + 2 + usize::from(n) == data.len()));
    at.map(|at| &data[at + 2..])
}

/// A date that is a number: 19960401. How it was shown is not known; this is how most of the world writes it.
fn date(number: u32) -> Option<String> {
    let (year, month, day) = (number / 10_000, number / 100 % 100, number % 100);
    let is_date = (1..=9999).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
    is_date.then(|| format!("{day}.{month}.{year}"))
}

/// The date that is so many days after the 30th of December 1899.
fn day(days: f64) -> Option<String> {
    // Years that start in March, so that the odd day is the last of them.
    let days = Some(days).filter(|days| (1.0..1e6).contains(days))? as u32 + 693_899;
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let (month, later) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
    date((era * 400 + year + later) * 10_000 + month * 100 + day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date(0x0130_9251).as_deref(), Some("1.4.1996"));
        assert_eq!(date(0), None);
        assert_eq!(day(36_526.5).as_deref(), Some("1.1.2000"));
        assert_eq!(day(36_585.0).as_deref(), Some("29.2.2000"));
        assert_eq!(day(f64::NAN), None);
    }
}
