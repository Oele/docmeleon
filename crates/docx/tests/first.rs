//! The XML of Word 2003, and a .docx that is all in one XML: they give the same document as a .docx with the same in it.

use docmeleon_core::{Error, How, Limits, Losses, What};
use docmeleon_docx::{File, Form, is_docx, is_word2003, open, save};
use docmeleon_text::*;

const ADDRESSES: &str = "xmlns:w=\"http://schemas.microsoft.com/office/word/2003/wordml\" \
     xmlns:wx=\"http://schemas.microsoft.com/office/word/2003/auxHint\" xmlns:aml=\"http://schemas.microsoft.com/aml/2001/core\" \
     xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:st1=\"urn:schemas-microsoft-com:office:smarttags\"";
const MAIN: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A file of Word 2003: what is in it beside the text, and the text.
fn old(top: &str, body: &str) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\"?><?mso-application progid=\"Word.Document\"?>\
         <w:wordDocument {ADDRESSES}>{top}<w:body>{body}</w:body></w:wordDocument>"
    )
    .into_bytes()
}

/// The parts of a .docx: the text, and others by their kind.
fn parts(body: &str, others: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
    let around = |root: &str, content: &str| {
        format!("<w:{root} xmlns:w=\"{MAIN}\" xmlns:r=\"{OFFICE}\" xmlns:v=\"urn:schemas-microsoft-com:vml\">{content}</w:{root}>")
            .into_bytes()
    };
    let mut parts =
        vec![("word/document.xml".to_owned(), around("document", &format!("<w:body>{body}</w:body>")))];
    let mut relations = format!(
        "<Relationship Id=\"web\" Type=\"{OFFICE}/hyperlink\" Target=\"https://example.org/?a=1&amp;b=2\" TargetMode=\"External\"/>\
         <Relationship Id=\"png\" Type=\"{OFFICE}/image\" Target=\"media/1.png\"/>"
    );
    for (kind, content) in others {
        relations += &format!("<Relationship Id=\"{kind}\" Type=\"{OFFICE}/{kind}\" Target=\"{kind}.xml\"/>");
        let root = match *kind {
            "header" => "hdr",
            "footer" => "ftr",
            "fontTable" => "fonts",
            kind => kind,
        };
        parts.push((format!("word/{kind}.xml"), around(root, content)));
    }
    let relations = format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relations}</Relationships>"
    );
    parts.push(("word/_rels/document.xml.rels".into(), relations.into_bytes()));
    parts.push(("word/media/1.png".into(), PNG.to_vec()));
    parts
}

fn new(body: &str, others: &[(&str, &str)]) -> Vec<u8> {
    let parts = parts(body, others);
    File::from_parts(parts.iter().map(|(name, data)| (&name[..], &data[..]))).unwrap().to_bytes()
}

fn told(losses: &Losses) -> Vec<(What, How)> {
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

/// Both say the same, and lose the same.
fn same(old: &[u8], new: &[u8]) -> Document {
    let [(one, lost), (other, gone)] = [old, new].map(|data| open(data, &Limits::default()).unwrap());
    let said = String::from_utf8_lossy(old);
    assert_eq!(one.sections, other.sections, "{said}");
    assert_eq!(one, other, "{said}");
    assert_eq!(told(&lost), told(&gone), "{said}");
    one
}

/// The same for a paragraph with these properties, and a run with those.
fn same_looks(paras: [&str; 2], chars: [&str; 2]) -> Document {
    let [one, other] = [0, 1].map(|at| {
        format!(
            "<w:p><w:pPr>{}</w:pPr><w:r><w:rPr>{}</w:rPr><w:t>a b</w:t></w:r></w:p><w:p><w:r><w:t>c</w:t></w:r></w:p>",
            paras[at], chars[at]
        )
    });
    same(&old("", &one), &new(&other, &[]))
}

/// A picture of one point.
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8,
    2, 0, 0, 0, 0x90, 0x77, 0x53, 0xde,
];
/// The same in letters.
const LETTERS: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1Pe";

