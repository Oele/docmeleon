//! What characters look like.
//!
//! In OpenDocument some properties only mean something together with others, or with those of the style below: a size in percents, letters
//! raised by a part of their size, underlining in four pieces. So a look is put together from the bottom up, and what a style or a
//! piece of text says beyond the one below is worked out from the result.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Color, Length};
use docmeleon_packing::xml::Element;
use docmeleon_text::{Capitals, CharProps, Position, Strike, Underline};

use crate::names::Of;
use crate::units::{self, ANY_SIZE, HUNDRED};

/// The names of fonts by the names that a file has for them.
pub(super) type Fonts = HashMap<String, Arc<str>>;

/// The size of letters where nothing says one.
const USUAL_SIZE: Length = Length::points(12);

/// How high letters stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Raise {
    Super,
    Sub,
    /// By so much of their size.
    Part(i64),
}

/// The scripts that have properties of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Script {
    Western,
    /// Chinese, Japanese and Korean.
    Asian,
    /// Those whose letters change with their place, or that go from right to left.
    Complex,
}

/// What differs with the script.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct OfScript {
    font: Option<Arc<str>>,
    size: Option<Length>,
    bold: Option<bool>,
    italic: Option<bool>,
    language: Option<Arc<str>>,
}

/// What characters look like at a place.
#[derive(Clone, Debug, Default)]
pub(super) struct Look {
    pub(super) chars: CharProps,
    /// Whether words may be parted, which is said here and holds for the paragraph.
    pub(super) hyphenation: Option<bool>,
    /// The size that relative ones start from if this has none.
    size_below: Option<Length>,
    raise: Option<Raise>,
    asian: OfScript,
    complex: OfScript,
    /// Which of [`MORE`] it has.
    more: u16,
}

/// Properties that a document has no place for, and the values with which they say nothing.
const MORE: [(Of, &str, &[&str]); 8] = [
    (Of::Style, "text-scale", &["100%"]),
    (Of::Style, "text-rotation-angle", &["0", "0deg"]),
    (Of::Style, "text-emphasize", &["none"]),
    (Of::Style, "font-relief", &["none"]),
    (Of::Style, "text-combine", &["none"]),
    (Of::Style, "text-blinking", &["false"]),
    (Of::Style, "text-overline-style", &["none"]),
    (Of::Style, "text-underline-color", &["font-color"]),
];
/// Letters shown as small ones, or the first of each word as a capital.
const CASE: u16 = 1 << MORE.len();

impl Look {
    /// A look that says nothing yet, over another one.
    pub(super) fn over(below: &Look) -> Look {
        Look { size_below: Some(below.size()), ..Look::default() }
    }

    /// The size that relative ones start from.
    pub(super) fn size(&self) -> Length {
        self.chars.size.or(self.size_below).unwrap_or(USUAL_SIZE)
    }

    /// Whether it has something that a document has no place for.
    pub(super) fn has_more(&self) -> bool {
        self.more != 0
    }

