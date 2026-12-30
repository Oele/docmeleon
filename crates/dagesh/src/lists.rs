//! Signs and numbers before paragraphs. A style of its own says what they are, in the words that RTF has for them.

use docmeleon_core::{Color, Length};
use docmeleon_text::{CharProps, LabelPart, Level, List, NumberKind, ParaProps};

use crate::file::Tag;
use crate::looks::{Fonts, length, points};
use crate::names::{self, Language};

/// What is said of the signs or numbers of a list.
#[derive(Clone, Debug, Default)]
pub(crate) struct ListStyle {
    kind: Option<NumberKind>,
    before: Vec<u8>,
    after: Vec<u8>,
    chars: CharProps,
    set: Option<u8>,
    language_set: Option<u8>,
    /// How far the text is from the sign, or from where that begins if there is a `least`.
    gap: Length,
    least: Option<Length>,
}

impl ListStyle {
    /// Takes what a tag says. False if it is not about this.
    pub(crate) fn take(&mut self, tag: &Tag<'_>, fonts: &Fonts, unit: i64) -> bool {
        let word = tag.words().next().unwrap_or_default();
        self.kind = Some(match tag.name() {
            b"PNBLT" => NumberKind::None,
            b"PNDEC" => NumberKind::Decimal,
            b"PNUCRM" => NumberKind::UpperRoman,
            b"PNLCRM" => NumberKind::LowerRoman,
            b"PNUCLTR" => NumberKind::UpperLetter,
            b"PNLCLTR" => NumberKind::LowerLetter,
            name => {
                match name {
                    b"PNTXTB" => self.before = tag.rest().to_vec(),
                    b"PNTXTA" => self.after = tag.rest().to_vec(),
                    b"PNF" => {
                        let font = word.parse().ok().and_then(|number: u32| fonts.get(&number));
                        self.chars.font = font.map(|font| font.0.clone());
                        self.set = font.map(|font| font.1);
                    }
                    b"PNFS" => self.chars.size = points(word).filter(|size| *size > Length::ZERO),
                    b"PNCF" => {
                        self.chars.color = names::color(word, None).filter(|color| *color != Color::Auto);
                    }
                    b"PNLANG" => self.language_set = Language::parse(word).map(|language| language.set),
                    b"PNSP" => self.gap = length(word, unit).unwrap_or_default(),
                    b"PNMINSPACE" => self.least = length(word, unit),
                    // The one level that was seen, and what was the same in all files or made no difference.
                    b"PNLEVELDEF" | b"PNCB" | b"PNHANG" | b"PNPREV" | b"PNINDENT" => {}
                    _ => return false,
                }
                return true;
            }
        });
        true
    }

    /// The list, and how far its text is behind its signs.
    pub(crate) fn list(&self) -> (List, Length) {
        let kind = self.kind.unwrap_or(NumberKind::None);
        let set = self.set.or(self.language_set);
        let page = set.and_then(names::code_page).unwrap_or(1252);
        let text =
            |bytes: &[u8]| docmeleon_packing::charset::decode(page, bytes).replace(char::is_control, "");
        let mut label = vec![LabelPart::Text(text(&self.before))];
        // What comes behind a number is there for signs too, but the program does not show it.
        let is_number = kind != NumberKind::None;
        if is_number {
            label.extend([LabelPart::Number(0), LabelPart::Text(text(&self.after))]);
        }
        label.retain(|part| *part != LabelPart::Text(String::new()));
        // About how wide a sign is, or a number.
        let size = self.chars.size.unwrap_or(Length::points(12));
        let width = size.scaled(if is_number { 3 } else { 2 }, 5);
        let hang = match self.least {
            Some(least) => self.gap.max(width + least),
            None => width + self.gap,
        };
        let paras =
            ParaProps { left: Some(hang), first_line: Some(Length::ZERO - hang), ..ParaProps::default() };
        let level = Level { kind, label, chars: self.chars.clone(), paras, ..Level::default() };
        (List { levels: vec![level], ..List::default() }, hang)
    }
}
