//! What elements and attributes mean, one thing at a time.

use docmeleon_core::{Color, Error, How, Length, Limits, Unit, What};
use docmeleon_odt::{File, Form, Part, is_odt, open, save};
use docmeleon_text::*;

const NAMES: [(&str, &str); 13] = [
    ("office", "urn:oasis:names:tc:opendocument:xmlns:office:1.0"),
    ("style", "urn:oasis:names:tc:opendocument:xmlns:style:1.0"),
    ("text", "urn:oasis:names:tc:opendocument:xmlns:text:1.0"),
    ("table", "urn:oasis:names:tc:opendocument:xmlns:table:1.0"),
    ("draw", "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"),
    ("fo", "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"),
    ("svg", "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"),
    ("xlink", "http://www.w3.org/1999/xlink"),
    ("dc", "http://purl.org/dc/elements/1.1/"),
    ("meta", "urn:oasis:names:tc:opendocument:xmlns:meta:1.0"),
    ("config", "urn:oasis:names:tc:opendocument:xmlns:config:1.0"),
    ("math", "http://www.w3.org/1998/Math/MathML"),
    ("loext", "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0"),
];

/// A flat file: what is in it before the text, and the text.
fn flat(before: &str, text: &str) -> Vec<u8> {
    let names: String = NAMES.iter().map(|(prefix, name)| format!(" xmlns:{prefix}=\"{name}\"")).collect();
    let kind = "office:version=\"1.3\" office:mimetype=\"application/vnd.oasis.opendocument.text\"";
    let body = format!("<office:body><office:text>{text}</office:text></office:body>");
    format!("<?xml version=\"1.0\"?>\n<office:document{names} {kind}>{before}{body}</office:document>")
        .into_bytes()
}

fn styles(common: &str, automatic: &str) -> String {
    format!(
        "<office:styles>{common}</office:styles><office:automatic-styles>{automatic}</office:automatic-styles>"
    )
}

/// What is lost, and the document.
fn lost(before: &str, body: &str) -> (Vec<(What, How)>, Document) {
    let (document, losses) = open(&flat(before, body), &Limits::default()).unwrap();
    let mut what: Vec<(What, How)> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    what.sort();
    (what, document)
}

fn read(before: &str, body: &str) -> Document {
    let (what, document) = lost(before, body);
    assert!(what.is_empty(), "{before} {body}: {what:?}");
    document
}

fn inline(inline: &Inline, out: &mut String) {
    match &inline.kind {
        InlineKind::Text(text) => out.push_str(text),
        InlineKind::Tab => out.push('→'),
        InlineKind::LineBreak => out.push('↵'),
        InlineKind::Break(_) => out.push('⤓'),
        InlineKind::Note(_) => out.push('†'),
        InlineKind::NoteNumber => out.push('#'),
        InlineKind::Picture(_) => out.push('▣'),
        InlineKind::Bookmark(Bookmark::Start(name)) => out.push_str(&format!("{{{name}:")),
        InlineKind::Bookmark(Bookmark::End(_)) => out.push('}'),
        InlineKind::Field(field) => {
            out.push('<');
            field.result.iter().for_each(|i| self::inline(i, out));
            out.push('>');
        }
        _ => out.push('?'),
    }
}

/// Blocks as text: `¶` ends a paragraph, `[ | ]` is a row, and a label stands before a `·`, with the tab after it.
fn text(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            Block::Paragraph(p) => {
                if let Some(label) = &p.label {
                    label.inlines.iter().for_each(|i| inline(i, &mut out));
                    out.push('·');
                }
                p.inlines.iter().for_each(|i| inline(i, &mut out));
                out.push('¶');
            }
            Block::Table(table) => {
                for row in &table.rows {
                    let cells: Vec<String> = row.cells.iter().map(|cell| text(&cell.blocks)).collect();
                    out.push_str(&format!("[{}]", cells.join("|")));
                }
            }
        }
    }
    out
}

fn body(document: &Document) -> String {
    document.sections.iter().map(|section| text(&section.blocks)).collect::<Vec<_>>().join("§")
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.filter_map(|block| if let Block::Paragraph(p) = block { Some(p) } else { None }).collect()
}

fn table(document: &Document) -> &Table {
    let mut blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.find_map(|block| if let Block::Table(table) = block { Some(table) } else { None }).unwrap()
}

/// LibreOffice puts these on the usual style, though the standard puts them on nothing.
#[test]
fn automatic_styles_on_nothing() {
    let common = r#"<style:style style:name="Standard" style:family="paragraph"><style:text-properties fo:font-weight="bold"/></style:style>"#;
    let automatic = r#"<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties fo:text-align="center"/></style:style>
<style:style style:name="P2" style:family="paragraph" style:parent-style-name="Missing"/>"#;
    let text = r#"<text:p text:style-name="P1">a</text:p><text:h text:style-name="P1">b</text:h><text:p text:style-name="P2">c</text:p>"#;
    let document = read(&styles(common, automatic), text);
    let all = paragraphs(&document);
    assert_eq!(all.iter().map(|p| p.style).collect::<Vec<_>>(), [Some(StyleId(0)); 3]);
    assert_eq!(all[0].props.alignment, Some(Alignment::Center));
}

#[test]
fn what_is_known_of_fonts() {
    let face = r#"<office:font-face-decls><style:font-face style:name="F" svg:font-family="Mine" style:font-family-generic="script"
 style:font-pitch="fixed"/><style:font-face style:name="G" svg:font-family="Arial" style:font-family-generic="swiss"
 style:font-pitch="variable"/></office:font-face-decls>"#;
    let looks = r#"<style:style style:name="T1" style:family="text"><style:text-properties style:font-name="F"/></style:style>"#;
    let text = r#"<text:p><text:span text:style-name="T1">a</text:span></text:p>"#;
    let document = read(&format!("{face}{}", styles("", looks)), text);
    let mine = Font { name: "Mine".into(), family: FontFamily::Script, is_fixed: Some(true), other: None };
    // The name of the other says as much.
    assert_eq!(document.fonts, [mine]);
}

#[test]
fn text_and_paragraphs() {
    for (xml, expected) in [
        ("", "¶"),
        ("<text:p/>", "¶"),
        ("<text:p>a</text:p><text:p/><text:h text:outline-level=\"1\">b</text:h>", "a¶¶b¶"),
        // White space is one space, and none at the start.
        ("<text:p>\n  a \t\n b<text:span> c</text:span> <text:span> d</text:span> </text:p>", "a b c d ¶"),
        ("<text:p><text:s/>a <text:s text:c=\"2\"/>b<text:s text:c=\"0\"/></text:p>", " a   b¶"),
        ("<text:p>a<text:tab/> b<text:line-break/>c</text:p>", "a→ b↵c¶"),
        ("<text:p>&lt;&#8364;&amp;</text:p>", "<€&¶"),
        ("<text:p>a<text:soft-page-break/>b</text:p><text:soft-page-break/>", "ab¶"),
        ("<text:p>a<text:span><text:span>b</text:span></text:span><text:meta>c</text:meta></text:p>", "abc¶"),
        ("<text:p><text:ruby><text:ruby-base>a</text:ruby-base></text:ruby></text:p>", "a¶"),
        ("<text:section text:name=\"x\"><text:p>a</text:p></text:section><text:p>b</text:p>", "a¶b¶"),
        (
            "<text:sequence-decls><text:sequence-decl text:name=\"x\"/></text:sequence-decls><text:p>a</text:p>",
            "a¶",
        ),
        (
            "<text:p>a<text:bookmark-start text:name=\"x\"/>b<text:bookmark-end text:name=\"x\"/><text:bookmark text:name=\"y\"/></text:p>",
            "a{x:b}{y:}¶",
        ),
    ] {
        assert_eq!(body(&read("", xml)), expected, "{xml}");
    }
}

