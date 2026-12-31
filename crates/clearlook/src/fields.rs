//! What stands in the text as one letter and shows something else: pages, dates, names of files, and places for data.

use docmeleon_text::FieldKind;

/// What a letter shows, by the lowest four bits of its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    Field(FieldKind),
    /// A date that stays, as text.
    Text(String),
    /// The number of a note.
    Note,
}

/// The kinds of numbers that a page can have, as Word's fields say it.
const PAGES: [&str; 3] = ["PAGE", "PAGE \\* roman", "PAGE \\* ROMAN"];
/// What stands between the parts of a date.
const BETWEEN: [&str; 8] = ["-", ".", "/", "x", " ", ". ", ", ", ""];

const MONTHS: [[&str; 12]; 2] = [
    [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ],
];
const DAYS: [[&str; 7]; 2] = [
    ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"],
    ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"],
];

/// What a value shows, in what way, and whether that is exactly what the program shows. A date that does not follow the days is
/// that of `made`, the day on which the document was made.
pub(crate) fn shown(value: u32, format: u32, made: Option<Date>, is_german: bool) -> (Shown, bool) {
    let field = |instruction: &str| Shown::Field(FieldKind::of_word(instruction));
    match (value & 0xf, value >> 4) {
        (0, numbers) => match PAGES.get(numbers as usize) {
            Some(page) => (field(page), true),
            None => (field("PAGE"), false),
        },
        // The usual date of whoever reads it.
        (1, 0) => (field("DATE"), false),
        (1, order) => {
            let (picture, is_whole) = picture(order, format);
            match made.filter(|_| order >> 17 & 1 == 0) {
                Some(made) => (Shown::Text(made.shown(&picture, is_german)), is_whole),
                None => (field(&format!("DATE \\@ \"{picture}\"")), is_whole),
            }
        }
        (2, _) => (field("TIME"), false),
        (3, 0) => (field("FILENAME"), true),
        (4, 0) => (field("FILENAME \\p"), true),
        (15, _) => (Shown::Note, true),
        _ => (Shown::Text(String::new()), false),
    }
}

/// How Word says a way to write a date, and whether that is all of it. The value has four parts of two bits, each a day, a month or
/// a year, or nothing; then three times what stands between. The format says of each part how it is written.
fn picture(order: u32, format: u32) -> (String, bool) {
    let mut picture = String::new();
    let mut is_whole = true;
    for n in 0..4 {
        let part = order >> (2 * n) & 3;
        if part == 3 {
            break;
        }
        if n > 0 {
            picture += BETWEEN[(order >> (5 + 3 * n) & 7) as usize];
        }
        let way = format >> (4 * n) & 0xf;
        let of = ["d", "M", "y"][part as usize];
        // Two digits, as many as it takes, two kinds of Roman numbers, in words, and short words, both also in capitals.
        let (len, is_known) = match (way, part) {
            (0, _) => (2, true),
            (1, 2) => (4, true),
            (1, _) => (1, true),
            (4 | 5, 0 | 1) => (4, way == 4),
            (6 | 7, 0 | 1) => (3, way == 6),
            _ => (if part == 2 { 4 } else { 1 }, false),
        };
        picture += &of.repeat(len);
        is_whole &= is_known;
    }
    // Letters between the parts mean something else to Word.
    (picture.replace('x', "'x'"), is_whole)
}

/// A day: year, month, day of the month, day of the week from Sunday.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Date {
    year: u32,
    month: usize,
    day: u32,
    week_day: usize,
}

impl Date {
    /// The day with this number, 1 being the first day of the year 1.
    pub(crate) fn of(number: u32) -> Option<Date> {
        // In a file they are of the years in which there was such a program, or later.
        const YEAR_1980: u32 = 722_815;
        let mut left = number.checked_sub(YEAR_1980).filter(|&left| left < 100_000)?;
        let mut year = 1980;
        let is_leap =
            |year: u32| year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        while left >= 365 + u32::from(is_leap(year)) {
            left -= 365 + u32::from(is_leap(year));
            year += 1;
        }
        let mut month = 0;
        let len = |month: usize| match month {
            1 => 28 + u32::from(is_leap(year)),
            3 | 5 | 8 | 10 => 30,
            _ => 31,
        };
        while left >= len(month) {
            left -= len(month);
            month += 1;
        }
        Some(Date { year, month, day: left + 1, week_day: number as usize % 7 })
    }

