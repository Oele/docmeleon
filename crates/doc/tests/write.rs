//! What a .doc has no place for, or has in another way.

use docmeleon_core::{Error, How, Length, Limits, Loss, Losses, Place, What};
use docmeleon_doc::{File, open, save};
use docmeleon_text::*;

fn paragraph(inlines: Vec<Inline>) -> Block {
    Block::Paragraph(Paragraph { inlines, ..Paragraph::default() })
}

fn with(blocks: Vec<Block>) -> Document {
    Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() }
}

fn bytes(document: &Document) -> (Vec<u8>, Losses) {
    save(document, &Limits::default()).unwrap()
}

fn again(document: &Document) -> Document {
    open(&bytes(document).0, &Limits::default()).unwrap().0
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.filter_map(|block| if let Block::Paragraph(p) = block { Some(p) } else { None }).collect()
}

fn text(inlines: &[Inline]) -> String {
    let letters = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.to_string(),
        InlineKind::Tab => "\t".into(),
        _ => String::new(),
    };
    inlines.iter().map(letters).collect()
}

/// Measures of 22 inches and more are cut off there, and that is told once for a paragraph.
#[test]
fn measures_that_go_too_far() {
    let of = |props: ParaProps| {
        let one = Paragraph { props, inlines: vec![Inline::text("a")], ..Paragraph::default() };
        let document = with(vec![Block::Paragraph(one)]);
        (bytes(&document).1.count(What::ParagraphFormat), again(&document))
    };
    let far = Some(Length::points(2000));
    let (told, document) = of(ParaProps { left: far, below: far, ..ParaProps::default() });
    assert_eq!(told, 1);
    let Block::Paragraph(one) = &document.sections[0].blocks[0] else { panic!() };
    assert_eq!(
        (one.props.left, one.props.below),
        (Some(Length::points(22 * 72)), Some(Length::points(22 * 72)))
    );
    let last = Some(Length::points(22 * 72));
    assert_eq!(of(ParaProps { left: last, below: last, ..ParaProps::default() }).0, 0);
}

#[test]
fn a_document_with_nothing() {
    let (bytes, losses) = bytes(&Document::default());
    assert!(losses.is_empty());
    let limits = Limits::default();
    let file = File::parse(&bytes, &limits).unwrap();
    assert_eq!(file.to_bytes(), bytes);
    let records = file.records(&limits).unwrap();
    assert_eq!((records.fib.version, records.fib.lengths), (0xd9, [1, 0, 0, 0, 0, 0, 0, 0]));
    assert!(!records.is_damaged);
    // Word wants a first page of its own for the head, the text and each table of what is said.
    assert_eq!(&records.main[1024..1026], [0x0d, 0]);
    assert_eq!(again(&Document::default()).sections.len(), 1);
}

#[test]
fn letters_that_a_file_has_not() {
    let document = with(vec![paragraph(vec![Inline::text("a\u{1}b\u{7}\u{2011}\u{ad}c")])]);
    let losses = bytes(&document).1;
    assert_eq!(losses.count(What::Character), 2);
    assert_eq!(text(&paragraphs(&again(&document))[0].inlines), "ab\u{2011}\u{ad}c");
}

#[test]
fn letters_in_a_font_of_signs() {
    let inline = |font: &str, letters: &str| Inline {
        props: CharProps { font: Some(font.into()), ..CharProps::default() },
        ..Inline::text(letters)
    };
    let document = with(vec![paragraph(vec![inline("Symbol", "a\u{f061}"), inline("Mine", "\u{f041}")])]);
    let (bytes, losses) = bytes(&document);
    let losses: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    // Word would show an alpha for the first.
    assert_eq!(losses, [(What::Font, How::Replaced)]);
    let limits = Limits::default();
    let file = File::parse(&bytes, &limits).unwrap();
    let fonts: Vec<_> =
        file.records(&limits).unwrap().fonts.iter().map(|font| (font.name.clone(), font.charset)).collect();
    assert_eq!(fonts, [("Times New Roman".into(), 0), ("Symbol".into(), 2), ("Mine".into(), 2)]);
    let now = again(&document);
    let fonts: Vec<_> = paragraphs(&now)[0].inlines.iter().map(|inline| inline.props.font.clone()).collect();
    assert_eq!(fonts, [Some("Times New Roman".into()), Some("Symbol".into()), Some("Mine".into())]);
}