#[test]
fn looks_of_characters() {
    let look = |said: &str| {
        let style = format!(
            "<style:style style:name=\"T\" style:family=\"text\"><style:text-properties {said}/></style:style>"
        );
        let document =
            read(&styles("", &style), "<text:p><text:span text:style-name=\"T\">a</text:span></text:p>");
        paragraphs(&document)[0].inlines[0].props.clone()
    };
    let none = CharProps::default;
    let red = Color::Rgb(docmeleon_core::Rgb { red: 0xffff, green: 0, blue: 0 });
    for (said, expected) in [
        ("fo:font-weight=\"bold\"", CharProps { bold: Some(true), ..none() }),
        (
            "fo:font-weight=\"300\" fo:font-style=\"oblique\"",
            CharProps { bold: Some(false), italic: Some(true), ..none() },
        ),
        ("fo:font-size=\"9pt\"", CharProps { size: Some(Length::points(9)), ..none() }),
        ("fo:font-size=\"0.5in\"", CharProps { size: Some(Length::points(36)), ..none() }),
        ("fo:font-size=\"50%\"", CharProps { size: Some(Length::points(6)), ..none() }),
        ("fo:color=\"#ff0000\"", CharProps { color: Some(red), ..none() }),
        (
            "fo:color=\"#ff0000\" style:use-window-font-color=\"true\"",
            CharProps { color: Some(Color::Auto), ..none() },
        ),
        ("fo:background-color=\"transparent\"", CharProps { background: Some(Color::Auto), ..none() }),
        ("fo:letter-spacing=\"-1pt\"", CharProps { spacing: Some(Length::points(-1)), ..none() }),
        ("text:display=\"none\"", CharProps { hidden: Some(true), ..none() }),
        ("fo:font-variant=\"small-caps\"", CharProps { capitals: Some(Capitals::Small), ..none() }),
        ("fo:text-transform=\"uppercase\"", CharProps { capitals: Some(Capitals::All), ..none() }),
        ("style:text-position=\"super 58%\"", CharProps { position: Some(Position::Super), ..none() }),
        (
            "style:text-position=\"25% 100%\"",
            CharProps { position: Some(Position::Raised(Length::points(3))), ..none() },
        ),
        ("style:text-position=\"0% 100%\"", CharProps { position: Some(Position::Normal), ..none() }),
        ("style:text-underline-style=\"solid\"", CharProps { underline: Some(Underline::Single), ..none() }),
        (
            "style:text-underline-style=\"solid\" style:text-underline-mode=\"skip-white-space\"",
            CharProps { underline: Some(Underline::Words), ..none() },
        ),
        ("style:text-underline-style=\"none\"", CharProps { underline: Some(Underline::None), ..none() }),
        ("style:text-line-through-type=\"double\"", CharProps { strike: Some(Strike::Double), ..none() }),
        ("style:font-name=\"Geneva\"", CharProps { font: Some("Geneva".into()), ..none() }),
        ("fo:font-family=\"'New York', serif\"", CharProps { font: Some("New York".into()), ..none() }),
        ("fo:language=\"nl\" fo:country=\"NL\"", CharProps { language: Some("nl-NL".into()), ..none() }),
        ("fo:language=\"eo\" fo:country=\"none\"", CharProps { language: Some("eo".into()), ..none() }),
    ] {
        assert_eq!(look(said), expected, "{said}");
    }
}

#[test]
fn styles_say_only_what_differs() {
    let common = r#"
<style:default-style style:family="paragraph"><style:text-properties style:font-name="F" fo:font-size="10pt"/></style:default-style>
<style:style style:name="Standard" style:family="paragraph"/>
<style:style style:name="Heading_20_1" style:display-name="Heading 1" style:family="paragraph" style:parent-style-name="Standard"
 style:next-style-name="Standard" style:default-outline-level="1">
 <style:paragraph-properties fo:margin-top="12pt" fo:keep-with-next="always"/><style:text-properties fo:font-size="140%" fo:font-weight="bold"/>
</style:style>
<style:style style:name="Emphasis" style:family="text"><style:text-properties fo:font-style="italic"/></style:style>"#;
    let automatic = r#"
<style:font-face style:name="F" svg:font-family="&apos;New York&apos;"/>
<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Heading_20_1">
 <style:paragraph-properties fo:margin-top="12pt" fo:text-align="center"/><style:text-properties fo:font-weight="normal"/></style:style>
<style:style style:name="T1" style:family="text" style:parent-style-name="Emphasis"><style:text-properties fo:font-weight="bold"/></style:style>"#;
    let faces = "<office:font-face-decls><style:font-face style:name=\"F\" svg:font-family=\"'New York'\"/></office:font-face-decls>";
    let document = read(
        &format!("{faces}{}", styles(common, automatic.split_once("/>").unwrap().1)),
        r#"<text:h text:style-name="P1" text:outline-level="1">a<text:span text:style-name="T1">b</text:span><text:span
 text:style-name="Emphasis">c</text:span></text:h><text:p text:style-name="Standard">d</text:p>"#,
    );
    assert_eq!(document.default_chars.font.as_deref(), Some("New York"));
    let names: Vec<_> = document.styles.iter().map(|style| (style.name.as_str(), style.kind)).collect();
    use StyleKind::*;
    assert_eq!(names, [("Standard", Paragraph), ("Heading 1", Paragraph), ("Emphasis", Character)]);
    let heading = &document.styles[1];
    assert_eq!((heading.based_on, heading.next), (Some(StyleId(0)), Some(StyleId(0))));
    assert_eq!(
        heading.chars,
        CharProps { size: Some(Length::points(14)), bold: Some(true), ..CharProps::default() }
    );
    assert_eq!((heading.paras.above, heading.paras.outline_level), (Some(Length::points(12)), Some(1)));

    let empty = r#"<text:p><text:span text:style-name="Emphasis"/></text:p>"#;
    assert_eq!(paragraphs(&read(&styles(common, ""), empty))[0].mark.italic, Some(true));

    let [one, two] = paragraphs(&document)[..] else { panic!() };
    // What an automatic style says belongs to the text itself, as far as the style with a name does not say so too.
    assert_eq!(one.style, Some(StyleId(1)));
    assert_eq!(one.props, ParaProps { alignment: Some(Alignment::Center), ..ParaProps::default() });
    let light = CharProps { bold: Some(false), ..CharProps::default() };
    assert_eq!((&one.mark, &one.inlines[0].props), (&light, &light));
    let looks: Vec<_> = one.inlines.iter().map(|inline| (inline.style, inline.props.bold)).collect();
    assert_eq!(looks, [(None, Some(false)), (Some(StyleId(2)), None), (Some(StyleId(2)), Some(false))]);
    assert_eq!(
        (two.style, &two.props, two.inlines[0].props.is_empty()),
        (Some(StyleId(0)), &ParaProps::default(), true)
    );
}

