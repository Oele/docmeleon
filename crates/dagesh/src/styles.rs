//! Styles by name.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_packing::charset;
use docmeleon_text::{CharProps, Document, ParaProps, Style, StyleId, StyleKind, Underline};

use crate::looks::Look;

/// The styles of a file, in the order in which it has them.
#[derive(Debug, Default)]
pub(crate) struct Styles {
    all: Vec<Definition>,
    by_name: HashMap<Vec<u8>, usize>,
    /// How many of them are in the document.
    settled: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Definition {
    pub(crate) name: Vec<u8>,
    pub(crate) kind: StyleKind,
    /// The name of the style that it is based on.
    pub(crate) base: Option<Vec<u8>>,
    /// What it says: at first only itself, and once it is in the document with all that it is based on.
    pub(crate) look: Look,
}

impl Styles {
    /// Takes a style. The first of a name counts.
    pub(crate) fn add(&mut self, definition: Definition, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(2 * size_of::<Definition>() + size_of::<Style>() + 3 * definition.name.len())?;
        self.by_name.entry(definition.name.clone()).or_insert(self.all.len());
        self.all.push(definition);
        Ok(())
    }

    /// The place of a style in the document, its kind and how it looks. One that the file does not have is made, and `is_missing`
    /// says so if nothing is known of it.
    pub(crate) fn find(
        &mut self,
        name: &[u8],
        base: &Look,
        document: &mut Document,
        budget: &mut Budget,
    ) -> Result<Found, Error> {
        let (at, is_missing) = self.place(name, budget)?;
        self.settle(base, document, budget)?;
        Ok(Found { at, is_missing })
    }

    pub(crate) fn kind(&self, at: usize) -> StyleKind {
        self.all[at].kind
    }

    /// How a style looks with all that it is based on.
    pub(crate) fn look(&self, at: usize) -> &Look {
        &self.all[at].look
    }

    fn place(&mut self, name: &[u8], budget: &mut Budget) -> Result<(usize, bool), Error> {
        if let Some(&at) = self.by_name.get(name) {
            return Ok((at, false));
        }
        let known = of_the_program(name);
        let is_missing = known.is_none();
        let definition = known.unwrap_or_default();
        self.add(Definition { name: name.to_vec(), ..definition }, budget)?;
        Ok((self.all.len() - 1, is_missing))
    }

    /// Puts the styles that are new into the document.
    pub(crate) fn settle(
        &mut self,
        default: &Look,
        document: &mut Document,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        let first = self.settled;
        // More of them come up on the way, as what others are based on.
        let mut bases = Vec::new();
        while let Some(style) = self.all.get(self.settled) {
            self.settled += 1;
            let base = style.base.clone();
            let at = base.filter(|base| *base != style.name).map(|base| self.place(&base, budget));
            bases.push(at.transpose()?.map(|(at, _)| at));
        }
        let mut is_done = vec![false; bases.len()];
        for start in first..self.all.len() {
            // Down to a style that is done or is based on none, and back.
            let mut path = Vec::new();
            let mut next = Some(start);
            while let Some(at) = next.filter(|&at| at >= first && !is_done[at - first]) {
                is_done[at - first] = true;
                path.push(at);
                next = bases[at - first];
            }
            // In a circle the last one is based on none.
            if let (Some(&last), Some(base)) = (path.last(), next)
                && path.contains(&base)
            {
                bases[last - first] = None;
            }
            for at in path.into_iter().rev() {
                if let Some(base) = bases[at - first] {
                    self.all[at].look = self.all[at].look.over(&self.all[base].look);
                }
            }
        }
        for (style, &base) in self.all[first..].iter().zip(&bases) {
            let of = |look: &Look| look.over(default);
            let below = base.map_or_else(|| default.clone(), |base| of(&self.all[base].look));
            let whole = of(&style.look);
            let mut paras = ParaProps::default();
            if style.kind == StyleKind::Paragraph {
                paras = whole.paragraph().without(&below.paragraph());
                paras.outline_level = outline_level(&style.name);
            }
            document.styles.push(Style {
                name: charset::decode(charset::WINDOWS_WEST, &style.name).replace(char::is_control, " "),
                kind: style.kind,
                based_on: base.map(id),
                chars: whole.chars.without(&below.chars),
                paras,
                ..Style::default()
            });
        }
        Ok(())
    }
}

/// Where a style was found.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Found {
    pub(crate) at: usize,
    pub(crate) is_missing: bool,
}

pub(crate) fn id(at: usize) -> StyleId {
    StyleId(u32::try_from(at).unwrap_or(u32::MAX))
}

/// The level of a heading, by the name of its style: "Heading 1", "heading_1", "H1".
fn outline_level(name: &[u8]) -> Option<u8> {
    let (digit, name) = name.split_last()?;
    let name = name.strip_suffix(b" ").or(name.strip_suffix(b"_")).unwrap_or(name);
    let is_heading = name.eq_ignore_ascii_case(b"heading") || name == b"H";
    (is_heading && matches!(digit, b'1'..=b'9')).then(|| digit - b'0')
}

