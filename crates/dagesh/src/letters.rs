//! From the bytes of a text to its letters, in the order in which they are read.
//!
//! Hebrew and Arabic letters stand in that order in a file, but not all that is among them does. Brackets are kept by how they look:
//! what a reader meets first is `)`, which there opens. And where text was told to go from right to left whatever it is, the digits
//! of numbers and the letters of the West stand in that order too: 1994 as "4991".

use std::borrow::Cow;

use docmeleon_packing::charset;

use crate::looks::Way;

/// Where the signs of a font with signs are in Unicode: its bytes begin here.
const SIGNS: u32 = 0xf000;
/// Around letters that go from left to right in a text that does not.
const FROM_THE_LEFT: char = '\u{202a}';
const AS_BEFORE: char = '\u{202c}';

/// How the bytes of a text are to be taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Letters {
    /// Letters of this code page of Windows.
    Page(u16),
    /// Signs of a font.
    Signs,
}

impl Letters {
    /// Whether they go from right to left.
    pub(crate) fn go_back(self) -> bool {
        matches!(self, Letters::Page(1255 | 1256))
    }

    /// The letters of a piece of text without tabs, and whether some of them are not known. The codes with `\` are undone.
    pub(crate) fn decode(self, bytes: &[u8]) -> (String, bool) {
        let mut text = String::with_capacity(bytes.len());
        let bytes = without_lines(bytes);
        let mut rest = &bytes[..];
        while !rest.is_empty() {
            let end = rest.iter().position(|&byte| byte == b'\\').unwrap_or(rest.len());
            self.plain(&rest[..end], &mut text);
            rest = &rest[end..];
            // `\` and what it makes of the next byte: these two are only themselves.
            if let [b'\\', b'<' | b'\\', ..] = rest {
                self.plain(&rest[1..2], &mut text);
                rest = &rest[2..];
                continue;
            }
            let (code, len) = match rest {
                // In a font with signs that is a sign as others are.
                [b'\\', b'-', ..] if self == Letters::Signs => ('\u{f0ad}', 2),
                [b'\\', b'~', ..] => ('\u{a0}', 2),
                [b'\\', b'-', ..] => ('\u{ad}', 2),
                [b'\\', b'_', ..] => ('\u{2011}', 2),
                [b'\\', ..] => (charset::UNKNOWN, 1),
                _ => continue,
            };
            text.push(code);
            rest = &rest[len..];
        }
        let is_known = !text.contains([charset::UNKNOWN, '\u{fffd}']);
        (text, is_known)
    }

    fn plain(self, bytes: &[u8], text: &mut String) {
        let start = text.len();
        match self {
            Letters::Page(page) => text.push_str(&charset::decode(page, bytes)),
            Letters::Signs => text.extend(bytes.iter().map(|&byte| match byte {
                b' ' => ' ',
                _ => char::from_u32(SIGNS + u32::from(byte)).unwrap_or(charset::UNKNOWN),
            })),
        }
        if text[start..].contains(char::is_control) {
            let clean = text[start..].replace(char::is_control, "\u{fffd}");
            text.replace_range(start.., &clean);
        }
    }
}

/// A text without the ends of its lines. They are only there to keep lines short, and come behind a space, a tab or a tag. Between two
/// letters they stand for a space: something took the spaces at the ends of the lines out of the file.
fn without_lines(bytes: &[u8]) -> Cow<'_, [u8]> {
    let is_end = |byte: &u8| matches!(byte, b'\r' | b'\n');
    if !bytes.iter().any(is_end) {
        return bytes.into();
    }
    let mut out = Vec::with_capacity(bytes.len());
    for line in bytes.split(is_end).filter(|line| !line.is_empty()) {
        let is_between = out.last().is_some_and(|&last| last != b' ') && line[0] != b' ';
        if is_between {
            out.push(b' ');
        }
        out.extend_from_slice(line);
    }
    out.into()
}

/// Puts a text in the order in which it is read. `is_open` tells whether a bracket was opened before it in the paragraph.
pub(crate) fn in_order(
    text: String,
    letters: Letters,
    way: Way,
    is_backward: bool,
    is_open: &mut bool,
) -> String {
    let mut text = text;
    if letters.go_back() && way != Way::Left {
        text = with_brackets(&text, is_open);
    }
    match way {
        Way::Right => with_numbers(&text),
        // Otherwise the parts of a number with spaces in it would change places.
        Way::Left if is_backward && text.contains(|c: char| c.is_alphanumeric()) => {
            format!("{FROM_THE_LEFT}{text}{AS_BEFORE}")
        }
        _ => text,
    }
}