#[test]
fn looks_of_characters() {
    let plain = same_looks(["", ""], ["", ""]);
    for (one, other) in [
        ("<w:b/><w:b-cs w:val=\"off\"/><w:i-cs/>", "<w:b/><w:bCs w:val=\"0\"/><w:iCs/>"),
        ("<w:sz w:val=\"30\"/><w:sz-cs w:val=\"31\"/>", "<w:sz w:val=\"30\"/><w:szCs w:val=\"31\"/>"),
        (
            "<w:rFonts w:ascii=\"A-b\" w:h-ansi=\"A-b\" w:fareast=\"C\" w:cs=\"D\"/><wx:font wx:val=\"X\"/>",
            "<w:rFonts w:ascii=\"A-b\" w:hAnsi=\"A-b\" w:eastAsia=\"C\" w:cs=\"D\"/>",
        ),
        ("<w:u w:val=\"dash-dot-dot-heavy\"/>", "<w:u w:val=\"dashDotDotHeavy\"/>"),
        ("<w:u w:val=\"wavy-double\"/>", "<w:u w:val=\"wavyDouble\"/>"),
        ("<w:highlight w:val=\"dark-blue\"/>", "<w:highlight w:val=\"darkBlue\"/>"),
        (
            "<w:shd w:val=\"pct-25\" w:color=\"FF0000\" w:fill=\"00FF00\"/>",
            "<w:shd w:val=\"pct25\" w:color=\"FF0000\" w:fill=\"00FF00\"/>",
        ),
        ("<w:lang w:val=\"EN-US\" w:fareast=\"ZH-CN\"/>", "<w:lang w:val=\"EN-US\" w:eastAsia=\"ZH-CN\"/>"),
        ("<w:spacing w:val=\"-10\"/>", "<w:spacing w:val=\"-10\"/>"),
        ("<w:asianLayout w:id=\"1\"/><w:strike/>", "<w:eastAsianLayout w:id=\"1\"/><w:strike/>"),
    ] {
        assert_ne!(same_looks(["", ""], [one, other]), plain, "{one}");
    }
}

#[test]
fn looks_of_paragraphs() {
    let plain = same_looks(["", ""], ["", ""]);
    for (one, other) in [
        (
            "<w:spacing w:before=\"100\" w:line=\"300\" w:line-rule=\"at-least\"/>",
            "<w:spacing w:before=\"100\" w:line=\"300\" w:lineRule=\"atLeast\"/>",
        ),
        (
            "<w:spacing w:before-lines=\"50\" w:after=\"200\" w:after-autospacing=\"on\"/>",
            "<w:spacing w:beforeLines=\"50\" w:after=\"200\" w:afterAutospacing=\"1\"/>",
        ),
        ("<w:ind w:left=\"720\" w:first-line=\"-360\"/>", "<w:ind w:left=\"720\" w:firstLine=\"-360\"/>"),
        ("<w:jc w:val=\"low-kashida\"/>", "<w:jc w:val=\"lowKashida\"/>"),
        (
            "<w:pBdr><w:top w:val=\"thin-thick-small-gap\" w:sz=\"24\" wx:bdrwidth=\"60\" w:space=\"1\" w:color=\"auto\"/></w:pBdr>",
            "<w:pBdr><w:top w:val=\"thinThickSmallGap\" w:sz=\"24\" w:space=\"1\" w:color=\"auto\"/></w:pBdr>",
        ),
        (
            "<w:tabs><w:tab w:val=\"right\" w:leader=\"middle-dot\" w:pos=\"900\"/></w:tabs>",
            "<w:tabs><w:tab w:val=\"right\" w:leader=\"middleDot\" w:pos=\"900\"/></w:tabs>",
        ),
        (
            "<w:framePr w:w=\"900\" w:hspace=\"100\" w:wrap=\"around\" w:hanchor=\"margin\" w:x-align=\"center\"/>",
            "<w:framePr w:w=\"900\" w:hSpace=\"100\" w:wrap=\"around\" w:hAnchor=\"margin\" w:xAlign=\"center\"/>",
        ),
        ("<w:keepNext/><w:supressLineNumbers/>", "<w:keepNext/><w:suppressLineNumbers/>"),
    ] {
        let document = same_looks([one, other], ["", ""]);
        assert!(document != plain || one.starts_with("<w:framePr"), "{one}");
    }
}