/// Styles that a file may use without having them: those of the first version, and those of the sheet for pages of the World Wide Web
/// that comes with the program.
fn of_the_program(name: &[u8]) -> Option<Definition> {
    let points = |n| Some(Length::points(n));
    let from_right = |is| ParaProps { right_to_left: Some(is), ..ParaProps::default() };
    let italic = CharProps { italic: Some(true), ..CharProps::default() };
    let bold = CharProps { bold: Some(true), ..CharProps::default() };
    let sized = |n| CharProps { size: points(n), ..CharProps::default() };
    let same_width = CharProps { font: Some("Courier New".into()), ..CharProps::default() };
    let centimetre = Some(Length::from_smallest(Length::PER_INCH * 100 / 254));
    let nothing = CharProps::default();
    let more = |chars, paras| (StyleKind::Paragraph, Some("HTMLpar"), chars, paras);
    let letters = |chars| (StyleKind::Character, None, chars, ParaProps::default());
    let heading = |size| {
        let chars = CharProps { bold: Some(true), ..sized(size) };
        more(chars, ParaProps { below: points(4), ..ParaProps::default() })
    };
    let (kind, base, chars, paras) = match str::from_utf8(name).ok()? {
        "NormalParL" => (StyleKind::Paragraph, None, nothing, from_right(false)),
        "NormalParH" => (StyleKind::Paragraph, None, nothing, from_right(true)),
        "HTMLpar" => {
            let above = ParaProps { above: points(12), ..ParaProps::default() };
            (StyleKind::Paragraph, Some("NormalPar"), nothing, above)
        }
        "H1" => heading(24),
        "H2" => heading(18),
        "H3" => heading(14),
        "H4" => heading(12),
        "H5" => heading(10),
        "H6" => heading(8),
        "Address" | "Credit" | "Margin" | "Note" => more(italic, ParaProps::default()),
        "Footnote" => more(nothing, ParaProps::default()),
        "PreFormatted" => more(same_width, from_right(false)),
        "Quotation" => {
            more(nothing, ParaProps { left: centimetre, right: centimetre, ..ParaProps::default() })
        }
        "Emphasis" | "Citation" | "Short Quotation" | "Abbreviation" | "Variable Name" => letters(italic),
        "Strong" | "Argument" => letters(bold),
        "Code" | "Terminal" | "Sample" => letters(same_width),
        "Command" | "Keyboard" => letters(same_width.over(&bold)),
        "Defining Instance" => {
            letters(CharProps { underline: Some(Underline::Single), ..CharProps::default() })
        }
        "Big" => letters(sized(16)),
        "Small" => letters(sized(8)),
        _ => return None,
    };
    let look = Look { chars, paras, ..Look::default() };
    Some(Definition { name: Vec::new(), kind, base: base.map(|base| base.as_bytes().to_vec()), look })
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn definition(name: &str, base: Option<&str>, size: Option<i64>) -> Definition {
        let chars = CharProps { size: size.map(Length::points), ..CharProps::default() };
        let base = base.map(|base| base.as_bytes().to_vec());
        let look = Look { chars, ..Look::default() };
        Definition { name: name.into(), base, look, ..Definition::default() }
    }

    #[test]
    fn chains_and_circles() {
        let (mut styles, mut document) = (Styles::default(), Document::default());
        let mut budget = Budget::new(&Limits::default());
        for style in [
            definition("c", Some("b"), None),
            definition("b", Some("a"), Some(9)),
            definition("a", None, Some(20)),
            definition("x", Some("y"), Some(7)),
            definition("y", Some("x"), None),
            definition("z", Some("z"), None),
        ] {
            styles.add(style, &mut budget).unwrap();
        }
        let default = Look::default();
        let found = styles.find(b"c", &default, &mut document, &mut budget).unwrap();
        assert_eq!((found.at, found.is_missing), (0, false));
        assert_eq!(styles.look(0).chars.size, Some(Length::points(9)));
        assert_eq!(document.styles[0].based_on, Some(StyleId(1)));
        assert!(document.styles[0].chars.is_empty());
        // One of a circle is based on none.
        assert_eq!([3, 4].map(|at| document.styles[at].based_on), [Some(StyleId(4)), None]);
        assert_eq!(document.styles[5].based_on, None);
        // One that the file does not have, but uses.
        let found = styles.find(b"H1", &default, &mut document, &mut budget).unwrap();
        assert!(!found.is_missing);
        let names: Vec<_> = document.styles[6..].iter().map(|style| &style.name[..]).collect();
        assert_eq!(names, ["H1", "HTMLpar", "NormalPar"]);
        assert_eq!(styles.look(6).paras.above, Some(Length::points(12)));
        assert_eq!(document.styles[6].paras.outline_level, Some(1));
        assert!(styles.find(b"own", &default, &mut document, &mut budget).unwrap().is_missing);
    }

    #[test]
    fn headings() {
        for (name, level) in [
            ("H2", Some(2)),
            ("Heading 1", Some(1)),
            ("heading_9", Some(9)),
            ("Heading0", None),
            ("H ", None),
        ] {
            assert_eq!(outline_level(name.as_bytes()), level, "{name}");
        }
        assert_eq!(outline_level(b""), None);
    }
}