/// Also where the text comes to look as the text before it does.
#[test]
fn a_font_that_is_replaced_is_told_where_it_is() {
    let paragraph = |font: &str| {
        let looks = |font: &str| CharProps { font: Some(font.into()), ..CharProps::default() };
        let inlines = vec![Inline { props: looks(font), ..Inline::text("a") }];
        Block::Paragraph(Paragraph { inlines, mark: looks("Times New Roman"), ..Paragraph::default() })
    };
    let document = with(["Times New Roman", "Symbol", "Times New Roman", "Arial"].map(paragraph).into());
    let losses: Vec<_> = bytes(&document).1.iter().copied().collect();
    let font = Loss { what: What::Font, how: How::Replaced, count: 1, first: Place::Paragraph(1) };
    assert_eq!(losses, [font]);
}

#[test]
fn what_is_known_of_fonts() {
    let inline = |font: &str| Inline {
        props: CharProps { font: Some(font.into()), ..CharProps::default() },
        ..Inline::text("a")
    };
    let long = "x".repeat(60);
    let mut document = with(vec![paragraph(vec![inline("Mine"), inline("Calibri"), inline(&long)])]);
    let font = |name: &str, other: &str| Font {
        name: name.into(),
        family: FontFamily::Script,
        is_fixed: Some(true),
        other: Some(other.into()),
    };
    document.fonts = vec![font("Mine", "Courier New"), font(&long, &long)];
    let (bytes, losses) = bytes(&document);
    assert!(losses.is_empty());
    let limits = Limits::default();
    let file = File::parse(&bytes, &limits).unwrap();
    let fonts = file.records(&limits).unwrap().fonts;
    let fonts: Vec<_> =
        fonts.iter().map(|font| (&font.name[..], font.family, font.pitch, &font.other[..])).collect();
    // A record has 255 bytes at most, so that the second long name is shorter.
    let all = [
        ("Times New Roman", 1, 2, ""),
        ("Mine", 4, 1, "Courier New"),
        ("Calibri", 2, 2, ""),
        (&long, 4, 1, &long[..46]),
    ];
    assert_eq!(fonts, all);
    assert_eq!(again(&document).fonts[0], document.fonts[0]);
}

#[test]
fn text_without_a_style() {
    let mut document =
        with(vec![paragraph(vec![Inline::text("none")]), paragraph(vec![Inline::text("some")])]);
    let paras = ParaProps { left: Some(Length::points(30)), ..ParaProps::default() };
    document.styles.push(Style { name: "Normal".into(), paras, ..Style::default() });
    let Block::Paragraph(p) = &mut document.sections[0].blocks[1] else { panic!() };
    p.style = Some(StyleId(0));
    let now = again(&document);
    let styles: Vec<_> = paragraphs(&now).iter().map(|p| p.style).collect();
    assert_eq!(styles, [None, Some(StyleId(0))]);
    assert_eq!(now.styles.len(), 1);
}

#[test]
fn styles_of_one_name() {
    let style = |name: &str| Style { name: name.into(), ..Style::default() };
    let document = Document {
        styles: ["Heading 1", "Heading 1", "Mine", "mine", "Mine", ""].map(style).into(),
        ..Document::default()
    };
    let now = again(&document);
    let names: Vec<&str> = now.styles.iter().map(|style| &style.name[..]).collect();
    assert_eq!(names, ["Heading 1", "Heading 1 2", "Mine", "mine", "Mine 2", "Style 6"]);
    assert!(bytes(&document).1.count(What::Style) >= 3);
}

