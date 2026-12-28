//! What a file says of characters and paragraphs (ECMA-376 part 1, 17.3.1 and 17.3.2), in the model's terms.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Color, How, Length, Rgb, Unit, What};
use docmeleon_packing::windows_font;
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position,
    Sides, Strike, TabKind, TabLeader, TabStop, Underline,
};

use super::package::Package;
use crate::names::{Element, Node, Of, has, is_on, switch, val};

/// The farthest that a measure may be, in twips.
const FARTHEST: i64 = 1_000_000;
/// Names of fonts in a file.
const MOST_FONTS: usize = 20_000;

/// What was lost of what an element says.
pub(super) type Lost = Vec<(What, How)>;

/// Which letters text is in, as Word sees it: each can have a font of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Script {
    West,
    East,
    /// Arabic, Hebrew, the scripts of India: Word calls them complex.
    Complex,
}

/// What is said of letters in one of the other two scripts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Other {
    font: Option<Arc<str>>,
    pub(super) size: Option<Length>,
    bold: Option<bool>,
    italic: Option<bool>,
    language: Option<Arc<str>>,
}

impl Other {
    fn over(&self, base: &Other) -> Other {
        Other {
            font: self.font.clone().or_else(|| base.font.clone()),
            size: self.size.or(base.size),
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            language: self.language.clone().or_else(|| base.language.clone()),
        }
    }
}

/// What a `w:rPr` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Chars {
    pub(super) props: CharProps,
    pub(super) east: Other,
    pub(super) complex: Other,
    /// The text counts as that of a complex script, whatever its letters.
    pub(super) is_complex: Option<bool>,
}

impl Chars {
    pub(super) fn over(&self, base: &Chars) -> Chars {
        Chars {
            props: self.props.over(&base.props),
            east: self.east.over(&base.east),
            complex: self.complex.over(&base.complex),
            is_complex: self.is_complex.or(base.is_complex),
        }
    }

    /// What it says of text in a script.
    pub(super) fn of(&self, script: Script) -> CharProps {
        let props = self.props.clone();
        match script {
            Script::West => props,
            // The size and the weight are those of all text.
            Script::East => {
                CharProps { font: self.east.font.clone(), language: self.east.language.clone(), ..props }
            }
            Script::Complex => {
                let Other { font, size, bold, italic, language } = self.complex.clone();
                CharProps { font, size, bold, italic, language, ..props }
            }
        }
    }
}

/// The names that a file has for fonts, those of its theme among them.
pub(super) struct Names {
    theme: [[Option<Arc<str>>; 3]; 2],
    fonts: HashMap<String, Arc<str>>,
    /// Which fonts have signs in the place of letters, as far as the file says.
    signs: HashMap<String, bool>,
}

impl Names {
    pub(super) fn new(package: &Package) -> Names {
        let theme = package.theme_fonts().map(|fonts| fonts.map(|name| name.map(Arc::from)));
        Names { theme, fonts: HashMap::new(), signs: package.sign_fonts() }
    }

    /// Whether the letters of a font are signs. Text in it says them by the codes that letters have elsewhere.
    pub(super) fn has_signs(&self, font: &str) -> bool {
        let known = self.signs.get(font).copied();
        known.unwrap_or_else(|| windows_font::has_signs(font))
    }

    /// The same name is there once.
    pub(super) fn known(&mut self, name: &str) -> Arc<str> {
        let name = name.trim();
        if let Some(known) = self.fonts.get(name) {
            return known.clone();
        }
        let new: Arc<str> = name.into();
        if self.fonts.len() < MOST_FONTS {
            self.fonts.insert(name.to_owned(), new.clone());
        }
        new
    }