    /// Puts what an element with properties of text says over what there is.
    pub(super) fn apply(&mut self, said: &Element<Of>, fonts: &Fonts) {
        self.size_and_font(said, fonts);
        let chars = &mut self.chars;
        if let Some(color) = said.get_in(Of::Fo, "color").and_then(units::color) {
            chars.color = Some(color);
        }
        if said.get("use-window-font-color").is_some_and(units::is_true) {
            chars.color = Some(Color::Auto);
        }
        if let Some(color) = said.get_in(Of::Fo, "background-color").and_then(units::color) {
            chars.background = Some(color);
        }
        match said.get_in(Of::Fo, "letter-spacing") {
            Some("normal") => chars.spacing = Some(Length::ZERO),
            Some(text) => chars.spacing = units::length(text).or(chars.spacing),
            None => {}
        }
        if let Some(text) = said.get("letter-kerning") {
            chars.kerning = Some(if units::is_true(text) { ANY_SIZE } else { Length::ZERO });
        }
        if let Some(text) = said.get("text-outline") {
            chars.outline = Some(units::is_true(text));
        }
        if let Some(text) = said.get_in(Of::Fo, "text-shadow") {
            chars.shadow = Some(text.trim() != "none");
        }
        if let Some(text) = said.get_in(Of::Text, "display") {
            chars.hidden = Some(text == "none");
        }
        if let Some(text) = said.get_in(Of::Fo, "hyphenate") {
            self.hyphenation = Some(units::is_true(text));
        }
        self.lines(said);
        self.capitals(said);
        self.position(said);
        for (i, (of, name, nothing)) in MORE.iter().enumerate() {
            if let Some(value) = said.get_in(*of, name) {
                self.more = self.more & !(1 << i) | u16::from(!nothing.contains(&value)) << i;
            }
        }
        // The colour of a line that is not there is no colour.
        if self.chars.underline.unwrap_or_default() == Underline::None {
            self.more &= !(1 << (MORE.len() - 1));
        }
    }

    fn size_and_font(&mut self, said: &Element<Of>, fonts: &Fonts) {
        /// The names of what differs with the script, said as a whole so that they can be searched for.
        const NAMES: [[&str; 9]; 2] = [
            [
                "font-name-asian",
                "font-family-asian",
                "font-size-asian",
                "font-size-rel-asian",
                "font-weight-asian",
                "font-style-asian",
                "rfc-language-tag-asian",
                "language-asian",
                "country-asian",
            ],
            [
                "font-name-complex",
                "font-family-complex",
                "font-size-complex",
                "font-size-rel-complex",
                "font-weight-complex",
                "font-style-complex",
                "rfc-language-tag-complex",
                "language-complex",
                "country-complex",
            ],
        ];
        let below = self.size();
        for (of, names) in [&mut self.asian, &mut self.complex].into_iter().zip(NAMES) {
            let [name, family, height, rel, weight, style, tag, tongue, country] = names;
            of.font = font(said, fonts, name, said.get(family)).or(of.font.take());
            of.size = size(said.get(height), said.get(rel), of.size.unwrap_or(below)).or(of.size);
            of.bold = said.get(weight).and_then(is_bold).or(of.bold);
            of.italic = said.get(style).map(|style| style != "normal").or(of.italic);
            let language = language(said.get(tag), [said.get(tongue), said.get(country), None]);
            of.language = language.or(of.language.take());
        }
        let of = &mut self.chars;
        of.font = font(said, fonts, "font-name", said.get_in(Of::Fo, "font-family")).or(of.font.take());
        of.size = size(said.get_in(Of::Fo, "font-size"), said.get("font-size-rel"), below).or(of.size);
        of.bold = said.get_in(Of::Fo, "font-weight").and_then(is_bold).or(of.bold);
        of.italic = said.get_in(Of::Fo, "font-style").map(|style| style != "normal").or(of.italic);
        let names = ["language", "country", "script"].map(|name| said.get_in(Of::Fo, name));
        of.language = language(said.get("rfc-language-tag"), names).or(of.language.take());
    }

