//! What a document has of a file, from files made here by hand.

use docmeleon_abiword::{File, is_abiword, open};
use docmeleon_core::{Color, Error, How, Length, Limits, Losses, What};
use docmeleon_text::*;

/// Paragraphs that say nothing are of this style.
const STYLES: &str = r#"<styles>
<s type="P" name="Normal" followedby="Current Settings" props="font-family:Times New Roman; font-size:12pt; margin-top:0pt; line-height:1.0; default-tab-interval:0.4in"/>
<s type="P" name="Heading 1" basedon="Normal" followedby="Normal" props="font-family:Arial; font-size:17pt; font-weight:bold; keep-with-next:1; line-height:1.0"/>
<s type="C" name="Strong" props="font-weight:bold"/>
</styles>
"#;

/// A file with this in its element for a document.
fn file(inside: &str) -> Vec<u8> {
    format!("<?xml version=\"1.0\"?>\n<!DOCTYPE abiword>\n<abiword version=\"2.8.6\" fileformat=\"1.1\">\n{inside}\n</abiword>\n")
        .into_bytes()
}

fn read(inside: &str) -> (Document, Losses) {
    open(&file(inside), &Limits::default()).expect("a file of AbiWord")
}

/// Reads one section with this in it, of which nothing is lost.
fn section(inside: &str) -> Document {
    let (document, losses) = read(&format!("{STYLES}<section>\n{inside}\n</section>"));
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let mut all = Vec::new();
    for block in blocks {
        let Block::Paragraph(paragraph) = block else { panic!("a table") };
        all.push(paragraph);
    }
    all
}

fn table(block: &Block) -> &Table {
    let Block::Table(table) = block else { panic!("a paragraph") };
    table
}

/// The text of inlines: `»` is a tab, `¶` a new page, `|` a new column, `/` a new line, `*` the mark of a note, `#` a number, `[…]` a link.
fn text(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Break(Break::Page) => "¶".into(),
        InlineKind::Break(Break::Column) => "|".into(),
        InlineKind::Note(_) => "*".into(),
        InlineKind::NoteNumber => "#".into(),
        InlineKind::Field(Field { kind: FieldKind::Link(_), result }) => format!("[{}]", text(result)),
        InlineKind::Field(_) => "#".into(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| text(&paragraph.inlines)).collect()
}

