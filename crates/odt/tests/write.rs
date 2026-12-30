//! What a document becomes in a file.

use docmeleon_core::{Error, How, Length, Limits, What};
use docmeleon_odt::{File, open, save, write};
use docmeleon_text::*;

struct Written {
    /// The text, without what is around it, and without the ends of lines.
    text: String,
    /// The automatic styles of the text.
    looks: String,
    /// The part with the common styles, page layouts and master pages.
    styles: String,
    lost: Vec<(What, How)>,
}

fn part(file: &File, name: &str) -> String {
    let parts = file.parts(&Limits::default()).unwrap();
    let part = parts.into_iter().find(|part| part.name == name).unwrap();
    String::from_utf8(part.data).unwrap().replace('\n', "")
}

/// What is between two marks.
fn between<'t>(text: &'t str, start: &str, end: &str) -> &'t str {
    let from = text.find(start).unwrap_or_else(|| panic!("{start} is not in {text}")) + start.len();
    &text[from..from + text[from..].find(end).unwrap()]
}

fn written(document: &Document) -> Written {
    let (file, losses) = write(document, &Limits::default()).unwrap();
    let content = part(&file, "content.xml");
    let mut lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    lost.sort();
    // What is written can be read, without a loss that writing it did not tell.
    let (_, again) = open(&file.to_bytes(), &Limits::default()).unwrap();
    assert!(again.is_empty(), "{again:?}");
    Written {
        text: between(&content, "<office:text>", "</office:text>").to_owned(),
        looks: between(&content, "<office:automatic-styles>", "</office:automatic-styles>").to_owned(),
        styles: part(&file, "styles.xml"),
        lost,
    }
}

fn document(blocks: Vec<Block>) -> Document {
    Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() }
}

fn paragraph(props: ParaProps, inlines: Vec<Inline>) -> Block {
    Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() })
}

fn plain(text: &str) -> Block {
    paragraph(ParaProps::default(), vec![Inline::text(text)])
}

fn bold() -> CharProps {
    CharProps { bold: Some(true), ..CharProps::default() }
}

fn looks(props: CharProps, text: &str) -> Inline {
    Inline { props, ..Inline::text(text) }
}

#[test]
fn letters_and_spaces() {
    for (text, expected) in [
        ("", "<text:p/>"),
        ("a b", "<text:p>a b</text:p>"),
        // A second space, one at the start and one at the end have to be said.
        ("  a  b ", "<text:p><text:s text:c=\"2\"/>a <text:s/>b<text:s/></text:p>"),
        ("a<&\"", "<text:p>a&lt;&amp;&quot;</text:p>"),
    ] {
        let written = written(&document(vec![plain(text)]));
        assert_eq!((written.text.as_str(), written.lost.len()), (expected, 0), "{text}");
    }
    let written = written(&document(vec![plain("a\u{1}b")]));
    assert_eq!(
        (written.text.as_str(), &written.lost[..]),
        ("<text:p>ab</text:p>", &[(What::Character, How::Dropped)][..])
    );
}

#[test]
fn looks_have_a_style_each() {
    let small = CharProps { size: Some(Length::points(9)), ..CharProps::default() };
    let all = vec![looks(bold(), "a"), Inline::text("b"), looks(bold(), "c"), looks(small, "d")];
    let written = written(&document(vec![paragraph(ParaProps::default(), all)]));
    let expected = "<text:p><text:span text:style-name=\"T1\">a</text:span>b<text:span text:style-name=\"T1\">c</text:span><text:span text:style-name=\"T2\">d</text:span></text:p>";
    assert_eq!(written.text, expected);
    assert!(written.looks.starts_with(
        "<style:style style:name=\"T1\" style:family=\"text\"><style:text-properties fo:font-weight=\"bold\""
    ));
    assert_eq!(written.looks.matches("<style:style").count(), 2);
}

#[test]
fn one_word_on_capitals() {
    // LibreOffice has one property for both of these.
    let said = |capitals| {
        let props = CharProps { capitals: Some(capitals), ..CharProps::default() };
        written(&document(vec![paragraph(ParaProps::default(), vec![looks(props, "a")])])).looks
    };
    let small = said(Capitals::Small);
    assert!(small.contains("fo:font-variant=\"small-caps\"") && !small.contains("fo:text-transform"));
    let all = said(Capitals::All);
    assert!(all.contains("fo:text-transform=\"uppercase\"") && !all.contains("fo:font-variant"));
}

