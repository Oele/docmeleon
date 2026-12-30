//! Styles: those that all of the document has, and those that belong to the text of one part.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    CharProps, NoteKind, NoteNumbers, NumbersAgain, ParaProps, Style, StyleId, StyleKind, TabKind, TabStop,
};

use super::props::{Said, chars, is_kerned, kerning, margins, paras};
use super::tags::Tags;
use super::{Of, Writer, raise_at};
use crate::read::{USUAL, number_name};

/// How the names of automatic styles start, before their number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Paragraph,
    Text,
    Section,
    Table,
    Column,
    Row,
    Cell,
    Graphic,
    Layout,
}

const STARTS: [&str; 9] = ["P", "T", "Sect", "Table", "Column", "Row", "Cell", "fr", "Layout"];

/// The automatic styles of a part. Two that say the same are one.
#[derive(Default)]
pub(super) struct Auto {
    out: String,
    names: HashMap<(Kind, String), Rc<str>>,
    counts: [usize; 9],
}

impl Auto {
    pub(super) fn finish(self) -> String {
        self.out
    }
}

/// The start of the element of a style, for things of a family.
pub(super) fn style_for(family: &str) -> Tags {
    let mut style = Tags::default();
    style.start("style:style").say("style:family", family);
    style
}

impl Writer<'_> {
    /// The name of the automatic style that says this. Its element is there but for its name.
    pub(super) fn auto(&mut self, kind: Kind, style: Tags) -> Result<Rc<str>, Error> {
        let text = style.finish();
        self.budget.work(text.len())?;
        let auto = &mut self.autos[usize::from(self.part == Of::Pages)];
        let key = (kind, text);
        if let Some(name) = auto.names.get(&key) {
            return Ok(name.clone());
        }
        self.budget.memory(key.1.len() * 2 + 100)?;
        let count = &mut auto.counts[kind as usize];
        *count += 1;
        let name: Rc<str> = format!("{}{count}", STARTS[kind as usize]).into();
        let (element, rest) = key.1.split_at(key.1.find([' ', '/', '>']).unwrap_or(0));
        for piece in [element, " style:name=\"", &name, "\"", rest, "\n"] {
            auto.out.push_str(piece);
        }
        auto.names.insert(key, name.clone());
        Ok(name)
    }

    /// Finds a name for each style, by the rules that names in XML have. What it is called is said beside it.
    pub(super) fn name_styles(&mut self) -> Result<(), Error> {
        let mut used: HashSet<(StyleKind, String)> = HashSet::new();
        for style in &self.document.styles {
            self.budget.memory(style.name.len().saturating_mul(4) + 100)?;
            let base = name_in_file(&style.name);
            let mut name = base.clone();
            let mut n = 1;
            while is_like_auto(&name) || used.contains(&(style.kind, name.clone())) {
                self.budget.work(1)?;
                n += 1;
                name = format!("{base}_{n}_");
            }
            used.insert((style.kind, name.clone()));
            if style.kind == StyleKind::Paragraph {
                self.has_usual |= name == USUAL && !(style.chars.is_empty() && style.paras.is_empty());
            }
            self.names.push(name);
        }
        Ok(())
    }

    /// A name for a style for characters that the document has not.
    pub(super) fn new_name(&self, start: &str) -> String {
        let mut names = (1..).map(|n| format!("{start}{n}"));
        names.find(|name| !self.names.contains(name)).unwrap_or_default()
    }

    /// The name in the file of a style of a kind.
    pub(super) fn name_of(&self, id: Option<StyleId>, kind: StyleKind) -> Option<&str> {
        let id = id.filter(|id| self.document.style(*id).is_some_and(|style| style.kind == kind))?;
        self.names.get(id.0 as usize).map(String::as_str)
    }

    /// The common styles, with those of `lists`.
    pub(super) fn common_styles(&mut self, lists: &str) -> Result<String, Error> {
        let document = self.document;
        let mut out = Tags::default();
        out.start("style:default-style").say("style:family", "paragraph");
        let defaults = &document.default_paras;
        let (left, right) = margins(defaults);
        let said = Said {
            left: (defaults.left.is_some() || left != Length::ZERO).then_some(left),
            right: (defaults.right.is_some() || right != Length::ZERO).then_some(right),
            tab_distance: document.default_tab,
            tabs_from: if self.layout.has_tabs_from_indent { left } else { Length::ZERO },
            // Not all programs that read this know that nothing is said of these.
            paras: defaults.clone(),
            ..Said::default()
        };
        let said = self.placeable(said);
        paras(&mut out, &said);
        let mut look = document.default_chars.clone();
        look.size = self.plain_chars.size;
        look.kerning = look.kerning.and(kerning(is_kerned(&self.plain_chars)));
        self.tell_fonts(&look);
        let mut said = Tags::default();
        chars(&mut said, &look, raise_at(&self.plain_chars), defaults.hyphenation);
        out.raw(&said.finish()).end().line();
        for (i, style) in document.styles.iter().enumerate() {
            self.budget.work(1)?;
            self.common_style(StyleId(i as u32), style, &mut out)?;
            self.budget.memory(300)?;
        }
        out.raw(lists);
        Ok(out.finish())
    }

    /// The tab stops of the whole document. LibreOffice does not look for them in the default style, so that all styles that are
    /// based on none say them too.
    pub(super) fn tabs_for_all(&self) -> Option<Vec<TabStop>> {
        let tabs = self.document.default_paras.tabs.iter().flatten();
        let tabs: Vec<_> = tabs.filter(|tab| tab.kind != TabKind::Bar).cloned().collect();
        (!tabs.is_empty()).then_some(tabs)
    }

    /// The usual style, if the document has none of that name. It says nothing that the default style does not say, and by what comes
    /// after it the reader knows that it is not the document's.
    pub(super) fn usual_style(&self) -> String {
        let mut out = Tags::default();
        let mut styles = self.document.styles.iter().zip(&self.names);
        if !styles.any(|(style, name)| style.kind == StyleKind::Paragraph && name == USUAL) {
            out.start("style:style").say("style:name", USUAL).say("style:family", "paragraph");
            out.say("style:next-style-name", USUAL);
            let from_indent = self.layout.has_tabs_from_indent;
            paras(
                &mut out,
                &Said {
                    tabs_from: if from_indent {
                        margins(&self.document.default_paras).0
                    } else {
                        Length::ZERO
                    },
                    paras: ParaProps { tabs: self.tabs_for_all(), ..ParaProps::default() },
                    ..Said::default()
                },
            );
            out.end().line();
        }
        out.finish()
    }

    /// What is said of notes: how they are counted, and how their numbers look. To be asked when all text is written.
    pub(super) fn note_styles(&mut self) -> String {
        let document = self.document;
        let mut out = Tags::default();
        for (kind, numbers, name) in [
            (NoteKind::Footnote, &document.footnotes, "Footnote"),
            (NoteKind::Endnote, &document.endnotes, "Endnote"),
        ] {
            let looks = std::mem::take(&mut self.note_looks[usize::from(kind == NoteKind::Endnote)]);
            // LibreOffice does not look at the names of styles that are said below, but at styles of its own.
            let [anchor, symbol] = ["anchor", "Symbol"].map(|what| format!("{name} {what}"));
            let start = |name: &str, out: &mut Tags| {
                let in_file = name_in_file(name);
                let is_free = !self.names.contains(&in_file);
                if is_free {
                    out.start("style:style").say("style:name", &in_file).say("style:display-name", name);
                    out.say("style:family", "text");
                }
                (is_free, in_file)
            };
            if looks.has_low && start(&anchor, &mut out).0 {
                // It is raised where nothing is said of it.
                out.end().line();
            }
            let mut in_note = None;
            if let Some(look) = looks.in_note.filter(|look| look.style.is_some() || !look.all.is_empty()) {
                let (is_free, name) = start(&symbol, &mut out);
                if is_free {
                    chars(&mut out, &look.all, look.raise, None);
                    out.end().line();
                }
                let of_document =
                    self.name_of(look.style, StyleKind::Character).filter(|_| look.own.is_empty());
                in_note = of_document.map(str::to_owned).or(is_free.then_some(name));
                if in_note.is_none() {
                    self.lose(What::CharacterFormat, How::Dropped);
                }
            }
            self.note_numbers(kind, numbers, in_note.as_deref(), &mut out);
        }
        out.finish()
    }

    fn common_style(&mut self, id: StyleId, style: &Style, out: &mut Tags) -> Result<(), Error> {
        let name = self.names[id.0 as usize].clone();
        // One that is based on itself in the end is based on none here, and says all that it comes to.
        let base = style.based_on.filter(|base| !self.is_below(id, *base));
        let is_circle = base != style.based_on;
        let base = base.filter(|base| self.document.style(*base).is_some_and(|base| base.kind == style.kind));
        out.start("style:style").say("style:name", &name);
        if name != style.name {
            out.say("style:display-name", &style.name);
        }
        let is_text = style.kind == StyleKind::Character;
        out.say("style:family", if is_text { "text" } else { "paragraph" });
        if let Some(base) = self.name_of(base, style.kind) {
            out.say("style:parent-style-name", base);
        }
        let full = self.full[id.0 as usize].clone();
        let (own_chars, own_paras) = if is_circle || (base.is_none() && style.based_on.is_some()) {
            (&full.0, &full.1)
        } else {
            (&style.chars, &style.paras)
        };
        let mut look = own_chars.clone();
        self.tell_fonts(&look);
        let raised = if is_text {
            self.raise_of(Some(id))
        } else {
            Some(raise_at(&self.chars_at(&look, None, Some(id))))
        };
        let below = match self.chars_of(base).is_some() {
            true if is_text => self.raise_of(base),
            true => Some(raise_at(&self.chars_at(&Default::default(), None, base))),
            false if is_text => None,
            false => Some(raise_at(&self.plain_chars)),
        };
        if raised != below || look.position.is_some() {
            // The same height is another part of another size.
            look.position = full.0.position.or(self.plain_chars.position.filter(|_| !is_text));
        }
        let (is_closer, below) = if is_text {
            (self.is_kerned_by(Some(id)), self.is_kerned_by(base))
        } else {
            let in_style = |style| Some(is_kerned(&self.chars_at(&CharProps::default(), None, style)));
            (in_style(Some(id)), in_style(base))
        };
        if is_closer != below || look.kerning.is_some() {
            look.kerning = is_closer.and_then(kerning);
        }
        if is_text {
            if !style.paras.is_empty() || style.item.is_some() {
                self.lose(What::Style, How::Approximated);
            }
            chars(out, &look, raised.unwrap_or_default(), None);
            out.end().line();
            return Ok(());
        }
        if let Some(next) = self.name_of(style.next, style.kind) {
            out.say("style:next-style-name", next);
        }
        if let Some(level) = own_paras.outline_level {
            let level = if level == 0 { String::new() } else { level.min(10).to_string() };
            out.say("style:default-outline-level", &level);
        }
        if let Some(item) = style.item {
            if let Some(list) = self.list_name(item) {
                let level = (item.level + 1).to_string();
                out.say("style:list-level", &level).say("style:list-style-name", list);
            } else {
                self.lose(What::List, How::Dropped);
            }
        }
        let at = self.paras_at(own_paras, Some(id));
        let below = self.paras_at(&ParaProps::default(), base);
        let mut said = self.said(own_paras, &at, &below);
        if base.is_none() && said.paras.tabs.is_none() {
            said.paras.tabs = self.tabs_for_all();
        }
        paras(out, &said);
        chars(out, &look, raised.unwrap_or_default(), own_paras.hyphenation);
        out.end().line();
        Ok(())
    }

    /// Whether a style is among those that another one is based on.
    fn is_below(&mut self, id: StyleId, of: StyleId) -> bool {
        let mut next = Some(of);
        for _ in 0..self.document.styles.len() {
            match next {
                Some(at) if at == id => return true,
                Some(at) => next = self.document.style(at).and_then(|style| style.based_on),
                None => return false,
            }
        }
        // It comes to a circle that it is not in itself.
        false
    }

    /// What a paragraph has to say itself that says `own` and comes to `at`, where its style comes to `below`.
    pub(super) fn said(&mut self, own: &ParaProps, at: &ParaProps, below: &ParaProps) -> Said {
        let ((left, right), (left_below, right_below)) = (margins(at), margins(below));
        let mut paras = own.clone();
        let mut tabs_from = Length::ZERO;
        if self.layout.has_tabs_from_indent {
            tabs_from = left;
            if left != left_below && paras.tabs.is_none() {
                // Those of the style would come along with the margin.
                paras.tabs = at.tabs.clone().filter(|tabs| !tabs.is_empty());
            }
        }
        if paras.above.is_some() || paras.below.is_some() || paras.none_between_same.is_some() {
            // These are one property to LibreOffice: what is not said here is nothing there, whatever the style has.
            paras.above = at.above;
            paras.below = at.below;
            paras.none_between_same = at.none_between_same;
        }
        let said = Said {
            paras,
            tabs_from,
            left: (own.left.is_some() || left != left_below).then_some(left),
            right: (own.right.is_some() || right != right_below).then_some(right),
            ..Said::default()
        };
        self.placeable(said)
    }

    /// Takes out what there is no place for.
    fn placeable(&mut self, mut said: Said) -> Said {
        if let Some(tabs) = &mut said.paras.tabs {
            let count = tabs.len();
            tabs.retain(|tab| tab.kind != TabKind::Bar);
            if tabs.len() < count {
                self.lose(What::ParagraphFormat, How::Dropped);
            }
        }
        if said.paras.borders.is_some_and(|borders| borders.between.is_some()) {
            // Each has its own lines then, which is about the same.
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        said
    }

    fn note_numbers(&mut self, kind: NoteKind, numbers: &NoteNumbers, look: Option<&str>, out: &mut Tags) {
        out.start("text:notes-configuration");
        out.say("text:note-class", if kind == NoteKind::Endnote { "endnote" } else { "footnote" });
        if let Some(look) = look {
            out.say("text:citation-style-name", look);
        }
        let has_some = self.document.notes.iter().any(|note| note.kind == kind && note.mark.is_none());
        let name = number_name(numbers.kind);
        if has_some && (name.is_none() || numbers.start == 0) {
            self.lose(What::Note, How::Approximated);
        }
        out.say("style:num-format", name.unwrap_or("1"));
        if is_letter(name) {
            out.say("style:num-letter-sync", "true");
        }
        // One less than the first number, which is how the programs take it.
        out.say("text:start-value", &numbers.start.saturating_sub(1).to_string());
        if kind == NoteKind::Footnote {
            out.say("text:footnotes-position", "page");
        }
        out.say(
            "text:start-numbering-at",
            match numbers.again {
                NumbersAgain::Never => "document",
                NumbersAgain::Section => "chapter",
                NumbersAgain::Page => "page",
            },
        );
        out.end().line();
    }

    // Fonts.

    /// Notes which font letters have.
    pub(super) fn tell_fonts(&mut self, look: &docmeleon_text::CharProps) {
        if let Some(font) = &look.font {
            self.font(font, false);
        }
    }

    pub(super) fn font(&mut self, font: &Arc<str>, has_signs: bool) {
        match self.font_kinds.get_mut(&**font) {
            Some(known) => *known |= has_signs,
            None => {
                let name: Rc<str> = (**font).into();
                self.fonts.push(name.clone());
                self.font_kinds.insert(name, has_signs);
            }
        }
    }

    pub(super) fn fonts(&self) -> String {
        let mut out = Tags::default();
        out.start("office:font-face-decls").line();
        let known = self.document.known_fonts();
        for font in &self.fonts {
            out.start("style:font-face").say("style:name", font);
            // Marks around it, as in a list of fonts with commas between them.
            let is_plain = font.chars().all(|c| c.is_ascii_alphabetic() || c == '-') && !font.is_empty();
            let mark = if font.contains('\'') { '"' } else { '\'' };
            out.say(
                "svg:font-family",
                &if is_plain { font.to_string() } else { format!("{mark}{font}{mark}") },
            );
            let known = known.get(font);
            if let Some(family) = known.family.to_word() {
                out.say("style:font-family-generic", family);
            }
            if let Some(is_fixed) = known.is_fixed {
                out.say("style:font-pitch", if is_fixed { "fixed" } else { "variable" });
            }
            if self.font_kinds.get(font).is_some_and(|has_signs| *has_signs) {
                out.say("style:font-charset", "x-symbol");
            }
            out.end().line();
        }
        out.end().line();
        out.finish()
    }
}

