//! The parts of a file, and the lines of its text.

use std::borrow::Cow;

use docmeleon_core::Error;

/// What a file of version 6 begins with.
const MARK: &[u8] = b"\0\0PROT";
/// Where its head has words: the machine, where the parts begin, where the text does, and how long the file is.
const MACHINE: usize = 10;
const PARTS: usize = 18;
const TEXT: usize = 20;
const LEN: usize = 24;
const HEAD: usize = 28;
/// What is before the data of a part: how long it is, what it is, and where its data begin.
const PART_HEAD: usize = 8;
/// What the disc system of the Amstrad CPC puts before a file.
const AMSDOS: usize = 128;
/// CP/M counts files in records of so many bytes: what is behind the end of the text up to there is what was in memory.
const RECORD: usize = 128;
/// The end of a text.
const END: u8 = 0x1a;
/// What is behind the return at the end of a line that the program ended.
const SOFT: u8 = 0x8a;

/// A document of Protext.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// How codes stand between the letters. Each new version needed the bytes from 0x80 on for more letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Codes {
    /// By themselves, as on the Amstrad CPC: 0x90, and those from 0xe1 to 0xfa.
    #[default]
    Bare,
    /// With a 0 before them, as in version 4 for the PC.
    AfterZero,
    /// With a 5 before them, as in all others.
    AfterFive,
}

/// The machine for which the program was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs, reason = "their names say what they are")]
pub enum Machine {
    Cpc,
    Pc,
    AtariSt,
    Amiga,
}

/// What a file of version 6 says of the paper, in parts of an inch: 3600 go to one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(missing_docs, reason = "their names say what they are")]
pub struct Paper {
    pub height: u16,
    pub width: u16,
    pub top: u16,
    pub bottom: u16,
    pub left: u16,
    pub right: u16,
    /// What is free below a header, and above a footer.
    pub header: u16,
    pub footer: u16,
}

/// A piece of the file, and where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area<'a> {
    /// Where it begins.
    pub place: usize,
    /// Its bytes.
    pub data: &'a [u8],
}

/// What is in a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// Whether it has a head: version 6 made it.
    pub has_head: bool,
    /// The machine, if the head says it and we know the number.
    pub machine: Option<Machine>,
    /// How codes stand in the text.
    pub codes: Codes,
    /// The paper.
    pub paper: Option<Paper>,
    /// Lines that say what the styles are.
    pub styles: Area<'a>,
    /// Lines with commands and rulers that hold from the start.
    pub settings: Area<'a>,
    /// The text.
    pub text: Area<'a>,
    /// Parts of kinds that we do not know.
    pub unknown: usize,
    /// Whether everything was there, and nothing else.
    pub is_whole: bool,
}

/// Whether the file has the header that identifies Protext version 6.
pub fn has_header(data: &[u8]) -> bool {
    head(data).is_some()
}

/// Whether a file can be recognised as Protext. On long files without a header, look first for signs
/// of Protext near either end. An explicitly requested read examines the whole text.
pub fn is_protext(data: &[u8]) -> bool {
    if has_header(data) {
        return true;
    }
    const SAMPLE: usize = 8192;
    let text = body(data).data;
    if text.len() > 2 * SAMPLE
        && codes_of(&text[..SAMPLE]).is_none()
        && codes_of(&text[text.len() - SAMPLE..]).is_none()
    {
        return false;
    }
    codes_of(text).is_some()
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of Protext.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if has_header(data) || codes_of(body(data).data).is_some() {
            Ok(File { data: Cow::Borrowed(data) })
        } else {
            Err(Error::NotThisFormat)
        }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()) }
    }

    /// How long the file is.
    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    /// What is in it.
    pub fn parts(&self) -> Parts<'_> {
        let data = &*self.data;
        if let Some((text, len)) = head(data) {
            return with_head(data, text, len);
        }
        let body = body(data);
        let codes = codes_of(body.data).unwrap_or_default();
        let end = end(body.data, codes);
        let rest = body.data.get(end + 1..).unwrap_or_default();
        Parts {
            codes,
            text: Area { place: body.place, data: &body.data[..end] },
            is_whole: rest.len() < RECORD || rest.iter().all(|byte| matches!(*byte, 0 | END | 0xe5)),
            ..Parts::default()
        }
    }
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..)?.first_chunk().map(|bytes| u16::from_le_bytes(*bytes))
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..)?.first_chunk()?;
    usize::try_from(u32::from_le_bytes(*bytes)).ok()
}

/// Where the text of a file of version 6 begins, and how long the file says it is.
fn head(data: &[u8]) -> Option<(usize, usize)> {
    let text = long(data, TEXT)?;
    let is_one = data.starts_with(MARK) && usize::from(word(data, PARTS)?) == HEAD && text >= HEAD;
    (is_one && text <= data.len()).then_some((text, long(data, LEN)?))
}

