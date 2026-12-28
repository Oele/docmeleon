//! The tables at the start of a file: fonts, colours and styles.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Color, Error, How, Length, Rgb, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment, Borders, Capitals, CharProps, LineSpacing, Own, ParaProps, Position, Strike, Style, StyleId,
    StyleKind, Underline,
};
use docmeleon_word::read::room;
use docmeleon_word::read::signs::has_signs;

use crate::{NAME, kept};

use super::Reader;

/// A font of the font table.
#[derive(Clone, Debug, Default)]
pub(super) struct Font {
    pub(super) name: Arc<str>,
    /// Its character set, if it is not the document's.
    pub(super) page: Option<u16>,
    /// Its codes stand for signs that only it knows.
    pub(super) has_signs: bool,
    /// It is the one of the document's theme for some letters.
    pub(super) is_of_theme: bool,
}

/// A style as the file has it.
#[derive(Clone, Debug, Default)]
pub(super) struct Entry {
    pub(super) name: String,
    pub(super) is_named: bool,
    number: i32,
    kind: StyleKind,
    /// It is of a kind that the model does not have.
    is_other: bool,
    based_on: Option<i32>,
    next: Option<i32>,
    chars: CharProps,
    paras: ParaProps,
    /// The list that its paragraphs are items of, and the level.
    item: [Option<i32>; 2],
    own: Vec<Own>,
    /// The keys of which it says something, for RTF alone.
    says: Vec<&'static str>,
}

/// The styles with all that they come to, as RTF repeats it in the text.
pub(super) struct Flat {
    /// The styles by whether they are for characters and by their numbers.
    pub(super) numbers: HashMap<(bool, i32), StyleId>,
    /// What each comes to. Of a style for characters only what it says.
    pub(super) chars: Vec<CharProps>,
    pub(super) paras: Vec<ParaProps>,
    /// What text and paragraphs are without a style.
    pub(super) base_chars: CharProps,
    pub(super) base_paras: ParaProps,
    /// What is meant where a file says nothing.
    plain_chars: CharProps,
    plain_paras: ParaProps,
    /// What each style says itself, if the styles say only what differs from the one they are based on.
    said: Option<Vec<(CharProps, ParaProps)>>,
    /// What each has then of the one that it is based on, of what only RTF has.
    inherited: Vec<Vec<Own>>,
}

impl Flat {
    /// How characters stand in these styles, and what is meant where the text says nothing.
    pub(super) fn chars(&self, style: Option<StyleId>, paragraph: Option<StyleId>) -> (CharProps, CharProps) {
        let of = |id: StyleId| &self.chars[id.0 as usize];
        let mut below = paragraph.map_or(&self.base_chars, of).clone();
        let mut unsaid = self.plain_chars.clone();
        if let Some(said) = &self.said
            && let Some(id) = paragraph
        {
            unsaid = unsaid.where_said(&said[id.0 as usize].0, &below);
        }
        if let Some(id) = style {
            below = of(id).over(&below);
            if let Some(said) = &self.said {
                unsaid = self.plain_chars.where_said(&said[id.0 as usize].0, &of(id).over(&unsaid));
            }
        }
        (below, unsaid)
    }

    /// What only RTF has that a paragraph in this style has without saying it.
    pub(super) fn inherited(&self, style: Option<StyleId>) -> &[Own] {
        style.and_then(|id| self.inherited.get(id.0 as usize)).map_or(&[], |own| &own[..])
    }

    /// The same of a paragraph.
    pub(super) fn paras(&self, style: Option<StyleId>) -> (ParaProps, ParaProps) {
        let Some(at) = style.map(|id| id.0 as usize) else {
            return (self.base_paras.clone(), self.plain_paras.clone());
        };
        let below = self.paras[at].clone();
        let unsaid = match &self.said {
            Some(said) => self.plain_paras.where_said(&said[at].1, &below),
            None => self.plain_paras.clone(),
        };
        (below, unsaid)
    }
}

