//! What goes from one format of Word to the other.

use docmeleon::core::What;
use docmeleon::text::{Block, Document, Paragraph, Section};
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
