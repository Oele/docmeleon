//! The characters of version 3: numbers of its own, with Korean syllables put together of three letters, as the old Korean
//! standard for combined letters does.

use docmeleon_packing::charset;

/// The code page of Windows for Korean, whose rows Hangul's own signs follow.
const KOREAN: u16 = 949;
/// So many stand in a row of the standard.
const ROW: u16 = 94;

/// What a character is in Unicode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    /// This one.
    Is(char),
    /// None is the same; this one is nearly so.
    Near(char),
    /// A key of a keyboard, that Unicode has no sign for: what stands on it.
    Key(&'static str),
    /// A syllable that Unicode has only as the letters it is made of.
    Old(&'static str),
    /// It is not known what it is.
    Unknown,
}

/// The first letters of a syllable as letters that stand alone.
const LEADS: [char; 19] = [
    'ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ',
    'ㅍ', 'ㅎ',
];
/// The last ones.
const TAILS: [char; 27] = [
    'ㄱ', 'ㄲ', 'ㄳ', 'ㄴ', 'ㄵ', 'ㄶ', 'ㄷ', 'ㄹ', 'ㄺ', 'ㄻ', 'ㄼ', 'ㄽ', 'ㄾ', 'ㄿ', 'ㅀ', 'ㅁ', 'ㅂ',
    'ㅄ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ',
];

/// Lines of tables: the corners, the crossings, and the two lines.
const LINES: [char; 11] = ['┌', '┬', '┐', '├', '┼', '┤', '└', '┴', '┘', '─', '│'];
const KEYS: [&str; 16] = [
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "Alt", "Shift", "Ctrl", "Tab",
];
const LETTERS: [&str; 26] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U",
    "V", "W", "X", "Y", "Z",
];

/// What a character of version 3 is.
pub(crate) fn sign(code: u16) -> Sign {
    use Sign::{Is, Key, Near};
    let plain = |code: u32| char::from_u32(code).map_or(Sign::Unknown, Is);
    // Shapes that are there empty, in several sizes, and full.
    let shape = |empty: char, full: char, at: u16| match at {
        0 => Is(empty),
        1..=5 => Near(empty),
        6 => Is(full),
        _ => Near(full),
    };
    match code {
        0x20..=0x7e | 0xa0..=0xff => plain(code.into()),
        0x81 => Is('“'),
        0x82 => Is('”'),
        0x83 => Is('‘'),
        0x84 => Is('’'),
        0x85 => Is('·'),
        0x96 => Near('–'),
        0x02db => Is('é'),
        0x05a0 => Is('å'),
        0x1f01..=0x1f53 => plain(0x3041 + u32::from(code - 0x1f01)),
        0x1f61..=0x1fb6 => plain(0x30a1 + u32::from(code - 0x1f61)),
        // These two are arrows or marks of a list.
        0x21f2 | 0x21f3 => Near('⇒'),
        0x2010..=0x24ff => plain(code.into()),
        0x2528 => Near('…'),
        0x2c23 => Is('©'),
        0x2e01..=0x2e09 => plain(0x2460 + u32::from(code - 0x2e01)),
        0x2f00..=0x2f08 => shape('□', '■', code & 15),
        0x2f10..=0x2f18 => shape('○', '●', code & 15),
        0x2f20..=0x2f28 => shape('◇', '◆', code & 15),
        0x2f30..=0x2f38 => shape('△', '▲', code & 15),
        0x2f40..=0x2f48 => shape('▽', '▼', code & 15),
        0x2f50..=0x2f58 => shape('◁', '◀', code & 15),
        0x2f60..=0x2f68 => shape('▷', '▶', code & 15),
        0x3013..=0x305f => {
            let (kind, at) = ((code - 0x3013) / 11, usize::from((code - 0x3013) % 11));
            if kind == 0 { Is(LINES[at]) } else { Near(LINES[at]) }
        }
        0x3062 => Is('“'),
        0x3063 => Is('”'),
        0x3066 => Is('·'),
        0x3067 => Is('‘'),
        0x3068 => Is('’'),
        0x309b => Is('「'),
        0x309d => Is('」'),
        0x30bb => Near('『'),
        0x30bd => Near('』'),
        0x3109 => Is('θ'),
        0x3124 => Is('≠'),
        0x312a => Is('×'),
        0x313c => Is('≤'),
        0x313e => Is('≥'),
        0x316d => Is('∉'),
        0x31dc => Is('|'),
        0x3300..=0x330f => Key(KEYS[usize::from(code - 0x3300)]),
        0x331e..=0x3337 => Key(LETTERS[usize::from(code - 0x331e)]),
        0x3341 | 0x3361 => Key("Enter"),
        0x3343 => Key("Esc"),
        0x334a => Key("Del"),
        0x335d => Near('↑'),
        0x335e => Near('↓'),
        0x335f => Near('←'),
        0x3360 => Near('→'),
        0x3378 => Near('⚠'),
        // Nine rows of the standard. In the files other signs stand at the places of the next two than its Japanese letters, which
        // have codes of their own above.
        0x3400..=0x375f => {
            let (row, cell) = ((code - 0x3400) / 0x60, (code - 0x3400) % 0x60);
            if (1..=ROW).contains(&cell) { standard(0xa1 + row, 0xa0 + cell) } else { Sign::Unknown }
        }
        // The Chinese ones, in the order of the standard.
        0x4000..=0x5317 => standard(0xca + (code - 0x4000) / ROW, 0xa1 + (code - 0x4000) % ROW),
        // The first half of the program's own name, with a vowel that is not used any more.
        0xd3c5 => Sign::Old("\u{1112}\u{119e}\u{11ab}"),
        0x8000.. => syllable(code),
        _ => Sign::Unknown,
    }
}

