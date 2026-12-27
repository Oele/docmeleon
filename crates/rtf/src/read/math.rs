//! The formulas of Word 2007 and later, as text on one line: `x=(-b±√(b^2-4ac))/(2a)`.

use docmeleon_core::{Error, How, What};
use docmeleon_text::InlineKind;

use super::properties::{Chars, Fonts};
use super::{Dest, End, Reader};

/// Objects of a formula, without the `m` before their names.
const OBJECTS: &[&str] = &[
    "acc",
    "bar",
    "borderBox",
    "box",
    "d",
    "eqArr",
    "f",
    "func",
    "groupChr",
    "limLow",
    "limUpp",
    "m",
    "mr",
    "nary",
    "phant",
    "rad",
    "sPre",
    "sSub",
    "sSubSup",
    "sSup",
];

/// What stands in them.
const PARTS: &[&str] = &["deg", "den", "e", "fName", "lim", "num", "sub", "sup"];

/// What is said of them that matters for the text.
const SAID: &[&str] =
    &["begChr", "chr", "degHide", "endChr", "pos", "sepChr", "show", "subHide", "supHide", "type"];

/// How many characters a sign can have that stands beside or between parts. By the specification it is one.
const LONGEST_SIGN: usize = 4;

/// The formula, or an object or a part in it, while it is read.
#[derive(Default)]
pub(super) struct Node {
    name: &'static str,
    /// Its own text, with that of the objects in it.
    text: String,
    /// Its parts, and what is said of it, by name.
    parts: Vec<(&'static str, String)>,
    /// Some of its text was taken out while changes were tracked.
    has_deleted: bool,
}

impl Node {
    fn part(&self, name: &str) -> Option<&str> {
        self.parts.iter().find(|(own, _)| *own == name).map(|(_, text)| text.trim())
    }

    /// A sign that is said, or the usual one.
    fn sign<'a>(&'a self, name: &str, usual: &'a str) -> &'a str {
        let sign = self.part(name).unwrap_or(usual);
        sign.char_indices().nth(LONGEST_SIGN).map_or(sign, |(end, _)| &sign[..end])
    }

    /// How long the line of it is at most.
    fn size(&self) -> usize {
        // In front of each part, behind it and between it and the next stands no more than a sign and brackets.
        self.text.len() + self.parts.iter().map(|(_, text)| text.len() + 4 * 4 * LONGEST_SIGN).sum::<usize>()
    }

    /// A part that can have something before and after it: in brackets if it is more than one thing.
    fn single(&self, name: &str) -> String {
        let text = self.part(name).unwrap_or_default();
        let is_number = text.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',');
        let count = text.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).count();
        if is_number || count == 1 || is_bracketed(text) { text.to_owned() } else { format!("({text})") }
    }

    /// A part with a sign before it, if it is there and is shown.
    fn script(&self, sign: char, name: &str, hidden: &str) -> String {
        let text = if self.is_on(hidden) { None } else { self.part(name) };
        text.filter(|text| !text.is_empty())
            .map(|_| format!("{sign}{}", self.single(name)))
            .unwrap_or_default()
    }

    /// What has a limit, which is a word such as `lim` more often than a product.
    fn word(&self) -> String {
        let is_word = |text: &&str| text.chars().all(char::is_alphabetic);
        self.part("e").filter(is_word).map_or_else(|| self.single("e"), str::to_owned)
    }

    fn is_on(&self, name: &str) -> bool {
        self.part(name).is_some_and(|said| matches!(said, "on" | "1"))
    }

    fn all(&self, between: &str) -> String {
        let parts = self.parts.iter().filter(|(name, _)| matches!(*name, "e" | "mr"));
        parts.map(|(_, text)| text.trim()).collect::<Vec<_>>().join(between)
    }

    /// Nothing is left of it but signs.
    fn is_gone(&self) -> bool {
        let is_empty = |(name, text): &(&str, String)| SAID.contains(name) || text.trim().is_empty();
        self.has_deleted && self.parts.iter().all(is_empty)
    }

    /// The object on one line.
    fn line(&self) -> String {
        if self.is_gone() {
            return String::new();
        }
        let base = || self.part("e").unwrap_or_default().to_owned();
        let (sub, sup) = (|| self.script('_', "sub", "subHide"), || self.script('^', "sup", "supHide"));
        match self.name {
            "f" => {
                let sign = if self.part("type") == Some("nobar") { '¦' } else { '/' };
                format!("{}{sign}{}", self.single("num"), self.single("den"))
            }
            "sSub" | "sSup" | "sSubSup" => self.single("e") + &sub() + &sup(),
            "sPre" => format!("{}{} {}", sub(), sup(), base()),
            "nary" => format!("{}{}{} {}", self.sign("chr", "∫"), sub(), sup(), base()),
            "rad" => match self.part("deg").filter(|_| !self.is_on("degHide")).unwrap_or_default() {
                "" | "2" => format!("√{}", self.single("e")),
                "3" => format!("∛{}", self.single("e")),
                "4" => format!("∜{}", self.single("e")),
                degree => format!("√[{degree}]{}", self.single("e")),
            },
            "d" => {
                let between = self.all(self.sign("sepChr", "|"));
                format!("{}{between}{}", self.sign("begChr", "("), self.sign("endChr", ")"))
            }
            "func" => {
                let of = self.single("e");
                let gap = if of.is_empty() || is_bracketed(&of) { "" } else { " " };
                format!("{}{gap}{of}", self.part("fName").unwrap_or_default())
            }
            "limLow" => self.word() + &self.script('_', "lim", ""),
            "limUpp" => self.word() + &self.script('^', "lim", ""),
            // These are characters that go together with the one before.
            "acc" => self.single("e") + self.sign("chr", "\u{302}"),
            "bar" => self.single("e") + if self.part("pos") == Some("top") { "\u{305}" } else { "\u{332}" },
            "m" | "eqArr" => self.all("; "),
            "mr" => self.all(", "),
            "phant" if self.part("show").is_some_and(|said| matches!(said, "off" | "0")) => String::new(),
            _ => base(),
        }
    }
}

