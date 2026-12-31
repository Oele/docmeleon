//! Which character a byte is, and what codes stand between the letters.

use docmeleon_packing::charset;

use crate::file::{Codes, Machine, Parts, is_code};

/// The characters of the Amstrad CPC from 0x80 on, up to where the codes for the printer begin. The program for it drew lines
/// with 0xc4, as those of the PC do.
#[rustfmt::skip]
const CPC: [char; 96] = [
    '\u{a0}', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
    '·', '╵', '╶', '└', '╷', '│', '┌', '├', '╴', '┘', '─', '┴', '┐', '┤', '┬', '┼',
    '^', '´', '¨', '£', '©', '¶', '§', '‘', '¼', '½', '¾', '±', '÷', '¬', '¿', '¡',
    'α', 'β', 'γ', 'δ', 'ε', 'θ', 'λ', 'μ', 'π', 'σ', 'φ', 'ψ', 'χ', 'ω', 'Σ', 'Ω',
    '\u{1fba0}', '\u{1fba1}', '\u{1fba3}', '\u{1fba2}', '─', '\u{1fba5}', '\u{1fba6}', '\u{1fba4}', '\u{1fba8}', '\u{1fba9}', '\u{1fbae}', '╳', '╱', '╲', '\u{1fb95}', '▒',
    '▔', '▕', '▁', '▏', '◤', '◥', '◢', '◣', '\u{1fb8e}', '\u{1fb8d}', '\u{1fb8f}', '\u{1fb8c}', '\u{1fb9c}', '\u{1fb9d}', '\u{1fb9e}', '\u{1fb9f}',
];

/// What stands for a control byte on the PC, and so on the others.
const LOW: [char; 32] = [
    '\0', '☺', '☻', '♥', '♦', '♣', '♠', '•', '◘', '○', '◙', '♂', '♀', '♪', '♫', '☼', '►', '◄', '↕', '‼', '¶',
    '§', '▬', '↨', '↑', '↓', '→', '←', '∟', '↔', '▲', '▼',
];
/// What the program put on the Amiga where the set of that machine has nothing, from 0x90 on.
const AMIGA: [char; 16] = ['ı', 'Ŀ', 'ŀ', 'Ł', 'ł', '│', '┤', '┐', '└', '┴', '┬', '├', '─', '┼', '┘', '┌'];
/// Letters that later versions have where the PC has signs and pieces of lines.
const LATER: [(u8, char); 11] = [
    (0x9b, 'ø'),
    (0x9d, 'Ø'),
    (0xb1, 'Ð'),
    (0xb2, 'ð'),
    (0xdb, 'Ł'),
    (0xdc, 'ł'),
    (0xdd, 'Ŀ'),
    (0xde, 'ŀ'),
    (0xdf, 'ı'),
    (0xfd, 'Þ'),
    (0xfe, 'þ'),
];

/// The accents that stand before a letter, from 0xa0 on: the mark, the accent by itself, and letters with what they become.
#[rustfmt::skip]
const ACCENTS: [(char, char, &str); 14] = [
    ('\u{300}', '`', "AÀEÈIÌNǸOÒUÙWẀYỲaàeèiìnǹoòuùwẁyỳ"),
    ('\u{303}', '˜', "AÃEẼIĨNÑOÕUŨVṼYỸaãeẽiĩnñoõuũvṽyỹ"),
    ('\u{308}', '¨', "AÄEËHḦIÏOÖUÜWẄXẌYŸaäeëhḧiïoötẗuüwẅxẍyÿ"),
    ('\u{30c}', 'ˇ', "AǍCČDĎEĚGǦHȞIǏKǨLĽNŇOǑRŘSŠTŤUǓZŽaǎcčdďeěgǧhȟiǐjǰkǩlľnňoǒrřsštťuǔzž"),
    ('\u{30a}', '˚', "AÅUŮaåuůwẘyẙ"),
    ('\u{302}', 'ˆ', "AÂCĈEÊGĜHĤIÎJĴOÔSŜUÛWŴYŶZẐaâcĉeêgĝhĥiîjĵoôsŝuûwŵyŷzẑ"),
    ('\u{301}', '´', "AÁCĆEÉGǴIÍKḰLĹMḾNŃOÓPṔRŔSŚUÚWẂYÝZŹaácćeégǵiíkḱlĺmḿnńoópṕrŕsśuúwẃyýzź"),
    ('\u{30b}', '˝', "OŐUŰoőuű"),
    ('\u{30f}', '\u{2f5}', "AȀEȄIȈOȌRȐUȔaȁeȅiȉoȍrȑuȕ"),
    ('\u{304}', '¯', "AĀEĒGḠIĪOŌUŪYȲaāeēgḡiīoōuūyȳ"),
    ('\u{306}', '˘', "AĂEĔGĞIĬOŎUŬaăeĕgğiĭoŏuŭ"),
    ('\u{307}', '˙', "AȦBḂCĊDḊEĖFḞGĠHḢIİMṀNṄOȮPṖRṘSṠTṪWẆXẊYẎZŻaȧbḃcċdḋeėfḟgġhḣmṁnṅoȯpṗrṙsṡtṫwẇxẋyẏzż"),
    ('\u{327}', '¸', "CÇDḐEȨGĢHḨKĶLĻNŅRŖSŞTŢcçdḑeȩgģhḩkķlļnņrŗsştţ"),
    ('\u{328}', '˛', "AĄEĘIĮOǪUŲaąeęiįoǫuų"),
];
/// Signs that are made in the same way.
const MADE: [(u8, &[u8], char); 11] = [
    (0xa9, b"\x9c\xa3", '¥'),
    (0xa5, b"\x9c\xa3", '¢'),
    (0xa8, b"\x9c\xa3", '¤'),
    (0xa8, b"\xac\xbc", '¾'),
    (0xa8, b"\xf6\xf7", '×'),
    (0xa9, b"_", '‾'),
    (0xa5, b"_=", '©'),
    (0xa4, b"_=", '®'),
    (0xa6, b"\xfc\x01", '¹'),
    (0xa7, b"\xfc\x01", '²'),
    (0xa8, b"\xfc\x01", '³'),
];

