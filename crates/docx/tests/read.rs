//! Files made by hand, and what comes of them.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_docx::{File, is_docx, open, save};
use docmeleon_text::*;

const TYPES: &str = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>";
const MAIN: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A package with this in its text and these other parts of it, each by its kind.
fn package(body: &str, others: &[(&str, &str)]) -> Vec<u8> {
    let around = |root: &str, content: &str| {
        format!(
            "<w:{root} xmlns:w=\"{MAIN}\" xmlns:r=\"{OFFICE}\" \
             xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" \
             xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\" \
             xmlns:v=\"urn:schemas-microsoft-com:vml\">{content}</w:{root}>"
        )
    };
    let relations = |all: &str| {
        format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{all}</Relationships>"
        )
    };
    let relation = |id: &str, kind: &str, target: &str| {
        format!("<Relationship Id=\"{id}\" Type=\"{OFFICE}/{kind}\" Target=\"{target}\"/>")
    };
    let mut parts = vec![
        ("[Content_Types].xml".to_owned(), TYPES.to_owned()),
        ("_rels/.rels".into(), relations(&relation("a", "officeDocument", "word/document.xml"))),
        ("word/document.xml".into(), around("document", &format!("<w:body>{body}</w:body>"))),
    ];
    let mut of_text = String::from("<Relationship Id=\"web\" Type=\"");
    of_text += &format!(
        "{OFFICE}/hyperlink\" Target=\"https://example.org/?a=1&amp;b=2\" TargetMode=\"External\"/>"
    );
    for (kind, content) in others {
        of_text += &relation(kind, kind, &format!("{kind}.xml"));
        let root = match *kind {
            "header" => "hdr",
            "footer" => "ftr",
            kind => kind,
        };
        parts.push((format!("word/{kind}.xml"), around(root, content)));
    }
    parts.push(("word/_rels/document.xml.rels".into(), relations(&of_text)));
    File::from_parts(parts.iter().map(|(name, text)| (&name[..], text.as_bytes()))).unwrap().to_bytes()
}

fn read(body: &str, others: &[(&str, &str)]) -> (Document, Losses) {
    let was = open(&package(body, others), &Limits::default()).unwrap();
    // Whatever it is, it can be written, and is then the same to a reader.
    let (bytes, _) = save(&was.0, &Limits::default()).unwrap();
    let (now, _) = open(&bytes, &Limits::default()).unwrap();
    assert_eq!(text(&was.0.sections[0].blocks), text(&now.sections[0].blocks));
    was
}

fn text(blocks: &[Block]) -> String {
    fn inlines(all: &[Inline]) -> String {
        let one = |inline: &Inline| match &inline.kind {
            InlineKind::Text(text) => text.clone(),
            InlineKind::Tab => "\t".into(),
            InlineKind::LineBreak => "\n".into(),
            InlineKind::Field(field) => format!("<{}>", inlines(&field.result)),
            InlineKind::Note(_) => "^".into(),
            InlineKind::NoteNumber => "#".into(),
            _ => String::new(),
        };
        all.iter().map(one).collect()
    }
    let one = |block: &Block| match block {
        Block::Paragraph(p) => format!("{}|", inlines(&p.inlines)),
        Block::Table(table) => {
            let rows = table.rows.iter().map(|row| {
                let cells = row.cells.iter().map(|cell| format!("({})", text(&cell.blocks)));
                format!("[{}]", cells.collect::<String>())
            });
            rows.collect()
        }
    };
    blocks.iter().map(one).collect()
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.filter_map(|block| if let Block::Paragraph(p) = block { Some(p) } else { None }).collect()
}

