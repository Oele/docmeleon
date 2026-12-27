//! What a document becomes in a MacWrite file.

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_macwrite::{Alignment, Content, Item, Parts, Window, open, save};
use docmeleon_text::{Alignment as Along, *};

fn paragraph(text: &str) -> Paragraph {
    Paragraph { inlines: vec![Inline::text(text)], ..Paragraph::default() }
}

fn blocks(all: Vec<Paragraph>) -> Vec<Block> {
    all.into_iter().map(Block::Paragraph).collect()
}

fn document(blocks: Vec<Block>) -> Document {
    Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() }
}

/// The parts of the file that a document becomes, and what was lost.
fn written(document: &Document, look: impl FnOnce(&Parts<'_>)) -> Losses {
    let limits = Limits::default();
    let (file, losses) = docmeleon_macwrite::write(document, &limits).expect("a file");
    look(&file.parts(&limits).unwrap());
    losses
}

/// The texts of a window as they are in the file, with `*` for a picture and `===` for a page break.
fn texts(window: &Window<'_>) -> Vec<String> {
    let text = |item: &Item<'_>| match &item.content {
        Content::Ruler(_) => None,
        Content::Text(text) => Some(text.text.escape_ascii().to_string()),
        Content::Picture(_) => Some("*".to_owned()),
        Content::PageBreak => Some("===".to_owned()),
    };
    window.items.iter().filter_map(text).collect()
}

fn kinds(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

#[test]
fn nothing_is_lost_of_what_macwrite_has() {
    let bold = CharProps { bold: Some(true), font: Some("Times".into()), ..CharProps::default() };
    let mut first = paragraph("Café, ");
    first.inlines.push(Inline { props: bold, ..Inline::text("bold") });
    let mut second = paragraph("“right”");
    second.props.alignment = Some(Along::Right);
    let losses = written(&document(blocks(vec![first, second])), |parts| {
        assert_eq!(texts(&parts.main), ["Caf\\x8e, bold\\r", "\\xd2right\\xd3"]);
        let texts = parts.main.items.iter().filter_map(|item| match &item.content {
            Content::Text(text) => Some(text),
            _ => None,
        });
        let texts: Vec<_> = texts.collect();
        let looks: Vec<_> =
            texts[0].looks.iter().map(|look| (look.from, look.size, look.style, look.font)).collect();
        // The end of the paragraph has a look of its own.
        assert_eq!(looks, [(0, 12, 0, 3), (6, 12, 1, 20), (10, 12, 0, 3)]);
        // One ruler does for both, as a text can have an alignment of its own.
        assert_eq!(parts.main.items.len(), 3);
        assert_eq!((texts[0].alignment, texts[1].alignment), (None, Some(Alignment::Right)));
        assert_eq!((parts.has_header, parts.has_footer, parts.first_page), (false, false, 1));
    });
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn rulers() {
    let tab =
        |inches: i64, kind| TabStop { position: Length::points(72 * inches), kind, ..TabStop::default() };
    let mut p = paragraph("text");
    p.props = ParaProps {
        left: Some(Length::points(36)),
        right: Some(Length::points(18)),
        first_line: Some(Length::points(-18)),
        line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))),
        tabs: Some(vec![
            tab(1, TabKind::Left),
            tab(2, TabKind::Center),
            tab(3, TabKind::Right),
            tab(4, TabKind::Decimal),
        ]),
        ..ParaProps::default()
    };
    let losses = written(&document(blocks(vec![p])), |parts| {
        let Content::Ruler(ruler) = &parts.main.items[0].content else { panic!("a ruler") };
        // A page with margins of an inch: a ruler counts from an inch from the paper's edge, and its right is the text's.
        assert_eq!((ruler.left, ruler.first, ruler.right), (36, 18, 450));
        assert_eq!((ruler.spacing, ruler.six_lines), (1, false));
        assert_eq!(ruler.tabs, [72, 144, -216, -288]);
    });
    assert_eq!(kinds(&losses), [(What::ParagraphFormat, How::Approximated, 2)]);
}

#[test]
fn tabs_without_stops_of_their_own() {
    let mut p = paragraph("a");
    p.inlines.extend([
        Inline::new(InlineKind::Tab),
        Inline::text("b"),
        Inline::new(InlineKind::Tab),
        Inline::text("c"),
    ]);
    let mut hanging = p.clone();
    hanging.props.left = Some(Length::points(50));
    hanging.props.first_line = Some(Length::points(-50));
    let mut document = document(blocks(vec![p, hanging, paragraph("no tab")]));
    document.default_tab = Some(Length::points(36));
    written(&document, |parts| {
        let tabs = parts.main.items.iter().filter_map(|item| match &item.content {
            Content::Ruler(ruler) => Some(&ruler.tabs[..]),
            _ => None,
        });
        // The left edge is a stop for the line that hangs out.
        assert_eq!(tabs.collect::<Vec<_>>(), [&[36, 72][..], &[50, 72], &[]]);
    });
}