/// A sign by its place in the Korean standard.
fn standard(row: u16, cell: u16) -> Sign {
    let pair = [row as u8, cell as u8];
    match charset::decode(KOREAN, &pair).chars().next() {
        Some(sign) if sign != char::REPLACEMENT_CHARACTER => Sign::Is(sign),
        _ => Sign::Unknown,
    }
}

/// The ten that a character is of, if it is the left part of a number in a circle, and the ones if it is the right part.
/// Two of them over each other are such a number.
pub(crate) fn part_of_circled(code: u16) -> (Option<u32>, Option<u32>) {
    let tens = (0x2e0a..=0x2e12).contains(&code).then(|| u32::from(code - 0x2e09));
    let ones = (0x2e13..=0x2e1c).contains(&code).then(|| u32::from(code - 0x2e13));
    (tens, ones)
}

/// A syllable of three letters of five bits each, or a letter that stands alone.
fn syllable(code: u16) -> Sign {
    let [lead, vowel, tail] = [code >> 10 & 31, code >> 5 & 31, code & 31].map(u32::from);
    // Of each there is a number that says that there is none.
    let lead = match lead {
        1 => None,
        2..=20 => Some(lead - 2),
        _ => return Sign::Unknown,
    };
    let vowel = match vowel {
        2 => None,
        3..=7 => Some(vowel - 3),
        10..=15 => Some(vowel - 5),
        18..=23 => Some(vowel - 7),
        26..=29 => Some(vowel - 9),
        _ => return Sign::Unknown,
    };
    let tail = match tail {
        1 => 0,
        2..=17 => tail - 1,
        19..=29 => tail - 2,
        _ => return Sign::Unknown,
    };
    let made = match (lead, vowel, tail) {
        (Some(lead), Some(vowel), tail) => char::from_u32(0xac00 + (lead * 21 + vowel) * 28 + tail),
        (Some(lead), None, 0) => Some(LEADS[lead as usize]),
        (None, Some(vowel), 0) => char::from_u32(0x314f + vowel),
        (None, None, 1..) => Some(TAILS[tail as usize - 1]),
        _ => None,
    };
    made.map_or(Sign::Unknown, Sign::Is)
}

/// Text in bytes, up to the first zero, as the names of fonts and files are: a syllable has two, the high one first.
pub(crate) fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
    let mut bytes = bytes[..end].iter();
    let mut out = String::new();
    while let Some(&first) = bytes.next() {
        if first < 0x80 {
            out.push(char::from(first));
            continue;
        }
        let Some(&second) = bytes.next() else { break };
        let pair = [first, second];
        out.push(match syllable(u16::from_be_bytes(pair)) {
            Sign::Is(sign) => sign,
            _ => char::REPLACEMENT_CHARACTER,
        });
    }
    out
}

/// Text in characters of version 3, up to the first zero: names and the like, where a sign that is not known is left out.
pub(crate) fn line(codes: impl Iterator<Item = u16>) -> String {
    let mut out = String::new();
    for code in codes.take_while(|&code| code != 0) {
        match sign(code) {
            Sign::Is(sign) | Sign::Near(sign) => out.push(sign),
            Sign::Key(text) | Sign::Old(text) => out.push_str(text),
            Sign::Unknown => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syllables_and_letters() {
        let of = |codes: &[u16]| line(codes.iter().copied());
        assert_eq!(of(&[0x8861, 0x8862, 0x8865, 0xd3bd]), "가각간힣");
        // Letters that stand alone: first, vowel, last.
        assert_eq!(of(&[0x8841, 0x8461, 0x8442, 0x8444]), "ㄱㅏㄱㄳ");
        assert_eq!(sign(0x8000), Sign::Unknown);
        assert_eq!(sign(0xffff), Sign::Unknown);
        assert_eq!(sign(0x8462), Sign::Unknown);
        assert_eq!(text(&[0x88, 0x61, b'A', 0x88, 0x65, 0, 0x88]), "가A간");
        assert_eq!(text(&[0x88]), "");
    }

    #[test]
    fn signs_of_the_standard_and_of_its_own() {
        assert_eq!([0x4000, 0x4001, 0x5317].map(sign), ['伽', '佳', '詰'].map(Sign::Is));
        assert_eq!([0x3401, 0x341e, 0x345e].map(sign), ['\u{3000}', '±', '￢'].map(Sign::Is));
        assert_eq!([0x3400, 0x345f, 0x3761, 0x5318, 0x0300, 0x7f].map(sign), [Sign::Unknown; 6]);
        assert_eq!([0x3013, 0x301d, 0x2e03, 0x2f16].map(sign), ['┌', '│', '③', '●'].map(Sign::Is));
        assert_eq!(sign(0x301e), Sign::Near('┌'));
        assert_eq!([0x331e, 0x3337, 0x330e].map(sign), ["A", "Z", "Ctrl"].map(Sign::Key));
        assert_eq!(part_of_circled(0x2e0a), (Some(1), None));
        assert_eq!(part_of_circled(0x2e1c), (None, Some(9)));
        assert_eq!([0x1f01, 0x1f61].map(sign), ['ぁ', 'ァ'].map(Sign::Is));
    }
}
