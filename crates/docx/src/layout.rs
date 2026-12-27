//! How Word lays a file out: as its newest version does, or as an older one did (ECMA-376 part 1, 17.15.3, and [MS-DOCX] 2.3.5). It
//! is nothing that a document says, but a file that is read and written again should look as it did, so it goes along.

use std::sync::Arc;

use docmeleon_packing::xml::escape;
use docmeleon_text::{Document, Own};

use crate::names::{Node, Of, is_on, val};

/// What it is called among what belongs to this format only.
const KEY: &str = "layout";
/// The way of Word 2013 and later.
pub(crate) const NEWEST: u32 = 15;
/// That of a file which does not say it: Word 2007's.
const UNSAID: u32 = 12;

/// The ways of older programs that can be asked for, in the order of the standard.
const WAYS: [&str; 65] = [
    "useSingleBorderforContiguousCells",
    "wpJustification",
    "noTabHangInd",
    "noLeading",
    "spaceForUL",
    "noColumnBalance",
    "balanceSingleByteDoubleByteWidth",
    "noExtraLineSpacing",
    "doNotLeaveBackslashAlone",
    "ulTrailSpace",
    "doNotExpandShiftReturn",
    "spacingInWholePoints",
    "lineWrapLikeWord6",
    "printBodyTextBeforeHeader",
    "printColBlack",
    "wpSpaceWidth",
    "showBreaksInFrames",
    "subFontBySize",
    "suppressBottomSpacing",
    "suppressTopSpacing",
    "suppressSpacingAtTopOfPage",
    "suppressTopSpacingWP",
    "suppressSpBfAfterPgBrk",
    "swapBordersFacingPages",
    "convMailMergeEsc",
    "truncateFontHeightsLikeWP6",
    "mwSmallCaps",
    "usePrinterMetrics",
    "doNotSuppressParagraphBorders",
    "wrapTrailSpaces",
    "footnoteLayoutLikeWW8",
    "shapeLayoutLikeWW8",
    "alignTablesRowByRow",
    "forgetLastTabAlignment",
    "adjustLineHeightInTable",
    "autoSpaceLikeWord95",
    "noSpaceRaiseLower",
    "doNotUseHTMLParagraphAutoSpacing",
    "layoutRawTableWidth",
    "layoutTableRowsApart",
    "useWord97LineBreakRules",
    "doNotBreakWrappedTables",
    "doNotSnapToGridInCell",
    "selectFldWithFirstOrLastChar",
    "applyBreakingRules",
    "doNotWrapTextWithPunct",
    "doNotUseEastAsianBreakRules",
    "useWord2002TableStyleRules",
    "growAutofit",
    "useFELayout",
    "useNormalStyleForList",
    "doNotUseIndentAsNumberingTabStop",
    "useAltKinsokuLineBreakRules",
    "allowSpaceOfSameStyleInTable",
    "doNotSuppressIndentation",
    "doNotAutofitConstrainedTables",
    "autofitToFirstFixedWidthCell",
    "underlineTabInNumList",
    "displayHangulFixedWidth",
    "splitPgBreakAndParaMark",
    "doNotVertAlignCellWithSp",
    "doNotBreakConstrainedForcedTable",
    "doNotVertAlignInTxbx",
    "useAnsiKerningPairs",
    "cachedColBalance",
];

/// How a file is laid out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    /// The version of Word: 11, 12, 14 or 15.
    pub(crate) version: u32,
    /// The places in [`WAYS`] of those that the file asks for.
    ways: Vec<u8>,
}

impl Layout {
    /// That of Word 2013 and later.
    pub(crate) const fn newest() -> Layout {
        Layout { version: NEWEST, ways: Vec::new() }
    }

    /// What a file says; `node` is its `w:compat`, if it has one.
    pub(crate) fn of(node: Option<&Node>) -> Layout {
        let children = node.map_or(&[][..], |node| &node.children);
        let version = children
            .iter()
            .find(|child| child.get("name") == Some("compatibilityMode"))
            .and_then(|child| val(child)?.trim().parse().ok());
        let is_asked = |name: &&str| children.iter().any(|child| child.is(Of::Word, name) && is_on(child));
        let ways = (0u8..).zip(&WAYS).filter(|(_, name)| is_asked(name)).map(|(at, _)| at).collect();
        Layout { version: version.unwrap_or(UNSAID).clamp(11, NEWEST), ways }
    }

    /// Puts it with the document, if it is another than that of a new file.
    pub(crate) fn keep(&self, document: &mut Document) {
        if *self != Layout::newest() {
            let data: Vec<u8> =
                std::iter::once(self.version as u8).chain(self.ways.iter().copied()).collect();
            document.own.push(Own { format: crate::NAME, key: KEY, data: Arc::from(data) });
        }
    }

    /// That of the file which a document came from; that of a new one if it came from none.
    pub(crate) fn kept(document: &Document) -> Layout {
        let own = document.own.iter().find(|own| own.format == crate::NAME && own.key == KEY);
        let Some((&version, ways)) = own.and_then(|own| own.data.split_first()) else {
            return Layout::newest();
        };
        let mut ways: Vec<u8> = ways.iter().copied().filter(|&at| usize::from(at) < WAYS.len()).collect();
        ways.sort_unstable();
        ways.dedup();
        Layout { version: u32::from(version).clamp(11, NEWEST), ways }
    }

    /// Whether tables stand out at the left by the room in their cells, as they did before Word 2013.
    pub(crate) fn has_tables_out(&self) -> bool {
        self.version < NEWEST
    }

    /// The element for it.
    pub(crate) fn write(&self, out: &mut String) {
        out.push_str("<w:compat>");
        for way in &self.ways {
            out.push_str("<w:");
            out.push_str(WAYS[usize::from(*way)]);
            out.push_str("/>");
        }
        out.push_str("<w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"");
        escape(&self.version.to_string(), out);
        out.push_str("\"/></w:compat>");
    }
}
