//! The format of OpenOffice 1: what it has under other names gives the same document as OpenDocument does.

use docmeleon_core::{Error, How, Limits, What};
use docmeleon_odt::{Edition, File, Part, is_odt, is_sxw, open};
use docmeleon_packing::zip::Writer;
use docmeleon_text::*;

const OLD: [(&str, &str); 10] = [
    ("office", "http://openoffice.org/2000/office"),
    ("style", "http://openoffice.org/2000/style"),
    ("text", "http://openoffice.org/2000/text"),
    ("table", "http://openoffice.org/2000/table"),
    ("draw", "http://openoffice.org/2000/drawing"),
    ("fo", "http://www.w3.org/1999/XSL/Format"),
    ("svg", "http://www.w3.org/2000/svg"),
    ("xlink", "http://www.w3.org/1999/xlink"),
    ("dc", "http://purl.org/dc/elements/1.1/"),
    ("meta", "http://openoffice.org/2000/meta"),
];

const NEW: [(&str, &str); 10] = [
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
];

fn names(all: &[(&str, &str)]) -> String {
    all.iter().map(|(prefix, name)| format!(" xmlns:{prefix}=\"{name}\"")).collect()
}

/// A file of OpenOffice 1 that is all one XML: what is in it before the text, and the text.
fn old(before: &str, text: &str) -> Vec<u8> {
    let names = names(&OLD);
    format!("<office:document{names} office:class=\"text\" office:version=\"1.0\">{before}<office:body>{text}</office:body></office:document>")
        .into_bytes()
}

fn new(before: &str, text: &str) -> Vec<u8> {
    let kind = "office:version=\"1.3\" office:mimetype=\"application/vnd.oasis.opendocument.text\"";
    let body = format!("<office:body><office:text>{text}</office:text></office:body>");
    format!("<office:document{} {kind}>{before}{body}</office:document>", names(&NEW)).into_bytes()
}

/// The document of an old file, of which nothing is lost.
fn read(before: &str, text: &str) -> Document {
    let (document, losses) = open(&old(before, text), &Limits::default()).unwrap();
    assert_eq!(losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(), [], "{before} {text}");
    document
}

/// What the old and the new way say is the same: in each the styles and the text.
fn same(before: [&str; 2], text: [&str; 2]) -> Document {
    let document = read(before[0], text[0]);
    let (other, _) = open(&new(before[1], text[1]), &Limits::default()).unwrap();
    assert_eq!(document, other, "{} {}", before[0], text[0]);
    document
}

fn style(family: &str, inside: &str) -> String {
    format!(
        "<office:automatic-styles><style:style style:name=\"A\" style:family=\"{family}\">{inside}</style:style></office:automatic-styles>"
    )
}

/// The same of what a style has.
fn same_looks(family: [&str; 2], inside: [&str; 2], text: &str) -> Document {
    same([&style(family[0], inside[0]), &style(family[1], inside[1])], [text, text])
}

#[test]
fn looks_of_characters() {
    let text = "<text:p>a<text:span text:style-name=\"A\">b c</text:span></text:p>";
    for (old, new) in [
        ("fo:font-weight=\"bold\" fo:font-size=\"9pt\"", "fo:font-weight=\"bold\" fo:font-size=\"9pt\""),
        ("style:text-background-color=\"#ff0000\"", "fo:background-color=\"#ff0000\""),
        (
            "style:text-underline=\"bold-dash\"",
            "style:text-underline-style=\"dash\" style:text-underline-type=\"single\" style:text-underline-width=\"bold\"",
        ),
        (
            "style:text-underline=\"double\" fo:score-spaces=\"false\"",
            "style:text-underline-style=\"solid\" style:text-underline-type=\"double\" style:text-underline-mode=\"skip-white-space\"",
        ),
        ("style:text-crossing-out=\"single-line\"", "style:text-line-through-type=\"single\""),
        ("style:text-crossing-out=\"double-line\"", "style:text-line-through-type=\"double\""),
    ] {
        let inside = [format!("<style:properties {old}/>"), format!("<style:text-properties {new}/>")];
        let document = same_looks(["text", "text"], [&inside[0], &inside[1]], text);
        assert_ne!(document, read("", "<text:p>a<text:span>b c</text:span></text:p>"), "{old}");
    }
}