#[test]
fn text_and_what_stands_around_it() {
    let one = "<wx:sect><wx:sub-section><w:p><w:r><w:t> a </w:t></w:r><st1:place w:st=\"on\"><w:r><w:t>b</w:t></w:r></st1:place>\
        <w:r><w:br w:type=\"page\"/><w:t>c</w:t><w:br w:type=\"text-wrapping\"/><w:sym w:font=\"Symbol\" w:char=\"F0B7\"/></w:r></w:p></wx:sub-section>\
        <wx:pBdrGroup><wx:borders><wx:top wx:val=\"solid\"/></wx:borders><w:p><w:r><w:t>\n  d\n</w:t></w:r></w:p></wx:pBdrGroup></wx:sect>";
    let other = "<w:p><w:r><w:t xml:space=\"preserve\"> a </w:t></w:r><w:r><w:t>b</w:t></w:r>\
        <w:r><w:br w:type=\"page\"/><w:t>c</w:t><w:br/><w:sym w:font=\"Symbol\" w:char=\"F0B7\"/></w:r></w:p><w:p><w:r><w:t>d</w:t></w:r></w:p>";
    let document = same(&old("", one), &new(other, &[]));
    assert_eq!(document.sections[0].blocks.len(), 2);
    // Where the file as a whole says so, all blanks count.
    let all = String::from_utf8(old("", one)).unwrap();
    let all = all.replace("<w:wordDocument ", "<w:wordDocument xml:space=\"preserve\" ");
    let other = other.replace("<w:t>d<", "<w:t xml:space=\"preserve\">\n  d\n<");
    same(all.as_bytes(), &new(&other, &[]));
}

#[test]
fn links_and_bookmarks_and_changes() {
    let one = "<w:p><aml:annotation aml:id=\"0\" w:type=\"Word.Bookmark.Start\" w:name=\"m\"/><w:r><w:t>a</w:t></w:r>\
        <aml:annotation aml:id=\"0\" w:type=\"Word.Bookmark.End\"/>\
        <w:hlink w:dest=\"https://example.org/?a=1&amp;b=2\"><w:r><w:t>b</w:t></w:r></w:hlink>\
        <w:hlink w:bookmark=\"m\"><w:r><w:t>c</w:t></w:r></w:hlink>\
        <aml:annotation aml:id=\"1\" w:type=\"Word.Insertion\" aml:author=\"x\"><aml:content><w:r><w:t>d</w:t></w:r></aml:content></aml:annotation>\
        <aml:annotation aml:id=\"2\" w:type=\"Word.Deletion\"><aml:content><w:r><w:delText>e</w:delText></w:r></aml:content></aml:annotation>\
        <w:r><w:rPr><w:b/><aml:annotation aml:id=\"3\" w:type=\"Word.Formatting\"><aml:content><w:rPr><w:i/></w:rPr></aml:content></aml:annotation></w:rPr><w:t>f</w:t></w:r>\
        <aml:annotation aml:id=\"4\" w:type=\"Word.Comment.Start\"/><w:r><w:t>g</w:t></w:r><aml:annotation aml:id=\"4\" w:type=\"Word.Comment.End\"/>\
        <w:r><aml:annotation aml:id=\"4\" w:type=\"Word.Comment\"><aml:content><w:p><w:r><w:t>said of it</w:t></w:r></w:p></aml:content></aml:annotation></w:r></w:p>";
    let other = "<w:p><w:bookmarkStart w:id=\"0\" w:name=\"m\"/><w:r><w:t>a</w:t></w:r><w:bookmarkEnd w:id=\"0\"/>\
        <w:hyperlink r:id=\"web\"><w:r><w:t>b</w:t></w:r></w:hyperlink><w:hyperlink w:anchor=\"m\"><w:r><w:t>c</w:t></w:r></w:hyperlink>\
        <w:ins w:id=\"1\"><w:r><w:t>d</w:t></w:r></w:ins><w:del w:id=\"2\"><w:r><w:delText>e</w:delText></w:r></w:del>\
        <w:r><w:rPr><w:b/><w:rPrChange w:id=\"3\"/></w:rPr><w:t>f</w:t></w:r>\
        <w:r><w:t>g</w:t></w:r><w:r><w:commentReference w:id=\"4\"/></w:r></w:p>";
    same(&old("", one), &new(other, &[]));
}