#[test]
fn text_in_joined_cells_comes_together() {
    let cell = |letters: &str, join| Cell {
        width: Length::points(100),
        blocks: vec![paragraph(if letters.is_empty() { vec![] } else { vec![Inline::text(letters)] })],
        join,
        ..Cell::default()
    };
    let row = |cells| Row { cells, ..Row::default() };
    let rows = vec![
        row(vec![cell("a", CellJoin::First), cell("b", CellJoin::None)]),
        row(vec![cell("c", CellJoin::WithAbove), cell("d", CellJoin::None)]),
        row(vec![]),
        row(vec![Cell { width: Length::points(150), ..cell("e", CellJoin::WithAbove) }]),
    ];
    let document = with(vec![Block::Table(Table { rows })]);
    assert_eq!(bytes(&document).1.count(What::Table), 2);
    let now = again(&document);
    let [Block::Table(table), Block::Paragraph(last)] = &now.sections[0].blocks[..] else { panic!() };
    assert!(last.is_empty(), "a text ends with a paragraph");
    let texts: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|row| {
            let of = |cell: &Cell| {
                let all = cell
                    .blocks
                    .iter()
                    .map(|b| if let Block::Paragraph(p) = b { text(&p.inlines) } else { panic!() });
                all.collect::<Vec<_>>().join("|")
            };
            row.cells.iter().map(of).collect()
        })
        .collect();
    // What stands in a cell that goes on from above shows nowhere in Word.
    assert_eq!(texts, [vec!["a|c", "b"], vec!["", "d"], vec!["e"]]);
    assert_eq!(table.rows[2].cells[0].join, CellJoin::None);
}

#[test]
fn a_number_that_word_would_not_count_to() {
    let level = Level {
        label: vec![LabelPart::Number(0), LabelPart::Text(".".into())],
        kind: NumberKind::Decimal,
        start: 1,
        ..Level::default()
    };
    let item = |start, shows: &str| {
        let item = Item { list: ListId(0), level: 0, start };
        let tab = Inline::new(InlineKind::Tab);
        let label = Label { item: Some(item), inlines: vec![Inline::text(shows), tab] };
        Block::Paragraph(Paragraph { label: Some(label), ..Paragraph::default() })
    };
    let mut document =
        with(vec![item(None, "1."), item(Some(7), "7."), item(None, "8."), item(None, "9 bis")]);
    document.lists.push(List { levels: vec![level], ..List::default() });
    let losses = bytes(&document).1;
    assert_eq!(losses.count(What::List), 1, "{losses:?}");
    let now = again(&document);
    let all = paragraphs(&now);
    let labels: Vec<_> = all.iter().map(|p| p.label.as_ref().map(|label| text(&label.inlines))).collect();
    // The last one shows something that no list of Word's shows, so it is text.
    assert_eq!(labels, [Some("1.\t".into()), Some("7.\t".into()), Some("8.\t".into()), None]);
    assert_eq!(text(&all[3].inlines), "9 bis\t");
    assert_eq!(all[1].label.as_ref().unwrap().item.as_ref().unwrap().start, Some(7));
}

#[test]
fn a_list_that_begins_with_a_deeper_level() {
    let level = |label| Level { label, kind: NumberKind::Decimal, start: 1, ..Level::default() };
    let (own, dot) = (LabelPart::Number, LabelPart::Text(".".into()));
    let levels = vec![
        level(vec![own(0), dot.clone()]),
        level(vec![own(0), dot.clone(), own(1)]),
        level(vec![own(0), dot.clone(), own(1), dot, own(2)]),
    ];
    let shown = [(1, "1.1"), (0, "2."), (2, "2.1.1"), (1, "2.2"), (0, "3.")];
    let item = |(level, shows): (u8, &str)| {
        let item = Item { list: ListId(0), level, start: None };
        let label =
            Label { item: Some(item), inlines: vec![Inline::text(shows), Inline::new(InlineKind::Tab)] };
        Block::Paragraph(Paragraph { label: Some(label), ..Paragraph::default() })
    };
    let mut document = with(shown.map(item).into());
    document.lists.push(List { levels, ..List::default() });
    let losses = bytes(&document).1;
    assert!(losses.is_empty(), "{losses:?}");
    let now = again(&document);
    for (p, (level, shows)) in paragraphs(&now).iter().zip(shown) {
        let label = p.label.as_ref().unwrap();
        assert_eq!(text(&label.inlines), format!("{shows}\t"));
        assert_eq!(label.item.map(|item| (item.level, item.start)), Some((level, None)));
    }
}