fn lost(losses: &Losses) -> Vec<(What, How)> {
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

#[test]
fn what_is_a_file_of_abiword() {
    let data = file("<section><p>Alpha</p></section>");
    let parsed = File::parse(&data).unwrap();
    assert_eq!((parsed.version(), parsed.is_packed(), parsed.is_template()), (Some("2.8.6"), false, false));
    assert_eq!(parsed.to_bytes(), data);
    for other in
        ["", "<", "<html/>", "<?xml version=\"1.0\"?><!-- <abiword> --><html><abiword/></html>", "abiword"]
    {
        assert!(!is_abiword(other.as_bytes()), "{other}");
        assert_eq!(File::parse(other.as_bytes()), Err(Error::NotThisFormat), "{other}");
    }
    for own in [
        "<abiword/>",
        "\u{feff}<awml:abiword xmlns:awml=\"http://www.abisource.com/awml.dtd\" template=\"true\"/>",
        "\n<awml>",
    ] {
        let (document, _) = open(own.as_bytes(), &Limits::default()).unwrap();
        assert_eq!(texts(&document.sections[0].blocks), [""], "{own}");
    }
}

/// One that gzip packed: here in a block that says it is as it was.
#[test]
fn a_packed_file() {
    let data = file("<section><p>Alpha</p></section>");
    let len = u16::try_from(data.len()).unwrap();
    let mut packed = b"\x1f\x8b\x08\0\0\0\0\0\0\x03\x01".to_vec();
    packed.extend([len.to_le_bytes(), (!len).to_le_bytes()].concat());
    packed.extend(&data);
    packed.extend([0; 8]);
    let parsed = File::parse(&packed).unwrap();
    assert!(parsed.is_packed() && parsed.to_bytes() == packed);
    assert_eq!(open(&packed, &Limits::default()), open(&data, &Limits::default()));
    let (document, losses) = open(&packed[..packed.len() - 40], &Limits::default()).unwrap();
    assert_eq!(document.sections.len(), 1);
    assert_eq!(lost(&losses), [(What::Damage, How::Approximated)]);
}

#[test]
fn letters() {
    let document = section(concat!(
        "<p props=\"font-size:10pt\">a<c props=\"font-weight:bold; font-style:italic\">b<c props=\"font-weight:normal\">c</c></c>",
        "<c props=\"text-decoration:underline line-through; text-position:superscript; color:ff8000; bgcolor:00ff00\">d</c>",
        "<c props=\"font-family:Courier New; lang:nl-NL; display:none; font-variant:small-caps\">e</c></p>",
        "<p><c style=\"Strong\">f</c><c style=\"Heading 1\">g</c>&amp;&#8364;</p>",
        "<p style=\"Strong\">h</p>",
    ));
    let all = paragraphs(&document.sections[0].blocks);
    let first = &all[0].inlines;
    assert_eq!(text(first), "abcde");
    let bold = |inline: &Inline| (inline.props.bold, inline.props.italic);
    assert_eq!(
        [0, 1, 2].map(|i| bold(&first[i])),
        [(None, None), (Some(true), Some(true)), (Some(false), Some(true))]
    );
    assert!(first.iter().all(|inline| inline.props.size == Some(Length::points(10))));
    let look = &first[3].props;
    assert_eq!((look.underline, look.strike), (Some(Underline::Single), Some(Strike::Single)));
    assert_eq!(look.position, Some(Position::Super));
    assert_eq!(look.color, Some(Color::Rgb(docmeleon_core::Rgb::from_bytes([0xff, 0x80, 0]))));
    let look = &first[4].props;
    assert_eq!((look.font.as_deref(), look.language.as_deref()), (Some("Courier New"), Some("nl-NL")));
    assert_eq!((look.hidden, look.capitals), (Some(true), Some(Capitals::Small)));

    let second = &all[1].inlines;
    assert_eq!(text(second), "fg&€");
    assert_eq!(document.style(second[0].style.unwrap()).unwrap().name, "Strong");
    // A paragraph that names a style of characters is a usual one with such letters.
    assert_eq!(document.style(all[2].style.unwrap()).unwrap().name, "Normal");
    assert_eq!(document.style(all[2].inlines[0].style.unwrap()).unwrap().name, "Strong");
    // The style of a paragraph gives letters what it says of them.
    assert_eq!((second[1].style, second[1].props.size), (None, Some(Length::points(17))));
}

#[test]
fn paragraphs_and_styles() {
    let document = section(concat!(
        "<p style=\"Heading 1\">One</p>",
        "<p props=\"text-align:justify; margin-left:1in; text-indent:-0.5in; margin-top:6pt; line-height:12pt+; ",
        "tabstops:3in/R1,1in/L0,2in/C0; dom-dir:rtl; widows:2; left-style:1; left-thickness:2pt\">Two\tthree</p>",
    ));
    assert_eq!(document.default_tab, Some(Length::twips(576)));
    let all = paragraphs(&document.sections[0].blocks);
    let style = |paragraph: &Paragraph| document.style(paragraph.style.unwrap()).unwrap();
    assert_eq!([style(all[0]).name.as_str(), style(all[1]).name.as_str()], ["Heading 1", "Normal"]);
    assert_eq!(document.style(style(all[0]).based_on.unwrap()).unwrap().name, "Normal");
    assert_eq!(style(all[0]).paras.keep_with_next, Some(true));
    assert_eq!(style(all[0]).paras.line_spacing, Some(LineSpacing::Multiple(Lines::new(1, 1))));
    let props = &all[1].props;
    assert_eq!((props.alignment, props.right_to_left), (Some(Alignment::Justify), Some(true)));
    assert_eq!((props.left, props.first_line), (Some(Length::points(72)), Some(Length::points(-36))));
    assert_eq!((props.above, props.widow_control), (Some(Length::points(6)), Some(true)));
    assert_eq!(props.line_spacing, Some(LineSpacing::AtLeast(Length::points(12))));
    let tabs: Vec<_> = props
        .tabs
        .iter()
        .flatten()
        .map(|tab| (tab.position.smallest() / Length::PER_INCH, tab.kind, tab.leader))
        .collect();
    let none = TabLeader::None;
    assert_eq!(
        tabs,
        [(1, TabKind::Left, none), (2, TabKind::Center, none), (3, TabKind::Right, TabLeader::Dots)]
    );
    let borders = props.borders.unwrap();
    assert_eq!(borders.sides.left.unwrap().width, Length::points(2));
    assert_eq!(borders.sides.right, None);
    assert_eq!(text(&all[1].inlines), "Two»three");
}

/// Styles that the program has and a file does not are made; the names of attributes and elements were in capitals once.
#[test]
fn styles_of_the_program_and_old_files() {
    let (document, losses) = read(concat!(
        "<SECTION>\n<P STYLE=\"Heading 2\" PROPS=\"text-align:center\">\n    One\n    <C PROPS=\"font-weight:bold\">two</C>\n   three\n</P>\n",
        "<p style=\"Mine\">x</p><p style=\"None\">y</p></SECTION>",
    ));
    assert!(losses.is_empty(), "{losses:?}");
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(text(&all[0].inlines), "One two three");
    assert_eq!(all[0].props.alignment, Some(Alignment::Center));
    let style = document.style(all[0].style.unwrap()).unwrap();
    assert_eq!((style.name.as_str(), style.chars.size), ("Heading 2", Some(Length::points(14))));
    assert_eq!(document.style(all[1].style.unwrap()).unwrap().name, "Mine");
    assert_eq!(all[2].style, None);
}

#[test]
fn styles_in_a_circle() {
    let (document, _) = read(concat!(
        "<styles><s type=\"P\" name=\"A\" basedon=\"B\"/><s type=\"P\" name=\"B\" basedon=\"A\"/>",
        "<s type=\"P\" name=\"C\" basedon=\"C\"/></styles><section><p style=\"A\">x</p></section>",
    ));
    for style in 0..document.styles.len() {
        let mut at = Some(StyleId(style as u32));
        for _ in 0..=document.styles.len() {
            at = at.and_then(|id| document.style(id).unwrap().based_on);
        }
        assert_eq!(at, None);
    }
}

fn labels(blocks: &[Block]) -> Vec<String> {
    let label = |paragraph: &&Paragraph| {
        paragraph.label.as_ref().map_or("-".into(), |label| text(&label.inlines).replace('»', ""))
    };
    paragraphs(blocks).iter().map(label).collect()
}

#[test]
fn lists() {
    let item = |list: &str, words: &str, text: &str| {
        format!(
            "<p listid=\"{list}\" level=\"1\" props=\"margin-left:0.5in; text-indent:-0.3in; {words}\"><field type=\"list_label\"/><c>\t</c>{text}</p>"
        )
    };
    let document = section(
        &[
            item("1000", "list-style:Numbered List; list-delim:(%L); start-value:3", "a"),
            item("1001", "", "b"),
            item("1001", "", "c"),
            "<p listid=\"0\">between</p>".into(),
            item("1000", "", "d"),
            item("1002", "list-style:Bullet List; start-value:0", "e"),
            item("1003", "", "f"),
            item("1003", "", "g"),
            item("1004", "", "h"),
        ]
        .concat(),
    );
    // Without the words of the file for its lists all are what their first items say.
    assert_eq!(labels(&document.sections[0].blocks), ["(3)", "1", "2", "-", "(4)", "•", "1", "2", "1"]);

    let (document, losses) = read(&format!(
        concat!(
            "<lists><l id=\"1000\" parentid=\"0\" type=\"0\" start-value=\"1\" list-delim=\"%L.\" list-decimal=\".\"/>",
            "<l id=\"1001\" parentid=\"1000\" type=\"0\" start-value=\"1\" list-delim=\"%L.\" list-decimal=\".\"/>",
            "<l id=\"1002\" parentid=\"1001\" type=\"3\" start-value=\"1\" list-delim=\"%L)\" list-decimal=\"NULL\"/>",
            "<l id=\"1003\" parentid=\"1000\" type=\"0\" start-value=\"1\" list-delim=\"%L.\" list-decimal=\".\"/></lists>",
            "<section>{}{}{}{}{}{}{}{}</section>"
        ),
        item("1000", "", "a"),
        item("1001", "", "b"),
        item("1001", "", "c"),
        item("1002", "", "d"),
        item("1002", "", "e"),
        item("1000", "", "f"),
        item("1003", "", "g"),
        item("1001", "", "h"),
    ));
    assert!(losses.is_empty(), "{losses:?}");
    let blocks = &document.sections[0].blocks;
    assert_eq!(labels(blocks), ["1.", "1.1.", "1.2.", "i)", "ii)", "2.", "2.1.", "2.3."]);
    assert_eq!(texts(blocks)[0], "a");
    assert_eq!((document.lists.len(), document.lists[0].levels.len()), (1, 3));
    assert_eq!(document.lists[0].levels[0].after, LabelEnd::Tab);
    assert_eq!(document.lists[0].levels[0].paras.left, Some(Length::points(36)));
}

#[test]
fn breaks_fields_and_links() {
    let document = section(concat!(
        "<p>a<br/>b<pbr/>c<cbr/>d <field type=\"page_number\"/>/<field type=\"page_count\"/></p>",
        "<p><bookmark type=\"start\" name=\"here\"/>x<bookmark type=\"end\" name=\"here\"/>",
        "<a xlink:href=\"http%3a//example.org/\">one <c props=\"font-weight:bold\">two</c></a><a xlink:href=\"#here\">three</a></p>",
    ));
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(text(&all[0].inlines), "a/b¶c|d #/#");
    let kinds: Vec<_> = all[1].inlines.iter().map(|inline| inline.kind.clone()).collect();
    assert_eq!(kinds[0], InlineKind::Bookmark(Bookmark::Start("here".into())));
    assert_eq!(kinds[2], InlineKind::Bookmark(Bookmark::End("here".into())));
    let to = |kind: &InlineKind| match kind {
        InlineKind::Field(Field { kind: FieldKind::Link(to), result }) => (to.clone(), text(result)),
        other => panic!("{other:?}"),
    };
    assert_eq!(to(&kinds[3]), ("http://example.org/".into(), "one two".into()));
    assert_eq!(to(&kinds[4]), ("#here".into(), "three".into()));
}

#[test]
fn notes() {
    let (document, losses) = read(concat!(
        "<abiword/><section><p>a<field type=\"footnote_ref\" footnote-id=\"0\" props=\"text-position:superscript\"/>",
        "<foot footnote-id=\"0\"><p><field type=\"footnote_anchor\" footnote-id=\"0\"/>\tSaid <foot><p>deeper</p></foot></p></foot>",
        "b<field type=\"endnote_ref\" endnote-id=\"1\"/><endnote endnote-id=\"1\"><p>At the end</p></endnote></p></section>",
    ));
    assert_eq!(lost(&losses), [(What::Note, How::Approximated)]);
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(text(&all[0].inlines), "a*b*");
    assert_eq!(all[0].inlines[1].props.position, Some(Position::Super));
    let kinds: Vec<_> = document.notes.iter().map(|note| (note.kind, texts(&note.blocks))).collect();
    assert_eq!(kinds[0], (NoteKind::Footnote, vec!["#»Said ".to_owned(), "deeper".into()]));
    assert_eq!(kinds[1], (NoteKind::Endnote, vec!["At the end".to_owned()]));

    let root = "<abiword props=\"document-footnote-type:lower-roman; document-footnote-initial:4; document-footnote-restart-page:1; document-endnote-type:upper; lang:nl-NL\"><section><p>x</p></section></abiword>";
    let (document, _) = open(root.as_bytes(), &Limits::default()).unwrap();
    let NoteNumbers { kind, start, again, .. } = document.footnotes;
    assert_eq!((kind, start, again), (NumberKind::LowerRoman, 4, NumbersAgain::Page));
    assert_eq!(document.endnotes.kind, NumberKind::UpperLetter);
    assert_eq!(document.default_chars.language.as_deref(), Some("nl-NL"));
}

#[test]
fn sections_and_headers() {
    let (document, losses) = read(concat!(
        "<pagesize pagetype=\"A5\" orientation=\"landscape\" width=\"148\" height=\"210\" units=\"mm\" page-scale=\"1.0\"/>",
        "<section header=\"1\" header-first=\"2\" footer=\"3\" props=\"page-margin-left:0.5in; page-margin-top:1in; page-margin-header:0.4in; columns:2; column-gap:0.3in; column-line:on\"><p>a</p></section>",
        "<section header=\"1\" header-first=\"2\" footer=\"3\" props=\"page-margin-left:0.5in; page-margin-top:1in; page-margin-header:0.4in\"><p>b</p></section>",
        "<section header-even=\"4\" props=\"section-restart:1; section-restart-value:7; page-width:5in; page-height:6in\"><p>c</p></section>",
        "<section id=\"1\" type=\"header\"><p>All</p></section>",
        "<section id=\"2\" type=\"header-first\"><p>First</p></section>",
        "<section id=\"3\" type=\"footer\"><p><field type=\"page_number\"/></p></section>",
        "<section id=\"4\" type=\"header-even\"><p>Even</p></section>",
        "<section id=\"5\" type=\"header\"><p>Of nothing</p></section>",
    ));
    assert_eq!(lost(&losses), [(What::Header, How::Dropped)]);
    let [one, two, three] = &document.sections[..] else { panic!() };
    assert_eq!(one.page.width.smallest() * 254 / Length::PER_INCH, 2100);
    assert_eq!((one.page.margins.left, one.page.margins.top), (Length::points(36), Length::points(72)));
    assert_eq!(one.page.header, Length::twips(576));
    assert_eq!((one.columns.count, one.columns.gap, one.columns.line), (2, Length::twips(432), true));
    assert_eq!((two.columns.count, two.start), (1, SectionStart::Continuous));
    assert_eq!(
        (three.page.width, three.start, three.first_page),
        (Length::points(360), SectionStart::Page, Some(7))
    );
    let shown = |blocks: &Option<Vec<Block>>| blocks.as_ref().map(|blocks| texts(blocks).concat());
    assert_eq!(
        (shown(&one.headers.other), shown(&one.headers.first)),
        (Some("All".into()), Some("First".into()))
    );
    assert_eq!(shown(&one.headers.even), Some("All".into()));
    assert_eq!(shown(&one.footers.other), Some("#".into()));
    assert!(one.first_page_differs && document.even_pages_differ);
    // One that is not there is that of the section before.
    assert_eq!(two.headers, Bands::default());
    assert_eq!(
        (shown(&three.headers.other), shown(&three.headers.even)),
        (Some(String::new()), Some("Even".into()))
    );
}

#[test]
fn tables() {
    let cell = |place: [u32; 4], more: &str, inside: &str| {
        let [left, right, top, bottom] = place;
        format!(
            "<cell props=\"left-attach:{left}; right-attach:{right}; top-attach:{top}; bot-attach:{bottom}; {more}\">{inside}</cell>"
        )
    };
    let inner = format!("<p>d</p><table>{}</table>", cell([0, 1, 0, 1], "", "<p>in</p>"));
    let document = section(&format!(
        "<table props=\"table-column-props:1in/2in/3in/; table-row-heights:0.5in//; table-column-leftpos:0.1in; table-col-spacing:0.05in\">{}{}{}{}</table><p>after</p>",
        cell([0, 1, 0, 2], "vert-align:50; background-color:ffff00", "<p>a</p>"),
        cell([1, 3, 0, 1], "left-style:0; top-style:2; top-color:ff0000; top-thickness:3pt", "<p>b</p>"),
        cell([1, 2, 1, 2], "", ""),
        cell([2, 3, 1, 2], "", &inner),
    ));
    let blocks = &document.sections[0].blocks;
    let table = table(&blocks[0]);
    let width = |cell: &Cell| cell.width.smallest() / Length::PER_INCH;
    let rows: Vec<Vec<_>> = table
        .rows
        .iter()
        .map(|row| row.cells.iter().map(|cell| (width(cell), cell.join)).collect())
        .collect();
    assert_eq!(rows[0], [(1, CellJoin::First), (5, CellJoin::None)]);
    assert_eq!(rows[1], [(1, CellJoin::WithAbove), (2, CellJoin::None), (3, CellJoin::None)]);
    assert_eq!(table.rows[0].height, RowHeight::AtLeast(Length::points(36)));
    assert_eq!((table.rows[1].height, table.rows[0].left), (RowHeight::Auto, Length::twips(144)));
    assert_eq!(table.rows[0].padding.left, Length::twips(72));
    let [first, second] = &table.rows[0].cells[..] else { panic!() };
    assert_eq!(first.align, VerticalAlign::Middle);
    assert_eq!(first.fill, Color::Rgb(docmeleon_core::Rgb::from_bytes([255, 255, 0])));
    assert!(first.borders.left.is_some() && second.borders.left.is_none());
    let top = second.borders.top.unwrap();
    assert_eq!((top.kind, top.width), (BorderKind::Dotted, Length::points(3)));
    assert_eq!(texts(&table.rows[1].cells[1].blocks), [""]);
    let Block::Table(inner) = &table.rows[1].cells[2].blocks[1] else { panic!() };
    assert_eq!(texts(&inner.rows[0].cells[0].blocks), ["in"]);
    assert_eq!(texts(&blocks[1..]), ["after"]);
}

/// Cells that lie on each other, are far away, or say nothing.
#[test]
fn odd_tables() {
    let (document, losses) = read(concat!(
        "<section><table><cell props=\"left-attach:0; right-attach:2; top-attach:0; bot-attach:1\"><p>a</p></cell>",
        "<cell props=\"left-attach:1; right-attach:2; top-attach:0; bot-attach:1\"><p>b</p></cell>",
        "<cell props=\"left-attach:4000000000; right-attach:4000000001; top-attach:4000000000; bot-attach:1\"><p>c</p></cell></table>",
        "<table><cell><p>d</p></cell><cell><p>e</p></cell></table><table></table></section>",
    ));
    assert_eq!(lost(&losses), [(What::Table, How::Approximated)]);
    let blocks = &document.sections[0].blocks;
    assert_eq!(blocks.len(), 2);
    let all = |table: &Table| -> Vec<Vec<String>> {
        table
            .rows
            .iter()
            .map(|row| row.cells.iter().map(|cell| texts(&cell.blocks).concat()).collect())
            .collect()
    };
    assert_eq!(all(table(&blocks[0])), [vec!["ab"], vec!["", "c"]]);
    assert_eq!(all(table(&blocks[1])), [["d", "e"]]);
}

/// A white dot.
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAG7buVgAAAABJRU5ErkJggg==";

#[test]
fn pictures() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
    let (document, losses) = read(&format!(
        concat!(
            "<section><p>a<image dataid=\"dot\" props=\"width:1in; height:0.5in\" alt=\"A dot\"/><image dataid=\"dot\"/></p>",
            "<frame strux-image-dataid=\"drawn\" props=\"frame-type:image; frame-width:2in; frame-height:2in\"/>",
            "<frame props=\"frame-type:textbox\"><p>beside</p></frame><p><image dataid=\"none\"/></p></section>",
            "<data><d name=\"dot\" mime-type=\"image/png\" base64=\"yes\">\n{}\n{}\n</d>",
            "<d name=\"drawn\" mime-type=\"image/svg+xml\" base64=\"no\"><![CDATA[{}]]></d></data>"
        ),
        &PNG[..40],
        &PNG[40..],
        svg,
    ));
    let expected = [
        (What::Picture, How::Dropped),
        (What::Picture, How::Approximated),
        (What::Object, How::Approximated),
    ];
    assert_eq!(lost(&losses), expected);
    let kinds: Vec<_> = document.pictures.iter().map(|picture| picture.kind).collect();
    assert_eq!(kinds, [PictureKind::Png, PictureKind::Svg]);
    assert_eq!(*document.pictures[1].data, *svg.as_bytes());
    let all = paragraphs(&document.sections[0].blocks);
    let placed = |inline: &Inline| match &inline.kind {
        InlineKind::Picture(placed) => placed.clone(),
        other => panic!("{other:?}"),
    };
    let first = placed(&all[0].inlines[1]);
    assert_eq!((first.width, first.height), (Some(Length::points(72)), Some(Length::points(36))));
    assert_eq!(first.description.as_deref(), Some("A dot"));
    assert_eq!(placed(&all[0].inlines[2]).picture, first.picture);
    assert_eq!(placed(&all[1].inlines[0]).width, Some(Length::points(144)));
    assert_eq!(text(&all[2].inlines), "beside");
}

