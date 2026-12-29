//! How characters and paragraphs look, as the children of a `w:rPr` and a `w:pPr`. They stand in the order of the standard's
//! schemas, on which Word insists.

use std::sync::Arc;

use docmeleon_core::{Color, How, Length, Rgb, Unit, What};
use docmeleon_packing::xml::escape;
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, Capitals, CharProps, LineSpacing, NumberKind, ParaProps,
    Position, Strike, TabKind, TabLeader, TabStop, Underline,
};
use docmeleon_word::Lost;
use docmeleon_word::write::paras::{self, FARTHEST, LARGEST, room, twips};

/// Adds to a text, which never fails.
macro_rules! put {
    ($out:expr, $($what:tt)*) => {{
        use std::fmt::Write as _;
        let _ = write!($out, $($what)*);
    }};
}
pub(super) use put;

/// An attribute, with a space before it.
pub(super) fn attribute(out: &mut String, name: &str, value: &str) {
    put!(out, " {name}=\"");
    escape(value, out);
    out.push('"');
}

/// The name of a font, which has no more than 31 letters in Word; it is empty if there is nothing to write.
pub(super) fn font_name(name: &str) -> String {
    let mut room = 31;
    let mut has_room = |c: &char| {
        room -= c.len_utf16() as i32;
        room >= 0
    };
    name.chars().filter(|c| !c.is_control()).take_while(|c| has_room(c)).collect()
}

/// The longest name of a language that Word takes.
const LONGEST_LANGUAGE: usize = 84;

/// An element that is on or off.
pub(super) fn switch(out: &mut String, name: &str, on: Option<bool>) {
    match on {
        Some(true) => put!(out, "<w:{name}/>"),
        Some(false) => put!(out, "<w:{name} w:val=\"0\"/>"),
        None => {}
    }
}

/// A colour as six figures, or "auto".
pub(super) fn color(color: Color, what: What, lost: &mut Lost) -> String {
    match color {
        Color::Auto => "auto".to_owned(),
        Color::Rgb(rgb) => {
            let bytes = rgb.to_bytes();
            if Rgb::from_bytes(bytes) != rgb {
                lost.push((what, How::Approximated));
            }
            let [red, green, blue] = bytes;
            format!("{red:02X}{green:02X}{blue:02X}")
        }
    }
}

/// The colour behind something.
pub(super) fn shade(out: &mut String, fill: Color, what: What, lost: &mut Lost) {
    put!(out, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>", color(fill, what, lost));
}

/// Writes what is said of characters: for the letters of all scripts, which Word keeps apart. `is_rtl`: they go from right to
/// left.
pub(super) fn chars(out: &mut String, style: Option<&str>, props: &CharProps, is_rtl: bool, lost: &mut Lost) {
    let CharProps { bold, italic, outline, shadow, hidden, .. } = props;
    let half_points = |length: Length| length.in_units(Unit::HALF_POINT);
    if let Some(style) = style {
        put!(out, "<w:rStyle w:val=\"{style}\"/>");
    }
    if let Some(font) = &props.font {
        let own = font_name(font);
        if own != **font {
            lost.push((What::Font, if own.is_empty() { How::Dropped } else { How::Approximated }));
        }
        if !own.is_empty() {
            out.push_str("<w:rFonts");
            for name in ["w:ascii", "w:hAnsi", "w:eastAsia", "w:cs"] {
                attribute(out, name, &own);
            }
            out.push_str("/>");
        }
    }
    for (name, on) in [("b", bold), ("bCs", bold), ("i", italic), ("iCs", italic)] {
        switch(out, name, *on);
    }
    // Each says also that it is not the other one, which a style may have.
    if let Some(capitals) = props.capitals {
        switch(out, "caps", Some(capitals == Capitals::All));
        switch(out, "smallCaps", Some(capitals == Capitals::Small));
    }
    if let Some(strike) = props.strike {
        switch(out, "strike", Some(strike == Strike::Single));
        switch(out, "dstrike", Some(strike == Strike::Double));
    }
    for (name, on) in [("outline", outline), ("shadow", shadow), ("vanish", hidden)] {
        switch(out, name, *on);
    }
    if let Some(text) = props.color {
        put!(out, "<w:color w:val=\"{}\"/>", color(text, What::CharacterFormat, lost));
    }
    if let Some(spacing) = props.spacing {
        put!(out, "<w:spacing w:val=\"{}\"/>", twips(spacing));
    }
    if let Some(from) = props.kerning {
        let least = i64::from(from > Length::ZERO);
        put!(out, "<w:kern w:val=\"{}\"/>", half_points(from).clamp(least, LARGEST));
    }
    let raised = match props.position {
        Some(Position::Raised(by)) => half_points(by).clamp(-FARTHEST, FARTHEST),
        _ => 0,
    };
    // Of this and `w:vertAlign` only the one that says it: with both, LibreOffice takes the last.
    if matches!(props.position, Some(Position::Raised(_) | Position::Normal)) {
        put!(out, "<w:position w:val=\"{raised}\"/>");
    }
    if let Some(size) = props.size {
        let (size, is_same) = paras::size(size, [2, LARGEST]);
        if !is_same {
            lost.push((What::CharacterFormat, How::Approximated));
        }
        put!(out, "<w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/>");
    }
    if let Some(kind) = props.underline {
        put!(out, "<w:u w:val=\"{}\"/>", underline(kind));
    }
    if let Some(background) = props.background {
        shade(out, background, What::CharacterFormat, lost);
    }
    let word = match props.position {
        Some(Position::Super) => Some("superscript"),
        Some(Position::Sub) => Some("subscript"),
        Some(Position::Normal) => Some("baseline"),
        Some(Position::Raised(_)) | None => None,
    };
    if let Some(word) = word {
        put!(out, "<w:vertAlign w:val=\"{word}\"/>");
    }
    if is_rtl {
        out.push_str("<w:rtl/>");
    }
    let language = props.language.as_ref();
    let is_good = |name: &&Arc<str>| name.len() <= LONGEST_LANGUAGE;
    if language.is_some_and(|name| !is_good(&name)) {
        lost.push((What::Language, How::Dropped));
    }
    if let Some(language) = language.filter(is_good) {
        out.push_str("<w:lang");
        for name in ["w:val", "w:eastAsia", "w:bidi"] {
            attribute(out, name, language);
        }
        out.push_str("/>");
    }
}

fn underline(kind: Underline) -> &'static str {
    match kind {
        Underline::None => "none",
        Underline::Words => "words",
        Underline::Double => "double",
        Underline::Thick => "thick",
        Underline::Dotted => "dotted",
        Underline::Dashed => "dash",
        Underline::DashDot => "dotDash",
        Underline::DashDotDot => "dotDotDash",
        Underline::Wave => "wave",
        _ => "single",
    }
}