/// The character set that a font's `\fcharset` stands for.
fn page_of_charset(n: i32) -> Option<u16> {
    Some(match n {
        0 => 1252,
        77 => charset::MAC_ROMAN,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        254 => 437,
        255 => 850,
        _ => return None,
    })
}

impl Reader {
    pub(super) fn font_word(&mut self, name: &str, n: Option<i32>) {
        let number = n.unwrap_or(0);
        if name == "f" {
            self.font = Some(number);
            self.name.clear();
            let is_of_theme = std::mem::take(&mut self.is_theme_font);
            self.fonts.insert(number, Font { is_of_theme, ..Font::default() });
            return;
        }
        // Such as `\fdbminor`, before the number.
        self.is_theme_font |= name.ends_with("major") || name.ends_with("minor");
        let Some(font) = self.font.and_then(|n| self.fonts.get_mut(&n)) else { return };
        match name {
            "fcharset" if number == 2 => font.has_signs = true,
            "fcharset" => font.page = font.page.or(page_of_charset(number)),
            "cpg" => font.page = u16::try_from(number).ok().filter(|&page| charset::is_known(page)),
            _ => {}
        }
    }

    pub(super) fn end_font(&mut self) {
        let name = std::mem::take(&mut self.name);
        let name = name.trim();
        if let Some(font) = self.font.and_then(|n| self.fonts.get_mut(&n)).filter(|_| !name.is_empty()) {
            font.name = Arc::from(name);
            // Old programs do not say that these have signs.
            font.has_signs |= font.page.is_none() && has_signs(name);
        }
    }

    pub(super) fn color_word(&mut self, name: &str, n: Option<i32>) {
        let part = match name {
            "red" => 0,
            "green" => 1,
            "blue" => 2,
            _ => return,
        };
        self.color[part] = Some(n.unwrap_or(0).clamp(0, 255) as u8);
    }

    pub(super) fn end_color(&mut self) -> Result<(), Error> {
        self.budget.memory(size_of::<Color>())?;
        let color = std::mem::take(&mut self.color);
        self.colors.push(match color {
            [None, None, None] => Color::Auto,
            parts => Color::Rgb(Rgb::from_bytes(parts.map(Option::unwrap_or_default))),
        });
        Ok(())
    }

    /// A word that says something of the style itself. Whether it was one.
    pub(super) fn style_word(&mut self, name: &str, n: Option<i32>, starred: bool) -> bool {
        let Some(entry) = self.entries.last_mut() else { return false };
        let number = n.unwrap_or(0);
        match name {
            "s" => entry.number = number,
            "cs" => (entry.number, entry.kind) = (number, StyleKind::Character),
            "ts" | "ds" if starred => entry.is_other = true,
            "sbasedon" => entry.based_on = n,
            "snext" => entry.next = n,
            _ => return false,
        }
        true
    }

    pub(super) fn end_style(&mut self) {
        if let Some(entry) = self.entries.last_mut() {
            entry.chars = self.state.chars.props.clone();
            entry.paras = self.state.para.props();
            entry.own = self.state.para.own();
            entry.item = [self.state.para.list, self.state.para.level];
            let keys = [kept::FRAME.key, kept::BORDERS.key, kept::SHADING.key, room::KEY];
            entry.says = keys.into_iter().filter(|key| self.state.para.says(key)).collect();
            if entry.chars.font.is_some() {
                entry.says.push(kept::NAMED);
                entry.own.push(Own { format: NAME, key: kept::NAMED, data: [].into() });
            }
        }
        if self.entries.last().is_some_and(|entry| entry.is_other) {
            self.entries.pop();
        }
    }

