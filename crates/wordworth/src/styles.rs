//! The styles of a file.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error};
use docmeleon_text::{CharProps, ParaProps, Style, StyleId, StyleKind, TabStop};

use crate::file::{Height, Look, Para, byte, long, name, word};
use crate::looks::Looks;

/// Where in a chunk `WSTY` the name of its font is.
const FONT: usize = 51;

/// A style as a file has it, in a chunk `WSTY`. Its places are measured from the edges of the text.
pub(crate) struct Raw {
    name: String,
    number: u16,
    next: u16,
    pub(crate) para: Para,
    font: String,
    size: u16,
}

impl Raw {
    pub(crate) fn of(data: &[u8], version: u32) -> Raw {
        // The version for Windows has the lowest byte first here, and here only. No file has 256 styles.
        let is_turned = byte(data, 20) != 0 && byte(data, 21) == 0;
        let short = |at: usize| if is_turned { word(data, at).swap_bytes() } else { word(data, at) };
        let place = |at: usize| {
            let place = long(data, at);
            i64::from(if is_turned { place.swap_bytes() } else { place }).min(7_000_000)
        };
        let [style, more, color] = [118, 119, 120].map(|at| byte(data, at));
        let para = Para {
            first: place(26),
            left: place(30),
            right: place(34),
            tab: place(38),
            height: Height::of(data.get(42..).unwrap_or_default(), version),
            alignment: byte(data, 44),
            above: byte(data, 45),
            below: byte(data, 46),
            look: Look { font: 0, style, color, has_more: more != 0 },
            is_together: byte(data, 47) != 0,
            is_hyphenated: byte(data, 48) != 0,
            fill: byte(data, 49),
            style: 0,
            has_more: false,
        };
        let from = |at: usize| data.get(at..).unwrap_or_default();
        Raw {
            name: name(from(0).get(..20).unwrap_or(from(0))),
            number: short(20),
            next: short(22),
            para,
            font: name(from(FONT)),
            size: short(112),
        }
    }
}

/// The styles by their numbers, and what each says.
#[derive(Default)]
pub(crate) struct Styles {
    styles: Vec<(Style, u16)>,
    numbers: HashMap<u16, StyleId>,
}

impl Styles {
    /// Adds a style of which the look of paragraphs has been made already.
    pub(crate) fn add(
        &mut self,
        raw: Raw,
        paras: ParaProps,
        looks: &Looks,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        budget.memory(size_of::<Style>() + 2 * (raw.name.len() + raw.font.len()) + 64)?;
        let usual = looks.usual();
        let Look { style, color, .. } = raw.para.look;
        let mut chars = looks.of(raw.font.as_str().into(), raw.size, style, color);
        if raw.font.is_empty() {
            chars = CharProps { font: None, size: None, ..chars };
        }
        let id = StyleId(self.styles.len() as u32);
        let style = Style {
            name: if raw.name.is_empty() { format!("Style {}", raw.number) } else { raw.name },
            kind: StyleKind::Paragraph,
            chars: chars.without(&usual),
            paras,
            ..Style::default()
        };
        self.styles.push((style, raw.next));
        self.numbers.insert(raw.number, id);
        Ok(())
    }

    /// Adds the tab stops of the last style.
    pub(crate) fn set_tabs(&mut self, stops: Vec<TabStop>) {
        if let Some((style, _)) = self.styles.last_mut().filter(|_| !stops.is_empty()) {
            style.paras.tabs = Some(stops);
        }
    }

    pub(crate) fn id(&self, number: u16) -> Option<StyleId> {
        self.numbers.get(&number).copied()
    }

    /// What a style says.
    pub(crate) fn get(&self, id: Option<StyleId>) -> Option<&Style> {
        self.styles.get(id?.0 as usize).map(|(style, _)| style)
    }

    /// The styles of the document.
    pub(crate) fn finish(self) -> Vec<Style> {
        let numbers = self.numbers;
        let next = |(own, (style, next)): (usize, (Style, u16))| {
            let next = numbers.get(&next).copied().filter(|next| next.0 as usize != own);
            Style { next, ..style }
        };
        self.styles.into_iter().enumerate().map(next).collect()
    }
}
