//! The style sheet: styles as styles, under the names that Word has for them, and what text has to say beside them.

use std::collections::{HashMap, HashSet};

use docmeleon_core::{Budget, Error, How, What};
use docmeleon_packing::xml::escape;
use docmeleon_text::{Document, ParaProps, Style, StyleId, StyleKind};
use docmeleon_word::Lost;
use docmeleon_word::write::lists::Numbers;
use docmeleon_word::write::paras::to_say;
use docmeleon_word::write::styles::{NO_LEVEL, Standing, in_order, usual_paras};

use super::HEAD;
use super::MAIN;
use super::properties::{Said, chars, paras, put};
use crate::names::NO_STYLE;
use crate::read::styles::file_name;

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

/// Word opens no file with more styles than 4079. One may be that of text without a style.
const MOST: usize = 4078;
/// And their names have at most 253 letters, of which some are for a number behind it.
const LONGEST: usize = 240;

/// The styles of a document.
#[derive(Debug, Default)]
pub(super) struct Styles {
    /// The name in the file by which text has it, and the one that people see.
    names: Vec<(String, String)>,
    kinds: Vec<StyleKind>,
    pub(super) standing: Standing,
    /// The style that paragraphs have in Word which name none.
    normal: Option<StyleId>,
    /// What is said there of all paragraphs.
    says: ParaProps,
    /// The styles as the file has them.
    text: String,
    /// Some text has no style, and says so by the name of an empty one.
    pub(super) has_none: bool,
}

impl Styles {
    pub(super) fn new(
        document: &Document,
        numbers: &mut Numbers,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<Styles, Error> {
        let mut styles = Styles { standing: Standing::new(document, budget)?, ..Styles::default() };
        styles.name(document, lost);
        styles.kinds = document.styles.iter().take(MOST).map(|style| style.kind).collect();
        let is_named = |i: &usize, name: &str| {
            styles.kinds[*i] == StyleKind::Paragraph && styles.names[*i].1.eq_ignore_ascii_case(name)
        };
        styles.normal = (0..styles.kinds.len()).find(|i| is_named(i, "normal")).map(|i| StyleId(i as u32));

        let (standing, usual) = (&mut styles.standing, usual_paras());
        let (says, there) = to_say(&document.default_paras, &usual, &usual, NO_LEVEL);
        standing.hyphenates(&says);
        // Also of a style that is based on none holds what is said of all text.
        standing.root = (standing.none.clone(), there.clone());
        standing.there_none = there;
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
        // This name is that of the style that paragraphs have, also if no other one of the document has it.
        const NORMAL: &str = "normal";
        let is_normal = |style: &Style| style.name.trim().eq_ignore_ascii_case(NORMAL);
        let normal = document
            .styles
            .iter()
            .take(MOST)
            .position(|style| style.kind == StyleKind::Paragraph && is_normal(style));
        for (i, style) in document.styles.iter().take(MOST).enumerate() {
            if normal == Some(i) {
                taken.remove(NORMAL);
            } else if is_normal(style) {
                taken.insert(NORMAL.to_owned());
            }
            let mut room = LONGEST;
            let mut has_room = |c: &char| {
                room = room.saturating_sub(c.len_utf16());
                room > 0
            };
            let mut name: String = file_name(style.name.trim()).chars().take_while(|c| has_room(c)).collect();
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

    fn all(
        &mut self,
        document: &Document,
        numbers: &mut Numbers,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        let mut texts = vec![String::new(); document.styles.len()];
        for (at, base) in in_order(document) {
            let style = &document.styles[at];
            if at >= MOST {
                lost.push((What::Style, How::Dropped));
                continue;
            }
            let good_base = base.filter(|base| self.kinds.get(*base) == Some(&style.kind));
            if style.based_on.is_some() && good_base.is_none() {
                lost.push((What::Style, How::Approximated));
            }
            texts[at] = self.style(document, at, good_base, numbers, lost);
            budget.memory(texts[at].len())?;
        }
        texts.iter().for_each(|text| self.text.push_str(text));
        Ok(())
    }

    fn style(
        &mut self,
        document: &Document,
        at: usize,
        base: Option<usize>,
        numbers: &mut Numbers,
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
            let item =
                style.item.and_then(|item| Some((item, numbers.link(document, item, StyleId(at as u32))?)));
            let level = item.and_then(|(item, _)| numbers.level(item));
            let (says, tabs) = self.standing.style(at, base, &style.paras, item, level);
            let item_there = item.map(|(item, _)| (numbers.first(item.list), usize::from(item.level)));
            let mut own = String::new();
            paras(&mut own, Said { style: None, item: item_there, tabs: &tabs }, &says, lost);
            if !own.is_empty() {
                put!(out, "<w:pPr>{own}</w:pPr>");
            }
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
            says.hyphenation = self.standing.is_hyphenated.then_some(false);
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
}

fn is_of_word(name: &str) -> bool {
    let is_numbered =
        |start: &str| name.strip_prefix(start).is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']));
    OF_WORD.iter().any(|own| own.eq_ignore_ascii_case(name))
        || ["heading ", "toc ", "index "].into_iter().any(is_numbered)
}