#[test]
fn looks_of_paragraphs() {
    let props = |said: &str| {
        let style = format!("<style:style style:name=\"P\" style:family=\"paragraph\">{said}</style:style>");
        paragraphs(&read(&styles("", &style), "<text:p text:style-name=\"P\">a</text:p>"))[0].props.clone()
    };
    let say = |said: &str| props(&format!("<style:paragraph-properties {said}/>"));
    let none = ParaProps::default;
    let points = |n| Some(Length::points(n));
    for (said, expected) in [
        ("fo:text-align=\"justify\"", ParaProps { alignment: Some(Alignment::Justify), ..none() }),
        ("fo:text-align=\"end\"", ParaProps { alignment: Some(Alignment::Right), ..none() }),
        (
            "fo:margin-left=\"1in\" fo:text-indent=\"-36pt\"",
            ParaProps { left: points(72), first_line: points(-36), ..none() },
        ),
        (
            "fo:margin=\"2pt\" fo:margin-top=\"0pt\"",
            ParaProps { left: points(2), right: points(2), above: points(0), below: points(2), ..none() },
        ),
        (
            "fo:line-height=\"12pt\"",
            ParaProps { line_spacing: Some(LineSpacing::Exactly(Length::points(12))), ..none() },
        ),
        (
            "fo:line-height=\"150%\"",
            ParaProps { line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))), ..none() },
        ),
        (
            "style:line-height-at-least=\"12pt\"",
            ParaProps { line_spacing: Some(LineSpacing::AtLeast(Length::points(12))), ..none() },
        ),
        ("fo:keep-together=\"always\"", ParaProps { keep_together: Some(true), ..none() }),
        ("fo:orphans=\"2\" fo:widows=\"2\"", ParaProps { widow_control: Some(true), ..none() }),
        ("style:writing-mode=\"rl-tb\"", ParaProps { right_to_left: Some(true), ..none() }),
        ("style:contextual-spacing=\"true\"", ParaProps { none_between_same: Some(true), ..none() }),
        ("fo:break-before=\"page\"", ParaProps { page_break_before: Some(true), ..none() }),
    ] {
        assert_eq!(say(said), expected, "{said}");
    }

    let lines = say("fo:border=\"0.5pt solid #000000\" fo:border-bottom=\"none\" fo:padding=\"3pt\"")
        .borders
        .unwrap();
    let line = Border {
        kind: BorderKind::Single,
        width: Length::twips(10),
        color: Color::Rgb(docmeleon_core::Rgb::default()),
    };
    assert_eq!(lines.sides, Sides { top: Some(line), right: Some(line), bottom: None, left: Some(line) });
    let three = Length::points(3);
    assert_eq!(lines.room, Sides { top: three, right: three, bottom: Length::ZERO, left: three });

    // Places of tabs count from the paragraph's own margin.
    let tabs = "<style:tab-stops><style:tab-stop style:position=\"1in\"/><style:tab-stop style:position=\"2in\" style:type=\"right\" style:leader-style=\"dotted\"/></style:tab-stops>";
    let tabs = props(&format!(
        "<style:paragraph-properties fo:margin-left=\"36pt\">{tabs}</style:paragraph-properties>"
    ))
    .tabs;
    let tab = |n, kind, leader| TabStop { position: Length::points(n), kind, leader };
    let expected = vec![tab(108, TabKind::Left, TabLeader::None), tab(180, TabKind::Right, TabLeader::Dots)];
    assert_eq!(tabs, Some(expected));
}

const NUMBERS: &str = r#"<text:list-style style:name="L">
<text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix="."><style:list-level-properties
 text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab"
 text:list-tab-stop-position="36pt" fo:text-indent="-18pt" fo:margin-left="36pt"/></style:list-level-properties></text:list-level-style-number>
<text:list-level-style-number text:level="2" text:display-levels="2" style:num-format="a" style:num-suffix=")"/>
<text:list-level-style-bullet text:level="3" text:bullet-char="•"/></text:list-style>"#;

#[test]
fn lists() {
    let item = |text: &str| format!("<text:list-item><text:p>{text}</text:p></text:list-item>");
    let (a, b) = (item("a"), item("b"));
    let list =
        |more: &str, items: &str| format!("<text:list text:style-name=\"L\" {more}>{items}</text:list>");
    for (xml, expected) in [
        (list("", &format!("{a}{b}")), "1.→·a¶2.→·b¶"),
        // A second list begins again, unless it says that it goes on.
        (format!("{}{}", list("", &a), list("", &b)), "1.→·a¶1.→·b¶"),
        (format!("{}{}", list("", &a), list("text:continue-numbering=\"true\"", &b)), "1.→·a¶2.→·b¶"),
        (
            format!("{}{}{}", list("xml:id=\"x\"", &a), list("", &a), list("text:continue-list=\"x\"", &b)),
            "1.→·a¶1.→·a¶2.→·b¶",
        ),
        (
            list(
                "",
                &format!("{a}{}", b.replace("<text:list-item", "<text:list-item text:start-value=\"7\"")),
            ),
            "1.→·a¶7.→·b¶",
        ),
        // Only the first paragraph of an item has a label.
        (list("", &a.replace("</text:p>", "</text:p><text:p>more</text:p>")), "1.→·a¶more¶"),
        (list("", &format!("<text:list-header><text:p>h</text:p></text:list-header>{b}")), "h¶1.→·b¶"),
        // A list in an item.
        (
            list("", &a.replace("</text:p>", &format!("</text:p><text:list>{a}{b}</text:list>"))),
            "1.→·a¶1.a)→·a¶1.b)→·b¶",
        ),
        // An item with only a list in it counts as well, though it shows no number.
        (
            list("", &format!("<text:list-item><text:list>{a}</text:list></text:list-item>{b}")),
            "1.a)→·a¶2.→·b¶",
        ),
    ] {
        assert_eq!(body(&read(&styles("", NUMBERS), &xml)), expected, "{xml}");
    }
    // Paragraphs that are items by themselves are counted with those that name the same list.
    let lone = |list: &str, level: u8, text: &str| {
        format!(
            "<text:numbered-paragraph text:list-id=\"{list}\" text:level=\"{level}\" text:style-name=\"L\"><text:p>{text}</text:p></text:numbered-paragraph>"
        )
    };
    let xml = [
        lone("x", 1, "a"),
        lone("x", 2, "b"),
        lone("y", 1, "c"),
        "<text:p>d</text:p>".into(),
        lone("x", 1, "e"),
    ];
    assert_eq!(body(&read(&styles("", NUMBERS), &xml.concat())), "1.→·a¶1.a)→·b¶1.→·c¶d¶2.→·e¶");
    // LibreOffice does not show what else is said of a sign.
    let affix = NUMBERS.replace("text:bullet-char", "style:num-suffix=\".\" text:bullet-char");
    let deep = list(
        "",
        &format!(
            "<text:list-item><text:list><text:list-item><text:list>{a}</text:list></text:list-item></text:list></text:list-item>"
        ),
    );
    assert_eq!(body(&read(&styles("", &affix), &deep)), body(&read(&styles("", NUMBERS), &deep)));

    let document = read(&styles("", NUMBERS), &list("", &a));
    let one = paragraphs(&document)[0];
    assert_eq!((one.props.left, one.props.first_line), (Some(Length::points(36)), Some(Length::points(-18))));
    assert_eq!(one.label.as_ref().unwrap().item, Some(Item { list: ListId(0), level: 0, start: None }));
    let levels = &document.lists[0].levels;
    assert_eq!((levels[0].kind, levels[1].kind), (NumberKind::Decimal, NumberKind::LowerLetter));
    assert_eq!(levels[2].label, [LabelPart::Text("•".into())]);
}