#[test]
fn styles_by_their_names() {
    let mut document = document(vec![plain("a")]);
    let style = |name: &str, kind, based_on| Style { name: name.into(), kind, based_on, ..Style::default() };
    document.styles = vec![
        style("Body text", StyleKind::Paragraph, None),
        Style { chars: bold(), ..style("1st", StyleKind::Paragraph, Some(StyleId(0))) },
        style("P1", StyleKind::Character, None),
    ];
    let Block::Paragraph(p) = &mut document.sections[0].blocks[0] else { panic!() };
    p.style = Some(StyleId(1));
    p.inlines[0].style = Some(StyleId(2));
    let written = written(&document);
    // A name in XML has no space and no figure at its start, and those of automatic styles are for these.
    assert_eq!(
        written.text,
        "<text:p text:style-name=\"_31_st\"><text:span text:style-name=\"P1_2_\">a</text:span></text:p>"
    );
    for expected in [
        "<style:style style:name=\"Body_20_text\" style:display-name=\"Body text\" style:family=\"paragraph\"",
        "<style:style style:name=\"_31_st\" style:display-name=\"1st\" style:family=\"paragraph\" style:parent-style-name=\"Body_20_text\"",
        "<style:style style:name=\"P1_2_\" style:display-name=\"P1\" style:family=\"text\"",
    ] {
        assert!(written.styles.contains(expected), "{expected} in {}", written.styles);
    }
}

#[test]
fn a_page_ends_between_paragraphs() {
    let page = || Inline::new(InlineKind::Break(Break::Page));
    let one = |inlines| written(&document(vec![paragraph(ParaProps::default(), inlines)]));
    // At the start of a paragraph it is one of the whole paragraph.
    let at_start = one(vec![page(), Inline::text("a")]);
    assert_eq!(
        (at_start.text.as_str(), at_start.lost.len()),
        ("<text:p text:style-name=\"P1\">a</text:p>", 0)
    );
    assert!(at_start.looks.contains("fo:break-before=\"page\""));
    let within = one(vec![Inline::text("a"), page(), Inline::text("b")]);
    assert_eq!(within.text, "<text:p>a</text:p><text:p text:style-name=\"P1\">b</text:p>");
    assert_eq!(within.lost, [(What::ParagraphFormat, How::Approximated)]);
}

fn level(kind: NumberKind, label: Vec<LabelPart>) -> Level {
    Level { start: 1, kind, label, after: LabelEnd::Tab, ..Level::default() }
}

fn item(level: u8, start: Option<u32>, label: &str, text: &str) -> Block {
    let label =
        Label { inlines: vec![Inline::text(label)], item: Some(Item { list: ListId(0), level, start }) };
    let inlines = vec![Inline::text(text)];
    Block::Paragraph(Paragraph { label: Some(label), inlines, ..Paragraph::default() })
}

#[test]
fn lists() {
    let numbers = List {
        levels: vec![
            level(NumberKind::Decimal, vec![LabelPart::Number(0), LabelPart::Text(".".into())]),
            level(NumberKind::LowerLetter, vec![LabelPart::Number(1), LabelPart::Text(")".into())]),
        ],
        ..List::default()
    };
    let blocks = vec![
        item(0, None, "1.\t", "a"),
        item(1, None, "a)\t", "b"),
        plain("c"),
        item(0, None, "2.\t", "d"),
        item(0, Some(9), "9.\t", "e"),
    ];
    let written = written(&Document { lists: vec![numbers.clone()], ..document(blocks) });
    assert_eq!(written.lost, []);
    let start = "<text:list xml:id=\"list1\" text:style-name=\"List_1\"><text:list-item><text:p>a</text:p>";
    let expected = format!(
        "{start}<text:list><text:list-item><text:p>b</text:p></text:list-item></text:list></text:list-item></text:list><text:p>c</text:p>{}{}",
        "<text:list xml:id=\"list2\" text:style-name=\"List_1\" text:continue-list=\"list1\"><text:list-item><text:p>d</text:p></text:list-item>",
        "<text:list-item text:start-value=\"9\"><text:p>e</text:p></text:list-item></text:list>"
    );
    assert_eq!(without_styles_of_paragraphs(&written.text), expected);
    assert!(
        written.styles.contains("text:level=\"1\" style:num-format=\"1\" style:num-suffix=\".\""),
        "{}",
        written.styles
    );
    // The file has no room for another number than the list shows.
    let blocks = vec![item(0, None, "1.\t", "a"), item(0, None, "4.\t", "b")];
    let other = self::written(&Document { lists: vec![numbers], ..document(blocks) });
    assert_eq!(other.lost, [(What::List, How::Approximated)]);
}

