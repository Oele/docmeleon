//! Random documents, and files that are damaged at random. `DOCMELEON_SEEDS` sets how many, from which seed on
//! `DOCMELEON_FROM` does.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use docmeleon_core::{Color, Error, Length, Limits, Losses, Unit};
use docmeleon_docx::{File, open};
use docmeleon_testing::{Has, Random, check_xml, damage, document, look};
use docmeleon_text::*;

const HAS: Has = Has { nested_tables: true, notes: true, today: true, kerning_from: true, other_fonts: true };

/// Writes a document, and looks whether every program can open what comes of it.
fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    let saved = docmeleon_docx::save(document, limits)?;
    let file = File::parse(&saved.0, limits)?;
    for name in file.names(limits)?.iter().filter(|name| name.ends_with(".xml") || name.ends_with(".rels")) {
        let part = file.part(name, limits)?.unwrap();
        check_xml(std::str::from_utf8(&part).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"));
    }
    Ok(saved)
}

fn plain() -> (CharProps, ParaProps) {
    let zero = Some(Length::ZERO);
    let chars = CharProps {
        font: Some("Times New Roman".into()),
        size: Some(Length::points(10)),
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        outline: Some(false),
        shadow: Some(false),
        capitals: Some(Capitals::None),
        hidden: Some(false),
        color: Some(Color::Auto),
        background: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: zero,
        kerning: zero,
        ..CharProps::default()
    };
    let paras = ParaProps {
        alignment: Some(Alignment::Left),
        left: zero,
        right: zero,
        first_line: zero,
        above: zero,
        below: zero,
        none_between_same: Some(false),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        keep_together: Some(false),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        widow_control: Some(true),
        outline_level: Some(0),
        right_to_left: Some(false),
        borders: Some(Borders::default()),
        background: Some(Color::Auto),
        hyphenation: Some(false),
    };
    (chars, paras)
}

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

/// A random document with only what a .docx can have.
fn fitting(seed: u64) -> Document {
    let mut document = document(&mut Random::new(seed), HAS);
    fit(&mut document);
    document
}

/// Makes of a document what Word can have of it.
fn fit(document: &mut Document) {
    document.default_tab.get_or_insert(Length::points(36));
    if document.endnotes.again == NumbersAgain::Page {
        document.endnotes.again = NumbersAgain::Never;
    }
    chars(&mut document.default_chars);
    paras(&mut document.default_paras);
    for style in &mut document.styles {
        chars(&mut style.chars);
        paras(&mut style.paras);
    }
    for level in document.lists.iter_mut().flat_map(|list| &mut list.levels) {
        chars(&mut level.chars);
    }
    for picture in &mut document.pictures {
        let start: &[u8] = match picture.kind {
            PictureKind::Png => b"\x89PNG\r\n\x1a\n",
            PictureKind::Jpeg => &[0xff, 0xd8, 0xff, 0xe0],
            PictureKind::Pict => &[0, 0, 0, 0, 0, 0, 0, 72, 0, 72, 0, 0x11, 2, 0xff],
            PictureKind::Wmf => &[1, 0, 9, 0],
            PictureKind::Dib => &[40, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 24, 0],
            _ => &[1, 0, 0, 0],
        };
        let mut data = [start, &picture.data].concat();
        if picture.kind == PictureKind::Emf {
            data.resize(60, 7);
            data[40..44].copy_from_slice(b" EMF");
        }
        picture.data = data.into();
    }
    for section in &mut document.sections {
        blocks(&mut section.blocks, None, false);
        for bands in [&mut section.headers, &mut section.footers] {
            for own in [&mut bands.other, &mut bands.first, &mut bands.even].into_iter().flatten() {
                blocks(own, None, false);
            }
        }
    }
    for note in &mut document.notes {
        blocks(&mut note.blocks, note.mark.as_ref(), false);
    }
    lists_by_use(document);
}

fn chars(props: &mut CharProps) {
    // Letters in it are signs there.
    if props.font.as_deref() == Some("Symbol") {
        props.font = Some("Geneva".into());
    }
    props.size = props.size.map(|size| size.max(Length::points(1)));
}