#[test]
fn looks_of_paragraphs() {
    let text = "<text:p text:style-name=\"A\">a</text:p><text:p>b</text:p>";
    let plain = read("", "<text:p>a</text:p><text:p>b</text:p>");
    for (old, paragraph, letters) in [
        ("fo:margin-left=\"1cm\" fo:color=\"#0000ff\"", "fo:margin-left=\"1cm\"", "fo:color=\"#0000ff\""),
        // The colour of a paragraph's ground is not that of its letters.
        ("fo:background-color=\"#ffff00\"", "fo:background-color=\"#ffff00\"", ""),
        ("fo:keep-with-next=\"true\"", "fo:keep-with-next=\"always\"", ""),
        ("style:break-inside=\"avoid\"", "fo:keep-together=\"always\"", ""),
        ("fo:border=\"0.05cm solid #000000\"", "fo:border=\"0.05cm solid #000000\"", ""),
    ] {
        let inside = [
            format!("<style:properties {old}/>"),
            format!("<style:paragraph-properties {paragraph}/><style:text-properties {letters}/>"),
        ];
        let document = same_looks(["paragraph", "paragraph"], [&inside[0], &inside[1]], text);
        assert_ne!(document, plain, "{old}");
    }
    let stops = |name: &str, leader: &str| {
        format!(
            "<style:{name}><style:tab-stops><style:tab-stop style:position=\"3cm\" style:type=\"right\" {leader}/></style:tab-stops></style:{name}>"
        )
    };
    let inside = [
        stops("properties", "style:leader-char=\".\""),
        stops("paragraph-properties", "style:leader-style=\"dotted\" style:leader-text=\".\""),
    ];
    let document = same_looks(["paragraph", "paragraph"], [&inside[0], &inside[1]], text);
    assert_ne!(document, plain);
}

#[test]
fn a_page_number_of_nothing() {
    let around = |name: &str, number: &str| {
        let looks = format!("<style:{name} {number} fo:break-before=\"page\"/>");
        style("paragraph", &looks)
    };
    let text = "<text:p>a</text:p><text:p text:style-name=\"A\">b</text:p>";
    let old = around("properties", "style:page-number=\"0\"");
    same([&old, &around("paragraph-properties", "")], [text, text]);
}

#[test]
fn headings() {
    let text = |level: &str| {
        format!(
            "<text:h text:style-name=\"Heading 2\" text:{level}=\"2\">a</text:h><text:p text:style-name=\"Heading 2\">b</text:p>"
        )
    };
    let styles =
        "<office:styles><style:style style:name=\"Heading 2\" style:family=\"paragraph\"/></office:styles>";
    let document = read(styles, &text("level"));
    // Both are headings: neither says anything beyond the style.
    let levels = document.sections[0].blocks.iter().map(|block| match block {
        Block::Paragraph(paragraph) => paragraph.props.outline_level,
        _ => panic!("a table"),
    });
    assert_eq!(levels.collect::<Vec<_>>(), [None, None]);
    assert_eq!(document.styles.iter().find_map(|style| style.paras.outline_level), Some(2));
}

#[test]
fn lists() {
    let item = |name: &str| {
        format!(
            "<text:{name} text:style-name=\"L\"><text:list-item><text:p>a</text:p></text:list-item><text:list-item><text:p>b</text:p></text:list-item></text:{name}>"
        )
    };
    let kind = |name: &str| {
        let room = format!("<style:{name} text:space-before=\"1cm\" text:min-label-width=\"0.5cm\"/>");
        format!(
            "<office:automatic-styles><text:list-style style:name=\"L\"><text:list-level-style-number text:level=\"1\" style:num-suffix=\")\" style:num-format=\"a\">{room}</text:list-level-style-number></text:list-style></office:automatic-styles>"
        )
    };
    let new = kind("list-level-properties");
    for name in ["ordered-list", "unordered-list"] {
        let document = same([&kind("properties"), &new], [&item(name), &item("list")]);
        assert_eq!(document.lists.len(), 1);
    }
}

#[test]
fn tables() {
    let text = |sub: &str| {
        format!(
            "<table:table table:style-name=\"A\"><table:table-column/><table:table-column/><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell><table:{sub}><table:table-column/><table:table-row><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row></table:{sub}></table:table-cell></table:table-row></table:table>"
        )
    };
    let looks =
        |name: &str| style("table", &format!("<style:{name} style:width=\"8cm\" table:align=\"center\"/>"));
    // No row was parted over two pages.
    let whole = "<office:styles><style:default-style style:family=\"table-row\"><style:table-row-properties fo:keep-together=\"always\"/></style:default-style></office:styles>";
    let old = format!("<office:styles/>{}", looks("properties"));
    let new = format!("{whole}{}", looks("table-properties"));
    same([&old, &new], [&text("sub-table"), &text("table")]);
}