#[test]
fn text_and_spaces() {
    let (document, losses) = read(
        "<w:p><w:r><w:t> a </w:t><w:t xml:space=\"preserve\"> b\n c </w:t><w:tab/><w:t>d</w:t><w:br/><w:t>e</w:t>\
         <w:noBreakHyphen/><w:softHyphen/><w:t>&#x1F600;&amp;</w:t></w:r></w:p><w:p/>",
        &[],
    );
    assert_eq!(text(&document.sections[0].blocks), "a b  c \td\ne\u{2011}\u{ad}\u{1f600}&||");
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn what_was_changed_is_as_if_accepted() {
    let (document, losses) = read(
        "<w:p><w:r><w:t>a</w:t></w:r><w:ins w:id=\"1\"><w:r><w:t>b</w:t></w:r></w:ins>\
         <w:del w:id=\"2\"><w:r><w:delText>c</w:delText></w:r></w:del></w:p>\
         <w:p><w:pPr><w:rPr><w:del w:id=\"3\"/></w:rPr></w:pPr><w:r><w:t>d</w:t></w:r></w:p>\
         <w:p><w:r><w:t>e</w:t></w:r></w:p>",
        &[],
    );
    assert_eq!(text(&document.sections[0].blocks), "ab|de|");
    assert!(losses.count(What::Revision) > 0);
}

#[test]
fn styles_and_what_is_said_twice() {
    let styles = "<w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault></w:docDefaults>\
        <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"N\"><w:name w:val=\"Normal\"/></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"H\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"N\"/>\
        <w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr></w:style>\
        <w:style w:type=\"character\" w:styleId=\"S\"><w:name w:val=\"Strong\"/><w:rPr><w:b/></w:rPr></w:style>";
    let (document, losses) = read(
        "<w:p><w:pPr><w:pStyle w:val=\"H\"/></w:pPr><w:r><w:t>a</w:t></w:r>\
         <w:r><w:rPr><w:rStyle w:val=\"S\"/></w:rPr><w:t>b</w:t></w:r></w:p><w:p><w:r><w:t>c</w:t></w:r></w:p>",
        &[("styles", styles)],
    );
    assert!(losses.is_empty(), "{losses:?}");
    let names: Vec<&str> = document.styles.iter().map(|style| &style.name[..]).collect();
    assert_eq!(names, ["Normal", "Heading 1", "Strong"]);
    let all = paragraphs(&document);
    let bold = |p: &Paragraph, i: usize| {
        let Inline { props, style, .. } = &p.inlines[i];
        let props = document.chars_at(props, *style, p.style);
        (props.bold.unwrap_or(false), props.size.unwrap())
    };
    assert_eq!(bold(all[0], 0), (true, Length::points(16)));
    // Two styles that both say bold come to plain letters in Word.
    assert_eq!(bold(all[0], 1), (false, Length::points(16)));
    assert_eq!(bold(all[1], 0), (false, Length::points(11)));
}

#[test]
fn raised_and_superscript() {
    let of = |props: &str| {
        let (document, losses) =
            read(&format!("<w:p><w:r><w:rPr>{props}</w:rPr><w:t>a</w:t></w:r></w:p>"), &[]);
        (paragraphs(&document)[0].inlines[0].props.position, losses.iter().map(|loss| loss.how).collect())
    };
    let raised = "<w:position w:val=\"6\"/>";
    assert_eq!(of(raised), (Some(Position::Raised(Length::points(3))), vec![]));
    let both = format!("{raised}<w:vertAlign w:val=\"superscript\"/>");
    assert_eq!(of(&both), (Some(Position::Super), vec![How::Approximated]));
    assert_eq!(of(&both.replace("\"6\"", "\"0\"")), (Some(Position::Super), vec![]));
}

#[test]
fn lists_are_counted_as_word_does() {
    let numbering = "<w:abstractNum w:abstractNumId=\"4\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/>\
        <w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl><w:lvl w:ilvl=\"1\"><w:start w:val=\"1\"/>\
        <w:numFmt w:val=\"lowerLetter\"/><w:lvlText w:val=\"%1%2)\"/><w:suff w:val=\"space\"/></w:lvl></w:abstractNum>\
        <w:num w:numId=\"7\"><w:abstractNumId w:val=\"4\"/></w:num><w:num w:numId=\"8\"><w:abstractNumId w:val=\"4\"/>\
        <w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"5\"/></w:lvlOverride></w:num>";
    let item = |list: u8, level: u8| {
        format!(
            "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr></w:pPr>\
             <w:r><w:t>x</w:t></w:r></w:p>"
        )
    };
    let body =
        [item(7, 0), item(7, 1), item(7, 1), item(7, 0), item(7, 1), item(8, 0), "<w:p/>".into()].concat();
    let label = |p: &&Paragraph| {
        let inlines = p.label.iter().flat_map(|label| &label.inlines);
        let one = |inline: &Inline| match &inline.kind {
            InlineKind::Text(text) => text.clone(),
            _ => "\t".into(),
        };
        inlines.map(one).collect::<String>()
    };
    let labels = |body: &str| -> Vec<String> {
        let (document, losses) = read(body, &[("numbering", numbering)]);
        assert!(losses.is_empty(), "{losses:?}");
        paragraphs(&document).iter().map(label).collect()
    };
    assert_eq!(labels(&body), ["1.\t", "1a) ", "1b) ", "2.\t", "2a) ", "5.\t", ""]);
    // A level without an item has its first number after one of a level in it.
    let body = [item(7, 1), item(7, 1), item(7, 0), item(7, 1)].concat();
    assert_eq!(labels(&body), ["1a) ", "1b) ", "2.\t", "2a) "]);
}

#[test]
fn tables() {
    let (document, losses) = read(
        "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblInd w:w=\"100\" w:type=\"dxa\"/></w:tblPr>\
         <w:tblGrid><w:gridCol w:w=\"1000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>\
         <w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc><w:tcPr><w:tcW w:w=\"1000\" w:type=\"dxa\"/><w:vMerge w:val=\"restart\"/>\
         </w:tcPr><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:shd w:val=\"clear\" w:fill=\"FF0000\"/></w:tcPr>\
         <w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr>\
         <w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc></w:tr>\
         <w:tr><w:tc><w:tcPr><w:gridSpan w:val=\"2\"/></w:tcPr><w:p><w:r><w:t>d</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>",
        &[],
    );
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(text(&document.sections[0].blocks), "[(a|)(b|)][(|)(c|)][(d|)]|");
    let Block::Table(table) = &document.sections[0].blocks[0] else { panic!() };
    let widths = |row: &Row| row.cells.iter().map(|cell| cell.width).collect::<Vec<_>>();
    assert_eq!(widths(&table.rows[0]), [Length::twips(1000), Length::twips(2000)]);
    assert_eq!(widths(&table.rows[2]), [Length::twips(3000)]);
    assert!(table.rows[0].heading && !table.rows[1].heading);
    let joins = [0, 1, 2].map(|r| table.rows[r].cells[0].join);
    assert_eq!(joins, [CellJoin::First, CellJoin::WithAbove, CellJoin::None]);
    assert_eq!(table.rows[0].cells[1].fill, Color::Rgb(Rgb::from_bytes([255, 0, 0])));
}

#[test]
fn no_line_is_thinner_than_a_quarter_of_a_point() {
    for (said, eighths) in
        [(" w:sz=\"0\"", 2), (" w:sz=\"1\"", 2), ("", 2), (" w:sz=\"3\"", 3), (" w:sz=\"4\"", 4)]
    {
        let line = format!("w:val=\"single\"{said} w:space=\"0\" w:color=\"auto\"/>");
        let (document, losses) = read(
            &format!(
                "<w:p><w:pPr><w:pBdr><w:bottom {line}</w:pBdr></w:pPr></w:p><w:tbl><w:tr><w:tc><w:tcPr><w:tcBorders>\
                 <w:bottom {line}</w:tcBorders></w:tcPr><w:p/></w:tc></w:tr></w:tbl><w:p/>"
            ),
            &[],
        );
        assert!(losses.is_empty(), "{losses:?}");
        let [Block::Paragraph(p), Block::Table(table), ..] = &document.sections[0].blocks[..] else {
            panic!()
        };
        let lines = [p.props.borders.unwrap().sides.bottom, table.rows[0].cells[0].borders.bottom];
        let width = Length::new(eighths, Unit::per_inch(8 * 72));
        assert_eq!(lines.map(|line| line.unwrap().width), [width; 2], "{said}");
    }
}

/// Page numbers stand in frames that are as wide as they are: where such a frame is, the number is.
#[test]
fn a_frame_as_wide_as_its_text_says_where_lines_are() {
    let styles = "<w:style w:type=\"paragraph\" w:styleId=\"F\"><w:name w:val=\"F\"/><w:pPr>\
                  <w:framePr w:hAnchor=\"margin\" w:xAlign=\"center\"/></w:pPr></w:style>\
                  <w:style w:type=\"paragraph\" w:styleId=\"R\"><w:name w:val=\"R\"/><w:pPr><w:jc w:val=\"right\"/></w:pPr></w:style>";
    let (center, right) = (Some(Alignment::Center), Some(Alignment::Right));
    for (said, wanted, how) in [
        (
            "<w:framePr w:wrap=\"around\" w:hAnchor=\"margin\" w:xAlign=\"center\" w:y=\"1\"/>",
            center,
            How::Approximated,
        ),
        ("<w:framePr w:xAlign=\"right\"/>", right, How::Approximated),
        ("<w:framePr w:xAlign=\"outside\"/>", right, How::Approximated),
        ("<w:framePr w:xAlign=\"right\"/><w:jc w:val=\"both\"/>", right, How::Approximated),
        ("<w:framePr w:xAlign=\"right\"/><w:bidi/>", right, How::Approximated),
        // It says itself where its lines are.
        ("<w:framePr w:xAlign=\"right\"/><w:jc w:val=\"center\"/>", center, How::Approximated),
        ("<w:pStyle w:val=\"R\"/><w:framePr w:xAlign=\"center\"/>", None, How::Approximated),
        // A frame with a width of its own has room beside the line.
        ("<w:framePr w:w=\"3000\" w:xAlign=\"right\"/>", None, How::Dropped),
        ("<w:framePr w:xAlign=\"left\"/>", None, How::Dropped),
        ("<w:framePr w:hAnchor=\"page\" w:x=\"5000\"/>", None, How::Dropped),
        // The style has the frame, and says it for its paragraphs.
        ("<w:pStyle w:val=\"F\"/>", None, How::Approximated),
        ("<w:pStyle w:val=\"F\"/><w:framePr w:xAlign=\"left\"/>", Some(Alignment::Left), How::Dropped),
    ] {
        let body = format!("<w:p><w:pPr>{said}</w:pPr><w:r><w:t>7</w:t></w:r></w:p>");
        let (document, losses) = read(&body, &[("styles", styles)]);
        assert_eq!(paragraphs(&document)[0].props.alignment, wanted, "{said}");
        assert!(
            losses.iter().any(|loss| (loss.what, loss.how) == (What::ParagraphFormat, how)),
            "{said} {losses:?}"
        );
        let style = document.styles.iter().find(|style| &*style.name == "F").unwrap();
        assert_eq!(style.paras.alignment, center);
    }
    // A table is in a frame as a whole.
    let body = "<w:tbl><w:tr><w:tc><w:p><w:pPr><w:framePr w:xAlign=\"center\"/></w:pPr></w:p></w:tc></w:tr></w:tbl><w:p/>";
    let (document, _) = read(body, &[]);
    let Block::Table(table) = &document.sections[0].blocks[0] else { panic!() };
    let Block::Paragraph(p) = &table.rows[0].cells[0].blocks[0] else { panic!() };
    assert_eq!(p.props.alignment, None);
}

#[test]
fn styles_in_a_circle() {
    let style = |id: &str, base: &str, look: &str| {
        format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{id}\"/><w:basedOn w:val=\"{base}\"/>\
             <w:rPr>{look}</w:rPr></w:style>"
        )
    };
    let styles = [style("A", "B", "<w:b/>"), style("B", "A", "<w:i/>"), style("C", "C", "<w:b/>")].concat();
    let (document, losses) =
        read("<w:p><w:pPr><w:pStyle w:val=\"A\"/></w:pPr></w:p>", &[("styles", &styles)]);
    let bases: Vec<_> = document.styles.iter().map(|style| style.based_on).collect();
    assert_eq!(bases, [Some(StyleId(1)), None, None]);
    assert_eq!(document.styles[0].chars.bold, Some(true));
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect::<Vec<_>>(),
        [(What::Style, How::Approximated, 2)]
    );
}

