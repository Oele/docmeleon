//! Random documents and damaged files. `DOCMELEON_SEEDS` says how many of each, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Has, Random, damage, document, look};
use docmeleon_text::*;
use docmeleon_wordstar::{File, open, save};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// The letters of a document that WordStar can have, without spaces and digits: those may come or go with a tab, a note or a
/// field.
fn letters(document: &Document) -> String {
    let mut out = String::new();
    // That sign is in no set of WordStar's.
    let mut add = |text: &str| out.extend(text.replace('€', "EUR").chars().filter(char::is_ascii_alphabetic));
    fn inlines(all: &[Inline], add: &mut dyn FnMut(&str)) {
        for inline in all {
            match &inline.kind {
                InlineKind::Text(text) => add(text),
                InlineKind::Field(field) => inlines(&field.result, add),
                _ => {}
            }
        }
    }
    fn blocks(all: &[Block], add: &mut dyn FnMut(&str)) {
        for block in all {
            match block {
                Block::Paragraph(p) => inlines(&p.inlines, add),
                Block::Table(table) => {
                    table.rows.iter().flat_map(|row| &row.cells).for_each(|cell| blocks(&cell.blocks, add));
                }
            }
        }
    }
    document.sections.iter().for_each(|section| blocks(&section.blocks, &mut add));
    out
}

/// What WordStar makes of a document comes back as it is, however often it is saved.
#[test]
fn what_the_format_has_comes_back() {
    let limits = Limits::default();
    let plain = (CharProps::default(), ParaProps::default());
    let lines = |document: &Document| look(document, &plain.0, &plain.1);
    for seed in seeds(1000) {
        let notes = seed % 2 == 0;
        let first = document(&mut Random::new(seed), Has { nested_tables: true, notes, ..Has::default() });
        let (file, _) = save(&first, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let (second, losses) = open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert!(losses.is_empty(), "seed {seed}: {losses:?}");
        if !notes {
            assert_eq!(letters(&second), letters(&first), "seed {seed}");
        }
        let (again, losses) = save(&second, &limits).unwrap();
        assert!(losses.is_empty(), "seed {seed}: {losses:?}");
        let (third, _) = open(&again, &limits).unwrap();
        assert_eq!(save(&third, &limits).unwrap().0, again, "seed {seed}");
        let (was, is) = (lines(&second), lines(&third));
        for (was, is) in was.iter().zip(&is) {
            assert_eq!(was, is, "seed {seed}");
        }
        assert_eq!(was.len(), is.len(), "seed {seed}");
    }
}

/// A damaged file is read as far as it goes, and what is read can be written.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let first = document(&mut random, Has { nested_tables: false, notes: false, ..Has::default() });
        let (file, _) = save(&first, &Limits::default()).unwrap();
        let data = damage(
            &mut random,
            &file,
            &[
                b"\x1d",
                b"\x8d\n",
                b"\xff\xff",
                b"\x1a",
                b"\n.co 8\r\n",
                b"\n.pn 3\r\n",
                b"\n.pa\r\n",
                b"\x1b",
                b"\r",
            ],
        );
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok((document, _)) => match save(&document, &limits) {
                Ok((file, _)) => drop(open(&file, &Limits::default()).unwrap()),
                Err(Error::DoesNotFit(_) | Error::Limit(_)) => {}
                Err(e) => panic!("seed {seed}: {e}"),
            },
            Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