#[test]
fn tables() {
    let cell = |more: &str, text: &str| {
        format!("<table:table-cell {more}><text:p>{text}</text:p></table:table-cell>")
    };
    let (a, b, c) = (cell("", "a"), cell("", "b"), cell("", "c"));
    let columns = "<table:table-column table:number-columns-repeated=\"2\"/>";
    for (rows, expected) in [
        (format!("<table:table-row>{a}{b}</table:table-row>"), "[a¶|b¶]"),
        (
            format!(
                "<table:table-header-rows><table:table-row>{a}{b}</table:table-row></table:table-header-rows><table:table-row>{c}{c}</table:table-row>"
            ),
            "[a¶|b¶][c¶|c¶]",
        ),
        (
            format!("<table:table-row table:number-rows-repeated=\"2\">{a}{b}</table:table-row>"),
            "[a¶|b¶][a¶|b¶]",
        ),
        (
            "<table:table-row><table:table-cell table:number-columns-repeated=\"2\"/></table:table-row>"
                .to_owned(),
            "[¶|¶]",
        ),
        // One over two columns, and one over two rows.
        (
            format!(
                "<table:table-row>{}<table:covered-table-cell/></table:table-row>",
                cell("table:number-columns-spanned=\"2\"", "a")
            ),
            "[a¶]",
        ),
        (
            format!(
                "<table:table-row>{}{b}</table:table-row><table:table-row><table:covered-table-cell/>{c}</table:table-row>",
                cell("table:number-rows-spanned=\"2\"", "a")
            ),
            "[a¶|b¶][¶|c¶]",
        ),
    ] {
        let xml = format!("<table:table>{columns}{rows}</table:table>");
        assert_eq!(body(&read("", &xml)), expected, "{xml}");
    }

    // A note is in one place, also if the file has its row or its cell once for many.
    let note = "a<text:note text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body><text:p>n</text:p></text:note-body></text:note>";
    for row in [
        format!("<table:table-row table:number-rows-repeated=\"2\">{}</table:table-row>", cell("", note)),
        format!("<table:table-row>{}</table:table-row>", cell("table:number-columns-repeated=\"3\"", note)),
    ] {
        let (what, document) = lost("", &format!("<table:table>{columns}{row}</table:table>"));
        assert_eq!((what, document.notes.len()), (vec![(What::Note, How::Approximated)], 1), "{row}");
    }
    let automatic = r##"
<style:style style:name="T" style:family="table"><style:table-properties style:width="200pt" table:align="center"/></style:style>
<style:style style:name="C" style:family="table-column"><style:table-column-properties style:column-width="50pt"/></style:style>
<style:style style:name="D" style:family="table-column"><style:table-column-properties style:column-width="150pt"/></style:style>
<style:style style:name="R" style:family="table-row"><style:table-row-properties style:min-row-height="20pt" fo:keep-together="always"/></style:style>
<style:style style:name="X" style:family="table-cell"><style:table-cell-properties fo:border="1pt double #ff0000" fo:background-color="#00ff00"
 fo:padding-left="4pt" fo:padding-right="4pt" fo:padding-top="3pt" style:vertical-align="middle"/></style:style>"##;
    let columns = "<table:table-column table:style-name=\"C\"/><table:table-column table:style-name=\"D\"/>";
    let cell = "<table:table-cell table:style-name=\"X\"><text:p>a</text:p></table:table-cell>";
    let xml = format!(
        "<table:table table:style-name=\"T\">{columns}<table:table-row table:style-name=\"R\">{cell}{cell}</table:table-row></table:table>"
    );
    let document = read(&styles("", automatic), &xml);
    let row = &table(&document).rows[0];
    let widths: Vec<_> = row.cells.iter().map(|cell| cell.width).collect();
    assert_eq!(widths, [Length::points(50), Length::points(150)]);
    assert_eq!((row.height, row.keep_together), (RowHeight::AtLeast(Length::points(20)), true));
    assert_eq!(
        (row.alignment, row.padding),
        (Alignment::Center, Sides { top: Length::points(3), ..Sides::beside(Length::points(4)) })
    );
    let first = &row.cells[0];
    assert_eq!((first.align, first.borders.top.unwrap().kind), (VerticalAlign::Middle, BorderKind::Double));
    assert_eq!(first.fill, Color::Rgb(docmeleon_core::Rgb { red: 0, green: 0xffff, blue: 0 }));
}

#[test]
fn notes_and_fields() {
    let note = |more: &str, citation: &str, text: &str| {
        format!(
            "<text:note {more}><text:note-citation {citation}</text:note-citation><text:note-body><text:p>{text}</text:p></text:note-body></text:note>"
        )
    };
    let (one, two) = (
        note("text:note-class=\"footnote\"", ">1", "one"),
        note("text:note-class=\"endnote\"", "text:label=\"*\">*", "two"),
    );
    let configuration = "<text:notes-configuration text:note-class=\"endnote\" style:num-format=\"i\" text:start-value=\"4\" text:start-numbering-at=\"page\"/>";
    let document = read(&styles(configuration, ""), &format!("<text:p>a{one}b{two}</text:p>"));
    assert_eq!(body(&document), "a†b†¶");
    let notes: Vec<_> = document.notes.iter().map(|n| (n.kind, n.mark.as_deref(), text(&n.blocks))).collect();
    assert_eq!(
        notes,
        [(NoteKind::Footnote, None, "#one¶".into()), (NoteKind::Endnote, Some("*"), "#two¶".into())]
    );
    assert_eq!(
        document.endnotes,
        NoteNumbers { kind: NumberKind::LowerRoman, start: 5, again: NumbersAgain::Page }
    );

    let kind = |xml: &str| {
        let document = read("", &format!("<text:p>{xml}</text:p>"));
        let InlineKind::Field(field) = &paragraphs(&document)[0].inlines[0].kind else { panic!("{xml}") };
        assert_eq!(body(&document), "<x>¶", "{xml}");
        field.kind.clone()
    };
    let word = |text: &str| FieldKind::Word(text.to_owned());
    for (xml, expected) in [
        ("<text:page-number text:select-page=\"current\">x</text:page-number>", FieldKind::PageNumber),
        ("<text:page-number style:num-format=\"i\">x</text:page-number>", word("PAGE \\* roman")),
        ("<text:page-count>x</text:page-count>", FieldKind::PageCount),
        ("<text:date>x</text:date>", FieldKind::Date),
        ("<text:title>x</text:title>", word("TITLE")),
        (
            "<text:bookmark-ref text:ref-name=\"p\" text:reference-format=\"page\">x</text:bookmark-ref>",
            word("PAGEREF p \\h"),
        ),
        ("<text:a xlink:href=\"http://a.b/\">x</text:a>", FieldKind::Link("http://a.b/".into())),
        ("<text:a xlink:href=\"#p\"><text:span>x</text:span></text:a>", FieldKind::Link("#p".into())),
    ] {
        assert_eq!(kind(xml), expected, "{xml}");
    }
}

#[test]
fn pages() {
    let layout = |name: &str, more: &str, header: &str| {
        format!(
            "<style:page-layout style:name=\"{name}\"><style:page-layout-properties fo:page-width=\"400pt\" fo:page-height=\"600pt\" fo:margin=\"30pt\" {more}</style:page-layout-properties>{header}</style:page-layout>"
        )
    };
    let header = "<style:header-style><style:header-footer-properties fo:min-height=\"20pt\" fo:margin-bottom=\"0pt\"/></style:header-style>";
    let master = |name: &str, layout: &str, rest: &str| {
        format!(
            "<style:master-page style:name=\"{name}\" style:page-layout-name=\"{layout}\" {rest}</style:master-page>"
        )
    };
    let automatic = format!(
        "{}{}{}",
        layout(
            "one",
            "style:num-format=\"i\"><style:columns fo:column-count=\"2\" fo:column-gap=\"12pt\"/>",
            header
        ),
        layout("two", ">", ""),
        "<style:style style:name=\"P\" style:family=\"paragraph\" style:master-page-name=\"Other\"><style:paragraph-properties style:page-number=\"7\"/></style:style>"
    );
    let masters = format!(
        "<office:master-styles>{}{}</office:master-styles>",
        master(
            "Standard",
            "one",
            "><style:header><text:p>h</text:p></style:header><style:header-left><text:p>l</text:p></style:header-left>"
        ),
        master("Other", "two", ">")
    );
    let document = read(
        &format!("{}{masters}", styles("", &automatic)),
        "<text:p>a</text:p><text:p text:style-name=\"P\">b</text:p><text:p>c</text:p>",
    );
    assert_eq!(body(&document), "a¶§b¶c¶");
    let [one, two] = &document.sections[..] else { panic!() };
    let thirty = Length::points(30);
    assert_eq!(
        (one.page.width, one.page.height, one.page.margins.left),
        (Length::points(400), Length::points(600), thirty)
    );
    // What a header takes is above the text and below the margin.
    assert_eq!(
        (one.page.header, one.page.margins.top, two.page.margins.top),
        (thirty, Length::points(50), thirty)
    );
    assert_eq!(
        (one.columns.count, one.columns.gap, one.page_numbers),
        (2, Length::points(12), NumberKind::LowerRoman)
    );
    let of = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(text);
    assert_eq!(
        (of(&one.headers.other), of(&one.headers.even), document.even_pages_differ),
        (Some("h¶".into()), Some("l¶".into()), true)
    );
    // The other kind of page has none.
    assert_eq!(
        (two.start, two.first_page, two.headers.other.as_ref().map(Vec::len)),
        (SectionStart::Page, Some(7), Some(0))
    );
}

