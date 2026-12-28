//! The style sheet ([MS-DOC] 2.9.271): styles as styles, with what the document says of all text in those that are based on none, and
//! what text has to say beside them.

use std::collections::{HashMap, HashSet};

use docmeleon_core::{Budget, Error, How, What};
use docmeleon_text::{Document, ParaProps, StyleId, StyleKind, TabStop};
use docmeleon_word::Lost;
use docmeleon_word::write::lists::Numbers;
use docmeleon_word::write::paras::to_say;
use docmeleon_word::write::styles::{NO_LEVEL, Standing, in_order, usual_paras};

use super::said::{Said, chars, paras};
use super::{Fonts, put_text};
use crate::names::{NO_STYLE, file_name, known_style, shown_name};
use crate::records::NO_STYLE as NONE;

/// Styles of the document have numbers from here on, but for "Normal" and the headings, which have their own.
const FIRST: u16 = 15;
/// No file has more styles.
const MOST: usize = 0xffd;
/// The number that the character style has which says nothing.
const NO_CHARACTER_STYLE: u16 = 10;
/// What styles are that are none of Word's own.
const OF_OTHERS: u16 = 0xffe;
/// Names of styles are not longer.
const LONGEST_NAME: usize = 250;

/// The styles of a document.
#[derive(Debug, Default)]
pub(super) struct Styles {
    /// The number of each in the file; none for those that have no place there.
    numbers: Vec<Option<u16>>,
    names: Vec<String>,
    kinds: Vec<StyleKind>,
    pub(super) standing: Standing,
    /// The styles as the file has them, by their numbers.
    entries: Vec<Option<Entry>>,
    /// The number of the style of text that has none.
    pub(super) number_none: u16,
    /// A paragraph has none.
    pub(super) is_none_used: bool,
}

/// A style as it goes into the file.
#[derive(Clone, Debug)]
struct Entry {
    number: u16,
    name: String,
    is_paragraph: bool,
    base: Option<u16>,
    next: u16,
    paras: Said,
    chars: Said,
    /// Its words are not parted, which it has to say only if others are.
    is_whole: bool,
}