/// Changes that the program keeps: how is not known, and all of the text is read.
#[test]
fn changes() {
    let (document, losses) = read("<section><p>a<c revision=\"1\">b</c></p><p other=\"1\">c</p></section>");
    assert_eq!(texts(&document.sections[0].blocks), ["ab", "c"]);
    assert_eq!(lost(&losses), [(What::Revision, How::Approximated), (What::Unknown, How::Dropped)]);
}

#[test]
fn what_is_said_of_the_file() {
    let (document, losses) = read(concat!(
        "<metadata><m key=\"dc.title\">A title</m><m key=\"dc.creator\">Someone</m><m key=\"dc.subject\"> </m>",
        "<m key=\"abiword.keywords\">one, two</m><m key=\"dc.description\">Said\nof it</m><m key=\"abiword.generator\">AbiWord</m>",
        "<m key=\"dc.publisher\">Nobody</m></metadata><section><p>x</p></section>",
    ));
    let Info { title, subject, author, keywords, comment } = &document.info;
    assert_eq!(
        (title.as_deref(), author.as_deref(), subject.as_deref()),
        (Some("A title"), Some("Someone"), None)
    );
    assert_eq!((keywords.as_deref(), comment.as_deref()), (Some("one, two"), Some("Said\nof it")));
    assert_eq!(lost(&losses), [(What::Info, How::Dropped)]);
}