#[test]
fn notes() {
    let old = "<text:p>a<text:footnote text:id=\"f\"><text:footnote-citation>1</text:footnote-citation><text:footnote-body><text:p>b</text:p></text:footnote-body></text:footnote><text:endnote><text:endnote-citation>i</text:endnote-citation><text:endnote-body><text:p>c</text:p></text:endnote-body></text:endnote></text:p>";
    let new = "<text:p>a<text:note text:id=\"f\" text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body><text:p>b</text:p></text:note-body></text:note><text:note text:note-class=\"endnote\"><text:note-citation>i</text:note-citation><text:note-body><text:p>c</text:p></text:note-body></text:note></text:p>";
    let how = [
        "<office:styles><text:footnotes-configuration style:num-format=\"a\" text:start-value=\"3\"/><text:endnotes-configuration style:num-format=\"I\"/></office:styles>",
        "<office:styles><style:default-style style:family=\"table-row\"><style:table-row-properties fo:keep-together=\"always\"/></style:default-style><text:notes-configuration text:note-class=\"footnote\" style:num-format=\"a\" text:start-value=\"3\"/><text:notes-configuration text:note-class=\"endnote\" style:num-format=\"I\"/></office:styles>",
    ];
    let document = same(how, [old, new]);
    assert_eq!(document.notes.len(), 2);
}

#[test]
fn pages() {
    let columns = "<style:columns fo:column-count=\"2\"><style:column style:rel-width=\"1*\" fo:margin-left=\"0cm\" fo:margin-right=\"0.5cm\"/><style:column style:rel-width=\"1*\" fo:margin-left=\"0.5cm\" fo:margin-right=\"0cm\"/></style:columns>";
    let looks = "fo:page-width=\"20cm\" fo:page-height=\"25cm\" fo:margin-top=\"1cm\" fo:margin-bottom=\"2cm\" fo:margin-left=\"3cm\" fo:margin-right=\"4cm\"";
    let old = format!(
        "<office:automatic-styles><style:page-master style:name=\"P\"><style:properties {looks}>{columns}</style:properties><style:header-style><style:properties fo:min-height=\"1cm\" fo:margin-bottom=\"0.5cm\"/></style:header-style></style:page-master></office:automatic-styles><office:master-styles><style:master-page style:name=\"Standard\" style:page-master-name=\"P\"><style:header><text:p>top<text:tab-stop/>x</text:p></style:header></style:master-page></office:master-styles>"
    );
    let columns = columns.replace("margin-left", "start-indent").replace("margin-right", "end-indent");
    let new = format!(
        "<office:automatic-styles><style:page-layout style:name=\"P\"><style:page-layout-properties {looks}>{columns}</style:page-layout-properties><style:header-style><style:header-footer-properties fo:min-height=\"1cm\" fo:margin-bottom=\"0.5cm\"/></style:header-style></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"Standard\" style:page-layout-name=\"P\"><style:header><text:p>top<text:tab/>x</text:p></style:header></style:master-page></office:master-styles>"
    );
    let text = "<text:p>a</text:p>";
    let document = same([&old, &new], [text, text]);
    assert_ne!(document.sections[0].columns, read("", text).sections[0].columns);
}

#[test]
fn fonts_and_info() {
    let old = "<office:meta><dc:title>T</dc:title><meta:keywords><meta:keyword>k</meta:keyword><meta:keyword>l</meta:keyword></meta:keywords></office:meta><office:font-decls><style:font-decl style:name=\"F\" fo:font-family=\"&apos;Some Font&apos;\" style:font-family-generic=\"roman\"/></office:font-decls>";
    let new = "<office:meta><dc:title>T</dc:title><meta:keyword>k</meta:keyword><meta:keyword>l</meta:keyword></office:meta><office:font-face-decls><style:font-face style:name=\"F\" svg:font-family=\"&apos;Some Font&apos;\" style:font-family-generic=\"roman\"/></office:font-face-decls>";
    let looks = ["properties", "text-properties"]
        .map(|name| style("text", &format!("<style:{name} style:font-name=\"F\"/>")));
    let text = "<text:p><text:span text:style-name=\"A\">a</text:span></text:p>";
    let document = same([&format!("{old}{}", looks[0]), &format!("{new}{}", looks[1])], [text, text]);
    assert!(document.fonts.iter().any(|font| &*font.name == "Some Font"));
}

/// A picture of one point.
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8,
    2, 0, 0, 0, 0x90, 0x77, 0x53, 0xde,
];

fn package(kind: &str, text: &str, others: &[(&str, &[u8])]) -> Vec<u8> {
    let content = format!(
        "<office:document-content{} office:class=\"text\"><office:body>{text}</office:body></office:document-content>",
        names(&OLD)
    );
    let mut writer = Writer::default();
    if !kind.is_empty() {
        writer.store("mimetype", kind.as_bytes());
    }
    writer.store("content.xml", content.as_bytes());
    for (name, data) in others {
        writer.store(name, data);
    }
    writer.finish().unwrap()
}