/// Word makes up the room itself then, and how much depends on what is beside a paragraph.
#[test]
fn automatic_room() {
    let spacing =
        "<w:spacing w:before=\"100\" w:beforeAutospacing=\"1\" w:after=\"100\" w:afterAutospacing=\"1\"/>";
    let styles = format!(
        "<w:style w:type=\"paragraph\" w:styleId=\"W\"><w:name w:val=\"Web\"/><w:pPr>{spacing}</w:pPr></w:style>"
    );
    let numbering = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/>\
        <w:lvlText w:val=\"%1.\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>";
    let styled = |more: &str| {
        format!("<w:p><w:pPr><w:pStyle w:val=\"W\"/>{more}</w:pPr><w:r><w:t>a</w:t></w:r></w:p>")
    };
    let item = styled("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>");
    let body = [
        styled(""),
        format!("<w:p><w:pPr>{spacing}</w:pPr></w:p>"),
        item.clone(),
        item,
        // This one says a length, and that holds only if it says as well that the room is not automatic.
        styled("<w:spacing w:before=\"60\"/>"),
        styled("<w:spacing w:before=\"60\" w:beforeAutospacing=\"0\"/>"),
        styled("<w:spacing w:beforeAutospacing=\"0\"/>"),
    ];
    let room = |compat: &str| {
        let settings = format!("<w:compat>{compat}</w:compat>");
        let others = [("styles", &styles[..]), ("numbering", numbering), ("settings", &settings)];
        let (document, _) = read(&body.concat(), &others);
        let room = paragraphs(&document).into_iter().map(|p| {
            let ParaProps { above, below, .. } = document.paras_at(&p.props, p.style);
            [above, below].map(|room| room.unwrap_or_default().in_units(Unit::TWIP))
        });
        assert!(paragraphs(&document).iter().all(|p| p.own.is_empty()));
        room.collect::<Vec<_>>()
    };
    assert_eq!(room(""), [[0, 280], [280, 280], [280, 0], [0, 280], [280, 280], [60, 280], [100, 280]]);
    let apart = "<w:doNotUseHTMLParagraphAutoSpacing/>";
    assert_eq!(room(apart), [[100, 200], [100, 200], [100, 0], [0, 200], [100, 200], [60, 200], [100, 200]]);
}