/// The name that a kind of numbers has.
pub(super) fn number_kind(kind: NumberKind) -> &'static str {
    match kind {
        NumberKind::TwoDigits => "decimalZero",
        NumberKind::LowerLetter => "lowerLetter",
        NumberKind::UpperLetter => "upperLetter",
        NumberKind::LowerRoman => "lowerRoman",
        NumberKind::UpperRoman => "upperRoman",
        NumberKind::Ordinal => "ordinal",
        NumberKind::Words => "cardinalText",
        NumberKind::OrdinalWords => "ordinalText",
        NumberKind::Signs => "chicago",
        NumberKind::Circled => "decimalEnclosedCircle",
        NumberKind::Dashes => "numberInDash",
        NumberKind::None => "none",
        _ => "decimal",
    }
}

/// The name of an alignment. Left is where lines start.
pub(super) fn alignment(alignment: Alignment) -> &'static str {
    match alignment {
        Alignment::Left => "left",
        Alignment::Center => "center",
        Alignment::Right => "right",
        Alignment::Justify => "both",
    }
}

/// A line at a side. `space` is the room before it, in points.
pub(super) fn border(out: &mut String, side: &str, border: Border, space: i64, what: What, lost: &mut Lost) {
    let kind = match border.kind {
        BorderKind::Double => "double",
        BorderKind::Dotted => "dotted",
        BorderKind::Dashed => "dashed",
        _ => "single",
    };
    // In eighths of a point, from a quarter to twelve points.
    let width = border.width.in_units(Unit::per_inch(8 * 72));
    if width > 96 {
        lost.push((what, How::Approximated));
    }
    let (width, color) = (width.clamp(2, 96), color(border.color, what, lost));
    put!(out, "<w:{side} w:val=\"{kind}\" w:sz=\"{width}\" w:space=\"{space}\" w:color=\"{color}\"/>");
}

/// What is said of a paragraph, in Word's sense: left is where its lines start.
#[derive(Clone, Copy, Default)]
pub(super) struct Said<'a> {
    pub(super) style: Option<&'a str>,
    /// The list and the level that it is an item of; list 0 is none.
    pub(super) item: Option<(usize, usize)>,
    /// The tab stops that it has without a word.
    pub(super) tabs: &'a [TabStop],
}