/// Two kinds of pages of which each is followed by the other, and only one has a header.
#[test]
fn left_and_right_pages_take_turns() {
    let layout = |name: &str, usage: &str| {
        format!(
            "<style:page-layout style:name=\"{name}\" style:page-usage=\"{usage}\"><style:page-layout-properties/><style:header-style><style:header-footer-properties fo:min-height=\"0pt\" fo:margin-bottom=\"4pt\"/></style:header-style></style:page-layout>"
        )
    };
    let first = "<style:page-layout style:name=\"all\"><style:page-layout-properties/></style:page-layout>";
    let masters = "<office:master-styles><style:master-page style:name=\"Standard\" style:page-layout-name=\"all\"/>\
        <style:master-page style:name=\"R\" style:page-layout-name=\"right\" style:next-style-name=\"L\"><style:header><text:p text:style-name=\"Big\">r</text:p></style:header></style:master-page>\
        <style:master-page style:name=\"L\" style:page-layout-name=\"left\" style:next-style-name=\"R\"/></office:master-styles>";
    let start = "<style:style style:name=\"P\" style:family=\"paragraph\" style:master-page-name=\"R\"/>";
    let big = "<style:style style:name=\"Big\" style:family=\"paragraph\"><style:paragraph-properties fo:margin-bottom=\"5pt\"/><style:text-properties fo:font-size=\"20pt\"/></style:style>";
    let automatic = format!("{first}{}{}{start}", layout("right", "right"), layout("left", "left"));
    let (what, document) = lost(
        &format!("{}{masters}", styles(big, &automatic)),
        "<text:p>a</text:p><text:p text:style-name=\"P\">b</text:p>",
    );
    // How high the header is, is a guess.
    assert_eq!(what, [(What::Section, How::Approximated)]);
    let section = &document.sections[1];
    assert_eq!((section.start, section.first_page_differs), (SectionStart::OddPage, false));
    let of = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(text);
    let bands = &section.headers;
    assert_eq!(
        (of(&bands.other), of(&bands.even), of(&bands.first)),
        (Some("r¶".into()), Some("".into()), None)
    );
    assert!(document.even_pages_differ);
    // The style says the size of its letters and the room below it.
    assert_eq!(section.page.margins.top - section.page.header, Length::points(23 + 5 + 4));
}

/// Text, headings and lists that name no style, or one that is not there, have the usual ones.
#[test]
fn without_a_style() {
    let common = "<style:style style:name=\"Standard\" style:family=\"paragraph\"/>\
        <style:style style:name=\"Big\" style:family=\"paragraph\" style:default-outline-level=\"2\"/>";
    let list = "<text:list><text:list-item><text:p>c</text:p><text:list text:style-name=\"Gone\"><text:list-item><text:p>d</text:p></text:list-item></text:list></text:list-item></text:list>";
    let text = format!(
        "<text:p>a</text:p><text:p text:style-name=\"Gone\">b</text:p><text:h text:outline-level=\"2\">h</text:h><text:h text:outline-level=\"3\">i</text:h>{list}"
    );
    let document = read(&styles(common, ""), &text);
    let name = |p: &&Paragraph| p.style.map(|id| document.style(id).unwrap().name.clone()).unwrap();
    let names: Vec<_> = paragraphs(&document).iter().map(name).collect();
    assert_eq!(names, ["Standard", "Standard", "Big", "Standard", "Standard", "Standard"]);
    assert_eq!(body(&document), "a¶b¶h¶i¶•→·c¶•→·d¶");
    let last = &paragraphs(&document)[5].props;
    assert_eq!((last.left, last.first_line), (Some(Length::points(54)), Some(Length::points(-18))));
    // Nor has a file without styles any.
    assert_eq!(paragraphs(&read("", "<text:h>a</text:h>"))[0].style, None);
}

/// The part of the page goes before a width, and a table that keeps to the margins of the page takes all between them.
#[test]
fn widths_of_tables() {
    let table = |said: &str, column: &str| {
        let automatic = format!(
            "<style:style style:name=\"T\" style:family=\"table\"><style:table-properties style:width=\"80pt\" {said}/></style:style><style:style style:name=\"C\" style:family=\"table-column\"><style:table-column-properties {column}/></style:style>"
        );
        let row = "<table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell/></table:table-row>";
        let body = format!(
            "<table:table table:style-name=\"T\"><table:table-column table:style-name=\"C\" table:number-columns-repeated=\"2\"/>{row}</table:table>"
        );
        let document = read(&styles("", &automatic), &body);
        let page = &document.sections[0].page;
        let whole = page.width - page.margins.left - page.margins.right;
        (self::table(&document).rows[0].cells[0].width, whole)
    };
    for column in ["style:column-width=\"40pt\"", "style:rel-column-width=\"7*\""] {
        let part = |said: &str, part: i64| {
            let (width, whole) = table(said, column);
            let off = width - whole.scaled(part, 100);
            assert!(off.max(Length::ZERO - off) < Length::points(1), "{said} {column}: {width:?}");
        };
        assert_eq!(table("table:align=\"left\"", column).0, Length::points(40));
        part("table:align=\"left\" style:rel-width=\"50%\"", 25);
        part("table:align=\"margins\" style:rel-width=\"50%\"", 50);
    }
}

/// Some older files have the addresses of the standards that these words came from.
#[test]
fn older_addresses() {
    let style = "<style:style style:name=\"P\" style:family=\"paragraph\"><style:text-properties fo:font-size=\"20pt\"/></style:style>";
    let file =
        String::from_utf8(flat(&styles("", style), "<text:p text:style-name=\"P\">a</text:p>")).unwrap();
    let old = file
        .replace(
            "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0",
            "http://www.w3.org/1999/XSL/Format",
        )
        .replace("urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0", "http://www.w3.org/2000/svg");
    assert_ne!(file, old);
    let size = |file: &str| {
        let document = open(file.as_bytes(), &Limits::default()).unwrap().0;
        paragraphs(&document)[0].inlines[0].props.size
    };
    assert_eq!((size(&file), size(&old)), (Some(Length::points(20)), Some(Length::points(20))));
}

#[test]
fn headings_with_numbers() {
    let level = |level: u8, more: &str| {
        format!(
            "<text:outline-level-style text:level=\"{level}\" style:num-suffix=\".\" style:num-format=\"1\" {more}><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"space\"/></style:list-level-properties></text:outline-level-style>"
        )
    };
    let both = level(1, "") + &level(2, "text:display-levels=\"2\"");
    let common = format!("<text:outline-style style:name=\"Outline\">{both}</text:outline-style>");
    let heading = |level: u8| format!("<text:h text:outline-level=\"{level}\">a</text:h>");
    let document = read(&styles(&common, ""), &[1, 2, 2, 1, 2, 3].map(heading).concat());
    let labels: Vec<_> = paragraphs(&document)
        .iter()
        .map(|one| one.label.as_ref().map(|label| label.item.unwrap().level))
        .collect();
    assert_eq!(labels, [Some(0), Some(1), Some(1), Some(0), Some(1), None]);
    assert_eq!(body(&document), "1. ·a¶1.1. ·a¶1.2. ·a¶2. ·a¶2.1. ·a¶a¶");
    let document = read(&styles(&common, ""), &[2, 1, 2].map(heading).concat());
    assert_eq!(body(&document), "1.1. ·a¶2. ·a¶2.1. ·a¶");
}