#[test]
fn a_file_of_an_older_word_stays_one() {
    let table = "<w:tbl><w:tblGrid><w:gridCol w:w=\"1000\"/></w:tblGrid><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p/>";
    let mode = |n: u8| {
        format!(
            "<w:compat><w:useFELayout/><w:noLeading w:val=\"0\"/><w:spaceForUL/>\
             <w:compatSetting w:name=\"compatibilityMode\" w:uri=\"x\" w:val=\"{n}\"/></w:compat>"
        )
    };
    for (settings, left, says) in [
        (
            mode(14),
            -115,
            "<w:compat><w:spaceForUL/><w:useFELayout/><w:compatSetting w:name=\"compatibilityMode\"",
        ),
        (mode(15), 0, "<w:compat><w:spaceForUL/><w:useFELayout/>"),
        // One that does not say it is as Word 2007 made it.
        (String::new(), -115, "w:val=\"12\"/></w:compat>"),
    ] {
        let mut document = open(&package(table, &[("settings", &settings)]), &Limits::default()).unwrap().0;
        for _ in 0..2 {
            let Block::Table(table) = &document.sections[0].blocks[0] else { panic!() };
            assert_eq!(table.rows[0].left, Length::twips(left), "{settings}");
            let bytes = save(&document, &Limits::default()).unwrap().0;
            let limits = Limits::default();
            let part = File::parse(&bytes, &limits).unwrap().part("word/settings.xml", &limits).unwrap();
            let part = String::from_utf8(part.unwrap()).unwrap();
            assert!(part.contains(says), "{part}");
            document = open(&bytes, &limits).unwrap().0;
        }
    }
}