#[test]
fn notes_come_after_their_paragraph() {
    let mut p = paragraph("Text");
    let named = |n| Inline::new(InlineKind::Note(NoteId(n)));
    p.inlines.extend([named(0), Inline::text(" and more"), named(1), Inline::text(".")]);
    let note = |kind, text: &str| {
        let number = Inline::new(InlineKind::NoteNumber);
        let blocks =
            blocks(vec![Paragraph { inlines: vec![number, Inline::text(text)], ..Paragraph::default() }]);
        Note { kind, blocks }
    };
    let mut document = document(blocks(vec![p, paragraph("Last")]));
    document.notes = vec![note(NoteKind::Endnote, " end"), note(NoteKind::Footnote, " foot")];
    let losses = written(&document, |parts| {
        assert_eq!(texts(&parts.main), ["Text1 and more1.\\r", "1 foot\\r", "Last\\r", "1 end"]);
    });
    assert_eq!(kinds(&losses), [(What::Note, How::Approximated, 2)]);
}

#[test]
fn a_note_that_names_itself_ends() {
    let mut document = document(blocks(vec![Paragraph {
        inlines: vec![Inline::new(InlineKind::Note(NoteId(0)))],
        ..Paragraph::default()
    }]));
    let inlines = vec![Inline::new(InlineKind::NoteNumber), Inline::new(InlineKind::Note(NoteId(0)))];
    document.notes =
        vec![Note { blocks: blocks(vec![Paragraph { inlines, ..Paragraph::default() }]), ..Note::default() }];
    let losses = written(&document, |parts| assert_eq!(texts(&parts.main), ["1\\r", "1"]));
    assert_eq!(kinds(&losses), [(What::Note, How::Dropped, 1), (What::Note, How::Approximated, 1)]);
}

#[test]
fn rows_are_lines_with_tabs() {
    let cell = |width, texts: &[&str]| Cell {
        width: Length::points(width),
        blocks: blocks(texts.iter().map(|text| paragraph(text)).collect()),
        ..Cell::default()
    };
    let row = |alignment, cells| Row { cells, alignment, ..Row::default() };
    let rows = vec![
        row(Along::Left, vec![cell(100, &["a"]), cell(150, &["b", "c"]), cell(50, &["d"])]),
        row(Along::Center, vec![cell(100, &["e"]), cell(100, &["f"])]),
    ];
    let losses = written(&document(vec![Block::Table(Table { rows })]), |parts| {
        assert_eq!(texts(&parts.main), ["a\\tb c\\td\\r", "e\\tf"]);
        let rulers = parts.main.items.iter().filter_map(|item| match &item.content {
            Content::Ruler(ruler) => Some((ruler.left, &ruler.tabs[..])),
            _ => None,
        });
        // The text is 468 points wide, so the second row starts 134 from its edge.
        assert_eq!(rulers.collect::<Vec<_>>(), [(0, &[100, 250][..]), (134, &[234])]);
    });
    assert_eq!(kinds(&losses), [(What::Table, How::Approximated, 1)]);
}

#[test]
fn paragraphs_with_more_than_text() {
    let mut document = document(Vec::new());
    let kind = PictureKind::Pict;
    document.pictures = vec![
        Picture { kind, data: [0, 20, 0, 0, 0, 0, 0, 30, 0, 40, 1, 1].into() },
        Picture { kind: PictureKind::Png, data: [1; 20].into() },
        Picture { kind, data: vec![0; 70_000].into() },
    ];
    let picture = |n| {
        let picture = PictureId(n);
        Inline::new(InlineKind::Picture(PlacedPicture {
            picture,
            width: None,
            height: None,
            crop: Sides::default(),
        }))
    };
    let inlines = vec![
        Inline::text("before"),
        picture(0),
        picture(1),
        picture(2),
        Inline::text("after"),
        Inline::new(InlineKind::LineBreak),
        Inline::text("line"),
        Inline::new(InlineKind::Break(Break::Page)),
        Inline::text("page"),
    ];
    document.sections[0].blocks = blocks(vec![Paragraph { inlines, ..Paragraph::default() }]);
    let losses = written(&document, |parts| {
        assert_eq!(texts(&parts.main), ["before\\r", "*", "after\\r", "line\\r", "===", "page"]);
        // Without a size, a picture is as large as it says itself.
        let frames = parts.main.items.iter().filter_map(|item| match &item.content {
            Content::Picture(picture) => Some(picture.frame),
            _ => None,
        });
        assert_eq!(frames.collect::<Vec<_>>(), [[0, 0, 30, 40]]);
    });
    assert_eq!(
        kinds(&losses),
        [(What::ParagraphFormat, How::Approximated, 1), (What::Picture, How::Dropped, 2)]
    );
}

