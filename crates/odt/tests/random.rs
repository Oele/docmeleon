//! Random documents, and files that are damaged at random. `DOCMELEON_SEEDS` sets how many, from which seed on
//! `DOCMELEON_FROM` does.

mod tame;

use std::panic::{AssertUnwindSafe, catch_unwind};

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_odt::{File, open};
use docmeleon_testing::{Has, Random, check_xml, damage, document, look};
use docmeleon_text::*;
use tame::{letters, plain, tame};

const HAS: Has =
    Has { nested_tables: true, notes: true, today: true, kerning_from: false, other_fonts: false };

/// Writes a document, and looks whether every program can open what comes of it.
fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    let saved = docmeleon_odt::save(document, limits)?;
    for part in
        File::parse(&saved.0, limits)?.parts(limits)?.iter().filter(|part| part.name.ends_with(".xml"))
    {
        let xml = std::str::from_utf8(&part.data).unwrap();
        check_xml(xml).unwrap_or_else(|error| panic!("{}: {error}", part.name));
    }
    Ok(saved)
}

/// Things that mean something, where they do not belong.
const PIECES: &[&[u8]] = &[
    b"<",
    b">",
    b"/>",
    b"</text:p>",
    b"<text:p>",
    b"</text:span>",
    b"<text:list><text:list-item>",
    b"</text:list>",
    b"<text:list-header>",
    b"<text:s text:c=\"99999999999\"/>",
    b"<text:s text:c=\"70000\"/>",
    b"<text:tab/>",
    b" text:c=\"4\"",
    b" table:number-columns-repeated=\"4000000000\"",
    b" table:number-rows-repeated=\"4000000000\"",
    b" table:number-rows-spanned=\"3\"",
    b" table:number-columns-spanned=\"3\"",
    b"<table:covered-table-cell/>",
    b"<table:table-row>",
    b"</table:table-row>",
    b"</table:table>",
    b"<table:table><table:table-column/>",
    b"<table:table-header-rows>",
    b"<text:note><text:note-body>",
    b"</text:note-body></text:note>",
    b"<text:section>",
    b"</text:section>",
    b"<draw:frame><draw:text-box>",
    b"<draw:custom-shape><text:p>x</text:p></draw:custom-shape>",
    b"<office:annotation><text:p>x</text:p></office:annotation>",
    b"<text:a xlink:href=\"x\">",
    b"<text:h text:outline-level=\"99\">",
    b" text:style-name=\"P1\"",
    b" text:style-name=\"List_1\"",
    b" style:parent-style-name=\"P1\"",
    b" style:name=\"P1\"",
    b" style:list-style-name=\"List_1\"",
    b" style:master-page-name=\"Page_2\"",
    b" style:next-style-name=\"Page_2\"",
    b" text:level=\"0\"",
    b" text:level=\"77\"",
    b" text:start-value=\"4294967295\"",
    b" fo:font-size=\"300%\"",
    b" fo:font-size=\"0pt\"",
    b" fo:margin-left=\"99999999999in\"",
    b" fo:column-count=\"65535\"",
    b" fo:line-height=\"0%\"",
    b" style:text-position=\"-9999999% 0%\"",
    b"&amp;",
    b"&lt",
    b"&#x0;",
    b"<!--",
    b"]]>",
    b"<![CDATA[",
];

fn compare(one: &Document, other: &Document, about: &str) {
    if one == other {
        return;
    }
    let (chars, paras) = plain();
    let (one, other) = (look(one, &chars, &paras), look(other, &chars, &paras));
    if let Some(i) = (0..one.len().max(other.len())).find(|&i| one.get(i) != other.get(i)) {
        let line = |all: &[String]| all.get(i).cloned().unwrap_or_default();
        let (one, other) = (line(&one), line(&other));
        let at = one.bytes().zip(other.bytes()).take_while(|(a, b)| a == b).count().saturating_sub(120);
        let part = |s: &str| s.bytes().skip(at).take(360).map(char::from).collect::<String>();
        panic!("{about}, line {i}:\n  was: …{}\n  now: …{}", part(&one), part(&other));
    }
}

/// Tries seeds on some threads, and tells which one failed first.
fn seeds(count: u64, test: impl Fn(u64) + Sync) {
    let set = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let (from, count) = (set("DOCMELEON_FROM").unwrap_or(0), set("DOCMELEON_SEEDS").unwrap_or(count));
    let test = &test;
    let failed = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..3)
            .map(|k| {
                scope.spawn(move || {
                    (from..from + count)
                        .filter(|seed| seed % 3 == k)
                        .find(|&seed| catch_unwind(AssertUnwindSafe(|| test(seed))).is_err())
                })
            })
            .collect();
        threads.into_iter().filter_map(|thread| thread.join().unwrap()).min()
    });
    assert_eq!(failed, None, "the seed that failed first");
}