#[test]
fn a_note_in_a_note_and_one_in_a_header() {
    let note = |n| Inline::new(InlineKind::Note(NoteId(n)));
    let mut document = with(vec![paragraph(vec![Inline::text("a"), note(0)])]);
    document.notes = vec![
        Note { blocks: vec![paragraph(vec![Inline::text("one"), note(1)])], ..Note::default() },
        Note {
            blocks: vec![paragraph(vec![Inline::new(InlineKind::NoteNumber), Inline::text(" two")])],
            ..Note::default()
        },
        Note {
            blocks: vec![paragraph(vec![Inline::new(InlineKind::NoteNumber), Inline::text(" three")])],
            ..Note::default()
        },
    ];
    document.sections[0].headers.other = Some(vec![paragraph(vec![Inline::text("top"), note(2)])]);
    assert_eq!(bytes(&document).1.count(What::Note), 2);
    let now = again(&document);
    let texts = |blocks: &[Block]| -> Vec<String> {
        blocks.iter().map(|b| if let Block::Paragraph(p) = b { text(&p.inlines) } else { panic!() }).collect()
    };
    assert_eq!(now.notes.len(), 1);
    assert_eq!(texts(&now.notes[0].blocks), ["one*", "* two"]);
    assert_eq!(texts(now.sections[0].headers.other.as_ref().unwrap()), ["top*", "* three"]);
}

#[test]
fn a_picture_that_word_does_not_know() {
    let mut document = with(vec![]);
    let placed = |n| {
        let size = Some(Length::points(72));
        let placed = PlacedPicture { width: size, height: size, ..PlacedPicture::new(PictureId(n)) };
        Inline::new(InlineKind::Picture(placed))
    };
    document.sections[0].blocks = vec![paragraph(vec![placed(0), placed(1), placed(1)])];
    document.pictures = vec![
        Picture { kind: PictureKind::Gif, data: b"GIF89a".as_slice().into() },
        Picture { kind: PictureKind::Png, data: b"\x89PNG\r\n\x1a\n123".as_slice().into() },
    ];
    assert_eq!(bytes(&document).1.count(What::Picture), 1);
    let now = again(&document);
    assert_eq!(now.pictures, document.pictures[1..]);
    assert_eq!(paragraphs(&now)[0].inlines.len(), 2);
}

#[test]
fn what_is_said_of_a_paragraph_may_be_long() {
    let tab =
        |n: i64| TabStop { position: Length::points(n * 5), kind: TabKind::Right, leader: TabLeader::None };
    let props = ParaProps { tabs: Some((1..=200).map(tab).collect()), ..ParaProps::default() };
    let paragraph = Paragraph { props, inlines: vec![Inline::text("a")], ..Paragraph::default() };
    let document = with(vec![Block::Paragraph(paragraph)]);
    let (bytes, _) = bytes(&document);
    let limits = Limits::default();
    // It has no room in a page, and so stands with the pictures.
    assert!(File::parse(&bytes, &limits).unwrap().stream("Data", &limits).unwrap().is_some());
    let now = again(&document);
    let tabs = paragraphs(&now)[0].props.tabs.as_ref().unwrap();
    assert!(tabs.len() >= 60 && tabs[..60] == (1..=60).map(tab).collect::<Vec<_>>());
}

#[test]
fn nothing_is_done_for_nothing() {
    let document = with(vec![paragraph(vec![Inline::text("a".repeat(100_000))])]);
    let limits = Limits { memory: 100_000, ..Limits::default() };
    assert!(matches!(save(&document, &limits), Err(Error::Limit(_))));
}