/// The characters of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Set {
    Cpc,
    /// Code page 437; `true` for the versions that put some more letters of Europe in it.
    Pc(bool),
    AtariSt,
    Amiga,
}

/// What a line has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    Letter(char),
    /// It goes above or below the letter before it.
    Mark(char),
    Tab,
    /// The lines below begin where this tab ends.
    IndentTab,
    /// The program put it there to fill the line.
    SoftSpace,
    /// The program put a hyphen in a word at the end of a line.
    SoftHyphen,
    /// The page ends.
    PageEnd,
    /// The ends of a piece that was marked while somebody worked.
    Block,
    /// A code for the printer, from `a` on.
    Look(u8),
    /// A style, from `A` on.
    Style(u8),
    NoStyle,
    Unknown,
}

/// How the bytes of a file are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Letters {
    pub(crate) codes: Codes,
    pub(crate) set: Set,
}

impl Letters {
    pub(crate) fn of(parts: &Parts<'_>) -> Letters {
        let set = match (parts.machine, parts.codes) {
            (Some(Machine::Cpc), _) => Set::Cpc,
            (Some(Machine::Pc), _) => Set::Pc(true),
            (Some(Machine::AtariSt), _) => Set::AtariSt,
            (Some(Machine::Amiga), _) => Set::Amiga,
            (None, codes) => guess(parts.text.data, codes),
        };
        Letters { codes: parts.codes, set }
    }

    /// What a line has, and where in it that is.
    pub(crate) fn signs(self, line: &[u8]) -> Signs<'_> {
        Signs { line, at: 0, letters: self, mark: None }
    }

    /// The text of a line that has no codes, or of which these do not matter.
    pub(crate) fn plain(self, line: &[u8]) -> String {
        let of = |(_, sign)| match sign {
            Sign::Letter(letter) | Sign::Mark(letter) => Some(letter),
            Sign::Tab | Sign::IndentTab => Some(' '),
            _ => None,
        };
        self.signs(line).filter_map(of).collect()
    }

    /// The character of a byte that is no code.
    fn letter(self, line: &[u8], at: usize) -> char {
        let byte = line[at];
        let [before, after] =
            [at.checked_sub(1), Some(at + 1)].map(|at| at.and_then(|at| line.get(at)).copied());
        let is = |byte: Option<u8>, what: fn(u8) -> bool| byte.is_some_and(what);
        match (byte, self.set) {
            (..0x20, _) => LOW[usize::from(byte)],
            (..0x7f, _) => char::from(byte),
            (0x7f, _) => '⌂',
            (0x90..0xa0, Set::Amiga) => AMIGA[usize::from(byte - 0x90)],
            (0xa0.., Set::Amiga) => char::from(byte),
            (0x80..0xe0, Set::Cpc) => CPC[usize::from(byte - 0x80)],
            (0xb3..=0xbf, Set::AtariSt) => charset::atari_st(byte),
            (0x9e, Set::AtariSt) => 'ß',
            _ => {
                let later = LATER.iter().find(|later| later.0 == byte && self.set != Set::Pc(false));
                let is_later = match byte {
                    // A cent and a yen are made of a pound there.
                    0x9b | 0x9d => true,
                    // A two above a letter is not one of the runes, nor is a square.
                    0xfd => is(after, is_letter),
                    0xfe => is(before, is_letter) || is(after, is_letter),
                    // Where a box or a row of blocks is drawn, more of the same is beside it.
                    _ => !is(before, is_piece) && !is(after, is_piece),
                };
                later.filter(|_| is_later).map_or_else(|| dos(byte), |later| later.1)
            }
        }
    }
}

