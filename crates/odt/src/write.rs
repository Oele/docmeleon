//! Writing: from a document to the parts of a file.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{CharProps, Document, Feature, ListId, ParaProps, StyleId};

use crate::file::{File, Part};
use crate::names::ADDRESSES;

mod lists;
mod pages;
mod props;
mod sheet;
mod story;
mod table;
mod tags;

pub(crate) use table::has_text;

use props::{Raise, raise};
use sheet::Auto;
use story::Flow;
use tags::Tags;

/// What OpenDocument has of what many formats have not.
const HAS: [Feature; 9] = [
    Feature::Lists,
    Feature::Borders,
    Feature::Hyphenation,
    Feature::Bookmarks,
    Feature::UnevenColumns,
    Feature::PageNumbers,
    Feature::NoteNumbers,
    Feature::NoteMarks,
    Feature::Descriptions,
];

/// How LibreOffice has to lay out the text, as other word processors do it: tab stops count from the edge of the text and not of the
/// paragraph, there is no more room between two paragraphs than both ask for, and so on. Other programs do not look at these.
const LAYOUT: [(&str, bool); 14] = [
    ("TabsRelativeToIndent", false),
    ("AddParaTableSpacing", true),
    ("AddParaTableSpacingAtStart", true),
    ("AddParaSpacingToTableCells", true),
    ("AddParaLineSpacingToTableCells", true),
    ("PropLineSpacingShrinksFirstLine", true),
    ("TabOverMargin", true),
    ("TabOverflow", true),
    ("TabAtLeftIndentForParagraphsInList", true),
    ("ApplyParagraphMarkFormatToNumbering", true),
    ("ApplyParagraphMarkFormatToEmptyLineAtEndOfParagraph", true),
    ("NoNumberingShowFollowBy", true),
    ("DoNotBreakWrappedTables", true),
    ("MinRowHeightInclBorder", true),
];

/// Makes a file of a document, and tells what of the document is not in it.
pub fn write(document: &Document, limits: &Limits) -> Result<(File, Losses), Error> {
    let mut budget = Budget::new(limits);
    let mut losses = Losses::new();
    docmeleon_text::tell_absent(document, &HAS, &mut losses, &mut budget)?;
    let full = document.styles_in_full(&mut budget)?;
    let mut writer = Writer {
        document,
        budget,
        losses,
        full,
        plain_chars: document.default_chars.over(&props::plain()),
        plain_paras: document.default_paras.over(&props::plain_paras()),
        names: Vec::new(),
        list_names: Vec::new(),
        list_looks: HashMap::new(),
        fonts: Vec::new(),
        font_kinds: HashMap::new(),
        autos: Default::default(),
        part: Of::Text,
        pictures: HashMap::new(),
        parts: Vec::new(),
        notes: HashSet::new(),
        note_counts: [0; 2],
        note_looks: Default::default(),
        ids: 0,
        paragraph: 0,
        depth: 0,
        paid: 0,
    };
    let file = writer.file()?;
    Ok((file, writer.losses))
}

/// The two parts with text, each of which has automatic styles of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of {
    /// The text itself.
    Text,
    /// Headers and footers, with the common styles.
    Pages,
}

/// How the numbers of footnotes look, or of endnotes.
#[derive(Default)]
struct NoteLooks {
    /// Some of those in the text are not raised.
    has_low: bool,
    /// The first one in a note.
    in_note: Option<NumberLook>,
}

#[derive(PartialEq)]
struct NumberLook {
    style: Option<StyleId>,
    /// What it says over its style, and over its paragraph.
    own: CharProps,
    all: CharProps,
    raise: Raise,
}

struct Writer<'a> {
    document: &'a Document,
    budget: Budget,
    losses: Losses,
    /// What each style comes to, without the document's defaults.
    full: Vec<(CharProps, ParaProps)>,
    /// What characters and paragraphs are like that have no style.
    plain_chars: CharProps,
    plain_paras: ParaProps,
    /// The names of the styles in the file, and of the lists.
    names: Vec<String>,
    list_names: Vec<String>,
    /// The names of the styles for characters that say how labels look, by the list and its level.
    list_looks: HashMap<(ListId, usize), String>,
    /// The fonts in the order in which they were met, and whether they are fonts of signs.
    fonts: Vec<Rc<str>>,
    font_kinds: HashMap<Rc<str>, bool>,
    autos: [Auto; 2],
    part: Of,
    /// The names of the parts with pictures by their numbers in the document.
    pictures: HashMap<u32, Option<String>>,
    parts: Vec<Part>,
    /// The notes that are written.
    notes: HashSet<u32>,
    note_counts: [u32; 2],
    note_looks: [NoteLooks; 2],
    /// How many names were made that only have to be different.
    ids: usize,
    /// The number of the paragraph being written.
    paragraph: u64,
    depth: usize,
    /// How many bytes of the text are paid for.
    paid: usize,
}

