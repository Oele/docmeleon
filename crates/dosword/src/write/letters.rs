//! Characters and how they look.

use docmeleon_text::Info;

use super::*;

/// The sets of DOS that Word 5.5 and 6 were sold with, the most common one first.
const PAGES: [u16; 10] = [437, 850, 852, 860, 863, 865, 866, 857, 861, 737];

/// What stands for a line and for a hyphen that parts no word until all of the paragraph is there. In a file they are one code.
const LINE: u8 = b'\n';
const HYPHEN: u8 = b'\r';

/// The set of DOS that has the most of the letters in a document.
pub(super) fn code_page(document: &Document, budget: &mut Budget) -> Result<u16, Error> {
    let mut found = Found { letters: HashMap::new(), budget, depth: 0 };
    for section in &document.sections {
        for bands in [&section.headers, &section.footers] {
            for blocks in [&bands.other, &bands.even, &bands.first].into_iter().flatten() {
                found.blocks(blocks)?;
            }
        }
        found.blocks(&section.blocks)?;
    }
    for note in &document.notes {
        found.blocks(&note.blocks)?;
    }
    let Info { title, author, keywords, comment, .. } = &document.info;
    for text in [title, author, keywords, comment].into_iter().flatten() {
        found.text(text)?;
    }
    let has = |page: u16| {
        let known = found.letters.iter().filter(|(c, _)| matches!(code(**c, page), Code::Byte(_)));
        known.map(|(_, count)| count).sum::<u64>()
    };
    Ok(PAGES.into_iter().min_by_key(|&page| std::cmp::Reverse(has(page))).unwrap_or(PAGES[0]))
}

/// Adds a letter where nothing else than letters can be, and says what was lost.
pub(super) fn plain(c: char, page: u16, out: &mut Vec<u8>) -> Option<How> {
    match code(c, page) {
        Code::Byte(byte @ b' '..) => out.push(byte),
        Code::Byte(byte::SOFT_HYPHEN) | Code::Nothing => return Some(How::Dropped),
        Code::Byte(_) => {
            out.push(b'-');
            return Some(How::Approximated);
        }
        Code::Nearly(bytes) => {
            out.extend(bytes.iter().filter(|byte| **byte >= b' '));
            return Some(How::Approximated);
        }
        Code::Unmarked(letter) => {
            out.push(letter);
            return Some(How::Approximated);
        }
        Code::Unknown => {
            out.push(b'?');
            return Some(How::Replaced);
        }
    }
    None
}

/// How often there is each letter that not all sets have.
struct Found<'b> {
    letters: HashMap<char, u64>,
    budget: &'b mut Budget,
    depth: usize,
}

impl Found<'_> {
    fn text(&mut self, text: &str) -> Result<(), Error> {
        self.budget.work(1 + text.len())?;
        for c in text.chars().filter(|c| !c.is_ascii()) {
            *self.letters.entry(c).or_default() += 1;
        }
        Ok(())
    }

    fn blocks(&mut self, blocks: &[Block]) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)?;
        for block in blocks {
            self.budget.work(1)?;
            match block {
                Block::Paragraph(p) => {
                    self.inlines(p.typed_label())?;
                    self.inlines(&p.inlines)?;
                }
                Block::Table(table) => {
                    for cell in table.rows.iter().flat_map(|row| &row.cells) {
                        self.blocks(&cell.blocks)?;
                    }
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn inlines(&mut self, inlines: &[Inline]) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)?;
        for inline in inlines {
            match &inline.kind {
                InlineKind::Text(text) => self.text(text)?,
                InlineKind::Field(field) => self.inlines(&field.result)?,
                _ => {}
            }
        }
        self.depth -= 1;
        Ok(())
    }
}

