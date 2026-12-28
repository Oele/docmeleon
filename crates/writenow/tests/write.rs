//! What a document becomes in a WriteNow file.

use docmeleon_core::{Color, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use docmeleon_writenow::{
    Alignment as Along, Item, Pages, Parts, Ruler, STYLES, Space, Start, Tab, TabKind as Kind, Text, Version,
    open, save, write,
};

fn paragraph(text: &str) -> Paragraph {
    if text.is_empty() {
        return Paragraph::default();
    }
    Paragraph { inlines: vec![Inline::text(text)], ..Paragraph::default() }
}

fn with(text: &str, props: ParaProps) -> Paragraph {
    Paragraph { props, ..paragraph(text) }
}

fn blocks(all: Vec<Paragraph>) -> Vec<Block> {
    all.into_iter().map(Block::Paragraph).collect()
}

fn section(all: Vec<Paragraph>) -> Section {
    Section { blocks: blocks(all), ..Section::default() }
}

fn document(all: Vec<Paragraph>) -> Document {
    Document { sections: vec![section(all)], ..Document::default() }
}

/// Has a look at the parts of the file that a document becomes, and gives what was lost.
fn written(document: &Document, look: impl FnOnce(&Parts<'_>)) -> Losses {
    let limits = Limits::default();
    let (file, losses) = write(document, Version::New, &limits).expect("a file");
    look(&file.parts(&limits).unwrap());
    losses
}

/// The letters of a text, with `[..]` for what is between them, but for looks and rulers.
fn words(text: &Text) -> String {
    let word = |item: &Item| match item {
        Item::Letters(letters) => letters.escape_ascii().to_string(),
        Item::Look(_) | Item::Ruler(_) => String::new(),
        Item::Field(what) => format!("[{what}]"),
        Item::Table(_) => "[table]".to_owned(),
        Item::Cell(_) => "|".to_owned(),
        Item::EndTable => "[/table]".to_owned(),
        other => format!("[{other:?}]"),
    };
    text.items.iter().map(word).collect()
}

fn all_words(texts: &[Text]) -> Vec<String> {
    texts.iter().map(words).collect()
}

fn rulers<'p>(parts: &'p Parts<'_>) -> Vec<&'p Ruler> {
    let ruler = |item: &'p Item| if let Item::Ruler(ruler) = item { Some(ruler) } else { None };
    parts.main.iter().flat_map(|text| &text.items).filter_map(ruler).collect()
}

fn kinds(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn points(n: i64) -> Option<Length> {
    Some(Length::points(n))
}

#[test]
fn nothing_is_lost_of_what_writenow_has() {
    let bold = CharProps { bold: Some(true), font: Some("Times".into()), ..CharProps::default() };
    let mut first = paragraph("Café, ");
    first.inlines.push(Inline { props: bold, ..Inline::text("bold") });
    let right = ParaProps { alignment: Some(Alignment::Right), ..ParaProps::default() };
    let losses = written(&document(vec![first, with("“right”", right)]), |parts| {
        assert_eq!(all_words(&parts.main), ["Caf\\x8e, bold\\r\\xd2right\\xd3\\r"]);
        let looks = parts.main[0].items.iter().filter_map(|item| match item {
            Item::Look(look) => Some((&parts.fonts[usize::from(look.font)].name[..], look.size, look.style)),
            _ => None,
        });
        let looks: Vec<_> = looks.collect();
        assert!(looks.contains(&("Times", 12, 1)), "{looks:?}");
        assert_eq!(rulers(parts).last().unwrap().alignment, Along::Right);
        // Every document has these, and no other.
        assert_eq!(parts.styles.iter().flatten().count(), STYLES.len());
    });
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn characters_that_the_macintosh_has_not() {
    let mut p = paragraph("a\u{200b}→\u{2010}ő€");
    p.inlines[0].props.font = Some("Żółw".into());
    let document = document(vec![p]);
    let losses = written(&document, |parts| {
        // WriteNow shows these, and beside them the file says what they are.
        let shown = parts.main[0].items.iter().filter_map(|item| match item {
            Item::Other { shown, character } => Some((*shown, *character)),
            _ => None,
        });
        let other = |c| (b'?', c);
        assert_eq!(
            shown.collect::<Vec<_>>(),
            [other('\u{200b}'), other('→'), other('\u{2010}'), other('ő'), (0xdb, '€')]
        );
        assert_eq!(parts.fonts.last().unwrap().name, "Żółw");
    });
    let lost = |how, count| (What::Character, how, count);
    let mut kinds = kinds(&losses);
    kinds.sort_by_key(|kind| format!("{kind:?}"));
    // Two of them are in the font's name.
    assert_eq!(kinds, [lost(How::Approximated, 1), lost(How::Replaced, 6)]);
    let limits = Limits::default();
    let (again, losses) = open(&save(&document, Version::New, &limits).unwrap().0, &limits).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    let Block::Paragraph(p) = &again.sections[0].blocks[0] else { panic!("a paragraph") };
    assert_eq!(p.inlines[0].kind, InlineKind::Text("a\u{200b}→\u{2010}ő€".to_owned()));
    assert_eq!(p.inlines[0].props.font.as_deref(), Some("Żółw"));
}

#[test]
fn space_between_paragraphs() {
    let props =
        |above, below| ParaProps { above: points(above), below: points(below), ..ParaProps::default() };
    let mut parted = with("b", props(6, 3));
    parted.inlines.extend([Inline::new(InlineKind::LineBreak), Inline::text("c")]);
    let same = ParaProps { none_between_same: Some(true), ..props(0, 12) };
    let document = document(vec![with("a", props(0, 0)), parted, with("d", same)]);
    let losses = written(&document, |parts| {
        let spaces = parts.main[0].items.iter().filter_map(|item| match item {
            Item::Space(Space { above, below, none_between }) => Some((*above, *below, *none_between)),
            _ => None,
        });
        // In twentieths of a point; what is parted has it around all of it.
        assert_eq!(spaces.collect::<Vec<_>>(), [(120, 0, false), (0, 60, false), (0, 240, true)]);
    });
    // WriteNow does not show it.
    assert!(kinds(&losses).contains(&(What::ParagraphFormat, How::Dropped, 3)), "{losses:?}");
    let limits = Limits::default();
    let (again, _) = open(&save(&document, Version::New, &limits).unwrap().0, &limits).unwrap();
    let spaces = again.sections[0].blocks.iter().map(|block| match block {
        Block::Paragraph(p) => (p.props.above, p.props.below, p.props.none_between_same),
        Block::Table(_) => panic!("no table"),
    });
    let expected = [
        (None, None, None),
        (points(6), None, None),
        (None, points(3), None),
        (None, points(12), Some(true)),
    ];
    assert_eq!(spaces.collect::<Vec<_>>(), expected);
}

#[test]
fn what_writenow_has_not() {
    let mut p = paragraph("a");
    p.inlines[0].props = CharProps {
        capitals: Some(Capitals::Small),
        hidden: Some(true),
        background: Some(Color::Rgb(Rgb::BLACK)),
        language: Some("nl".into()),
        position: Some(Position::Super),
        ..CharProps::default()
    };
    p.props = ParaProps {
        outline_level: Some(1),
        line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))),
        ..ParaProps::default()
    };
    let losses = written(&document(vec![p]), |parts| {
        assert_eq!(all_words(&parts.main), ["a\\r"]);
        // One and a half times a line of 12 points.
        assert!((21..=24).contains(&rulers(parts)[0].spacing), "{:?}", rulers(parts));
    });
    let mut kinds = kinds(&losses);
    kinds.sort_by_key(|kind| format!("{kind:?}"));
    let expected = [
        (What::CharacterFormat, How::Approximated, 1),
        (What::CharacterFormat, How::Dropped, 3),
        (What::Language, How::Dropped, 1),
        (What::ParagraphFormat, How::Approximated, 1),
        (What::ParagraphFormat, How::Dropped, 1),
    ];
    assert_eq!(kinds, expected);
}

#[test]
fn places_count_from_the_edge_of_the_paper() {
    let stop = |at, kind| TabStop { position: Length::points(at), kind, ..TabStop::default() };
    let props = ParaProps {
        left: points(36),
        right: points(18),
        first_line: points(-18),
        line_spacing: Some(LineSpacing::Exactly(Length::points(20))),
        tabs: Some(vec![stop(72, TabKind::Center), stop(144, TabKind::Decimal)]),
        ..ParaProps::default()
    };
    let mut p = with("a", props);
    p.inlines.push(Inline::new(InlineKind::Tab));
    let document = Document { default_tab: points(36), ..document(vec![p]) };
    let losses = written(&document, |parts| {
        let Ruler { left, right, first, spacing, fixed, tabs, .. } = rulers(parts)[0];
        assert_eq!((*left, *right, *first, *spacing, *fixed), (108, 90, 90, 20, true));
        let tab = |position, kind| Tab { position, kind };
        // The first line hangs out, and a tab brings it to where the others start.
        let all = [(108, Kind::Left), (144, Kind::Center), (216, Kind::Decimal), (252, Kind::Left)];
        assert_eq!(tabs[..], all.map(|(position, kind)| tab(position, kind)));
    });
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn own_styles() {
    let style = |name: &str, kind, chars| Style {
        name: name.to_owned(),
        kind,
        based_on: None,
        next: None,
        chars,
        paras: ParaProps::default(),
        ..Style::default()
    };
    let big = CharProps { size: points(24), ..CharProps::default() };
    let mut p = paragraph("a");
    p.style = Some(StyleId(0));
    let mut document = document(vec![p]);
    document.styles = vec![
        style("Heading", StyleKind::Paragraph, big.clone()),
        style("Large", StyleKind::Character, big),
        style("Body Style", StyleKind::Paragraph, CharProps::default()),
    ];
    let losses = written(&document, |parts| {
        assert_eq!(parts.styles.len(), 9);
        let names: Vec<_> = parts.styles[7..].iter().flatten().map(|style| style.name.as_deref()).collect();
        assert_eq!(names, [Some("Heading"), Some("Large")]);
        assert!(parts.styles[7].as_ref().unwrap().ruler.is_some());
        assert!(parts.styles[8].as_ref().unwrap().ruler.is_none());
        assert_eq!(rulers(parts)[0].style, 8);
    });
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn headers_and_sections() {
    let band = |text: &str| Some(blocks(vec![paragraph(text)]));
    let mut first = section(vec![paragraph("one")]);
    first.headers.other = band("head");
    let mut second = section(vec![paragraph("two")]);
    second.start = SectionStart::Page;
    second.headers.other = band("other");
    second.footers.other = band("foot");
    let document = Document { sections: vec![first, second], ..Document::default() };
    let losses = written(&document, |parts| {
        assert_eq!(all_words(&parts.main), ["one\\r", "[Header][Footer]two\\r"]);
        assert_eq!(parts.main[1].start, Start::Page);
        // An empty line brings a header to where it is on the paper, and there is an empty footer first.
        assert_eq!(all_words(&parts.bands), ["\\rhead\\r", "\\r\\r\\r", "\\rother\\r", "\\rfoot\\r"]);
        assert_eq!(parts.band_pages, [Pages::All, Pages::All]);
    });
    assert_eq!(kinds(&losses), [(What::Header, How::Approximated, 3)]);
}

#[test]
fn a_first_page_that_differs() {
    let band = |text: &str| Some(blocks(vec![paragraph(text)]));
    let next = ParaProps { page_break_before: Some(true), ..ParaProps::default() };
    let mut only = section(vec![paragraph("one"), with("two", next)]);
    only.first_page_differs = true;
    only.headers = Bands { first: band("title"), other: band("rest"), ..Bands::default() };
    let document = Document { sections: vec![only], ..Document::default() };
    let losses = written(&document, |parts| {
        assert_eq!(all_words(&parts.main), ["one\\r", "[Header]two\\r"]);
        assert_eq!(all_words(&parts.bands), ["\\rtitle\\r", "\\r\\r\\r", "\\rrest\\r"]);
    });
    assert_eq!(kinds(&losses), [(What::Header, How::Approximated, 2)]);
}

#[test]
fn the_other_headers_wait_for_the_second_page() {
    let band = |text: &str| Some(blocks(vec![paragraph(text)]));
    // Ten lines each, so a page has five or six.
    let long = "The quick brown fox jumps over the lazy dog. ".repeat(20);
    let with_first = |count: usize| {
        let mut only = section(vec![paragraph(&long); count]);
        only.first_page_differs = true;
        only.headers = Bands { first: band("title"), other: band("rest"), ..Bands::default() };
        Document { sections: vec![only], ..Document::default() }
    };
    let before = |count: usize| {
        let mut place = None;
        let losses = written(&with_first(count), |parts| {
            let words = all_words(&parts.main).concat();
            place = words.find("[Header]").map(|at| words[..at].matches("\\r").count());
        });
        (place, kinds(&losses).contains(&(What::Header, How::Dropped, 1)))
    };
    // In WriteNow a header holds for the whole page that it is on, so it is better late than early.
    let (place, is_lost) = before(12);
    assert!(place.is_some_and(|n| (5..=9).contains(&n)) && !is_lost, "{place:?}");
    assert_eq!(before(2), (None, true));
}

#[test]
fn what_writenow_wants_to_have_twice() {
    let mut document = document(vec![paragraph("one")]);
    let page = &mut document.sections[0].page;
    (page.margins.top, page.margins.bottom) = (Length::points(144), Length::points(108));
    let (data, _) = save(&document, Version::New, &Limits::default()).unwrap();
    let word = |at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
    let root = usize::from(word(0x16)) + 16;
    // The room for the footer and the header: WriteNow takes the second ones when it lays out the text anew.
    assert_eq!([word(root + 0x11e), word(root + 0x120)], [92, 128]);
    assert_eq!([word(root + 0x14e), word(root + 0x152)], [92, 128]);
}

#[test]
fn notes() {
    let named = |n| Inline::new(InlineKind::Note(NoteId(n)));
    let note = |kind, text: &str| {
        let number = Inline::new(InlineKind::NoteNumber);
        let inlines = vec![number, Inline::text(text)];
        Note { kind, blocks: blocks(vec![Paragraph { inlines, ..Paragraph::default() }]), ..Note::default() }
    };
    let mut p = paragraph("a");
    p.inlines.extend([named(1), Inline::text("b"), named(0)]);
    let mut document = document(vec![p]);
    document.notes = vec![note(NoteKind::Endnote, "end"), note(NoteKind::Footnote, "foot")];
    let losses = written(&document, |parts| {
        assert_eq!(all_words(&parts.main), ["a[Note]b[Note]\\r"]);
        // In the order that they are named in.
        assert_eq!(all_words(&parts.notes), ["[3]foot\\r", "[3]end\\r"]);
    });
    assert_eq!(kinds(&losses), [(What::Note, How::Approximated, 1)]);
}

/// A row of cells that are 100 points wide.
fn row(texts: &[&str]) -> Row {
    let cell = |text: &&str| Cell {
        width: Length::points(100),
        blocks: blocks(vec![paragraph(text)]),
        ..Cell::default()
    };
    // As much room at the sides as WriteNow has.
    Row {
        cells: texts.iter().map(cell).collect(),
        padding: Sides::beside(Length::points(4)),
        ..Row::default()
    }
}

#[test]
fn tables() {
    let line = Some(Border { kind: BorderKind::Single, width: Length::points(1), color: Color::Auto });
    let mut table = Table { rows: vec![row(&["a", "b"]), row(&["c", ""])] };
    for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
        cell.borders = Sides { top: line, right: line, bottom: line, left: line };
    }
    table.rows[0].cells[1].join = CellJoin::First;
    table.rows[1].cells[1].join = CellJoin::WithAbove;
    let mut document = document(vec![paragraph("before"), paragraph("after")]);
    document.sections[0].blocks.insert(1, Block::Table(table));
    let losses = written(&document, |parts| {
        assert_eq!(all_words(&parts.main), ["before\\r", "[table]|a\\r|b\\r|c\\r[/table]after\\r"]);
        // The paragraph after a table is on the same page.
        assert!(parts.main[1].keep && !parts.main[0].keep);
        let cells = parts.main[1].items.iter().filter_map(|item| match item {
            Item::Cell(cell) => Some(cell),
            _ => None,
        });
        let places: Vec<_> = cells.map(|cell| cell.place).collect();
        let [a, b, c] = places[..] else { panic!("{places:?}") };
        // Each has the line between it and the next, and that which goes over two rows ends where the other column does.
        assert_eq!(([a[1], a[3]], [b[1], b[3]], [c[1], c[3]]), ([0, 101], [100, 201], [0, 101]));
        assert_eq!((a[0], b[0], c[0], b[2]), (0, 0, a[2] - 1, c[2]));
    });
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn a_table_higher_than_a_page_is_parted() {
    let rows = (0..100).map(|n| row(&[&format!("{n}"), "x"])).collect();
    let mut document = document(vec![paragraph("after")]);
    document.sections[0].blocks.insert(0, Block::Table(Table { rows }));
    let losses = written(&document, |parts| {
        assert!((3..=6).contains(&parts.main.iter().filter(|text| text.keep).count()));
        // WriteNow loses lines of what is higher than a page and is kept together.
        assert!(parts.main.iter().all(|text| text.height <= 660), "{:?}", parts.main);
        let all = all_words(&parts.main).concat();
        assert_eq!(all.matches('|').count(), 200);
    });
    assert_eq!(kinds(&losses), [(What::Table, How::Approximated, 1)]);
}

#[test]
fn a_long_table_starts_below_the_text_above_it() {
    let heights = |above: usize| {
        let rows = (0..100).map(|n| row(&[&format!("{n}"), "x"])).collect();
        let mut document = document((0..above).map(|_| paragraph("above")).collect());
        document.sections[0].blocks.push(Block::Table(Table { rows }));
        let mut heights = Vec::new();
        written(&document, |parts| {
            assert!(!parts.main[0].keep);
            heights = parts.main[1..].iter().filter(|text| text.keep).map(|text| text.height).collect();
        });
        heights
    };
    let (few, many) = (heights(1), heights(20));
    // WriteNow has each part on one page. The first is as high as there is room for on this one, and the next is as always.
    assert!(few[0] > many[0] + 200 && many[0] > 100, "{few:?} {many:?}");
    assert_eq!(few[1], many[1]);
    // Where no row fits on the page any more, the first part is not less high for it.
    assert_eq!(heights(200)[0], many[1]);
}

#[test]
fn a_table_in_a_cell_becomes_lines() {
    let mut outer = row(&["out"]);
    let inner = Table { rows: vec![row(&["a", "b"]), row(&["c", "d"])] };
    outer.cells[0].blocks.push(Block::Table(inner));
    outer.cells[0].blocks.push(Block::Paragraph(paragraph("end")));
    let mut document = document(vec![paragraph("after")]);
    document.sections[0].blocks.insert(0, Block::Table(Table { rows: vec![outer] }));
    let losses = written(&document, |parts| {
        let all = all_words(&parts.main).concat();
        assert!(all.contains("|out\\ra\\tb\\rc\\td\\rend\\r"), "{all}");
    });
    assert_eq!(kinds(&losses), [(What::Table, How::Approximated, 1)]);
}

#[test]
fn text_on_one_page() {
    let kept = |text: &str, next| {
        let keep_with_next = Some(next);
        with(text, ParaProps { keep_together: Some(true), keep_with_next, ..ParaProps::default() })
    };
    let losses = written(
        &document(vec![paragraph("a"), kept("b", true), kept("c", false), paragraph("d")]),
        |parts| {
            assert_eq!(all_words(&parts.main), ["a\\r", "b\\rc\\r", "d\\r"]);
            assert_eq!(parts.main.iter().map(|text| text.keep).collect::<Vec<_>>(), [false, true, false]);
        },
    );
    assert!(losses.is_empty(), "{losses:?}");
    // What is higher than a page is not kept: WriteNow would print beyond the paper.
    let long = "word ".repeat(10_000);
    let losses = written(&document(vec![kept(&long, false)]), |parts| {
        assert!(parts.main.iter().all(|text| !text.keep));
    });
    assert!(kinds(&losses).contains(&(What::ParagraphFormat, How::Dropped, 1)), "{losses:?}");
}

#[test]
fn breaks_in_a_paragraph() {
    let mut p = paragraph("a");
    p.inlines.extend([
        Inline::new(InlineKind::Break(Break::Page)),
        Inline::text("b"),
        Inline::new(InlineKind::LineBreak),
        Inline::text("c"),
    ]);
    let losses = written(&document(vec![p]), |parts| {
        assert_eq!(all_words(&parts.main), ["a\\r", "b\\rc\\r"]);
        assert_eq!(parts.main[1].start, Start::Page);
    });
    assert_eq!(kinds(&losses), [(What::ParagraphFormat, How::Approximated, 2)]);
}

#[test]
fn within_the_limits() {
    let limits = Limits { memory: 10_000, ..Limits::default() };
    let long = document(vec![paragraph(&"word ".repeat(10_000))]);
    assert!(save(&long, Version::New, &limits).is_err());
    // An empty document is one with an empty paragraph.
    let (data, losses) = save(&Document::default(), Version::New, &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    let (document, _) = open(&data, &Limits::default()).unwrap();
    assert_eq!(document.sections[0].blocks.len(), 1);
}
