//! Random documents that are saved, read and saved again. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, How, Length, Limits, Loss, Losses, What};
use docmeleon_testing::{Has, Random, damage, document, look};
use docmeleon_text::*;
use docmeleon_wordperfect::{File, open, save, six};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// The letters of the text with its notes, without spaces, digits and signs: those may come or go with a tab, a note or a field. One with an accent
/// after it is one character in a file, and text that is only shown in capitals has them there. What these fields show is as the program finds it.
fn letters(document: &Document, worked_out: &[FieldKind]) -> String {
    fn add(text: &str, out: &mut String) {
        let mut rest = text.chars().peekable();
        while let Some(c) = rest.next() {
            let has_accent = rest.peek().is_some_and(|next| ('\u{300}'..'\u{370}').contains(next));
            out.extend(Some(c.to_ascii_lowercase()).filter(|c| c.is_ascii_alphabetic() && !has_accent));
        }
    }
    fn inlines(document: &Document, all: &[Inline], worked_out: &[FieldKind], out: &mut String) {
        for inline in all {
            match &inline.kind {
                InlineKind::Text(text) => add(text, out),
                InlineKind::Field(field) if worked_out.contains(&field.kind) => {}
                InlineKind::Field(field) => inlines(document, &field.result, worked_out, out),
                InlineKind::Note(id) => {
                    blocks(document, &document.notes[id.0 as usize].blocks, worked_out, out)
                }
                _ => {}
            }
        }
    }
    fn blocks(document: &Document, all: &[Block], worked_out: &[FieldKind], out: &mut String) {
        for block in all {
            match block {
                Block::Paragraph(p) => inlines(document, &p.inlines, worked_out, out),
                Block::Table(table) => {
                    let cells = table.rows.iter().flat_map(|row| &row.cells);
                    cells.for_each(|cell| blocks(document, &cell.blocks, worked_out, out));
                }
            }
        }
    }
    let mut out = String::new();
    document.sections.iter().for_each(|section| blocks(document, &section.blocks, worked_out, &mut out));
    out
}

fn sorted(letters: &str) -> String {
    let mut all: Vec<char> = letters.chars().collect();
    all.sort_unstable();
    all.into_iter().collect()
}

fn has_joined(document: &Document) -> bool {
    fn is_joined(block: &Block) -> bool {
        let Block::Table(table) = block else { return false };
        let mut cells = table.rows.iter().flat_map(|row| &row.cells);
        cells.any(|cell| cell.join == CellJoin::WithAbove || cell.blocks.iter().any(is_joined))
    }
    document.sections.iter().flat_map(|section| &section.blocks).any(is_joined)
}

type With<T> = Result<(T, Losses), Error>;

/// How the files of a version are opened and saved, and taken apart and put together again.
struct Format {
    open: fn(&[u8], &Limits) -> With<Document>,
    save: fn(&Document, &Limits) -> With<Vec<u8>>,
    again: fn(&[u8]) -> Vec<u8>,
    worked_out: &'static [FieldKind],
}

const FIVE: Format = Format {
    open,
    save,
    again: |data| File::parse(data).unwrap().to_bytes(),
    worked_out: &[FieldKind::Date, FieldKind::Time, FieldKind::PageNumber],
};
const SIX: Format = Format {
    open: six::open,
    save: six::save,
    again: |data| six::File::parse(data).unwrap().to_bytes(),
    worked_out: &[FieldKind::PageNumber, FieldKind::PageCount],
};

#[test]
fn what_the_format_has_comes_back() {
    comes_back(&FIVE);
}

#[test]
fn what_the_later_format_has_comes_back() {
    comes_back(&SIX);
}

/// What WordPerfect makes of a document comes back as it is, however often it is saved.
fn comes_back(Format { open, save, again, worked_out }: &Format) {
    let limits = Limits::default();
    let plain = (CharProps::default(), ParaProps::default());
    let lines = |document: &Document| look(document, &plain.0, &plain.1);
    let (mut unsettled, mut told, mut count) = (Vec::new(), Vec::new(), 0);
    for seed in seeds(1000) {
        count += 1;
        let notes = seed % 2 == 0;
        let first = document(&mut Random::new(seed), Has { nested_tables: true, notes, ..Has::default() });
        let (file, _) = save(&first, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert_eq!(again(&file), file, "seed {seed}");
        let (second, losses) = open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        if !losses.is_empty() {
            println!("seed {seed}, when it is read: {losses:?}");
            told.push(seed);
        }
        let (mut is, mut was) = (letters(&second, worked_out), letters(&first, worked_out));
        if notes || has_joined(&first) {
            // The text of cells that are joined comes together in the first of them, before that of cells beside it, and that of a
            // note where there can be none comes after the text around it.
            (is, was) = (sorted(&is), sorted(&was));
        }
        assert_eq!(is, was, "seed {seed}");
        let (file, losses) = save(&second, &limits).unwrap();
        // Where one header is not as high as those of other pages, one of them is not in its place, and that is said each time.
        let is_uneven = |loss: &Loss| (loss.what, loss.how) == (What::Header, How::Approximated);
        let differ =
            second.even_pages_differ || second.sections.iter().any(|section| section.first_page_differs);
        let is_right = losses.iter().all(|loss| differ && is_uneven(loss));
        let (third, _) = open(&file, &limits).unwrap();
        let (was, is) = (lines(&second), lines(&third));
        if !is_right || was != is {
            println!("seed {seed}: {losses:?}");
            let other = was.iter().zip(&is).find(|(was, is)| was != is);
            other.iter().for_each(|(was, is)| println!("  was {was}\n  is  {is}"));
            unsettled.push(seed);
        }
    }
    // How high headers are is an estimate, which may come out otherwise from what was read. That moves a few of them once more.
    // And a line without anything between a table and a new page is not there the second time.
    assert!(unsettled.len() * 50 <= count, "{unsettled:?} of {count}");
    // Other headers for a page that does not come are told, and so are tab stops of two kinds at one place.
    assert!(told.len() * 1000 <= count, "{told:?} of {count}");
}

#[test]
fn damaged_files() {
    can_be_written(&FIVE);
}

#[test]
fn damaged_later_files() {
    can_be_written(&SIX);
}

/// A damaged file is read as far as it goes, and what is read can be written.
fn can_be_written(Format { open, save, .. }: &Format) {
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

#[test]
fn room_that_paragraphs_share() {
    let limits = Limits::default();
    for Format { open, save, .. } in [&FIVE, &SIX] {
        for (shared_room, expected) in [(true, 12), (false, 18)] {
            let of = |above, below| {
                let [above, below] = [above, below].map(|points| Some(Length::points(points)));
                let props = ParaProps { above, below, ..ParaProps::default() };
                Block::Paragraph(Paragraph {
                    props,
                    inlines: vec![Inline::text("a")],
                    ..Paragraph::default()
                })
            };
            let section = Section { blocks: vec![of(0, 12), of(6, 0)], ..Section::default() };
            let first = Document { sections: vec![section], shared_room, ..Document::default() };
            let (file, losses) = save(&first, &limits).unwrap();
            assert!(losses.is_empty(), "{losses:?}");
            let (second, _) = open(&file, &limits).unwrap();
            let Block::Paragraph(p) = &second.sections[0].blocks[0] else { panic!("no paragraph") };
            let below = p.props.over(&second.default_paras).below;
            assert_eq!(below, Some(Length::points(expected)), "{shared_room}");
        }
    }
}
