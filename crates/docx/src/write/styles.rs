//! The style sheet: styles as styles, under the names that Word has for them, and what text has to say beside them.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use docmeleon_core::{Budget, Error, How, What};
use docmeleon_packing::xml::escape;
use docmeleon_text::{CharProps, Document, Item, ParaProps, StyleId, StyleKind, TabStop};
use docmeleon_word::Lost;
use docmeleon_word::write::paras::to_say;

use super::HEAD;
use super::properties::{Said, chars, paras, put};
use super::{MAIN, lists};
use crate::names::NO_STYLE;
use crate::read::styles::{file_name, toggle};

/// Names of Word's own styles; others are said to be somebody's.
const OF_WORD: [&str; 36] = [
    "Normal",
    "Title",
    "Subtitle",
    "Quote",
    "Intense Quote",
    "Strong",
    "Emphasis",
    "Hyperlink",
    "FollowedHyperlink",
    "Body Text",
    "Body Text Indent",
    "Block Text",
    "List",
    "List Bullet",
    "List Number",
    "List Continue",
    "List Paragraph",
    "Plain Text",
    "No Spacing",
    "Date",
    "Salutation",
    "Signature",
    "Closing",
    "header",
    "footer",
    "caption",
    "page number",
    "line number",
    "footnote text",
    "footnote reference",
    "endnote text",
    "endnote reference",
    "table of figures",
    "annotation text",
    "envelope address",
    "macro",
];

/// The styles of a document.
#[derive(Debug, Default)]
pub(super) struct Styles {
    /// The name in the file by which text has it, and the one that people see.
    names: Vec<(String, String)>,
    kinds: Vec<StyleKind>,
    /// What each comes to in the document with those it is based on, without what is said of all text.
    full: Vec<(CharProps, ParaProps)>,
    /// How paragraphs stand in the document that have no style.
    pub(super) none: ParaProps,
    /// How paragraphs of each stand in the file, and the same if no list said anything of them.
    there: Vec<ParaProps>,
    bare: Vec<ParaProps>,
    /// How those without a style stand there.
    there_none: ParaProps,
    /// The list and level that paragraphs of each are items of, and whether the level says so too.
    items: Vec<Option<(Item, bool)>>,
    /// The style that paragraphs have in Word which name none.
    normal: Option<StyleId>,
    /// What text has to say in a paragraph style and a character style, where Word makes something else of the two.
    unsaid: HashMap<(Option<StyleId>, Option<StyleId>), Rc<CharProps>>,
    /// What is said there of all paragraphs.
    says: ParaProps,
    /// The styles as the file has them.
    text: String,
    /// Some text has no style, and says so by the name of an empty one.
    pub(super) has_none: bool,
    /// Words are parted somewhere.
    pub(super) is_hyphenated: bool,
}

/// No list, for what is said without one.
const NO_LEVEL: &ParaProps = &ParaProps {
    alignment: None,
    left: None,
    right: None,
    first_line: None,
    above: None,
    below: None,
    none_between_same: None,
    line_spacing: None,
    tabs: None,
    keep_together: None,
    keep_with_next: None,
    page_break_before: None,
    widow_control: None,
    outline_level: None,
    right_to_left: None,
    borders: None,
    background: None,
    hyphenation: None,
};

