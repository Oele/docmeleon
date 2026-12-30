//! From a file of AppleWorks GS to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, Unit, What};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::{
    Bands, Block, CharProps, Document, Field, FieldKind, Inline, InlineKind, Page, ParaProps, Paragraph,
    Section, Sides,
};

use crate::file::{File, PARAGRAPH, Ruler, Sheet, Text, word};
use crate::looks::{ACROSS, Look, has_usual_colors, known_fonts};

/// What letters below a space mean.
const FONT: u8 = 1;
const STYLE: u8 = 2;
const SIZE: u8 = 3;
const COLOR: u8 = 4;
const PAGE: u8 = 5;
const DATE: u8 = 6;
const TIME: u8 = 7;
const TAB: u8 = 9;
const END: u8 = 13;
/// A ruler begins so many dots from the left edge of the paper.
const EDGE: i16 = 40;
/// Behind a ruler's own tab stops there are no others, as far as we know. A document has to say something.
const DEFAULT_TAB: Length = Length::points(36);
/// What a page has where a file says nothing that can be: 8.5 by 11 inches.
const PAPER: [i16; 4] = [-18, -20, 774, 660];

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(3 * file.len())?;
    let (texts, damage) = file.texts(&mut budget)?;
    let mut reader = Reader {
        budget,
        losses: Losses::new(),
        usual: CharProps::default(),
        page: page_ruler(&texts[0]),
        paras: ParaProps::default(),
        known: HashMap::new(),
        has_usual_colors: has_usual_colors(&file.colors()),
        has_shaston: false,
        shown: file.shown(),
    };
    if let Some(place) = damage {
        reader.lose(What::Damage, How::Dropped, place);
    }
    reader.usual = most(&texts, &mut reader.budget)?.props().0;
    reader.paras = reader.page.props(&reader.page);
    // What only a few paragraphs have is not usual.
    reader.paras.tabs = Some(Vec::new());
    let [body, header, footer] = texts;
    let sheet = file.sheet();
    let mut section = reader.section(&sheet);
    section.blocks = reader.text(&body)?;
    if section.blocks.is_empty() {
        section.blocks.push(Block::Paragraph(Paragraph::default()));
    }
    for (bands, text) in [(&mut section.headers, header), (&mut section.footers, footer)] {
        let blocks = reader.text(&text)?;
        let is_blank = blocks.iter().all(|block| matches!(block, Block::Paragraph(one) if one.is_empty()));
        *bands = Bands { other: (!is_blank).then_some(blocks), ..Bands::default() };
    }
    let document = Document {
        default_chars: reader.usual,
        default_paras: reader.paras,
        default_tab: Some(DEFAULT_TAB),
        fonts: known_fonts(reader.has_shaston),
        sections: vec![section],
        ..Document::default()
    };
    Ok((document, reader.losses))
}

/// The ruler that most paragraphs have: its sides are the margins of the page.
fn page_ruler(text: &Text<'_>) -> Ruler {
    let mut counts = vec![0u32; text.rulers.len()];
    for entry in text.entries.iter().filter(|entry| !entry.is_break) {
        if let Some(count) = counts.get_mut(usize::from(entry.ruler)) {
            *count += 1;
        }
    }
    let most = counts.iter().enumerate().max_by_key(|(at, count)| (**count, usize::MAX - at));
    let usual = Ruler { bits: 0x11, left: 40, first: 40, right: 560, tabs: Vec::new() };
    let ruler = most.map_or(usual.clone(), |(at, _)| text.rulers[at].clone());
    // What the page is like is not what its first line is like.
    let ruler = Ruler { bits: usual.bits, first: ruler.left, tabs: Vec::new(), ..ruler };
    if ruler.left < ruler.right { ruler } else { usual }
}

