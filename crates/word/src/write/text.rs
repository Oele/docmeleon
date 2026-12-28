//! Text in a file: which way it goes, and the names of places in it.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use docmeleon_core::{Color, Length};
use docmeleon_text::{Capitals, CharProps, Position, Strike, Underline};

/// The font of text that nothing says a font of.
pub const USUAL_FONT: &str = "Times New Roman";

/// The mark of a note that has none of its own, where Word can have no note.
pub const MARK: &str = "*";

/// What nothing being said comes to.
pub const PLAIN: CharProps = CharProps {
    font: None,
    size: None,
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
};

/// Whether only its font can show a character: a code of a font of signs.
pub fn is_sign(c: char) -> bool {
    matches!(c, '\u{f020}'..='\u{f0ff}')
}

/// The names of places in the file, which have no more than forty letters.
#[derive(Debug, Default)]
pub struct Names {
    known: HashMap<Arc<str>, String>,
    /// In small letters, as capitals make no difference.
    taken: HashSet<String>,
    /// Those of places that are in the file.
    used: HashSet<Arc<str>>,
}

impl Names {
    /// The name in the file.
    pub fn get(&mut self, name: &str) -> String {
        if let Some(known) = self.known.get(name) {
            return known.clone();
        }
        // Word itself makes names of letters, digits and "_" only, but goes to others too. In a field they have to be one word.
        let is_good = |c: char| !c.is_whitespace() && !c.is_control() && !matches!(c, '"' | '\\');
        let mut new: String = name.chars().map(|c| if is_good(c) { c } else { '_' }).take(40).collect();
        if new.is_empty() {
            new.push('_');
        }
        let start: String = new.chars().take(30).collect();
        let mut n = 1;
        while !self.taken.insert(new.to_lowercase()) {
            n += 1;
            new = format!("{start}_{n}");
        }
        self.known.insert(name.into(), new.clone());
        new
    }

    /// Takes a place into the file. How many came before it, or none if it is there already.
    pub fn place(&mut self, name: &Arc<str>) -> Option<usize> {
        self.used.insert(name.clone()).then(|| self.used.len() - 1)
    }
}

/// Which characters of a text go from right to left; none if all go as usual. Signs and spaces go with the letters at both sides,
/// or as the paragraph does.
fn ways(text: &str, is_backward: bool) -> Option<Vec<bool>> {
    let way = |c: char| match c {
        '\u{590}'..='\u{8ff}'
        | '\u{fb1d}'..='\u{fdff}'
        | '\u{fe70}'..='\u{fefc}'
        | '\u{10800}'..='\u{10fff}'
        | '\u{1e800}'..='\u{1efff}' => Some(true),
        c if c.is_alphabetic() => Some(false),
        _ => None,
    };
    if !is_backward && !text.chars().any(|c| way(c) == Some(true)) {
        return None;
    }
    let mut ways: Vec<bool> = Vec::new();
    let mut last = None;
    let mut open = 0;
    for c in text.chars() {
        match way(c) {
            Some(own) => {
                let between = if last == Some(own) { own } else { is_backward };
                ways.extend(std::iter::repeat_n(between, open));
                ways.push(own);
                (last, open) = (Some(own), 0);
            }
            None => open += 1,
        }
    }
    ways.extend(std::iter::repeat_n(is_backward, open));
    Some(ways)
}

/// The pieces of a text that are all of one kind: whether they are signs that only their font can show, and whether they are letters
/// that go from right to left. `is_backward` says it of the lines of the paragraph.
pub fn pieces(text: &str, is_backward: bool) -> impl Iterator<Item = (&str, (bool, bool))> {
    let ways = ways(text, is_backward);
    let is_rtl = move |at: usize| ways.as_ref().is_some_and(|ways| ways.get(at) == Some(&true));
    let of = move |(at, (_, c)): (usize, (usize, char))| (is_sign(c), is_rtl(at) && !is_sign(c));
    let mut letters = text.char_indices().enumerate().peekable();
    std::iter::from_fn(move || {
        let first = letters.next()?;
        let (from, kind) = (first.1.0, of(first));
        while letters.next_if(|next| of(*next) == kind).is_some() {}
        let end = letters.peek().map_or(text.len(), |(_, (at, _))| *at);
        Some((&text[from..end], kind))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_places() {
        let mut names = Names::default();
        assert_eq!(names.get("one"), "one");
        assert_eq!(names.get("One"), "One_2");
        assert_eq!(names.get("a b"), "a_b");
        assert_eq!(names.get("a\"b"), "a_b_2");
        assert_eq!(names.get("a-b"), "a-b");
        assert_eq!(names.get("a b"), "a_b");
        assert_eq!(names.get("1"), "1");
        assert_eq!(names.get(""), "_");
        assert_eq!(names.get(&"x".repeat(50)).len(), 40);
        assert_eq!(["one", "a b", "one"].map(|name| names.place(&name.into())), [Some(0), Some(1), None]);
    }

    #[test]
    fn from_right_to_left() {
        let show = |text, is_backward| {
            let ways = ways(text, is_backward);
            ways.map(|ways| ways.into_iter().map(|way| if way { '<' } else { '>' }).collect::<String>())
        };
        assert_eq!(show("abc 1", false), None);
        assert_eq!(show("a אב ג.", false).unwrap(), ">><<<<>");
        assert_eq!(show("a אב ג.", true).unwrap(), "><<<<<<");
        assert_eq!(show("1.", true).unwrap(), "<<");
        let all: Vec<_> = pieces("a \u{f041}א", false).collect();
        assert_eq!(all, [("a ", (false, false)), ("\u{f041}", (true, false)), ("א", (false, true))]);
    }
}