#[test]
fn what_cannot_be_read() {
    let (document, losses) = read(concat!(
        "<section><p>a<other dataid=\"m\"/>b<c props=\"color:red\">\u{1}</c><field type=\"word_count\"/><other>c</other></p>",
        "<toc props=\"toc-heading:Contents\"/></section>",
    ));
    assert_eq!(texts(&document.sections[0].blocks), ["abc", "Contents", "#"]);
    let all = lost(&losses);
    for expected in [(What::Character, How::Dropped), (What::Unknown, How::Approximated)] {
        assert!(all.contains(&expected), "{expected:?} {all:?}");
    }
    assert!(all.iter().any(|(what, _)| *what == What::Field), "{all:?}");
}

/// Files in other character sets, and letters of Windows that a program took for others.
#[test]
fn character_sets() {
    let data = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><abiword><section><p>caf\xe9</p></section></abiword>";
    let (document, _) = open(data, &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["café"]);
    assert_eq!(texts(&section("<p>it\u{92}s</p>").sections[0].blocks), ["it’s"]);
}

/// Elements in each other, as deep as may be, and deeper.
#[test]
fn deep_files() {
    for element in [
        "p",
        "c",
        "a href=\"x\"",
        "table",
        "cell",
        "table><cell",
        "frame",
        "foot",
        "endnote",
        "other",
        "p><c",
        "c><p",
        "foot><p><c",
    ] {
        let names = element.split('>').map(|name| name.split(' ').next().unwrap());
        for start in ["", "<p>", "<table><cell>"] {
            let deep = |count: usize| {
                let ends: Vec<_> = names.clone().rev().map(|name| format!("</{name}>")).collect();
                file(&format!(
                    "<section>{start}{}x{}</section>",
                    format!("<{element}>").repeat(count),
                    ends.concat().repeat(count)
                ))
            };
            open(&deep(10), &Limits::default()).unwrap();
            for count in [30, 50, 70, 100, 150, 200, 250, 300, 100_000] {
                match open(&deep(count), &Limits::default()) {
                    Ok(_) | Err(Error::Limit(_)) => {}
                    Err(error) => panic!("{element} {count}: {error}"),
                }
            }
        }
    }
}

/// A file that was cut off is read up to there.
#[test]
fn a_file_that_was_cut_off() {
    let data = file("<section><p>One</p><p>Two and more</p></section>");
    let end = data.windows(3).position(|part| part == b"and").unwrap();
    let (document, losses) = open(&data[..end], &Limits::default()).unwrap();
    assert_eq!(texts(&document.sections[0].blocks), ["One", "Two "]);
    assert_eq!(lost(&losses), [(What::Damage, How::Approximated)]);
}
