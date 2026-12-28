//! How characters look and how paragraphs stand, as elements of a style.

use docmeleon_core::{Color, Length, divide};
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, Capitals, CharProps, LineSpacing, ParaProps, Position, Sides,
    Strike, TabKind, TabLeader, Underline,
};

use super::tags::Tags;
use crate::thickness;
use crate::units::{ANY_SIZE, HUNDRED, length_text, percent_text, rgb_text};

/// The size of letters where nothing says one.
pub(super) const USUAL_SIZE: Length = Length::points(12);

/// What letters look like of which nothing is said.
pub(super) fn plain() -> CharProps {
    CharProps {
        font: None,
        size: Some(USUAL_SIZE),
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        outline: Some(false),
        shadow: Some(false),
        capitals: Some(Capitals::None),
        hidden: Some(false),
        color: Some(Color::Auto),
        background: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: Some(Length::ZERO),
        kerning: Some(Length::ZERO),
        language: None,
    }
}

fn yes(is_so: bool) -> &'static str {
    if is_so { "true" } else { "false" }
}

pub(super) fn color_text(color: Color, auto: &str) -> String {
    match color {
        Color::Auto => auto.to_owned(),
        Color::Rgb(rgb) => rgb_text(rgb),
    }
}

/// The same for paragraphs.
pub(super) fn plain_paras() -> ParaProps {
    let zero = Some(Length::ZERO);
    ParaProps {
        alignment: Some(Alignment::Left),
        left: zero,
        right: zero,
        first_line: zero,
        above: zero,
        below: zero,
        none_between_same: Some(false),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        keep_together: Some(false),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        widow_control: Some(false),
        outline_level: Some(0),
        right_to_left: Some(false),
        borders: Some(Borders::default()),
        background: Some(Color::Auto),
        hyphenation: Some(false),
    }
}

/// How high letters stand, as a file says it: by a part of their size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Raise {
    #[default]
    Normal,
    Super,
    Sub,
    Part(i64),
}

/// That of letters of this size.
pub(super) fn raise(position: Position, size: Length) -> Raise {
    match position {
        Position::Super => Raise::Super,
        Position::Sub => Raise::Sub,
        Position::Raised(by) if by != Length::ZERO => {
            let size = i128::from(size.smallest().max(1));
            Raise::Part(divide(i128::from(by.smallest()) * i128::from(HUNDRED), size))
        }
        _ => Raise::Normal,
    }
}

/// Whether letters that come to this stand closer where they fit. A file cannot say from which size on.
pub(super) fn is_kerned(chars: &CharProps) -> bool {
    let from = chars.kerning.unwrap_or_default();
    from > Length::ZERO && from <= chars.size.unwrap_or(USUAL_SIZE)
}

/// The same as a property that holds for all sizes.
pub(super) fn kerning(is_kerned: bool) -> Option<Length> {
    Some(if is_kerned { ANY_SIZE } else { Length::ZERO })
}