/// Letters with marks, by the letter without.
const MARKED: [(u8, &str); 38] = [
    (b'A', "ÀÁÂÃÄÅĀĂĄ"),
    (b'C', "ÇĆĈĊČ"),
    (b'D', "ĎĐ"),
    (b'E', "ÈÉÊËĒĔĖĘĚ"),
    (b'G', "ĜĞĠĢ"),
    (b'H', "ĤĦ"),
    (b'I', "ÌÍÎÏĨĪĬĮİ"),
    (b'J', "Ĵ"),
    (b'K', "Ķ"),
    (b'L', "ĹĻĽŁ"),
    (b'N', "ÑŃŅŇ"),
    (b'O', "ÒÓÔÕÖŌŎŐØ"),
    (b'R', "ŔŖŘ"),
    (b'S', "ŚŜŞŠ"),
    (b'T', "ŢŤŦ"),
    (b'U', "ÙÚÛÜŨŪŬŮŰŲ"),
    (b'W', "Ŵ"),
    (b'Y', "ÝŶŸ"),
    (b'Z', "ŹŻŽ"),
    (b'a', "àáâãäåāăą"),
    (b'c', "çćĉċč"),
    (b'd', "ďđ"),
    (b'e', "èéêëēĕėęě"),
    (b'g', "ĝğġģ"),
    (b'h', "ĥħ"),
    (b'i', "ìíîïĩīĭįı"),
    (b'j', "ĵ"),
    (b'k', "ķ"),
    (b'l', "ĺļľł"),
    (b'n', "ñńņň"),
    (b'o', "òóôõöōŏőø"),
    (b'r', "ŕŗř"),
    (b's', "śŝşš"),
    (b't', "ţťŧ"),
    (b'u', "ùúûüũūŭůűų"),
    (b'w', "ŵ"),
    (b'y', "ýÿŷ"),
    (b'z', "źżž"),
];

/// What stands for a character in a file.
enum Code {
    Byte(u8),
    /// Something that looks nearly the same.
    Nearly(&'static [u8]),
    /// The same letter without its marks.
    Unmarked(u8),
    /// It cannot be seen.
    Nothing,
    Unknown,
}

impl Writer<'_> {
    /// The look of characters. What Word does not have is counted if `is_shown`.
    pub(super) fn look(
        &mut self,
        own: &CharProps,
        style: Option<StyleId>,
        paragraph: Option<StyleId>,
        is_shown: bool,
    ) -> Look {
        let of_style = |id: Option<StyleId>| self.full.get(id?.0 as usize).map(|full| &full.0);
        let is_plain = |id| of_style(id).is_none_or(|chars| *chars == CharProps::default());
        let number = style.and_then(|id| self.style_numbers.get(id.0 as usize).copied().flatten());
        if let Some(number) = number {
            let is_words = of_style(style) == Some(&names::looks(number).0);
            if *own == CharProps::default() && is_words && is_plain(paragraph) && self.is_usual {
                return Look { style: number, ..Look::default() };
            }
        }
        let mut props = own.clone();
        for style in [style, paragraph] {
            if let Some(chars) = of_style(style) {
                props = props.over(chars);
            }
        }
        let props = props.over(&self.document.default_chars);
        if number.is_some() && is_shown {
            self.lose(What::Style, How::Dropped);
        }
        let look = self.said(&props, is_shown);
        // Where nothing is said, the style sheet says it.
        if (Look { is_styled: true, ..look }) == Look::default() { Look::default() } else { look }
    }