#[test]
fn a_page_without_margins_and_line_numbers() {
    let two = Length::from_smallest(720_000);
    let page = "<style:page-layout style:name=\"p\"><style:page-layout-properties fo:margin-left=\"9pt\"/></style:page-layout>";
    let master = "</office:automatic-styles><office:master-styles><style:master-page style:name=\"Standard\" style:page-layout-name=\"p\"/></office:master-styles><office:automatic-styles>";
    for (before, left) in [(String::new(), two), (styles("", &format!("{page}{master}")), Length::points(9))]
    {
        let margins = read(&before, "<text:p>a</text:p>").sections[0].page.margins;
        assert_eq!((margins.left, margins.top, margins.right), (left, two, two));
    }
    let numbers = |more: &str| {
        lost(&styles(&format!("<text:linenumbering-configuration {more}/>"), ""), "<text:p>a</text:p>").0
    };
    assert_eq!(numbers("text:number-lines=\"false\""), []);
    assert_eq!(numbers("text:increment=\"5\""), [(What::Section, How::Dropped)]);
}

#[test]
fn other_columns_below_the_text() {
    let section = "<style:style style:name=\"S\" style:family=\"section\"><style:section-properties><style:columns fo:column-count=\"3\" fo:column-gap=\"9pt\"/></style:section-properties></style:style>";
    let xml = "<text:p>a</text:p><text:section text:style-name=\"S\" text:name=\"x\"><text:p>b</text:p></text:section><text:p>c</text:p>";
    let document = read(&styles("", section), xml);
    assert_eq!(body(&document), "a¶§b¶§c¶");
    let all: Vec<_> =
        document.sections.iter().map(|section| (section.start, section.columns.count)).collect();
    use SectionStart::*;
    assert_eq!(all, [(Page, 1), (Continuous, 3), (Continuous, 1)]);

    // Room at the right of the last column makes all of them less wide, and then the document says how wide each is.
    let column = |start: u8, end: u8| {
        format!(
            "<style:column style:rel-width=\"1*\" fo:start-indent=\"{start}pt\" fo:end-indent=\"{end}pt\"/>"
        )
    };
    let points = Length::points;
    let widths = |start: u8, end: u8| {
        let columns = column(start, 4) + &column(4, end);
        let section = format!(
            "<style:style style:name=\"S\" style:family=\"section\"><style:section-properties><style:columns fo:column-count=\"2\">{columns}</style:columns></style:section-properties></style:style>"
        );
        let (what, document) = lost(&styles("", &section), xml);
        let page = document.sections[1].page;
        let half = (page.width - page.margins.left - page.margins.right).scaled(1, 2);
        let all = &document.sections[1].columns.uneven;
        let less: Vec<_> = all
            .iter()
            .map(|column| (points((half - column.width).in_units(Unit::POINT)), column.gap))
            .collect();
        (less, what)
    };
    assert_eq!(widths(0, 0), (vec![], vec![]));
    assert_eq!(widths(0, 4), (vec![(points(4), points(8)), (points(8), points(0))], vec![]));
    assert_eq!(
        widths(4, 4),
        (vec![(points(8), points(8)), (points(8), points(0))], vec![(What::Section, How::Approximated)])
    );
}

#[test]
fn pictures_and_drawings() {
    let picture = "<draw:image><office:binary-data>iVBORw0KGgo=</office:binary-data></draw:image><svg:desc>d</svg:desc>";
    let xml = format!(
        "<text:p>a<draw:frame text:anchor-type=\"as-char\" svg:width=\"10pt\" svg:height=\"20pt\">{picture}</draw:frame>b</text:p>"
    );
    let document = read("", &xml);
    assert_eq!(body(&document), "a▣b¶");
    let InlineKind::Picture(placed) = &paragraphs(&document)[0].inlines[1].kind else { panic!() };
    assert_eq!((placed.width, placed.height), (Some(Length::points(10)), Some(Length::points(20))));
    assert_eq!(placed.description.as_deref(), Some("d"));

    // Of two that show the same, SVG is the last choice.
    let image =
        |data: &str| format!("<draw:image><office:binary-data>{data}</office:binary-data></draw:image>");
    let (svg, gif) = (image("PHN2Zy8+"), image("R0lGODlhwABgAA=="));
    let kind = |images: &str| {
        let xml = format!("<text:p><draw:frame text:anchor-type=\"as-char\">{images}</draw:frame></text:p>");
        let document = read("", &xml);
        let InlineKind::Picture(placed) = &paragraphs(&document)[0].inlines[0].kind else { panic!() };
        document.pictures[placed.picture.0 as usize].kind
    };
    assert_eq!(kind(&svg), PictureKind::Svg);
    assert_eq!(kind(&(svg.clone() + &gif)), PictureKind::Gif);
    assert_eq!(kind(&(gif + &svg)), PictureKind::Gif);

    // A picture stands on the line of the letters, and one that does not is told.
    for (at, y, is_told) in
        [("top", "", false), ("from-top", "-20pt", false), ("from-top", "0pt", true), ("middle", "", true)]
    {
        let style = format!(
            "<style:style style:name=\"F\" style:family=\"graphic\"><style:graphic-properties style:vertical-pos=\"{at}\" style:vertical-rel=\"baseline\"/></style:style>"
        );
        let xml = format!(
            "<text:p><draw:frame draw:style-name=\"F\" text:anchor-type=\"as-char\" svg:width=\"10pt\" svg:height=\"20pt\" svg:y=\"{y}\">{picture}</draw:frame></text:p>"
        );
        assert_eq!(!lost(&styles("", &style), &xml).0.is_empty(), is_told, "{at} {y}");
    }
    assert_eq!(
        (document.pictures[0].kind, &document.pictures[0].data[..4]),
        (PictureKind::Png, &b"\x89PNG"[..])
    );

    use How::*;
    for (xml, what, expected) in [
        // It stands beside the text, and here it goes in it.
        (format!("<text:p>a<draw:frame text:anchor-type=\"paragraph\">{picture}</draw:frame></text:p>"), (What::Picture, Approximated), "a▣¶"),
        ("<text:p>a<draw:frame text:anchor-type=\"paragraph\"><draw:text-box><text:p>b</text:p></draw:text-box></draw:frame>c</text:p>".to_owned(), (What::Object, Replaced), "ac¶b¶"),
        ("<text:p>a<draw:custom-shape><text:p>b</text:p></draw:custom-shape></text:p>".to_owned(), (What::Object, Dropped), "a¶b¶"),
        ("<text:p>a<draw:line/></text:p>".to_owned(), (What::Object, Dropped), "a¶"),
        (
            "<text:p>a<draw:frame text:anchor-type=\"as-char\"><draw:object><math:math><math:mi>x</math:mi><math:mo>=</math:mo><math:mn>2</math:mn></math:math></draw:object></draw:frame></text:p>".to_owned(),
            (What::Object, Approximated),
            "ax=2¶",
        ),
    ] {
        let (lost, document) = lost("", &xml);
        assert_eq!((lost, body(&document).as_str()), (vec![what], expected), "{xml}");
    }
}