/// An item says its own indents, which are not looked at here.
fn without_styles_of_paragraphs(text: &str) -> String {
    let mut pieces = text.split("<text:p text:style-name=\"");
    let mut out = pieces.next().unwrap().to_owned();
    for piece in pieces {
        out.push_str("<text:p");
        out.push_str(piece.split_once('"').unwrap().1);
    }
    out
}

fn cell(points: i64, join: CellJoin, text: &str) -> Cell {
    Cell { width: Length::points(points), join, blocks: vec![plain(text)], ..Cell::default() }
}

/// The elements of a table with their spans, and the text.
fn shape(text: &str) -> String {
    let mut out = String::new();
    for piece in text.split('<').skip(1) {
        let (tag, after) = piece.split_once('>').unwrap();
        let name = tag.split([' ', '/']).next().unwrap();
        let spans: String = tag.split("-spanned=\"").skip(1).map(|n| n.split_once('"').unwrap().0).collect();
        let repeated = tag.split_once("-repeated=\"").map_or("", |(_, n)| n.split_once('"').unwrap().0);
        match name {
            "table:table" => out.push('{'),
            "table:table-header-rows" => out.push('^'),
            "table:table-row" => out.push('['),
            "table:table-cell" => out.push_str(&format!("({spans}")),
            "table:covered-table-cell" => out.push_str(&format!("-{repeated}")),
            "" if tag == "/table:table-row" => out.push(']'),
            "" if tag == "/table:table-cell" => out.push(')'),
            "" if tag == "/table:table" => out.push('}'),
            _ => {}
        }
        out.push_str(after);
    }
    out
}

#[test]
fn tables() {
    use CellJoin::{First, WithAbove};
    const NONE: CellJoin = CellJoin::None;
    let row = |cells: Vec<Cell>| Row { cells, ..Row::default() };
    let shape_of = |rows: Vec<Row>| {
        let written = written(&document(vec![Block::Table(Table { rows })]));
        (shape(&written.text), written.lost)
    };
    // Cells over more columns, as other rows have edges there.
    let rows = vec![
        Row { heading: true, ..row(vec![cell(100, NONE, "a")]) },
        row(vec![cell(40, NONE, "b"), cell(60, NONE, "c")]),
        row(vec![cell(60, NONE, "d"), cell(40, NONE, "e")]),
    ];
    assert_eq!(shape_of(rows), ("{^[(3a)-2][(b)(2c)-][(2d)-(e)]}".into(), vec![]));
    // Cells that are one with those above.
    let rows = vec![
        row(vec![cell(50, First, "a"), cell(50, NONE, "b")]),
        row(vec![cell(50, WithAbove, ""), cell(50, NONE, "c")]),
        row(vec![cell(50, WithAbove, ""), cell(50, NONE, "d")]),
    ];
    assert_eq!(shape_of(rows), ("{[(3a)(b)][-(c)][-(d)]}".into(), vec![]));
    // Rows that do not begin at the same place are no table together.
    let rows = vec![
        row(vec![cell(50, NONE, "a")]),
        Row { left: Length::points(9), ..row(vec![cell(50, NONE, "b")]) },
    ];
    assert_eq!(shape_of(rows), ("{[(a)]}{[(b)]}".into(), vec![]));
}