#[test]
fn a_field_without_an_end() {
    let mark = |kind: &str| format!("<w:r><w:fldChar w:fldCharType=\"{kind}\"/></w:r>");
    let begin = mark("begin");
    let field = format!("{begin}<w:r><w:instrText>QUOTE</w:instrText></w:r>");
    let body =
        format!("<w:p>{begin}{field}{}<w:r><w:t>one</w:t></w:r>{}</w:p>", mark("separate"), mark("end"));
    let (document, losses) = open(&package(&body, &[]), &Limits::default()).unwrap();
    assert!(document.sections[0].blocks.len() == 1 && !losses.is_empty());
}

#[test]
fn fields_and_links() {
    let run = |what: &str| format!("<w:r>{what}</w:r>");
    let mark = |kind: &str| run(&format!("<w:fldChar w:fldCharType=\"{kind}\"/>"));
    let body = [
        "<w:p>".to_owned(),
        mark("begin"),
        run("<w:instrText> PA</w:instrText>"),
        run("<w:instrText>GE </w:instrText>"),
        mark("separate"),
        run("<w:t>3</w:t>"),
        mark("end"),
        "<w:hyperlink r:id=\"web\"><w:r><w:t>there</w:t></w:r></w:hyperlink>".into(),
        "<w:fldSimple w:instr=\"NUMPAGES\"><w:r><w:t>9</w:t></w:r></w:fldSimple></w:p>".into(),
    ]
    .concat();
    let (document, losses) = read(&body, &[]);
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(text(&document.sections[0].blocks), "<3><there><9>|");
    let kinds: Vec<FieldKind> = paragraphs(&document)[0]
        .inlines
        .iter()
        .filter_map(|i| if let InlineKind::Field(field) = &i.kind { Some(field.kind.clone()) } else { None })
        .collect();
    let link = FieldKind::Link("https://example.org/?a=1&b=2".into());
    assert_eq!(kinds, [FieldKind::PageNumber, link, FieldKind::PageCount]);
}

