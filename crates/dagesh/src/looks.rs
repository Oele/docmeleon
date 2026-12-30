//! How letters and paragraphs look: what a tag says of that, and what several of them come to.

use std::collections::BTreeMap;
use std::sync::Arc;

use docmeleon_core::{Color, Length, What, divide};
use docmeleon_packing::units;
use docmeleon_text::{
    Alignment, Border, Borders, CharProps, LineSpacing, ParaProps, Position, Sides, Strike, TabKind,
    TabLeader, TabStop, Underline,
};

use crate::file::Tag;
use crate::letters::Letters;
use crate::names::{self, Language};

/// How long a point is.
const POINT: i64 = Length::points(1).smallest();
/// No length is more than four feet.
const MOST: i64 = 48 * Length::PER_INCH;
/// How wide a border is that does not say it.
const LINE: Length = Length::from_smallest(POINT * 3 / 4);

/// What today's names of languages have for none.
const NO_LANGUAGE: &str = "zxx";

/// Where lines stand. The start is at the right in text that goes from right to left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Start,
    Is(Alignment),
}

/// Which way letters go: as they do by themselves, or all the same way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Way {
    #[default]
    Automatic,
    Left,
    Right,
}

/// How letters and a paragraph look, as far as it is said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) chars: CharProps,
    /// How a paragraph stands. Its tab stops are of the kinds that the file has, and its alignment is not here.
    pub(crate) paras: ParaProps,
    pub(crate) side: Option<Side>,
    pub(crate) way: Option<Way>,
    /// The character set of the font, and that of the language.
    pub(crate) set: Option<u8>,
    pub(crate) language_set: Option<u8>,
}

impl Look {
    /// This, and what `base` says where this says nothing.
    pub(crate) fn over(&self, base: &Look) -> Look {
        Look {
            chars: self.chars.over(&base.chars),
            paras: self.paras.over(&base.paras),
            side: self.side.or(base.side),
            way: self.way.or(base.way),
            set: self.set.or(base.set),
            language_set: self.language_set.or(base.language_set),
        }
    }

    /// Only what `other` does not speak of.
    pub(crate) fn except(&self, other: &Look) -> Look {
        let nothing = Look::default();
        Look {
            chars: nothing.chars.where_said(&other.chars, &self.chars),
            paras: nothing.paras.where_said(&other.paras, &self.paras),
            side: self.side.filter(|_| other.side.is_none()),
            way: self.way.filter(|_| other.way.is_none()),
            set: self.set.filter(|_| other.set.is_none()),
            language_set: self.language_set.filter(|_| other.language_set.is_none()),
        }
    }

    /// How the paragraph stands, in the words of the model.
    pub(crate) fn paragraph(&self) -> ParaProps {
        let mut props = self.paras.clone();
        let is_backward = props.right_to_left == Some(true);
        props.alignment = match self.side {
            Some(Side::Is(alignment)) => Some(alignment),
            Some(Side::Start) if !is_backward => Some(Alignment::Left),
            None if props.right_to_left.is_none() => None,
            _ => Some(if is_backward { Alignment::Right } else { Alignment::Left }),
        };
        if let Some(tabs) = &mut props.tabs {
            tabs.sort_by_key(|tab| tab.position);
            tabs.dedup_by_key(|tab| tab.position);
        }
        if is_backward {
            // They count from the right edge, and the model names them as they are at the left one.
            for tab in props.tabs.iter_mut().flatten() {
                tab.kind = match tab.kind {
                    TabKind::Left => TabKind::Right,
                    TabKind::Right => TabKind::Left,
                    kind => kind,
                };
            }
        }
        props
    }

    /// How the bytes of its text are to be taken.
    pub(crate) fn letters(&self) -> Letters {
        let page = |set: Option<u8>| set.and_then(names::code_page);
        let font = self.chars.font.as_deref().unwrap_or_default();
        if self.set.is_some_and(|set| names::has_signs(font, set)) {
            return Letters::Signs;
        }
        let page = page(self.set).or_else(|| page(self.language_set));
        Letters::Page(page.unwrap_or(docmeleon_packing::charset::WINDOWS_WEST))
    }
}