impl Styles {
    pub(super) fn new(
        document: &Document,
        numbers: &mut Numbers,
        fonts: &mut Fonts,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<Styles, Error> {
        let mut styles = Styles { standing: Standing::new(document, budget)?, ..Styles::default() };
        budget.memory(document.styles.len().saturating_mul(size_of::<ParaProps>()))?;
        styles.kinds = document.styles.iter().map(|style| style.kind).collect();
        styles.name(document, lost);

        // Word has nothing that holds for all text, so that a style that is based on none starts from what Word does by itself.
        styles.standing.root = (usual_paras(), usual_paras());
        for (at, base) in in_order(document) {
            let style = &document.styles[at];
            let is_good = |base: &usize| styles.kinds[*base] == style.kind && styles.numbers[*base].is_some();
            let good_base = base.filter(is_good);
            if style.based_on.is_some() && good_base.is_none() {
                lost.push((What::Style, How::Approximated));
            }
            if let Some(entry) = styles.style(document, at, good_base, numbers, fonts, lost) {
                budget.memory(size_of::<Entry>() + entry.paras.0.len() + entry.chars.0.len())?;
                let number = usize::from(entry.number);
                styles.entries[number] = Some(entry);
            }
        }
        styles.without_name(document, fonts, lost);
        Ok(styles)
    }

    /// Finds numbers and names for the styles, none of which is there twice.
    fn name(&mut self, document: &Document, lost: &mut Lost) {
        let own = [NO_STYLE, "Table Normal", "No List"];
        // Capitals make a difference in names, but not in those that Word has itself.
        let same = |name: &str| {
            let small = name.to_lowercase();
            let is_own = known_style(name).is_some() || own.iter().any(|own| own.to_lowercase() == small);
            if is_own { small } else { name.to_owned() }
        };
        let mut taken: HashSet<String> = own.iter().map(|name| same(name)).collect();
        // The numbers that were tried last, so that many of the same name do not take long.
        let mut last: HashMap<String, usize> = HashMap::new();
        let mut next = FIRST;
        for (i, style) in document.styles.iter().enumerate() {
            // Behind a comma comes another name for the same style.
            let is_good = |c: &char| !c.is_control() && *c != ',';
            let name: String = style.name.trim().chars().filter(is_good).take(LONGEST_NAME / 2).collect();
            let name = if name.is_empty() { format!("Style {}", i + 1) } else { name };
            let mut new = name.clone();
            while !taken.insert(same(&new)) {
                let n = last.entry(same(&name)).or_insert(1);
                *n += 1;
                new = format!("{name} {n}");
            }
            if new != style.name {
                lost.push((What::Style, How::Approximated));
            }
            let fixed = known_style(&new).filter(|n| *n < 10 && style.kind == StyleKind::Paragraph);
            let number = fixed.or_else(|| {
                let own = Some(next).filter(|&n| usize::from(n) < MOST);
                next = next.saturating_add(1);
                own
            });
            if number.is_none() {
                lost.push((What::Style, How::Dropped));
            }
            self.numbers.push(number);
            self.names.push(new);
        }
        // The first style is "Normal"; if the document has none of that name, that is the one of text without a style.
        self.number_none = if self.numbers.contains(&Some(0)) { next.min(MOST as u16) } else { 0 };
        self.entries = vec![None; usize::from(next.min(MOST as u16)) + 1];
    }

    fn style(
        &mut self,
        document: &Document,
        at: usize,
        base: Option<usize>,
        numbers: &mut Numbers,
        fonts: &mut Fonts,
        lost: &mut Lost,
    ) -> Option<Entry> {
        let style = &document.styles[at];
        let number = self.numbers[at]?;
        let is_paragraph = style.kind == StyleKind::Paragraph;
        let mut next = number;
        if let Some(own) = style.next.filter(|_| is_paragraph) {
            let id = own.0 as usize;
            match self.numbers.get(id).copied().flatten() {
                Some(number) if self.kinds[id] == StyleKind::Paragraph => next = number,
                _ => lost.push((What::Style, How::Approximated)),
            }
        }
        let (mut said, mut is_whole) = (Said::default(), false);
        if is_paragraph {
            // A style that is based on none says what holds for all text too.
            let own =
                if base.is_some() { style.paras.clone() } else { style.paras.over(&self.standing.none) };
            let item =
                style.item.and_then(|item| Some((item, numbers.link(document, item, StyleId(at as u32))?)));
            let level = item.and_then(|(item, _)| numbers.level(item));
            let (says, tabs) = self.standing.style(at, base, &own, item, level);
            if let Some((item, _)) = item {
                said.byte(0x260a, item.level);
                said.word(0x460b, numbers.first(item.list) as u16);
            }
            let there = self.standing.there(at);
            paras(&mut said, &says, &tabs, there.right_to_left == Some(true), lost);
            is_whole = base.is_none() && says.hyphenation.is_none();
            // Word's own headings have their level by what they are.
            if matches!(number, 1..=9) && there.outline_level != Some(number as u8) {
                lost.push((What::Style, How::Approximated));
            }
        }
        let own = if is_paragraph && base.is_none() {
            style.chars.over(&document.default_chars)
        } else {
            style.chars.clone()
        };
        if style.own.iter().any(|own| own.format != crate::NAME) {
            lost.push((What::Own, How::Dropped));
        }
        Some(Entry {
            number,
            name: file_name(&self.names[at]),
            is_paragraph,
            base: base.and_then(|base| self.numbers[base]),
            next,
            paras: said,
            chars: chars(&own, fonts, lost),
            is_whole,
        })
    }

    /// The style of text that has none: it says what the document says of all text.
    fn without_name(&mut self, document: &Document, fonts: &mut Fonts, lost: &mut Lost) {
        let usual = usual_paras();
        let (says, there) = to_say(&self.standing.none, &usual, &usual, NO_LEVEL);
        let mut said = Said::default();
        paras(&mut said, &says, &[], there.right_to_left == Some(true), lost);
        self.standing.hyphenates(&says);
        self.standing.there_none = there;
        let number = self.number_none;
        self.entries[usize::from(number)] = Some(Entry {
            number,
            name: if number == 0 { format!("Normal,{NO_STYLE}") } else { NO_STYLE.to_owned() },
            is_paragraph: true,
            base: None,
            next: number,
            paras: said,
            chars: chars(&document.default_chars, fonts, lost),
            is_whole: says.hyphenation.is_none(),
        });
    }

    /// The table with all of it. `font` is that of text that says no other.
    pub(super) fn table(&self, font: u16) -> Vec<u8> {
        let nothing = Entry {
            number: NO_CHARACTER_STYLE,
            name: "Default Paragraph Font".to_owned(),
            is_paragraph: false,
            base: None,
            next: NO_CHARACTER_STYLE,
            paras: Said::default(),
            chars: Said::default(),
            is_whole: false,
        };
        // The style for text without one stands last; it is there only if it has to be.
        let count = self.entries.len() - usize::from(self.number_none != 0 && !self.is_none_used);
        let mut out = Vec::new();
        let mut word = |n: u16| out.extend(n.to_le_bytes());
        // How long the head is, how many styles there are, how long the first part of each is, and which numbers Word has for its own.
        [20, count as u16, 10, 1, 0x5b, FIRST, 0].into_iter().for_each(&mut word);
        [font; 4].into_iter().for_each(word);
        for (number, entry) in self.entries[..count].iter().enumerate() {
            let entry =
                if number == usize::from(NO_CHARACTER_STYLE) { Some(&nothing) } else { entry.as_ref() };
            let text = entry.map(|entry| entry.bytes(self.standing.is_hyphenated)).unwrap_or_default();
            out.extend((text.len() as u16).to_le_bytes());
            out.extend(text);
        }
        out
    }

    // What text says.

    /// A style if it is one of this kind that is in the file.
    pub(super) fn known(&self, id: Option<StyleId>, kind: StyleKind) -> Option<StyleId> {
        id.filter(|id| {
            let at = id.0 as usize;
            self.kinds.get(at) == Some(&kind) && self.numbers[at].is_some()
        })
    }

    /// The number of a style in the file, or of that for text that has none.
    pub(super) fn number(&self, style: Option<StyleId>) -> u16 {
        style.and_then(|id| *self.numbers.get(id.0 as usize)?).unwrap_or(self.number_none)
    }

    /// What a paragraph says, as [`Standing::paragraph`] has it.
    pub(super) fn paragraph(
        &mut self,
        own: &ParaProps,
        style: Option<StyleId>,
        level: Option<&ParaProps>,
        is_out: bool,
    ) -> (ParaProps, Vec<TabStop>) {
        let (mut says, tabs) = self.standing.paragraph(own, style, level, is_out);
        if matches!(self.number(style), 1..=9) {
            // Paragraphs in Word's own headings have no other level.
            says.outline_level = None;
        }
        (says, tabs)
    }
}

impl Entry {
    /// The bytes of a style, without their length. `is_hyphenated`: words are parted in the file.
    fn bytes(&self, is_hyphenated: bool) -> Vec<u8> {
        let of_word = |n: &u16| *n >= 10 && self.is_paragraph != matches!(n, 38..=42 | 85..=88);
        let own = match self.number {
            0..=9 => self.number,
            NO_CHARACTER_STYLE => 65,
            _ => known_style(&shown_name(&self.name)).filter(of_word).unwrap_or(OF_OTHERS),
        };
        // What it is a style of, and how many rows of changes it has.
        let (kind, rows) = if self.is_paragraph { (1, 2) } else { (2, 1) };
        let mut out = Vec::new();
        let base = self.base.unwrap_or(NONE);
        for word in [own, kind | base << 4, rows | self.next << 4, 0, 0] {
            out.extend(word.to_le_bytes());
        }
        put_text(&mut out, &self.name);
        out.extend([0; 2]);
        if self.is_paragraph {
            let mut paras = self.paras.clone();
            if self.is_whole && is_hyphenated {
                paras.byte(0x242a, 1);
            }
            // The changes come after the style that they are of.
            out.extend((paras.0.len() as u16 + 2).to_le_bytes());
            out.extend(self.number.to_le_bytes());
            out.extend(&paras.0);
            out.resize(out.len().next_multiple_of(2), 0);
        }
        out.extend((self.chars.0.len() as u16).to_le_bytes());
        out.extend(&self.chars.0);
        out.resize(out.len().next_multiple_of(2), 0);
        let len = (out.len() as u16).to_le_bytes();
        out[6..8].copy_from_slice(&len);
        out
    }
}