fn line(border: &mut Option<Border>) {
    if let Some(border) = border {
        let unit = Unit::per_inch(8 * 72);
        border.width = Length::new(border.width.in_units(unit).max(2), unit);
    }
}

fn sides(sides: &mut Sides<Option<Border>>) {
    [&mut sides.top, &mut sides.right, &mut sides.bottom, &mut sides.left].into_iter().for_each(line);
}

fn paras(props: &mut ParaProps) {
    for tab in props.tabs.iter_mut().flatten() {
        if tab.leader == TabLeader::Equals {
            tab.leader = TabLeader::Hyphens;
        }
    }
    if let Some(borders) = &mut props.borders {
        sides(&mut borders.sides);
        line(&mut borders.between);
    }
}

/// `mark` is that of the note that they are in.
fn blocks(all: &mut Vec<Block>, mark: Option<&Arc<str>>, is_in_table: bool) {
    for (i, block) in all.iter_mut().enumerate() {
        match block {
            Block::Paragraph(p) => {
                paras(&mut p.props);
                chars(&mut p.mark);
                if let Some(label) = &mut p.label {
                    inlines(&mut label.inlines);
                }
                inlines(&mut p.inlines);
                if let Some(mark) = mark {
                    let is_place = |i: &Inline| matches!(i.kind, InlineKind::Bookmark(_));
                    let first =
                        p.inlines.iter().position(|i| !is_place(i)).filter(|_| i == 0 && !is_in_table);
                    numbers_as_text(&mut p.inlines, mark, first);
                }
            }
            Block::Table(table) => {
                for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                    sides(&mut cell.borders);
                    blocks(&mut cell.blocks, mark, true);
                }
                join(table);
            }
        }
    }
    if matches!(all.last(), Some(Block::Table(_))) {
        all.push(Block::Paragraph(Paragraph::default()));
    }
}

/// The number of a note with a mark of its own is text, but for the one it begins with.
fn numbers_as_text(inlines: &mut [Inline], mark: &Arc<str>, first: Option<usize>) {
    for (at, inline) in inlines.iter_mut().enumerate() {
        match &mut inline.kind {
            InlineKind::NoteNumber if Some(at) != first => inline.kind = InlineKind::Text(mark.to_string()),
            InlineKind::Field(field) => numbers_as_text(&mut field.result, mark, None),
            _ => {}
        }
    }
}

fn inlines(all: &mut Vec<Inline>) {
    for inline in all.iter_mut() {
        chars(&mut inline.props);
        match &mut inline.kind {
            InlineKind::Text(text) if text.contains('\u{f021}') => *text = text.replace('a', "\u{f061}"),
            InlineKind::Picture(placed) => {
                for side in [&mut placed.width, &mut placed.height] {
                    side.get_or_insert(Length::points(50));
                }
                placed.description = placed.description.take().filter(|text| !text.trim().is_empty());
            }
            InlineKind::Field(field) => {
                inlines(&mut field.result);
                let is_place = |inline: &&Inline| matches!(inline.kind, InlineKind::Bookmark(_));
                let first = field.result.iter().find(|inline| !is_place(inline));
                if let Some(first) = first.or(field.result.first()) {
                    (inline.style, inline.props) = (first.style, first.props.clone());
                }
            }
            _ => {}
        }
    }
    // A link without a text is none.
    let is_empty = |field: &Field| matches!(field.kind, FieldKind::Link(_)) && field.result.is_empty();
    all.retain(|inline| !matches!(&inline.kind, InlineKind::Field(field) if is_empty(field)));
}

