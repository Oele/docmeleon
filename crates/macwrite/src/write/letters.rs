//! Characters and how they look.

use super::*;

impl<'a> Writer<'a> {
    /// The look of characters. What MacWrite does not have is counted if `is_shown`.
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
        let points = |size: Length| size.in_units(Unit::POINT).clamp(1, 127);
        let size = props.size.map_or(12, points);
        let found = props.font.as_deref().map(fonts::number);
        let (font, is_same) = found.unwrap_or(Some((fonts::GENEVA, true))).unwrap_or((fonts::GENEVA, false));
        let underline = props.underline.unwrap_or_default();
        let on = |is_on: Option<bool>, bit: u8| if is_on == Some(true) { bit } else { 0 };
        let mut style =
            on(props.bold, STYLE_BOLD) | on(props.italic, 2) | on(props.outline, 8) | on(props.shadow, 16);
        style |= if underline == Underline::None { 0 } else { 4 };
        let mut is_raised = false;
        style |= match props.position.unwrap_or_default() {
            Position::Normal => 0,
            Position::Super => 32,
            Position::Sub => 64,
            Position::Raised(by) => {
                is_raised = by != Length::ZERO;
                match by.cmp(&Length::ZERO) {
                    std::cmp::Ordering::Greater => 32,
                    std::cmp::Ordering::Less => 64,
                    std::cmp::Ordering::Equal => 0,
                }
            }
        };
        if !is_shown {
            return Look { from: 0, size: size as u8, style, font };
        }
        if !is_same {
            self.lose(What::Font, How::Replaced);
        }
        let is_nearly = [
            props.size.is_some_and(|own| own != Length::points(size)),
            !matches!(underline, Underline::None | Underline::Single),
            is_raised,
        ];
        for _ in is_nearly.into_iter().filter(|&is| is) {
            self.lose(What::CharacterFormat, How::Approximated);
        }
        let is_black =
            |color: Color| matches!(color, Color::Auto | Color::Rgb(Rgb { red: 0, green: 0, blue: 0 }));
        let is_gone = [
            props.strike.is_some_and(|strike| strike != Strike::None),
            props.capitals.is_some_and(|capitals| capitals != Capitals::None),
            props.hidden == Some(true),
            props.color.is_some_and(|color| !is_black(color)),
            props.background.is_some_and(|color| color != Color::Auto),
            props.spacing.is_some_and(|spacing| spacing != Length::ZERO),
        ];
        for _ in is_gone.into_iter().filter(|&is| is) {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        if props.language.is_some() {
            self.lose(What::Language, How::Dropped);
        }
        Look { from: 0, size: size as u8, style, font }
    }

    pub(super) fn text(&mut self, text: &str, look: Look, out: &mut Vec<Piece>) {
        if !fonts::has_signs(look.font) {
            let letters = self.letters(text, look.font);
            return add(out, letters, look);
        }
        // Every code of this font is a sign, so letters are in another one.
        let is_sign = |c: char| matches!(c, '\u{f021}'..='\u{f0ff}');
        for part in text.split_inclusive(is_sign) {
            let letters = part.trim_end_matches(is_sign);
            if letters.trim_matches(' ').is_empty() {
                let signs = self.letters(part, look.font);
                add(out, signs, look);
                continue;
            }
            self.lose(What::Font, How::Replaced);
            let plain = Look { font: fonts::GENEVA, ..look };
            for (part, look) in [(letters, plain), (&part[letters.len()..], look)] {
                let bytes = self.letters(part, look.font);
                add(out, bytes, look);
            }
        }
    }

    /// The bytes of a text in a font, with a question mark for each character that has none.
    pub(super) fn letters(&mut self, text: &str, font: u16) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len());
        for c in text.chars() {
            let sign = fonts::CHICAGO_SIGNS.iter().position(|&sign| sign == c && font == fonts::CHICAGO);
            let byte = match c {
                '\u{f021}'..='\u{f0ff}' if fonts::has_signs(font) => Some(c as u8),
                _ => sign.map(|at| 0x11 + at as u8).or_else(|| charset::mac_roman(c)),
            };
            if c == '€' {
                // It has the code that was another sign then.
                self.lose(What::Character, How::Approximated);
            }
            if let Some(byte) = byte {
                out.push(byte);
                continue;
            }
            match c {
                // A place where a word may be parted, and what only changes the character before it.
                '\u{ad}'
                | '\u{300}'..='\u{36f}'
                | '\u{200b}'..='\u{200f}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{1f3fb}'..='\u{1f3ff}' => self.lose(What::Character, How::Dropped),
                '\u{2011}' => {
                    out.push(b'-');
                    self.lose(What::Character, How::Approximated);
                }
                c if c.is_control() => self.lose(What::Character, How::Dropped),
                _ => {
                    out.push(b'?');
                    self.lose(What::Character, How::Replaced);
                }
            }
        }
        out
    }
}
