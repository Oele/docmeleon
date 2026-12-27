//! Random documents and damaged files. `DOCMELEON_SEEDS` says how many of each, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, How, Limits, Loss, What};
use docmeleon_testing::{Has, Random, damage, document, look};
use docmeleon_text::*;
use docmeleon_writenow::{File, Version, open, save};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// The letters of a document, without spaces, digits and signs: those may come or go with a tab, a note or a field. A code that only
/// a font can show is another without that font.
fn letters(document: &Document) -> String {
    let mut out = String::new();
    let is_letter =
        |c: char| c.is_ascii_alphabetic() || c > '\u{ff}' && !matches!(c, '\u{f000}'..='\u{f0ff}');
    let mut add = |text: &str| out.extend(text.chars().filter(|&c| is_letter(c)));
    fn inlines(all: &[Inline], add: &mut dyn FnMut(&str)) {
        for inline in all {
            match &inline.kind {
                InlineKind::Text(text) => add(text),
                // The date is that of today.
                InlineKind::Field(Field { kind: FieldKind::Date | FieldKind::Time, .. }) => {}
                InlineKind::Field(Field { kind: FieldKind::PageNumber, .. }) => {}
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

/// Whether a line is of a row more than 10,000 points high. A random picture can be higher than a row can.
fn is_high(line: &str) -> bool {
    let height =
        line.strip_prefix("row ").and_then(|row| row.split("AtLeast(Length(").nth(1)?.split(')').next());
    height.is_some_and(|height| height.parse::<i64>().is_ok_and(|height| height > 10_000 * 12_700))
}

/// Headers can change within a page in WriteNow, and it is not known where a page ends. That is counted.
fn is_mark(loss: &Loss) -> bool {
    (loss.what, loss.how) == (What::Header, How::Approximated)
}

/// What the file has but WriteNow does not show is counted when it is written.
fn is_shown_otherwise(loss: &Loss) -> bool {
    loss.what == What::Character && loss.how != How::Dropped
}

/// A document without space between its paragraphs. It is counted, as WriteNow does not have it.
fn without_space(document: &Document) -> Document {
    fn plain(props: &mut ParaProps) {
        (props.above, props.below, props.none_between_same) = (None, None, None);
    }
    fn blocks(all: &mut [Block]) {
        for block in all {
            match block {
                Block::Paragraph(p) => plain(&mut p.props),
                Block::Table(table) => {
                    table.rows.iter_mut().flat_map(|row| &mut row.cells).for_each(|c| blocks(&mut c.blocks));
                }
            }
        }
    }
    let mut out = document.clone();
    out.styles.iter_mut().for_each(|style| plain(&mut style.paras));
    for section in &mut out.sections {
        blocks(&mut section.blocks);
        for bands in [&mut section.headers, &mut section.footers] {
            for band in [&mut bands.first, &mut bands.even, &mut bands.other].into_iter().flatten() {
                blocks(band);
            }
        }
    }
    out.notes.iter_mut().for_each(|note| blocks(&mut note.blocks));
    out
}

/// What WriteNow makes of a document comes back as it is, however often it is saved.
#[test]
fn what_the_format_has_comes_back() {
    comes_back(Version::New, seeds(1000));
}

#[test]
fn what_version_2_has_comes_back() {
    comes_back(Version::Old, seeds(1000));
}

fn comes_back(version: Version, seeds: std::ops::Range<u64>) {
    let limits = Limits::default();
    let plain = (CharProps::default(), ParaProps::default());
    let lines = |document: &Document| look(document, &plain.0, &plain.1);
    for seed in seeds {
        let notes = seed % 2 == 0;
        let first = document(&mut Random::new(seed), Has { nested_tables: true, notes, ..Has::default() });
        let (file, _) = save(&first, version, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let (second, losses) = open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert!(losses.iter().all(is_mark), "seed {seed}: {losses:?}");
        if !notes {
            let (mut is, mut was) = (letters(&second), letters(&first));
            if has_joined(&first) {
                // The text of cells that are joined comes together in the first of them, before that of cells beside it.
                (is, was) = (sorted(&is), sorted(&was));
            }
            assert_eq!(is, was, "seed {seed}");
        }
        let (_, losses) = save(&without_space(&second), version, &limits).unwrap();
        assert!(losses.iter().all(|l| is_mark(l) || is_shown_otherwise(l)), "seed {seed}: {losses:?}");
        let (again, _) = save(&second, version, &limits).unwrap();
        let (third, losses) = open(&again, &limits).unwrap();
        assert!(losses.iter().all(is_mark), "seed {seed}: {losses:?}");
        let (was, is) = (lines(&second), lines(&third));
        if was.iter().any(|line| is_high(line)) {
            continue;
        }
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
        let version = if seed % 2 == 0 { Version::New } else { Version::Old };
        let (file, _) = save(&first, version, &Limits::default()).unwrap();
        let data = damage(
            &mut random,
            &file,
            &[b"WriteNow", b"\xff\xff\xff\xff", b"\0\0\0\0", b"\x7f\xff", b"\0\x01", b"\r"],
        );
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok((document, _)) => match save(&document, version, &limits) {
                Ok((file, _)) => drop(open(&file, &Limits::default()).unwrap()),
                Err(Error::DoesNotFit(_) | Error::Limit(_)) => {}
                Err(e) => panic!("seed {seed}: {e}"),
            },
            Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