/// Cells are one with those above them only if these are there and as wide, and then all their text is in the first.
fn join(table: &mut Table) {
    let edges = |row: &Row| -> Vec<Length> {
        let ends = row.cells.iter().scan(row.left, |at, cell| {
            *at = *at + cell.width;
            Some(*at)
        });
        std::iter::once(row.left).chain(ends).collect()
    };
    let mut above: Vec<((Length, Length), (usize, usize))> = Vec::new();
    for r in 0..table.rows.len() {
        let edges = edges(&table.rows[r]);
        let mut places = Vec::new();
        for c in 0..table.rows[r].cells.len() {
            let ends = (edges[c], edges[c + 1]);
            let cell = &mut table.rows[r].cells[c];
            let found = above.iter().find(|(over, _)| *over == ends).map(|(_, place)| *place);
            let place = found.filter(|_| cell.join == CellJoin::WithAbove);
            let mut moved = Vec::new();
            if place.is_some() {
                let is_shown = |block: &Block| match block {
                    Block::Paragraph(p) => !p.is_empty(),
                    Block::Table(_) => true,
                };
                let own = std::mem::replace(&mut cell.blocks, vec![Block::Paragraph(Paragraph::default())]);
                if own.iter().any(is_shown) {
                    moved = own;
                }
            } else {
                cell.join = CellJoin::None;
            }
            if let Some((r, c)) = place {
                let first = &mut table.rows[r].cells[c];
                first.join = CellJoin::First;
                first.blocks.append(&mut moved);
            }
            places.push((ends, place.unwrap_or((r, c))));
        }
        above = places;
    }
}

/// Numbers the lists as they come, without those that nothing is an item of.
fn lists_by_use(document: &mut Document) {
    struct Used(HashMap<ListId, ListId>);
    impl Used {
        fn item(&mut self, item: &mut Option<Item>) {
            if let Some(item) = item {
                let next = ListId(self.0.len() as u32);
                item.list = *self.0.entry(item.list).or_insert(next);
            }
        }

        fn blocks(&mut self, blocks: &mut [Block]) {
            for block in blocks {
                match block {
                    Block::Paragraph(p) => {
                        p.label.iter_mut().for_each(|label| self.item(&mut label.item));
                    }
                    Block::Table(table) => {
                        let cells = table.rows.iter_mut().flat_map(|row| &mut row.cells);
                        cells.for_each(|cell| self.blocks(&mut cell.blocks));
                    }
                }
            }
        }
    }
    let mut used = Used(HashMap::new());
    document.styles.iter_mut().for_each(|style| used.item(&mut style.item));
    for section in &mut document.sections {
        used.blocks(&mut section.blocks);
        for bands in [&mut section.headers, &mut section.footers] {
            for own in [&mut bands.other, &mut bands.first, &mut bands.even].into_iter().flatten() {
                used.blocks(own);
            }
        }
    }
    document.notes.iter_mut().for_each(|note| used.blocks(&mut note.blocks));
    let mut order: Vec<(ListId, ListId)> = used.0.into_iter().map(|(was, now)| (now, was)).collect();
    order.sort_unstable();
    let lists = order.into_iter().map(|(_, was)| document.lists[was.0 as usize].clone()).collect();
    document.lists = lists;
}

#[test]
fn random_documents_come_back() {
    seeds(400, |seed| {
        let was = fitting(seed);
        let (bytes, lost) = save(&was, &Limits::default()).unwrap();
        assert!(lost.is_empty(), "seed {seed} written: {lost:?}");
        let (mut now, lost) = open(&bytes, &Limits::default()).unwrap();
        assert!(lost.is_empty(), "seed {seed} read: {lost:?}");
        rounded(&mut now);
        lists_by_use(&mut now);
        compare(&was, &now, &format!("seed {seed}"));
        // And what is read does not change any more.
        let (mut again, _) = open(&save(&now, &Limits::default()).unwrap().0, &Limits::default()).unwrap();
        rounded(&mut again);
        lists_by_use(&mut again);
        compare(&now, &again, &format!("seed {seed}, saved again"));
    });
}

/// What is cut off of pictures is there as a part of the whole. Here it is in whole twips again, which it was.
fn rounded(document: &mut Document) {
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
    fn inlines(all: &mut [Inline]) {
        for inline in all {
            match &mut inline.kind {
                InlineKind::Picture(placed) => {
                    let Sides { top, right, bottom, left } = &mut placed.crop;
                    for side in [top, right, bottom, left] {
                        *side = Length::twips(side.in_units(Unit::TWIP));
                    }
                }
                InlineKind::Field(field) => inlines(&mut field.result),
                _ => {}
            }
        }
    }
    for section in &mut document.sections {
        blocks(&mut section.blocks);
        for bands in [&mut section.headers, &mut section.footers] {
            let all = [&mut bands.other, &mut bands.first, &mut bands.even];
            all.into_iter().flatten().for_each(|own| blocks(own));
        }
    }
    document.notes.iter_mut().for_each(|note| blocks(&mut note.blocks));
}