#[test]
fn notes() {
    let mut document = document(vec![paragraph(
        ParaProps::default(),
        vec![
            Inline::text("a"),
            Inline::new(InlineKind::Note(NoteId(0))),
            Inline::new(InlineKind::Note(NoteId(1))),
        ],
    )]);
    let raised = CharProps { position: Some(Position::Super), ..CharProps::default() };
    let number = Inline { props: raised, ..Inline::new(InlineKind::NoteNumber) };
    let blocks = vec![paragraph(ParaProps::default(), vec![number, Inline::text("b")])];
    document.notes = vec![
        Note { kind: NoteKind::Footnote, blocks, ..Note::default() },
        Note { kind: NoteKind::Endnote, mark: Some("*".into()), blocks: vec![plain("c")] },
    ];
    document.footnotes.start = 3;
    let written = written(&document);
    let note = |id, class, citation, text| {
        format!(
            "<text:note text:id=\"note{id}\" text:note-class=\"{class}\"><text:note-citation{citation}</text:note-citation><text:note-body><text:p text:style-name=\"Standard\">{text}</text:p></text:note-body></text:note>"
        )
    };
    let (one, two) = (note(1, "footnote", ">3", "b"), note(2, "endnote", " text:label=\"*\">*", "c"));
    assert_eq!(written.text, format!("<text:p>a{one}{two}</text:p>"));
    assert!(written.styles.contains("text:note-class=\"footnote\" text:citation-style-name=\"Footnote_20_Symbol\" style:num-format=\"1\" text:start-value=\"2\""), "{}", written.styles);
    // The number of the second one would be there, whether the document says so or not.
    assert_eq!(written.lost, [(What::Note, How::Approximated)]);
}

/// Some notes begin with an empty paragraph, and have their number in the next one. In a file it is always in the first.
#[test]
fn a_note_has_its_number_once() {
    let number = || Inline::new(InlineKind::NoteNumber);
    let of = |all: Vec<Vec<Inline>>| {
        let inlines = vec![Inline::text("a"), Inline::new(InlineKind::Note(NoteId(0)))];
        let mut document = document(vec![paragraph(ParaProps::default(), inlines)]);
        let blocks = all.into_iter().map(|inlines| paragraph(ParaProps::default(), inlines)).collect();
        document.notes = vec![Note { blocks, ..Note::default() }];
        let written = written(&document);
        let (_, body) = written.text.split_once("<text:note-body>").unwrap();
        (
            body.split_once("</text:note-body>")
                .unwrap()
                .0
                .replace('\n', "")
                .replace(" text:style-name=\"Standard\"", ""),
            written.lost,
        )
    };
    let approximated = (What::Note, How::Approximated);
    assert_eq!(
        of(vec![vec![], vec![number(), Inline::text("b")]]),
        ("<text:p/><text:p>b</text:p>".into(), vec![approximated])
    );
    // One that it has beyond that is text.
    assert_eq!(
        of(vec![vec![number(), Inline::text("b ")], vec![number()]]),
        ("<text:p>b<text:s/></text:p><text:p>1</text:p>".into(), vec![(What::Note, How::Replaced)])
    );
    assert_eq!(
        of(vec![vec![], vec![number(), Inline::text("b "), number()]]),
        ("<text:p/><text:p>b 1</text:p>".into(), vec![(What::Note, How::Replaced), approximated])
    );
    // It is the first thing there.
    assert_eq!(
        of(vec![vec![Inline::text("a"), number(), Inline::text("b")]]),
        ("<text:p>ab</text:p>".into(), vec![approximated])
    );
}

#[test]
fn fields_and_links() {
    let field = |kind, props| {
        let field = Field { kind, result: vec![looks(props, "x")] };
        let written = written(&document(vec![paragraph(
            ParaProps::default(),
            vec![Inline::new(InlineKind::Field(field))],
        )]));
        (written.text.trim_start_matches("<text:p>").trim_end_matches("</text:p>").to_owned(), written.lost)
    };
    let word = |text: &str| FieldKind::Word(text.to_owned());
    for (kind, expected) in [
        (FieldKind::PageNumber, "<text:page-number text:select-page=\"current\">x</text:page-number>"),
        (FieldKind::PageCount, "<text:page-count>x</text:page-count>"),
        (word("TITLE"), "<text:title>x</text:title>"),
        (
            word("REF p \\h"),
            "<text:bookmark-ref text:ref-name=\"p\" text:reference-format=\"text\">x</text:bookmark-ref>",
        ),
        (
            FieldKind::Link("http://a.b/?c&d".into()),
            "<text:a xlink:type=\"simple\" xlink:href=\"http://a.b/?c&amp;d\">x</text:a>",
        ),
    ] {
        assert_eq!(field(kind.clone(), CharProps::default()), (expected.to_owned(), vec![]), "{kind:?}");
    }
    let (text, lost) = field(word("SEQ Figure"), CharProps::default());
    assert_eq!((text.as_str(), lost), ("x", vec![(What::Field, How::Replaced)]));
}