    /// Makes the document's styles. It waits for the first paragraph: only then is all said that they rest on.
    pub(super) fn settle_styles(&mut self) -> Result<(), Error> {
        if self.flat.is_some() {
            return Ok(());
        }
        let font = self.default_font.and_then(|n| self.fonts.get(&n)).map(|font| font.name.clone());
        let plain_chars = CharProps {
            font: font.filter(|name| !name.is_empty()),
            size: Some(Length::points(12)),
            bold: Some(false),
            italic: Some(false),
            underline: Some(Underline::None),
            strike: Some(Strike::None),
            outline: Some(false),
            shadow: Some(false),
            capitals: Some(Capitals::None),
            hidden: Some(false),
            color: Some(Color::Auto),
            background: Some(Color::Auto),
            position: Some(Position::Normal),
            spacing: Some(Length::ZERO),
            kerning: Some(Length::ZERO),
            language: self.default_language.clone(),
        };
        let zero = Some(Length::ZERO);
        let plain_paras = ParaProps {
            alignment: Some(Alignment::Left),
            left: zero,
            right: zero,
            first_line: zero,
            above: zero,
            below: zero,
            none_between_same: Some(false),
            line_spacing: Some(LineSpacing::default()),
            tabs: Some(Vec::new()),
            keep_together: Some(false),
            keep_with_next: Some(false),
            page_break_before: Some(false),
            widow_control: Some(self.widow_control),
            outline_level: Some(0),
            right_to_left: Some(false),
            borders: Some(Borders::default()),
            background: Some(Color::Auto),
            hyphenation: Some(self.has_hyphens),
        };
        let CharProps { font, size, language, .. } = plain_chars.clone();
        let said = CharProps { font, size, language, ..CharProps::default() };
        self.document.default_chars = self.said_chars.over(&said);
        let said = ParaProps {
            widow_control: self.widow_control.then_some(true),
            hyphenation: self.has_hyphens.then_some(true),
            ..ParaProps::default()
        };
        self.said_paras.hyphenation = self.said_paras.hyphenation.filter(|_| self.has_hyphens);
        self.document.default_paras = self.said_paras.over(&said);
        let base_chars = self.document.default_chars.over(&plain_chars);
        let base_paras = self.document.default_paras.over(&plain_paras);

        let mut entries = std::mem::take(&mut self.entries);
        self.budget.memory(entries.len() * (size_of::<Style>() + size_of::<Entry>() + 64))?;
        let key = |entry: &Entry, n: i32| (entry.kind == StyleKind::Character, n);
        let mut numbers = HashMap::new();
        for (i, entry) in entries.iter().enumerate() {
            numbers.entry(key(entry, entry.number)).or_insert(StyleId(i as u32));
        }
        let id = |entry: &Entry, n: Option<i32>| n.and_then(|n| numbers.get(&key(entry, n)).copied());
        let mut based_on: Vec<Option<StyleId>> =
            entries.iter().map(|entry| id(entry, entry.based_on)).collect();
        for _ in 0..break_circles(&mut based_on) {
            self.lose(What::Style, How::Approximated);
        }

        let default_font = &self.document.default_chars.font;
        for Entry { own, chars, paras, .. } in &mut entries {
            own.retain(|own| own.key != kept::NAMED || chars.font == *default_font);
            // Words are parted in no paragraph if the document does not say so.
            paras.hyphenation = paras.hyphenation.filter(|_| self.has_hyphens);
        }
        // RTF says in each style all that it comes to, but LibreOffice only what differs from the one it is based on.
        let is_whole = !self.generator.contains("libreoffice");
        let inherited = if is_whole { Vec::new() } else { inherit(&mut entries, &based_on) };
        self.budget.memory(inherited.iter().map(|own| 2 * size_of_val(&own[..])).sum())?;
        self.settle_lists();
        let mut items = Vec::with_capacity(entries.len());
        for Entry { item: [list, level], kind, .. } in &entries {
            let found = if *kind == StyleKind::Paragraph { self.item(*list, *level)? } else { None };
            items.push(found.map(|found| found.item));
        }
        self.document.styles = entries
            .into_iter()
            .enumerate()
            .map(|(i, entry)| Style {
                next: id(&entry, entry.next)
                    .filter(|next| entry.kind == StyleKind::Paragraph && next.0 as usize != i),
                name: entry.name.trim_end().to_owned(),
                kind: entry.kind,
                based_on: based_on[i],
                chars: entry.chars,
                paras: if entry.kind == StyleKind::Paragraph { entry.paras } else { ParaProps::default() },
                item: items[i],
                own: if entry.kind == StyleKind::Paragraph { entry.own } else { Vec::new() },
            })
            .collect();
        let full = if is_whole { None } else { Some(self.document.styles_in_full(&mut self.budget)?) };
        let mut flat = Flat {
            numbers,
            chars: Vec::with_capacity(based_on.len()),
            paras: Vec::with_capacity(based_on.len()),
            base_chars,
            base_paras,
            plain_chars,
            plain_paras,
            said: None,
            inherited,
        };
        for (i, style) in self.document.styles.iter().enumerate() {
            let (chars, paras) =
                full.as_ref().map_or((&style.chars, &style.paras), |full| (&full[i].0, &full[i].1));
            // One for characters adds to what is around it.
            let (chars, paras) = match style.kind {
                StyleKind::Character => (chars.clone(), ParaProps::default()),
                StyleKind::Paragraph if is_whole => {
                    (chars.over(&flat.plain_chars), paras.over(&flat.plain_paras))
                }
                StyleKind::Paragraph => (chars.over(&flat.base_chars), paras.over(&flat.base_paras)),
            };
            flat.chars.push(chars);
            flat.paras.push(paras);
        }
        if !is_whole {
            let said = self.document.styles.iter().map(|style| (style.chars.clone(), style.paras.clone()));
            flat.said = Some(said.collect());
        }
        for (i, style) in self.document.styles.iter_mut().enumerate() {
            let base = based_on[i].map(|id| id.0 as usize);
            if style.kind == StyleKind::Character {
                if let Some(at) = base {
                    style.chars = style.chars.without(&flat.chars[at]);
                }
                continue;
            }
            let chars = base.map_or(&flat.base_chars, |at| &flat.chars[at]);
            let paras = base.map_or(&flat.base_paras, |at| &flat.paras[at]);
            style.chars = flat.chars[i].without(chars);
            style.paras = flat.paras[i].without(paras);
        }
        self.flat = Some(flat);
        Ok(())
    }
}

