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

/// Whether tab stops count from the paragraph's own margin, and not from the edge of the page's text. Those that all paragraphs have do so
/// too, and that a document cannot say.
const FROM_INDENT: &str = "TabsRelativeToIndent";

/// A setting that goes with the way in which this library writes labels, whatever a document has of its own.
const FOLLOW: &str = "NoNumberingShowFollowBy";

/// Another one: whether an item of a list begins where its list says, even if its paragraph says that its first line begins elsewhere. It is
/// so in files with settings that do not say this.
pub(crate) const NO_FIRST_LINE: &str = "IgnoreFirstLineIndentInNumbering";

/// Whether there is all the room between two paragraphs that they ask for, and not only the larger of the two. It is so where a file does not
/// say it.
const BOTH_ROOMS: &str = "AddParaTableSpacing";

/// The others, for documents that come from elsewhere, as LibreOffice has them itself for documents of other word processors. A tab stop
/// beyond the margin counts, and so on. Without a word of them it takes a file
/// for one of OpenOffice 1, and lays it out as that did. Other programs do not look at these.
const USUAL: [(&str, bool); 44] = [
    ("AddExternalLeading", true),
    ("AddFrameOffsets", true),
    ("AddParaLineSpacingToTableCells", true),
    ("AddParaSpacingToTableCells", true),
    ("AddParaTableSpacingAtStart", true),
    ("AddVerticalFrameOffsets", true),
    ("AdjustTableLineHeightsToGridHeight", false),
    ("ApplyParagraphMarkFormatToEmptyLineAtEndOfParagraph", true),
    ("ApplyParagraphMarkFormatToNumbering", true),
    ("AutoFirstLineIndentDisregardLineSpace", true),
    ("ClipAsCharacterAnchoredWriterFlyFrames", false),
    ("CollapseEmptyCellPara", true),
    ("DoNotBreakWrappedTables", true),
    ("DoNotJustifyLinesWithManualBreak", false),
    ("DoNotResetParaAttrsForNumFont", false),
    ("DropCapPunctuation", true),
    ("EmptyDbFieldHidesPara", true),
    ("FootnoteInColumnToPageEnd", true),
    ("FrameAutowidthWithMorePara", true),
    ("HeaderSpacingBelowLastPara", true),
    ("HiddenParagraphMarkPerLineProperties", true),
    ("HyphenateURLs", false),
    ("IgnoreHiddenCharsForLineCalculation", true),
    ("IgnoreTabsAndBlanksForLineCalculation", true),
    ("MathBaselineAlignment", true),
    ("MinRowHeightInclBorder", true),
    ("MsWordCompGridMetrics", true),
    ("MsWordCompMinLineHeightByFly", true),
    ("MsWordCompTrailingBlanks", true),
    ("NoClippingWithWrapPolygon", true),
    ("NoGapAfterNoteNumber", true),
    ("PaintHellOverHeaderFooter", true),
    ("PropLineSpacingShrinksFirstLine", true),
    ("SubtractFlysAnchoredAtFlys", false),
    ("SurroundTextWrapSmall", true),
    ("TabAtLeftIndentForParagraphsInList", true),
    ("TabOverMargin", true),
    ("TabOverflow", true),
    ("TableRowKeep", true),
    ("UnxForceZeroExtLeading", false),
    ("UseFormerLineSpacing", false),
    ("UseFormerObjectPositioning", false),
    ("UseFormerTextWrapping", false),
    ("UseOldNumbering", false),
];

/// What LibreOffice takes for a file without any settings, where it takes something else if a file has settings and does not say these.
const UNSAID: [(&str, &str); 22] = [
    ("AddExternalLeading", "true"),
    ("AddParaLineSpacingToTableCells", "true"),
    ("AddParaSpacingToTableCells", "true"),
    ("AutoFirstLineIndentDisregardLineSpace", "true"),
    ("ClipAsCharacterAnchoredWriterFlyFrames", "false"),
    ("CollapseEmptyCellPara", "true"),
    ("DoNotJustifyLinesWithManualBreak", "false"),
    ("DoNotResetParaAttrsForNumFont", "false"),
    ("DropCapPunctuation", "true"),
    ("EmptyDbFieldHidesPara", "true"),
    ("HyphenateURLs", "false"),
    ("IgnoreHiddenCharsForLineCalculation", "true"),
    (PRINTER, "high-resolution"),
    ("PropLineSpacingShrinksFirstLine", "true"),
    ("SmallCapsPercentage66", "false"),
    ("SubtractFlysAnchoredAtFlys", "false"),
    ("TabOverflow", "true"),
    ("UnxForceZeroExtLeading", "false"),
    ("UseFormerLineSpacing", "false"),
    ("UseFormerObjectPositioning", "false"),
    ("UseFormerTextWrapping", "false"),
    ("UseOldNumbering", "false"),
];