    fn said(&mut self, props: &CharProps, is_shown: bool) -> Look {
        let own_size = props.size.unwrap_or(USUAL_SIZE);
        let size = own_size.in_units(Unit::HALF_POINT).clamp(2, 254) as u8;
        let underline = props.underline.unwrap_or_default();
        let position = props.position.unwrap_or_default();
        let (color, is_that_color) = match props.color {
            Some(Color::Rgb(color)) => names::color_number(color),
            _ => (0, true),
        };
        let look = Look {
            is_styled: false,
            style: 0,
            bold: props.bold == Some(true),
            italic: props.italic == Some(true),
            font: self.font(props.font.as_deref().unwrap_or(USUAL_FONT), is_shown),
            size,
            underline: !matches!(underline, Underline::None | Underline::Double),
            double_underline: underline == Underline::Double,
            strike: props.strike.is_some_and(|strike| strike != Strike::None),
            capitals: match props.capitals.unwrap_or_default() {
                docmeleon_text::Capitals::All => Capitals::All,
                docmeleon_text::Capitals::Small => Capitals::Small,
                _ => Capitals::None,
            },
            hidden: props.hidden == Some(true),
            // How far does not matter: Word only looks at the direction.
            raised: match position {
                Position::Normal => 0,
                Position::Super => RAISED,
                Position::Sub => -RAISED,
                Position::Raised(by) => RAISED * by.smallest().signum() as i8,
            },
            color,
            ..Look::default()
        };
        if !is_shown {
            return look;
        }
        let is_nearly = [
            own_size != Length::new(size.into(), Unit::HALF_POINT),
            !matches!(underline, Underline::None | Underline::Single | Underline::Double),
            matches!(position, Position::Raised(by) if by != Length::ZERO),
            props.strike.is_some_and(|strike| !matches!(strike, Strike::None | Strike::Single)),
            !is_that_color,
        ];
        for _ in is_nearly.into_iter().filter(|&is| is) {
            self.lose(What::CharacterFormat, How::Approximated);
        }
        let is_gone = [
            props.outline == Some(true),
            props.shadow == Some(true),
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

    /// The number of a font. That there is another in its place is told once.
    fn font(&mut self, name: &str, is_shown: bool) -> u16 {
        let name = name.trim();
        if let Some((number, is_told)) = self.fonts.get_mut(name) {
            let is_new = is_shown && !std::mem::replace(is_told, *is_told || is_shown);
            let number = *number;
            if is_new {
                self.lose(What::Font, How::Approximated);
            }
            return number;
        }
        let (number, is_same) = names::font_number(name);
        self.fonts.insert(name.to_owned(), (number, is_same || is_shown));
        if !is_same && is_shown {
            self.lose(What::Font, How::Approximated);
        }
        number
    }

    pub(super) fn text(&mut self, text: &str, look: Look, out: &mut Vec<Piece>) {
        if look.is_styled || !names::has_signs(System::Dos, look.font) {
            return self.letters(text, look, out);
        }
        // Every code of this font is a sign, so letters are in another one.
        let is_sign = |c: char| matches!(c, '\u{f021}'..='\u{f0fe}');
        for part in text.split_inclusive(is_sign) {
            let letters = part.trim_end_matches(is_sign);
            if letters.trim_matches(' ').is_empty() {
                add(out, letters.as_bytes(), look);
            } else {
                self.lose(What::Font, How::Replaced);
                let (font, _) = names::font_number(USUAL_FONT);
                self.letters(letters, Look { font, ..look }, out);
            }
            let signs = part[letters.len()..].chars().map(|c| (u32::from(c) - 0xf000) as u8);
            add(out, &signs.collect::<Vec<_>>(), look);
        }
    }

    /// Gives lines and hyphens that part no word the code for both. It is a line if there are more than two of them or if other lines
    /// are beside it, and a hyphen if not. What would be the other one becomes something that looks nearly the same.
    pub(super) fn settle_lines(&mut self, pieces: &mut [Piece]) -> Result<(), Error> {
        let bytes = |piece: &Piece| match piece {
            Piece::Text(text, _) => text.clone(),
            Piece::Note(_, byte, _) => vec![*byte],
            Piece::Count(..) => vec![byte::COUNT],
            Piece::Reference(..) => vec![byte::REFERENCE],
            Piece::Bookmark(_) => Vec::new(),
        };
        let is_one = |byte: &u8| matches!(*byte, LINE | HYPHEN);
        if !pieces.iter().any(|piece| matches!(piece, Piece::Text(text, _) if text.iter().any(is_one))) {
            return Ok(());
        }
        let mut all: Vec<u8> = pieces.iter().flat_map(bytes).collect();
        self.budget.work(4 * all.len())?;
        self.budget.memory(all.len())?;
        let page = self.code_page;
        let draws = |byte: Option<&u8>| {
            byte.is_some_and(|&byte| byte > 0x7f && charset::decode(page, &[byte]).chars().any(names::draws))
        };
        for wanted in [HYPHEN, LINE] {
            let mut start = 0;
            while let Some(first) = all[start..].iter().position(is_one).map(|at| at + start) {
                let len = all[first..].iter().take_while(|byte| is_one(byte)).count();
                let end = first + len;
                let is_line = len > 2 || draws(all[..first].last()) || draws(all.get(end));
                let is_line = is_line || wanted == HYPHEN && all[first..end].contains(&LINE);
                let code = match (wanted, is_line) {
                    (HYPHEN, true) => b'-',
                    (LINE, false) => byte::DASH,
                    _ => byte::HARD_HYPHEN,
                };
                for byte in all[first..end].iter_mut().filter(|byte| **byte == wanted) {
                    *byte = code;
                    if code != byte::HARD_HYPHEN {
                        self.lose(What::Character, How::Approximated);
                    }
                }
                start = end;
            }
        }
        let mut rest = &all[..];
        for piece in pieces {
            let (here, after) = rest.split_at(bytes(piece).len());
            if let Piece::Text(text, _) = piece {
                text.copy_from_slice(here);
            }
            rest = after;
        }
        Ok(())
    }

    fn letters(&mut self, text: &str, look: Look, out: &mut Vec<Piece>) {
        let mut here = Vec::with_capacity(text.len());
        for c in text.chars() {
            let how = match code(c, self.code_page) {
                Code::Byte(byte) => {
                    here.push(byte);
                    continue;
                }
                Code::Nearly(bytes) => {
                    here.extend_from_slice(bytes);
                    How::Approximated
                }
                Code::Unmarked(letter) => {
                    here.push(letter);
                    How::Approximated
                }
                Code::Nothing => How::Dropped,
                Code::Unknown => {
                    here.push(b'?');
                    How::Replaced
                }
            };
            self.lose(What::Character, how);
        }
        add(out, &here, look);
    }
}

fn code(c: char, page: u16) -> Code {
    match c {
        '\u{ad}' => return Code::Byte(byte::SOFT_HYPHEN),
        '—' => return Code::Byte(byte::DASH),
        '\u{2500}' => return Code::Byte(LINE),
        '\u{2011}' => return Code::Byte(HYPHEN),
        '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{300}'..='\u{36f}' => return Code::Nothing,
        _ => {}
    }
    if let Some(byte) = charset::encode_dos(page, c).or_else(|| names::sign_code(c)) {
        return Code::Byte(byte);
    }
    if let Some((letter, _)) = MARKED.iter().find(|(_, marked)| marked.contains(c)) {
        return Code::Unmarked(*letter);
    }
    Code::Nearly(match c {
        '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{3000}' => b" ",
        '‘' | '’' | '‛' | '′' => b"'",
        '‚' => b",",
        '“' | '”' | '„' | '‟' | '″' => b"\"",
        '‐' | '‒' | '–' | '−' => b"-",
        '…' => b"...",
        '‹' => b"<",
        '›' => b">",
        '×' => b"x",
        '€' => b"EUR",
        '™' => b"(TM)",
        '©' => b"(C)",
        '®' => b"(R)",
        'œ' => b"oe",
        'Œ' => b"OE",
        // A sign of a font that Word does not have, mostly the dot before an item of a list.
        '\u{f021}'..='\u{f0ff}' => &[7],
        _ => return Code::Unknown,
    })
}

/// How far letters are above the line, in half points, if they are.
const RAISED: i8 = 12;
