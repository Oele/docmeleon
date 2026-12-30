//! How wide the letters are. A file says where each letter begins and not where it ends, and it has no blanks: only more room. So where
//! words end is found by how far each letter usually is from the next.

use docmeleon_core::{Budget, Error};

use crate::file::{File, Letter, Row, Settings};
use crate::letters::{Font, Inside, PARTED, is_of_keys};
use crate::lines::Cell;

const FONTS: usize = 8;
const CODES: usize = 128;
/// Letters are not wider, in 1/90 inch.
const MOST: usize = 64;
/// Letters of the usual width and wide ones.
const LOOKS: usize = 2;
/// So much room between two letters is a blank, also in a tight line. In a word it can be one more or less than usual.
pub(crate) const BLANK: i32 = 3;
/// How large the letters of a font are that nothing is known of, in tenths of 1/90 inch: 10 points.
const USUAL_SIZE: u32 = 125;

/// How often each letter is how far from the next.
struct Counts(Vec<u32>);

impl Counts {
    fn of(&self, font: usize, code: usize, look: usize) -> &[u32] {
        let from = ((font * CODES + code) * LOOKS + look) * MOST;
        &self.0[from..from + MOST]
    }
}

/// The fonts of a document, and how wide their letters are.
pub(crate) struct Widths {
    pub fonts: Vec<Font>,
    /// For each letter of each font, and also wide; with the room between letters.
    widths: Vec<u16>,
    /// How large the letters of each font are, in tenths of 1/90 inch.
    sizes: [Option<u32>; FONTS],
}

impl Widths {
    pub(crate) fn of(file: &File<'_>, settings: Settings, budget: &mut Budget) -> Result<Widths, Error> {
        let len = FONTS * CODES * LOOKS;
        budget.memory(len * MOST * size_of::<u32>())?;
        budget.work(file.to_bytes().len())?;
        let mut counts = Counts(vec![0; len * MOST]);
        let mut inside: [Inside; FONTS] = [[0; CODES]; FONTS];
        for row in file.rows() {
            let Row::Line(line) = row else { continue };
            let mut last: [Option<Letter>; 2] = [None; 2];
            for letter in line.letters().map_while(|letter| letter) {
                if let [_, Some(one)] = last
                    && usize::from(letter.distance) < MOST
                {
                    counts.0[place(&one) * MOST + usize::from(letter.distance)] += 1;
                }
                if let [Some(before), Some(one)] = last
                    && [before, letter]
                        .iter()
                        .all(|other| other.code.is_ascii_lowercase() && other.font == one.font)
                    && one.look & Cell::WIDE == 0
                    && one.distance.max(letter.distance) < NEAR
                {
                    inside[usize::from(one.font)][usize::from(one.code)] += 1;
                }
                last = [last[1], Some(letter)];
            }
        }
        let fonts: Vec<Font> = file
            .fonts()
            .iter()
            .zip(&inside)
            .map(|(name, inside)| Font::new(name, is_of_keys(inside)))
            .collect();
        let blank: u32 = settings.blank.clamp(3, 12).into();
        let mut widths = Widths { fonts, widths: vec![0; len], sizes: [None; FONTS] };
        for font in 0..FONTS {
            widths.measure(font, &counts, blank, settings.spacing.into());
        }
        Ok(widths)
    }