/// Changes brackets by how they look into brackets by what they do.
fn with_brackets(text: &str, is_open: &mut bool) -> String {
    let mut out = String::with_capacity(text.len());
    // How many brackets that follow are right as they are.
    let mut right = 0;
    for (at, c) in text.char_indices() {
        let other = match c {
            '(' => ')',
            ')' => '(',
            '[' => ']',
            ']' => '[',
            '{' => '}',
            '}' => '{',
            '<' => '>',
            '>' => '<',
            '«' => '»',
            '»' => '«',
            _ => {
                out.push(c);
                continue;
            }
        };
        if c == '(' && !*is_open && right == 0 {
            // Numbers between two that are right by themselves were typed as they are seen, from the left.
            let rest = &text[at + 1..];
            let end = rest.find(['(', ')']).filter(|&end| rest[end..].starts_with(')'));
            let is_number = |inside: &str| {
                inside.contains(|c: char| c.is_ascii_digit()) && !inside.contains(char::is_alphabetic)
            };
            if end.is_some_and(|end| is_number(&rest[..end])) {
                right = 2;
            }
        }
        if right > 0 && matches!(c, '(' | ')') {
            right -= 1;
            out.push(c);
            continue;
        }
        *is_open = match other {
            '(' => true,
            ')' => false,
            _ => *is_open,
        };
        out.push(other);
    }
    out
}

/// Turns around the numbers and the words of the West.
fn with_numbers(text: &str) -> String {
    let is_western = |c: char| c.is_alphanumeric() && !matches!(c, '\u{590}'..='\u{8ff}' | '\u{f000}'..);
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        if !is_western(chars[at]) {
            out.push(chars[at]);
            at += 1;
            continue;
        }
        let mut end = at + 1;
        // One sign between two of them belongs to them; a space only between words.
        while end < chars.len() {
            let next = chars.get(end + 1).copied().filter(|&c| is_western(c));
            let is_word = |c: Option<char>| c.is_some_and(char::is_alphabetic);
            end += match chars[end] {
                c if is_western(c) => 1,
                '.' | ',' | ':' | '/' | '-' | '+' | '\'' if next.is_some() => 2,
                ' ' if is_word(next) && is_word(Some(chars[end - 1])) => 2,
                _ => break,
            };
        }
        out.extend(chars[at..end].iter().rev());
        at = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEBREW: Letters = Letters::Page(1255);

    #[test]
    fn codes() {
        let decode = |bytes: &[u8]| Letters::Page(1252).decode(bytes);
        assert_eq!(decode(b"a\\~b\\-c\\_d \r\ne\\<f\\\\"), ("a\u{a0}b\u{ad}c\u{2011}d e<f\\".into(), true));
        assert_eq!(decode(b"\r\none\r\ntwo\r\n three \r\nfour\r\n"), ("one two three four".into(), true));
        assert_eq!(decode(b"a\\qb"), (format!("a{}qb", charset::UNKNOWN), false));
        assert!(!decode(b"a\x01b\\").1);
        assert_eq!(
            Letters::Signs.decode(b"q \xb7\\<\\-"),
            ("\u{f071} \u{f0b7}\u{f03c}\u{f0ad}".into(), true)
        );
    }

    #[test]
    fn brackets() {
        let order = |text: &str| in_order(text.into(), HEBREW, Way::Automatic, true, &mut false);
        assert_eq!(order("א )ב( ג"), "א (ב) ג");
        assert_eq!(order(")12( א"), "(12) א");
        // Typed as seen.
        assert_eq!(order("א (1922-1858), )ב("), "א (1922-1858), (ב)");
        // What is between a bracket that closes and one that opens.
        assert_eq!(order(")א( 12 )ב("), "(א) 12 (ב)");
        assert_eq!(order("1( א"), "1) א");
        let mut is_open = false;
        in_order("א )".into(), HEBREW, Way::Automatic, true, &mut is_open);
        assert_eq!(in_order("( 12 )".into(), HEBREW, Way::Automatic, true, &mut is_open), ") 12 (");
        let western = in_order(")a(".into(), Letters::Page(1252), Way::Automatic, true, &mut false);
        assert_eq!(western, ")a(");
    }

    #[test]
    fn from_the_right_whatever_it_is() {
        let order = |text: &str| in_order(text.into(), HEBREW, Way::Right, true, &mut false);
        assert_eq!(order("ב 72\u{a0}במרץ\u{a0}5991"), "ב 27\u{a0}במרץ\u{a0}1995");
        assert_eq!(order("001-994"), "499-100");
        assert_eq!(order("גרסה 1.3 "), "גרסה 3.1 ");
        assert_eq!(order("dlroW olleH א"), "Hello World א");
        assert_eq!(order("4 8"), "4 8");
    }

    #[test]
    fn from_the_left_whatever_it_is() {
        let order =
            |text: &str, is_backward| in_order(text.into(), HEBREW, Way::Left, is_backward, &mut false);
        assert_eq!(order("02 - 793 731", true), "\u{202a}02 - 793 731\u{202c}");
        assert_eq!(order("02 - 793 731", false), "02 - 793 731");
    }
}
