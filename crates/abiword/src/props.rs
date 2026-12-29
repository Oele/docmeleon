//! Properties as text, "font-size:12pt; font-weight:bold", and what they come to.

use std::sync::Arc;

use docmeleon_core::{Color, Length, Rgb, What, divide};
use docmeleon_packing::units::{length, number};
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position,
    Sides, Strike, TabKind, TabLeader, TabStop, Underline,
};

/// How thick a line is that does not say so.
const THIN: Length = Length::twips(15);
/// No more tab stops than this in a paragraph.
const MOST_TABS: usize = 100;

/// The names and the values in a text.
pub(crate) fn pairs(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.split(';').filter_map(|pair| pair.split_once(':')).map(|(name, value)| (name.trim(), value.trim()))
}

/// The value of one of them. The last one counts.
pub(crate) fn value<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    pairs(text).filter(|(known, _)| *known == name).last().map(|(_, value)| value)
}

/// A text without signs that only mean something to a program.
pub(crate) fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// What the properties of letters and paragraphs say.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Said {
    pub(crate) chars: CharProps,
    pub(crate) paras: ParaProps,
    pub(crate) list: ListWords,
    /// Where tab stops are that a paragraph does not say.
    pub(crate) usual_tab: Option<Length>,
    /// Whether something was lost: what a document cannot say of characters, and what is not known here.
    pub(crate) has_lost: [bool; 2],
}

/// What a paragraph says of the list that it is in.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ListWords {
    /// The name of its kind, "Numbered List".
    pub(crate) kind: Option<String>,
    pub(crate) start: Option<u32>,
    /// What the label is like: "%L" is the number.
    pub(crate) label: Option<String>,
    /// What is between the numbers of two levels.
    pub(crate) between: Option<String>,
    pub(crate) font: Option<Arc<str>>,
}

/// What was lost, for each place in [`Said::has_lost`].
pub(crate) const LOST: [What; 2] = [What::CharacterFormat, What::Unknown];

impl Said {
    /// Reads a text with properties.
    pub(crate) fn of(text: &str) -> Said {
        let mut said = Said::default();
        let mut edges = Edges::default();
        for (name, value) in pairs(text) {
            let is_known = said.chars(name, value)
                || said.paras(name, value)
                || said.list(name, value)
                || edges.take(name, value);
            said.has_lost[1] |= !is_known && !is_nothing(name, value);
        }
        if edges.is_any() {
            let sides = edges.sides.map(|edge| edge.border(false));
            said.paras.borders =
                Some(Borders { sides, between: None, room: edges.sides.map(|edge| edge.room) });
        }
        said
    }

    fn chars(&mut self, name: &str, value: &str) -> bool {
        let chars = &mut self.chars;
        match name {
            "font-family" => chars.font = font(value),
            "font-size" => chars.size = length(value).filter(|size| *size > Length::ZERO),
            "font-weight" => {
                chars.bold = match number(value) {
                    Some((weight, parts, "")) => Some(weight >= 600 * parts),
                    _ => Some(value.starts_with("bold")),
                }
            }
            "font-style" => chars.italic = Some(matches!(value, "italic" | "oblique")),
            "font-variant" => {
                let is_small = value == "small-caps";
                if is_small || chars.capitals.is_none() {
                    chars.capitals = Some(if is_small { Capitals::Small } else { Capitals::None });
                }
            }
            "text-transform" => {
                if value == "uppercase" {
                    chars.capitals = Some(Capitals::All);
                } else {
                    chars.capitals = chars.capitals.or(Some(Capitals::None));
                    self.has_lost[0] |= value != "none";
                }
            }
            "text-decoration" => {
                let has = |line: &str| value.split_ascii_whitespace().any(|word| word == line);
                chars.underline = Some(if has("underline") { Underline::Single } else { Underline::None });
                chars.strike = Some(if has("line-through") { Strike::Single } else { Strike::None });
                self.has_lost[0] |= has("overline") || has("topline") || has("bottomline");
            }
            "text-position" => {
                chars.position = Some(match value {
                    "superscript" => Position::Super,
                    "subscript" => Position::Sub,
                    _ => Position::Normal,
                });
            }
            "color" => chars.color = color(value),
            "bgcolor" => chars.background = color(value),
            "display" => chars.hidden = Some(value == "none"),
            "lang" => chars.language = language(value),
            "font-stretch" => self.has_lost[0] |= value != "normal",
            _ => return false,
        }
        true
    }