    /// The font that a `w:rFonts` names for a script: one of the theme counts before one by its name.
    fn font(&mut self, node: &Element, script: Script) -> Option<Arc<str>> {
        let (themed, names, at): (&[&str], &[&str], usize) = match script {
            Script::West => (&["asciiTheme", "hAnsiTheme"], &["ascii", "hAnsi"], 0),
            Script::East => (&["eastAsiaTheme"], &["eastAsia"], 1),
            Script::Complex => (&["cstheme", "csTheme"], &["cs"], 2),
        };
        let of_theme = themed
            .iter()
            .find_map(|name| node.get(name))
            .and_then(|name| self.theme[usize::from(!name.starts_with("major"))][at].clone());
        let name = || names.iter().find_map(|name| node.get(name)).filter(|name| !name.trim().is_empty());
        of_theme.or_else(|| name().map(|name| self.known(name)))
    }

    /// What a `w:rPr` says, but for its style.
    pub(super) fn chars(&mut self, node: &Node, lost: &mut Lost) -> Chars {
        let mut chars = Chars::default();
        let props = &mut chars.props;
        let (mut raised, mut script) = (None, None);
        let (mut shade, mut mark) = (None, None);
        for n in node.children.iter().filter(|n| n.of == Of::Word) {
            let on = is_on(n);
            let mut lose = |is_lost: bool, how| {
                if is_lost {
                    lost.push((What::CharacterFormat, how));
                }
            };
            match n.name {
                "rFonts" => {
                    props.font = self.font(n, Script::West);
                    chars.east.font = self.font(n, Script::East);
                    chars.complex.font = self.font(n, Script::Complex);
                }
                "b" => props.bold = Some(on),
                "i" => props.italic = Some(on),
                "bCs" => chars.complex.bold = Some(on),
                "iCs" => chars.complex.italic = Some(on),
                "sz" => props.size = val(n).and_then(half_points).filter(|size| *size > Length::ZERO),
                "szCs" => {
                    chars.complex.size = val(n).and_then(half_points).filter(|size| *size > Length::ZERO);
                }
                "outline" => props.outline = Some(on),
                "shadow" => props.shadow = Some(on),
                "vanish" => props.hidden = Some(on),
                "color" => props.color = val(n).map(color),
                "spacing" => props.spacing = val(n).and_then(measure),
                "position" => raised = val(n).and_then(half_points),
                "vertAlign" => script = val(n),
                "u" => {
                    props.underline = val(n).map(underline);
                    lose(n.get("color").is_some_and(|c| c != "auto"), How::Approximated);
                }
                "highlight" => mark = val(n).and_then(highlight),
                "shd" => shade = shading(n),
                "lang" => {
                    let mut language = |name: &str| {
                        n.get(name).filter(|name| !name.trim().is_empty()).map(|name| self.known(name))
                    };
                    props.language = language("val");
                    chars.east.language = language("eastAsia");
                    chars.complex.language = language("bidi");
                }
                "rtl" | "cs" => chars.is_complex = Some(on || chars.is_complex == Some(true)),
                "emboss" | "imprint" => lose(on, How::Dropped),
                "w" => lose(!matches!(val(n), Some("100" | "100%") | None), How::Dropped),
                "effect" | "em" => lose(val(n).is_some_and(|v| v != "none"), How::Dropped),
                "bdr" => lose(border(n, &mut Lost::new()).is_some(), How::Dropped),
                "fitText" | "eastAsianLayout" => lose(true, How::Dropped),
                _ => {}
            }
        }
        let [strike, double] = ["strike", "dstrike"].map(|name| switch(node, name));
        props.strike = match (strike, double) {
            (_, Some(true)) => Some(Strike::Double),
            (Some(true), _) => Some(Strike::Single),
            (None, None) => None,
            _ => Some(Strike::None),
        };
        let [all, small] = ["caps", "smallCaps"].map(|name| switch(node, name));
        props.capitals = match (all, small) {
            (Some(true), _) => Some(Capitals::All),
            (_, Some(true)) => Some(Capitals::Small),
            (None, None) => None,
            _ => Some(Capitals::None),
        };
        let is_raised = raised.is_some_and(|by| by != Length::ZERO);
        if is_raised && matches!(script, Some("superscript" | "subscript")) {
            // In Word both hold.
            lost.push((What::CharacterFormat, How::Approximated));
        }
        props.position = match (script, raised) {
            (Some("superscript"), _) => Some(Position::Super),
            (Some("subscript"), _) => Some(Position::Sub),
            (_, Some(by)) if by != Length::ZERO => Some(Position::Raised(by)),
            (None, None) => None,
            _ => Some(Position::Normal),
        };
        props.background = match (mark, shade) {
            (Some(Some(mark)), _) => Some(mark),
            (_, Some(shade)) => Some(shade),
            (Some(None), None) => Some(Color::Auto),
            (None, None) => None,
        };
        chars
    }
}

