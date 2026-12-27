//! Random documents that are saved, read and saved again. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, How, Limits, Loss, What};
use docmeleon_testing::{Has, Random, damage, document, look};
use docmeleon_text::*;
use docmeleon_wordperfect::{File, open, save};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// The letters of the text with its notes, without spaces, digits and signs: those may come or go with a tab, a note or a field. One with an accent
/// after it is one character in a file, and text that is only shown in capitals has them there.
fn letters(document: &Document) -> String {
    fn add(text: &str, out: &mut String) {
        let mut rest = text.chars().peekable();
        while let Some(c) = rest.next() {
            let has_accent = rest.peek().is_some_and(|next| ('\u{300}'..'\u{370}').contains(next));
            out.extend(Some(c.to_ascii_lowercase()).filter(|c| c.is_ascii_alphabetic() && !has_accent));
        }
    }
    fn inlines(document: &Document, all: &[Inline], out: &mut String) {
        for inline in all {
            match &inline.kind {
                InlineKind::Text(text) => add(text, out),
                // The date is that of today.
                InlineKind::Field(Field { kind: FieldKind::Date | FieldKind::Time, .. }) => {}
                InlineKind::Field(Field { kind: FieldKind::PageNumber, .. }) => {}
                InlineKind::Field(field) => inlines(document, &field.result, out),
                InlineKind::Note(id) => blocks(document, &document.notes[id.0 as usize].blocks, out),
                _ => {}
            }
        }
    }
    fn blocks(document: &Document, all: &[Block], out: &mut String) {
        for block in all {
            match block {
                Block::Paragraph(p) => inlines(document, &p.inlines, out),
                Block::Table(table) => {
                    let cells = table.rows.iter().flat_map(|row| &row.cells);
                    cells.for_each(|cell| blocks(document, &cell.blocks, out));
                }
            }
        }
    }
    let mut out = String::new();
    document.sections.iter().for_each(|section| blocks(document, &section.blocks, &mut out));
    out
}

fn sorted(letters: &str) -> String {
    let mut all: Vec<char> = letters.chars().collect();
    all.sort_unstable();
    all.into_iter().collect()
}

fn has_joined(document: &Document) -> bool {
    document.sections.iter().flat_map(|section| &section.blocks).any(|block| match block {
        Block::Table(table) => {
            table.rows.iter().flat_map(|row| &row.cells).any(|cell| cell.join == CellJoin::WithAbove)
        }
        Block::Paragraph(_) => false,
    })
}

/// What WordPerfect makes of a document comes back as it is, however often it is saved.
#[test]
fn what_the_format_has_comes_back() {
    let limits = Limits::default();
    let plain = (CharProps::default(), ParaProps::default());
    let lines = |document: &Document| look(document, &plain.0, &plain.1);
    let (mut unsettled, mut count) = (Vec::new(), 0);
    for seed in seeds(1000) {
        count += 1;
        let notes = seed % 2 == 0;
        let first = document(&mut Random::new(seed), Has { nested_tables: true, notes, ..Has::default() });
        let (file, _) = save(&first, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert_eq!(File::parse(&file).unwrap().to_bytes(), file, "seed {seed}");
        let (second, losses) = open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert!(losses.is_empty(), "seed {seed}: {losses:?}");
        let (mut is, mut was) = (letters(&second), letters(&first));
        if notes || has_joined(&first) {
            // The text of cells that are joined comes together in the first of them, before that of cells beside it, and that of a
            // note where there can be none comes after the text around it.
            (is, was) = (sorted(&is), sorted(&was));
        }
        assert_eq!(is, was, "seed {seed}");
        let (again, losses) = save(&second, &limits).unwrap();
        // Where the header of a first page is not as high as the others, one of them is not in its place, and that is said each time.
        let is_uneven = |loss: &Loss| (loss.what, loss.how) == (What::Header, How::Approximated);
        let has_first = second.sections.iter().any(|section| section.first_page_differs);
        let is_right = losses.iter().all(|loss| has_first && is_uneven(loss));
        let (third, _) = open(&again, &limits).unwrap();
        let (was, is) = (lines(&second), lines(&third));
        if !is_right || was != is {
            println!("seed {seed}: {losses:?}");
            let other = was.iter().zip(&is).find(|(was, is)| was != is);
            other.iter().for_each(|(was, is)| println!("  was {was}\n  is  {is}"));
            unsettled.push(seed);
        }
    }
    // How high headers are is an estimate, which may come out otherwise from what was read. That moves a few of them once more.
    assert!(unsettled.len() * 100 <= count, "{unsettled:?} of {count}");
}

/// A damaged file is read as far as it goes, and what is read can be written.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(2000) {
        let mut random = Random::new(seed);
        let first =
            document(&mut random, Has { nested_tables: false, notes: seed % 2 == 0, ..Has::default() });
        let (file, _) = save(&first, &Limits::default()).unwrap();
        let words: [&[u8]; 6] = [b"\xffWPC", b"\xff\xff\xff\xff", b"\0\0", b"\xdc", b"\xd1\x01", b"\x0a"];
        let data = damage(&mut random, &file, &words);
        let Ok((document, _)) = open(&data, &limits) else { continue };
        match save(&document, &limits) {
            Ok((file, _)) => drop(open(&file, &Limits::default()).unwrap()),
            Err(Error::DoesNotFit(_) | Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
