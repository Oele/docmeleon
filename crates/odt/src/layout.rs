//! How LibreOffice has to lay out a text: settings of a file, of which there are about a hundred. A document has no place for them, but the
//! same text gets other lines and pages with others. So a document that comes from a file keeps them as its own.

use std::sync::Arc;

use docmeleon_packing::xml::Xml;
use docmeleon_text::{Document, Own};

use crate::NAME;
use crate::names::Of;

const KEY: &str = "layout";

/// Whether letters stand closer where they fit, which the standard has as a property of text.
const KERNING: &str = "letter-kerning";

/// The one setting that is no yes or no and matters.
const PRINTER: &str = "PrinterIndependentLayout";

/// Settings that go with the way in which this library writes tab stops and labels, whatever a document has of its own.
const OURS: [(&str, bool); 2] = [("TabsRelativeToIndent", false), ("NoNumberingShowFollowBy", true)];

/// The others, for documents that come from elsewhere. So other word processors do it: there is no more room between two paragraphs than
/// they both ask for, a tab stop beyond the margin counts, and so on. Programs other than LibreOffice do not look at these.
const USUAL: [(&str, bool); 12] = [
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
    ("DoNotBreakWrappedTables", true),
    ("MinRowHeightInclBorder", true),
];

/// What a file says of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) has_kerning: bool,
    /// The settings by their names, in the order of these.
    said: Vec<(String, String)>,
}

impl Layout {
    fn usual() -> Layout {
        let said = USUAL.iter().map(|(name, is_so)| ((*name).to_owned(), is_so.to_string()));
        let mut usual = Layout { has_kerning: false, said: said.collect() };
        usual.said.sort();
        usual
    }

    /// Takes a setting of a file, whose value comes next.
    pub(crate) fn take(&mut self, name: &str, kind: &str, xml: &mut Xml<Of>) {
        let is_known = |(known, _): &(&str, bool)| *known == name;
        let is_name = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric());
        if self.said.len() > 500 || name.len() > 100 || !is_name || OURS.iter().any(is_known) {
            return;
        }
        let value = xml.text();
        let value = value.trim();
        let is_word = value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && value.len() < 100;
        if (kind == "boolean" && matches!(value, "true" | "false")) || (name == PRINTER && is_word) {
            self.said.push((name.to_owned(), value.to_owned()));
        }
    }

    /// Keeps it with a document, unless it is as we write it for all documents.
    pub(crate) fn keep(mut self, document: &mut Document) {
        self.said.sort();
        self.said.dedup_by(|one, other| one.0 == other.0);
        if self == Layout::usual() {
            return;
        }
        let mut data = String::new();
        for (name, value) in &self.said {
            data.push_str(&format!("{name}={value}\n"));
        }
        if self.has_kerning {
            data.push_str(&format!("{KERNING}=true\n"));
        }
        document.own.push(Own { format: NAME, key: KEY, data: Arc::from(data.into_bytes()) });
    }

    /// What a document says of it, or what is usual.
    pub(crate) fn of(document: &Document) -> Layout {
        let own = document.own.iter().find(|own| own.format == NAME && own.key == KEY);
        let Some(text) = own.and_then(|own| std::str::from_utf8(&own.data).ok()) else {
            return Layout::usual();
        };
        let mut layout = Layout::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            if name == KERNING {
                layout.has_kerning = value == "true";
            } else {
                layout.said.push((name.to_owned(), value.to_owned()));
            }
        }
        layout
    }

    /// All settings to be written: their names, kinds and values.
    pub(crate) fn settings(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        let ours = OURS.iter().map(|(name, is_so)| (*name, "boolean", if *is_so { "true" } else { "false" }));
        let said = self.said.iter().map(|(name, value)| {
            (name.as_str(), if name == PRINTER { "string" } else { "boolean" }, value.as_str())
        });
        ours.chain(said)
    }
}