#[test]
fn random_documents_come_back() {
    seeds(1000, |seed| {
        let was = tame(&document(&mut Random::new(seed), HAS));
        let (bytes, lost) = save(&was, &Limits::default()).unwrap();
        assert!(lost.is_empty(), "seed {seed} written: {lost:?}");
        let (now, lost) = open(&bytes, &Limits::default()).unwrap();
        assert!(lost.is_empty(), "seed {seed} read: {lost:?}");
        compare(&was, &now, &format!("seed {seed}"));
        // And what is read does not change any more.
        let (again, _) = open(&save(&now, &Limits::default()).unwrap().0, &Limits::default()).unwrap();
        assert!(now == again, "seed {seed}: changes when it is saved again");
    });
}

/// The letters of the text itself, whatever order they are in, without spaces.
fn all_letters(document: &Document) -> String {
    fn blocks(document: &Document, all: &[Block], out: &mut String) {
        for block in all {
            match block {
                Block::Paragraph(p) => {
                    letters(&p.inlines, out);
                    for inline in &p.inlines {
                        if let InlineKind::Note(id) = inline.kind {
                            blocks(document, &document.notes[id.0 as usize].blocks, out);
                        }
                    }
                }
                Block::Table(table) => {
                    let cells = table.rows.iter().flat_map(|row| &row.cells);
                    cells.for_each(|cell| blocks(document, &cell.blocks, out));
                }
            }
        }
    }
    let mut out = String::new();
    document.sections.iter().for_each(|section| blocks(document, &section.blocks, &mut out));
    let mut all: Vec<char> = out.chars().filter(|c| *c != ' ').collect();
    all.sort_unstable();
    all.into_iter().collect()
}

/// Leaves out the numbers of notes: where they do not belong they become text.
fn without_numbers(document: &mut Document) {
    fn blocks(all: &mut [Block]) {
        for block in all {
            match block {
                Block::Paragraph(p) => inlines(&mut p.inlines),
                Block::Table(table) => {
                    let cells = table.rows.iter_mut().flat_map(|row| &mut row.cells);
                    cells.for_each(|cell| blocks(&mut cell.blocks));
                }
            }
        }
    }
    fn inlines(all: &mut Vec<Inline>) {
        all.retain(|inline| !matches!(inline.kind, InlineKind::NoteNumber));
        for inline in all {
            if let InlineKind::Field(field) = &mut inline.kind {
                inlines(&mut field.result);
            }
        }
    }
    document.sections.iter_mut().for_each(|section| blocks(&mut section.blocks));
    document.notes.iter_mut().for_each(|note| blocks(&mut note.blocks));
}

#[test]
fn letters_are_kept_whatever_a_document_has() {
    seeds(400, |seed| {
        let mut was = document(&mut Random::new(seed), HAS);
        without_numbers(&mut was);
        let (bytes, _) = save(&was, &Limits::default()).unwrap();
        let (now, lost) = open(&bytes, &Limits::default()).unwrap();
        assert!(lost.is_empty(), "seed {seed} read: {lost:?}");
        assert_eq!(all_letters(&was), all_letters(&now), "seed {seed}");
        let (again, _) = open(&save(&now, &Limits::default()).unwrap().0, &Limits::default()).unwrap();
        compare(&now, &again, &format!("seed {seed}, saved again"));
    });
}

#[test]
fn damaged_files_do_no_harm() {
    let limits = Limits { memory: 64 << 20, work: 50_000_000, depth: 100 };
    let whole: Vec<Vec<u8>> = (0..200)
        .map(|seed| save(&document(&mut Random::new(seed), HAS), &Limits::default()).unwrap().0)
        .collect();
    seeds(2000, |seed| {
        let mut random = Random::new(seed ^ 0xdead_beef);
        let mut bytes = whole[seed as usize % whole.len()].clone();
        if random.one_in(5) {
            bytes = damage(&mut random, &bytes, &[]);
        } else {
            // In the parts, which is where the meaning is.
            let mut parts = File::parse(&bytes, &limits).unwrap().parts(&limits).unwrap();
            for part in parts.iter_mut().filter(|part| part.name.ends_with(".xml")) {
                if random.one_in(2) {
                    part.data = damage(&mut random, &part.data, PIECES);
                }
            }
            bytes = File::from_parts(&parts).unwrap().to_bytes();
        }
        let file = match File::parse(&bytes, &limits) {
            Ok(file) => file,
            Err(Error::NotThisFormat | Error::Limit(_)) => return,
            Err(error) => panic!("seed {seed}: {error}"),
        };
        assert_eq!(file.to_bytes(), bytes, "seed {seed}");
        let was = match docmeleon_odt::read(&file, &limits) {
            Ok((document, _)) => document,
            Err(Error::Limit(_) | Error::Protected | Error::NotThisFormat) => return,
            Err(error) => panic!("seed {seed}: {error}"),
        };
        // Whatever came out of it can be written, and nothing of its text goes away.
        let (bytes, _) = save(&was, &Limits::default()).unwrap();
        let (now, _) = open(&bytes, &Limits::default()).unwrap();
        assert_eq!(all_letters(&was), all_letters(&now), "seed {seed}");
    });
}
