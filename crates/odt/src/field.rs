//! Fields. A document names those that not all formats have by Word's instructions, so here is which of OpenDocument's is which of these.

use docmeleon_text::{FieldKind, NumberKind};

/// OpenDocument's fields that show something of the document, and Word's names for them.
const SIMPLE: [(&str, &str); 13] = [
    ("text:title", "TITLE"),
    ("text:subject", "SUBJECT"),
    ("text:keywords", "KEYWORDS"),
    ("text:description", "COMMENTS"),
    ("text:initial-creator", "AUTHOR"),
    ("text:creator", "LASTSAVEDBY"),
    ("text:author-name", "USERNAME"),
    ("text:author-initials", "USERINITIALS"),
    ("text:template-name", "TEMPLATE"),
    ("text:word-count", "NUMWORDS"),
    ("text:character-count", "NUMCHARS"),
    ("text:editing-cycles", "REVNUM"),
    ("text:creation-date", "CREATEDATE"),
];

/// The kinds of numbers of a page, and what Word calls them.
const PAGES: [(NumberKind, &str); 5] = [
    (NumberKind::Decimal, "Arabic"),
    (NumberKind::LowerRoman, "roman"),
    (NumberKind::UpperRoman, "ROMAN"),
    (NumberKind::LowerLetter, "alphabetic"),
    (NumberKind::UpperLetter, "ALPHABETIC"),
];

/// A field of a file.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Known<'a> {
    /// An element of this name, with its prefix, that says nothing more.
    Simple(&'static str),
    /// The name of the file, with its folder or without.
    File { is_whole: bool },
    /// The number of the page, of this kind.
    Page(NumberKind),
    /// What there is at a place with this name: the number of its page, or its text.
    Reference { name: &'a str, is_page: bool },
}

/// The number of the page with another look than those of the section.
pub(crate) fn page_number(kind: NumberKind) -> FieldKind {
    match PAGES.iter().find(|(known, _)| *known == kind) {
        // Nearly all pages have such numbers, and nearly all files say so once more here.
        None | Some((NumberKind::Decimal, _)) => FieldKind::PageNumber,
        Some((_, name)) => FieldKind::Word(format!("PAGE \\* {name}")),
    }
}

/// The instruction for an element of a file, if there is one.
pub(crate) fn word<'e>(element: &str, get: impl Fn(&str) -> Option<&'e str>) -> Option<String> {
    if let Some((_, word)) = SIMPLE.iter().find(|(name, _)| name.strip_prefix("text:") == Some(element)) {
        return Some((*word).to_owned());
    }
    if element == "file-name" {
        let is_whole = get("display").is_none_or(|display| display == "full");
        return Some(if is_whole { "FILENAME \\p" } else { "FILENAME" }.to_owned());
    }
    // A name with a space in it cannot be said without marks, and one with a mark not at all.
    let name = get("ref-name").filter(|name| !name.is_empty() && !name.contains(['"', '\\']))?;
    let name = if name.contains(' ') { format!("\"{name}\"") } else { name.to_owned() };
    match (element, get("reference-format")) {
        ("bookmark-ref" | "reference-ref", Some("page")) => Some(format!("PAGEREF {name} \\h")),
        ("bookmark-ref" | "reference-ref", None | Some("text")) => Some(format!("REF {name} \\h")),
        _ => None,
    }
}

/// What a file has for an instruction, if it has something.
pub(crate) fn known(instruction: &str) -> Option<Known<'_>> {
    let instruction = instruction.trim();
    let (word, rest) = instruction.split_once(char::is_whitespace).unwrap_or((instruction, ""));
    let rest = rest.trim();
    let word = word.to_ascii_uppercase();
    let is_plain = matches!(rest, "" | "\\* MERGEFORMAT");
    if let Some((name, _)) = SIMPLE.iter().find(|(_, known)| *known == word).filter(|_| is_plain) {
        return Some(Known::Simple(name));
    }
    match &word[..] {
        "FILENAME" if is_plain || rest == "\\p" => Some(Known::File { is_whole: !is_plain }),
        "PAGE" => {
            let kind = rest.strip_prefix("\\*")?.trim().trim_end_matches("\\* MERGEFORMAT").trim();
            // Only the first letter says something, by its size, where numbers can be of two sizes.
            let is =
                |name: &str| name.eq_ignore_ascii_case(kind) && (name == "Arabic" || name[..1] == kind[..1]);
            PAGES.iter().find(|(_, name)| is(name)).map(|(kind, _)| Known::Page(*kind))
        }
        "PAGEREF" | "REF" => {
            let (name, switches) = match rest.strip_prefix('"') {
                Some(rest) => rest.split_once('"')?,
                None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
            };
            // Any other switch asks for something else than the text.
            let is_usual = switches.trim().trim_end_matches("\\* MERGEFORMAT").trim();
            let is_known = matches!(is_usual, "" | "\\h") && !name.is_empty();
            is_known.then_some(Known::Reference { name, is_page: word == "PAGEREF" })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let of = |format: &'static str, name: &'static str| {
            move |asked: &str| Some(if asked == "ref-name" { name } else { format })
        };
        assert_eq!(word("title", |_| None).as_deref(), Some("TITLE"));
        assert_eq!(known("title \\* MERGEFORMAT"), Some(Known::Simple("text:title")));
        for (display, instruction) in [(None, "FILENAME \\p"), (Some("name-and-extension"), "FILENAME")] {
            assert_eq!(word("file-name", |_| display).as_deref(), Some(instruction));
            assert_eq!(known(instruction), Some(Known::File { is_whole: display.is_none() }));
        }
        assert_eq!(word("bookmark-ref", of("page", "a b")).as_deref(), Some("PAGEREF \"a b\" \\h"));
        assert_eq!(known("PAGEREF \"a b\" \\h"), Some(Known::Reference { name: "a b", is_page: true }));
        assert_eq!(known("REF x"), Some(Known::Reference { name: "x", is_page: false }));
        for other in ["REF x \\n \\h", "REF", "TITLE \"new\"", "PAGE \\* Ordinal", "DATE \\@ \"d MMM\"", ""] {
            assert_eq!(known(other), None, "{other}");
        }
        assert_eq!(word("bookmark-ref", of("chapter", "x")), None);
        assert_eq!(page_number(NumberKind::UpperRoman), FieldKind::Word("PAGE \\* ROMAN".to_owned()));
        assert_eq!(known(" PAGE  \\* ROMAN "), Some(Known::Page(NumberKind::UpperRoman)));
        assert_eq!(known("page \\* arabic"), Some(Known::Page(NumberKind::Decimal)));
        assert_eq!(known("page \\* Roman"), Some(Known::Page(NumberKind::UpperRoman)));
        assert_eq!(known("PAGE \\* roman \\* MERGEFORMAT"), Some(Known::Page(NumberKind::LowerRoman)));
        assert_eq!(known("PAGE \\* "), None);
    }
}
