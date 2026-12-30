//! What a .docx has no place for, or has in another way.

use docmeleon_core::{How, Length, Limits, Losses, What};
use docmeleon_docx::{File, open, save};
use docmeleon_text::*;

fn paragraph(inlines: Vec<Inline>) -> Block {
    Block::Paragraph(Paragraph { inlines, ..Paragraph::default() })
}

fn with(blocks: Vec<Block>) -> Document {
    Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() }
}

/// A part of what is written, with what was lost.
fn part(document: &Document, name: &str) -> (String, Losses) {
    let limits = Limits::default();
    let (bytes, losses) = save(document, &limits).unwrap();
    let part = File::parse(&bytes, &limits).unwrap().part(name, &limits).unwrap();
    (String::from_utf8(part.unwrap_or_default()).unwrap(), losses)
}

fn again(document: &Document) -> Document {
    let limits = Limits::default();
    open(&save(document, &limits).unwrap().0, &limits).unwrap().0
}

#[test]
fn a_document_with_nothing() {
    let (body, losses) = part(&Document::default(), "word/document.xml");
    assert!(body.contains("<w:body><w:p/></w:body>"), "{body}");
    assert!(losses.is_empty());
    assert_eq!(again(&Document::default()).sections.len(), 1);
}

#[test]
fn letters_that_xml_has_not() {
    let document = with(vec![paragraph(vec![Inline::text("a\u{1}<&>\u{fffe}\u{2011} ")])]);
    let (body, losses) = part(&document, "word/document.xml");
    assert!(
        body.contains("<w:t>a&lt;&amp;&gt;</w:t><w:noBreakHyphen/><w:t xml:space=\"preserve\"> </w:t>"),
        "{body}"
    );
    assert_eq!(losses.count(What::Character), 2);
}

#[test]
fn letters_in_a_font_of_signs() {
    let font = |font: &str| CharProps { font: Some(font.into()), ..CharProps::default() };
    let inline = |font_: &str, letters: &str| Inline { props: font(font_), ..Inline::text(letters) };
    let document = with(vec![paragraph(vec![inline("Symbol", "a\u{f061}"), inline("Mine", "\u{f041}")])]);
    let (body, losses) = part(&document, "word/document.xml");
    // Word would show an alpha for the first.
    assert!(body.contains("w:ascii=\"Times New Roman\""), "{body}");
    assert!(body.contains("<w:sym w:font=\"Symbol\" w:char=\"F061\"/>"), "{body}");
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::Font, How::Replaced)]
    );
    let fonts = part(&document, "word/fontTable.xml").0;
    assert!(fonts.contains("<w:font w:name=\"Mine\"><w:charset w:val=\"02\"/></w:font>"), "{fonts}");
}

/// Where a font is not there, LibreOffice takes one with or without serifs by what the file says of it.
#[test]
fn what_is_known_of_fonts() {
    let font = |font: &str| CharProps { font: Some(font.into()), ..CharProps::default() };
    let inline = |name: &str| Inline { props: font(name), ..Inline::text("a") };
    let mut document = with(vec![paragraph(vec![inline("Mine"), inline("Calibri"), inline("Its")])]);
    let other = Some("Courier New".into());
    document.fonts =
        vec![Font { name: "Mine".into(), family: FontFamily::Script, is_fixed: Some(true), other }];
    let fonts = part(&document, "word/fontTable.xml").0;
    let (_, fonts) = fonts.split_once("<w:font ").unwrap();
    assert_eq!(
        fonts,
        "w:name=\"Calibri\"><w:family w:val=\"swiss\"/><w:pitch w:val=\"variable\"/></w:font>\
        <w:font w:name=\"Mine\"><w:altName w:val=\"Courier New\"/><w:family w:val=\"script\"/>\
        <w:pitch w:val=\"fixed\"/></w:font></w:fonts>"
    );
    let (bytes, _) = save(&document, &Limits::default()).unwrap();
    assert_eq!(open(&bytes, &Limits::default()).unwrap().0.fonts, document.fonts);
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
    let styles: Vec<_> = now.sections[0]
        .blocks
        .iter()
        .map(|block| if let Block::Paragraph(p) = block { p.style } else { panic!() })
        .collect();
    assert_eq!(styles, [None, Some(StyleId(0))]);
    assert_eq!(now.styles.len(), 1);
}

#[test]
fn styles_of_one_name() {
    let style = |name: &str| Style { name: name.into(), ..Style::default() };
    let document = Document {
        styles: ["Heading 1", "HEADING 1", "Mine", "mine", "Mine", ""].map(style).into(),
        ..Document::default()
    };
    let (styles, losses) = part(&document, "word/styles.xml");
    assert_eq!(names(&styles), ["Normal", "heading 1", "HEADING 1 2", "Mine", "mine", "Mine 2", "Style 6"]);
    assert!(losses.count(What::Style) >= 3);
}