/// The element with what characters say. If they say a position, it is the one that `raise` says.
pub(super) fn chars(out: &mut Tags, chars: &CharProps, raise: Raise, hyphenation: Option<bool>) {
    if chars.is_empty() && hyphenation.is_none() {
        return;
    }
    out.start("style:text-properties");
    if let Some(font) = &chars.font {
        // The same for all scripts: a document makes no difference between them.
        for name in ["style:font-name", "style:font-name-asian", "style:font-name-complex"] {
            out.say(name, &font_name(font));
        }
    }
    if let Some(size) = chars.size {
        for name in ["fo:font-size", "style:font-size-asian", "style:font-size-complex"] {
            out.say_length(name, size);
        }
    }
    if let Some(bold) = chars.bold {
        for name in ["fo:font-weight", "style:font-weight-asian", "style:font-weight-complex"] {
            out.say(name, if bold { "bold" } else { "normal" });
        }
    }
    if let Some(italic) = chars.italic {
        for name in ["fo:font-style", "style:font-style-asian", "style:font-style-complex"] {
            out.say(name, if italic { "italic" } else { "normal" });
        }
    }
    if let Some(language) = &chars.language {
        for (name, value) in language_names(language) {
            out.say(name, &value);
        }
    }
    if let Some(underline) = chars.underline {
        let (style, kind, width, mode) = match underline {
            Underline::Single => ("solid", "single", "auto", "continuous"),
            Underline::Words => ("solid", "single", "auto", "skip-white-space"),
            Underline::Double => ("solid", "double", "auto", "continuous"),
            Underline::Thick => ("solid", "single", "bold", "continuous"),
            Underline::Dotted => ("dotted", "single", "auto", "continuous"),
            Underline::Dashed => ("dash", "single", "auto", "continuous"),
            Underline::DashDot => ("dot-dash", "single", "auto", "continuous"),
            Underline::DashDotDot => ("dot-dot-dash", "single", "auto", "continuous"),
            Underline::Wave => ("wave", "single", "auto", "continuous"),
            _ => ("none", "none", "auto", "continuous"),
        };
        out.say("style:text-underline-style", style).say("style:text-underline-type", kind);
        out.say("style:text-underline-width", width).say("style:text-underline-mode", mode);
        out.say("style:text-underline-color", "font-color");
    }
    if let Some(strike) = chars.strike {
        let (style, kind) = match strike {
            Strike::Single => ("solid", "single"),
            Strike::Double => ("solid", "double"),
            _ => ("none", "none"),
        };
        out.say("style:text-line-through-style", style).say("style:text-line-through-type", kind);
    }
    if let Some(outline) = chars.outline {
        out.say("style:text-outline", yes(outline));
    }
    if let Some(shadow) = chars.shadow {
        out.say("fo:text-shadow", if shadow { "1pt 1pt" } else { "none" });
    }
    if let Some(capitals) = chars.capitals {
        // LibreOffice takes the last word on either as what both come to.
        let transform = if capitals == Capitals::All { "uppercase" } else { "none" };
        let variant = if capitals == Capitals::Small { "small-caps" } else { "normal" };
        let mut both = [("fo:text-transform", transform), ("fo:font-variant", variant)];
        if capitals == Capitals::All {
            both.reverse();
        }
        for (name, value) in both {
            out.say(name, value);
        }
    }
    if let Some(hidden) = chars.hidden {
        out.say("text:display", if hidden { "none" } else { "true" });
    }
    match chars.color {
        None => {}
        Some(Color::Auto) => {
            out.say("style:use-window-font-color", "true");
        }
        Some(Color::Rgb(rgb)) => {
            out.say("style:use-window-font-color", "false").say("fo:color", &rgb_text(rgb));
        }
    }
    if let Some(color) = chars.background {
        out.say("fo:background-color", &color_text(color, "transparent"));
    }
    if chars.position.is_some() {
        let text = match raise {
            Raise::Super => "super 58%".to_owned(),
            Raise::Sub => "sub 58%".to_owned(),
            Raise::Part(part) => format!("{} 100%", percent_text(part)),
            Raise::Normal => "0% 100%".to_owned(),
        };
        out.say("style:text-position", &text);
    }
    if let Some(spacing) = chars.spacing {
        let text = if spacing == Length::ZERO { "normal".to_owned() } else { length_text(spacing) };
        out.say("fo:letter-spacing", &text);
    }
    if let Some(from) = chars.kerning {
        out.say("style:letter-kerning", yes(from != Length::ZERO));
    }
    if let Some(may) = hyphenation {
        out.say("fo:hyphenate", yes(may));
        if may {
            // What has to be said with it.
            out.say("fo:hyphenation-remain-char-count", "2").say("fo:hyphenation-push-char-count", "2");
        }
    }
    out.end();
}

/// The name by which styles call a font: its own, but for the signs that the name of a style cannot have.
pub(super) fn font_name(font: &str) -> String {
    font.chars().filter(|c| !c.is_control()).collect()
}

