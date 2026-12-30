//! How the system writes days and times: in 21 ways, which have a number.

/// The same as fields of Word say it.
const PICTURES: [&str; 21] = [
    "dddd, MMMM d, yyyy",
    "ddd, MMM d, yyyy",
    "MMMM d, yyyy",
    "MMM d, yyyy",
    "M/d/yy",
    "MM/dd/yy",
    "dddd, MMMM d",
    "MMMM d",
    "M/d",
    "MMMM yyyy",
    "M/yy",
    "yyyy",
    "MMMM",
    "d",
    "dddd",
    "h:mm:ss AM/PM",
    "h:mm AM/PM",
    "h AM/PM",
    "mm:ss",
    "HH:mm:ss",
    "HH:mm",
];
/// From this one on they are for times.
const TIMES: u16 = 15;

const MONTHS: [&str; 12] = [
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
];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// How a way of writing is said in a field, and whether it is of a time.
pub(crate) fn picture(way: u16) -> Option<(&'static str, bool)> {
    PICTURES.get(usize::from(way)).map(|&picture| (picture, way >= TIMES))
}

/// A day and a time as files have them, written in one of the ways. None if there is no such day.
pub(crate) fn write([day, time]: [u16; 2], way: u16) -> Option<String> {
    let (mut picture, is_time) = picture(way)?;
    let (year, month, date) =
        (1980 + usize::from(day >> 9), usize::from(day >> 5 & 15), usize::from(day & 31));
    let (hour, minute, second) = (time >> 11, time >> 5 & 63, (time & 31) * 2);
    let month_name = MONTHS.get(month.wrapping_sub(1));
    if !is_time && (month_name.is_none() || date == 0) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let month_name = month_name.copied().unwrap_or_default();
    let day_name = DAYS[weekday(year, month, date)];
    let parts: [(&str, String); 19] = [
        ("dddd", day_name.into()),
        ("ddd", day_name[..3].into()),
        ("dd", format!("{date:02}")),
        ("d", date.to_string()),
        ("MMMM", month_name.into()),
        ("MMM", month_name.get(..3).unwrap_or_default().into()),
        ("MM", format!("{month:02}")),
        ("M", month.to_string()),
        ("yyyy", year.to_string()),
        ("yy", format!("{:02}", year % 100)),
        ("HH", format!("{hour:02}")),
        ("h", (if hour % 12 == 0 { 12 } else { hour % 12 }).to_string()),
        ("mm", format!("{minute:02}")),
        ("ss", format!("{second:02}")),
        ("AM/PM", if hour < 12 { "AM" } else { "PM" }.into()),
        (":", ":".into()),
        ("/", "/".into()),
        (",", ",".into()),
        (" ", " ".into()),
    ];
    let mut text = String::new();
    while let Some((part, said)) = parts.iter().find(|(part, _)| picture.starts_with(part)) {
        text.push_str(said);
        picture = &picture[part.len()..];
    }
    Some(text)
}

/// Which day of the week a day is, from Sunday on.
fn weekday(year: usize, month: usize, date: usize) -> usize {
    // January and February are taken for the end of the year before.
    let (year, month) = if month < 3 { (year - 1, month + 12) } else { (year, month) };
    (date + 13 * (month + 1) / 5 + year + year / 4 - year / 100 + year / 400 + 6) % 7
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_times() {
        // The 5th of May 1994, a Thursday, at 13:07:42.
        let when = [14 << 9 | 5 << 5 | 5, 13 << 11 | 7 << 5 | 21];
        let all: Vec<String> = (0..21).filter_map(|way| write(when, way)).collect();
        let expected = [
            "Thursday, May 5, 1994",
            "Thu, May 5, 1994",
            "May 5, 1994",
            "May 5, 1994",
            "5/5/94",
            "05/05/94",
            "Thursday, May 5",
            "May 5",
            "5/5",
            "May 1994",
            "5/94",
            "1994",
            "May",
            "5",
            "Thursday",
            "1:07:42 PM",
            "1:07 PM",
            "1 PM",
            "07:42",
            "13:07:42",
            "13:07",
        ];
        assert_eq!(all, expected);
        assert_eq!(write([0, 0], 0), None);
        assert_eq!(write([0, 0], 20).as_deref(), Some("00:00"));
        assert_eq!(write(when, 21), None);
        // The 29th of February 2000.
        assert_eq!(write([20 << 9 | 2 << 5 | 29, 0], 14).as_deref(), Some("Tuesday"));
    }
}
