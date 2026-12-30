//! Fields: what a program works out when it shows a document, such as the number of a page.

use docmeleon_text::FieldKind;

/// What a field is, by its first number.
const DATABASE: u16 = 0;
const PAGE: u16 = 1;
const DATE: u16 = 2;
const USER: u16 = 6;
const FORMULA: u16 = 8;
const PLACE: u16 = 11;
const PAGES: u16 = 14;
const MARK: u16 = 18;

/// What becomes of a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// A field that others have too, and what it showed last.
    Field(FieldKind, String),
    /// Only what it showed last.
    Text(String),
    /// It never shows anything. The name of a place in the text does not either, but that it is there is lost.
    Nothing,
    Place,
    /// It is one that shows something, but the file does not say what, or one that is not known.
    Unknown,
}

/// What the numbers in a field say. `letters` makes text of them, up to a nought.
pub(crate) fn field(units: &[u16], is_wide: bool, letters: impl Fn(&[u16]) -> String) -> Shown {
    let text = |at: usize| {
        let rest = units.get(at..).unwrap_or_default();
        letters(rest.split(|&unit| unit == 0).next().unwrap_or_default())
    };
    // The same place in both kinds of files.
    let at = |narrow, wide| if is_wide { wide } else { narrow };
    let last = |text: String| if text.is_empty() { Shown::Unknown } else { Shown::Text(text) };
    match units.first() {
        Some(&DATABASE) => {
            // Where the text is, counted from the next number on.
            let from = 1 + usize::from(units.get(1).copied().unwrap_or(0));
            let text = text(from);
            match text.strip_prefix('{').and_then(|text| text.strip_suffix('}')) {
                Some(name) if !name.contains(['"', '\\']) => {
                    Shown::Field(FieldKind::Word(format!("MERGEFIELD \"{name}\"")), text)
                }
                _ => last(text),
            }
        }
        Some(&PAGE) => Shown::Field(FieldKind::PageNumber, text(at(5, 3))),
        Some(&PAGES) => Shown::Field(FieldKind::PageCount, text(at(5, 3))),
        Some(&DATE) => {
            let from = at(11, 6);
            let picture = text(from);
            let end = units.iter().skip(from).position(|&unit| unit == 0).unwrap_or(0);
            Shown::Field(date(&picture), text(from + end + 1))
        }
        // What the user's address was. Without that it is not in the file.
        Some(&USER) => last(text(at(3, 2))),
        Some(&FORMULA) => last(text(at(291, 274))),
        Some(&PLACE) => Shown::Place,
        Some(&MARK) => Shown::Nothing,
        _ => Shown::Unknown,
    }
}

/// The field for a date or a time that looks like this: "d. mmmm yyyy", or "h:MM am". Its minutes are capitals and its months are not,
/// and with others that is the other way around.
fn date(picture: &str) -> FieldKind {
    let is_date = picture.contains(['d', 'm', 'y']) && !picture.contains(['h', 'H']);
    if picture.is_empty() || picture.contains(['"', '\\']) {
        return if is_date { FieldKind::Date } else { FieldKind::Time };
    }
    let turned = |part: &str| -> String {
        let turn = |c| match c {
            'm' => 'M',
            'M' => 'm',
            c => c,
        };
        part.chars().map(turn).collect()
    };
    // What says whether it is morning is not a month.
    let turned = match picture.strip_suffix("am") {
        Some(rest) => format!("{}am/pm", turned(rest)),
        None => turned(picture),
    };
    FieldKind::Word(format!("{} \\@ \"{turned}\"", if is_date { "DATE" } else { "TIME" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_of_dates() {
        let word = |field: &str| FieldKind::Word(field.into());
        assert_eq!(date("d. mmmm yyyy"), word("DATE \\@ \"d. MMMM yyyy\""));
        assert_eq!(date("h:MM am"), word("TIME \\@ \"h:mm am/pm\""));
        assert_eq!(date("HH:MM"), word("TIME \\@ \"HH:mm\""));
        assert_eq!([date(""), date("d \"")], [FieldKind::Time, FieldKind::Date]);
    }

    #[test]
    fn what_fields_show() {
        let letters = |units: &[u16]| String::from_utf16_lossy(units);
        let of = |start: &[u16], text: &str| {
            let units: Vec<u16> = start.iter().copied().chain(text.encode_utf16()).chain([0, 0]).collect();
            field(&units, true, letters)
        };
        let merge = Shown::Field(FieldKind::Word("MERGEFIELD \"CITY\"".into()), "{CITY}".into());
        assert_eq!(of(&[0, 6, 31, 0, 1, 4, 0], "{CITY}"), merge);
        assert_eq!(of(&[0, 6, 31, 0, 1, 4, 0], "Rome"), Shown::Text("Rome".into()));
        assert_eq!(of(&[1, 1, 0], "7"), Shown::Field(FieldKind::PageNumber, "7".into()));
        assert_eq!(of(&[6, 12], "A Company"), Shown::Text("A Company".into()));
        assert_eq!([of(&[6, 12], ""), of(&[77], "a"), of(&[], "")], [const { Shown::Unknown }; 3]);
        assert_eq!([of(&[18], ""), of(&[11, 2], "a")], [Shown::Nothing, Shown::Place]);
        let date = Shown::Field(FieldKind::Word("DATE \\@ \"d/M/yy\"".into()), "6/11/07".into());
        assert_eq!(of(&[2, 7, 60, 1, 1, 2], "d/m/yy\u{0}6/11/07"), date);
    }
}
