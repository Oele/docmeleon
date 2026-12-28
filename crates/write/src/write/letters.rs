//! Characters and how they look.

use super::*;

/// The letters for text in a font of signs that has none for it.
const PLAIN_FONT: &str = "Arial";

/// What stands for a character in a file.
enum Code {
    /// So many of these bytes.
    Bytes([u8; 2], usize),
    /// One that looks nearly the same.
    Nearly(u8),
    /// It cannot be seen.
    Nothing,
    Unknown,
}

impl<'a> Writer<'a> {
    /// The look of characters. What Write does not have is counted if `is_shown`.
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
        let half_points = |size: Length| size.in_units(Unit::HALF_POINT);
        let size = props.size.map_or(USUAL_SIZE, |size| half_points(size).clamp(2, 254) as u8);
        let underline = props.underline.unwrap_or_default();
        // Raised letters are smaller here too, by as much as Write does it.
        let (smaller, raised) = match props.position.unwrap_or_default() {
            Position::Normal => (size, 0),
            Position::Super => ((size - size.min(4)).max(size.min(8)), (i64::from(size) + 3) / 7),
            Position::Sub => ((size - size.min(4)).max(size.min(8)), -(i64::from(size) + 3) / 7),
            Position::Raised(by) => (size, half_points(by)),
        };
        let look = Look {
            bold: props.bold == Some(true),
            italic: props.italic == Some(true),
            underline: underline != Underline::None,
            is_page_number: false,
            font: self.font(props.font.as_deref().unwrap_or(USUAL_FONT)),
            size: smaller,
            raised: raised.clamp(-127, 127) as i8,
        };
        if !is_shown {
            return look;
        }
        let is_nearly = [
            props.size.is_some_and(|own| own != Length::new(size.into(), Unit::HALF_POINT)),
            !matches!(underline, Underline::None | Underline::Single),
            match props.position.unwrap_or_default() {
                Position::Normal => false,
                Position::Super | Position::Sub => true,
                Position::Raised(by) => by != Length::new(look.raised.into(), Unit::HALF_POINT),
            },
        ];
        for _ in is_nearly.into_iter().filter(|&is| is) {
            self.lose(What::CharacterFormat, How::Approximated);
        }
        let is_black =
            |color: Color| matches!(color, Color::Auto | Color::Rgb(Rgb { red: 0, green: 0, blue: 0 }));
        let is_gone = [
            props.strike.is_some_and(|strike| strike != Strike::None),
            props.outline == Some(true),
            props.shadow == Some(true),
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
        look
    }

    /// The look of text that nothing is said of.
    pub(super) fn usual(&mut self) -> Look {
        self.look(&CharProps::default(), None, None, false)
    }

    /// The number of a font in the file.
    fn font(&mut self, name: &str) -> u16 {
        let name = name.trim();
        if let Some(&number) = self.font_numbers.get(name) {
            return number;
        }
        let fonts = &mut self.out.fonts;
        // Text has 9 bits for the number of its font, and a name is at most 31 letters long in Windows.
        let set = windows_font::character_set(name).unwrap_or(charset::WINDOWS_WEST);
        let mut bytes = Some(Vec::new());
        for c in name.chars() {
            let encoded = charset::encode(set, c);
            bytes = bytes.zip(encoded).map(|(all, (c, len)): (Vec<u8>, _)| [&all[..], &c[..len]].concat());
        }
        let bytes = bytes.filter(|bytes| (1..64).contains(&bytes.len()));
        let number = match bytes {
            Some(bytes) if fonts.len() < 511 => {
                fonts.push(Font { family: family(name), name: Cow::Owned(bytes) });
                fonts.len() as u16 - 1
            }
            _ => {
                self.lose(What::Font, How::Replaced);
                if name == PLAIN_FONT { 0 } else { self.font(PLAIN_FONT) }
            }
        };
        self.font_numbers.insert(name.to_owned(), number);
        number
    }

