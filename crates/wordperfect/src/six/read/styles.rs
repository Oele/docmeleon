//! Styles, and the numbers of outlines.

use docmeleon_core::Error;
use docmeleon_packing::wordperfect::{Version, text_of};
use docmeleon_text::*;

use super::*;
use crate::build::numbers::{LEVELS, Outline, places};
use crate::build::styles::NewStyle;

/// The flag of a style that comes with WordPerfect: its name is only a number.
const IS_SYSTEM: u8 = 2;
/// No more letters than this are read of the name of a style. WordPerfect has 20.
const LONGEST_NAME: usize = 100;

/// A number that has started in the text.
#[derive(Debug, Default)]
pub(super) struct OpenItem {
    /// Of which outline and which level; none if the file does not say what it is.
    of: Option<(u32, u8)>,
    /// Which of the paragraph's inlines is its first.
    from: usize,
    /// Where the numbers of levels are in it.
    places: Vec<(u8, std::ops::Range<usize>)>,
    /// The last of them has not ended yet.
    is_in_number: bool,
}

/// The name of a style that comes with WordPerfect, and the level of a heading.
fn system_name(number: u8) -> Option<(String, Option<u8>)> {
    let name = match number {
        1 => "Normal",
        16 => "Footnote Reference",
        17 => "Endnote Reference",
        23 => "Hyperlink",
        24..=28 => return Some((format!("TOC {}", number - 23), None)),
        29 | 30 => return Some((format!("Index {}", number - 28), None)),
        31 => "List",
        32 => "Table of Authorities",
        33 => "Document",
        35 => "Caption",
        36 => "Footnote Text",
        37 => "Endnote Text",
        39 => "Header A",
        40 => "Header B",
        41 => "Footer A",
        42 => "Footer B",
        45 => "Paragraph Numbers",
        46 => "Outline",
        47 => "Legal",
        48 => "Bullets",
        49 => "Headings",
        50 => "Legal 2",
        51 => "Numbers",
        52..=59 => return Some((format!("Level {}", number - 51), None)),
        60..=67 => return Some((format!("Level {} Flush", number - 59), None)),
        68..=75 => return Some((format!("Heading {}", number - 67), Some(number - 67))),
        _ => return None,
    };
    Some((name.to_owned(), None))
}