/// How most letters look.
fn most(texts: &[Text<'_>], budget: &mut Budget) -> Result<Look, Error> {
    let mut counts: HashMap<(u16, u8), usize> = HashMap::new();
    for text in texts {
        for (_, data) in text.entries.iter().filter_map(|entry| text.paragraph(entry)) {
            let mut look = Look::of(data);
            let mut at = PARAGRAPH;
            while let Some(&byte) = data.get(at).filter(|&&byte| byte != END) {
                if byte >= b' ' {
                    *counts.entry((look.font, look.size)).or_default() += 1;
                }
                at += take(&mut look, &data[at..]).unwrap_or(1);
            }
            budget.work(at)?;
            budget.memory(8)?;
        }
    }
    let most = counts.into_iter().max_by_key(|(look, count)| (*count, *look));
    let (font, size) = most.map_or((mac_font::GENEVA, 12), |(look, _)| look);
    Ok(Look { font, size, ..Look::default() })
}

/// Takes a code for looks, and returns how long it is.
fn take(look: &mut Look, data: &[u8]) -> Option<usize> {
    let byte = data.get(1).copied().unwrap_or(0);
    match *data.first()? {
        FONT => look.font = word(data, 1),
        STYLE => look.style = byte,
        SIZE => look.size = byte,
        COLOR => look.color = byte,
        _ => return None,
    }
    Some(if data[0] == FONT { 3 } else { 2 })
}

struct Reader {
    budget: Budget,
    losses: Losses,
    /// How letters look where nothing else is said, and paragraphs.
    usual: CharProps,
    paras: ParaProps,
    /// The sides of the page.
    page: Ruler,
    /// How letters look beyond that.
    known: HashMap<Look, (CharProps, bool)>,
    has_usual_colors: bool,
    has_shaston: bool,
    /// The date and the time that the program showed last.
    shown: [String; 2],
}

impl Reader {
    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn section(&mut self, sheet: &Sheet) -> Section {
        let [top, left, bottom, right] = sheet.paper.map(i64::from);
        let [down, across] = sheet.dots;
        // No printer has other dots than these, and no paper is smaller than two inches or larger than thirty.
        let is_right = |len: i64, dots: i16| dots > 0 && (2..=30).contains(&(len / i64::from(dots.max(1))));
        let (paper, down, across) = if is_right(bottom - top, down) && is_right(right - left, across) {
            ([top, left, bottom, right], down, across)
        } else {
            (PAPER.map(i64::from), 72, 80)
        };
        let [top, left, bottom, right] = paper;
        let [down, across] = [down, across].map(|dots| Unit::per_inch(dots.unsigned_abs().into()));
        let (width, height) = (Length::new(right - left, across), Length::new(bottom - top, down));
        let room = |dots: [u16; 2], of: Length| {
            let dots = dots.map(i64::from);
            Length::new(dots[0] + dots[1], down).min(of.scaled(1, 3))
        };
        let side = |dots: i16| Length::new(i64::from(dots), ACROSS);
        let left = side(self.page.left.saturating_add(EDGE)).max(Length::ZERO).min(width.scaled(1, 2));
        let right =
            (width - side(self.page.right.saturating_add(EDGE))).max(Length::ZERO).min(width.scaled(1, 3));
        let page = Page {
            width,
            height,
            margins: Sides {
                top: room([sheet.top, sheet.header], height),
                bottom: room([sheet.bottom, sheet.footer], height),
                left,
                right,
            },
            gutter: Length::ZERO,
            header: room([sheet.top, 0], height),
            footer: room([sheet.bottom, 0], height),
        };
        // The number is added to that of a page.
        let first = u32::try_from(i32::from(sheet.start) + 1).ok().filter(|&first| first != 1);
        Section { page, first_page: first, ..Section::default() }
    }

    fn text(&mut self, text: &Text<'_>) -> Result<Vec<Block>, Error> {
        let mut blocks = Vec::new();
        let mut has_break = false;
        for (at, entry) in text.entries.iter().enumerate() {
            if entry.is_break {
                has_break = true;
                continue;
            }
            let Some((place, data)) = text.paragraph(entry) else {
                self.losses.add(What::Damage, How::Dropped, Place::Document);
                continue;
            };
            // The last one of each text is always there and has nothing in it, but where somebody wrote no end.
            let is_last = at + 1 == text.entries.len();
            if is_last && data[PARAGRAPH] == END && at > 0 && !has_break {
                break;
            }
            self.budget.memory(size_of::<Paragraph>())?;
            let (inlines, mark) = self.inlines(place, data)?;
            let mut props = match text.rulers.get(usize::from(entry.ruler)) {
                Some(ruler) => {
                    self.budget.memory(ruler.tabs.len() * size_of::<docmeleon_text::TabStop>())?;
                    ruler.props(&self.page).without(&self.paras)
                }
                None => ParaProps::default(),
            };
            if std::mem::take(&mut has_break) {
                props.page_break_before = Some(true);
            }
            blocks.push(Block::Paragraph(Paragraph { props, inlines, mark, ..Paragraph::default() }));
        }
        Ok(blocks)
    }

    fn inlines(&mut self, place: usize, data: &[u8]) -> Result<(Vec<Inline>, CharProps), Error> {
        let mut inlines = Vec::new();
        let mut look = Look::of(data);
        let mut at = PARAGRAPH;
        loop {
            let letters = data[at..].iter().take_while(|&&byte| byte >= b' ').count();
            if letters > 0 {
                self.budget.memory(size_of::<Inline>() + 2 * letters)?;
                let props = self.props(look, place + at)?;
                // Fonts with a number that means Japanese on a Macintosh do not mean it here.
                let text = charset::mac_text(charset::MAC_ROMAN, &data[at..at + letters]).into_owned();
                inlines.push(Inline { props, ..Inline::text(text) });
                at += letters;
            }
            let Some(&byte) = data.get(at) else {
                self.lose(What::Damage, How::Dropped, place + at);
                break;
            };
            let props = if matches!(byte, PAGE | DATE | TIME | TAB) {
                self.budget.memory(2 * size_of::<Inline>())?;
                self.props(look, place + at)?
            } else {
                CharProps::default()
            };
            let field = |kind: FieldKind, shown: &str| {
                let result = Inline { props: props.clone(), ..Inline::text(shown) };
                let result = if shown.is_empty() { Vec::new() } else { vec![result] };
                InlineKind::Field(Field { kind, result })
            };
            let kind = match byte {
                END => break,
                FONT | STYLE | SIZE | COLOR => {
                    at += take(&mut look, &data[at..]).unwrap_or(1);
                    at = at.min(data.len());
                    continue;
                }
                PAGE => field(FieldKind::PageNumber, ""),
                DATE => field(FieldKind::Word("DATE \\@ \"MMMM d, yyyy\"".into()), &self.shown[0]),
                TIME => field(FieldKind::Word("TIME \\@ \"h:mm AM/PM\"".into()), &self.shown[1]),
                TAB => InlineKind::Tab,
                _ => {
                    self.lose(What::Character, How::Dropped, place + at);
                    at += 1;
                    continue;
                }
            };
            inlines.push(Inline { props, ..Inline::new(kind) });
            at += 1;
        }
        Ok((inlines, self.props(look, place)?))
    }

    /// What letters say beyond the usual.
    fn props(&mut self, look: Look, place: usize) -> Result<CharProps, Error> {
        if !self.known.contains_key(&look) {
            self.budget.memory(size_of::<Look>() + size_of::<CharProps>())?;
            let (props, is_known) = look.props();
            self.has_shaston |= props.font.as_deref() == Some("Shaston");
            self.known.insert(look, (props.without(&self.usual), is_known));
        }
        let (props, is_known) = self.known[&look].clone();
        if !is_known {
            self.lose(What::Font, How::Replaced, place);
        }
        if look.color != 0 && !self.has_usual_colors {
            self.lose(What::CharacterFormat, How::Approximated, place);
        }
        Ok(props)
    }
}
