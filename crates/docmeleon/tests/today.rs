//! Documents with what only today's formats have, in every format.

use docmeleon::core::What;
use docmeleon::text::{Bands, Block, Document, Inline, InlineKind, Paragraph, Section};
use docmeleon::{Format, Limits, open, save};
use docmeleon_testing::{Has, Random, document};

fn paragraphs<'a>(blocks: &'a [Block], out: &mut Vec<&'a Paragraph>) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => out.push(p),
            Block::Table(table) => {
                table.rows.iter().flat_map(|row| &row.cells).for_each(|cell| paragraphs(&cell.blocks, out));
            }
        }
    }
}

/// How often this sign, that only labels have, is in the text and the notes.
fn count(document: &Document) -> usize {
    fn of(inlines: &[Inline]) -> usize {
        let one = |inline: &Inline| match &inline.kind {
            InlineKind::Text(text) => text.matches('(').count(),
            InlineKind::Field(field) => of(&field.result),
            _ => 0,
        };
        inlines.iter().map(one).sum()
    }
    let mut all = Vec::new();
    document.sections.iter().for_each(|section| paragraphs(&section.blocks, &mut all));
    document.notes.iter().for_each(|note| paragraphs(&note.blocks, &mut all));
    all.iter().map(|p| of(p.typed_label()) + of(&p.inlines)).sum()
}

#[test]
fn numbers_of_lists_stay_in_every_format() {
    for &format in Format::ALL.iter().filter(|format| format.can_save()) {
        let mut tried = 0;
        for seed in 0..400 {
            let has = Has { notes: true, today: true, ..Has::default() };
            let mut document = document(&mut Random::new(seed), has);
            for section in &mut document.sections {
                let blocks = std::mem::take(&mut section.blocks);
                *section = Section { blocks, ..Section::default() };
                (section.headers, section.footers) = (Bands::default(), Bands::default());
            }
            let labels = count(&document);
            if labels == 0 {
                continue;
            }
            tried += 1;
            let saved = save(&document, format, &Limits::default()).unwrap();
            let opened = open(&saved.data, &Limits::default()).unwrap();
            assert_eq!(opened.format, format);
            assert_eq!(count(&opened.document), labels, "{format:?}, seed {seed}");
            let has_lists = !opened.document.lists.is_empty();
            assert!(has_lists || saved.losses.count(What::List) > 0, "{format:?}, seed {seed}");
        }
        assert!(tried > 100, "{format:?}: {tried}");
    }
}