/// The parts of the name of a language, for all three scripts.
fn language_names(language: &str) -> Vec<(&'static str, String)> {
    let parts: Vec<&str> = language.split(['-', '_']).collect();
    let is_letters = |part: &str, least: usize, most: usize| {
        (least..=most).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
    };
    let name = Some(parts[0]).filter(|name| is_letters(name, 2, 8)).unwrap_or("zxx").to_ascii_lowercase();
    let script = parts.get(1).filter(|part| part.len() == 4 && is_letters(part, 4, 4));
    let country = parts.get(if script.is_some() { 2 } else { 1 }).filter(|part| is_letters(part, 2, 3));
    let country = country.map_or("none".to_owned(), |country| country.to_ascii_uppercase());
    let mut names = vec![
        ("fo:language", name.clone()),
        ("fo:country", country.clone()),
        ("style:language-asian", name.clone()),
        ("style:country-asian", country.clone()),
        ("style:language-complex", name),
        ("style:country-complex", country),
    ];
    names.extend(script.map(|script| ("fo:script", (*script).to_owned())));
    names
}

/// How a paragraph stands: what it says itself, and what is said for its page.
#[derive(Clone, Debug, Default)]
pub(super) struct Said {
    pub(super) paras: ParaProps,
    /// Its margins to the lines around it, which stand outside of the text's edges.
    pub(super) left: Option<Length>,
    pub(super) right: Option<Length>,
    /// The number of the page that starts here.
    pub(super) page_number: Option<u32>,
    pub(super) is_in_new_column: bool,
    /// The distance of the tab stops that all have.
    pub(super) tab_distance: Option<Length>,
    /// What its tab stops count from.
    pub(super) tabs_from: Length,
}

/// The margins that a paragraph has to say if it comes to this: up to the lines around it.
pub(super) fn margins(paras: &ParaProps) -> (Length, Length) {
    let Borders { sides, room, .. } = paras.borders.unwrap_or_default();
    let to_line = |edge: Option<Length>, line: Option<Border>, room: Length| {
        edge.unwrap_or_default() - line.map_or(Length::ZERO, |line| thickness(&line) + room)
    };
    (to_line(paras.left, sides.left, room.left), to_line(paras.right, sides.right, room.right))
}

