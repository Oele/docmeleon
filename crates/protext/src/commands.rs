//! Lines that are no text: commands, rulers and comments.

use docmeleon_core::Length;
use docmeleon_text::TabKind;

/// What the program has, as its help lists it.
const KNOWN: [&[u8; 2]; 97] = [
    b"AS", b"AV", b"BL", b"BM", b"CC", b"CE", b"CF", b"CO", b"CP", b"CS", b"DC", b"DE", b"DF", b"DM", b"DP",
    b"DQ", b"DU", b"EA", b"EC", b"EF", b"EH", b"EI", b"EL", b"EM", b"EN", b"EP", b"EX", b"FC", b"FE", b"FF",
    b"FM", b"FN", b"FO", b"FP", b"FS", b"FX", b"GC", b"GI", b"GL", b"HE", b"HM", b"HS", b"HY", b"IB", b"ID",
    b"IE", b"IF", b"IG", b"IN", b"IP", b"IU", b"LA", b"LF", b"LS", b"MP", b"MS", b"NC", b"NP", b"NS", b"OC",
    b"OF", b"OH", b"OM", b"OP", b"PA", b"PC", b"PE", b"PL", b"PN", b"PO", b"PP", b"PQ", b"PR", b"PS", b"RC",
    b"RJ", b"RL", b"RP", b"RU", b"RV", b"SA", b"SC", b"SK", b"SL", b"SM", b"SQ", b"ST", b"SV", b"TL", b"TM",
    b"UN", b"US", b"WC", b"WF", b"WL", b"WM", b"WO",
];
const KNOWN_TOO: [&[u8; 2]; 2] = [b"WT", b"ZM"];

/// What a line that is no text says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command<'a> {
    Ruler(&'a [u8]),
    Comment,
    /// The name in capitals, and what follows it.
    Named([u8; 2], &'a [u8]),
    /// It has the form of a command, but we do not know it.
    Unknown,
}

impl<'a> Command<'a> {
    /// The command in a line. Any other line is text, also if it begins with the same sign.
    pub(crate) fn of(line: &'a [u8]) -> Option<Command<'a>> {
        let line = line.strip_prefix(b">")?;
        if is_ruler(line) {
            return Some(Command::Ruler(line));
        }
        if line.starts_with(b">>") && !line.starts_with(b">>>") {
            return Some(Command::Comment);
        }
        let (name, rest) = line.split_first_chunk::<2>()?;
        // `>pa5` and `>FO1` are commands, `>Paul` is not.
        if !name.iter().all(u8::is_ascii_alphabetic) || rest.first().is_some_and(u8::is_ascii_alphabetic) {
            return None;
        }
        let name = name.map(|byte| byte.to_ascii_uppercase());
        if KNOWN.contains(&&name) || KNOWN_TOO.contains(&&name) {
            return Some(if name == *b"CO" { Command::Comment } else { Command::Named(name, rest) });
        }
        matches!(rest.first(), None | Some(b' ')).then_some(Command::Unknown)
    }
}

/// Whether what follows the sign is a ruler: it has the end of the lines, or nothing but hyphens and stops.
fn is_ruler(line: &[u8]) -> bool {
    let line = line.trim_ascii_end();
    let is_mark = |byte: &u8| b" -!.LRC".contains(byte);
    line.len() > 1
        && line.iter().all(is_mark)
        && line[..2].iter().all(|byte| b" -L!".contains(byte))
        && (line.ends_with(b"R") || line.contains(&b'-') || line.contains(&b'!'))
}

/// Where lines begin and end, and where tabs go. All are counts of letters from the edge of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ruler {
    pub(crate) left: u32,
    pub(crate) right: Option<u32>,
    pub(crate) stops: Vec<(u32, TabKind)>,
    /// The file does not have it: it is the one that the program draws by itself.
    pub(crate) is_usual: bool,
}

/// No line has more letters.
pub(crate) const MOST_COLUMNS: usize = 255;

/// How far the stops of the usual ruler are apart.
pub(crate) const USUAL_STOP: u32 = 8;

impl Ruler {
    /// What the versions before the sixth draw if a text has none.
    pub(crate) fn usual() -> Ruler {
        let stops = (1..9).map(|n| (n * USUAL_STOP, TabKind::Left)).collect();
        Ruler { left: 0, right: None, stops, is_usual: true }
    }

    /// The ruler of a line, without the sign that it begins with, which stands in the first column.
    pub(crate) fn of(line: &[u8]) -> Ruler {
        let mut ruler = Ruler { left: 0, right: None, stops: Vec::new(), is_usual: false };
        for (byte, column) in line.iter().take(MOST_COLUMNS).zip(1..) {
            match byte {
                b'L' => ruler.left = column,
                // The last letter of a line is in this column.
                b'R' => ruler.right = Some(column + 1),
                b'!' => ruler.stops.push((column, TabKind::Left)),
                b'.' => ruler.stops.push((column, TabKind::Decimal)),
                b'C' => ruler.stops.push((column, TabKind::Center)),
                _ => {}
            }
        }
        ruler.right = ruler.right.filter(|&right| right > ruler.left);
        if ruler.right.is_none() {
            ruler.left = ruler.left.min(MOST_COLUMNS as u32 - 1);
        }
        ruler
    }

    /// Where a tab goes from a column: to the next stop, to the left margin or to the right one.
    pub(crate) fn next(&self, column: u32) -> Option<u32> {
        let left = Some(self.left).filter(|&left| left > column);
        let stops = self.stops.iter().map(|stop| stop.0).filter(|&stop| stop > column);
        stops.chain(left).min().or(self.right.filter(|&right| right > column))
    }
}

/// What a measure is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Measure {
    /// In thousandths of a line or of a column.
    Own(i64),
    Length(Length),
}