#[test]
fn pages() {
    let header = |text: &str| Bands { other: Some(vec![plain(text)]), ..Bands::default() };
    let mut document = document(vec![plain("a")]);
    document.sections[0].headers = header("h");
    document.sections.extend([
        // Other columns on the same page.
        Section {
            start: SectionStart::Continuous,
            columns: Columns { count: 2, gap: Length::points(9), ..Columns::default() },
            blocks: vec![plain("b")],
            ..Section::default()
        },
        Section {
            start: SectionStart::EvenPage,
            first_page: Some(4),
            blocks: vec![plain("c")],
            ..Section::default()
        },
    ]);
    let written = written(&document);
    let expected = "<text:p>a</text:p><text:section text:style-name=\"Sect1\" text:name=\"Section1\"><text:p>b</text:p></text:section><text:p text:style-name=\"P1\">c</text:p>";
    assert_eq!((written.text.as_str(), written.lost.len()), (expected, 0));
    assert!(
        written.looks.contains("style:master-page-name=\"Page_2\"")
            && written.looks.contains("style:page-number=\"4\"")
    );
    let masters = between(&written.styles, "<office:master-styles>", "</office:master-styles>");
    let names: Vec<_> = masters
        .split("<style:master-page style:name=\"")
        .skip(1)
        .map(|m| m.split('"').next().unwrap())
        .collect();
    // The page on which it begins is a left one, those after it are of all kinds.
    assert_eq!(names, ["Standard", "Page_2", "Page_2_after"]);
    assert_eq!(
        masters
            .matches("<style:header><text:p text:style-name=\"Standard\">h</text:p></style:header>")
            .count(),
        3
    );
    assert!(written.styles.contains("style:page-usage=\"left\""));
}

/// A section that goes on in the midst of a page cannot have other margins. It starts a page, and if it was at the start of one, there
/// is no empty page between.
#[test]
fn a_section_right_after_a_new_page() {
    let texts = |last: Vec<Inline>, start| {
        let mut document = document(vec![plain("a"), paragraph(ParaProps::default(), last)]);
        let page =
            Page { margins: Sides { left: Length::points(9), ..Page::default().margins }, ..Page::default() };
        document.sections.push(Section { start, page, blocks: vec![plain("b")], ..Section::default() });
        written(&document).text
    };
    let turn = || Inline::new(InlineKind::Break(Break::Page));
    let end = "<text:p text:style-name=\"P1\">b</text:p>";
    let on = SectionStart::Continuous;
    assert_eq!(texts(vec![turn()], on), format!("<text:p>a</text:p><text:p/>{end}"));
    assert_eq!(
        texts(vec![looks(CharProps::default(), "x"), turn()], on),
        format!("<text:p>a</text:p><text:p>x</text:p>{end}")
    );
    let two = "<text:p>a</text:p><text:p text:style-name=\"P1\"/><text:p text:style-name=\"P2\">b</text:p>";
    assert_eq!(texts(vec![turn()], SectionStart::Page), two);
}

/// A kind of pages has a header or has none: an empty one would take room.
#[test]
fn a_header_on_the_first_page_only() {
    let mut document = document(vec![plain("a")]);
    let section = &mut document.sections[0];
    section.first_page_differs = true;
    section.headers.first = Some(vec![plain("h")]);
    let written = written(&document);
    let masters = between(&written.styles, "<office:master-styles>", "</office:master-styles>");
    assert_eq!(masters.matches("<style:header>").count(), 1);
    assert!(
        masters.contains("style:next-style-name=\"Standard_after\"") && !masters.contains("header-first")
    );
}

