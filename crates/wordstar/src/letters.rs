//! Characters: those of ASCII, and those of the PC's two sets for the West.

use docmeleon_packing::charset;

/// The PC's own set, and the later one with more letters and fewer signs.
pub(crate) const PC: u16 = 437;
pub(crate) const LATIN: u16 = 850;

/// What the PC shows for the bytes below 0x20.
const SIGNS: [char; 32] = [
    ' ', '☺', '☻', '♥', '♦', '♣', '♠', '•', '◘', '○', '◙', '♂', '♀', '♪', '♫', '☼', '►', '◄', '↕', '‼', '¶',
    '§', '▬', '↨', '↑', '↓', '→', '←', '∟', '↔', '▲', '▼',
];

/// The character of a byte.
pub(crate) fn character(byte: u8, page: u16) -> char {
    match byte {
        0..0x20 => SIGNS[usize::from(byte)],
        0x7f => '⌂',
        // The set's own no-break space.
        0xff => '\u{a0}',
        _ => charset::decode(page, &[byte]).chars().next().unwrap_or(charset::UNKNOWN),
    }
}

/// How a character stands in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Letter {
    /// As a byte of ASCII or a control code.
    Plain(u8),
    /// As a byte of the PC's set, between two others.
    Extended(u8),
}

/// The bytes of the two sets from 0x80 on.
pub(crate) struct Sets([Vec<char>; 2]);

impl Sets {
    pub(crate) fn new() -> Sets {
        Sets([PC, LATIN].map(|page| (0x80..=0xff).map(|byte| character(byte, page)).collect()))
    }

    /// Whether a character is in one of the sets.
    pub(crate) fn has(&self, c: char, page: u16) -> bool {
        self.letter(c, page).is_some()
    }

    /// A character as a file has it.
    pub(crate) fn letter(&self, c: char, page: u16) -> Option<Letter> {
        match c {
            ' '..='~' => return Some(Letter::Plain(c as u8)),
            // A space that keeps two words together, and a place where a word may be parted.
            '\u{a0}' => return Some(Letter::Plain(0x0f)),
            '\u{ad}' => return Some(Letter::Plain(0x1e)),
            '⌂' => return Some(Letter::Extended(0x7f)),
            _ => {}
        }
        let set = &self.0[usize::from(page == LATIN)];
        let byte = set.iter().position(|&own| own == c).map(|at| at as u8 + 0x80);
        let sign = || SIGNS[1..].iter().position(|&own| own == c).map(|at| at as u8 + 1);
        byte.or_else(sign).map(Letter::Extended)
    }
}

/// Letters that say about the same as one that the sets do not have; nothing for one that shows nothing.
pub(crate) fn nearly(c: char) -> Option<&'static str> {
    Some(match c {
        '‘' | '’' | '‛' | '′' | '`' => "'",
        '‚' => ",",
        '“' | '”' | '„' | '‟' | '″' => "\"",
        '‹' => "<",
        '›' => ">",
        '‐' | '‑' | '‒' | '–' | '−' => "-",
        '—' | '―' => "--",
        '…' => "...",
        '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => " ",
        '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}' => "",
        '\u{300}'..='\u{36f}' | '\u{fe00}'..='\u{fe0f}' => "",
        '™' => "(TM)",
        '©' => "(C)",
        '®' => "(R)",
        '×' => "x",
        '€' => "EUR",
        'œ' => "oe",
        'Œ' => "OE",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        '◦' | '▪' | '■' | '●' | '‣' => "*",
        'Š' => "S",
        'š' => "s",
        'Ž' => "Z",
        'ž' => "z",
        'Ÿ' => "Y",
        'À' | 'Á' | 'Â' | 'Ã' => "A",
        'È' | 'Ê' | 'Ë' => "E",
        'Ì' | 'Í' | 'Î' | 'Ï' => "I",
        'Ò' | 'Ó' | 'Ô' | 'Õ' => "O",
        'Ù' | 'Ú' | 'Û' => "U",
        'Ý' => "Y",
        'Ø' => "O",
        'ã' => "a",
        'õ' => "o",
        'ø' => "o",
        'ý' => "y",
        _ => return None,
    })
}

/// The character that two make that are printed over each other, whichever comes first.
pub(crate) fn over(first: char, second: char) -> Option<char> {
    const VOWELS: &str = "aeiouAEIOU";
    const WITH: [(&[char], &str); 5] = [
        (&['`'], "àèìòùÀÈÌÒÙ"),
        (&['\'', '´'], "áéíóúÁÉÍÓÚ"),
        (&['^'], "âêîôûÂÊÎÔÛ"),
        (&['"', '¨'], "äëïöüÄËÏÖÜ"),
        (&['~'], "ã  õ Ã  Õ "),
    ];
    let one_way = |letter: char, mark: char| {
        let found = match (letter, mark) {
            ('c', ',') => 'ç',
            ('C', ',') => 'Ç',
            ('n', '~') => 'ñ',
            ('N', '~') => 'Ñ',
            ('o', '/') => 'ø',
            ('O', '/') => 'Ø',
            ('c', '/' | '|') => '¢',
            ('Y', '=') => '¥',
            ('=', '/') => '≠',
            ('a', '°') => 'å',
            ('A', '°') => 'Å',
            _ => {
                let at = VOWELS.find(letter)?;
                let row = WITH.iter().find(|with| with.0.contains(&mark))?.1;
                row.chars().nth(at).filter(|&c| c != ' ')?
            }
        };
        Some(found)
    };
    one_way(first, second).or_else(|| one_way(second, first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_comes_back() {
        let sets = Sets::new();
        for page in [PC, LATIN] {
            for byte in 1..=0xfeu8 {
                // Those of ASCII stand as themselves; 0xf0 and 0xf2 of the later set are the same as others.
                let c = character(byte, page);
                let expected = match c {
                    ' '..='~' => Letter::Plain(c as u8),
                    '\u{ad}' => Letter::Plain(0x1e),
                    _ => Letter::Extended(byte),
                };
                let found = sets.letter(c, page);
                let is_twice = matches!(found, Some(Letter::Extended(other)) if character(other, page) == c);
                assert!(found == Some(expected) || is_twice, "{byte:x} of {page}: {c:?} {found:?}");
            }
        }
        assert_eq!((sets.has('Ã', PC), sets.has('Ã', LATIN), sets.has('€', LATIN)), (false, true, false));
    }

    #[test]
    fn over_each_other() {
        assert_eq!(
            [over('e', '\''), over('"', 'u'), over('c', ','), over('o', '~')].map(Option::unwrap),
            ['é', 'ü', 'ç', 'õ']
        );
        assert_eq!([over('e', '~'), over('a', 'b'), over('x', '-')], [None; 3]);
    }
}