/// Whether the brackets that the text begins and ends with belong together.
fn is_bracketed(text: &str) -> bool {
    let mut depth = 0;
    let mut closes = text.char_indices().filter_map(|(at, c)| {
        depth += i32::from(matches!(c, '(' | '[' | '{')) - i32::from(matches!(c, ')' | ']' | '}'));
        (depth == 0).then_some(at)
    });
    text.starts_with(['(', '[', '{']) && closes.next() == Some(text.len() - 1)
}

/// The name in a list that a control word has after its `m`.
fn known(name: &str, list: &[&'static str]) -> Option<&'static str> {
    let name = name.strip_prefix('m')?;
    list.iter().find(|own| own.eq_ignore_ascii_case(name)).copied()
}

impl Reader {
    /// A formula begins. Those of one paragraph of formulas have a line each.
    pub(super) fn start_formula(&mut self, in_paragraph: bool) -> Result<(), Error> {
        self.lose(What::Object, How::Approximated);
        self.has_formula &= in_paragraph;
        self.math_chars = None;
        self.math.clear();
        self.start_node("")
    }

    fn start_node(&mut self, name: &'static str) -> Result<(), Error> {
        if self.state.end == End::Math {
            // A group is one thing, and ends once.
            self.lose(What::Damage, How::Approximated);
            return Ok(());
        }
        self.budget.memory(size_of::<Node>())?;
        self.math.push(Node { name, ..Node::default() });
        (self.state.dest, self.state.end) = (Dest::Math, End::Math);
        Ok(())
    }

    fn skip(&mut self, what: What) {
        self.lose(what, How::Dropped);
        self.state.dest = Dest::Skip;
    }

    /// A word in a formula that says what its group is, or something of the formula. Whether it was one.
    pub(super) fn math_word(&mut self, name: &str, is_first: bool) -> Result<bool, Error> {
        let is_in_matrix = self.math.last().is_some_and(|node| node.name == "m");
        match name {
            "mmr" => self.start_node("mr")?,
            // A row there, and else some text.
            "mr" if is_in_matrix => self.start_node("mr")?,
            "mr" => {}
            "tab" | "line" => self.put_math(" ")?,
            // How characters look, or how it is laid out.
            "mctrlPr" | "margPr" | "mmcs" => self.state.dest = Dest::Skip,
            // What a line of text cannot have in it.
            "pict" | "shppict" => self.skip(What::Picture),
            "object" | "shp" | "shpgrp" | "do" => self.skip(What::Object),
            "footnote" => self.skip(What::Note),
            "header" | "headerl" | "headerr" | "headerf" | "footer" | "footerl" | "footerr" | "footerf" => {
                self.skip(What::Section);
            }
            _ if name.starts_with('m') && name.ends_with("Pr") => {}
            _ => {
                if let Some(name) = [PARTS, OBJECTS, SAID].into_iter().find_map(|list| known(name, list)) {
                    self.start_node(name)?;
                } else if !name.starts_with('m') {
                    return Ok(false);
                } else if is_first {
                    // What it says is a text of its own, such as `{\mlit on}`.
                    self.state.dest = Dest::Skip;
                }
            }
        }
        Ok(true)
    }

    /// Text in a formula. That of the first run says how the whole looks, but it is hidden only if all runs are.
    pub(super) fn put_math(&mut self, text: &str) -> Result<(), Error> {
        self.budget.memory(text.len())?;
        let Some(node) = self.math.last_mut() else { return Ok(()) };
        if SAID.contains(&node.name) {
            node.text.push_str(text);
            return Ok(());
        }
        let chars = &self.state.chars;
        if chars.is_deleted {
            node.has_deleted = true;
            self.lose(What::Revision, How::Dropped);
            return Ok(());
        }
        node.text.push_str(text);
        let is_shown = |chars: &Chars| chars.props.hidden != Some(true);
        if !text.trim().is_empty()
            && self.math_chars.as_ref().is_none_or(|first| !is_shown(first) && is_shown(chars))
        {
            self.math_chars = Some(chars.clone());
        }
        Ok(())
    }

    /// A part or an object ends, or the formula.
    pub(super) fn end_math(&mut self) -> Result<(), Error> {
        let Some(node) = self.math.pop() else { return Ok(()) };
        // The same text once more for each group that it is in.
        let size = node.size();
        self.budget.memory(size)?;
        self.budget.work(size)?;
        let is_object = OBJECTS.contains(&node.name);
        let text = if is_object { node.text.clone() + &node.line() } else { node.text };
        if let Some(above) = self.math.last_mut() {
            above.has_deleted |= node.has_deleted && text.trim().is_empty();
        }
        match self.math.last_mut() {
            Some(above) if is_object && node.name != "mr" => above.text.push_str(&text),
            // A part of nothing.
            Some(above) if PARTS.contains(&node.name) && !OBJECTS.contains(&above.name) => {
                above.text.push_str(&text)
            }
            Some(above) => above.parts.push((node.name, text)),
            None if text.is_empty() => {}
            None => {
                self.state.dest = Dest::Text;
                if std::mem::replace(&mut self.has_formula, true) {
                    self.put_inline(InlineKind::LineBreak)?;
                }
                self.state.fonts = Fonts::default();
                self.state.chars = self.math_chars.take().unwrap_or_default();
                self.put_text(&text)?;
            }
        }
        Ok(())
    }
}
