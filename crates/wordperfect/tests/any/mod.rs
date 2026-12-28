//! What the random tests have in common: from which seeds they go, and what holds for every file, however damaged it is.

#![allow(dead_code, unreachable_pub, reason = "a module of tests, of which each uses some")]

use docmeleon_core::{Color, Error, Length, Limits, Losses};
use docmeleon_testing::Random;
use docmeleon_text::*;

/// What opens a file.
pub type Open = fn(&[u8], &Limits) -> Result<(Document, Losses), Error>;

/// The seeds: so many, or as many as `DOCMELEON_SEEDS` says, from the one on that `DOCMELEON_FROM` says.
pub fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Looks whether a document is whole, and says about how much memory it takes: without what its parts have in common.
pub fn weigh(document: &Document) -> usize {
    let sizes = document.pictures.iter().map(|picture| size_of::<Picture>() + picture.data.len());
    let mut size = sizes.sum::<usize>() + document.notes.len() * size_of::<Note>();
    assert!(!document.sections.is_empty());
    for section in &document.sections {
        assert!(section.columns.count > 0);
        let Page { width, height, margins, .. } = section.page;
        assert!([width, height, margins.left, margins.right].iter().all(|&side| side >= Length::ZERO));
        let bands =
            [&section.headers, &section.footers].map(|bands| [&bands.other, &bands.first, &bands.even]);
        let bands = bands.iter().flatten().filter_map(|band| band.as_deref());
        size += bands.map(|blocks| weigh_blocks(document, blocks)).sum::<usize>();
        size += size_of::<Section>() + weigh_blocks(document, &section.blocks);
    }
    check_items(document);
    size += document.styles.iter().map(|style| size_of::<Style>() + style.name.len()).sum::<usize>();
    size += document.lists.iter().map(|list| size_of_val(&list.levels[..])).sum::<usize>();
    size + document.notes.iter().map(|note| weigh_blocks(document, &note.blocks)).sum::<usize>()
}

/// Whether what the items of lists show is what the lists make of them, and looks so.
pub fn check_items(document: &Document) {
    fn check(document: &Document, blocks: &[Block], counter: &mut Counter) {
        for block in blocks {
            let p = match block {
                Block::Paragraph(p) => p,
                Block::Table(table) => {
                    let cells = table.rows.iter().flat_map(|row| &row.cells);
                    cells.for_each(|cell| check(document, &cell.blocks, counter));
                    continue;
                }
            };
            let Some(label) = &p.label else { continue };
            let item = label.item.expect("an item");
            let list = &document.lists[item.list.0 as usize];
            counter.count(list, item).expect("a level");
            let shows = counter.show(list, item, &p.mark, None);
            let kinds = |all: &[Inline]| all.iter().map(|inline| inline.kind.clone()).collect::<Vec<_>>();
            assert_eq!(kinds(&shows), kinds(&label.inlines));
            let look = |inline: &Inline| {
                let look = document.chars_at(&inline.props, inline.style, p.style);
                let background = look.background.filter(|&color| color != Color::Auto);
                CharProps { hidden: look.hidden.filter(|&hidden| hidden), background, ..look }
            };
            assert_eq!(look(&shows[0]), look(&label.inlines[0]));
        }
    }
    let mut counter = Counter::new();
    document.sections.iter().for_each(|section| check(document, &section.blocks, &mut counter));
    let bands = document.sections.iter().flat_map(|section| [&section.headers, &section.footers]);
    let bands = bands.flat_map(|bands| [&bands.other, &bands.first, &bands.even]).flatten();
    for blocks in bands.chain(document.notes.iter().map(|note| &note.blocks)) {
        check(document, blocks, &mut Counter::new());
    }
}

/// Whether this is a style of the document, and of this kind.
fn is_style(document: &Document, id: Option<StyleId>, kind: StyleKind) -> bool {
    id.is_none_or(|id| document.style(id).is_some_and(|style| style.kind == kind))
}