pub(super) fn paras(out: &mut String, said: Said, props: &ParaProps, lost: &mut Lost) {
    paras::tell_too_far(props, lost);
    if let Some(style) = said.style {
        put!(out, "<w:pStyle w:val=\"{style}\"/>");
    }
    switch(out, "keepNext", props.keep_with_next);
    switch(out, "keepLines", props.keep_together);
    switch(out, "pageBreakBefore", props.page_break_before);
    switch(out, "widowControl", props.widow_control);
    if let Some((list, level)) = said.item {
        put!(out, "<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr>");
    }
    if let Some(all) = &props.borders {
        borders(out, all, lost);
    }
    if let Some(background) = props.background {
        shade(out, background, What::ParagraphFormat, lost);
    }
    if let Some(own) = &props.tabs {
        tabs(out, own, said.tabs, lost);
    }
    switch(out, "suppressAutoHyphens", props.hyphenation.map(|on| !on));
    switch(out, "bidi", props.right_to_left);
    let line = props.line_spacing.map(|spacing| match spacing {
        // 0 would be one line.
        LineSpacing::Multiple(lines) => (i64::from(lines.in_parts(240)).clamp(1, FARTHEST), "auto"),
        LineSpacing::AtLeast(length) => (twips(length).max(0), "atLeast"),
        LineSpacing::Exactly(length) => (twips(length).max(1), "exact"),
    });
    if line.is_some() || props.above.is_some() || props.below.is_some() {
        out.push_str("<w:spacing");
        for (name, length) in [("before", props.above), ("after", props.below)] {
            if let Some(length) = length {
                put!(out, " w:{name}=\"{}\"", room(length));
            }
        }
        if let Some((line, rule)) = line {
            put!(out, " w:line=\"{line}\" w:lineRule=\"{rule}\"");
        }
        out.push_str("/>");
    }
    if props.left.is_some() || props.right.is_some() || props.first_line.is_some() {
        out.push_str("<w:ind");
        for (name, length) in [("left", props.left), ("right", props.right)] {
            if let Some(length) = length {
                put!(out, " w:{name}=\"{}\"", twips(length));
            }
        }
        match props.first_line.map(twips) {
            Some(hanging) if hanging < 0 => put!(out, " w:hanging=\"{}\"", -hanging),
            Some(first) => put!(out, " w:firstLine=\"{first}\""),
            None => {}
        }
        out.push_str("/>");
    }
    switch(out, "contextualSpacing", props.none_between_same);
    if let Some(own) = props.alignment {
        put!(out, "<w:jc w:val=\"{}\"/>", alignment(own));
    }
    if let Some(level) = props.outline_level {
        if level > 9 {
            lost.push((What::ParagraphFormat, How::Dropped));
        }
        // Counted from 0 there; 9 is text.
        put!(out, "<w:outlineLvl w:val=\"{}\"/>", if (1..=9).contains(&level) { level - 1 } else { 9 });
    }
}

/// All sides are said, as each that is not would be as the style has it.
fn borders(out: &mut String, borders: &Borders, lost: &mut Lost) {
    let Borders { sides, between, room } = borders;
    out.push_str("<w:pBdr>");
    for (name, side, room) in [
        ("top", sides.top, room.top),
        ("left", sides.left, room.left),
        ("bottom", sides.bottom, room.bottom),
        ("right", sides.right, room.right),
        ("between", *between, Length::ZERO),
    ] {
        match side {
            Some(line) => {
                let room = room.in_units(Unit::POINT);
                if room > 31 {
                    lost.push((What::ParagraphFormat, How::Approximated));
                }
                border(out, name, line, room.clamp(0, 31), What::ParagraphFormat, lost);
            }
            None => put!(out, "<w:{name} w:val=\"nil\"/>"),
        }
    }
    out.push_str("</w:pBdr>");
}

/// The tab stops that differ from those that are there `already`: a paragraph adds its own to these, and takes away what it does
/// not want.
fn tabs(out: &mut String, own: &[TabStop], already: &[TabStop], lost: &mut Lost) {
    let (gone, new) = paras::tab_changes(own, already, lost);
    let mut all: Vec<(i64, Option<&TabStop>)> = gone.into_iter().map(|at| (at, None)).collect();
    all.extend(new.into_iter().map(|(at, tab)| (at, Some(tab))));
    all.sort_by_key(|(at, _)| *at);
    if all.is_empty() {
        return;
    }
    out.push_str("<w:tabs>");
    for (at, tab) in all {
        let Some(tab) = tab else {
            put!(out, "<w:tab w:val=\"clear\" w:pos=\"{at}\"/>");
            continue;
        };
        let kind = match tab.kind {
            TabKind::Left => "left",
            TabKind::Center => "center",
            TabKind::Right => "right",
            TabKind::Decimal => "decimal",
            TabKind::Bar => "bar",
        };
        let leader = match tab.leader {
            TabLeader::None => None,
            TabLeader::Dots => Some("dot"),
            TabLeader::MiddleDots => Some("middleDot"),
            TabLeader::Hyphens => Some("hyphen"),
            TabLeader::Line => Some("underscore"),
            TabLeader::ThickLine => Some("heavy"),
            _ => {
                lost.push((What::ParagraphFormat, How::Approximated));
                Some("hyphen")
            }
        };
        put!(out, "<w:tab w:val=\"{kind}\"");
        if let Some(leader) = leader {
            put!(out, " w:leader=\"{leader}\"");
        }
        put!(out, " w:pos=\"{at}\"/>");
    }
    out.push_str("</w:tabs>");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(n: i64) -> TabStop {
        TabStop { position: Length::points(n), ..TabStop::default() }
    }

    #[test]
    fn tabs_that_differ() {
        let mut out = String::new();
        tabs(&mut out, &[at(1), at(3)], &[at(1), at(2)], &mut Lost::new());
        let gone = "<w:tab w:val=\"clear\" w:pos=\"40\"/>";
        assert_eq!(out, format!("<w:tabs>{gone}<w:tab w:val=\"left\" w:pos=\"60\"/></w:tabs>"));
        out.clear();
        tabs(&mut out, &[at(1)], &[at(1)], &mut Lost::new());
        assert_eq!(out, "");
    }
}
