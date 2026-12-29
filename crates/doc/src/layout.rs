//! The switches for how Word lays a file out, in the settings of the document ([MS-DOC] 2.7.11 to 2.7.13).

use docmeleon_word::layout::{Layout, OLDEST};

use crate::fib::{WORD_97, WORD_2007};

/// Where the settings have the oldest sixteen of them, these with sixteen more, and all.
const PLACES: [(usize, usize); 3] = [(508, 9), (84, 4), (8, 2)];

/// What each bit asks for, by the names of a .docx. Of some the bit says the opposite, and one means nothing.
const BITS: [(&str, bool); 65] = [
    ("noTabHangInd", true),
    ("noSpaceRaiseLower", true),
    ("suppressSpBfAfterPgBrk", true),
    ("wrapTrailSpaces", true),
    ("printColBlack", true),
    ("noColumnBalance", true),
    ("convMailMergeEsc", true),
    ("suppressTopSpacing", true),
    ("useSingleBorderforContiguousCells", true),
    ("", true),
    ("showBreaksInFrames", true),
    ("swapBordersFacingPages", true),
    ("doNotLeaveBackslashAlone", false),
    ("doNotExpandShiftReturn", false),
    ("ulTrailSpace", false),
    ("balanceSingleByteDoubleByteWidth", false),
    ("suppressSpacingAtTopOfPage", true),
    ("spacingInWholePoints", true),
    ("printBodyTextBeforeHeader", true),
    ("noLeading", true),
    ("spaceForUL", false),
    ("mwSmallCaps", true),
    ("suppressTopSpacingWP", true),
    ("truncateFontHeightsLikeWP6", true),
    ("subFontBySize", true),
    ("lineWrapLikeWord6", true),
    ("doNotSuppressParagraphBorders", true),
    ("noExtraLineSpacing", true),
    ("suppressBottomSpacing", true),
    ("wpSpaceWidth", true),
    ("wpJustification", true),
    ("usePrinterMetrics", true),
    ("shapeLayoutLikeWW8", true),
    ("footnoteLayoutLikeWW8", true),
    ("doNotUseHTMLParagraphAutoSpacing", true),
    ("adjustLineHeightInTable", false),
    ("forgetLastTabAlignment", true),
    ("autoSpaceLikeWord95", true),
    ("alignTablesRowByRow", true),
    ("layoutRawTableWidth", true),
    ("layoutTableRowsApart", true),
    ("useWord97LineBreakRules", true),
    ("doNotBreakWrappedTables", true),
    ("doNotSnapToGridInCell", true),
    ("selectFldWithFirstOrLastChar", true),
    ("applyBreakingRules", true),
    ("doNotWrapTextWithPunct", true),
    ("doNotUseEastAsianBreakRules", true),
    ("useWord2002TableStyleRules", true),
    ("growAutofit", true),
    ("useNormalStyleForList", true),
    ("doNotUseIndentAsNumberingTabStop", true),
    ("useAltKinsokuLineBreakRules", true),
    ("allowSpaceOfSameStyleInTable", true),
    ("doNotSuppressIndentation", true),
    ("doNotAutofitConstrainedTables", true),
    ("autofitToFirstFixedWidthCell", true),
    ("underlineTabInNumList", true),
    ("displayHangulFixedWidth", true),
    ("splitPgBreakAndParaMark", true),
    ("doNotVertAlignCellWithSp", true),
    ("doNotBreakConstrainedForcedTable", true),
    ("doNotVertAlignInTxbx", true),
    ("useAnsiKerningPairs", true),
    ("cachedColBalance", true),
];

/// The bits that Word 2003 sets in a new file.
const USUAL: u128 = 0xf000 | 1 << 20 | 1 << 35;
/// The bits from this one on are of Word 2007, and ask for what Word 2003 does.
const FIRST_NEW: usize = 50;
/// Those that Word 2007 sets in a file of an older version.
const NEW: u128 = 0x1_fdfc << 48;
/// The bit for `doNotUseHTMLParagraphAutoSpacing`. Word 97 has no other way, and does not know the bit.
const BOTH: u128 = 1 << 34;

/// The bits that Word 6 and 95 have; they leave the others among these at zero.
const OLD: u128 = 0x2f_0fff;
/// The bit for `usePrinterMetrics`. Before Word 97 there was no other way.
const PRINTER: u128 = 1 << 31;