#[test]
fn styles_fonts_and_what_is_said_of_the_file() {
    let top = "<o:DocumentProperties><o:Title>A &amp; B</o:Title><o:Author>me</o:Author><o:Pages>3</o:Pages></o:DocumentProperties>\
        <o:CustomDocumentProperties><o:x>y</o:x></o:CustomDocumentProperties>\
        <w:fonts><w:defaultFonts w:ascii=\"Arial\" w:h-ansi=\"Arial\" w:fareast=\"SimSun\" w:cs=\"Arial\"/>\
        <w:font w:name=\"Some\"><w:altName w:val=\"Other\"/><w:charset w:val=\"00\"/><w:family w:val=\"Roman\"/><w:pitch w:val=\"fixed\"/></w:font></w:fonts>\
        <w:styles><w:versionOfBuiltInStylenames w:val=\"4\"/>\
        <w:style w:type=\"paragraph\" w:default=\"on\" w:styleId=\"a-b\"><w:name w:val=\"Normal\"/><wx:uiName wx:val=\"x\"/><w:rPr><w:sz-cs w:val=\"24\"/></w:rPr></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"H-1\"><w:name w:val=\"heading-x 1\"/><w:basedOn w:val=\"a-b\"/><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr></w:style>\
        <w:style w:type=\"list\" w:styleId=\"L\"><w:name w:val=\"L\"/></w:style></w:styles>";
    let fonts = "<w:font w:name=\"Some\"><w:altName w:val=\"Other\"/><w:charset w:val=\"00\"/><w:family w:val=\"roman\"/><w:pitch w:val=\"fixed\"/></w:font>";
    let styles = "<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\" w:eastAsia=\"SimSun\" w:cs=\"Arial\"/></w:rPr></w:rPrDefault></w:docDefaults>\
        <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"a-b\"><w:name w:val=\"Normal\"/><w:rPr><w:szCs w:val=\"24\"/></w:rPr></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"H-1\"><w:name w:val=\"heading-x 1\"/><w:basedOn w:val=\"a-b\"/><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr></w:style>\
        <w:style w:type=\"numbering\" w:styleId=\"L\"><w:name w:val=\"L\"/></w:style>";
    let text = "<w:p><w:pPr><w:pStyle w:val=\"H-1\"/></w:pPr><w:r><w:t>a</w:t></w:r></w:p>";
    let (mut document, _) = open(&old(top, text), &Limits::default()).unwrap();
    assert_eq!(
        (document.info.title.as_deref(), document.info.author.as_deref()),
        (Some("A & B"), Some("me"))
    );
    document.info = Info::default();
    let (other, _) =
        open(&new(text, &[("fontTable", fonts), ("styles", styles)]), &Limits::default()).unwrap();
    assert_eq!(document, other);
}

#[test]
fn lists() {
    let level = |kind: &str, end: &str| {
        format!(
            "<w:lvl w:ilvl=\"0\"><w:start w:val=\"3\"/>{kind}<w:suff w:val=\"{end}\"/><w:lvlText w:val=\"%1-x)\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr></w:lvl>"
        )
    };
    for (code, name) in [("4", "lowerLetter"), ("2", "lowerRoman"), ("23", "bullet"), ("99", "99")] {
        let top = format!(
            "<w:lists><w:listDef w:listDefId=\"5\"><w:plt w:val=\"Multilevel\"/>{}</w:listDef>\
             <w:list w:ilfo=\"2\"><w:ilst w:val=\"5\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"7\"/></w:lvlOverride></w:list></w:lists>",
            level(&format!("<w:nfc w:val=\"{code}\"/>"), "Space")
        );
        let numbering = format!(
            "<w:abstractNum w:abstractNumId=\"5\">{}</w:abstractNum>\
             <w:num w:numId=\"2\"><w:abstractNumId w:val=\"5\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"7\"/></w:lvlOverride></w:num>",
            level(&format!("<w:numFmt w:val=\"{name}\"/>"), "space")
        );
        let one = "<w:p><w:pPr><w:listPr><w:ilvl w:val=\"0\"/><w:ilfo w:val=\"2\"/><wx:t wx:val=\"g-x)\"/></w:listPr></w:pPr><w:r><w:t>a</w:t></w:r></w:p>";
        let other = "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"2\"/></w:numPr></w:pPr><w:r><w:t>a</w:t></w:r></w:p>";
        let document = same(&old(&top, &one.repeat(2)), &new(&other.repeat(2), &[("numbering", &numbering)]));
        assert_eq!(document.lists.len(), 1);
    }
}