#[test]
fn pictures() {
    // The start of a picture of 200 by 100 dots.
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\xc8\0\0\0\x64\x08\x02\0\0\0".to_vec();
    data.extend([0; 40]);
    let placed = PlacedPicture {
        width: Some(Length::points(75)),
        height: Some(Length::points(75)),
        crop: Sides { left: Length::points(25), ..Sides::default() },
        description: Some("d".into()),
        ..PlacedPicture::new(PictureId(0))
    };
    let mut document =
        document(vec![paragraph(ParaProps::default(), vec![Inline::new(InlineKind::Picture(placed))])]);
    document.pictures = vec![Picture { kind: PictureKind::Png, data: data.clone().into() }];
    let (file, losses) = write(&document, &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(part_of(&file, "Pictures/1.png"), data);
    let list = part(&file, "META-INF/manifest.xml");
    assert!(list.contains("manifest:full-path=\"Pictures/1.png\" manifest:media-type=\"image/png\""));
    let (again, losses) = open(&file.to_bytes(), &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!((&again.sections, &again.pictures), (&document.sections, &document.pictures));
}

fn part_of(file: &File, name: &str) -> Vec<u8> {
    let parts = file.parts(&Limits::default()).unwrap();
    parts.into_iter().find(|part| part.name == name).unwrap().data
}

#[test]
fn what_there_is_no_place_for() {
    use How::*;
    let say = |props: ParaProps| written(&document(vec![paragraph(props, vec![Inline::text("a")])])).lost;
    let bar = TabStop { position: Length::points(9), kind: TabKind::Bar, leader: TabLeader::None };
    assert_eq!(
        say(ParaProps { tabs: Some(vec![bar]), ..ParaProps::default() }),
        [(What::ParagraphFormat, Dropped)]
    );

    let mut with_note = document(vec![plain("a")]);
    let note = Inline::new(InlineKind::Note(NoteId(0)));
    with_note.sections[0].headers.other = Some(vec![paragraph(ParaProps::default(), vec![note])]);
    with_note.notes = vec![Note { blocks: vec![plain("n")], ..Note::default() }];
    assert_eq!(written(&with_note).lost, [(What::Note, Approximated)]);

    let mut middle = document(vec![plain("a")]);
    middle.sections[0].align = VerticalAlign::Middle;
    assert_eq!(written(&middle).lost, [(What::Section, Dropped)]);
}

#[test]
fn how_a_file_is_laid_out_goes_back_into_it() {
    let settings =
        |document: &Document| part(&write(document, &Limits::default()).unwrap().0, "settings.xml");
    let of_ours = document(vec![plain("a")]);
    assert!(settings(&of_ours).contains("config:name=\"TabOverMargin\" config:type=\"boolean\">true<"));
    let (file, _) = write(&of_ours, &Limits::default()).unwrap();
    let (again, _) = open(&file.to_bytes(), &Limits::default()).unwrap();
    assert!(again.own.is_empty());

    let mut parts = file.parts(&Limits::default()).unwrap();
    for part in &mut parts {
        let text = String::from_utf8(std::mem::take(&mut part.data)).unwrap();
        let text = text.replace(
            "TabOverMargin\" config:type=\"boolean\">true",
            "TabOverMargin\" config:type=\"boolean\">false",
        );
        part.data = text
            .replace("<style:text-properties ", "<style:text-properties style:letter-kerning=\"true\" ")
            .into_bytes();
    }
    let other = File::from_parts(&parts).unwrap();
    let (other, _) = open(&other.to_bytes(), &Limits::default()).unwrap();
    assert_eq!(other.own.len(), 1);
    assert!(settings(&other).contains("config:name=\"TabOverMargin\" config:type=\"boolean\">false<"));
    assert!(written(&other).styles.contains("style:letter-kerning=\"true\""));
}

/// LibreOffice takes other things for a file with settings that does not say them than for one without any.
#[test]
fn a_file_without_settings_does_not_become_an_old_one() {
    let (file, _) = write(&document(vec![plain("a")]), &Limits::default()).unwrap();
    let mut parts = file.parts(&Limits::default()).unwrap();
    parts.retain(|part| part.name != "settings.xml");
    let (document, _) = open(&File::from_parts(&parts).unwrap().to_bytes(), &Limits::default()).unwrap();
    let written = part(&write(&document, &Limits::default()).unwrap().0, "settings.xml");
    assert!(written.contains("config:name=\"UseFormerLineSpacing\" config:type=\"boolean\">false<"));
    assert!(
        written.contains("config:name=\"PrinterIndependentLayout\" config:type=\"string\">high-resolution<")
    );
}

#[test]
fn room_above_and_below_goes_together() {
    let room = |above, below: Option<i64>| ParaProps {
        above: Some(Length::points(above)),
        below: below.map(Length::points),
        ..ParaProps::default()
    };
    let style = Style { kind: StyleKind::Paragraph, name: "One".into(), ..Style::default() };
    let one = Style { paras: room(7, Some(8)), ..style.clone() };
    let two = Style { name: "Two".into(), based_on: Some(StyleId(0)), paras: room(9, None), ..style };
    let paragraph = Paragraph { style: Some(StyleId(0)), props: room(5, None), ..Paragraph::default() };
    let mut document = document(vec![Block::Paragraph(paragraph)]);
    document.styles.extend([one, two]);
    let written = written(&document);
    // LibreOffice takes what is not said here for nothing at all, and not for what the style has.
    assert!(written.styles.contains("fo:margin-top=\"9pt\" fo:margin-bottom=\"8pt\""));
    assert!(written.looks.contains("fo:margin-top=\"5pt\" fo:margin-bottom=\"8pt\""));
}

#[test]
fn tab_stops_count_from_where_they_did() {
    let tabs = vec![TabStop { position: Length::points(50), ..TabStop::default() }];
    let style = Style { kind: StyleKind::Paragraph, name: "Tabbed".into(), ..Style::default() };
    let style = Style { paras: ParaProps { tabs: Some(tabs), ..ParaProps::default() }, ..style };
    let indented = ParaProps { left: Some(Length::points(20)), ..ParaProps::default() };
    let mut paragraph = Paragraph { style: Some(StyleId(0)), props: indented, ..Paragraph::default() };
    paragraph.inlines.push(Inline::text("a"));
    let mut document = document(vec![Block::Paragraph(paragraph)]);
    document.styles.push(style);
    let from_edge = written(&document);
    assert!(from_edge.styles.contains("style:position=\"50pt\""));
    assert!(!from_edge.looks.contains("style:position"));

    // The paragraph has to say them itself, or its margin would shift them.
    let own = |data: &str| Own { format: "odt", key: "layout", data: data.as_bytes().into() };
    document.own.push(own("TabsRelativeToIndent=true\n"));
    let from_indent = written(&document);
    assert!(from_indent.styles.contains("style:position=\"50pt\""));
    assert!(from_indent.looks.contains("style:position=\"30pt\""));
    let (file, _) = write(&document, &Limits::default()).unwrap();
    assert!(part(&file, "settings.xml").contains("\"TabsRelativeToIndent\" config:type=\"boolean\">true<"));
    let (again, _) = open(&file.to_bytes(), &Limits::default()).unwrap();
    assert_eq!(again.own.len(), 1);
    let Block::Paragraph(paragraph) = &again.sections[0].blocks[0] else { panic!() };
    assert_eq!(
        again.paras_at(&paragraph.props, paragraph.style).tabs.unwrap()[0].position,
        Length::points(50)
    );
}

#[test]
fn within_the_limits() {
    let mut deep = plain("a");
    for _ in 0..200 {
        let cell = Cell { blocks: vec![deep], width: Length::points(9), ..Cell::default() };
        deep = Block::Table(Table { rows: vec![Row { cells: vec![cell], ..Row::default() }] });
    }
    assert!(matches!(save(&document(vec![deep]), &Limits::default()), Err(Error::Limit(_))));
    let small = Limits { memory: 100_000, ..Limits::default() };
    assert!(matches!(save(&document(vec![plain(&"a".repeat(1_000_000))]), &small), Err(Error::Limit(_))));
}

/// The file says of letters whether they stand closer in pairs, and a document from which size on.
#[test]
fn letters_closer_in_pairs() {
    let chars = |size: Option<i64>, from: Option<i64>| CharProps {
        size: size.map(Length::points),
        kerning: from.map(Length::points),
        ..CharProps::default()
    };
    let run = |props: CharProps| Inline { props, ..Inline::text("a") };
    let mut paragraph = Paragraph { style: Some(StyleId(0)), ..Paragraph::default() };
    paragraph.inlines = vec![run(chars(None, None)), run(chars(Some(14), None)), run(chars(None, Some(0)))];
    let mut document = document(vec![Block::Paragraph(paragraph)]);
    document.styles.push(Style { name: "One".into(), chars: chars(Some(10), Some(14)), ..Style::default() });
    document.styles.push(Style {
        name: "Two".into(),
        based_on: Some(StyleId(0)),
        chars: chars(Some(20), None),
        ..Style::default()
    });
    let (file, lost) = write(&document, &Limits::default()).unwrap();
    assert!(lost.is_empty());
    let (now, _) = open(&file.to_bytes(), &Limits::default()).unwrap();
    let is_closer = |props: CharProps| props.kerning.map(|from| from > Length::ZERO);
    let of_style = |n: u32| is_closer(now.chars_of_style(Some(StyleId(n))));
    assert_eq!((of_style(0), of_style(1)), (Some(false), Some(true)));
    let Block::Paragraph(paragraph) = &now.sections[0].blocks[0] else { panic!() };
    let runs: Vec<_> = paragraph
        .inlines
        .iter()
        .map(|inline| is_closer(now.chars_at(&inline.props, inline.style, paragraph.style)))
        .collect();
    assert_eq!(runs, [Some(false), Some(true), Some(false)]);
}

/// LibreOffice does not look for them in the default style.
#[test]
fn tab_stops_of_the_whole_document_stand_in_the_styles_too() {
    let mut document = document(vec![plain("a")]);
    let tabs = vec![TabStop { position: Length::points(50), ..TabStop::default() }];
    document.default_paras.tabs = Some(tabs);
    let count = |document: &Document| written(document).styles.matches("style:position=\"50pt\"").count();
    assert_eq!(count(&document), 2);
    let (file, losses) = write(&document, &Limits::default()).unwrap();
    assert!(losses.is_empty());
    let (again, _) = open(&file.to_bytes(), &Limits::default()).unwrap();
    assert_eq!(again.default_paras.tabs, document.default_paras.tabs);
    assert!(again.styles.is_empty());

    // One that is based on another has them from there.
    let style = |name: &str, base| Style { name: name.into(), based_on: base, ..Style::default() };
    document.styles = vec![style("Standard", None), style("Body", Some(StyleId(0))), style("Free", None)];
    assert_eq!(count(&document), 3);
    let (file, _) = write(&document, &Limits::default()).unwrap();
    let (again, _) = open(&file.to_bytes(), &Limits::default()).unwrap();
    assert_eq!(again.styles.len(), 3);
    assert!(again.styles.iter().all(|style| style.paras.is_empty()));
}

/// LibreOffice gives paragraphs of notes, headers and footers that name no style one of its own, with other tab stops and sizes.
#[test]
fn text_beside_the_main_one_names_the_usual_style() {
    let bold = CharProps { bold: Some(true), ..CharProps::default() };
    let own = ParaProps { alignment: Some(Alignment::Center), ..ParaProps::default() };
    let mut document = document(vec![plain("a")]);
    document.sections[0].footers.other = Some(vec![plain("b"), paragraph(own, vec![Inline::text("c")])]);
    let first = written(&document);
    assert_eq!(first.text, "<text:p>a</text:p>");
    let usual = "<style:style style:name=\"Standard\" style:family=\"paragraph\" style:next-style-name=\"Standard\"/>";
    assert_eq!(first.styles.matches(usual).count(), 1);
    assert!(first.styles.contains("<text:p text:style-name=\"Standard\">b</text:p>"));
    assert!(first.styles.contains("style:parent-style-name=\"Standard\""));
    // A style of the document that has the name is not made again.
    let style = Style { name: "Standard".into(), chars: bold, ..Style::default() };
    document.styles.push(style);
    assert_eq!(written(&document).styles.matches("style:name=\"Standard\" style:family").count(), 1);
}

#[test]
fn a_heading_without_a_style_says_that_it_has_none_of_a_program() {
    let heading = ParaProps { outline_level: Some(2), ..ParaProps::default() };
    let written = written(&document(vec![paragraph(heading, vec![Inline::text("a")])]));
    assert_eq!(written.text, "<text:h text:style-name=\"P1\" text:outline-level=\"2\">a</text:h>");
    assert!(written.looks.contains("<style:style style:name=\"P1\" style:family=\"paragraph\"/>"));
}