/// The measure at the start of what follows a command, and what is behind it.
pub(crate) fn measure(text: &[u8]) -> Option<(Measure, &[u8])> {
    let text = text.trim_ascii_start();
    let (mut amount, mut part, mut has_digit) = (0_i64, None, false);
    let mut len = 0;
    for &byte in text {
        let digit = i64::from(byte.wrapping_sub(b'0'));
        match (byte, part) {
            (b'0'..=b'9', None) => amount = (amount * 10 + digit * 1000).min(100_000_000),
            (b'0'..=b'9', Some(worth)) => {
                amount += digit * worth;
                part = Some(worth / 10);
            }
            (b'.', None) => part = Some(100),
            _ => break,
        }
        has_digit |= byte != b'.';
        len += 1;
    }
    if !has_digit {
        return None;
    }
    let rest = &text[len..];
    let unit = rest.trim_ascii_start();
    let is = |name: &[u8]| unit.get(..name.len()).is_some_and(|start| start.eq_ignore_ascii_case(name));
    let inch = Length::points(72);
    let units: [(&[u8], Length); 4] = [
        (b"\"", inch),
        (b"in", inch),
        (b"cm", Length::from_smallest(360_000)),
        (b"mm", Length::from_smallest(36_000)),
    ];
    Some(match units.into_iter().find(|unit| is(unit.0)) {
        Some((name, one)) => (Measure::Length(one.scaled(amount, 1000)), &unit[name.len()..]),
        None => (Measure::Own(amount), rest),
    })
}

/// A whole number at the start of what follows a command.
pub(crate) fn number(text: &[u8]) -> Option<u32> {
    match measure(text)?.0 {
        Measure::Own(amount) => u32::try_from(amount / 1000).ok(),
        Measure::Length(_) => None,
    }
}

/// Whether something is turned on, or off.
pub(crate) fn switch(text: &[u8]) -> Option<bool> {
    let text = text.trim_ascii();
    if text.eq_ignore_ascii_case(b"on") {
        Some(true)
    } else {
        text.eq_ignore_ascii_case(b"off").then_some(false)
    }
}

/// A number in Roman letters, and whether these are capitals.
pub(crate) fn roman(text: &[u8]) -> Option<(u32, bool)> {
    let text = text.trim_ascii();
    let worth = |byte: &u8| match byte.to_ascii_uppercase() {
        b'I' => Some(1),
        b'V' => Some(5),
        b'X' => Some(10),
        b'L' => Some(50),
        b'C' => Some(100),
        b'D' => Some(500),
        b'M' => Some(1000),
        _ => None,
    };
    let digits: Vec<u32> = text.iter().take(20).map(worth).collect::<Option<_>>()?;
    let mut sum = 0;
    for (at, &digit) in digits.iter().enumerate() {
        let is_less = digits.get(at + 1).is_some_and(|&next| next > digit);
        sum = if is_less { sum - i64::from(digit) } else { sum + i64::from(digit) };
    }
    let sum = u32::try_from(sum).ok().filter(|&sum| sum > 0)?;
    Some((sum, text[0].is_ascii_uppercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_lines_are() {
        let of = Command::of;
        assert_eq!(of(b">pa5"), Some(Command::Named(*b"PA", b"5")));
        assert_eq!(of(b">FO1 \t%"), Some(Command::Named(*b"FO", b"1 \t%")));
        assert_eq!(of(b">fd r"), Some(Command::Unknown));
        assert_eq!(of(b">co who"), Some(Command::Comment));
        assert_eq!(of(b">>> who"), Some(Command::Comment));
        assert_eq!(of(b">--!--R"), Some(Command::Ruler(b"--!--R")));
        assert_eq!(of(b">       R"), Some(Command::Ruler(b"       R")));
        for text in [&b">Paul wrote"[..], b"> it", b">", b">  ", b">>two", b">>>>>>", b">12", b"pa", b"->pa"]
        {
            assert_eq!(of(text), None, "{text:?}");
        }
    }

    #[test]
    fn rulers() {
        let ruler = Ruler::of(b"--!--L---.---C----R");
        assert_eq!((ruler.left, ruler.right), (6, Some(20)));
        assert_eq!(ruler.stops, [(3, TabKind::Left), (10, TabKind::Decimal), (14, TabKind::Center)]);
        assert_eq!(
            [0, 3, 6, 14, 20].map(|column| ruler.next(column)),
            [Some(3), Some(6), Some(10), Some(20), None]
        );
        assert_eq!(Ruler::of(b"--R--L").right, None);
    }

    #[test]
    fn measures_and_numbers() {
        assert_eq!(measure(b" 12"), Some((Measure::Own(12_000), &b""[..])));
        assert_eq!(measure(b"0.9 x"), Some((Measure::Own(900), &b" x"[..])));
        assert_eq!(measure(b"1.5\""), Some((Measure::Length(Length::points(108)), &b""[..])));
        assert_eq!(measure(b"2 cm 1"), Some((Measure::Length(Length::from_smallest(720_000)), &b" 1"[..])));
        assert_eq!(
            measure(b"99999999999999999999.99999").map(|found| found.0),
            Some(Measure::Own(100_000_999))
        );
        assert_eq!(
            (measure(b"."), measure(b"on"), number(b" 7a"), number(b"7in")),
            (None, None, Some(7), None)
        );
        assert_eq!((switch(b" ON "), switch(b"off"), switch(b"of")), (Some(true), Some(false), None));
        assert_eq!(
            (roman(b" xiv "), roman(b"MCM"), roman(b"5"), roman(b"")),
            (Some((14, false)), Some((1900, true)), None, None)
        );
    }
}