    fn shown(self, picture: &str, is_german: bool) -> String {
        let words = usize::from(is_german);
        let (month, day) = (MONTHS[words][self.month], DAYS[words][self.week_day]);
        let mut out = String::new();
        let mut rest = picture;
        while let Some(first) = rest.chars().next() {
            let len = rest.len() - rest.trim_start_matches(first).len();
            match (first, len) {
                ('y', 2) => out += &format!("{:02}", self.year % 100),
                ('y', _) => out += &self.year.to_string(),
                ('M', 4) => out += month,
                ('M', 3) => out.extend(month.chars().take(3)),
                ('d', 4) => out += day,
                ('d', 3) => out.extend(day.chars().take(3)),
                ('M', _) => out += &format!("{:0len$}", self.month + 1),
                ('d', _) => out += &format!("{:0len$}", self.day),
                ('\'', _) => {}
                _ => out += &rest[..len],
            }
            rest = &rest[len..];
        }
        out
    }
}

/// What data the program itself has names for.
const NAMES: [(u32, &str); 14] = [
    (1, "end of record"),
    (100, "content"),
    (200, "index"),
    (300, "address"),
    (400, "name"),
    (410, "first name"),
    (420, "mr/mrs"),
    (430, "street"),
    (440, "city"),
    (450, "state"),
    (460, "zip code"),
    (470, "country"),
    (500, "phone voice"),
    (510, "phone fax"),
];

/// What a place for data is called.
pub(crate) fn data_name(number: u32) -> String {
    match NAMES.iter().find(|name| name.0 == number) {
        Some((_, name)) => (*name).to_owned(),
        None => format!("field {number}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(value: u32, format: u32) -> String {
        match shown(value, format, None, false).0 {
            Shown::Field(field) => field.to_word(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_dates_of_the_program() {
        assert_eq!(date(0x3f_4e11, 0x114), "DATE \\@ \"MMMM d, yyyy\"");
        assert_eq!(date(0x3f_5e41, 0x140), "DATE \\@ \"dd. MMMM, yyyy\"");
        assert_eq!(date(0x3a_6841, 0x1144), "DATE \\@ \"dddd, MMMM d, yyyy\"");
        assert_eq!(date(0x3c_0c61, 0x61), "DATE \\@ \"yyyy-MMM-dd\"");
        assert_eq!(date(1, 0), "DATE");
        // With a letter between the parts, and in Roman numbers.
        assert_eq!(date(0x3f_be41, 0), "DATE \\@ \"dd'x'MMyy\"");
        assert!(!shown(0x3f_4e11, 0x211, None, false).1);
    }

    #[test]
    fn a_date_that_stays() {
        let made = Date::of(728_169);
        let text = |value, format, is_german| shown(value, format, made, is_german).0;
        assert_eq!(text(0x04_e901, 0x1014, true), Shown::Text("Montag, 29.08.1994".into()));
        assert_eq!(text(0x1c_0c61, 0x61, false), Shown::Text("1994-Aug-29".into()));
        assert_eq!(text(0x1f_4e11, 0x104, false), Shown::Text("August 29, 1994".into()));
        assert_eq!(Date::of(0), None);
        assert_eq!(Date::of(u32::MAX), None);
        // The last day of a leap year, and the first of the next.
        let day = |number| Date::of(number).map(|date| (date.year, date.month, date.day));
        assert_eq!(day(722_815 + 365), Some((1980, 11, 31)));
        assert_eq!(day(722_815 + 366), Some((1981, 0, 1)));
    }
}