/// What a tag says of how something looks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Said {
    /// It is so from here on.
    Is(Look),
    /// What the styles say holds again, which is this.
    AsStyle(Look),
    /// One more tab stop.
    Tab(TabStop),
    /// The tab stops of the style hold again.
    TabsAsStyle,
    /// Nothing that a document needs.
    Nothing,
    /// Something that the model has no room for, or that is not known.
    Lost(What),
}

/// The fonts, by their numbers, each with its character set.
pub(crate) type Fonts = BTreeMap<u32, (Arc<str>, u8)>;

/// How long a number of something is, of which `unit` is the length of one.
pub(crate) fn length(text: &str, unit: i64) -> Option<Length> {
    let (value, parts, rest) = units::number(text)?;
    let length = divide(value * i128::from(unit), parts);
    (rest.is_empty() && length.abs() <= MOST).then(|| Length::from_smallest(length))
}

/// The same for a number of points.
pub(crate) fn points(text: &str) -> Option<Length> {
    length(text, POINT)
}

/// Lines around something: which sides they are at, and how wide and in which colour each of them is, or all of them.
pub(crate) fn borders<'t>(mut words: impl Iterator<Item = &'t str>) -> Option<Sides<Option<Border>>> {
    let sides: u32 = words.next()?.parse().ok()?;
    let mut lines = Vec::new();
    while let Some(width) = words.next() {
        let (kind, color) = (words.next()?, words.next()?);
        let color = if color == "NONE" { Color::Auto } else { names::color(color, None)? };
        let border = Border { width: points(width)?, color, ..Border::default() };
        lines.push((kind != "0").then_some(border));
        if lines.len() > 8 {
            return None;
        }
    }
    let mut lines = lines.into_iter();
    let mut last = Some(Border { width: LINE, ..Border::default() });
    let mut side = |bit: u32| {
        if sides & bit == 0 {
            return None;
        }
        // One line stands for all that come after it.
        last = lines.next().unwrap_or(last);
        last
    };
    let [top, bottom, left, right] = [1, 2, 4, 8].map(&mut side);
    Some(Sides { top, right, bottom, left })
}

/// What a tag says of how something looks, if that is what it is about. `unit` is the length in which the file counts from left to
/// right.
pub(crate) fn said(tag: &Tag<'_>, fonts: &Fonts, unit: i64) -> Option<Said> {
    let name = str::from_utf8(tag.name()).ok()?;
    let mut words = tag.words();
    let first = words.next().unwrap_or_default();
    // `NONE 12` says that it is as in the style, and that this is 12. For some there is another way to say so.
    let (is_own, value) = match (name, first) {
        ("LANG", "0x0") => (false, words.next().unwrap_or("0x0")),
        (_, "NONE" | "X") => (false, words.next().unwrap_or_default()),
        ("AN" | "QN" | "DIRN", _) => (false, first),
        _ => (true, first),
    };
    let mut look = Look::default();
    let is_known = one(&mut look, name, value, tag, fonts, unit)?;
    Some(match is_known {
        Ok(()) if look == Look::default() => Said::Nothing,
        Ok(()) if is_own => Said::Is(look),
        Ok(()) => Said::AsStyle(look),
        Err(said) => said,
    })
}