#[test]
fn tables() {
    let table = |merge: &str, flow: &str, fixed: &str, rule: &str| {
        let cell = |looks: &str| {
            format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/>{looks}</w:tcPr><w:p/></w:tc>")
        };
        let rows = [format!("<w:{merge} w:val=\"restart\"/><w:{flow}"), format!("<w:{merge}/><w:{flow}")]
            .map(|looks| {
                let row = format!("<w:trPr><w:trHeight w:val=\"500\" {rule}/><w:tblHeader/></w:trPr>");
                format!(
                    "<w:tr>{row}{}{}</w:tr>",
                    cell(&format!("{looks}/>")),
                    cell("<w:vAlign w:val=\"center\"/>")
                )
            });
        format!(
            "<w:tbl><w:tblPr><w:tblW w:w=\"4000\" w:type=\"dxa\"/><w:jc w:val=\"center\"/><w:tblLayout w:type=\"{fixed}\"/>\
             <w:tblBorders><w:insideH w:val=\"double\" w:sz=\"4\"/></w:tblBorders></w:tblPr>\
             <w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>{}</w:tbl><w:p/>",
            rows.concat()
        )
    };
    let one = table("vmerge", "textFlow w:val=\"tb-rl\"", "Fixed", "w:h-rule=\"exact\"");
    let other = table("vMerge", "textDirection w:val=\"tbRl\"", "fixed", "w:hRule=\"exact\"");
    let document = same(&old("", &one), &new(&other, &[]));
    assert!(matches!(document.sections[0].blocks[0], Block::Table(_)));
}

#[test]
fn notes_and_pages() {
    let note = "<w:p><w:r><w:footnoteRef/><w:t>n</w:t></w:r></w:p>";
    let end = "<w:p><w:r><w:endnoteRef/><w:t>e</w:t></w:r></w:p>";
    let paper = "<w:pgSz w:w=\"9000\" w:h=\"12000\"/><w:pgMar w:top=\"1000\" w:right=\"1000\" w:bottom=\"1000\" w:left=\"1000\" w:header=\"500\" w:footer=\"500\" w:gutter=\"0\"/>";
    let one = format!(
        "<wx:sect><w:p><w:r><w:t>a</w:t></w:r><w:r><w:footnote>{note}</w:footnote></w:r>\
         <w:r><w:footnote w:suppressRef=\"on\">{note}</w:footnote><w:t>*</w:t></w:r><w:r><w:endnote>{end}</w:endnote></w:r></w:p>\
         <w:sectPr><w:hdr w:type=\"odd\"><w:p><w:r><w:t>top</w:t></w:r></w:p></w:hdr><w:ftr w:type=\"first\"><w:p><w:r><w:t>foot</w:t></w:r></w:p></w:ftr>\
         <w:footnotePr><w:numFmt w:val=\"lower-roman\"/><w:numRestart w:val=\"each-page\"/></w:footnotePr><w:type w:val=\"odd-page\"/>{paper}\
         <w:pgNumType w:fmt=\"upper-letter\" w:start=\"4\"/><w:titlePg/></w:sectPr></wx:sect>"
    );
    let other = format!(
        "<w:p><w:r><w:t>a</w:t></w:r><w:r><w:footnoteReference w:id=\"1\"/></w:r>\
         <w:r><w:footnoteReference w:customMarkFollows=\"1\" w:id=\"2\"/><w:t>*</w:t></w:r><w:r><w:endnoteReference w:id=\"3\"/></w:r></w:p>\
         <w:sectPr><w:headerReference w:type=\"default\" r:id=\"header\"/><w:footerReference w:type=\"first\" r:id=\"footer\"/>\
         <w:footnotePr><w:numFmt w:val=\"lowerRoman\"/><w:numRestart w:val=\"eachPage\"/></w:footnotePr><w:type w:val=\"oddPage\"/>{paper}\
         <w:pgNumType w:fmt=\"upperLetter\" w:start=\"4\"/><w:titlePg/></w:sectPr>"
    );
    let notes =
        format!("<w:footnote w:id=\"1\">{note}</w:footnote><w:footnote w:id=\"2\">{note}</w:footnote>");
    let settings = "<w:defaultTabStop w:val=\"400\"/><w:evenAndOddHeaders/><w:footnotePr><w:footnote w:type=\"separator\"><w:p/></w:footnote></w:footnotePr>";
    let others = [
        ("header", "<w:p><w:r><w:t>top</w:t></w:r></w:p>"),
        ("footer", "<w:p><w:r><w:t>foot</w:t></w:r></w:p>"),
        ("footnotes", &notes),
        ("endnotes", &format!("<w:endnote w:id=\"3\">{end}</w:endnote>")),
        ("settings", "<w:defaultTabStop w:val=\"400\"/><w:evenAndOddHeaders/>"),
    ];
    let document = same(&old(&format!("<w:docPr>{settings}</w:docPr>"), &one), &new(&other, &others));
    assert_eq!(document.notes.len(), 3);
    assert!(document.sections[0].headers.other.is_some() && document.sections[0].footers.first.is_some());
}