impl Writer<'_> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    /// Goes into something that may have others like it in it. [`Writer::leave`] goes out.
    fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    fn id(&mut self) -> usize {
        self.ids += 1;
        self.ids
    }

    fn file(&mut self) -> Result<File, Error> {
        self.name_styles()?;
        let lists = self.lists()?;
        let mut common = self.common_styles(&lists)?;
        let runs = self.runs()?;
        self.part = Of::Pages;
        let masters = self.masters(&runs)?;
        self.part = Of::Text;
        self.paid = 0;
        let mut body = Tags::default();
        let mut flow = Flow::on_pages();
        for run in &runs {
            self.run(run, &mut body, &mut flow)?;
        }
        if self.document.notes.len() > self.notes.len() {
            self.losses.add(What::Note, How::Dropped, Place::Document);
        }
        common.push_str(&self.note_styles());
        let all =
            self.document.own.iter().chain(self.document.sections.iter().flat_map(|section| &section.own));
        for _ in all.filter(|own| own.format != "odt") {
            self.losses.add(What::Own, How::Dropped, Place::Document);
        }

        let fonts = self.fonts();
        let [text, pages] = std::mem::take(&mut self.autos);
        let mut content = root("office:document-content");
        content.raw(&fonts);
        content.start("office:automatic-styles").raw(&text.finish()).end().line();
        content.start("office:body").start("office:text").line().raw(&body.finish()).end().end().line();
        let mut styles = root("office:document-styles");
        styles.raw(&fonts);
        styles.start("office:styles").line().raw(&common).end().line();
        styles.start("office:automatic-styles").line().raw(&pages.finish()).end().line();
        styles.start("office:master-styles").line().raw(&masters).end().line();
        let mut parts = Vec::new();
        for (name, tags) in [
            ("content.xml", content),
            ("styles.xml", styles),
            ("meta.xml", self.info()),
            ("settings.xml", settings()),
        ] {
            self.budget.memory(tags.len())?;
            let text = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{}\n", tags.finish());
            parts.push(Part { name: name.to_owned(), data: text.into_bytes() });
        }
        parts.append(&mut self.parts);
        File::from_parts(&parts)
    }

    fn info(&self) -> Tags {
        let info = &self.document.info;
        let mut out = root("office:document-meta");
        out.start("office:meta").line();
        let mut say = |name, text: &str| {
            out.start(name).text(text).end().line();
        };
        say("meta:generator", concat!("Docmeleon/", env!("CARGO_PKG_VERSION")));
        for (name, text) in [
            ("dc:title", &info.title),
            ("dc:subject", &info.subject),
            ("dc:description", &info.comment),
            ("meta:initial-creator", &info.author),
        ] {
            if let Some(text) = text {
                say(name, text);
            }
        }
        // Each word has an element of its own, if that comes to the same text again.
        if let Some(all) = &info.keywords {
            let words: Vec<&str> = all.split(", ").collect();
            let words = if words.contains(&"") { vec![&all[..]] } else { words };
            words.into_iter().for_each(|word| say("meta:keyword", word));
        }
        out
    }

    /// Pays for what was written since the last time.
    fn pay(&mut self, out: &Tags) -> Result<(), Error> {
        let written = out.len().saturating_sub(std::mem::replace(&mut self.paid, out.len()));
        self.budget.memory(written)?;
        self.budget.work(written)
    }

    // What characters and paragraphs come to.

    /// What a style for characters says, with those that it is based on.
    fn chars_of(&self, id: Option<StyleId>) -> Option<&CharProps> {
        id.and_then(|id| self.full.get(id.0 as usize)).map(|full| &full.0)
    }

    /// What characters come to that say `own` and have these styles.
    fn chars_at(&self, own: &CharProps, style: Option<StyleId>, paragraph: Option<StyleId>) -> CharProps {
        let below = [self.chars_of(style), self.chars_of(paragraph), Some(&self.plain_chars)];
        below.into_iter().flatten().fold(own.clone(), |props, below| props.over(below))
    }

    fn paras_at(&self, own: &ParaProps, style: Option<StyleId>) -> ParaProps {
        let full = style.and_then(|id| self.full.get(id.0 as usize)).map(|full| own.over(&full.1));
        full.as_ref().unwrap_or(own).over(&self.plain_paras)
    }

    /// How high letters are raised that have a style, as the file says it there: as a part of their size.
    fn raise_of(&self, style: Option<StyleId>) -> Option<Raise> {
        let chars = self.chars_of(style)?;
        let size = chars.size.or(self.plain_chars.size).unwrap_or(props::USUAL_SIZE);
        chars.position.map(|position| raise(position, size))
    }
}

/// How high letters are raised that come to this.
fn raise_at(chars: &CharProps) -> Raise {
    raise(chars.position.unwrap_or_default(), chars.size.unwrap_or(props::USUAL_SIZE))
}

/// The first element of a part, which knows all vocabularies.
fn root(name: &'static str) -> Tags {
    let mut out = Tags::default();
    out.start(name);
    for (_, prefix, address) in ADDRESSES.iter().filter(|(_, prefix, _)| *prefix != "manifest") {
        out.say(&format!("xmlns:{prefix}"), address);
    }
    out.say("office:version", "1.3").line();
    out
}

fn settings() -> Tags {
    let mut out = root("office:document-settings");
    out.start("office:settings").line();
    out.start("config:config-item-set").say("xmlns:ooo", "http://openoffice.org/2004/office");
    out.say("config:name", "ooo:configuration-settings").line();
    for (name, is_so) in LAYOUT {
        out.start("config:config-item").say("config:name", name).say("config:type", "boolean");
        out.text(if is_so { "true" } else { "false" }).end().line();
    }
    out
}

/// So long at least as nothing is.
fn at_least_zero(length: Length) -> Length {
    length.max(Length::ZERO)
}