/// What a file says of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) has_kerning: bool,
    pub(crate) has_tabs_from_indent: bool,
    /// What a document has as [`Document::shared_room`].
    pub(crate) has_shared_room: bool,
    /// Whether the file has settings, even if none is of those below.
    pub(crate) is_said: bool,
    /// The settings by their names, in the order of these.
    said: Vec<(String, String)>,
}

impl Layout {
    fn usual() -> Layout {
        let said = USUAL.iter().map(|(name, is_so)| ((*name).to_owned(), is_so.to_string()));
        let mut usual = Layout { said: said.collect(), ..Layout::default() };
        usual.said.sort();
        usual
    }

    /// Takes a setting of a file, whose value comes next.
    pub(crate) fn take(&mut self, name: &str, kind: &str, xml: &mut Xml<Of>) {
        let is_name = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric());
        if self.said.len() > 500
            || name.len() > 100
            || !is_name
            || [FROM_INDENT, FOLLOW, NO_FIRST_LINE].contains(&name)
        {
            return;
        }
        let value = xml.text();
        let value = value.trim();
        if name == BOTH_ROOMS {
            self.has_shared_room = value == "false";
            return;
        }
        let is_word = value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && value.len() < 100;
        if (kind == "boolean" && matches!(value, "true" | "false")) || (name == PRINTER && is_word) {
            self.said.push((name.to_owned(), value.to_owned()));
        }
    }

    /// Keeps it with a document, unless it is as we write it for all documents.
    pub(crate) fn keep(mut self, document: &mut Document) {
        if !self.is_said {
            self.said =
                UNSAID.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        }
        self.is_said = false;
        document.shared_room = std::mem::take(&mut self.has_shared_room);
        self.said.sort();
        self.said.dedup_by(|one, other| one.0 == other.0);
        if self == Layout::usual() {
            return;
        }
        let mut data = String::new();
        for (name, value) in &self.said {
            data.push_str(&format!("{name}={value}\n"));
        }
        for (name, is_so) in [(KERNING, self.has_kerning), (FROM_INDENT, self.has_tabs_from_indent)] {
            if is_so {
                data.push_str(&format!("{name}=true\n"));
            }
        }
        document.own.push(Own { format: NAME, key: KEY, data: Arc::from(data.into_bytes()) });
    }

    /// What a document says of it, or what is usual.
    pub(crate) fn of(document: &Document) -> Layout {
        let own = document.own.iter().find(|own| own.format == NAME && own.key == KEY);
        let has_shared_room = document.shared_room;
        let Some(text) = own.and_then(|own| std::str::from_utf8(&own.data).ok()) else {
            return Layout { has_shared_room, ..Layout::usual() };
        };
        let mut layout = Layout { has_shared_room, ..Layout::default() };
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match name {
                KERNING => layout.has_kerning = value == "true",
                FROM_INDENT => layout.has_tabs_from_indent = value == "true",
                _ => layout.said.push((name.to_owned(), value.to_owned())),
            }
        }
        layout
    }

    /// All settings to be written: their names, kinds and values.
    pub(crate) fn settings(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        let from_indent = if self.has_tabs_from_indent { "true" } else { "false" };
        let both = if self.has_shared_room { "false" } else { "true" };
        let ours =
            [(FROM_INDENT, from_indent), (FOLLOW, "true"), (NO_FIRST_LINE, "false"), (BOTH_ROOMS, both)];
        let ours = ours.into_iter().map(|(name, value)| (name, "boolean", value));
        let said = self.said.iter().map(|(name, value)| {
            (name.as_str(), if name == PRINTER { "string" } else { "boolean" }, value.as_str())
        });
        ours.chain(said)
    }
}