fn names(styles: &str) -> Vec<&str> {
    styles.split("<w:name w:val=\"").skip(1).map(|rest| rest.split('"').next().unwrap()).collect()
}

#[test]
fn normal_is_a_style_of_paragraphs() {
    let letters = || Style { name: "Normal".into(), kind: StyleKind::Character, ..Style::default() };
    // Without one of the document's own there is Word's.
    let document = Document { styles: vec![letters()], ..Document::default() };
    let (styles, losses) = part(&document, "word/styles.xml");
    assert_eq!(names(&styles), ["Normal", "Normal 2"]);
    assert_eq!(losses.count(What::Style), 1);
    // The document's own keeps the name, wherever it stands.
    let paras = Style { name: "Normal".into(), ..Style::default() };
    let document = Document { styles: vec![letters(), paras, letters()], ..Document::default() };
    let (styles, _) = part(&document, "word/styles.xml");
    assert_eq!(names(&styles), ["Normal 2", "Normal", "Normal 3"]);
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
    let (body, losses) = part(&document, "word/document.xml");
    // What stands in a cell that goes on from above shows nowhere in Word.
    let a = body.find("<w:t>a</w:t>").unwrap();
    assert!(body[a..].find("<w:t>c</w:t>") < body[a..].find("</w:tc>"), "{body}");
    assert_eq!(losses.count(What::Table), 2);
    // A text ends with a paragraph.
    assert!(body.contains("</w:tbl><w:p/>"), "{body}");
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
        Block::Paragraph(Paragraph {
            label: Some(label),
            inlines: vec![Inline::text("x")],
            ..Paragraph::default()
        })
    };
    let mut document =
        with(vec![item(None, "1."), item(Some(7), "7."), item(None, "8."), item(None, "9 bis")]);
    document.lists.push(List { levels: vec![level], ..List::default() });
    let (body, losses) = part(&document, "word/document.xml");
    let numbers = part(&document, "word/numbering.xml").0;
    assert!(numbers.contains("<w:startOverride w:val=\"7\"/>"), "{numbers}");
    // The last one shows something that no list of Word's shows, so it is text.
    assert!(body.contains("<w:t>9 bis</w:t>"), "{body}");
    assert_eq!(body.matches("<w:numPr>").count(), 3);
    assert_eq!(losses.count(What::List), 1, "{losses:?}");
}

#[test]
fn a_note_in_a_note_and_one_in_a_header() {
    let note = |n| Inline::new(InlineKind::Note(NoteId(n)));
    let mut document = with(vec![paragraph(vec![Inline::text("a"), note(0)])]);
    document.notes = vec![
        Note { blocks: vec![paragraph(vec![Inline::text("one"), note(1)])], ..Note::default() },
        Note { blocks: vec![paragraph(vec![Inline::text("two")])], ..Note::default() },
        Note { blocks: vec![paragraph(vec![Inline::text("three")])], ..Note::default() },
    ];
    document.sections[0].headers.other = Some(vec![paragraph(vec![Inline::text("top"), note(2)])]);
    let (notes, losses) = part(&document, "word/footnotes.xml");
    assert!(notes.contains("one") && notes.contains("two"), "{notes}");
    assert_eq!(notes.matches("<w:footnote ").count(), 3);
    assert!(part(&document, "word/header1.xml").0.contains("three"));
    assert_eq!(losses.count(What::Note), 2);
}

/// The values of an attribute, in the elements that start so.
fn values<'a>(part: &'a str, start: &str) -> Vec<&'a str> {
    part.split(start).skip(1).map(|rest| rest.split('"').next().unwrap()).collect()
}

