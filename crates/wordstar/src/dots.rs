//! Dot commands: lines that start with a dot and say how the text stands, or what the printer has to do.

use docmeleon_core::{Length, divide};

use crate::Version;
use crate::codes::{Code, codes};

/// All that WordStar 3 to 7 know, but for those with a digit for a line of a header or a footer.
const KNOWN: [&[u8; 2]; 66] = [
    b"..", b"AV", b"AW", b"BN", b"BP", b"CB", b"CC", b"CO", b"CP", b"CS", b"CV", b"CW", b"DF", b"DM", b"E#",
    b"EI", b"EL", b"F#", b"FI", b"FM", b"FO", b"GO", b"HE", b"HM", b"HY", b"IF", b"IG", b"IX", b"KR", b"L#",
    b"LH", b"LM", b"LQ", b"LS", b"MA", b"MB", b"MT", b"OC", b"OJ", b"OP", b"P#", b"PA", b"PC", b"PE", b"PF",
    b"PG", b"PL", b"PM", b"PN", b"PO", b"PR", b"PS", b"RM", b"RP", b"RR", b"RV", b"SB", b"SR", b"SV", b"TB",
    b"TC", b"UJ", b"UL", b"XE", b"XQ", b"XR",
];
const KNOWN_TOO: [&[u8; 2]; 3] = [b"XW", b"XL", b"XX"];

/// The name of the command that a line starts with after its dot, in capitals, if WordStar has it.
pub(crate) fn name(first: u8, second: u8) -> Option<[u8; 2]> {
    let name = [first, second].map(|byte| byte.to_ascii_uppercase());
    let is_band = matches!(name[0], b'H' | b'F') && matches!(name[1], b'1'..=b'5');
    let is_known = is_band || KNOWN.contains(&&name) || KNOWN_TOO.contains(&&name);
    is_known.then_some(name)
}

/// How many lines of a text are commands that say how it stands, with a value that such a one has.
pub(crate) fn count(text: &[u8]) -> usize {
    let is_one = |line: &[u8]| {
        let Some(&[b'.', first, second]) = line.first_chunk() else { return false };
        let value = line[3..].trim_ascii();
        let is_number = value.first().is_some_and(|byte| byte.is_ascii_digit() || *byte == b'.');
        match name(first, second) {
            Some(
                [b'L' | b'R', b'M']
                | [b'M', b'T' | b'B']
                | [b'P', b'O' | b'L' | b'N']
                | [b'H' | b'F', b'M']
                | [b'L', b'H' | b'S']
                | [b'C', b'W' | b'P'],
            ) => is_number,
            Some([b'O', b'J' | b'C'] | [b'A', b'W'] | [b'U', b'J' | b'L']) => {
                value.eq_ignore_ascii_case(b"on") || value.eq_ignore_ascii_case(b"off")
            }
            Some([b'P', b'A'] | [b'O', b'P']) => value.is_empty(),
            _ => false,
        }
    };
    text.split(|&byte| byte & 0x7f == b'\n').filter(|line| is_one(line)).count()
}

/// What a measure is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    /// Columns or lines, whatever the command counts.
    Own,
    Inch,
    Centimetre,
    Point,
}

/// A measure of a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Measure {
    /// It is so much more, or less if negative, than what holds.
    pub(crate) is_change: bool,
    /// In thousandths of the unit.
    pub(crate) amount: i64,
    pub(crate) unit: Unit,
}

impl Measure {
    /// How long it is, with units of its own of this length.
    pub(crate) fn length(self, own: Length) -> Length {
        let unit = match self.unit {
            Unit::Own => own,
            Unit::Inch => Length::points(72),
            Unit::Centimetre => Length::from_smallest(360_000),
            Unit::Point => Length::points(1),
        };
        unit.scaled(self.amount, 1000)
    }

    /// The nearest whole number.
    pub(crate) fn number(self) -> i64 {
        divide(self.amount.into(), 1000)
    }
}

/// The measure at the start of a text, and what comes after it.
pub(crate) fn measure(text: &str) -> Option<(Measure, &str)> {
    let text = text.trim_start();
    let is_less = text.starts_with('-');
    let is_change = is_less || text.starts_with('+');
    let digits = text[usize::from(is_change)..].trim_start();
    let (mut amount, mut part, mut length, mut has_digit) = (0i64, None, 0, false);
    for byte in digits.bytes() {
        match (byte, part) {
            (b'0'..=b'9', None) => amount = (amount * 10 + i64::from(byte - b'0') * 1000).min(1_000_000_000),
            (b'0'..=b'9', Some(worth)) => {
                amount += i64::from(byte - b'0') * worth;
                part = Some(worth / 10);
            }
            (b'.', None) => part = Some(100),
            _ => break,
        }
        has_digit |= byte != b'.';
        length += 1;
    }
    if !has_digit {
        return None;
    }
    let rest = digits[length..].trim_start();
    let units = [
        ("\"", Unit::Inch),
        ("in", Unit::Inch),
        ("i", Unit::Inch),
        ("cm", Unit::Centimetre),
        ("c", Unit::Centimetre),
        ("pm", Unit::Point),
        ("pt", Unit::Point),
        ("p", Unit::Point),
    ];
    let is_at = |name: &str| rest.get(..name.len()).is_some_and(|start| start.eq_ignore_ascii_case(name));
    let found = units.into_iter().find(|unit| is_at(unit.0));
    let (skip, unit) = found.map_or((0, Unit::Own), |(name, unit)| (name.len(), unit));
    let amount = if is_less { -amount } else { amount };
    Some((Measure { is_change, amount, unit }, &rest[skip..]))
}

/// The letters of a command's line, without what else is in it.
pub(crate) fn plain(line: &[u8], version: Version) -> String {
    let letter = |code: Code<'_>| match code {
        Code::Letter(byte) => Some(char::from(byte)),
        Code::SoftSpace | Code::Control(b'\t') => Some(' '),
        _ => None,
    };
    codes(line, version).filter_map(|(_, code)| letter(code)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures() {
        let is = |text: &str, length: Length, rest: &str| {
            let (measure, left) = measure(text).unwrap();
            assert_eq!((measure.length(Length::points(12)), left), (length, rest), "{text}");
        };
        is("6", Length::points(72), "");
        is(" .5\" 1\"", Length::points(36), " 1\"");
        is("07.50\"", Length::points(540), "");
        is("+ 2 in", Length::points(144), "");
        is("-1.5,3", -Length::points(18), ",3");
        is("2.54cm x", Length::points(72), " x");
        is("10 PT", Length::points(10), "");
        assert_eq!(["", "o.65\"", ".", "on", "+"].map(|text| measure(text).is_some()), [false; 5]);
        assert!(measure("99999999999999999999999").is_some());
    }

    #[test]
    fn commands() {
        assert_eq!(name(b'l', b'M'), Some(*b"LM"));
        assert_eq!(name(b'h', b'5'), Some(*b"H5"));
        assert_eq!([name(b'S', b'H'), name(b'h', b'6'), name(b' ', b'a')], [None; 3]);
        assert_eq!(count(b".mt 6\r\n.oj off\r\n.pa\r\n.LM 1\r\n"), 4);
        assert_eq!(count(b".SH NAME\n.PP\n.po text\n a .mt 6\n.pages\n"), 0);
    }
}