    fn paras(&mut self, name: &str, value: &str) -> bool {
        let paras = &mut self.paras;
        match name {
            "text-align" => {
                paras.alignment = match value {
                    "left" | "start" => Some(Alignment::Left),
                    "center" => Some(Alignment::Center),
                    "right" | "end" => Some(Alignment::Right),
                    "justify" => Some(Alignment::Justify),
                    _ => None,
                }
            }
            "margin-left" => paras.left = length(value),
            "margin-right" => paras.right = length(value),
            "text-indent" => paras.first_line = length(value),
            "margin-top" => paras.above = length(value).map(not_less),
            "margin-bottom" => paras.below = length(value).map(not_less),
            "line-height" => paras.line_spacing = spacing(value),
            "tabstops" => paras.tabs = Some(tabs(value)),
            "keep-together" => paras.keep_together = Some(is_on(value)),
            "keep-with-next" => paras.keep_with_next = Some(is_on(value)),
            // How many lines stay together at the start or the end of a page.
            "widows" | "orphans" => {
                let is_some = value.parse().is_ok_and(|lines: u32| lines > 0);
                paras.widow_control = Some(is_some || paras.widow_control == Some(true));
            }
            "dom-dir" => paras.right_to_left = Some(value == "rtl"),
            "background-color" => paras.background = color(value),
            "default-tab-interval" => self.usual_tab = length(value).filter(|tab| *tab > Length::ZERO),
            _ => return false,
        }
        true
    }

    fn list(&mut self, name: &str, value: &str) -> bool {
        let list = &mut self.list;
        let value = Some(value).filter(|value| *value != "NULL");
        match name {
            "list-style" => list.kind = value.map(str::to_owned),
            "start-value" => list.start = value.and_then(|value| value.parse().ok()),
            "list-delim" => list.label = value.map(str::to_owned),
            "list-decimal" => list.between = value.map(str::to_owned),
            "field-font" => list.font = value.and_then(font),
            _ => return false,
        }
        true
    }
}

/// Whether nothing is lost with a property that is not known here.
fn is_nothing(name: &str, value: &str) -> bool {
    matches!(value, "" | "normal" | "none" | "transparent" | "NULL")
        // The number of an item for the program itself, how large a field was, and whether all letters in a stretch are alike.
        || matches!(name, "list-tag" | "width" | "height" | "homogeneous" | "homogeneuos" | "field-color")
        || matches!((name, value), ("dir-override", "ltr"))
        // What some versions wrote with every paragraph.
        || name == "format" || name.starts_with("toc-") || name.starts_with("text-folded")
}

fn font(value: &str) -> Option<Arc<str>> {
    let name = value.trim_matches(['"', '\'']);
    let is_name = !matches!(name, "" | "(null)" | "NULL") && !name.contains(char::is_control);
    is_name.then(|| name.into())
}

/// A language, "en-GB"; "zxx" stands for none.
pub(crate) fn language(value: &str) -> Option<Arc<str>> {
    match value {
        "-none-" => Some("zxx".into()),
        _ => {
            let is_name = value.len() >= 2 && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
            is_name.then(|| value.into())
        }
    }
}

/// A colour, "ff8000", or none at all as `Auto`.
pub(crate) fn color(value: &str) -> Option<Color> {
    if value == "transparent" {
        return Some(Color::Auto);
    }
    let digits = value.trim_start_matches('#');
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, bytes @ ..] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some(Color::Rgb(Rgb::from_bytes(bytes)))
}

fn not_less(length: Length) -> Length {
    length.max(Length::ZERO)
}

pub(crate) fn is_on(value: &str) -> bool {
    matches!(value, "1" | "yes" | "on" | "true")
}

/// "1.5" times the height of a line, "12pt" exactly, or "12pt+" at least.
fn spacing(value: &str) -> Option<LineSpacing> {
    if let Some(value) = value.strip_suffix('+') {
        return length(value).filter(|height| *height > Length::ZERO).map(LineSpacing::AtLeast);
    }
    if let Some((lines, parts, "")) = number(value) {
        const PER_LINE: u32 = 10_000;
        let lines = u32::try_from(divide(lines * i128::from(PER_LINE), parts)).ok()?;
        return (lines > 0).then(|| LineSpacing::Multiple(Lines::new(lines, PER_LINE)));
    }
    length(value).filter(|height| *height > Length::ZERO).map(LineSpacing::Exactly)
}

/// "0.5in/L0,1in/D1": places, a letter for how text stands there, and a number for what fills the room before it.
fn tabs(value: &str) -> Vec<TabStop> {
    let mut tabs: Vec<TabStop> = value
        .split(',')
        .filter_map(|tab| {
            let (place, kind) = tab.split_once('/').unwrap_or((tab, "L"));
            let mut kind = kind.trim().chars();
            let position = length(place).filter(|place| *place > Length::ZERO)?;
            let of = match kind.next() {
                Some('C') => TabKind::Center,
                Some('R') => TabKind::Right,
                Some('D') => TabKind::Decimal,
                Some('B') => TabKind::Bar,
                _ => TabKind::Left,
            };
            let leader = match kind.next() {
                Some('1') => TabLeader::Dots,
                Some('2') => TabLeader::Hyphens,
                Some('3') => TabLeader::Line,
                _ => TabLeader::None,
            };
            Some(TabStop { position, kind: of, leader })
        })
        .take(MOST_TABS)
        .collect();
    tabs.sort_by_key(|tab| tab.position);
    tabs.dedup_by_key(|tab| tab.position);
    tabs
}