#[test]
fn pictures_and_texts_beside_the_text() {
    let limits = Limits::default();
    let text = "<text:p>a<draw:image draw:name=\"p\" text:anchor-type=\"as-char\" svg:width=\"2cm\" svg:height=\"1cm\" xlink:href=\"#Pictures/1.png\"><svg:desc>what it shows</svg:desc></draw:image>b<text:a xlink:href=\"#place\">c</text:a></text:p>";
    let file = package("application/vnd.sun.xml.writer", text, &[("Pictures/1.png", PNG)]);
    let (document, _) = open(&file, &limits).unwrap();
    assert_eq!(document.pictures.len(), 1);
    let Block::Paragraph(paragraph) = &document.sections[0].blocks[0] else { panic!("no paragraph") };
    let picture = paragraph.inlines.iter().find_map(|inline| match &inline.kind {
        InlineKind::Picture(picture) => Some(picture),
        _ => None,
    });
    assert_eq!(picture.unwrap().description.as_deref(), Some("what it shows"));
    // An address in the text keeps its sign.
    let link = paragraph.inlines.iter().find_map(|inline| match &inline.kind {
        InlineKind::Field(field) => Some(format!("{:?}", field.kind)),
        _ => None,
    });
    assert!(
        link.as_ref().is_some_and(|link| link.contains("place") && !link.contains("Pictures")),
        "{link:?}"
    );

    let beside = "<text:p>a<draw:text-box svg:width=\"2cm\"><text:p>b</text:p></draw:text-box></text:p>";
    let around = "<text:p>a<draw:frame svg:width=\"2cm\"><draw:text-box><text:p>b</text:p></draw:text-box></draw:frame></text:p>";
    let [old, new] = [old("", beside), new("", around)].map(|file| open(&file, &limits).unwrap());
    assert_eq!(old, new);
}

#[test]
fn files() {
    let limits = Limits::default();
    let text = "<text:p>a</text:p>";
    let [flat, newer] = [old("", text), new("", text)];
    assert!(is_sxw(&flat) && !is_odt(&flat) && is_odt(&newer) && !is_sxw(&newer));
    for (kind, is_template) in [
        ("application/vnd.sun.xml.writer", false),
        ("application/vnd.sun.xml.writer.global", false),
        ("application/vnd.sun.xml.writer.template", true),
        // One that does not say what it is.
        ("", false),
    ] {
        let data = package(kind, text, &[]);
        let file = File::parse(&data, &limits).unwrap();
        assert_eq!((file.edition(), file.is_template()), (Edition::OpenOffice1, is_template), "{kind}");
        assert_eq!(file.to_bytes(), data);
        assert_eq!(open(&data, &limits).unwrap().0, read("", text), "{kind}");
    }
    let sheet = package("application/vnd.sun.xml.calc", text, &[]);
    assert_eq!(File::parse(&sheet, &limits).unwrap_err(), Error::NotThisFormat);
    // Parts that are put together again are a file of today, whatever is in them.
    let parts: Vec<Part> = File::parse(&package("", text, &[]), &limits).unwrap().parts(&limits).unwrap();
    assert_eq!(parts.len(), 1);
}

#[test]
fn what_is_cut_off_is_told() {
    let limits = Limits::default();
    let whole = String::from_utf8(old("", "<text:p>a</text:p><text:p>b</text:p>")).unwrap();
    let cut = &whole[..whole.find("b</text:p>").unwrap() + 1];
    let (document, losses) = open(cut.as_bytes(), &limits).unwrap();
    assert_eq!(document.sections[0].blocks.len(), 2);
    assert!(losses.iter().any(|loss| (loss.what, loss.how) == (What::Damage, How::Dropped)));
    // One that is damaged anywhere does no harm.
    let bytes = whole.as_bytes();
    for at in 0..bytes.len() {
        for byte in *b"<>\"/ a\0" {
            let mut other = bytes.to_vec();
            other[at] = byte;
            let _ = open(&other, &limits);
        }
        let _ = open(&bytes[..at], &limits);
    }
}

#[test]
fn hostile_files_stop_at_a_limit() {
    let limits = Limits { memory: 10 << 20, work: 10_000_000, depth: 50 };
    let many = "<style:properties fo:color=\"#000000\"/>".repeat(100_000);
    for data in [
        old("", &"<text:ordered-list><text:list-item>".repeat(100_000)),
        old("", &"<text:p/>".repeat(1_000_000)),
        old(&style("paragraph", &many), "<text:p/>"),
    ] {
        assert!(matches!(open(&data, &limits), Err(Error::Limit(_))), "{}", data.len());
    }
    // What is not known, however deep, is passed by.
    let deep = format!("<style:properties>{}", "<a>".repeat(100_000));
    let result = open(&old(&style("paragraph", &deep), "<text:p/>"), &limits);
    assert!(matches!(result, Ok(_) | Err(Error::Limit(_))));
}