/// Sets the one thing that a tag speaks of. None if it is about something else.
fn one(
    look: &mut Look,
    name: &str,
    value: &str,
    tag: &Tag<'_>,
    fonts: &Fonts,
    unit: i64,
) -> Option<Result<(), Said>> {
    let Look { chars, paras, side, way, set, language_set } = look;
    let lost = |what| Some(Err(Said::Lost(what)));
    // What is said, or else why not.
    macro_rules! take {
        ($to:expr, $value:expr, $what:expr) => {
            match $value {
                Some(value) => $to = Some(value),
                None => return lost($what),
            }
        };
    }
    // "B" and "/B", or the one of them behind "X".
    let (switch, is_on) = {
        let word = if tag.rest().is_empty() { name } else { value };
        (name.trim_start_matches('/'), !word.starts_with('/'))
    };
    match switch {
        "B" => chars.bold = Some(is_on),
        "I" => chars.italic = Some(is_on),
        "U" => chars.underline = Some(if is_on { Underline::Single } else { Underline::None }),
        "S" => chars.strike = Some(if is_on { Strike::Single } else { Strike::None }),
        "H" => chars.hidden = Some(is_on),
        "FT" => {
            let font = value.parse().ok().and_then(|number: u32| fonts.get(&number));
            take!(chars.font, font.map(|font| font.0.clone()), What::Font);
            *set = font.map(|font| font.1);
        }
        "SZ" => take!(chars.size, points(value).filter(|size| *size > Length::ZERO), What::CharacterFormat),
        "COLORF" => take!(chars.color, names::color(value, None), What::CharacterFormat),
        "COLORB" => take!(chars.background, names::color(value, None), What::CharacterFormat),
        "POS" => {
            let raised = |by| if by == Length::ZERO { Position::Normal } else { Position::Raised(by) };
            take!(chars.position, points(value).map(raised), What::CharacterFormat);
        }
        // Another number than 0 was never seen, so its unit is not known.
        "EXPAND" if units::number(value).is_some_and(|number| number.0 == 0) => {
            chars.spacing = Some(Length::ZERO);
        }
        "EXPAND" => return lost(What::CharacterFormat),
        "LANG" => {
            let Some(language) = Language::parse(value) else { return lost(What::Language) };
            *language_set = Some(language.set);
            let name = if language.is_none() { Some(NO_LANGUAGE.into()) } else { language.name() };
            take!(chars.language, name.map(Arc::from), What::Language);
        }
        "DIRA" => *way = Some(Way::Automatic),
        "L" => *way = Some(Way::Left),
        "R" => *way = Some(Way::Right),
        "DIRN" => match value {
            "L" => *way = Some(Way::Left),
            "R" => *way = Some(Way::Right),
            _ => *way = Some(Way::Automatic),
        },
        "AL" | "AC" | "AR" | "AJ" | "AS" | "AN" => {
            *side = match if switch == "AN" { value } else { switch } {
                "AL" => Some(Side::Is(Alignment::Left)),
                "AC" => Some(Side::Is(Alignment::Center)),
                "AR" => Some(Side::Is(Alignment::Right)),
                "AJ" => Some(Side::Is(Alignment::Justify)),
                "AS" => Some(Side::Start),
                _ => return lost(What::ParagraphFormat),
            }
        }
        // How the last line stands: as the others.
        "QS" => {}
        "QN" if value == "QS" => {}
        "QL" | "QC" | "QR" | "QJ" | "QN" => return lost(What::ParagraphFormat),
        "IFL" => take!(paras.first_line, length(value, unit), What::ParagraphFormat),
        // For how many lines that holds.
        "INFN" if value == "1" => {}
        "INFN" => return lost(What::ParagraphFormat),
        "IL" => take!(paras.left, length(value, unit), What::ParagraphFormat),
        "IR" => take!(paras.right, length(value, unit), What::ParagraphFormat),
        "SPB" => take!(paras.above, points(value), What::ParagraphFormat),
        "SPA" => take!(paras.below, points(value), What::ParagraphFormat),
        "ALS" => paras.line_spacing = Some(LineSpacing::default()),
        "DPL" if value == "ALS" => paras.line_spacing = Some(LineSpacing::default()),
        "DPL" => {
            let height = points(value).filter(|height| *height > Length::ZERO);
            take!(paras.line_spacing, height.map(LineSpacing::Exactly), What::ParagraphFormat);
        }
        "BORD" => {
            let sides = borders(tag.words()).map(|sides| Borders { sides, ..Borders::default() });
            take!(paras.borders, sides, What::ParagraphFormat);
        }
        "TB0" => paras.tabs = Some(Vec::new()),
        "TBX" => return Some(Err(Said::TabsAsStyle)),
        "TBL" | "TBC" | "TBR" | "TBD" | "TBM" | "TBB" => {
            let kind = match switch {
                "TBL" => TabKind::Left,
                "TBC" => TabKind::Center,
                "TBR" => TabKind::Right,
                "TBB" => TabKind::Bar,
                // By the point, or by the comma.
                _ => TabKind::Decimal,
            };
            let Some(position) = length(value, unit) else { return lost(What::ParagraphFormat) };
            return Some(Err(Said::Tab(TabStop { position, kind, leader: TabLeader::None })));
        }
        // It is always the same, and nothing was seen that it does. The other is how wide the borders of the first version are.
        "BR" | "BORDW" => {}
        _ => return None,
    }
    Some(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{Part, parts};

    fn of(text: &str) -> Option<Said> {
        let fonts = Fonts::from([(1, ("Arial".into(), 22)), (2, ("David".into(), 27))]);
        match parts(text.as_bytes()).next() {
            Some((_, Part::Tag(tag))) => said(&tag, &fonts, Length::PER_INCH),
            other => panic!("{other:?}"),
        }
    }

    fn chars(text: &str) -> CharProps {
        match of(text) {
            Some(Said::Is(look)) => look.chars,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn own_and_as_the_style() {
        assert_eq!(chars("<B>").bold, Some(true));
        assert_eq!(chars("</B>").bold, Some(false));
        assert!(matches!(of("<B X /B>"), Some(Said::AsStyle(look)) if look.chars.bold == Some(false)));
        assert!(matches!(of("<B X B>"), Some(Said::AsStyle(look)) if look.chars.bold == Some(true)));
        assert_eq!(chars("<SZ 10.5>").size, Some(Length::from_smallest(POINT * 21 / 2)));
        let Some(Said::AsStyle(look)) = of("<FT NONE 2>") else { panic!() };
        assert_eq!((look.chars.font.as_deref(), look.letters()), (Some("David"), Letters::Page(1255)));
        assert!(matches!(of("<AN AC>"), Some(Said::AsStyle(_))));
        assert_eq!(of("<QS>"), Some(Said::Nothing));
        assert_eq!(of("<FT 9>"), Some(Said::Lost(What::Font)));
        assert_eq!(of("<SZ x>"), Some(Said::Lost(What::CharacterFormat)));
        assert_eq!(of("<IL 99999999>"), Some(Said::Lost(What::ParagraphFormat)));
        assert_eq!(of("<ZZ>"), None);
    }

    #[test]
    fn lines_around() {
        let widths = |text: &str| {
            let sides = borders(text.split(' ')).unwrap();
            [sides.top, sides.bottom, sides.left, sides.right].map(|side| side.map(|line| line.width))
        };
        let [one, two] = [1, 2].map(|n| Some(Length::points(n)));
        assert_eq!(widths("15 1 1 BLACK"), [one; 4]);
        assert_eq!(widths("14 1 1 BLACK 0.5 0 NONE 2 1 RED"), [None, one, None, two]);
        assert_eq!(widths("2"), [None, Some(LINE), None, None]);
        assert_eq!(widths("0"), [None; 4]);
        assert_eq!(borders("1 2".split(' ')), None);
    }

    #[test]
    fn from_right_to_left() {
        let tab = TabStop { kind: TabKind::Right, ..TabStop::default() };
        let paras = ParaProps { right_to_left: Some(true), tabs: Some(vec![tab]), ..ParaProps::default() };
        let look = Look { paras, side: Some(Side::Start), ..Look::default() };
        let props = look.paragraph();
        assert_eq!(props.alignment, Some(Alignment::Right));
        assert_eq!(props.tabs, Some(vec![TabStop::default()]));
    }
}