/// Word opens no file that goes over its limits. What does not fit is told, and text stays.
#[test]
fn no_more_than_word_can_have() {
    let long = |n: usize| "Long name ".repeat(n);
    let chars = |font: String, size: i64| CharProps {
        font: Some(font.into()),
        size: Some(Length::twips(size)),
        language: Some("x".repeat(85).into()),
        ..CharProps::default()
    };
    let inline = |font: String, size: i64| Inline { props: chars(font, size), ..Inline::text("a") };
    let cell = |n: usize| Cell {
        width: Length::twips(200),
        blocks: vec![paragraph(vec![Inline::text(format!("cell{n}."))])],
        ..Cell::default()
    };
    let table = Table { rows: vec![Row { cells: (0..70).map(cell).collect(), ..Row::default() }] };
    let label = |text: &str| Label {
        item: Some(Item { list: ListId(0), level: 0, start: None }),
        inlines: vec![Inline::text(text), Inline::new(InlineKind::Tab)],
    };
    let item =
        Block::Paragraph(Paragraph { label: Some(label(&format!("{}1", long(4)))), ..Paragraph::default() });
    let mut document = with(vec![
        paragraph(vec![inline(long(4), 200), inline("\u{1}".into(), 10), inline(long(5), 200)]),
        Block::Table(table),
        item,
    ]);
    let uneven = vec![Column { width: Length::twips(100), gap: Length::ZERO }; 50];
    document.sections[0].columns = Columns { count: 50, uneven, ..Columns::default() };
    let level = Level {
        label: vec![LabelPart::Text(long(4)), LabelPart::Number(0)],
        kind: NumberKind::Decimal,
        start: 1,
        ..Level::default()
    };
    document.lists.push(List { levels: vec![level], ..List::default() });
    document.styles = vec![Style { name: long(40), ..Style::default() }; 5000];
    let other = Some(long(4).into());
    document.fonts = vec![Font { name: "Mine".into(), other, ..Font::default() }];

    let (body, losses) = part(&document, "word/document.xml");
    assert_eq!(body.matches("<w:tc>").count(), 63);
    let last = body.rfind("<w:tc>").unwrap();
    assert!((62..70).all(|n| body[last..].contains(&format!("cell{n}."))), "{body}");
    assert_eq!((values(&body, "<w:cols w:num=\""), body.matches("<w:col ").count()), (vec!["45"], 45));
    let fonts = values(&body, "w:ascii=\"");
    assert_eq!(fonts, ["Long name Long name Long name L"; 2]);
    assert_eq!(values(&body, "<w:sz w:val=\""), ["20", "2", "20"]);
    assert!(!body.contains("<w:lang") && !body.contains("<w:numPr>") && body.contains("Long name 1"));
    let styles = part(&document, "word/styles.xml").0;
    let names = values(&styles, "<w:name w:val=\"");
    assert_eq!(names.len(), 4079);
    assert!(names.iter().chain(&values(&styles, "w:styleId=\"")).all(|name| name.len() <= 253));
    let lists = part(&document, "word/numbering.xml").0;
    assert_eq!(values(&lists, "<w:lvlText w:val=\""), [""]);
    let fonts = part(&document, "word/fontTable.xml").0;
    assert!(!fonts.contains("w:altName"), "{fonts}");
    for what in [What::Table, What::Section, What::Font, What::CharacterFormat, What::Style, What::List] {
        assert!(losses.count(what) > 0, "{what:?}: {losses:?}");
    }
    assert_eq!(losses.count(What::Language), 3);
}

/// Measures of 22 inches and more are cut off there, and that is told once for a paragraph.
#[test]
fn measures_that_go_too_far() {
    let of = |props: ParaProps| {
        let one = Paragraph { props, inlines: vec![Inline::text("a")], ..Paragraph::default() };
        let document = with(vec![Block::Paragraph(one)]);
        (part(&document, "word/document.xml").1.count(What::ParagraphFormat), again(&document))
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

/// Numbers of notes go no higher than 32767 in Word.
#[test]
fn more_notes_than_word_has_numbers_for() {
    let count = 0x8010;
    let note = |n| Inline::new(InlineKind::Note(NoteId(n)));
    let mut document = with(vec![paragraph((0..count).map(note).collect())]);
    let text = |n| Note { blocks: vec![paragraph(vec![Inline::text(format!("{n}"))])], ..Note::default() };
    document.notes = (0..count).map(text).collect();
    let notes = part(&document, "word/footnotes.xml").0;
    let ids: Vec<i64> = values(&notes, "w:id=\"").iter().map(|id| id.parse().unwrap()).collect();
    assert!(ids.iter().all(|id| *id <= 0x7fff));
    let ids: std::collections::HashSet<i64> = ids.into_iter().collect();
    assert_eq!(ids.len(), count as usize + 2);
    let now = again(&document);
    let last = now.notes.last().unwrap();
    let Block::Paragraph(p) = &last.blocks[0] else { panic!() };
    assert_eq!((now.notes.len(), &p.inlines[..]), (count as usize, &[Inline::text("32783")][..]));
}

#[test]
fn tables_below_each_other_are_one() {
    let table = |widths: &[i64]| {
        let cell = |&width: &i64| Cell { width: Length::twips(width), ..Cell::default() };
        Block::Table(Table { rows: vec![Row { cells: widths.iter().map(cell).collect(), ..Row::default() }] })
    };
    let (body, losses) =
        part(&with(vec![table(&[1000, 3000]), table(&[2000]), paragraph(vec![])]), "word/document.xml");
    assert_eq!(body.matches("<w:tbl>").count(), 1);
    // Its columns are those of both.
    let columns: Vec<&str> =
        body.split("<w:gridCol w:w=\"").skip(1).map(|c| c.split('"').next().unwrap()).collect();
    assert_eq!(columns, ["1000", "1000", "2000"]);
    assert!(body.contains("<w:gridAfter w:val=\"1\"/>"), "{body}");
    assert_eq!(losses.count(What::Table), 1);
}