#[test]
fn notes_and_bands() {
    let (document, losses) = read(
        "<w:p><w:r><w:t>a</w:t></w:r><w:r><w:footnoteReference w:id=\"2\"/></w:r>\
         <w:r><w:footnoteReference w:customMarkFollows=\"1\" w:id=\"3\"/><w:t>*</w:t></w:r></w:p>\
         <w:sectPr><w:headerReference w:type=\"default\" r:id=\"header\"/><w:pgSz w:w=\"12240\" w:h=\"15840\"/>\
         <w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\"/></w:sectPr>",
        &[
            ("header", "<w:p><w:r><w:t>top</w:t></w:r></w:p>"),
            (
                "footnotes",
                "<w:footnote w:type=\"separator\" w:id=\"-1\"><w:p/></w:footnote>\
                 <w:footnote w:id=\"2\"><w:p><w:r><w:footnoteRef/><w:t xml:space=\"preserve\"> one</w:t></w:r></w:p></w:footnote>\
                 <w:footnote w:id=\"3\"><w:p><w:r><w:t>* two</w:t></w:r></w:p></w:footnote>",
            ),
        ],
    );
    assert!(losses.is_empty(), "{losses:?}");
    let section = &document.sections[0];
    assert_eq!(text(&section.blocks), "a^^|");
    assert_eq!(text(section.headers.other.as_ref().unwrap()), "top|");
    assert_eq!(section.page.width, Length::points(612));
    let notes: Vec<_> =
        document.notes.iter().map(|note| (note.mark.as_deref(), text(&note.blocks))).collect();
    assert_eq!(notes, [(None, "# one|".to_owned()), (Some("*"), "# two|".to_owned())]);
}