#[test]
fn how_it_is_laid_out() {
    let top = "<w:docPr><w:compat><w:breakWrappedTables/><w:snapToGridInCell/><w:wrapTextWithPunct/><w:useAsianBreakRules/><w:noLeading/><w:truncateFontHeight/><w:spaceForUL w:val=\"off\"/></w:compat></w:docPr>";
    let settings = "<w:compat><w:noLeading/><w:truncateFontHeightsLikeWP6/><w:selectFldWithFirstOrLastChar/><w:growAutofit/>\
        <w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"11\"/></w:compat>";
    same(&old(top, "<w:p/>"), &new("<w:p/>", &[("settings", settings)]));
}

#[test]
fn pictures() {
    let shape = |said: &str| {
        format!(
            "<v:shape id=\"s\" style=\"width:30pt;height:20pt\"><v:imagedata {said}/></v:shape></w:pict></w:r></w:p>"
        )
    };
    let first =
        format!("<w:p><w:r><w:pict><w:binData w:name=\"wordml://01000001.png\">{LETTERS}</w:binData>");
    // The second time only its name is there.
    let source = "src=\"wordml://01000001.png\" o:title=\"t\"";
    let one = format!("{first}{}<w:p><w:r><w:pict>{}", shape(source), shape(source));
    let other = format!("<w:p><w:r><w:pict>{}", shape("r:id=\"png\"")).repeat(2);
    let document = same(&old("", &one), &new(&other, &[]));
    assert_eq!((document.pictures.len(), document.sections[0].blocks.len()), (1, 2));
    // One that is elsewhere, and an object, of which only the picture is there.
    let elsewhere = format!("<w:p><w:r><w:pict>{}", shape("src=\"file:///a.png\""));
    let (document, losses) = open(&old("", &elsewhere), &Limits::default()).unwrap();
    assert!(document.pictures.is_empty());
    assert_eq!(told(&losses), [(What::Picture, How::Dropped)]);
    let object = one.replacen("</v:shape>", "</v:shape><o:OLEObject Type=\"Embed\"/>", 1);
    let (document, losses) = open(&old("", &object), &Limits::default()).unwrap();
    assert_eq!(document.pictures.len(), 1);
    assert_eq!(told(&losses), [(What::Object, How::Approximated)]);
}

#[test]
fn a_package_in_one_file() {
    let limits = Limits::default();
    let body = "<w:p><w:r><w:t>a</w:t></w:r><w:r><w:pict><v:shape style=\"width:30pt;height:20pt\"><v:imagedata r:id=\"png\"/></v:shape></w:pict></w:r></w:p>";
    let others = [("settings", "<w:defaultTabStop w:val=\"400\"/>")];
    let mut flat = String::from(
        "\u{feff}<?xml version=\"1.0\"?><pkg:package xmlns:pkg=\"http://schemas.microsoft.com/office/2006/xmlPackage\">",
    );
    for (name, data) in parts(body, &others) {
        flat += &format!("<pkg:part pkg:name=\"/{name}\" pkg:contentType=\"x\">");
        flat += &match String::from_utf8(data) {
            Ok(text) => format!("<pkg:xmlData>{text}</pkg:xmlData>"),
            Err(_) => format!("<pkg:binaryData>\n{LETTERS}\n</pkg:binaryData>"),
        };
        flat += "</pkg:part>";
    }
    flat += "</pkg:package>";
    let zipped = new(body, &others);
    let document = same(flat.as_bytes(), &zipped);
    assert_eq!(document.pictures.len(), 1);
    let file = File::parse(flat.as_bytes(), &limits).unwrap();
    assert_eq!((file.form(), file.to_bytes()), (Form::Flat, flat.clone().into_bytes()));
    let whole = File::parse(&zipped, &limits).unwrap();
    assert_eq!(whole.form(), Form::Package);
    assert_eq!(file.names(&limits), whole.names(&limits));
    assert_eq!(file.part("WORD/media/1.png", &limits).unwrap().unwrap(), PNG);
    assert!(is_docx(flat.as_bytes()) && !is_word2003(flat.as_bytes()));
    // The same in two bytes for each letter.
    let wide: Vec<u8> = flat.encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(open(&wide, &limits).unwrap().0, document);
    // One that is cut off is read as far as it goes.
    let cut = &flat[..flat.find("a</w:t>").unwrap() + 1];
    let (document, losses) = open(cut.as_bytes(), &limits).unwrap();
    assert_eq!(document.sections[0].blocks.len(), 1);
    assert!(told(&losses).contains(&(What::Damage, How::Dropped)));
}