pub fn weigh_blocks(document: &Document, blocks: &[Block]) -> usize {
    assert!(!blocks.is_empty());
    let weigh_inline = |inline: &Inline| match &inline.kind {
        _ if !is_style(document, inline.style, StyleKind::Character) => panic!("{:?}", inline.style),
        InlineKind::Text(text) => {
            assert!(!text.is_empty() && !text.contains(char::is_control), "{text:?}");
            text.len()
        }
        InlineKind::Note(id) => {
            assert!((id.0 as usize) < document.notes.len());
            0
        }
        InlineKind::Picture(placed) => {
            assert!((placed.picture.0 as usize) < document.pictures.len());
            0
        }
        _ => 0,
    };
    let weigh_block = |block: &Block| match block {
        Block::Paragraph(p) => {
            let tabs = p.props.tabs.as_deref().unwrap_or_default();
            assert!(tabs.is_sorted_by(|a, b| a.position < b.position));
            assert!(tabs.iter().all(|tab| tab.position > Length::ZERO));
            assert!(is_style(document, p.style, StyleKind::Paragraph));
            let inlines = [p.typed_label(), &p.inlines[..]];
            size_of_val(tabs)
                + inlines.map(size_of_val).iter().sum::<usize>()
                + inlines.into_iter().flatten().map(weigh_inline).sum::<usize>()
        }
        Block::Table(table) => {
            assert!(!table.rows.is_empty());
            let cells = table.rows.iter().flat_map(|row| {
                assert!(!row.cells.is_empty());
                &row.cells
            });
            let cells = cells.map(|cell| size_of::<Cell>() + weigh_blocks(document, &cell.blocks));
            size_of_val(&table.rows[..]) + cells.sum::<usize>()
        }
    };
    size_of_val(blocks) + blocks.iter().map(weigh_block).sum::<usize>()
}

/// Opens a file that may be damaged. It is read as far as it goes, and what comes of it was paid for.
pub fn open_any(open: Open, data: &[u8], name: &dyn std::fmt::Display) {
    let limits = Limits { memory: 64 << 20, work: 1 << 26, depth: 60 };
    match open(data, &limits) {
        Ok((document, _)) => {
            // But for the section that every document has.
            let memory = (weigh(&document) - size_of::<Section>()) as u64;
            let error = open(data, &Limits { memory: memory - 1, ..limits }).map(|_| ());
            assert!(matches!(error, Err(Error::Limit(_))), "{name}: {memory} bytes were not paid for");
        }
        Err(Error::Limit(_)) => {}
        Err(e) => panic!("{name}: {e}"),
    }
}

pub fn bytes(random: &mut Random, len: usize) -> Vec<u8> {
    match random.below(4) {
        0 => vec![random.of(&[0, 1, 0xff]); len],
        // Numbers that are not large.
        1 => (0..len)
            .map(|i| if i % 2 == 0 { random.number() as u8 } else { random.below(12) as u8 })
            .collect(),
        _ => (0..len).map(|_| random.number() as u8).collect(),
    }
}

/// With less than it takes a file gives an error, and never a document with less in it.
pub fn small_limits(open: Open, files: &[Vec<u8>]) {
    for (i, data) in files.iter().enumerate() {
        let whole = open(data, &Limits::default()).expect("a document");
        let mut worked = [false; 3];
        for step in 0..60 {
            let less = 1u64 << (step / 3);
            let all = Limits::default();
            let limits = [
                Limits { memory: less + step, ..all },
                Limits { work: less + step, ..all },
                Limits { depth: step as u32, ..all },
            ];
            for (limits, worked) in limits.iter().zip(&mut worked) {
                match open(data, limits) {
                    Ok(document) => {
                        assert!(document == whole, "file {i} {limits:?}");
                        *worked = true;
                    }
                    Err(Error::Limit(_)) => assert!(!*worked, "file {i} {limits:?}"),
                    Err(e) => panic!("file {i} {limits:?}: {e}"),
                }
            }
        }
        assert_eq!(worked, [true; 3], "file {i}");
    }
}
