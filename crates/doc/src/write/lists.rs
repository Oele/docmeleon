//! What lists look like, and the lists themselves ([MS-DOC] 2.9.147, 2.9.131 and 2.9.150).

use docmeleon_core::{How, What};
use docmeleon_text::{Alignment, Document, LabelEnd, LabelPart, Level, ParaProps};
use docmeleon_word::write::lists::{Numbers, is_bullet};
use docmeleon_word::{LEVELS, Lost};

use super::Fonts;
use super::said::{Said, chars, paras, tabs_of_level};
use super::styles::Styles;
use crate::names::number_of_kind;
use crate::read::BULLET;
use crate::records::NO_STYLE;

/// A file can have as many lists of a document as this, counted from 1.
pub(super) const MOST: usize = 2000;
/// The highest number of a list. Those from 0xF801 on mean something else.
pub(super) const HIGHEST: usize = 0xf000;
/// What a level says before its number has at most so many letters.
const LONGEST: usize = 200;

/// The table of what lists look like, of which the last bytes do not count for its length, and that of the lists.
pub(super) fn tables(
    numbers: &Numbers,
    styles: &Styles,
    document: &Document,
    fonts: &mut Fonts,
    lost: &mut Lost,
) -> Option<(Vec<u8>, usize, Vec<u8>)> {
    if document.lists.is_empty() {
        return None;
    }
    if document.lists.len() > numbers.levels.len() {
        lost.push((What::List, How::Dropped));
    }
    let id = |list: usize| 0x1000_0000 + list as u32;
    let mut heads = (numbers.levels.len() as u16).to_le_bytes().to_vec();
    let mut bodies = Vec::new();
    for (i, list) in document.lists.iter().take(numbers.levels.len()).enumerate() {
        // One or all nine.
        let is_simple = list.levels.len() == 1;
        heads.extend(id(i).to_le_bytes());
        heads.extend(id(i).to_le_bytes());
        for at in 0..LEVELS {
            let style = numbers.style(i, at).map_or(NO_STYLE, |id| styles.number(Some(id)));
            heads.extend(style.to_le_bytes());
        }
        heads.extend([u8::from(is_simple), 0]);
        for at in 0..if is_simple { 1 } else { LEVELS } {
            let usual = Level::default();
            let (level, says) = match (list.levels.get(at), numbers.levels[i].get(at)) {
                (Some(level), Some(says)) => (level, says),
                _ => (&usual, &ParaProps::default()),
            };
            write_level(&mut bodies, level, at, says, fonts, lost);
        }
        if list.own.iter().any(|own| own.format != crate::NAME) {
            lost.push((What::Own, How::Dropped));
        }
    }
    let len = heads.len();
    heads.extend(bodies);

    let mut lists = ((numbers.levels.len() + numbers.again.len()) as u32).to_le_bytes().to_vec();
    let mut starts = Vec::new();
    let first = (0..numbers.levels.len()).map(|list| (list, None));
    let again = numbers.again.iter().map(|(list, at, start)| (list.0 as usize, Some((*at, *start))));
    for (list, start) in first.chain(again) {
        lists.extend(id(list).to_le_bytes());
        lists.extend([0; 8]);
        lists.extend([u8::from(start.is_some()), 0, 0, 0]);
        starts.extend([0xff; 4]);
        if let Some((at, start)) = start {
            starts.extend(start.min(i32::MAX as u32).to_le_bytes());
            starts.extend((at as u32 | 1 << 4).to_le_bytes());
        }
    }
    lists.extend(starts);
    Some((heads, len, lists))
}

fn write_level(
    out: &mut Vec<u8>,
    level: &Level,
    at: usize,
    says: &ParaProps,
    fonts: &mut Fonts,
    lost: &mut Lost,
) {
    let is_bullet = is_bullet(level);
    let kind = if is_bullet { Some(u16::from(BULLET)) } else { number_of_kind(level.kind) };
    let kind = kind.unwrap_or_else(|| {
        lost.push((What::List, How::Approximated));
        0
    });
    // The text, with the numbers of levels in the place of numbers.
    let mut text: Vec<u16> = Vec::new();
    let mut places = Vec::new();
    for part in &level.label {
        match part {
            LabelPart::Text(part) => {
                let part: String = part.chars().filter(|c| !c.is_control()).collect();
                let units: Vec<u16> = part.encode_utf16().collect();
                if text.len() + units.len() > LONGEST {
                    lost.push((What::List, How::Approximated));
                } else {
                    text.extend(units);
                }
            }
            LabelPart::Number(k) if usize::from(*k) <= at && places.len() < LEVELS => {
                text.push((*k).into());
                places.push(text.len() as u8);
            }
            LabelPart::Number(_) => {}
        }
    }
    let mut props = level.chars.clone();
    if is_bullet && let Some(font) = &props.font {
        let shown = String::from_utf16_lossy(&text);
        props.font = Some(fonts.of_letters(&shown, font, lost));
    }
    let own = chars(&props, fonts, lost);
    let mut para = Said::default();
    let without_tabs = ParaProps { tabs: None, ..says.clone() };
    paras(&mut para, &without_tabs, &[], says.right_to_left == Some(true), lost);
    if let Some(tabs) = &says.tabs {
        tabs_of_level(&mut para, tabs, lost);
    }
    if para.0.len() > 255 {
        // Tab stops and lines take the most room.
        lost.push((What::List, How::Approximated));
        let says = ParaProps { borders: None, ..without_tabs };
        para = Said::default();
        paras(&mut para, &says, &[], says.right_to_left == Some(true), lost);
    }

    let alignment = match level.alignment {
        Alignment::Center => 1,
        Alignment::Right => 2,
        _ => 0,
    };
    out.extend(level.start.min(0x7fff).to_le_bytes());
    if level.start > 0x7fff {
        lost.push((What::List, How::Approximated));
    }
    out.extend([kind as u8, alignment | u8::from(level.has_plain_numbers) << 2]);
    places.resize(LEVELS, 0);
    out.extend(places);
    out.push(match level.after {
        LabelEnd::Tab => 0,
        LabelEnd::Space => 1,
        LabelEnd::Nothing => 2,
    });
    out.extend([0; 8]);
    out.extend([own.0.len() as u8, para.0.len() as u8, 0, 0]);
    out.extend(para.0);
    out.extend(own.0);
    out.extend((text.len() as u16).to_le_bytes());
    out.extend(text.into_iter().flat_map(u16::to_le_bytes));
}