#[test]
fn one_of_two_forms() {
    let (document, _) = read(
        "<w:p><mc:AlternateContent><mc:Choice Requires=\"new\"><w:r><w:t>new</w:t></w:r></mc:Choice>\
         <mc:Fallback><w:r><w:t>old</w:t></w:r></mc:Fallback></mc:AlternateContent></w:p>",
        &[],
    );
    assert_eq!(text(&document.sections[0].blocks), "old|");
}

#[test]
fn formulas_are_text() {
    let (document, losses) = read(
        "<w:p><m:oMath><m:f><m:num><m:r><m:t>a+b</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f>\
         </m:oMath></w:p>",
        &[],
    );
    assert_eq!(text(&document.sections[0].blocks), "(a+b)/2|");
    assert!(losses.iter().all(|loss| loss.how == How::Approximated));
    assert_eq!(losses.count(What::Object), 1);
}

#[test]
fn what_is_no_document() {
    let limits = Limits::default();
    let whole = package("<w:p/>", &[]);
    assert!(is_docx(&whole));
    assert_eq!(open(b"PK\x03\x04", &limits), Err(Error::NotThisFormat));
    assert_eq!(open(b"{\\rtf1}", &limits), Err(Error::NotThisFormat));
    let other = File::from_parts([("[Content_Types].xml", TYPES.as_bytes()), ("mimetype", b"x")]).unwrap();
    assert_eq!(open(&other.to_bytes(), &limits), Err(Error::NotThisFormat));
    // One that ends too soon still has its first parts.
    let file = File::parse(&whole, &limits).unwrap();
    assert_eq!(file.to_bytes(), whole);
    let names = file.names(&limits).unwrap();
    assert_eq!(names.len(), 4);
    assert!(file.part("WORD/document.xml", &limits).unwrap().is_some());
}

#[test]
fn what_is_deep_is_an_error_and_no_crash() {
    let deep = |open: &str, close: &str, n: usize| {
        let body = format!("{}<w:p/>{}", open.repeat(n), close.repeat(n));
        docmeleon_docx::open(&package(&body, &[]), &Limits::default())
    };
    let cell = ("<w:tbl><w:tr><w:tc>", "</w:tc></w:tr></w:tbl><w:p/>");
    let (document, _) = deep(cell.0, cell.1, 20).unwrap();
    save(&document, &Limits::default()).unwrap();
    let tables = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
        for n in [1_000, 10_000] {
            match deep(cell.0, cell.1, n) {
                Ok((document, losses)) => {
                    assert_eq!(losses.count(What::Damage), 1);
                    save(&document, &Limits::default()).unwrap();
                }
                Err(error) => assert!(matches!(error, Error::Limit(_))),
            }
            deep("<w:sdt><w:sdtContent>", "</w:sdtContent></w:sdt>", n).ok();
            deep("<w:p><w:r><w:pict><w:txbxContent>", "</w:txbxContent></w:pict></w:r></w:p>", n).ok();
            deep("<m:oMath><m:f><m:num>", "</m:num></m:f></m:oMath>", n).ok();
            deep("<w:p><w:hyperlink w:anchor=\"a\">", "</w:hyperlink></w:p>", n).ok();
        }
    });
    tables.unwrap().join().unwrap();
}
