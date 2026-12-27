//! Characters and how they look.

use super::*;

/// The print controls that are switched on and off, with their bits.
const BOLD: u8 = 1;
const UNDERLINE: u8 = 2;
const ITALIC: u8 = 4;
const SUPER: u8 = 8;
const SUB: u8 = 16;
const STRIKE: u8 = 32;
const CONTROLS: [(u8, u8); 6] =
    [(BOLD, 0x02), (UNDERLINE, 0x13), (ITALIC, 0x19), (SUPER, 0x14), (SUB, 0x16), (STRIKE, 0x18)];

/// What letters look like, as WordStar says it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Look {
    pub(super) controls: u8,
    /// The spaces between underlined words have the line too.
    pub(super) underlines_spaces: bool,
    /// The number of the font, how high it is in twips, and whether its codes are signs.
    font: u16,
    height: u16,
    has_signs: bool,
    color: u8,
}

impl Look {
    /// That of a text in which nothing is said, but for its set of characters.
    pub(super) fn first() -> Look {
        Look { font: fonts::COURIER, height: 240, ..Look::default() }
    }

    /// The same with the print controls of another.
    pub(super) fn with(self, other: Look) -> Look {
        Look { controls: other.controls, underlines_spaces: other.underlines_spaces, ..self }
    }

    pub(super) fn is_underlined(self) -> bool {
        self.controls & UNDERLINE != 0
    }

    fn word(self, page: u16) -> Font {
        let word = fonts::word(self.font, page == LATIN && !self.has_signs);
        let typestyle = if self.has_signs { word | fonts::SIGNS } else { word };
        Font { width: fonts::width(word, self.height), height: self.height, typestyle }
    }

    /// How wide a letter is about, in 1/1800 inch.
    pub(super) fn width(self, letter: Letter) -> i64 {
        let byte = if let Letter::Plain(byte) = letter { byte } else { b'n' };
        fonts::letter_width(self.font, self.height, byte)
    }
}

impl Out {
    /// Writes what changes the look into this one.
    pub(super) fn change(&mut self, to: Look, page: u16, out: &mut Vec<u8>) {
        let from = std::mem::replace(&mut self.look, to);
        // What ends does so before anything starts.
        for controls in [from.controls & !to.controls, to.controls & !from.controls] {
            out.extend(CONTROLS.iter().filter(|(bit, _)| controls & bit != 0).map(|&(_, code)| code));
        }
        let word = |font: Font| [font.width, font.height, font.typestyle].map(u16::to_le_bytes).concat();
        let is_other = (from.font, from.height, from.has_signs) != (to.font, to.height, to.has_signs);
        // The later set is only there with a font that has it.
        let needs_set = page == LATIN && !std::mem::replace(&mut self.has_set, true);
        if is_other || needs_set {
            let data = [word(to.word(page)), word(from.word(page))].concat();
            put_sequence(2, &data, out);
        }
        if from.color != to.color {
            put_sequence(1, &[to.color, from.color], out);
        }
    }
}