impl Reader<'_> {
    /// A style starts or ends. Its codes stand in the text too.
    pub(super) fn style(&mut self, group: &Group<'_>, story: &mut Story) -> Result<(), Error> {
        match group.which {
            0x00 => {
                let style = self.style_of(StyleKind::Character, group.packet(0))?;
                self.out.budget.memory(size_of::<Option<StyleId>>())?;
                story.styles.push(style);
            }
            0x02 => drop(story.styles.pop()),
            0x04 => {
                story.paragraph_style = self.style_of(StyleKind::Paragraph, group.packet(0))?;
                if !story.open.has_text && story.open.lines == 0 {
                    // Only tabs are before it.
                    story.open.style = story.paragraph_style;
                } else if story.paragraph_style.is_some() {
                    // It starts in the middle of a paragraph.
                    self.out.lose(What::Style, How::Replaced);
                }
            }
            // What the style puts before each of its paragraphs.
            0x06 if story.paragraph_style.is_some() && !story.open.has_text => {
                self.before = Some((group.packet(0), self.out.cut(story)));
            }
            0x07 => self.sign_ends(story)?,
            0x09 => story.paragraph_style = None,
            _ => {}
        }
        Ok(())
    }

    fn style_of(&mut self, kind: StyleKind, number: u16) -> Result<Option<StyleId>, Error> {
        let style = match self.out.known_style(kind, number) {
            Some(style) => style,
            None => {
                let new = self.new_style(number)?;
                self.out.add_style(kind, number, new)?
            }
        };
        if style.is_none() {
            self.out.lose(What::Style, How::Replaced);
        }
        Ok(style)
    }

    /// Reads a style from its packet.
    fn new_style(&mut self, number: u16) -> Result<Option<NewStyle>, Error> {
        let Some(packet) = self.parts.packet(number, packets::STYLE) else { return Ok(None) };
        // The number of blocks with codes, where the first is, and the length of each.
        let rest = packet.after_children();
        let long = |at: usize| {
            let bytes = rest.get(at..)?.first_chunk()?;
            usize::try_from(u32::from_le_bytes(*bytes)).ok()
        };
        let count = usize::from(word(rest, 0).unwrap_or(0));
        let Some(about) = rest.get(6 + 4 * count..).filter(|about| about.len() >= 6) else { return Ok(None) };
        let first = packets::words(&about[6..]).next().unwrap_or_default();
        let system = system_name(first[0].wrapping_sub(0x80));
        let (name, heading) = match system {
            Some(system) if about[1] & IS_SYSTEM != 0 && first[0] >= 0x80 && first[1] == 0 => system,
            _ => {
                let letters = packets::words(&about[6..]).take(LONGEST_NAME);
                (letters.filter_map(|[c, set]| text_of(set, c, Version::Six)).collect(), None)
            }
        };
        let name: String = name;
        let name = if name.trim().is_empty() { "Style".to_owned() } else { name };

        // What its codes say, if a document starts with them. That is not yet a loss in the text.
        let mut story = Story::new(Kind::Other, self.out.first.clone(), None);
        let losses = std::mem::take(&mut self.out.losses);
        let from = long(2).unwrap_or(0);
        let len = [6, 10]
            .iter()
            .filter(|&&at| at < 6 + 4 * count)
            .filter_map(|&at| long(at))
            .fold(0, usize::saturating_add);
        let bytes = packet.data.get(from..from.saturating_add(len)).unwrap_or_default();
        self.out.budget.work(1 + bytes.len())?;
        for (_, code) in codes(bytes) {
            match code {
                Code::Group(group) if !group.is_ignored() => drop(self.holds_on(&group, &mut story)),
                Code::Fixed(0xf2 | 0xf3 | 0xfb | 0xfc, _) => {
                    let Code::Fixed(code, data) = code else { continue };
                    self.fixed(code, data, &mut story)?;
                }
                _ => {}
            }
        }
        self.out.losses = losses;
        Ok(Some(NewStyle { name, heading, state: story.state }))
    }

    /// The number or the sign of an item starts.
    pub(super) fn item_starts(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        self.before = None;
        let (hash, level) = (word(data, 0).unwrap_or(0), data.get(2).copied().unwrap_or(0));
        let of = self.outline(hash)?.map(|outline| (outline, level));
        self.item = Some(OpenItem { of, from: self.out.cut(story), ..OpenItem::default() });
        Ok(())
    }

    /// The number of a level starts.
    pub(super) fn number_starts(&mut self, level: u8, story: &Story) {
        let Some(item) = &mut self.item else {
            // It is not one of a paragraph.
            self.out.lose(What::List, How::Replaced);
            return;
        };
        // More of them than there are levels are no number.
        item.is_in_number = item.places.len() <= LEVELS;
        if item.is_in_number {
            let at = story.open.len_from(item.from);
            item.places.push((level, at..at));
        }
    }

    pub(super) fn number_ends(&mut self, story: &Story) {
        if let Some(OpenItem { places, from, is_in_number, .. }) = &mut self.item
            && std::mem::take(is_in_number)
            && let Some((_, place)) = places.last_mut()
        {
            place.end = story.open.len_from(*from);
        }
    }

    /// And ends.
    pub(super) fn item_ends(&mut self, story: &mut Story) -> Result<(), Error> {
        let Some(OpenItem { of, from, places, .. }) = self.item.take() else { return Ok(()) };
        match of {
            Some(of) => self.out.number(story, (from, story.open.inlines.len()), of, &places),
            None => {
                self.out.lose(What::List, How::Replaced);
                Ok(())
            }
        }
    }

    /// The text ends that a style puts before its paragraphs. If that is a sign and an indent, the paragraphs are items.
    fn sign_ends(&mut self, story: &mut Story) -> Result<(), Error> {
        let Some((style, from)) = self.before.take() else { return Ok(()) };
        let Some([Inline { kind: InlineKind::Text(sign), .. }, Inline { kind: InlineKind::Tab, .. }]) =
            story.open.inlines.get(from..)
        else {
            return Ok(());
        };
        if sign.chars().count() != 1 || sign.contains(char::is_alphanumeric) {
            return Ok(());
        }
        // Outlines have the numbers of their packets, and this is another packet.
        let make = || Outline { kinds: [None; LEVELS], labels: Vec::new() };
        let outline = self.out.numbers.outline(&style.to_le_bytes(), &mut self.out.budget, make)?;
        self.out.number(story, (from, from + 1), (outline, 0), &[])
    }

    /// The outline with this number of its own: the last one that was defined, or one of the packets.
    fn outline(&mut self, hash: u16) -> Result<Option<u32>, Error> {
        if let Some(&known) = self.outlines.get(&(self.defined, hash)) {
            return Ok(known);
        }
        let is_it = |number: &u16| {
            self.parts
                .packet(*number, packets::OUTLINE)
                .is_some_and(|packet| word(packet.after_children(), 1) == Some(hash))
        };
        let last = self.defined.filter(is_it);
        self.out.budget.work(self.parts.packets.len())?;
        let any = || {
            let mut numbers = 1..=u16::try_from(self.parts.packets.len()).unwrap_or(u16::MAX);
            numbers.find(is_it)
        };
        let found = last.or_else(any);
        let outline =
            match found.and_then(|number| Some((number, self.parts.packet(number, packets::OUTLINE)?))) {
                Some((number, packet)) => {
                    let make = || outline(&packet.data, packet.after_children());
                    Some(self.out.numbers.outline(&number.to_le_bytes(), &mut self.out.budget, make)?)
                }
                None => None,
            };
        self.out.budget.memory(32)?;
        self.outlines.insert((self.defined, hash), outline);
        Ok(outline)
    }
}

/// Reads an outline from its packet.
fn outline(all: &[u8], data: &[u8]) -> Outline {
    let kinds: [Option<NumberKind>; LEVELS] = std::array::from_fn(|i| match data.get(3 + i) {
        Some(0) => Some(NumberKind::Decimal),
        Some(1) => Some(NumberKind::LowerLetter),
        Some(2) => Some(NumberKind::UpperLetter),
        Some(3) => Some(NumberKind::LowerRoman),
        Some(4) => Some(NumberKind::UpperRoman),
        Some(6) => Some(NumberKind::TwoDigits),
        _ => None,
    });
    let label = |i: usize| {
        // What stands before an item, with the first number of each level in it.
        let from = usize::from(word(data, 13 + 2 * i)?);
        let words = packets::words(all.get(from..)?).take(LONGEST_NAME);
        let shown: String = words.filter_map(|[c, set]| text_of(set, c, Version::Six)).collect();
        let mut parts = Vec::new();
        let mut at = 0;
        if kinds[i].is_some() {
            for (level, place) in places(&shown, i as u8) {
                if at < place.start {
                    parts.push(LabelPart::Text(shown[at..place.start].to_owned()));
                }
                parts.push(LabelPart::Number(level));
                at = place.end;
            }
        }
        if at < shown.len() {
            parts.push(LabelPart::Text(shown[at..].to_owned()));
        }
        Some(parts)
    };
    let labels = (0..LEVELS).map(|i| label(i).unwrap_or_default()).collect();
    Outline { kinds, labels }
}