/// What means something in the parts of a .docx.
const PIECES: &[&[u8]] = &[
    b"<w:p>",
    b"</w:p>",
    b"<w:tbl>",
    b"</w:tbl>",
    b"<w:tr>",
    b"<w:tc>",
    b"</w:tc>",
    b"<w:vMerge/>",
    b"<w:gridSpan w:val=\"900000000\"/>",
    b"<w:gridBefore w:val=\"63\"/>",
    b"<w:r>",
    b"</w:r>",
    b"<w:t>",
    b"<w:fldChar w:fldCharType=\"begin\"/>",
    b"<w:fldChar w:fldCharType=\"separate\"/>",
    b"<w:fldChar w:fldCharType=\"end\"/>",
    b"<w:instrText>PAGE</w:instrText>",
    b"<w:hyperlink w:anchor=\"a\">",
    b"<w:numPr><w:ilvl w:val=\"99\"/><w:numId w:val=\"1\"/></w:numPr>",
    b"<w:basedOn w:val=\"NoStyle\"/>",
    b"<w:sectPr/>",
    b"<w:footnoteReference w:id=\"1\"/>",
    b"<w:bookmarkEnd w:id=\"0\"/>",
    b"<mc:AlternateContent>",
    b"<m:oMath>",
    b" w:val=\"-2147483648\"",
    b"<!--",
    b"<![CDATA[",
    b"&#x10ffff;",
    b"&",
    b"\"",
    b">",
    b"/>",
];

#[test]
fn damaged_files_do_no_harm() {
    let limits = Limits { memory: 64 << 20, work: 50_000_000, depth: 100 };
    let whole: Vec<Vec<(String, Vec<u8>)>> = (0..200)
        .map(|seed| {
            let bytes = save(&document(&mut Random::new(seed), HAS), &Limits::default()).unwrap().0;
            let file = File::parse(&bytes, &limits).unwrap();
            let names = file.names(&limits).unwrap();
            let part = |name: String| {
                let data = file.part(&name, &limits).unwrap().unwrap();
                (name, data)
            };
            names.into_iter().map(part).collect()
        })
        .collect();
    seeds(1000, |seed| {
        let mut random = Random::new(seed ^ 0xdead_beef);
        // In what the parts say, which would be damage to all that is packed if it were done to the file.
        let mut parts = whole[seed as usize % whole.len()].clone();
        for _ in 0..=random.below(3) {
            let at = random.below(parts.len());
            parts[at].1 = damage(&mut random, &parts[at].1, PIECES);
        }
        if random.one_in(10) {
            parts.remove(random.below(parts.len()));
        }
        let file = File::from_parts(parts.iter().map(|(name, data)| (&name[..], &data[..]))).unwrap();
        let mut bytes = file.to_bytes();
        if random.one_in(5) {
            bytes = damage(&mut random, &bytes, &[b"PK\x01\x02", b"PK\x03\x04", b"PK\x05\x06"]);
        }
        let file = match File::parse(&bytes, &limits) {
            Ok(file) => file,
            Err(Error::NotThisFormat | Error::Protected | Error::Limit(_)) => return,
            Err(error) => panic!("seed {seed}: {error}"),
        };
        let was = match docmeleon_docx::read(&file, &limits) {
            Ok((document, _)) => document,
            Err(Error::NotThisFormat | Error::Protected | Error::Limit(_)) => return,
            Err(error) => panic!("seed {seed}: {error}"),
        };
        // Whatever came out of it can be written, and then does not change any more.
        let (bytes, _) = save(&was, &Limits::default()).unwrap();
        let (mut now, _) = open(&bytes, &Limits::default()).unwrap();
        let (bytes, _) = save(&now, &Limits::default()).unwrap();
        let (mut again, _) = open(&bytes, &Limits::default()).unwrap();
        for document in [&mut now, &mut again] {
            rounded(document);
            lists_by_use(document);
        }
        compare(&now, &again, &format!("seed {seed}"));
    });
}