impl<'a> Writer<'a> {
    /// The set of characters that has more of the letters of a document: the one that every version has, if it is the same.
    pub(super) fn best_page(&mut self) -> Result<u16, Error> {
        let mut texts = Vec::new();
        let document = self.document;
        let bands = |section: &'a Section| {
            [&section.headers, &section.footers].map(|bands| [&bands.other, &bands.even, &bands.first])
        };
        let of_sections = document.sections.iter().flat_map(|section| {
            bands(section).into_iter().flatten().flatten().chain(std::iter::once(&section.blocks))
        });
        texts.extend(of_sections.chain(document.notes.iter().map(|note| &note.blocks)));
        self.budget.memory(texts.len() * size_of::<&Vec<Block>>())?;
        let mut missing = [0usize; 2];
        for blocks in texts {
            self.count_letters(blocks, &mut missing)?;
        }
        Ok(if missing[1] < missing[0] { LATIN } else { PC })
    }

    fn count_letters(&mut self, blocks: &[Block], missing: &mut [usize; 2]) -> Result<(), Error> {
        self.enter()?;
        for block in blocks {
            self.budget.work(1)?;
            match block {
                Block::Paragraph(p) => {
                    for inline in p.typed_label().iter().chain(&p.inlines) {
                        let InlineKind::Text(text) = &inline.kind else { continue };
                        self.budget.work(text.len())?;
                        for c in text.chars().filter(|c| !c.is_ascii()) {
                            for (count, page) in missing.iter_mut().zip([PC, LATIN]) {
                                *count += usize::from(!self.sets.has(c, page));
                            }
                        }
                    }
                }
                Block::Table(table) => {
                    for cell in table.rows.iter().flat_map(|row| &row.cells) {
                        self.count_letters(&cell.blocks, missing)?;
                    }
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// The look of characters. What WordStar does not have is counted if `is_shown`.
    pub(super) fn look(
        &mut self,
        own: &CharProps,
        style: Option<StyleId>,
        paragraph: Option<StyleId>,
        is_shown: bool,
    ) -> Look {
        let mut props = own.clone();
        for style in [style, paragraph].into_iter().flatten() {
            if let Some((chars, _)) = self.full.get(style.0 as usize) {
                props = props.over(chars);
            }
        }
        let props = props.over(&self.document.default_chars);
        let size = props.size.unwrap_or(crate::read::SIZE);
        // From two points to the most that fits.
        let height = size.in_units(Unit::TWIP).clamp(40, 32_000) as u16;
        let found = props.font.as_deref().map_or(Some((fonts::COURIER, true)), fonts::number);
        let (font, is_same) = found.unwrap_or((fonts::TIMES, false));
        let underline = props.underline.unwrap_or_default();
        let strike = props.strike.unwrap_or_default();
        let position = props.position.unwrap_or_default();
        let raised = match position {
            Position::Super => 1,
            Position::Sub => -1,
            Position::Raised(by) => by.smallest().signum(),
            Position::Normal => 0,
        };
        let bits = [
            (props.bold == Some(true), BOLD),
            (props.italic == Some(true), ITALIC),
            (underline != Underline::None, UNDERLINE),
            (strike != Strike::None, STRIKE),
            (raised > 0, SUPER),
            (raised < 0, SUB),
        ];
        let [ink, paper] = [props.color, props.background].map(|color| match color {
            Some(Color::Rgb(color)) => Some(color),
            _ => None,
        });
        let is_inverse = ink == Some(Rgb::WHITE) && paper == Some(Rgb::BLACK);
        let color = if is_inverse { fonts::WHITE_ON_BLACK } else { ink.map_or(0, fonts::nearest_color) };
        let look = Look {
            controls: bits.into_iter().filter(|bit| bit.0).map(|bit| bit.1).sum(),
            underlines_spaces: underline != Underline::None && underline != Underline::Words,
            font,
            height,
            has_signs: false,
            color,
        };
        if !is_shown {
            return look;
        }
        if !is_same {
            self.lose(What::Font, How::Replaced);
        }
        let is_nearly = [
            size != Length::twips(height.into()),
            !matches!(underline, Underline::None | Underline::Single | Underline::Words),
            !matches!(strike, Strike::None | Strike::Single),
            matches!(position, Position::Raised(by) if by != Length::ZERO),
            !is_inverse && ink.is_some() && ink != fonts::color(color),
        ];
        for _ in is_nearly.into_iter().filter(|&is| is) {
            self.lose(What::CharacterFormat, How::Approximated);
        }
        let is_gone = [
            props.outline == Some(true),
            props.shadow == Some(true),
            props.capitals.is_some_and(|capitals| capitals != Capitals::None),
            props.hidden == Some(true),
            !is_inverse && paper.is_some(),
            props.spacing.is_some_and(|spacing| spacing != Length::ZERO),
        ];
        for _ in is_gone.into_iter().filter(|&is| is) {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        if props.language.is_some() {
            self.lose(What::Language, How::Dropped);
        }
        look
    }

    /// Adds a text to the pieces, with codes that only a font of signs shows in such a font.
    pub(super) fn text(&mut self, text: &str, look: Look, out: &mut Vec<Piece>) -> Result<(), Error> {
        self.budget.memory(text.len() * 4 * size_of::<Letter>() + size_of::<Piece>())?;
        self.budget.work(text.len())?;
        let is_sign = |c: char| matches!(c, '\u{f021}'..='\u{f0ff}');
        for part in text.split_inclusive(is_sign) {
            let letters = part.trim_end_matches(is_sign);
            let plain = self.letters(letters.chars());
            add(out, plain, look);
            for c in part[letters.len()..].chars() {
                let byte = c as u32 as u8;
                let letter = if byte < 0x7f { Letter::Plain(byte) } else { Letter::Extended(byte) };
                add(out, vec![letter], Look { has_signs: true, ..look });
            }
        }
        Ok(())
    }

    /// The letters of a text in the document's set, with a question mark for each that is not in it.
    pub(super) fn letters(&mut self, text: impl Iterator<Item = char>) -> Vec<Letter> {
        let mut out = Vec::with_capacity(text.size_hint().0);
        for c in text {
            if let Some(letter) = self.sets.letter(c, self.page) {
                out.push(letter);
                continue;
            }
            match letters::nearly(c) {
                Some(some) => {
                    out.extend(some.bytes().map(Letter::Plain));
                    self.lose(What::Character, How::Approximated);
                }
                None => {
                    out.push(Letter::Plain(b'?'));
                    self.lose(What::Character, How::Replaced);
                }
            }
        }
        out
    }
}

/// Adds letters to the pieces, to the last one if it looks the same.
fn add(out: &mut Vec<Piece>, letters: Vec<Letter>, look: Look) {
    match out.last_mut() {
        Some(Piece::Text(text, last)) if *last == look => text.extend(letters),
        _ if letters.is_empty() => {}
        _ => out.push(Piece::Text(letters, look)),
    }
}
