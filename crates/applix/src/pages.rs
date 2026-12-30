//! Sections: paper, margins, columns, numbers of pages, and which headers and footers a section has.

use docmeleon_core::Length;
use docmeleon_text::{Columns, NumberKind, Page, Section, SectionStart, Sides};

use crate::looks::mils;
use crate::syntax::Statement;

/// No page is wider or higher than this, or less than this: posters are 200 inches at most.
const LARGEST: i32 = 200_000;
const SMALLEST: i32 = 500;
const MOST_COLUMNS: i32 = 19;

/// The header or the footer of some pages of a section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Band {
    /// That of the section before.
    #[default]
    Inherited,
    None,
    /// The one with this name.
    Named(String),
    /// What is in the glossary with this name.
    Glossary(String),
}

/// The headers or the footers of a section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Four {
    pub(crate) odd: Band,
    /// Nothing if the section does not say it: then it is as the one of odd pages.
    pub(crate) even: Option<Band>,
    pub(crate) first: Option<Band>,
    pub(crate) last: Option<Band>,
}

/// How numbers look, by the number that says it.
pub(crate) fn numbers(code: i32) -> NumberKind {
    match code {
        1 => NumberKind::UpperLetter,
        2 => NumberKind::LowerLetter,
        3 => NumberKind::UpperRoman,
        4 => NumberKind::LowerRoman,
        -1 => NumberKind::None,
        _ => NumberKind::Decimal,
    }
}

/// What is said for all sections.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Globals {
    /// How much further a level is from the margin.
    pub(crate) level: i32,
    pub(crate) header: i32,
    pub(crate) footer: i32,
    /// Left and right pages have their margins the other way around.
    pub(crate) has_facing_pages: bool,
}

impl Globals {
    pub(crate) fn of(statement: &Statement) -> Globals {
        let number = |words: [&str; 2]| {
            words.iter().find_map(|word| statement.item(word)?.number()).unwrap_or(0).max(0)
        };
        Globals {
            level: number(["levelIndent", ""]).min(LARGEST),
            header: number(["headerMargin", "headerMargins"]),
            footer: number(["footerMargin", "footerMargins"]),
            has_facing_pages: statement.item("facingPages").is_some(),
        }
    }
}

/// What a section says of its pages. It has no text and no headers yet.
pub(crate) fn section(statement: &Statement, globals: &Globals) -> Section {
    let number = |word: &str| statement.item(word).and_then(|item| item.number());
    let has = |word: &str| statement.item(word).is_some();
    let side = |word: &str, usual: i32| {
        number(word).filter(|side| (SMALLEST..=LARGEST).contains(side)).unwrap_or(usual)
    };
    let (width, height) = (side("pageWidth", 8500), side("pageHeight", 11_000));
    // The sides of the paper do not change if the text goes the other way.
    let (width, height) = if has("landscape") { (height, width) } else { (width, height) };
    let margin = |word: &str, of: i32| mils(number(word).unwrap_or(0).clamp(0, of * 9 / 20));
    let columns = number("columns").unwrap_or(1).clamp(1, MOST_COLUMNS);
    let is_numbered = number("pageNumCtl") == Some(1);
    Section {
        start: if has("next_page") {
            SectionStart::Page
        } else if has("next_column") {
            SectionStart::Column
        } else if has("even_page") {
            SectionStart::EvenPage
        } else if has("odd_page") {
            SectionStart::OddPage
        } else {
            SectionStart::Continuous
        },
        page: Page {
            width: mils(width),
            height: mils(height),
            margins: Sides {
                top: margin("topMargin", height),
                right: margin("rightMargin", width),
                bottom: margin("bottomMargin", height),
                left: margin("leftMargin", width),
            },
            gutter: margin("bindingMargin", width / 4),
            header: mils(globals.header.min(height / 2)),
            footer: mils(globals.footer.min(height / 2)),
        },
        columns: Columns {
            count: columns as u16,
            gap: mils(number("gutterWidth").unwrap_or(0).clamp(0, width / columns / 2)),
            ..Columns::default()
        },
        first_page: number("pageNumVal").filter(|_| is_numbered).and_then(|first| u32::try_from(first).ok()),
        page_numbers: numbers(number("pageNumFmt").unwrap_or(0)),
        ..Section::default()
    }
}

/// Which headers a section has, or which footers.
pub(crate) fn bands(statement: &Statement, what: &str) -> Four {
    let band = |pages: &str| {
        let word = format!("{pages}{what}");
        let at = statement.items.iter().position(|item| !item.is_text && item.word == word)?;
        let item = &statement.items[at];
        // The name stands behind it as a text of its own, or behind another colon.
        let next = statement.items.get(at + 1).filter(|next| next.is_text);
        let name = item.values.get(1).cloned().or_else(|| next.map(|next| next.word.clone()));
        let kind = item.values.first().map(|value| value.to_ascii_lowercase()).unwrap_or_default();
        Some(match (kind.as_str(), name) {
            ("normal", Some(name)) => Band::Named(name),
            ("useglossary", Some(name)) => Band::Glossary(name),
            ("inherit", _) => Band::Inherited,
            _ => Band::None,
        })
    };
    Four {
        odd: band("odd").unwrap_or_default(),
        even: band("even"),
        first: band("first"),
        last: band("last"),
    }
}

/// The room of a cell's or a frame's side.
pub(crate) fn room(statement: &Statement, words: [&str; 2]) -> Length {
    let room = words.iter().find_map(|word| statement.item(word)?.number());
    mils(room.unwrap_or(0).clamp(0, 5000))
}