    /// Finds how wide the letters of a font are: as near as they come to the next one, unless that is much more than such a letter
    /// usually is. Then it always had a blank behind it, as a comma does.
    fn measure(&mut self, font: usize, counts: &Counts, blank: u32, spacing: u32) {
        /// So often must a letter be in the text to tell by itself how wide it is.
        const OFTEN: u32 = 8;
        /// Of so many letters the one in the middle tells something of all.
        const ENOUGH: usize = 4;
        let letters: Vec<Option<char>> = (0..CODES as u8).map(|code| self.fonts[font].letter(code)).collect();
        // What some letters tell, and of that what is in the middle.
        let middle = |is_one: &dyn Fn(char) -> bool, tell: &dyn Fn(u32, u32) -> u32| {
            let mut told: Vec<u32> = (0..CODES)
                .filter(|&code| letters[code].is_some_and(is_one))
                .filter_map(|code| {
                    let (width, count) = nearest(counts.of(font, code, 0), 3)?;
                    (count as usize >= ENOUGH).then(|| tell(width, share(letters[code])))
                })
                .collect();
            told.sort_unstable();
            (told.len() >= ENOUGH).then(|| told[told.len() / 2])
        };
        let width = |width: u32, _| width;
        let size = middle(&char::is_alphabetic, &|width, share| {
            divide(width.saturating_sub(spacing).max(1) * 10_000, share)
        });
        // Of a typewriter's font all letters are as wide: six tenths of the size.
        let same = middle(&|letter| "ijltfrI".contains(letter), &width)
            .zip(middle(&|letter| "aeounsd".contains(letter), &width))
            .filter(|(narrow, other)| narrow * 5 >= other * 4)
            .map(|(_, other)| other);
        self.sizes[font] = same.map(|same| same.saturating_sub(spacing) * 100 / 6).or(size);
        let size = size.unwrap_or(USUAL_SIZE);
        let more = (blank / 2).max(2);
        for code in 0..CODES {
            let expected = same.unwrap_or(divide(share(letters[code]) * size, 10_000) + spacing);
            let mut before = expected;
            for look in 0..LOOKS {
                let (expected, more) = if look == 0 { (expected, more) } else { (2 * before, 2 * more) };
                // How much wider it can be than expected if it is there a few times, and if it is there often.
                let more = match letters[code] {
                    Some(letter) if letter.is_uppercase() => Some([more + 1, MOST as u32]),
                    Some(letter) if letter.is_alphanumeric() => Some([more, MOST as u32]),
                    None => Some([more, MOST as u32]),
                    // Others stand close to these.
                    Some('(' | '[' | '{' | '„' | '«' | '-' | '/' | '–') => Some([more, more * 3 / 2]),
                    Some(_) => None,
                };
                before = match (nearest(counts.of(font, code, look), (expected / 2).max(2)), more) {
                    (Some((width, count)), Some([few, often])) => {
                        let more = if count >= OFTEN { often } else { few };
                        if width <= expected + more { width } else { expected }
                    }
                    (Some((width, _)), None) => width.min(expected),
                    (None, _) => expected,
                };
                self.widths[(font * CODES + code) * LOOKS + look] = before as u16;
            }
        }
        // Digits are as wide as each other, but for the 1. One that is wider always had a blank behind it, as in "- 5 -".
        const NEARLY: u16 = 3;
        let digits: Vec<(usize, char)> = (0..CODES)
            .filter_map(|code| Some((code, letters[code]?)))
            .filter(|(_, letter)| letter.is_ascii_digit())
            .collect();
        for look in 0..LOOKS {
            let place = |code: usize| (font * CODES + code) * LOOKS + look;
            let others = digits.iter().filter(|(_, letter)| *letter != '1');
            let mut others: Vec<u16> = others.map(|&(code, _)| self.widths[place(code)]).collect();
            others.sort_unstable();
            let Some(&usual) = others.get(others.len() / 2) else { continue };
            for &(code, _) in &digits {
                let width = &mut self.widths[place(code)];
                if *width > usual + NEARLY * (look as u16 + 1) {
                    *width = usual;
                }
            }
        }
    }

    /// How wide a letter is, with the room between letters.
    pub(crate) fn width(&self, letter: &Letter) -> i32 {
        self.widths[place(letter)].into()
    }

    /// How large the letters of a font are, in tenths of 1/90 inch, as far as their widths tell it.
    pub(crate) fn size(&self, font: u8) -> Option<u32> {
        self.sizes.get(usize::from(font)).copied().flatten()
    }
}

/// Rounded to the nearest whole number.
fn divide(one: u32, other: u32) -> u32 {
    (one + other / 2) / other
}

/// Which of all letters of all fonts it is, wide ones apart.
fn place(letter: &Letter) -> usize {
    let [font, code] = [usize::from(letter.font) % FONTS, usize::from(letter.code) % CODES];
    (font * CODES + code) * LOOKS + usize::from(letter.look & Cell::WIDE != 0)
}

/// Letters of a word are not farther apart.
const NEAR: u16 = 16;

/// How far a letter usually is from the next one in a word, if that is `least` or more, and how often it has a next one at all.
fn nearest(counts: &[u32], least: u32) -> Option<(u32, u32)> {
    /// In a word it may be so much nearer, for the writer can move letters.
    const NEARER: usize = 3;
    let sum: u32 = counts.iter().sum();
    let enough = (sum / 10).max(1);
    let from = (least as usize..counts.len()).find(|&at| {
        let next = counts.get(at + 1).copied().unwrap_or_default();
        counts[at] > 0 && counts[at] + next >= enough
    })?;
    let near = from..counts.len().min(from + NEARER + 1);
    let at = near.rev().max_by_key(|&at| counts[at])?;
    Some((at as u32, sum))
}

/// How wide a letter usually is, in thousandths of the size.
fn share(letter: Option<char>) -> u32 {
    match letter {
        Some(
            'i' | 'j' | 'l' | 'ɪ' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' | '`' | '´' | 'ˈ' | 'ˌ' | 'ː',
        ) => 270,
        Some('f' | 't' | 'r' | 'I' | '(' | ')' | '[' | ']' | '{' | '}') => 390,
        Some('-' | '"' | '+' | '=' | '<' | '>' | PARTED) => 480,
        Some('s' | 'c' | 'z' | 'k' | 'v' | 'x' | 'y' | 'J' | '1' | '*' | '?') => 500,
        Some('L' | 'F' | 'E' | 'T' | 'P' | 'S' | 'B' | 'R' | 'X' | 'Y' | 'K' | '&') => 620,
        Some('w' | 'G' | 'O' | 'Q' | 'Ö') => 740,
        Some('m' | 'M' | 'W' | 'Ж' | 'Щ' | 'Ш' | 'ж' | 'щ' | 'ш' | 'Ф' | 'Ю') => 850,
        Some(letter) if letter.is_uppercase() => 690,
        _ => 550,
    }
}