#[test]
fn what_has_no_place_is_told() {
    use How::*;
    for (xml, what, expected) in [
        (
            "<text:p>a<office:annotation><dc:creator>x</dc:creator><text:p>c</text:p></office:annotation>b</text:p>",
            (What::Comment, Dropped),
            "ab¶",
        ),
        (
            "<text:tracked-changes><text:changed-region xml:id=\"x\"><text:deletion><text:p>gone</text:p></text:deletion></text:changed-region></text:tracked-changes><text:p>a<text:change text:change-id=\"x\"/>b</text:p>",
            (What::Revision, Dropped),
            "ab¶",
        ),
        (
            "<text:table-of-content><text:table-of-content-source/><text:index-body><text:p>a</text:p></text:index-body></text:table-of-content>",
            (What::Field, Replaced),
            "a¶",
        ),
        (
            "<text:p>a<text:placeholder text:placeholder-type=\"text\">b</text:placeholder></text:p>",
            (What::Field, Replaced),
            "ab¶",
        ),
        ("<text:p>a<text:new-thing>b</text:new-thing></text:p>", (What::Field, Replaced), "ab¶"),
    ] {
        let (lost, document) = lost("", xml);
        assert_eq!((lost, body(&document).as_str()), (vec![what], expected), "{xml}");
    }
}

#[test]
fn info() {
    let before = "<office:meta><dc:title>T</dc:title><meta:initial-creator>A</meta:initial-creator><dc:creator>B</dc:creator><meta:keyword>k</meta:keyword><meta:keyword>l</meta:keyword></office:meta>";
    let info = read(before, "<text:p/>").info;
    assert_eq!(
        (info.title.as_deref(), info.author.as_deref(), info.keywords.as_deref()),
        (Some("T"), Some("A"), Some("k, l"))
    );
}

#[test]
fn files() {
    let data = flat("", "<text:p>a</text:p>");
    let limits = Limits::default();
    let file = File::parse(&data, &limits).unwrap();
    assert_eq!((file.form(), file.is_template(), file.to_bytes()), (Form::Flat, false, data.clone()));
    let with = |from: &str, to: &str| String::from_utf8(data.clone()).unwrap().replace(from, to).into_bytes();
    let template = with("opendocument.text\"", "opendocument.text-template\"");
    assert!(File::parse(&template, &limits).unwrap().is_template() && open(&template, &limits).is_ok());
    // Bytes of another kind, and other documents.
    let sheet = with("opendocument.text\"", "opendocument.spreadsheet\"");
    for other in [&b""[..], b"PK\x03\x04", b"{\\rtf1 a}", b"<html><body/></html>", &sheet] {
        assert!(!is_odt(other));
        assert_eq!(File::parse(other, &limits).unwrap_err(), Error::NotThisFormat);
    }
    // Text with a mark for the order of bytes before it.
    assert!(is_odt(&[b"\xef\xbb\xbf", &data[..]].concat()));

    let (package, _) = save(&open(&data, &limits).unwrap().0, &limits).unwrap();
    assert_eq!(&package[30..38], b"mimetype");
    assert_eq!(&package[38..77], b"application/vnd.oasis.opendocument.text");
    let parts = File::parse(&package, &limits).unwrap().parts(&limits).unwrap();
    let names: Vec<_> = parts.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(
        names,
        ["mimetype", "content.xml", "styles.xml", "meta.xml", "settings.xml", "META-INF/manifest.xml"]
    );
}

#[test]
fn a_file_with_a_password_is_protected() {
    let limits = Limits::default();
    let (package, _) = save(&open(&flat("", "<text:p>a</text:p>"), &limits).unwrap().0, &limits).unwrap();
    let mut parts = File::parse(&package, &limits).unwrap().parts(&limits).unwrap();
    // As from_parts() makes the list of parts itself, this is put together by hand.
    let list = parts.iter_mut().find(|part| part.name == "META-INF/manifest.xml").unwrap();
    let text = String::from_utf8(list.data.clone()).unwrap();
    let locked = "manifest:media-type=\"text/xml\"><manifest:encryption-data/></manifest:file-entry>";
    list.data = text.replacen("manifest:media-type=\"text/xml\"/>", locked, 1).into_bytes();
    let mut writer = docmeleon_packing::zip::Writer::default();
    for Part { name, data } in &parts {
        writer.store(name, data);
    }
    assert_eq!(open(&writer.finish().unwrap(), &limits).unwrap_err(), Error::Protected);
}

#[test]
fn hostile_files_stop_at_a_limit() {
    let limits = Limits { memory: 10 << 20, work: 10_000_000, depth: 50 };
    let deep =
        |open: &str, close: &str, n: usize| flat("", &format!("{}{}", open.repeat(n), close.repeat(n)));
    let row = "<table:table-row table:number-rows-repeated=\"4000000000\"><table:table-cell table:number-columns-repeated=\"4000000000\"/></table:table-row>";
    let circle = "<style:style style:name=\"A\" style:family=\"paragraph\" style:parent-style-name=\"B\"/><style:style style:name=\"B\" style:family=\"paragraph\" style:parent-style-name=\"A\"/>";
    for data in [
        deep("<text:section>", "</text:section>", 1000),
        deep("<text:list><text:list-item>", "</text:list-item></text:list>", 1000),
        deep(
            "<table:table><table:table-row><table:table-cell>",
            "</table:table-cell></table:table-row></table:table>",
            1000,
        ),
        deep("<text:p><draw:frame><draw:text-box>", "</draw:text-box></draw:frame></text:p>", 1000),
        flat("", &format!("<text:p>{}</text:p>", "<text:span>".repeat(1000))),
        flat("", &format!("<text:p>{}</text:p>", "<text:s text:c=\"4000000000\"/>".repeat(10))),
        flat("", &format!("<table:table>{row}</table:table>")),
        flat("", &"<text:p/>".repeat(1_000_000)),
        flat(&styles(circle, ""), "<text:p text:style-name=\"A\">a</text:p>"),
    ] {
        match open(&data, &limits) {
            Err(Error::Limit(_)) => {}
            // The last one is small.
            Ok((document, _)) => {
                assert!(data.len() < 3000 && save(&document, &limits).is_ok(), "{}", data.len())
            }
            Err(error) => panic!("{error}"),
        }
    }
}

/// Before 2009 a level said how much room there is before its label and how wide that is, beyond the margin of the paragraph.
#[test]
fn lists_of_the_older_kind() {
    let level = "<text:list-level-style-number text:level=\"1\" style:num-suffix=\".\" style:num-format=\"1\"><style:list-level-properties text:space-before=\"20pt\" text:min-label-width=\"15pt\"/></text:list-level-style-number>";
    let read = |said: &str| {
        let automatic = format!(
            "<style:style style:name=\"P\" style:family=\"paragraph\"><style:paragraph-properties {said}/></style:style><text:list-style style:name=\"L\">{level}</text:list-style>"
        );
        let text = "<text:list text:style-name=\"L\"><text:list-item><text:p text:style-name=\"P\">a</text:p><text:p text:style-name=\"P\">b</text:p></text:list-item></text:list>";
        let document = read(&styles("", &automatic), text);
        let of = |p: &Paragraph| {
            [p.props.left, p.props.first_line].map(|length| length.unwrap_or_default().in_units(Unit::POINT))
        };
        [of(paragraphs(&document)[0]), of(paragraphs(&document)[1])]
    };
    assert_eq!(read(""), [[35, -15], [35, 0]]);
    assert_eq!(read("fo:margin-left=\"50pt\""), [[85, -15], [85, 0]]);
    assert_eq!(read("fo:margin-left=\"50pt\" fo:text-indent=\"-5pt\""), [[85, -20], [85, 0]]);
}