fn with_head(data: &[u8], text: usize, len: usize) -> Parts<'_> {
    let mut parts = Parts {
        has_head: true,
        machine: match word(data, MACHINE) {
            Some(1) => Some(Machine::Pc),
            Some(2) => Some(Machine::AtariSt),
            Some(3) => Some(Machine::Amiga),
            _ => None,
        },
        codes: Codes::AfterFive,
        is_whole: len == data.len(),
        ..Parts::default()
    };
    let mut at = HEAD;
    while at < text {
        let (Some(size), Some(kind)) = (word(data, at), word(data, at + 2)) else { break };
        let size = usize::from(size);
        if size < PART_HEAD || at + size > text {
            break;
        }
        let area = Area { place: at + PART_HEAD, data: &data[at + PART_HEAD..at + size] };
        // Text ends with a zero.
        let lines = || Area { data: area.data.split(|&byte| byte == 0).next().unwrap_or_default(), ..area };
        match kind {
            // How many lines the text has, something that was always zero, the name of the printer, and what one file has.
            1 | 6 | 8 | 0xe => {}
            0xb => parts.paper = paper(area.data),
            0xf => parts.styles = lines(),
            0x10 => parts.settings = lines(),
            _ => parts.unknown += 1,
        }
        at += size;
    }
    parts.is_whole &= at == text;
    parts.text = Area { place: text, data: &data[text..len.clamp(text, data.len())] };
    parts
}

fn paper(data: &[u8]) -> Option<Paper> {
    let word = |n: usize| word(data, 2 * n);
    Some(Paper {
        height: word(1)?,
        width: word(2)?,
        top: word(3)?,
        bottom: word(4)?,
        left: word(5)?,
        right: word(6)?,
        header: word(13).unwrap_or_default(),
        footer: word(14).unwrap_or_default(),
    })
}

/// The file without what the disc system put before it, which it proves with a sum.
fn body(data: &[u8]) -> Area<'_> {
    let is_one = || {
        let sum = data[..67].iter().fold(0_u16, |sum, &byte| sum.wrapping_add(byte.into()));
        sum != 0 && word(data, 67) == Some(sum) && data[0] < 16
    };
    if data.len() <= AMSDOS || !is_one() {
        return Area { place: 0, data };
    }
    let len = usize::from(data[64]) | usize::from(data[65]) << 8 | usize::from(data[66]) << 16;
    let rest = &data[AMSDOS..];
    let len = if len == 0 { rest.len() } else { len.min(rest.len()) };
    Area { place: AMSDOS, data: &rest[..len] }
}

/// Where the text of a file without a head ends.
fn end(data: &[u8], codes: Codes) -> usize {
    let mut at = 0;
    while let Some(next) = data[at..].iter().position(|&byte| byte == END) {
        at += next;
        // A letter that has this number.
        if codes == Codes::AfterFive && at > 0 && data[at - 1] == 5 {
            at += 1;
            continue;
        }
        // Later versions use the byte by itself for an arrow.
        let mut rest = data[at + 1..].iter().filter(|&&byte| byte >= b' ');
        let is_letter = codes == Codes::AfterFive && rest.nth(RECORD - 1).is_some();
        if !is_letter {
            return at;
        }
        at += 1;
    }
    data.len()
}

/// What can be behind a 5.
pub(crate) fn is_code(byte: u8) -> bool {
    matches!(byte, b'\t' | END | b'_' | 0x8b | 0x8c | 0x8e | 0x90..=0x92 | 0x9f..=0xad | 0xbf | 0xc1..=0xda | 0xe1..=0xfa)
}