fn dos(byte: u8) -> char {
    charset::decode(437, &[byte]).chars().next().unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// Whether a byte is a letter in all sets, or in those of the PC and the Atari ST.
fn is_letter(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || matches!(byte, 0x80..=0x9a | 0xa0..=0xa5)
}

/// Whether a byte is a piece of a line or a block on the PC.
fn is_piece(byte: u8) -> bool {
    (0xb0..=0xdf).contains(&byte)
}

/// Which set a text without a head has: letters of Europe are elsewhere on each machine.
fn guess(text: &[u8], codes: Codes) -> Set {
    let [mut amiga, mut dos, mut atari, mut lines] = [0_usize; 4];
    let mut before = b' ';
    let mut at = 0;
    while let Some(&byte) = text.get(at) {
        let next = text.get(at + 1).copied().unwrap_or(b' ');
        at += 1;
        let is_coded = matches!((codes, byte), (Codes::AfterFive, 5) | (Codes::AfterZero, 0))
            || (byte, next) == (b'\r', 0x8a);
        if is_coded {
            at += 1;
            continue;
        }
        let is_in_word = before.is_ascii_alphabetic() || next.is_ascii_alphabetic();
        match byte {
            0x90 | 0xe1..=0xfa if codes == Codes::Bare => {}
            0x9c if next.is_ascii_digit() => dos += 1,
            0xa3 if next.is_ascii_digit() => amiga += 1,
            // The Amiga has nothing there.
            0x80..=0x8f => dos += 1,
            0x90..=0x9a | 0xa0..=0xa5 if is_in_word => dos += 1,
            0xc0..=0xe0 | 0xe2..=0xff if is_in_word => amiga += 1,
            // An accent can also stand on a word of one letter. The PC has Greek ones there.
            0xe0 | 0xe2..=0xf0 | 0xf2..=0xf5 if (before, next) == (b' ', b' ') => amiga += 1,
            0xb3..=0xdf if before == byte => lines += 1,
            0xbd..=0xbf => atari += 1,
            0xa9 => amiga += 1,
            _ => {}
        }
        before = byte;
    }
    match codes {
        Codes::Bare if dos == 0 => Set::Cpc,
        Codes::Bare | Codes::AfterZero => Set::Pc(false),
        Codes::AfterFive if amiga > dos + lines => Set::Amiga,
        Codes::AfterFive if atari > 0 && lines == 0 => Set::AtariSt,
        Codes::AfterFive => Set::Pc(true),
    }
}

/// Goes through what a line has.
pub(crate) struct Signs<'a> {
    line: &'a [u8],
    at: usize,
    letters: Letters,
    /// What belongs to the letter that was given last.
    mark: Option<char>,
}

impl Iterator for Signs<'_> {
    type Item = (usize, Sign);

    fn next(&mut self) -> Option<(usize, Sign)> {
        let start = self.at;
        if let Some(mark) = self.mark.take() {
            return Some((start.saturating_sub(1), Sign::Mark(mark)));
        }
        let &byte = self.line.get(start)?;
        let next = self.line.get(start + 1).copied();
        let code = match (self.letters.codes, byte, next) {
            (Codes::AfterFive, 5, Some(code)) if is_code(code) => Some((code, 2)),
            (Codes::AfterFive, 5, Some(0x80..)) => return self.take(2, Sign::Unknown),
            (Codes::AfterFive, 5, _) => return self.take(1, Sign::Unknown),
            (Codes::AfterZero, 0, Some(code @ 0x80..)) => Some((code, 2)),
            (_, 0, _) => return self.take(1, Sign::Unknown),
            (Codes::Bare, 0x90 | 0xe1..=0xfa, _) => Some((byte, 1)),
            _ => None,
        };
        let Some((code, len)) = code else {
            return match byte {
                b'\t' => self.take(1, Sign::Tab),
                0x0c => self.take(1, Sign::PageEnd),
                _ => self.take(1, Sign::Letter(self.letters.letter(self.line, start))),
            };
        };
        let sign = match code {
            b'\t' => Sign::IndentTab,
            0x1a => Sign::Letter('→'),
            b'_' => Sign::SoftHyphen,
            0x8b | 0x8c => Sign::Block,
            0x8e => Sign::Letter('\u{ad}'),
            0x90 => Sign::SoftSpace,
            0x91 => Sign::Letter('\u{a0}'),
            0x92 => Sign::Letter('\u{2011}'),
            0x9f => Sign::Letter('♣'),
            0xa0..=0xad => return self.accent(code, len),
            0xbf => Sign::NoStyle,
            0xc1..=0xda => Sign::Style(code - 0xc1),
            0xe1..=0xfa => Sign::Look(code - 0xe1),
            _ => Sign::Unknown,
        };
        self.take(len, sign)
    }
}