/// Whether an item begins where its paragraph says is up to the settings, and to there being any.
#[test]
fn first_lines_of_items() {
    let list = "<text:list-style style:name=\"L\"><text:list-level-style-number text:level=\"1\" style:num-suffix=\".\" style:num-format=\"1\"><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"listtab\" fo:text-indent=\"-15pt\" fo:margin-left=\"35pt\"/></style:list-level-properties></text:list-level-style-number></text:list-style>";
    let automatic = format!(
        "<style:style style:name=\"P\" style:family=\"paragraph\"><style:paragraph-properties fo:text-indent=\"30pt\"/></style:style>{list}"
    );
    let text = "<text:list text:style-name=\"L\"><text:list-item><text:p text:style-name=\"P\">a</text:p></text:list-item></text:list>";
    let first = |settings: Option<&str>| {
        let settings = settings.map(|said| {
            format!("<office:settings><config:config-item-set config:name=\"ooo:configuration-settings\"><config:config-item config:name=\"AddParaTableSpacing\" config:type=\"boolean\">true</config:config-item>{said}</config:config-item-set></office:settings>")
        });
        let document = read(&(settings.unwrap_or_default() + &styles("", &automatic)), text);
        paragraphs(&document)[0].props.first_line
    };
    let said = |value: &str| {
        format!(
            "<config:config-item config:name=\"IgnoreFirstLineIndentInNumbering\" config:type=\"boolean\">{value}</config:config-item>"
        )
    };
    assert_eq!(first(None), Some(Length::points(30)));
    assert_eq!(first(Some("")), Some(Length::ZERO));
    assert_eq!(first(Some(&said("true"))), Some(Length::ZERO));
    assert_eq!(first(Some(&said("false"))), Some(Length::points(30)));
}

/// A list may count all its levels in one row. Then the document says the numbers that would be others.
#[test]
fn levels_in_one_row() {
    let level = |n: u32| {
        format!(
            "<text:list-level-style-number text:level=\"{n}\" style:num-suffix=\".\" style:num-format=\"1\"><style:list-level-properties/></text:list-level-style-number>"
        )
    };
    let text = "<text:list text:style-name=\"L\"><text:list-item><text:p>a</text:p><text:list><text:list-item><text:p>b</text:p></text:list-item><text:list-item><text:p>c</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p>d</text:p></text:list-item></text:list>";
    let labels = |is_one_row: bool| {
        let automatic = format!(
            "<text:list-style style:name=\"L\" text:consecutive-numbering=\"{is_one_row}\">{}{}</text:list-style>",
            level(1),
            level(2)
        );
        let (lost, document) = lost(&styles("", &automatic), text);
        (body(&document), lost)
    };
    let row = vec![(What::List, How::Approximated)];
    assert_eq!(labels(false), ("1.·a¶1.·b¶2.·c¶2.·d¶".to_owned(), vec![]));
    assert_eq!(labels(true), ("1.·a¶2.·b¶3.·c¶4.·d¶".to_owned(), row));
}

/// Columns without a width are as wide as each other, and a table without one takes all that is there.
#[test]
fn columns_without_a_width() {
    let widths = |said: &str, columns: &str| {
        let automatic = format!(
            "<style:style style:name=\"T\" style:family=\"table\"><style:table-properties {said}/></style:style><style:style style:name=\"C\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"50pt\"/></style:style>"
        );
        let inner = "<table:table><table:table-column table:number-columns-repeated=\"2\"/><table:table-row><table:table-cell/><table:table-cell/></table:table-row></table:table>";
        let text = format!(
            "<table:table table:style-name=\"T\">{columns}<table:table-row><table:table-cell/><table:table-cell>{inner}</table:table-cell></table:table-row></table:table>"
        );
        let document = read(&styles("", &automatic), &text);
        let page = &document.sections[0].page;
        let whole = page.width - page.margins.left - page.margins.right;
        let cells = &table(&document).rows[0].cells;
        let Block::Table(inner) = &cells[1].blocks[0] else { panic!("no table") };
        let part = |cell: &Cell| cell.width.scaled(1000, whole.smallest()).smallest();
        (
            cells[0].width.in_units(Unit::POINT),
            part(&cells[0]),
            part(&cells[1]),
            part(&inner.rows[0].cells[0]),
        )
    };
    let (none, both) = (
        "<table:table-column/><table:table-column/>",
        "<table:table-column table:style-name=\"C\" table:number-columns-repeated=\"2\"/>",
    );
    for columns in ["", none, both] {
        let (_, one, other, inner) = widths("", columns);
        assert_eq!((one, other), (500, 500), "{columns}");
        assert!(columns.is_empty() || inner == 250, "{columns}: {inner}");
    }
    for columns in [none, both] {
        assert_eq!(widths("style:width=\"200pt\" table:align=\"left\"", columns).0, 100, "{columns}");
    }
}

/// Room between lines goes into their height, which is told.
#[test]
fn room_between_lines() {
    let automatic = "<style:style style:name=\"P\" style:family=\"paragraph\"><style:paragraph-properties style:line-spacing=\"20pt\"/><style:text-properties fo:font-size=\"10pt\"/></style:style>";
    let (lost, document) = lost(&styles("", automatic), "<text:p text:style-name=\"P\">a</text:p>");
    assert_eq!(
        paragraphs(&document)[0].props.line_spacing,
        Some(LineSpacing::AtLeast(Length::points(20) + Length::points(10).scaled(115, 100)))
    );
    assert_eq!(lost, [(What::ParagraphFormat, How::Approximated)]);
}

/// A first page with a header of its own may be of another kind, with other margins, as long as its text begins at the same place. It may
/// end with a page break, and that starts no other section.
#[test]
fn first_pages_of_another_kind() {
    let layout = |name: &str, top: u32, header: &str| {
        format!(
            "<style:page-layout style:name=\"{name}\"><style:page-layout-properties fo:margin-top=\"{top}pt\"/>{header}</style:page-layout>"
        )
    };
    let header = "<style:header-style><style:header-footer-properties fo:min-height=\"30pt\" fo:margin-bottom=\"0pt\"/></style:header-style>";
    let masters = "<office:master-styles><style:master-page style:name=\"Standard\" style:page-layout-name=\"one\" style:next-style-name=\"Next\"><style:header><text:p>h</text:p></style:header></style:master-page><style:master-page style:name=\"Next\" style:page-layout-name=\"two\"/></office:master-styles>";
    let read = |top: u32, end: &str| {
        let automatic = format!(
            "{}{}<style:style style:name=\"P\" style:family=\"paragraph\"><style:paragraph-properties fo:break-before=\"page\"/></style:style>",
            layout("one", 40, header),
            layout("two", top, "")
        );
        lost(&format!("{}{masters}", styles("", &automatic)), &format!("<text:p>a</text:p>{end}"))
    };
    let end = "<text:p text:style-name=\"P\">b</text:p>";
    let (what, document) = read(70, end);
    assert_eq!((what.len(), document.sections.len()), (0, 1));
    let section = &document.sections[0];
    assert!(section.first_page_differs && section.headers.first.is_some() && section.headers.other.is_none());
    assert_eq!((section.page.margins.top, section.page.header), (Length::points(70), Length::points(40)));
    // Other pages are another section, if the text says where these begin.
    let (what, document) = read(100, end);
    assert_eq!((what.len(), document.sections.len()), (0, 2));
    let (what, document) = read(100, "");
    assert_eq!((what, document.sections.len()), (vec![(What::Section, How::Approximated)], 1));
}

/// Between two paragraphs there is all the room that both ask for, unless the settings say otherwise.
#[test]
fn room_that_paragraphs_share() {
    let is_shared = |said: &str| {
        let settings = format!(
            "<office:settings><config:config-item-set config:name=\"ooo:configuration-settings\">{said}</config:config-item-set></office:settings>"
        );
        read(&settings, "<text:p>a</text:p>").shared_room
    };
    let said = |value: &str| {
        is_shared(&format!(
            "<config:config-item config:name=\"AddParaTableSpacing\" config:type=\"boolean\">{value}</config:config-item>"
        ))
    };
    assert_eq!([is_shared(""), said("true"), said("false")], [false, false, true]);
    assert!(!read("", "<text:p>a</text:p>").shared_room);
}
