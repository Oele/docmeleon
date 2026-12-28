//! What lists look like, and the lists themselves.

use docmeleon_core::{How, What};
use docmeleon_packing::xml::escape;
use docmeleon_text::{Document, LabelEnd, LabelPart, Level, ParaProps};
use docmeleon_word::write::lists::{Most, Numbers, is_bullet};
use docmeleon_word::{LEVELS, Lost};

use super::properties::{Said, alignment, chars, number_kind, paras, put};
use super::styles::Styles;
use super::{Fonts, HEAD, MAIN};

/// Word takes a file with a longer label for damaged.
pub(super) const MOST: Most = Most { lists: usize::MAX, highest: usize::MAX, label: 31 };

/// The part with the lists; none if there are none.
pub(super) fn part(
    numbers: &Numbers,
    styles: &Styles,
    document: &Document,
    fonts: &mut Fonts,
    lost: &mut Lost,
) -> Option<String> {
    if document.lists.is_empty() {
        return None;
    }
    let mut out = format!("{HEAD}<w:numbering {MAIN}>");
    for (i, list) in document.lists.iter().enumerate() {
        let kind = if list.levels.len() > 1 { "multilevel" } else { "singleLevel" };
        put!(out, "<w:abstractNum w:abstractNumId=\"{i}\"><w:multiLevelType w:val=\"{kind}\"/>");
        for (at, level) in list.levels.iter().take(LEVELS).enumerate() {
            let style = numbers.style(i, at).map(|style| styles.id(style));
            let without;
            let level = if numbers.fits(level) {
                level
            } else {
                // It has no items in the file.
                lost.push((What::List, How::Approximated));
                without = Level { label: Vec::new(), ..level.clone() };
                &without
            };
            put!(out, "<w:lvl w:ilvl=\"{at}\">");
            write_level(&mut out, level, at, style, &numbers.levels[i][at], fonts, lost);
            out.push_str("</w:lvl>");
        }
        out.push_str("</w:abstractNum>");
        if list.own.iter().any(|own| own.format != crate::NAME) {
            lost.push((What::Own, How::Dropped));
        }
    }
    for i in 0..document.lists.len() {
        put!(out, "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{i}\"/></w:num>", i + 1);
    }
    for (i, (list, at, start)) in numbers.again.iter().enumerate() {
        let id = document.lists.len() + 1 + i;
        put!(out, "<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"{}\"/>", list.0);
        put!(
            out,
            "<w:lvlOverride w:ilvl=\"{at}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride></w:num>"
        );
    }
    out.push_str("</w:numbering>");
    Some(out)
}

fn write_level(
    out: &mut String,
    level: &Level,
    at: usize,
    style: Option<&str>,
    says: &ParaProps,
    fonts: &mut Fonts,
    lost: &mut Lost,
) {
    let is_bullet = is_bullet(level);
    put!(out, "<w:start w:val=\"{}\"/>", level.start.min(i32::MAX as u32));
    put!(out, "<w:numFmt w:val=\"{}\"/>", if is_bullet { "bullet" } else { number_kind(level.kind) });
    if let Some(style) = style {
        put!(out, "<w:pStyle w:val=\"{style}\"/>");
    }
    if level.has_plain_numbers {
        out.push_str("<w:isLgl/>");
    }
    match level.after {
        LabelEnd::Tab => {}
        LabelEnd::Space => out.push_str("<w:suff w:val=\"space\"/>"),
        LabelEnd::Nothing => out.push_str("<w:suff w:val=\"nothing\"/>"),
    }
    let mut text = String::new();
    for part in &level.label {
        match part {
            LabelPart::Text(part) if is_bullet => text.push_str(part),
            LabelPart::Text(part) => {
                for c in part.chars() {
                    // "%1" is a number.
                    if text.ends_with('%') && c.is_ascii_digit() {
                        lost.push((What::List, How::Approximated));
                        text.push('\u{2060}');
                    }
                    text.push(c);
                }
            }
            LabelPart::Number(k) if usize::from(*k) <= at => put!(text, "%{}", k + 1),
            LabelPart::Number(_) => {}
        }
    }
    out.push_str("<w:lvlText w:val=\"");
    escape(&text, out);
    put!(
        out,
        "\"/><w:lvlJc w:val=\"{}\"/>",
        match alignment(level.alignment) {
            "both" => "left",
            word => word,
        }
    );
    let mut own = String::new();
    paras(&mut own, Said::default(), says, lost);
    if !own.is_empty() {
        put!(out, "<w:pPr>{own}</w:pPr>");
    }
    let mut props = level.chars.clone();
    if is_bullet && let Some(font) = &props.font {
        props.font = Some(fonts.of_letters(&text, font, lost));
    }
    let mut own = String::new();
    chars(&mut own, None, &props, false, lost);
    if !own.is_empty() {
        put!(out, "<w:rPr>{own}</w:rPr>");
    }
}