/// What the settings of a file of this version ask for.
pub(crate) fn layout_of(settings: &[u8], version: u16) -> Layout {
    let said = PLACES.iter().find_map(|&(at, size)| Some((settings.get(at..at + size)?, size)));
    let (bytes, size) = said.unwrap_or_default();
    let said = bytes.iter().rev().fold(0, |all, &byte| all << 8 | u128::from(byte));
    // A bit that the file is too old for is as in a new one, but for the room.
    let (mut known, mut usual) = ((1 << (8 * size)) - 1, USUAL | NEW | BOTH);
    if version < WORD_97 {
        (known, usual) = (known & OLD, usual | PRINTER);
    }
    let mut bits = said & known | usual & !known;
    if version < WORD_2007 {
        let old = (1 << FIRST_NEW) - 1;
        bits = bits & old | NEW & !old;
    }
    from_bits(bits)
}

fn from_bits(bits: u128) -> Layout {
    let is_asked = |name: &str| {
        BITS.iter().enumerate().any(|(bit, &(own, asks))| own == name && (bits >> bit & 1 == 1) == asks)
    };
    Layout::new(OLDEST, is_asked)
}

/// Puts what a document asks for into the settings of a file, and what is usual if it asks for nothing: then only with the room between
/// paragraphs that they both ask for, if it `has_both_rooms`. Whether it can say all.
pub(crate) fn put_layout(layout: Option<&Layout>, has_both_rooms: bool, settings: &mut [u8]) -> bool {
    let new = USUAL | NEW | if has_both_rooms { BOTH } else { 0 };
    let bits = layout.map_or(new, |layout| {
        let is_set =
            |&(_, &(name, asks)): &(usize, &(&str, bool))| layout.asks(name) == asks && !name.is_empty();
        BITS.iter().enumerate().filter(is_set).fold(0, |bits, (bit, _)| bits | 1 << bit)
    });
    for (at, size) in PLACES {
        settings[at..at + size].copy_from_slice(&bits.to_le_bytes()[..size]);
    }
    layout.is_none_or(|layout| layout.ways().all(|way| BITS.iter().any(|(name, _)| *name == way)))
}

#[cfg(test)]
mod tests {
    use docmeleon_word::layout::BOTH_ROOMS;

    use super::*;

    #[test]
    fn what_is_put_is_read() {
        let mut settings = vec![0; 544];
        assert!(put_layout(None, false, &mut settings));
        assert_eq!((&settings[8..10], &settings[84..88]), (&[0, 0xf0][..], &[0, 0xf0, 0x10, 0][..]));
        // As Word 2007 has it in a file of 2003.
        assert_eq!(settings[508..517], [0, 0xf0, 0x10, 0, 8, 0, 0xfc, 0xfd, 1]);
        let usual = layout_of(&settings, WORD_2007);
        assert_eq!(usual.version(), 11);
        assert!(
            usual.asks("useAnsiKerningPairs") && !usual.asks("ulTrailSpace") && !usual.asks("growAutofit")
        );
        assert!(!usual.asks(BOTH_ROOMS));
        let of_97 = layout_of(&settings[..88], 0xc1);
        assert!(of_97.asks(BOTH_ROOMS) && of_97.ways().filter(|way| *way != BOTH_ROOMS).eq(usual.ways()));
        assert_eq!(layout_of(&[], 0xc1), of_97);

        // Word 95: what it does not know is as usual, but for the measures.
        let mut old = vec![0; 88];
        old[84] = 1;
        let of_95 = layout_of(&old, 104);
        assert!(of_95.asks("noTabHangInd") && of_95.asks("usePrinterMetrics"));
        assert_eq!(of_95.ways().count(), of_97.ways().count() + 2);

        for name in BITS.iter().map(|bit| bit.0).filter(|name| !name.is_empty()) {
            let one = Layout::new(OLDEST, |way| way == name);
            assert!(put_layout(Some(&one), true, &mut settings));
            assert_eq!(layout_of(&settings, WORD_2007), one);
        }
        // This one it cannot say.
        assert!(!put_layout(Some(&Layout::new(OLDEST, |way| way == "useFELayout")), true, &mut settings));
    }
}