    /// Lines below and through the text.
    fn lines(&mut self, said: &Element<Of>) {
        let names =
            ["text-underline-style", "text-underline-type", "text-underline-width", "text-underline-mode"];
        let parts = names.map(|name| said.get(name));
        if parts.iter().any(Option::is_some) {
            let below = match self.chars.underline.unwrap_or_default() {
                Underline::Words => ["solid", "single", "auto", "skip-white-space"],
                Underline::Double => ["solid", "double", "auto", "continuous"],
                Underline::Thick => ["solid", "single", "bold", "continuous"],
                Underline::Dotted => ["dotted", "single", "auto", "continuous"],
                Underline::Dashed => ["dash", "single", "auto", "continuous"],
                Underline::DashDot => ["dot-dash", "single", "auto", "continuous"],
                Underline::DashDotDot => ["dot-dot-dash", "single", "auto", "continuous"],
                Underline::Wave => ["wave", "single", "auto", "continuous"],
                // Whoever says only that there are two lines means lines.
                Underline::None if parts[1].is_none() => ["none", "single", "auto", "continuous"],
                _ => ["solid", "single", "auto", "continuous"],
            };
            let [style, kind, width, mode] = std::array::from_fn(|i| parts[i].unwrap_or(below[i]));
            self.chars.underline = Some(match style {
                "none" => Underline::None,
                _ if kind == "none" => Underline::None,
                "wave" => Underline::Wave,
                "dotted" => Underline::Dotted,
                "dash" | "long-dash" => Underline::Dashed,
                "dot-dash" => Underline::DashDot,
                "dot-dot-dash" => Underline::DashDotDot,
                _ if kind == "double" => Underline::Double,
                _ if mode == "skip-white-space" => Underline::Words,
                _ if matches!(width, "bold" | "thick") => Underline::Thick,
                _ => Underline::Single,
            });
        }
        let parts = ["text-line-through-style", "text-line-through-type"].map(|name| said.get(name));
        if parts.iter().any(Option::is_some) {
            let below = match self.chars.strike.unwrap_or_default() {
                Strike::Double => ["solid", "double"],
                _ => ["solid", "single"],
            };
            let [style, kind] = std::array::from_fn(|i| parts[i].unwrap_or(below[i]));
            self.chars.strike = Some(match (style, kind) {
                ("none", _) | (_, "none") => Strike::None,
                (_, "double") => Strike::Double,
                _ => Strike::Single,
            });
        }
    }

    /// Small capitals and all capitals are two properties in the file and one in the document. LibreOffice has one too, and says only
    /// the one that holds: over all capitals small ones are "small-caps" and nothing more.
    fn capitals(&mut self, said: &Element<Of>) {
        let (variant, transform) =
            (said.get_in(Of::Fo, "font-variant"), said.get_in(Of::Fo, "text-transform"));
        if variant.is_none() && transform.is_none() {
            return;
        }
        self.chars.capitals = Some(match (transform, variant) {
            (Some("uppercase"), _) => Capitals::All,
            (_, Some("small-caps")) => Capitals::Small,
            _ => Capitals::None,
        });
        if let Some(transform) = transform {
            let is_other = matches!(transform, "lowercase" | "capitalize");
            self.more = self.more & !CASE | if is_other { CASE } else { 0 };
        }
    }

    /// Where letters stand, which depends on their size: also where only that is another.
    fn position(&mut self, said: &Element<Of>) {
        if let Some(text) = said.get("text-position") {
            let mut parts = text.split_whitespace();
            let height = parts.next().unwrap_or_default();
            // Letters that are raised and as large as before are only raised.
            let is_small = parts.next().and_then(units::percent) != Some(HUNDRED);
            self.raise = match (height, units::percent(height)) {
                ("super", _) => Some(Raise::Super),
                ("sub", _) => Some(Raise::Sub),
                (_, Some(part)) if is_small && part > 0 => Some(Raise::Super),
                (_, Some(part)) if is_small && part < 0 => Some(Raise::Sub),
                (_, Some(part)) => Some(Raise::Part(part)),
                _ => self.raise,
            };
        }
        self.chars.position = self.raise.map(|raise| match raise {
            Raise::Super => Position::Super,
            Raise::Sub => Position::Sub,
            Raise::Part(0) => Position::Normal,
            Raise::Part(part) => Position::Raised(self.size().scaled(part, HUNDRED)),
        });
    }

