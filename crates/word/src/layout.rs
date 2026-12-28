//! How Word lays a file out: as its newest version does, or as an older one did (ECMA-376 part 1, 17.15.3, and part 4, 14.8.3; [MS-DOCX]
//! 2.3.5; [MS-DOC] 2.7.13). It is nothing that a document says, but a file that is read and written again should look as it did, so it goes
//! along.

use std::sync::Arc;

use docmeleon_text::{Document, Own};

/// The one of the ways below that a document has a place for, the other way round: [`Document::shared_room`].
pub const BOTH_ROOMS: &str = "doNotUseHTMLParagraphAutoSpacing";

/// What it is called among what belongs to Word only.
const KEY: &str = "layout";
/// The way of Word 2013 and later.
pub const NEWEST: u32 = 15;
/// That of Word 2003 and before.
pub const OLDEST: u32 = 11;

/// The ways of older programs that can be asked for, by the names that a .docx has for them and in the order of its standard.
pub const WAYS: [&str; 65] = [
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
pub struct Layout {
    version: u32,
    /// The places in [`WAYS`] of those that the file asks for, in their order.
    ways: Vec<u8>,
}

impl Layout {
    /// That of Word 2013 and later.
    pub const fn newest() -> Layout {
        Layout { version: NEWEST, ways: Vec::new() }
    }

    /// That of a version of Word, 11 for 2003 to 15 for 2013, with the ways that a file asks for.
    pub fn new(version: u32, is_asked: impl Fn(&str) -> bool) -> Layout {
        let ways = (0u8..).zip(WAYS).filter(|(_, name)| is_asked(name)).map(|(at, _)| at).collect();
        Layout { version: version.clamp(OLDEST, NEWEST), ways }
    }

    /// The version of Word: 11, 12, 14 or 15.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// The names of the ways that are asked for.
    pub fn ways(&self) -> impl Iterator<Item = &'static str> {
        self.ways.iter().map(|&at| WAYS[usize::from(at)])
    }

    /// Whether it is asked for this one.
    pub fn asks(&self, name: &str) -> bool {
        self.ways().any(|way| way == name)
    }

    /// Whether tables stand out at the left by the room in their cells, as they did before Word 2013.
    pub fn has_tables_out(&self) -> bool {
        self.version < NEWEST
    }

    /// Puts it with the document, if it is another than that of a new file.
    pub fn keep(&self, document: &mut Document) {
        document.shared_room = !self.asks(BOTH_ROOMS);
        let layout = Layout::new(self.version, |name| name != BOTH_ROOMS && self.asks(name));
        if layout != Layout::newest() {
            let data: Vec<u8> =
                std::iter::once(layout.version as u8).chain(layout.ways.iter().copied()).collect();
            document.own.push(Own { format: crate::NAME, key: KEY, data: Arc::from(data) });
        }
    }

    /// That of the file which a document came from, if it was one of Word's.
    pub fn kept(document: &Document) -> Option<Layout> {
        let own = document.own.iter().find(|own| own.format == crate::NAME && own.key == KEY)?;
        let (&version, ways) = own.data.split_first()?;
        Some(Layout::new(version.into(), |name| match name {
            BOTH_ROOMS => !document.shared_room,
            _ => ways.iter().any(|&at| WAYS.get(usize::from(at)) == Some(&name)),
        }))
    }

    /// The same, or that of a new file as this document needs it.
    pub fn of(document: &Document) -> Layout {
        let new = || Layout::new(NEWEST, |name| name == BOTH_ROOMS && !document.shared_room);
        Layout::kept(document).unwrap_or_else(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_along_with_a_document() {
        let mut document = Document::default();
        Layout::newest().keep(&mut document);
        assert_eq!((document.own.len(), Layout::kept(&document)), (0, None));
        let layout = Layout::new(3, |name| ["wrapTrailSpaces", "noLeading"].contains(&name));
        assert_eq!(layout.ways().collect::<Vec<_>>(), ["noLeading", "wrapTrailSpaces"]);
        layout.keep(&mut document);
        assert_eq!(Layout::kept(&document), Some(layout.clone()));
        assert!(layout.asks("noLeading") && !layout.asks("noLeadin") && layout.has_tables_out());
        // What somebody else put there does no harm.
        document.own[0].data = Arc::from([200, 3, 3, 250]);
        assert_eq!(Layout::kept(&document), Some(Layout::new(NEWEST, |name| name == "noLeading")));
    }
}