/// Whether numbers are letters, which go on with aa, bb.
pub(super) fn is_letter(name: Option<&str>) -> bool {
    matches!(name, Some("a" | "A"))
}

/// A name as XML has them: letters and digits, with the numbers of all other signs between lines.
pub(super) fn name_in_file(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_alphabetic() || (i > 0 && (c.is_ascii_digit() || matches!(c, '-' | '.'))) {
            out.push(c);
        } else {
            out.push_str(&format!("_{:x}_", c as u32));
        }
    }
    if out.is_empty() { "Style".to_owned() } else { out }
}

/// Whether an automatic style could have this name.
fn is_like_auto(name: &str) -> bool {
    let letters = name.trim_end_matches(|c: char| c.is_ascii_digit());
    letters.len() < name.len() && STARTS.contains(&letters)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for (name, expected) in [
            ("Heading 1", "Heading_20_1"),
            ("7 a", "_37__20_a"),
            ("ü:_", "_fc__3a__5f_"),
            ("", "Style"),
            ("a-b.c", "a-b.c"),
        ] {
            assert_eq!(name_in_file(name), expected);
        }
        assert!(is_like_auto("P1") && is_like_auto("Table12"));
        assert!(!is_like_auto("P") && !is_like_auto("Px1") && !is_like_auto("p1"));
    }
}
