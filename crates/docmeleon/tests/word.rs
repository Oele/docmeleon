//! What goes from one format of Word to the other.

#![cfg(all(feature = "doc", feature = "docx", feature = "rtf"))]

use docmeleon::core::{How, Length, What};
use docmeleon::text::{
    Block, CharProps, Document, Inline, InlineKind, ParaProps, Paragraph, Section, TabKind, TabStop,
};
use docmeleon::{Format, Limits, open, save};

/// A .doc is laid out as Word 2003 does it, and stays so as a .docx and back.
#[test]
fn how_a_page_is_laid_out_goes_along() {
    let limits = Limits::default();
    let blocks = vec![Block::Paragraph(Paragraph::default())];
    let mut document =
        Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() };
    let mut found = Vec::new();
    for format in [Format::Doc, Format::Docx, Format::Doc] {
        let saved = save(&document, format, &limits).unwrap();
        assert!(saved.losses.iter().all(|loss| loss.what != What::Own), "{format:?}");
        document = open(&saved.data, &limits).unwrap().document;
        assert_eq!(document.own.len(), 1, "{format:?}");
        found.push(document.own.clone());
    }
    assert!(found.iter().all(|own| *own == found[0]));
    let saved = save(&document, Format::Rtf, &limits).unwrap();
    assert!(saved.losses.iter().any(|loss| loss.what == What::Own));
}

/// A document of one paragraph with a word in it.
fn one(props: ParaProps, chars: CharProps) -> Document {
    let word = Inline { props: chars, ..Inline::new(InlineKind::Text("word".into())) };
    let blocks = vec![Block::Paragraph(Paragraph { props, inlines: vec![word], ..Paragraph::default() })];
    Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() }
}

/// What gets lost of characters and of paragraphs.
fn lost(document: &Document, format: Format) -> Vec<(What, How)> {
    let losses = save(document, format, &Limits::default()).unwrap().losses;
    let losses = losses.iter().map(|loss| (loss.what, loss.how));
    losses.filter(|(what, _)| matches!(what, What::CharacterFormat | What::ParagraphFormat)).collect()
}

/// Letters have a size in half points. A twip more or less is nothing to tell of, and a quarter of a point is.
#[test]
fn sizes_between_half_points_are_told() {
    for format in [Format::Doc, Format::Docx, Format::Rtf] {
        for (size, is_told) in [(210, false), (211, false), (209, false), (214, true)] {
            let chars = CharProps { size: Some(Length::twips(size)), ..CharProps::default() };
            let told: &[_] = if is_told { &[(What::CharacterFormat, How::Approximated)] } else { &[] };
            assert_eq!(lost(&one(ParaProps::default(), chars), format), told, "{format:?}, {size}");
        }
    }
}

/// Word has one tab stop in a place.
#[test]
fn one_tab_stop_in_a_place() {
    let stop = |kind| TabStop { position: Length::twips(1000), kind, ..TabStop::default() };
    for format in [Format::Doc, Format::Docx] {
        for (kinds, told) in [
            ([TabKind::Left, TabKind::Left], &[][..]),
            ([TabKind::Right, TabKind::Left], &[(What::ParagraphFormat, How::Dropped)]),
        ] {
            let props = ParaProps { tabs: Some(kinds.map(stop).to_vec()), ..ParaProps::default() };
            let document = one(props, CharProps::default());
            assert_eq!(lost(&document, format), told, "{format:?}");
            let saved = save(&document, format, &Limits::default()).unwrap();
            let again = open(&saved.data, &Limits::default()).unwrap().document;
            let Block::Paragraph(p) = &again.sections[0].blocks[0] else { panic!() };
            assert_eq!(p.props.tabs, Some(vec![stop(kinds[0])]), "{format:?}");
        }
    }
}