/// How codes stand in a text without a head, if it has some that nothing but Protext makes.
fn codes_of(data: &[u8]) -> Option<Codes> {
    // Each byte is looked at once. What counts is how all ends of lines are, and what controls there are.
    let [mut soft, mut hard, mut other, mut zeros, mut fives, mut looks, mut wrong, mut bare] = [0_usize; 8];
    let mut strays = 0;
    let mut at = 0;
    while let Some(&byte) = data.get(at) {
        let next = data.get(at + 1).copied();
        at += 1;
        match (byte, next) {
            (b'\r', Some(SOFT)) => (soft, at) = (soft + 1, at + 1),
            (b'\r', Some(b'\n')) => (hard, at) = (hard + 1, at + 1),
            (b'\r' | b'\n', _) => other += 1,
            (0, Some(0x8b..=0x92 | 0xe1..=0xfa)) => (zeros, at) = (zeros + 1, at + 1),
            (5, Some(code)) if is_code(code) => {
                (fives, at) = (fives + 1, at + 1);
                looks += usize::from(code >= 0xe1);
            }
            (END, _) if fives == 0 => break,
            (b'\t', _) => {}
            (..b' ', _) => {
                wrong += 1;
                strays += usize::from(byte == 0);
            }
            (0x90 | 0xe1..=0xfa, _) => bare += 1,
            _ => {}
        }
    }
    // Signs of the first PCs can stand in the text by themselves, but only here and there.
    let is_text = |per: usize| wrong * per <= at;
    // Zeros by themselves are a sign of other files.
    if strays > 1 && strays * 4 > zeros + fives {
        return None;
    }
    if fives > 1 && zeros == 0 && (soft > 0 && is_text(20) || looks > 1 && is_text(100)) {
        return Some(Codes::AfterFive);
    }
    // The ends of the lines are those of DOS and CP/M: in a text of another machine the letter with this number begins a line.
    if fives > 0 || other * 50 > soft + hard || !is_text(200) {
        return None;
    }
    if zeros > 0 {
        return (soft > 0 || zeros > 1 && hard > 0).then_some(Codes::AfterZero);
    }
    let first = data.split(|&byte| byte == b'\r').next().unwrap_or_default();
    (soft > 0 || bare % 2 == 0 && is_plain_ruler(first)).then_some(Codes::Bare)
}

/// Whether a line is a ruler such as the program draws them: up to a right margin, with hyphens between the stops.
fn is_plain_ruler(line: &[u8]) -> bool {
    let [b'>', stops @ .., b'R'] = line else { return false };
    stops.len() > 8 && stops.iter().all(|byte| b"-!.LC".contains(byte)) && stops.contains(&b'-')
}

/// A line without its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Line<'a> {
    pub(crate) place: usize,
    pub(crate) bytes: &'a [u8],
    /// The program ended it, for the next word did not fit.
    pub(crate) is_soft: bool,
}

/// Goes through the lines of a piece of the file.
pub(crate) struct Lines<'a> {
    area: Area<'a>,
    at: usize,
}

impl<'a> Area<'a> {
    pub(crate) fn lines(self) -> Lines<'a> {
        Lines { area: self, at: 0 }
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Line<'a>> {
        let start = self.at;
        let rest = self.area.data.get(start..).filter(|rest| !rest.is_empty())?;
        // A 5 before the byte makes a letter of it.
        let is_end = |at: usize| matches!(rest[at], b'\r' | b'\n') && (at == 0 || rest[at - 1] != 5);
        let len = (0..rest.len()).find(|&at| is_end(at)).unwrap_or(rest.len());
        let (skip, is_soft) = match rest[len..] {
            [b'\r', SOFT, ..] => (2, true),
            [b'\r', b'\n', ..] => (2, false),
            // One file from the Amiga has a return where the program ended a line, and a line feed at the end of a paragraph.
            [b'\r', ..] => (1, true),
            [b'\n', ..] => (1, false),
            _ => (0, false),
        };
        self.at = start + len + skip;
        Some(Line { place: self.area.place + start, bytes: &rest[..len], is_soft })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_shows_that_it_is_one() {
        let is = |data: &[u8]| codes_of(data);
        assert_eq!(is(b"A line that\r\x8agoes on\r\n"), Some(Codes::Bare));
        assert_eq!(is(b"\0\xe2Bold\0\xe2\r\n"), Some(Codes::AfterZero));
        assert_eq!(is(b"\x05\xe2Bold\x05\xe2\r\n"), Some(Codes::AfterFive));
        assert_eq!(is(b">-----!-----------R\r\n\xe2Bold\xe2\r\n"), Some(Codes::Bare));
        for no in [
            &b""[..],
            b"A plain text\r\n",
            b">pa\r\n>co a list of commands\r\n",
            b"> a line of a letter\r\n",
            b">----\r\n",
            // A text of the Macintosh with an umlaut at the start of a line.
            b"One\r\x8ahnlich\rmore\r",
            b"\x05\xe2once\r\n",
            b"\0\0\0\0\x05\xe2\x05\xe2\r\x8a",
            b"\0\0PROT",
        ] {
            assert_eq!(is(no), None, "{no:?}");
            assert!(!is_protext(no));
        }
    }

    #[test]
    fn ends_of_lines() {
        let area = Area { place: 10, data: b"one \r\x8atwo\r\n\r\nthree\rfour\n\x05\nfive" };
        let lines: Vec<_> = area.lines().map(|line| (line.place, line.bytes, line.is_soft)).collect();
        let expected: [(usize, &[u8], bool); 6] = [
            (10, b"one ", true),
            (16, b"two", false),
            (21, b"", false),
            (23, b"three", true),
            (29, b"four", false),
            (34, b"\x05\nfive", false),
        ];
        assert_eq!(lines, expected);
    }
}
