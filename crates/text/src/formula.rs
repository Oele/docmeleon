//! Formulas of Word 2007 and later as text on one line: `x=(-b±√(b^2-4ac))/(2a)`. RTF and .docx have the same parts, by the same
//! names.

/// Objects of a formula.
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

/// A formula, an object or a part in it, or something that is said of an object, while it is read from its start to its end.
#[derive(Clone, Debug, Default)]
pub struct Formula {
    name: &'static str,
    /// Its own text, with that of the objects in it; or what is said.
    pub text: String,
    /// Its parts, and what is said of it, by name.
    parts: Vec<(&'static str, String)>,
    /// Some of its text was taken out while changes were tracked.
    pub has_deleted: bool,
}

impl Formula {
    /// An object, a part or something that is said, by its name in a .docx. RTF has an `m` before it, and does not care about
    /// capitals. None if there is no such thing.
    pub fn named(name: &str) -> Option<Formula> {
        let mut all = [PARTS, OBJECTS, SAID].into_iter().flatten();
        let name = all.find(|own| own.eq_ignore_ascii_case(name))?;
        Some(Formula { name, ..Formula::default() })
    }

    /// Its name; empty for a formula as a whole.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Whether its text is something that is said of an object.
    pub fn is_said(&self) -> bool {
        SAID.contains(&self.name)
    }

    /// How long the line of it is at most.
    pub fn size(&self) -> usize {
        // In front of each part, behind it and between it and the next stands no more than a sign and brackets.
        self.text.len() + self.parts.iter().map(|(_, text)| text.len() + 4 * 4 * LONGEST_SIGN).sum::<usize>()
    }

    /// Takes something in it that has ended.
    pub fn take(&mut self, ended: Formula) {
        let is_object = OBJECTS.contains(&ended.name);
        let text = if is_object { ended.text.clone() + &ended.line() } else { ended.text };
        self.has_deleted |= ended.has_deleted && text.trim().is_empty();
        let is_in_object = OBJECTS.contains(&self.name);
        if is_object && ended.name != "mr" || PARTS.contains(&ended.name) && !is_in_object {
            // Also a part of nothing.
            self.text.push_str(&text);
        } else {
            self.parts.push((ended.name, text));
        }
    }

    fn part(&self, name: &str) -> Option<&str> {
        self.parts.iter().find(|(own, _)| *own == name).map(|(_, text)| text.trim())
    }

    /// A sign that is said, or the usual one.
    fn sign<'a>(&'a self, name: &str, usual: &'a str) -> &'a str {
        let sign = self.part(name).unwrap_or(usual);
        sign.char_indices().nth(LONGEST_SIGN).map_or(sign, |(end, _)| &sign[..end])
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
        self.part(name).is_some_and(|said| matches!(said, "on" | "1" | "true"))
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
            "phant" if self.part("show").is_some_and(|said| matches!(said, "off" | "0" | "false")) => {
                String::new()
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// An object with these parts.
    fn of(name: &str, parts: &[(&str, &str)]) -> String {
        let mut object = Formula::named(name).unwrap();
        for (part, text) in parts {
            object.take(Formula { text: (*text).to_owned(), ..Formula::named(part).unwrap() });
        }
        let mut whole = Formula::default();
        whole.take(object);
        whole.text
    }

    #[test]
    fn on_one_line() {
        assert_eq!(of("f", &[("num", "-b±√(b^2-4ac)"), ("den", "2a")]), "(-b±√(b^2-4ac))/(2a)");
        assert_eq!(of("sSup", &[("e", "x"), ("sup", "2")]), "x^2");
        assert_eq!(of("nary", &[("chr", "∑"), ("sub", "i=1"), ("sup", "n"), ("e", "i")]), "∑_(i=1)^n i");
        assert_eq!(of("rad", &[("degHide", "1"), ("deg", ""), ("e", "x")]), "√x");
        assert_eq!(of("d", &[("begChr", "["), ("endChr", "]"), ("e", "a"), ("e", "b")]), "[a|b]");
        assert_eq!(of("limLow", &[("e", "lim"), ("lim", "n→∞")]), "lim_(n→∞)");
        assert_eq!(of("m", &[("mr", "a, b"), ("mr", "c, d")]), "a, b; c, d");
        assert!(Formula::named("oMath").is_none());
    }
}