    /// What letters of a script look like.
    pub(super) fn of(&self, script: Script) -> Cow<'_, CharProps> {
        let own = match script {
            Script::Western => return Cow::Borrowed(&self.chars),
            Script::Asian => &self.asian,
            Script::Complex => &self.complex,
        };
        let mut chars = self.chars.clone();
        chars.font = own.font.clone().or(chars.font);
        chars.language = own.language.clone().or(chars.language);
        chars.size = own.size.or(chars.size);
        chars.bold = own.bold.or(chars.bold);
        chars.italic = own.italic.or(chars.italic);
        if let Some(Raise::Part(part)) = self.raise
            && part != 0
        {
            let size = chars.size.unwrap_or(self.size());
            chars.position = Some(Position::Raised(size.scaled(part, HUNDRED)));
        }
        Cow::Owned(chars)
    }
}

/// The script of a letter; none for signs that go with any.
fn script(c: char) -> Option<Script> {
    match c {
        'A'..='Z' | 'a'..='z' | '\u{c0}'..='\u{58f}' => Some(Script::Western),
        '\0'..='\u{bf}' | '\u{2000}'..='\u{2e7f}' | '\u{e000}'..='\u{f8ff}' => None,
        '\u{590}'..='\u{109f}' | '\u{1780}'..='\u{18af}' => Some(Script::Complex),
        '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefe}' => Some(Script::Complex),
        '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{a4cf}' | '\u{ac00}'..='\u{d7ff}' => Some(Script::Asian),
        '\u{f900}'..='\u{faff}' | '\u{fe30}'..='\u{fe4f}' | '\u{ff00}'..='\u{ffef}' => Some(Script::Asian),
        '\u{20000}'..='\u{3ffff}' => Some(Script::Asian),
        _ => Some(Script::Western),
    }
}

/// How long the first part of a text is that is in one script, and which that is: signs go with the letters before them.
pub(super) fn first_script(text: &str, before: Script) -> (usize, Script) {
    let mut now = None;
    for (i, c) in text.char_indices() {
        match (script(c), now) {
            (Some(script), None) if i == 0 || script == before => now = Some(script),
            // Signs before the first letter are a piece of their own if that is of another script.
            (Some(_), None) => return (i, before),
            (Some(script), Some(now)) if script != now => return (i, now),
            _ => {}
        }
    }
    (text.len(), now.unwrap_or(before))
}

/// A font by the name that the file has for it, or by its own.
fn font(said: &Element<Of>, fonts: &Fonts, name: &str, family: Option<&str>) -> Option<Arc<str>> {
    let name = said.get(name).filter(|name| !name.is_empty());
    let known = name.and_then(|name| fonts.get(name)).cloned();
    // A name that nothing explains is better than none.
    known.or_else(|| family.and_then(family_name)).or_else(|| name.map(Arc::from))
}

/// The first name of a list of fonts.
pub(super) fn family_name(list: &str) -> Option<Arc<str>> {
    let list = list.trim();
    let name = match list.chars().next()? {
        quote @ ('\'' | '"') => list[1..].split(quote).next()?,
        _ => list.split(',').next()?.trim(),
    };
    (!name.is_empty()).then(|| Arc::from(name))
}

fn size(said: Option<&str>, more: Option<&str>, below: Length) -> Option<Length> {
    let size = said.and_then(|text| {
        units::length(text).or_else(|| units::percent(text).map(|part| below.scaled(part, HUNDRED)))
    });
    size.or_else(|| more.and_then(units::length).map(|more| below + more)).filter(|size| *size > Length::ZERO)
}

fn is_bold(weight: &str) -> Option<bool> {
    match weight {
        "normal" => Some(false),
        "bold" => Some(true),
        _ => units::whole(weight).map(|weight| weight >= 600),
    }
}