#[test]
fn one_header_for_all_pages() {
    let band = |text: &str| Bands { other: Some(blocks(vec![paragraph(text)])), ..Bands::default() };
    let field = |kind| Inline::new(InlineKind::Field(Field { kind, result: vec![Inline::text("5")] }));
    let mut all = document(blocks(vec![paragraph("one")]));
    all.sections[0].headers = band("Page ");
    let Some([Block::Paragraph(p)]) = all.sections[0].headers.other.as_deref_mut() else {
        panic!("a header")
    };
    p.inlines.extend([field(FieldKind::PageNumber), Inline::text(" of "), field(FieldKind::PageCount)]);
    all.sections[0].first_page_differs = true;
    // As far down as the text begins, so that there is nothing to fill.
    all.sections[0].page.header = all.sections[0].page.margins.top;
    let mut second = all.sections[0].clone();
    second.headers = band("Another");
    second.blocks = blocks(vec![Paragraph { inlines: vec![field(FieldKind::Date)], ..Paragraph::default() }]);
    all.sections.push(second);
    let losses = written(&all, |parts| {
        assert_eq!(texts(&parts.main), ["one\\r", "===", "5"]);
        // MacWrite prints the number over the room that is left for it.
        assert_eq!(texts(&parts.header), ["Page \\xca\\xca\\xca\\xca of 5"]);
        assert!(parts.header.icons.page.is_some() && parts.header.icons.date.is_none());
        assert_eq!((parts.has_header, parts.has_footer, parts.title_page), (true, false, true));
    });
    let expected = [(What::Header, How::Dropped, 1), (What::Field, How::Replaced, 2)];
    assert_eq!(kinds(&losses), expected);
    let (data, _) = save(&all, &Limits::default()).unwrap();
    let (back, _) = open(&data, &Limits::default()).unwrap();
    let Some([Block::Paragraph(p)]) = back.sections[0].headers.other.as_deref() else { panic!("a header") };
    let kinds: Vec<_> = p.inlines.iter().map(|inline| inline.kind.clone()).collect();
    let page = Field { kind: FieldKind::PageNumber, result: Vec::new() };
    let text = |text: &str| InlineKind::Text(text.to_owned());
    assert_eq!(kinds, [text("Page "), InlineKind::Field(page), text(" of 5")]);
}

#[test]
fn the_room_below_a_header() {
    let mut document = document(blocks(vec![paragraph("text")]));
    document.sections[0].headers.other = Some(blocks(vec![paragraph("Header")]));
    let page = &mut document.sections[0].page;
    (page.header, page.margins.top) = (Length::points(36), Length::points(100));
    // The text of MacWrite starts right below the header, so empty lines of 12 points make the room: 64 less one line.
    let losses = written(&document, |parts| {
        assert_eq!(texts(&parts.header), ["Header\\r", "\\r", "\\r", "\\r", ""]);
    });
    assert_eq!(kinds(&losses), [(What::Header, How::Approximated, 1)]);
}

#[test]
fn characters_that_are_not_there() {
    let symbol = CharProps { font: Some("Symbol".into()), ..CharProps::default() };
    let mut p = paragraph("日 e\u{301} €\u{2011}\u{ad}");
    p.inlines.push(Inline { props: symbol, ..Inline::text("\u{f061}x") });
    let losses = written(&document(blocks(vec![p])), |parts| {
        assert_eq!(texts(&parts.main), ["? e \\xdb-ax"]);
        let Content::Text(text) = &parts.main.items[1].content else { panic!("a text") };
        // A letter would be a sign in Symbol.
        assert_eq!(
            text.looks.iter().map(|look| (look.from, look.font)).collect::<Vec<_>>(),
            [(0, 3), (6, 23), (7, 3)]
        );
    });
    let expected = [
        (What::Character, How::Dropped, 2),
        (What::Character, How::Replaced, 1),
        (What::Character, How::Approximated, 2),
        (What::Font, How::Replaced, 1),
    ];
    assert_eq!(kinds(&losses), expected);
}

#[test]
fn what_is_long() {
    let limits = Limits::default();
    let long = "word ".repeat(20_000);
    let first = document(blocks(vec![paragraph(&long), paragraph("end")]));
    let (data, losses) = save(&first, &limits).unwrap();
    assert!(losses.is_empty());
    let (back, _) = open(&data, &limits).unwrap();
    let Block::Paragraph(p) = &back.sections[0].blocks[0] else { panic!("a paragraph") };
    assert_eq!((back.sections[0].blocks.len(), &p.inlines[..]), (2, &[Inline::text(long)][..]));
    // The list of a window's items has room for 4095.
    let many = |count| save(&document(blocks(vec![paragraph("a"); count])), &limits).map(drop);
    assert_eq!(many(4094), Ok(()));
    assert_eq!(many(4095), Err(Error::DoesNotFit(What::ParagraphFormat)));
}