#[test]
fn files() {
    let limits = Limits::default();
    let data = old("", "<w:p/>");
    let file = File::parse(&data, &limits).unwrap();
    assert_eq!((file.form(), file.to_bytes()), (Form::Word2003, data.clone()));
    assert_eq!(file.names(&limits).unwrap(), ["word/document.xml"]);
    assert!(is_word2003(&data) && !is_docx(&data));
    // One of before the program was for sale, and one that does not say what its names are.
    let body = "<w:p><w:r><w:t>a</w:t></w:r></w:p>";
    let document = open(&old("", body), &limits).unwrap().0;
    let early = String::from_utf8(old("", body)).unwrap().replace("2003/wordml", "2003/2/wordml");
    let bare = format!("<w:wordDocument><w:body>{body}</w:body></w:wordDocument>");
    for other in [early, bare] {
        assert_eq!(open(other.as_bytes(), &limits).unwrap().0, document, "{other}");
    }
    // What is saved is a .docx.
    let (saved, _) = save(&open(&data, &limits).unwrap().0, &limits).unwrap();
    assert!(is_docx(&saved));
    for other in [
        "",
        "<",
        "<html/>",
        "<wordDocument/>",
        "text",
        "<w:wordDocument xmlns:w=\"x\"><w:body/></w:wordDocument>",
    ] {
        assert!(!is_word2003(other.as_bytes()) && !is_docx(other.as_bytes()), "{other}");
        assert_eq!(open(other.as_bytes(), &limits).unwrap_err(), Error::NotThisFormat, "{other}");
    }
    // One without a text.
    let without = String::from_utf8(data).unwrap().replace("<w:body><w:p/></w:body>", "");
    assert_eq!(open(without.as_bytes(), &limits).unwrap_err(), Error::NotThisFormat);
}

#[test]
fn damaged_and_hostile_files_do_no_harm() {
    let limits = Limits::default();
    let note = "<w:p><w:r><w:footnote><w:p><w:r><w:t>n</w:t></w:r></w:p></w:footnote></w:r></w:p>";
    let whole = old(
        "<w:docPr><w:compat/></w:docPr>",
        &format!("{note}<w:sectPr><w:hdr w:type=\"odd\">{note}</w:hdr></w:sectPr>"),
    );
    let start = whole.windows(8).position(|bytes| bytes == b"<w:docPr").unwrap();
    for at in start..whole.len() {
        for byte in *b"<>\"/ a\0" {
            let mut other = whole.clone();
            other[at] = byte;
            let _ = open(&other, &limits);
        }
        let _ = open(&whole[..at], &limits);
    }
    let limits = Limits { memory: 10 << 20, work: 10_000_000, depth: 50 };
    for data in [
        old("", &"<w:p/>".repeat(1_000_000)),
        old(&format!("<w:docPr><w:compat>{}</w:compat></w:docPr>", "<w:a/>".repeat(1_000_000)), "<w:p/>"),
        old(
            "",
            &format!(
                "<w:p><w:r><w:pict><w:binData w:name=\"a\">{}</w:binData></w:pict></w:r></w:p>",
                "AAAA".repeat(5_000_000)
            ),
        ),
    ] {
        assert!(matches!(open(&data, &limits), Err(Error::Limit(_))), "{}", data.len());
    }
    // What stands too deep is passed by.
    for deep in ["<w:p><w:r><w:footnote>", "<w:sectPr><w:hdr w:type=\"odd\">", "<w:p><w:r><w:pict>"] {
        let result = open(&old("", &deep.repeat(100_000)), &limits);
        assert!(matches!(result, Ok(_) | Err(Error::Limit(_))), "{deep}");
    }
}
