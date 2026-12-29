//! Styles, and the numbers of paragraphs.

use docmeleon_core::Error;
use docmeleon_text::*;

use super::*;
use crate::build::numbers::{LEVELS, Outline, places};
use crate::build::styles::NewStyle;

/// What the numbers of each level look like, as a code defines them: what stands before each, its first number and what stands
/// after it; or 0 and a character. And which levels have the number of the one around them before their own, as bits.
#[derive(Clone, Copy, Debug)]
pub(super) struct Levels([[u8; 3]; LEVELS], u8);

/// Those of a text that defines none: files say so where they define others.
const USUAL: Levels = Levels([*b" I.", *b" A.", *b" 1.", *b" a.", *b"(1)", *b"(a)", *b" i)", *b" a)"], 0);

impl Levels {
    pub(super) fn new(levels: &[u8], attached: Option<&u8>) -> Levels {
        let level = |i: usize| levels.get(3 * i..).and_then(<[u8]>::first_chunk).copied().unwrap_or_default();
        Levels(std::array::from_fn(level), attached.copied().unwrap_or(0))
    }

    /// The sign of a level, if it has one and no number.
    fn sign(&self, level: u8) -> Option<&'static str> {
        let [first, number, set] = *self.0.get(usize::from(level))?;
        letter(&[number, set]).filter(|_| first == 0 && number != 0)
    }

    fn outline(self) -> Outline {
        let kinds = self.0.map(|[first, number, _]| match number {
            _ if first == 0 => None,
            b'1' => Some(NumberKind::Decimal),
            b'a' => Some(NumberKind::LowerLetter),
            b'A' => Some(NumberKind::UpperLetter),
            b'i' => Some(NumberKind::LowerRoman),
            b'I' => Some(NumberKind::UpperRoman),
            _ => None,
        });
        let mut labels: Vec<Vec<LabelPart>> = Vec::new();
        for (i, [first, _, last]) in self.0.into_iter().enumerate() {
            let mut label = Vec::new();
            if self.1 >> i & 1 != 0 {
                label.extend(labels.last().cloned().unwrap_or_default());
            }
            let sign = |byte: u8| {
                (b'!'..=b'~').contains(&byte).then(|| LabelPart::Text(char::from(byte).to_string()))
            };
            if first == 0 {
                label.extend(self.sign(i as u8).map(|sign| LabelPart::Text(sign.to_owned())));
            } else {
                label.extend(sign(first));
                label.push(LabelPart::Number(i as u8));
                label.extend(sign(last));
            }
            labels.push(label);
        }
        Outline { kinds, labels }
    }
}

impl Reader<'_> {
    /// The number of a paragraph, with the text that shows it.
    pub(super) fn number(&mut self, data: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        let shown = data.get(17..).unwrap_or_default();
        let from = self.out.cut(story);
        self.text(shown, story, depth + 1)?;
        let level = data.first().map_or(0, |level| level & 0x7f);
        let levels = self.outline.unwrap_or(USUAL);
        let key = [levels.0.as_flattened(), &[levels.1]].concat();
        let outline = self.out.numbers.outline(&key, &mut self.out.budget, || levels.outline())?;
        let mut text = String::new();
        for inline in story.open.inlines.get(from..).unwrap_or_default() {
            if let InlineKind::Text(letters) = &inline.kind {
                text.push_str(letters);
            }
        }
        // Where a sign is defined, another text is not one, and where nothing is, there is no knowing what it counts.
        let places = if levels.sign(level) == Some(&text) { Vec::new() } else { places(&text, level) };
        self.out.number(story, (from, story.open.inlines.len()), (outline, level), &places)
    }

    /// A style with codes before and after its text starts or ends. The codes stand in the text too.
    pub(super) fn style(&mut self, starts: bool, data: &[u8], story: &mut Story) -> Result<(), Error> {
        if !starts {
            story.styles.pop();
            return Ok(());
        }
        let number = data.get(9).copied().unwrap_or(0);
        let kind = StyleKind::Character;
        let style = match self.out.known_style(kind, number.into()) {
            Some(style) => style,
            None => {
                let new = self.new_style(number, data.get(12..).unwrap_or_default())?;
                self.out.add_style(kind, number.into(), new)?
            }
        };
        if style.is_none() {
            self.out.lose(What::Style, How::Replaced);
        }
        self.out.budget.memory(size_of::<Option<StyleId>>())?;
        story.start_style(style);
        Ok(())
    }

    /// Reads a style from its packet. The code for it has its name too.
    fn new_style(&mut self, number: u8, name: &[u8]) -> Result<Option<NewStyle>, Error> {
        let parts = self.parts;
        self.out.budget.work(parts.packets.len())?;
        let found = parts.styles().find(|style| style.number == number);
        let name = found.map_or(before_zero(name), |style| style.name);
        let mut state = self.out.first.clone();
        for (_, code) in codes(found.map_or(&[], |style| style.before)) {
            self.out.budget.work(1 + code.len())?;
            match code {
                Code::Group(0xd1, 1, data) => {
                    if let Some(font) = self.fonts.of_code(data) {
                        self.out.know_font(font.name.as_ref(), self.fonts.family(font.name.as_ref()))?;
                        state.font = Rc::new(font);
                    }
                }
                Code::Group(group, which, data) => drop(state::change(&mut state, group, which, data)),
                Code::Fixed(code @ (0xc3 | 0xc4), data) => {
                    change_attribute(&mut state, code == 0xc3, data[0])
                }
                _ => {}
            }
        }
        // That of a level of an outline starts with a sign, a letter and the number of the level.
        let (name, level) = match name {
            [0x7f, _, level @ b'1'..=b'9', name @ ..] => (name, Some(char::from(*level))),
            name => (name, None),
        };
        let mut text = String::new();
        for (_, code) in codes(name) {
            match code {
                Code::Letters(letters) => text.push_str(&String::from_utf8_lossy(letters)),
                Code::Fixed(0xc0, data) => text.push_str(letter(data).unwrap_or_default()),
                _ => {}
            }
        }
        if let Some(level) = level {
            text.push(' ');
            text.push(level);
        }
        let name = if text.trim().is_empty() { "Style".to_owned() } else { text };
        Ok(Some(NewStyle { name, heading: None, state }))
    }
}

/// An attribute starts or ends.
pub(super) fn change_attribute(state: &mut State, starts: bool, number: u8) {
    let bit = 1u16.checked_shl(number.into()).unwrap_or(0);
    state.attributes = if starts { state.attributes | bit } else { state.attributes & !bit };
}