/// A language by its name of today.
fn language(tag: Option<&str>, [language, country, script]: [Option<&str>; 3]) -> Option<Arc<str>> {
    let is_said = |text: &&str| !matches!(*text, "" | "none");
    if let Some(tag) = tag.filter(is_said) {
        return Some(tag.into());
    }
    match (language?, country.filter(is_said)) {
        // The name for text in no language.
        ("" | "none" | "zxx", _) => Some("zxx".into()),
        (language, country) => {
            let mut name = language.to_owned();
            for part in [script.filter(is_said), country].into_iter().flatten() {
                name.push('-');
                name.push_str(part);
            }
            Some(name.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_packing::xml::{Event, Xml};

    use super::*;

    fn look(all: &[&str]) -> Look {
        let mut look = Look::default();
        for said in all {
            let xml = format!("<style:text-properties {said}/>");
            let Some(Event::Start(element)) = Xml::<Of>::new(&xml).next() else { panic!() };
            look.apply(&element, &Fonts::new());
        }
        look
    }

    #[test]
    fn what_depends_on_what_is_below() {
        let look = |all: &[&str]| self::look(all).chars;
        let points = |n| Some(Length::points(n));
        assert_eq!(look(&["fo:font-size='10pt'", "fo:font-size='150%'"]).size, points(15));
        assert_eq!(look(&["fo:font-size='150%'"]).size, points(18));
        assert_eq!(look(&["style:font-size-rel='-2pt'"]).size, points(10));
        let raised = look(&["fo:font-size='10pt' style:text-position='30% 100%'", "fo:font-size='20pt'"]);
        assert_eq!(raised.position, Some(Position::Raised(Length::points(6))));
        assert_eq!(look(&["style:text-position='33% 58%'"]).position, Some(Position::Super));
        assert_eq!(look(&["style:text-position='sub'"]).position, Some(Position::Sub));
        assert_eq!(look(&["style:text-position='0% 100%'"]).position, Some(Position::Normal));
        let line = "style:text-underline-style='solid'";
        assert_eq!(look(&[line, "style:text-underline-type='double'"]).underline, Some(Underline::Double));
        assert_eq!(look(&[line, "style:text-underline-width='bold'"]).underline, Some(Underline::Thick));
        assert_eq!(look(&[line, "style:text-underline-style='none'"]).underline, Some(Underline::None));
        assert_eq!(look(&["style:text-underline-width='bold'"]).underline, Some(Underline::None));
        let small = "fo:font-variant='small-caps'";
        let all = "fo:text-transform='uppercase'";
        assert_eq!(
            look(&["fo:text-transform='none' fo:font-variant='small-caps'"]).capitals,
            Some(Capitals::Small)
        );
        assert_eq!(look(&[small, all]).capitals, Some(Capitals::All));
        assert_eq!(look(&[all, small]).capitals, Some(Capitals::Small));
        assert_eq!(look(&[small, "fo:text-transform='none'"]).capitals, Some(Capitals::None));
    }

    #[test]
    fn scripts_and_languages() {
        let look = look(&[
            "fo:language='en' fo:country='US' style:language-asian='ja' style:country-asian='JP' \
            fo:font-family=\"'A B', c\" style:font-family-asian='D' fo:font-size='10pt' style:font-size-asian='12pt'",
        ]);
        assert_eq!(look.chars.font.as_deref(), Some("A B"));
        let asian = look.of(Script::Asian);
        assert_eq!((asian.font.as_deref(), asian.language.as_deref()), (Some("D"), Some("ja-JP")));
        assert_eq!(asian.size, Some(Length::points(12)));
        assert_eq!(look.of(Script::Complex).language.as_deref(), Some("en-US"));
        let mut text = "abc, 日本 (語) d שלום!";
        let mut pieces = Vec::new();
        let mut before = Script::Western;
        while !text.is_empty() {
            let (end, script) = first_script(text, before);
            pieces.push((&text[..end], script));
            (text, before) = (&text[end..], script);
        }
        use Script::*;
        let expected = [("abc, ", Western), ("日本 (語) ", Asian), ("d ", Western), ("שלום!", Complex)];
        assert_eq!(pieces, expected);
        assert_eq!(first_script("(日", Script::Western), (1, Script::Western));
        assert_eq!(
            self::look(&["fo:language='zxx' fo:country='none'"]).chars.language.as_deref(),
            Some("zxx")
        );
    }
}