/// A side that a paragraph says something of: its line, if there is one, and the room before it.
type Side = Option<(Option<Border>, Length)>;

/// What a `w:pPr` says, but for its style, its list and its section. Left is where lines start, also in a text that goes from
/// right to left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Paras {
    /// Without tab stops and lines, and with an alignment for text that goes from left to right.
    pub(super) props: ParaProps,
    /// Tab stops that it adds or takes away.
    tabs: Vec<(Length, Option<TabStop>)>,
    /// The lines above, at the right, below, at the left and between.
    borders: [Side; 5],
}

/// A number with a point in it, in ten thousandths.
pub(super) fn decimal(text: &str) -> Option<i64> {
    let n = text.trim();
    let (is_negative, n) = n.strip_prefix('-').map_or((false, n), |n| (true, n));
    let n = n.strip_prefix('+').unwrap_or(n);
    let (whole, parts) = n.split_once('.').unwrap_or((n, ""));
    if whole.is_empty() && parts.is_empty() || !whole.bytes().chain(parts.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    // One with too many figures is as large as can be.
    let whole: i64 = if whole.is_empty() { 0 } else { whole.parse().unwrap_or(i64::MAX) };
    let parts: i64 = format!("{parts:0<4}")[..4].parse().ok()?;
    let n = whole.min(1 << 40) * i64::from(PARTS) + parts;
    Some(if is_negative { -n } else { n })
}

/// How many parts of one [`decimal`] counts.
pub(super) const PARTS: u32 = 10_000;

/// A number of a length's units, or one with its unit as the Strict form may have it.
pub(super) fn number(text: &str, own_unit: u32) -> Option<Length> {
    let text = text.trim();
    let end = text.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(text.len());
    let (n, unit) = text.split_at(end);
    let per_inch = match unit {
        "" => own_unit * PARTS,
        "pt" => 72 * PARTS,
        "in" => PARTS,
        "cm" => 25_400,
        "mm" => 254_000,
        "pc" | "pi" => 6 * PARTS,
        "px" => 96 * PARTS,
        _ => return None,
    };
    let most = Length::twips(FARTHEST);
    Some(Length::new(decimal(n)?, Unit::per_inch(per_inch)).clamp(-most, most))
}

/// A measure in twentieths of a point.
pub(super) fn measure(text: &str) -> Option<Length> {
    number(text, 1440)
}

/// The same of sizes, which are in half points.
pub(super) fn half_points(text: &str) -> Option<Length> {
    number(text, 144)
}

/// A colour by its name in a file, six figures or "auto".
pub(super) fn color(text: &str) -> Color {
    let part = |at: usize| u8::from_str_radix(text.get(at..at + 2)?, 16).ok();
    match (part(0), part(2), part(4)) {
        (Some(red), Some(green), Some(blue)) if text.len() == 6 => {
            Color::Rgb(Rgb::from_bytes([red, green, blue]))
        }
        _ => Color::Auto,
    }
}

fn underline(kind: &str) -> Underline {
    match kind {
        "none" => Underline::None,
        "words" => Underline::Words,
        "double" | "wavyDouble" => Underline::Double,
        "thick" => Underline::Thick,
        "dotted" | "dottedHeavy" => Underline::Dotted,
        "dash" | "dashedHeavy" | "dashLong" | "dashLongHeavy" => Underline::Dashed,
        "dotDash" | "dashDotHeavy" => Underline::DashDot,
        "dotDotDash" | "dashDotDotHeavy" => Underline::DashDotDot,
        "wave" | "wavyHeavy" => Underline::Wave,
        _ => Underline::Single,
    }
}

/// The colour of a marker pen; none within if there is no such mark.
fn highlight(name: &str) -> Option<Option<Color>> {
    let bytes = match name {
        "none" => return Some(None),
        "black" => [0, 0, 0],
        "blue" => [0, 0, 255],
        "cyan" => [0, 255, 255],
        "darkBlue" => [0, 0, 128],
        "darkCyan" => [0, 128, 128],
        "darkGray" => [128, 128, 128],
        "darkGreen" => [0, 128, 0],
        "darkMagenta" => [128, 0, 128],
        "darkRed" => [128, 0, 0],
        "darkYellow" => [128, 128, 0],
        "green" => [0, 255, 0],
        "lightGray" => [192, 192, 192],
        "magenta" => [255, 0, 255],
        "red" => [255, 0, 0],
        "white" => [255, 255, 255],
        "yellow" => [255, 255, 0],
        _ => return None,
    };
    Some(Some(Color::Rgb(Rgb::from_bytes(bytes))))
}

/// The colour that a `w:shd` comes to: so much of one on another.
pub(super) fn shading(node: &Element) -> Option<Color> {
    let [fore, back] = ["color", "fill"].map(|name| node.get(name).map_or(Color::Auto, color));
    // In thousandths.
    let part = match val(node)? {
        "clear" => return Some(back),
        "nil" => return Some(Color::Auto),
        "solid" => 1000,
        "pct12" => 125,
        "pct37" => 375,
        "pct62" => 625,
        "pct87" => 875,
        // Stripes and checks.
        thin if thin.starts_with("thin") => 250,
        other => other.strip_prefix("pct").and_then(|n| n.parse().ok()).map_or(500, |n: u32| 10 * n.min(100)),
    };
    let rgb = |color, usual| match color {
        Color::Auto => usual,
        Color::Rgb(rgb) => rgb,
    };
    let (fore, back) = (rgb(fore, Rgb::BLACK).to_bytes(), rgb(back, Rgb::WHITE).to_bytes());
    let mix = |at: usize| {
        let sum = u32::from(fore[at]) * part + u32::from(back[at]) * (1000 - part);
        ((sum + 500) / 1000) as u8
    };
    Some(Color::Rgb(Rgb::from_bytes([mix(0), mix(1), mix(2)])))
}

/// The line that an element of borders says, if there is one. Its width is in eighths of a point.
pub(super) fn border(node: &Element, lost: &mut Lost) -> Option<Border> {
    let kind = match val(node)? {
        "nil" | "none" => return None,
        "single" | "thick" => BorderKind::Single,
        "double" => BorderKind::Double,
        "dotted" => BorderKind::Dotted,
        "dashed" | "dashSmallGap" => BorderKind::Dashed,
        other => {
            lost.push((What::ParagraphFormat, How::Approximated));
            match other {
                "dotDash" | "dotDotDash" | "dashDotStroked" => BorderKind::Dashed,
                "wave" | "inset" | "outset" | "threeDEmboss" | "threeDEngrave" => BorderKind::Single,
                _ => BorderKind::Double,
            }
        }
    };
    let width = node.get("sz").and_then(|n| n.trim().parse::<i64>().ok()).unwrap_or(4).clamp(0, 1000);
    Some(Border {
        kind,
        width: Length::new(width, Unit::per_inch(8 * 72)),
        color: node.get("color").map_or(Color::Auto, color),
    })
}

/// Of an alignment: where lines start is left.
fn alignment(text: &str) -> Alignment {
    match text {
        "center" => Alignment::Center,
        "right" | "end" => Alignment::Right,
        "left" | "start" | "numTab" => Alignment::Left,
        _ => Alignment::Justify,
    }
}

impl Paras {
    /// What a `w:pPr` says.
    pub(super) fn read(node: &Node, lost: &mut Lost) -> Paras {
        let mut paras = Paras::default();
        let props = &mut paras.props;
        for n in node.children.iter().filter(|n| n.of == Of::Word) {
            let on = is_on(n);
            let length = |name: &str| n.get(name).and_then(measure);
            match n.name {
                "keepNext" => props.keep_with_next = Some(on),
                "keepLines" => props.keep_together = Some(on),
                "pageBreakBefore" => props.page_break_before = Some(on),
                "widowControl" => props.widow_control = Some(on),
                "contextualSpacing" => props.none_between_same = Some(on),
                "suppressAutoHyphens" => props.hyphenation = Some(!on),
                "bidi" => props.right_to_left = Some(on),
                "jc" => props.alignment = val(n).map(alignment),
                "outlineLvl" => {
                    // Counted from 0 there; 9 is text.
                    let level = val(n).and_then(|n| n.parse::<u8>().ok()).filter(|&n| n < 9);
                    props.outline_level = Some(level.map_or(0, |n| n + 1));
                }
                "ind" => {
                    props.left = length("left").or_else(|| length("start"));
                    props.right = length("right").or_else(|| length("end"));
                    props.first_line = length("hanging").map(|n| -n).or_else(|| length("firstLine"));
                }
                "spacing" => {
                    // As a browser would have it, in hundredths of a line, or in twips.
                    let room = |by_itself, lines, name| {
                        let browser = || has(n, by_itself).then_some(Length::points(14));
                        let lines = || {
                            let n = n.get(lines)?.parse::<i64>().ok().filter(|&n| n != 0)?;
                            Some(Length::new(n.clamp(-100_000, 100_000) * 12, Unit::per_inch(1440 * 5)))
                        };
                        browser().or_else(lines).or_else(|| length(name))
                    };
                    props.above = room("beforeAutospacing", "beforeLines", "before");
                    props.below = room("afterAutospacing", "afterLines", "after");
                    if has(n, "beforeAutospacing") || has(n, "afterAutospacing") {
                        lost.push((What::ParagraphFormat, How::Approximated));
                    }
                    props.line_spacing = n.get("line").and_then(measure).map(|line| {
                        let size = if line < Length::ZERO { -line } else { line };
                        match n.get("lineRule") {
                            Some("exact") => LineSpacing::Exactly(size),
                            Some("atLeast") => LineSpacing::AtLeast(size),
                            // A line has 240 parts.
                            _ if size == Length::ZERO => LineSpacing::default(),
                            _ => LineSpacing::Multiple(Lines::new(size.in_units(Unit::TWIP) as u32, 240)),
                        }
                    });
                }
                "tabs" => {
                    let tabs = n.children.iter().filter(|tab| tab.is(Of::Word, "tab"));
                    paras.tabs.extend(tabs.filter_map(|tab| tab_stop(tab)));
                }
                "pBdr" => paras.borders = borders(n, lost),
                "shd" => props.background = shading(n),
                "framePr" => lost.push((What::ParagraphFormat, How::Dropped)),
                "textDirection" => lost.push((What::ParagraphFormat, How::Dropped)),
                _ => {}
            }
        }
        paras
    }

    /// With all that it does not say as `base` has it.
    pub(super) fn over(&self, base: &Paras) -> Paras {
        let mut tabs = base.tabs.clone();
        tabs.retain(|(place, _)| !self.tabs.iter().any(|(own, _)| own == place));
        tabs.extend(self.tabs.iter().cloned());
        let mut borders = self.borders;
        borders.iter_mut().zip(base.borders).for_each(|(own, base)| *own = own.or(base));
        Paras { props: self.props.over(&base.props), tabs, borders }
    }

    /// How many tab stops it says something of.
    pub(super) fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// What it says, in the model's terms, over what is `below` it: `full` is both together.
    pub(super) fn beyond(&self, below: &Paras, full: &Paras) -> ParaProps {
        let mut props = self.props.clone();
        if !self.tabs.is_empty() {
            props.tabs = Some(full.tab_stops());
        }
        if self.borders != [None; 5] {
            props.borders = Some(full.lines());
        }
        let [is_right, was_right] = [full, below].map(|paras| paras.props.right_to_left == Some(true));
        if is_right != was_right {
            // What is below it holds for the other side.
            let ParaProps { left, right, alignment, .. } = full.props.clone();
            props.left = Some(left.unwrap_or_default());
            props.right = Some(right.unwrap_or_default());
            props.alignment = Some(alignment.unwrap_or_default());
        }
        if is_right {
            std::mem::swap(&mut props.left, &mut props.right);
            props.alignment = props.alignment.map(|alignment| match alignment {
                Alignment::Left => Alignment::Right,
                Alignment::Right => Alignment::Left,
                other => other,
            });
        }
        props
    }

    fn tab_stops(&self) -> Vec<TabStop> {
        let mut stops: Vec<TabStop> = self.tabs.iter().filter_map(|(_, stop)| *stop).collect();
        stops.sort_by_key(|stop| stop.position);
        stops.dedup_by_key(|stop| stop.position);
        stops
    }

    fn lines(&self) -> Borders {
        let [top, right, bottom, left, between] = self.borders.map(Option::unwrap_or_default);
        Borders {
            sides: Sides { top: top.0, right: right.0, bottom: bottom.0, left: left.0 },
            between: between.0,
            room: Sides { top: top.1, right: right.1, bottom: bottom.1, left: left.1 },
        }
    }
}

fn borders(node: &Node, lost: &mut Lost) -> [Side; 5] {
    const NAMES: [[&str; 2]; 5] =
        [["top"; 2], ["right", "end"], ["bottom"; 2], ["left", "start"], ["between"; 2]];
    NAMES.map(|names| {
        let side = names.iter().find_map(|name| node.child(name))?;
        let line = border(side, lost);
        let room = side.get("space").and_then(|n| n.parse::<i64>().ok()).unwrap_or(0).clamp(0, 1000);
        Some((line, if line.is_some() { Length::points(room) } else { Length::ZERO }))
    })
}

fn tab_stop(tab: &Node) -> Option<(Length, Option<TabStop>)> {
    let position = measure(tab.get("pos")?)?;
    let kind = match val(tab) {
        Some("clear") => return Some((position, None)),
        Some("center") => TabKind::Center,
        Some("right" | "end") => TabKind::Right,
        Some("decimal") => TabKind::Decimal,
        Some("bar") => TabKind::Bar,
        _ => TabKind::Left,
    };
    let leader = match tab.get("leader") {
        Some("dot") => TabLeader::Dots,
        Some("middleDot") => TabLeader::MiddleDots,
        Some("hyphen") => TabLeader::Hyphens,
        Some("underscore") => TabLeader::Line,
        Some("heavy") => TabLeader::ThickLine,
        _ => TabLeader::None,
    };
    Some((position, Some(TabStop { position, kind, leader })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures() {
        assert_eq!(measure("720"), Some(Length::points(36)));
        assert_eq!(measure(" -12.5 "), Some(Length::new(-125, Unit::per_inch(14_400))));
        assert_eq!(measure("1.5in"), Some(Length::points(108)));
        assert_eq!(measure("25.4mm"), Some(Length::points(72)));
        assert_eq!(measure("2.54cm"), Some(Length::points(72)));
        assert_eq!(half_points("21"), Some(Length::new(21, Unit::HALF_POINT)));
        assert_eq!(half_points("10.5pt"), Some(Length::new(21, Unit::HALF_POINT)));
        assert_eq!(measure("99999999999999999999"), Some(Length::twips(FARTHEST)));
        for no in ["", "-", ".", "a", "1e5", "5%", "1.2.3", "--1"] {
            assert_eq!(measure(no), None, "{no}");
        }
    }

    #[test]
    fn colors() {
        let rgb = |bytes| Color::Rgb(Rgb::from_bytes(bytes));
        assert_eq!(color("FF8000"), rgb([255, 128, 0]));
        assert_eq!((color("auto"), color("ÿé12"), color("FF80001")), (Color::Auto, Color::Auto, Color::Auto));
    }
}