    pub(super) fn text(&mut self, text: &str, look: Look, out: &mut Vec<Piece>) {
        let (name, _) = windows_font::name(&self.out.fonts[usize::from(look.font)].name);
        if !windows_font::has_signs(&name) {
            return self.letters(text, look, &name, out);
        }
        // Every code of this font is a sign, so letters are in another one.
        let is_sign = |c: char| matches!(c, '\u{f021}'..='\u{f0ff}');
        for part in text.split_inclusive(is_sign) {
            let letters = part.trim_end_matches(is_sign);
            if letters.trim_matches(' ').is_empty() {
                self.letters(part, look, &name, out);
                continue;
            }
            self.lose(What::Font, How::Replaced);
            let plain = Look { font: self.font(PLAIN_FONT), ..look };
            self.letters(letters, plain, PLAIN_FONT, out);
            self.letters(&part[letters.len()..], look, &name, out);
        }
    }

    /// Adds letters of a font. Those of other countries are in the font that Windows has for them.
    fn letters(&mut self, text: &str, look: Look, name: &str, out: &mut Vec<Piece>) {
        let set = windows_font::character_set(name).unwrap_or(charset::WINDOWS_WEST);
        let mut other: Option<(Look, u16)> = None;
        let mut here = Vec::new();
        for c in text.chars() {
            let code = code(c, set);
            if matches!(code, Code::Unknown) {
                // The font of the letter before it often has this one too.
                let known = other.and_then(|(look, set)| Some((look, set, charset::encode(set, c)?)));
                let found = known.or_else(|| {
                    let mut fonts = windows_font::elsewhere(name);
                    let (name, set, bytes) =
                        fonts.find_map(|(name, set)| Some((name, set, charset::encode(set, c)?)))?;
                    Some((Look { font: self.font(&name), ..look }, set, bytes))
                });
                if let Some((there, set, (bytes, len))) = found {
                    add(out, &std::mem::take(&mut here), look);
                    if out.last().is_none_or(|last| last.look() != Some(there)) {
                        self.lose(What::Font, How::Replaced);
                    }
                    add(out, &bytes[..len], there);
                    other = Some((there, set));
                    continue;
                }
            }
            let (bytes, len, how) = match code {
                Code::Bytes(bytes, len) => (bytes, len, None),
                Code::Nearly(byte) => ([byte, 0], 1, Some(How::Approximated)),
                Code::Nothing => ([0; 2], 0, Some(How::Dropped)),
                Code::Unknown => (*b"? ", 1, Some(How::Replaced)),
            };
            here.extend_from_slice(&bytes[..len]);
            if let Some(how) = how {
                self.lose(What::Character, how);
            }
        }
        add(out, &here, look);
    }
}

/// The bytes of a character in a set.
fn code(c: char, set: u16) -> Code {
    match c {
        ' '..='~' => Code::Bytes([c as u8, 0], 1),
        '\u{ad}' => Code::Bytes([byte::SOFT_HYPHEN, 0], 1),
        '\u{f021}'..='\u{f0ff}' => Code::Bytes([(u32::from(c) - 0xf000) as u8, 0], 1),
        '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' => Code::Nothing,
        _ => match charset::encode(set, c) {
            Some((bytes, len)) => Code::Bytes(bytes, len),
            None => match c {
                '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{3000}' => Code::Nearly(b' '),
                '\u{2010}' | '\u{2011}' | '\u{2212}' => Code::Nearly(b'-'),
                '\u{2028}' | '\u{2029}' => Code::Nearly(b' '),
                _ => Code::Unknown,
            },
        },
    }
}

/// What sort of letters a font has, as Windows numbers them. It is for computers that do not have the font.
fn family(name: &str) -> u8 {
    let name = name.to_ascii_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    if has(&["courier", "mono", "console", "typewriter", "terminal", "fixed"]) {
        0x30
    } else if has(&["arial", "helv", "sans", "swiss", "verdana", "tahoma", "calibri", "geneva", "univers"]) {
        0x20
    } else if has(&["times", "tms", "roman", "serif", "georgia", "garamond", "bookman", "palatino", "schlbk"])
    {
        0x10
    } else if has(&["script", "chancery"]) {
        0x40
    } else {
        0
    }
}