/// Gives each style what only RTF has of the one that it is based on, if it says nothing of that itself. What each got.
fn inherit(entries: &mut [Entry], based_on: &[Option<StyleId>]) -> Vec<Vec<Own>> {
    let mut inherited = vec![None; entries.len()];
    for start in 0..entries.len() {
        // From here down to one that has it all, and back.
        let below = |&at: &usize| based_on[at].map(|id| id.0 as usize);
        let line: Vec<usize> =
            std::iter::successors(Some(start), below).take_while(|&at| inherited[at].is_none()).collect();
        for at in line.into_iter().rev() {
            let base = below(&at).map_or(&[][..], |base| &entries[base].own);
            let says = |own: &&Own| entries[at].says.contains(&own.key);
            let own: Vec<Own> = base.iter().filter(|own| !says(own)).cloned().collect();
            entries[at].own.extend_from_slice(&own);
            inherited[at] = Some(own);
        }
    }
    inherited.into_iter().flatten().collect()
}

/// Lets no style be based on itself, not by way of others either. How many circles there were.
fn break_circles(based_on: &mut [Option<StyleId>]) -> usize {
    let mut circles = 0;
    // By which start each was seen first, counted from 1.
    let mut seen = vec![0; based_on.len()];
    for start in 0..based_on.len() {
        let mut at = start;
        while seen[at] == 0 {
            seen[at] = start + 1;
            let Some(next) = based_on[at] else { break };
            if seen[next.0 as usize] == start + 1 {
                based_on[at] = None;
                circles += 1;
                break;
            }
            at = next.0 as usize;
        }
    }
    circles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circles_are_broken() {
        let ids = |all: &[i32]| -> Vec<Option<StyleId>> {
            all.iter().map(|&n| u32::try_from(n).ok().map(StyleId)).collect()
        };
        let mut styles = ids(&[1, 2, 0, 0, 4, -1, 5]);
        assert_eq!(break_circles(&mut styles), 2);
        assert_eq!(styles, ids(&[1, 2, -1, 0, -1, -1, 5]));
        assert_eq!(break_circles(&mut styles), 0);
    }
}