impl Signs<'_> {
    fn take(&mut self, len: usize, sign: Sign) -> Option<(usize, Sign)> {
        let start = self.at;
        self.at += len;
        Some((start, sign))
    }

    /// An accent, and the letter behind it.
    fn accent(&mut self, code: u8, len: usize) -> Option<(usize, Sign)> {
        let (mark, alone, letters) = ACCENTS[usize::from(code - 0xa0)];
        let at = self.at + len;
        // Behind the last letter of a line, and before a code, there is no letter to put it on.
        let Some(&byte) = self.line.get(at).filter(|&&byte| byte > 5 || byte == 1 && code >= 0xa6) else {
            return self.take(len, Sign::Letter(alone));
        };
        if byte == b' ' {
            return self.take(len, Sign::Letter(alone));
        }
        if let Some(made) = MADE.iter().find(|made| made.0 == code && made.1.contains(&byte)) {
            return self.take(len + 1, Sign::Letter(made.2));
        }
        if byte < b' ' {
            return self.take(len, Sign::Letter(alone));
        }
        // One without a dot, which was the way to have none below the accent.
        let letter = match self.letters.letter(self.line, at) {
            'ı' => 'i',
            letter => letter,
        };
        let mut pairs = letters.chars().zip(letters.chars().skip(1)).step_by(2);
        let whole = pairs.find(|pair| pair.0 == letter).map(|pair| pair.1);
        self.mark = whole.is_none().then_some(mark);
        self.take(len + 1, Sign::Letter(whole.unwrap_or(letter)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(codes: Codes, line: &[u8]) -> String {
        Letters { codes, set: guess(line, codes) }.plain(line)
    }

    #[test]
    fn sets() {
        assert_eq!(text(Codes::AfterFive, b"na\x8bve \x9c3, caf\x82"), "naïve £3, café");
        assert_eq!(text(Codes::AfterFive, b"na\xefve \xa33, caf\xe9 \x9c"), "naïve £3, café ─");
        assert_eq!(text(Codes::AfterFive, b"Arnor\xbe \x9b, s\x9br, 1\xfd"), "Arnor® ø, sør, 1²");
        assert_eq!(text(Codes::AfterFive, b"\xda\xc4\xc4\xbf \xdb\xdb \xdb\xa2d\x86 \xdc"), "┌──┐ ██ Łódå ł");
        assert_eq!(text(Codes::AfterZero, b"\x84\xe1 s\x9b"), "äß s¢");
        assert_eq!(text(Codes::Bare, b"\x96\x9a\x9c \xa35 \xc4\xc4"), "┌─┐ £5 ──");
        assert_eq!(text(Codes::Bare, b"caf\x82"), "café");
    }

    #[test]
    fn accents() {
        let of = |line: &[u8]| text(Codes::AfterFive, line);
        assert_eq!(of(b"\x05\xa3c\x05\xacS\x05\xa7o\x05\xadE"), "čŞőĘ");
        assert_eq!(of(b"\x05\xa7x\x05\xa0 b\x05\xa6"), "x\u{30b}` b´");
        assert_eq!(of(b"\x05\xa9\x9c \x05\xa5= \x05\xa7\xfc"), "¥ © ²");
        assert_eq!(of(b"\x05\xa6\x05\xe2b"), "´b");
    }

    #[test]
    fn codes() {
        let letters = Letters { codes: Codes::AfterFive, set: Set::Amiga };
        let signs: Vec<_> = letters.signs(b"\x05\xe2a\x05\t\x05\x90\x05\xc1\x05\xbf\x05\x95\x0c").collect();
        let expected = [
            (0, Sign::Look(1)),
            (2, Sign::Letter('a')),
            (3, Sign::IndentTab),
            (5, Sign::SoftSpace),
            (7, Sign::Style(0)),
            (9, Sign::NoStyle),
            (11, Sign::Unknown),
            (13, Sign::PageEnd),
        ];
        assert_eq!(signs, expected);
    }
}