impl Styles {
    pub(super) fn new(
        document: &Document,
        numbers: &mut lists::Numbers,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<Styles, Error> {
        let mut styles = Styles { full: document.styles_in_full(budget)?, ..Styles::default() };
        budget.memory(document.styles.len().saturating_mul(4 * size_of::<ParaProps>()))?;
        styles.name(document, lost);
        styles.kinds = document.styles.iter().map(|style| style.kind).collect();
        let is_named = |i: &usize, name: &str| {
            styles.kinds[*i] == StyleKind::Paragraph && styles.names[*i].1.eq_ignore_ascii_case(name)
        };
        styles.normal = (0..styles.kinds.len()).find(|i| is_named(i, "normal")).map(|i| StyleId(i as u32));

        // Word keeps single lines of a paragraph together unless it is told not to.
        let widows = ParaProps { widow_control: Some(true), ..ParaProps::default() };
        styles.none = document.default_paras.over(&widows);
        let (says, there) = to_say(&document.default_paras, &widows, &widows, NO_LEVEL);
        styles.there_none = there;
        styles.hyphenates(&says);
        styles.says = says;
        styles.all(document, numbers, lost, budget)?;
        Ok(styles)
    }

    /// Finds names for the styles, none of which is there twice.
    fn name(&mut self, document: &Document, lost: &mut Lost) {
        let mut taken: HashSet<String> = HashSet::new();
        let mut ids: HashSet<String> = HashSet::from([NO_STYLE.to_lowercase()]);
        // The numbers that were tried last, so that many of the same name do not take long.
        let mut last: HashMap<String, usize> = HashMap::new();
        let mut free = |name: &str, between: &str, taken: &mut HashSet<String>| {
            // Capitals make a difference in names, but not in those that Word has itself.
            let same = |name: &str| {
                let small = name.to_lowercase();
                if between.is_empty() || is_of_word(&small) { small } else { name.to_owned() }
            };
            let mut new = name.to_owned();
            while !taken.insert(same(&new)) {
                let n = last.entry(same(name) + between).or_insert(1);
                *n += 1;
                new = format!("{name}{between}{n}");
            }
            new
        };
        for (i, style) in document.styles.iter().enumerate() {
            let mut name = file_name(style.name.trim());
            if name.is_empty() {
                name = format!("Style {}", i + 1);
            }
            let new = free(&name, " ", &mut taken);
            if new != file_name(&style.name) {
                lost.push((What::Style, How::Approximated));
            }
            let letters: String = new.chars().filter(char::is_ascii_alphanumeric).collect();
            // As Word has them: "Heading1".
            let mut letters = if letters.is_empty() { format!("Style{}", i + 1) } else { letters };
            if let Some(first) = letters.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            self.names.push((free(&letters, "", &mut ids), new));
        }
    }

    fn hyphenates(&mut self, says: &ParaProps) {
        self.is_hyphenated |= says.hyphenation == Some(true);
    }

    fn all(
        &mut self,
        document: &Document,
        numbers: &mut lists::Numbers,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        let count = document.styles.len();
        self.there = vec![ParaProps::default(); count];
        self.bare = vec![ParaProps::default(); count];
        self.items = vec![None; count];
        let mut texts = vec![String::new(); count];
        let mut is_seen = vec![false; count];
        let is_there = |id: StyleId| document.style(id).is_some();
        for start in 0..count {
            // Down to a style that is done or is based on none, and back.
            let mut path = Vec::new();
            let mut next = Some(start);
            while let Some(at) = next.filter(|&at| !is_seen[at]) {
                is_seen[at] = true;
                path.push(at);
                let base = document.styles[at].based_on.filter(|&id| is_there(id));
                next = base.map(|id| id.0 as usize);
            }
            // A circle ends where it closes.
            let mut base = next.filter(|at| !path.contains(at));
            while let Some(at) = path.pop() {
                let style = &document.styles[at];
                let own_base = style.based_on.map(|id| id.0 as usize);
                let is_good = base.is_some_and(|base| self.kinds[base] == style.kind);
                if own_base.is_some() && !is_good {
                    lost.push((What::Style, How::Approximated));
                }
                texts[at] = self.style(document, at, base.filter(|_| is_good), numbers, lost);
                budget.memory(texts[at].len())?;
                base = Some(at);
            }
        }
        texts.iter().for_each(|text| self.text.push_str(text));
        Ok(())
    }

    fn style(
        &mut self,
        document: &Document,
        at: usize,
        base: Option<usize>,
        numbers: &mut lists::Numbers,
        lost: &mut Lost,
    ) -> String {
        let style = &document.styles[at];
        let is_paragraph = style.kind == StyleKind::Paragraph;
        let (id, name) = &self.names[at];
        let is_normal = self.normal == Some(StyleId(at as u32));
        let mut out = format!("<w:style w:type=\"{}\"", if is_paragraph { "paragraph" } else { "character" });
        if is_normal {
            out.push_str(" w:default=\"1\"");
        } else if !is_of_word(name) {
            out.push_str(" w:customStyle=\"1\"");
        }
        put!(out, " w:styleId=\"{id}\"><w:name w:val=\"");
        escape(name, &mut out);
        out.push_str("\"/>");
        if let Some(base) = base {
            put!(out, "<w:basedOn w:val=\"{}\"/>", self.names[base].0);
        }
        let next = style.next.map(|next| next.0 as usize).filter(|_| is_paragraph);
        if let Some(next) = next {
            match self.kinds.get(next) {
                Some(StyleKind::Paragraph) => put!(out, "<w:next w:val=\"{}\"/>", self.names[next].0),
                _ => lost.push((What::Style, How::Approximated)),
            }
        }
        out.push_str("<w:qFormat/>");
        if is_paragraph {
            let nothing = ParaProps::default();
            // Of a style that is based on none also what is said of all text holds.
            let below = base.map_or(&nothing, |base| &self.full[base].1).over(&self.none);
            let there = base.map_or(&self.there_none, |base| &self.there[base]);
            let bare = base.map_or(&self.there_none, |base| &self.bare[base]);
            let item = style.item.and_then(|item| Some((item, numbers.link(item, id)?)));
            let level = item.and_then(|(item, _)| numbers.level(item)).unwrap_or(NO_LEVEL);
            let (says, then) = to_say(&style.paras, &below, there, level);
            let item_there = item.map(|(item, _)| (numbers.first(item.list), usize::from(item.level)));
            let bare = says.over(bare);
            let tabs: Vec<_> = level.tabs.iter().chain(&there.tabs).flatten().copied().collect();
            let mut own = String::new();
            paras(&mut own, Said { style: None, item: item_there, tabs: &tabs }, &says, lost);
            if !own.is_empty() {
                put!(out, "<w:pPr>{own}</w:pPr>");
            }
            self.hyphenates(&says);
            (self.there[at], self.bare[at]) = (then, bare);
            self.items[at] = item.or(base.and_then(|base| self.items[base]));
        }
        let mut own = String::new();
        chars(&mut own, None, &style.chars, false, lost);
        if !own.is_empty() {
            put!(out, "<w:rPr>{own}</w:rPr>");
        }
        if style.own.iter().any(|own| own.format != crate::NAME) {
            lost.push((What::Own, How::Dropped));
        }
        out.push_str("</w:style>");
        out
    }

    /// The part with all of it.
    pub(super) fn part(&self, document: &Document, lost: &mut Lost) -> String {
        let mut out = format!("{HEAD}<w:styles {MAIN}><w:docDefaults><w:rPrDefault><w:rPr>");
        chars(&mut out, None, &document.default_chars, false, lost);
        out.push_str("</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>");
        let mut says = self.says.clone();
        // If words are parted somewhere that is said for the whole file, and here that it does not hold for all of it.
        if says.hyphenation != Some(true) {
            says.hyphenation = self.is_hyphenated.then_some(false);
        }
        paras(&mut out, Said::default(), &says, lost);
        out.push_str("</w:pPr></w:pPrDefault></w:docDefaults>");
        self.without_name(&mut out);
        out.push_str(&self.text);
        out.push_str("</w:styles>");
        out
    }

    /// The empty style of text that has none. It is what Word calls Normal if no other one is.
    fn without_name(&self, out: &mut String) {
        if self.normal.is_none() {
            put!(
                out,
                "<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"{NO_STYLE}\"><w:name w:val=\"Normal\"/>\
                 <w:qFormat/></w:style>"
            );
        } else if self.has_none {
            put!(
                out,
                "<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"{NO_STYLE}\">\
                 <w:name w:val=\"Without Style\"/></w:style>"
            );
        }
    }

    // What text says.

    /// A style if it is one of this kind.
    pub(super) fn known(&self, id: Option<StyleId>, kind: StyleKind) -> Option<StyleId> {
        id.filter(|id| self.kinds.get(id.0 as usize) == Some(&kind))
    }

    /// The name by which text has a style.
    pub(super) fn id(&self, style: StyleId) -> &str {
        self.names.get(style.0 as usize).map_or(NO_STYLE, |(id, _)| id)
    }

    /// The same of the style of a paragraph; none if it needs not be said.
    pub(super) fn id_of_paragraph(&mut self, style: Option<StyleId>) -> Option<&str> {
        self.has_none |= style.is_none();
        (style != self.normal).then(|| style.map_or(NO_STYLE, |style| self.id(style)))
    }

    /// What paragraphs of a style are items of, and whether the level of the list belongs to that style.
    pub(super) fn item(&self, style: Option<StyleId>) -> Option<(Item, bool)> {
        *style.and_then(|id| self.items.get(id.0 as usize))?
    }

    /// What characters come to in the document, but for what is said of all text.
    pub(super) fn chars_at(
        &self,
        own: &CharProps,
        style: Option<StyleId>,
        paragraph: Option<StyleId>,
    ) -> CharProps {
        let of = |id: Option<StyleId>| Some(&self.full.get(id?.0 as usize)?.0);
        [of(style), of(paragraph)].into_iter().flatten().fold(own.clone(), |props, below| props.over(below))
    }

    /// How a paragraph stands in the document that says `own`.
    pub(super) fn paras_at(&self, own: &ParaProps, style: Option<StyleId>) -> ParaProps {
        let below = style.and_then(|id| self.full.get(id.0 as usize)).map(|full| own.over(&full.1));
        below.as_ref().unwrap_or(own).over(&self.none)
    }

    /// What a paragraph says that says `own` in the document, with the tab stops that are there without a word. `level` is what the
    /// level says that it names itself; `is_out` if it says that it is in no list, though its style is.
    pub(super) fn paragraph(
        &mut self,
        own: &ParaProps,
        style: Option<StyleId>,
        level: Option<&ParaProps>,
        is_out: bool,
    ) -> (ParaProps, Vec<TabStop>) {
        let at = style.map(|id| id.0 as usize);
        let below = at.map(|at| self.full[at].1.over(&self.none));
        let there = at.map_or(&self.there_none, |at| &self.there[at]);
        let level = level.unwrap_or(NO_LEVEL);
        let without;
        let there = match at.filter(|_| is_out) {
            Some(at) => {
                // Its lines start where they would if the style were in no list.
                let ParaProps { left, right, first_line, .. } = self.bare[at];
                let [left, right, first_line] =
                    [left, right, first_line].map(|n| Some(n.unwrap_or_default()));
                without = ParaProps { left, right, first_line, ..there.clone() };
                &without
            }
            None => there,
        };
        let (says, _) = to_say(own, below.as_ref().unwrap_or(&self.none), there, level);
        let tabs = if says.tabs.is_some() {
            let of_level = level.tabs.iter().flatten();
            of_level.chain(there.tabs.iter().flatten()).copied().collect()
        } else {
            Vec::new()
        };
        self.hyphenates(&says);
        (says, tabs)
    }

    /// What text has to say beside what it says in the document, to look the same in Word: a property that both its styles have is
    /// off there.
    pub(super) fn unsaid(
        &mut self,
        style: Option<StyleId>,
        paragraph: Option<StyleId>,
        all: &CharProps,
        budget: &mut Budget,
    ) -> Result<Rc<CharProps>, Error> {
        if let Some(known) = self.unsaid.get(&(paragraph, style)) {
            return Ok(known.clone());
        }
        budget.memory(2 * size_of::<CharProps>())?;
        let nothing = CharProps::default();
        let of = |id: Option<StyleId>| id.and_then(|id| self.full.get(id.0 as usize)).map(|full| &full.0);
        let (above, under) = (of(style).unwrap_or(&nothing), of(paragraph).unwrap_or(&nothing));
        let have = above.over(under);
        let mut there = have.clone();
        toggle(&mut there, above, under, all);
        let unsaid = Rc::new(have.without(&there));
        self.unsaid.insert((paragraph, style), unsaid.clone());
        Ok(unsaid)
    }
}

fn is_of_word(name: &str) -> bool {
    let is_numbered =
        |start: &str| name.strip_prefix(start).is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']));
    OF_WORD.iter().any(|own| own.eq_ignore_ascii_case(name))
        || ["heading ", "toc ", "index "].into_iter().any(is_numbered)
}