/// What is said of one side of a paragraph or a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Edge {
    kind: Option<Option<BorderKind>>,
    width: Option<Length>,
    color: Option<Color>,
    pub(crate) room: Length,
}

impl Edge {
    /// The line there, if there is one; whether there is if nothing is said.
    pub(crate) fn border(self, usual: bool) -> Option<Border> {
        let kind = self.kind.unwrap_or(usual.then_some(BorderKind::Single))?;
        let width = self.width.filter(|width| *width > Length::ZERO).unwrap_or(THIN);
        Some(Border { kind, width, color: self.color.unwrap_or_default() })
    }
}

/// What is said of all sides.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Edges {
    pub(crate) sides: Sides<Edge>,
}

impl Edges {
    /// Takes a property, if it is one of a side: "left-style:1".
    pub(crate) fn take(&mut self, name: &str, value: &str) -> bool {
        let Some((side, what)) = name.split_once('-') else { return false };
        let edge = match side {
            "left" => &mut self.sides.left,
            "right" => &mut self.sides.right,
            "top" => &mut self.sides.top,
            "bot" | "bottom" => &mut self.sides.bottom,
            _ => return false,
        };
        match what {
            "style" => {
                edge.kind = Some(match value {
                    "0" | "none" => None,
                    "2" | "dotted" => Some(BorderKind::Dotted),
                    "3" | "dashed" => Some(BorderKind::Dashed),
                    _ => Some(BorderKind::Single),
                });
            }
            "color" => edge.color = color(value),
            "thickness" => edge.width = length(value),
            "space" => edge.room = length(value).map(not_less).unwrap_or_default(),
            _ => return false,
        }
        true
    }

    pub(crate) fn is_any(&self) -> bool {
        *self != Edges::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_letters_are_like() {
        let said = Said::of(
            "font-family:Times New Roman; font-size:24 pt; font-weight:bold; font-style:italic; color:1e90ff;\
             text-decoration:underline line-through; text-position:superscript; lang:en-GB; bgcolor:transparent",
        );
        let chars = said.chars;
        assert_eq!((chars.font.as_deref(), chars.size), (Some("Times New Roman"), Some(Length::points(24))));
        assert_eq!((chars.bold, chars.italic), (Some(true), Some(true)));
        assert_eq!((chars.underline, chars.strike), (Some(Underline::Single), Some(Strike::Single)));
        assert_eq!(chars.position, Some(Position::Super));
        assert_eq!(chars.color, Some(Color::Rgb(Rgb::from_bytes([0x1e, 0x90, 0xff]))));
        assert_eq!((chars.background, chars.language.as_deref()), (Some(Color::Auto), Some("en-GB")));
        assert_eq!((said.paras, said.has_lost), (ParaProps::default(), [false; 2]));
        assert_eq!(Said::of("font-family:(null); font-size:0pt; color:red; lang:"), Said::default());
        assert_eq!(Said::of("font-variant:small-caps").chars.capitals, Some(Capitals::Small));
        assert_eq!(Said::of("text-decoration:overline").has_lost, [true, false]);
        assert_eq!(Said::of("glow:3pt; list-tag:12").has_lost, [false, true]);
    }

    #[test]
    fn how_paragraphs_stand() {
        let paras = Said::of(
            "text-align:justify; margin-left:1in; margin-top:-3pt; text-indent:-0.5in; widows:2; keep-with-next:yes;\
             tabstops:2in/R1,1.0in/L0, 0in/L, 25.4mm; line-height:12pt+; left-style:2; left-thickness:1pt",
        )
        .paras;
        assert_eq!((paras.alignment, paras.left), (Some(Alignment::Justify), Some(Length::points(72))));
        assert_eq!((paras.above, paras.first_line), (Some(Length::ZERO), Some(Length::points(-36))));
        assert_eq!((paras.widow_control, paras.keep_with_next), (Some(true), Some(true)));
        let tabs = paras.tabs.unwrap();
        assert_eq!(tabs.len(), 2);
        assert_eq!((tabs[1].kind, tabs[1].leader), (TabKind::Right, TabLeader::Dots));
        assert_eq!(paras.line_spacing, Some(LineSpacing::AtLeast(Length::points(12))));
        let borders = paras.borders.unwrap();
        let line = Border { kind: BorderKind::Dotted, width: Length::points(1), color: Color::Auto };
        assert_eq!((borders.sides.left, borders.sides.top), (Some(line), None));
        assert_eq!(spacing("1.5"), Some(LineSpacing::Multiple(Lines::new(3, 2))));
        assert_eq!(spacing("14pt"), Some(LineSpacing::Exactly(Length::points(14))));
        assert_eq!([spacing("0"), spacing("-1.0"), spacing("x"), spacing("+")], [None; 4]);
        assert_eq!(value("a:1; b:2; a:3", "a"), Some("3"));
    }
}