/// The element with what a paragraph says.
pub(super) fn paras(out: &mut Tags, said: &Said) {
    let ParaProps {
        alignment,
        left: _,
        right: _,
        first_line,
        above,
        below,
        none_between_same,
        line_spacing,
        tabs,
        keep_together,
        keep_with_next,
        page_break_before,
        widow_control,
        // In the element of the paragraph, or in that of its style.
        outline_level: _,
        right_to_left,
        borders,
        background,
        // With the letters.
        hyphenation: _,
    } = &said.paras;
    let start = out.len();
    out.start("style:paragraph-properties");
    let empty = out.len() - start;
    for (name, length) in [
        ("fo:margin-left", said.left),
        ("fo:margin-right", said.right),
        ("fo:margin-top", above.map(|above| above.max(Length::ZERO))),
        ("fo:margin-bottom", below.map(|below| below.max(Length::ZERO))),
        ("fo:text-indent", *first_line),
    ] {
        if let Some(length) = length {
            out.say_length(name, length);
        }
    }
    if first_line.is_some() {
        out.say("style:auto-text-indent", "false");
    }
    if let Some(alignment) = alignment {
        out.say(
            "fo:text-align",
            match alignment {
                Alignment::Center => "center",
                Alignment::Right => "right",
                Alignment::Justify => "justify",
                _ => "left",
            },
        );
    }
    if let Some(contextual) = none_between_same {
        out.say("style:contextual-spacing", yes(*contextual));
    }
    match line_spacing {
        None => {}
        Some(LineSpacing::Multiple(lines)) => {
            let part = i64::from(lines.in_parts(1_000_000)) * (HUNDRED / 1_000_000);
            out.say("fo:line-height", &percent_text(part));
        }
        Some(LineSpacing::AtLeast(least)) => {
            out.say_length("style:line-height-at-least", *least);
        }
        Some(LineSpacing::Exactly(height)) => {
            out.say_length("fo:line-height", *height);
        }
    }
    let kept = |keeps: bool| if keeps { "always" } else { "auto" };
    if let Some(keeps) = keep_together {
        out.say("fo:keep-together", kept(*keeps));
    }
    if let Some(keeps) = keep_with_next {
        out.say("fo:keep-with-next", kept(*keeps));
    }
    if let Some(controls) = widow_control {
        let lines = if *controls { "2" } else { "0" };
        out.say("fo:orphans", lines).say("fo:widows", lines);
    }
    match page_break_before {
        _ if said.is_in_new_column => {
            out.say("fo:break-before", "column");
        }
        Some(breaks) => {
            out.say("fo:break-before", if *breaks { "page" } else { "auto" });
        }
        None => {}
    }
    if let Some(is_leftward) = right_to_left {
        out.say("style:writing-mode", if *is_leftward { "rl-tb" } else { "lr-tb" });
    }
    if let Some(color) = background {
        out.say("fo:background-color", &color_text(*color, "transparent"));
    }
    if let Some(Borders { sides, between, room }) = borders {
        self::borders(out, sides);
        padding(out, room);
        out.say("style:join-border", yes(between.is_none()));
    }
    if let Some(number) = said.page_number {
        out.say("style:page-number", &number.to_string());
    }
    if let Some(distance) = said.tab_distance {
        out.say_length("style:tab-stop-distance", distance.max(Length::ZERO));
    }
    if let Some(tabs) = tabs {
        out.start("style:tab-stops");
        for tab in tabs.iter() {
            out.start("style:tab-stop").say_length("style:position", tab.position - said.tabs_from);
            match tab.kind {
                TabKind::Center => {
                    out.say("style:type", "center");
                }
                TabKind::Right => {
                    out.say("style:type", "right");
                }
                TabKind::Decimal => {
                    out.say("style:type", "char").say("style:char", ".");
                }
                _ => {}
            }
            let leader = match tab.leader {
                TabLeader::Dots => Some(("dotted", ".")),
                TabLeader::MiddleDots => Some(("dotted", "·")),
                TabLeader::Hyphens => Some(("dash", "-")),
                TabLeader::Line | TabLeader::ThickLine => Some(("solid", "_")),
                TabLeader::Equals => Some(("solid", "=")),
                _ => None,
            };
            if let Some((style, sign)) = leader {
                out.say("style:leader-style", style).say("style:leader-text", sign);
            }
            if tab.leader == TabLeader::ThickLine {
                out.say("style:leader-width", "bold");
            }
            out.end();
        }
        out.end();
    }
    if out.len() - start == empty {
        out.take_back(start);
    } else {
        out.end();
    }
}

/// The lines around something, or that there are none.
pub(super) fn borders(out: &mut Tags, sides: &Sides<Option<Border>>) {
    let Sides { top, right, bottom, left } = sides;
    for (name, widths, border) in [
        ("fo:border-top", "style:border-line-width-top", top),
        ("fo:border-right", "style:border-line-width-right", right),
        ("fo:border-bottom", "style:border-line-width-bottom", bottom),
        ("fo:border-left", "style:border-line-width-left", left),
    ] {
        let Some(border) = border else {
            out.say(name, "none");
            continue;
        };
        let kind = match border.kind {
            BorderKind::Double => "double",
            BorderKind::Dotted => "dotted",
            BorderKind::Dashed => "dashed",
            _ => "solid",
        };
        let mut text = format!("{} {kind}", length_text(thickness(border).max(Length::ZERO)));
        if let Color::Rgb(rgb) = border.color {
            text.push(' ');
            text.push_str(&rgb_text(rgb));
        }
        out.say(name, &text);
        if border.kind == BorderKind::Double && border.width > Length::ZERO {
            let one = length_text(border.width);
            out.say(widths, &format!("{one} {one} {one}"));
        }
    }
}

/// The room between lines and text.
pub(super) fn padding(out: &mut Tags, room: &Sides<Length>) {
    let Sides { top, right, bottom, left } = *room;
    for (name, room) in [
        ("fo:padding-top", top),
        ("fo:padding-right", right),
        ("fo:padding-bottom", bottom),
        ("fo:padding-left", left),
    ] {
        out.say_length(name, room.max(Length::ZERO));
    }
}
