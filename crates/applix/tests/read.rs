//! What a document has of a file, from files made here.

mod made;

use docmeleon_applix::{File, is_applix, open};
use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_text::{
    Alignment, Block, Bookmark, BorderKind, Break, Capitals, Document, FieldKind, Inline, InlineKind,
    LineSpacing, Lines, NoteKind, NumberKind, Paragraph, Position, SectionStart, Sides, StyleId, TabKind,
    TabLeader, Underline, VerticalAlign,
};

use made::{Made, SECTION};

fn read(made: &Made) -> (Document, Losses) {
    open(&made.file(), &Limits::default()).expect("a file")
}

/// The document of a file of which nothing is lost.
fn whole(made: &Made) -> Document {
    let (document, losses) = read(made);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn lost(losses: &Losses) -> Vec<(What, How)> {
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

fn mils(count: i64) -> Length {
    Length::new(count, Unit::per_inch(1000))
}

fn paragraph(block: &Block) -> &Paragraph {
    let Block::Paragraph(paragraph) = block else { panic!("a table") };
    paragraph
}

/// The first paragraph of a text of one section, of which nothing is lost.
fn first(flow: &str) -> Paragraph {
    paragraph(&whole(&Made::flow(flow)).sections[0].blocks[0]).clone()
}

/// What is in a paragraph, as text: what is no letter stands between brackets.
fn shown(inlines: &[Inline]) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "[tab]".into(),
        InlineKind::LineBreak => "[line]".into(),
        InlineKind::Break(Break::Page) => "[page]".into(),
        InlineKind::Break(Break::Column) => "[column]".into(),
        InlineKind::Note(id) => format!("[note {}]", id.0),
        InlineKind::NoteNumber => "[number]".into(),
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("[{name}"),
        InlineKind::Bookmark(Bookmark::End(_)) => "]".into(),
        InlineKind::Field(field) => {
            let kind = match &field.kind {
                FieldKind::PageNumber => "page".into(),
                FieldKind::PageCount => "pages".into(),
                FieldKind::Link(to) => format!("to {to}"),
                FieldKind::Word(word) => word.clone(),
                kind => format!("{kind:?}"),
            };
            format!("[{kind}: {}]", shown(&field.result))
        }
        kind => format!("[{kind:?}]"),
    };
    inlines.iter().map(one).collect()
}

fn text(blocks: &[Block]) -> String {
    let all = blocks.iter().map(|block| match block {
        Block::Paragraph(paragraph) => shown(&paragraph.inlines),
        Block::Table(table) => {
            let rows = table.rows.iter().map(|row| {
                let cells: Vec<_> = row.cells.iter().map(|cell| text(&cell.blocks)).collect();
                cells.join("|")
            });
            format!("{{{}}}", rows.collect::<Vec<_>>().join("/"))
        }
    });
    all.collect::<Vec<_>>().join("¶")
}

#[test]
fn which_files() {
    let data = Made::default().file();
    assert!(is_applix(&data));
    let file = File::parse(&data).unwrap();
    assert_eq!((file.version(), file.to_bytes()), (Some(430), data.clone()));
    assert_eq!(file.clone().into_owned(), file);
    assert_eq!(File::parse(b"*BEGIN GRAPHICS VERSION=430").unwrap_err(), Error::NotThisFormat);
    assert_eq!(text(&whole(&Made::default()).sections[0].blocks), "");
    // Without its end it is damaged.
    let (document, losses) = open(&data[..data.len() - 30], &Limits::default()).unwrap();
    assert_eq!((document.sections.len(), lost(&losses)), (1, vec![(What::Damage, How::Dropped)]));
    assert_eq!(open(b"*BEGIN WORDS VERSION=", &Limits::default()).unwrap().0.sections.len(), 1);
}

#[test]
fn letters() {
    let flow = "<T \"Caf^oj ^)!+ \\\"a\\\" \">\n<T \"b^ajc\\nd\" bold italic size:18 position:3>\n\
                <T \"e\" face:\"Symbol\" >\n<T \"f\"color:\"Red\"double-underline caps>\n<P \"Normal\" size:20>";
    let paragraph = first(flow);
    assert_eq!(shown(&paragraph.inlines), "Café か \"a\" b[tab]c[line]d\u{f065}f");
    let props: Vec<_> = paragraph.inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!((props[0].is_empty(), props.len()), (true, 8));
    assert_eq!(
        (props[1].bold, props[1].italic, props[1].size),
        (Some(true), Some(true), Some(Length::points(18)))
    );
    assert_eq!(props[1].position, Some(Position::Raised(Length::points(3))));
    assert_eq!(props[6].font.as_deref(), Some("Symbol"));
    assert_eq!(props[7].color, Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))));
    assert_eq!((props[7].underline, props[7].capitals), (Some(Underline::Double), Some(Capitals::All)));
    assert_eq!(paragraph.mark.size, Some(Length::points(20)));
}

#[test]
fn letters_that_are_lost() {
    let (document, losses) =
        read(&Made::flow("<T \"a^abb^ ! c\" >\n<T \"d\" color:\"none\" Changes:Added>\n<P \"Normal\">"));
    assert_eq!(text(&document.sections[0].blocks), "ab\u{fffd}cd");
    let expected = [
        (What::Character, How::Dropped),
        (What::CharacterFormat, How::Approximated),
        (What::Revision, How::Dropped),
    ];
    assert_eq!(lost(&losses), expected);
}

#[test]
fn paragraphs() {
    let flow = "<T \"a\">\n<P \"Normal\" justifyFull firstIndent:250 leftIndent:750 rightIndent:125 preParaSpacing:70 \
                postParaSpacing:100 lineSpacing:100 keepWith block pageBreak localTabs rT:4000:\"^lh\" lT:500 \
                dT:2000:\".\":\"-\" cT:3000:\"\" tB:27:1:\"Red\" bB:9:0:\"\" horizontalMargin:50 verticalMargin:20 \
                shading:18:\"\":\"\":\"\" >";
    let props = first(flow).props;
    assert_eq!(
        (props.left, props.first_line, props.right),
        (Some(mils(750)), Some(mils(-500)), Some(mils(125)))
    );
    assert_eq!((props.above, props.below), (Some(mils(70)), Some(mils(100))));
    assert_eq!(props.alignment, Some(Alignment::Justify));
    // Twelve points are 167 thousandths, and the line is a fifth higher.
    assert_eq!(props.line_spacing, Some(LineSpacing::Multiple(Lines::new(150, 100))));
    assert_eq!(
        (props.keep_with_next, props.keep_together, props.page_break_before),
        (Some(true), Some(true), Some(true))
    );
    let tabs: Vec<_> = props.tabs.unwrap().iter().map(|tab| (tab.position, tab.kind, tab.leader)).collect();
    let expected = [
        (mils(500), TabKind::Left, TabLeader::None),
        (mils(2000), TabKind::Decimal, TabLeader::Hyphens),
        (mils(3000), TabKind::Center, TabLeader::None),
        (mils(4000), TabKind::Right, TabLeader::MiddleDots),
    ];
    assert_eq!(tabs, expected);
    let borders = props.borders.unwrap();
    let sides = borders.sides.map(|side| side.map(|line| (line.kind, line.width, line.color)));
    let red = Color::Rgb(Rgb::from_bytes([255, 0, 0]));
    assert_eq!(sides.top, Some((BorderKind::Double, mils(27), red)));
    assert_eq!((sides.bottom, sides.left), (Some((BorderKind::Single, mils(9), Color::Auto)), None));
    assert_eq!((borders.room.left, borders.room.bottom), (mils(50), mils(20)));
}

#[test]
fn frames_and_shades_are_told() {
    let flow = "<T \"a\">\n<P \"Normal\" xpos:100 width:500 >\n<T \"b\">\n<P \"Normal\" shading:3:\"Red\":\"Blue\":\"\">";
    let (document, losses) = read(&Made::flow(flow));
    assert_eq!(lost(&losses), [(What::ParagraphFormat, How::Approximated)]);
    let blue = Color::Rgb(Rgb::from_bytes([0, 0, 255]));
    assert_eq!(paragraph(&document.sections[0].blocks[1]).props.background, Some(blue));
}

#[test]
fn styles() {
    let made = Made {
        // One can stand before the one that it comes from.
        styles: "<style \"Small\" parent \"Head\" size:9 no-bold level:2>\n\
                 <style \"Head\" nextStyle \"Normal\" parent \"Normal\" bold size:18 color:\"Dark\" indentToLevel>\n\
                 <style \"Round\" parent \"Round\">\n<color \"Dark\":255:128:0:128>"
            .into(),
        ..Made::flow("<T \"a\">\n<P \"Small\">\n<T \"b\" size:18>\n<P \"Head\" level:1>\n<T \"c\">\n<P \"none\">")
    };
    let document = whole(&made);
    let names: Vec<_> =
        document.styles.iter().map(|style| (style.name.as_str(), style.based_on, style.next)).collect();
    let id = |at| Some(StyleId(at));
    assert_eq!(
        names,
        [("Normal", None, None), ("Small", id(2), None), ("Head", id(0), id(0)), ("Round", None, None)]
    );
    assert_eq!(document.default_chars.font.as_deref(), Some("Times"));
    assert!(document.styles[0].chars.is_empty());
    let [small, head] = [1, 2].map(|at| &document.styles[at]);
    assert_eq!((head.chars.bold, head.chars.size), (Some(true), Some(Length::points(18))));
    assert_eq!(head.chars.color, Some(Color::Rgb(Rgb::from_bytes([0, 63, 127]))));
    assert_eq!((small.chars.bold, small.chars.color), (Some(false), None));
    // Each level is half an inch further.
    assert_eq!((head.paras.left, small.paras.left), (None, Some(mils(1000))));
    let blocks = &document.sections[0].blocks;
    assert_eq!([0, 1, 2].map(|at| paragraph(&blocks[at]).style), [id(1), id(2), None]);
    assert_eq!(paragraph(&blocks[1]).props.left, Some(mils(500)));
    // What the style says too is not said again.
    assert!(paragraph(&blocks[1]).inlines[0].props.is_empty());
}

#[test]
fn fields() {
    let field = |method: &str, value: &str| {
        let method = method.replace('"', "\\\"");
        format!("<S_F>\n<T \"{method}\">\n<FV>\n{value}<E_F>\n")
    };
    let value = "<T \"x\" bold>\n";
    let flow = [
        field("page_number", value),
        field("page_count -readEval", value),
        field("date 1 -printEval", value),
        field("date 1", value),
        field("glossary \"bullet\"", "<T \"*^aj\">\n"),
        field("-", ""),
        field("index \"one:two\"", ""),
        field("hyper_target \"here\"", ""),
        field("hyper_target \"here\"", ""),
        "<marker \"there\">\n".into(),
        field("macro wp_hyperlink@ -pass \"here\" -text \"x\"", value),
        field("macro wp_hyperlink@ -pass \"\" -pass \"http://example.org/a\" -text \"x\"", value),
        "<P \"Normal\">".into(),
    ];
    let paragraph = first(&flow.concat());
    let expected = "[page: x][pages: x][DATE \\@ \"MMM d, yyyy\": x]x*[tab]\u{ad}[XE \"one:two\": ][here][there]\
                    [to #here: x][to http://example.org/a: x]";
    assert_eq!(shown(&paragraph.inlines), expected);
    assert_eq!(paragraph.inlines[0].props.bold, Some(true));
}

#[test]
fn fields_in_fields() {
    // What the method of the first says comes from another one, and what was worked out last is no text.
    let flow = "<T \"a \">\n<S_F outDated\n<start_eval_value>\n<T \"old\">\n<end_eval_value>\n>\n\
                <T \"macro wp_hyperlink@ -pass \\\"\">\n<S_F>\n<T \"var_string\">\n<FV>\n<T \"there\">\n<E_F>\n<T \"\\\"\">\n\
                <FV>\n<T \"b\">\n<S_F>\n<T \"glossary\">\n<FV>\n<T \"c\">\n<E_F>\n<P \"Normal\">\n<T \"d\">\n<E_F>\n\
                <T \"e\">\n<marker \"there\">\n<P \"Normal\">";
    let document = whole(&Made::flow(flow));
    // A link that goes over the end of a paragraph is one in both.
    assert_eq!(text(&document.sections[0].blocks), "a [to #there: bc]¶[to #there: d]e[there]");
}

#[test]
fn fields_that_are_told() {
    let flow = "<S_F>\n<T \"series \\\"heading\\\"\">\n<FV>\n<T \"1.\">\n<E_F>\n\
                <S_F>\n<T \"macro wp_help_hyperlink@ -pass \\\"elsewhere\\\"\">\n<FV>\n<T \"a\">\n<E_F>\n<P \"Normal\">";
    let (document, losses) = read(&Made::flow(flow));
    assert_eq!(text(&document.sections[0].blocks), "1.a");
    assert_eq!(lost(&losses), [(What::Field, How::Replaced)]);
}

#[test]
fn notes() {
    let made = Made {
        styles: "<series \"Footnote$\" 0>\n<series \"FootnoteEndDoc$\" 4>".into(),
        rest: "<start_footnote \"1\">\n<S_F>\n<T \"footnote_body\">\n<FV>\n<T \"1\" position:3>\n<E_F>\n<T \" one\">\n\
               <P \"Normal\">\n<end_footnote>\n<start_footnote \"2\">\n<T \"two\">\n<P \"Normal\">\n<end_footnote>"
            .into(),
        ..Made::flow(
            "<T \"a\">\n<S_F botPage footnote \"1\">\n<T \"footnote\">\n<FV>\n<T \"1\" position:3>\n<E_F>\n\
             <S_F endDoc footnote \"2\">\n<T \"footnote -text \\\"*\\\"\">\n<FV>\n<T \"*\">\n<E_F>\n<P \"Normal\">",
        )
    };
    let document = whole(&made);
    let blocks = &document.sections[0].blocks;
    assert_eq!(text(blocks), "a[note 0][note 1]");
    assert_eq!(paragraph(&blocks[0]).inlines[1].props.position, Some(Position::Raised(Length::points(3))));
    let notes: Vec<_> =
        document.notes.iter().map(|note| (note.kind, note.mark.as_deref(), text(&note.blocks))).collect();
    let expected =
        [(NoteKind::Footnote, None, "[number] one".into()), (NoteKind::Endnote, Some("*"), "two".to_owned())];
    assert_eq!(notes, expected);
    assert_eq!(
        (document.footnotes.kind, document.endnotes.kind),
        (NumberKind::Decimal, NumberKind::LowerRoman)
    );
}

#[test]
fn tables() {
    let flow = "<T \"a\">\n<P \"Normal\">\n<RS leftIndent:1240 heading height:300>\n<T \"b\">\n<P \"Normal\">\n<T \"c\">\n\
                <P \"Normal\">\n<CE width:1500 lm:100 rm:50 tB:27:0:\"\" center>\n<T \"d\">\n<P \"Normal\">\n\
                <CE width:2500 lm:100 rm:50 last>\n<RS justifyCenter>\n<P \"Normal\">\n<CE width:4000 last>\n<T \"e\">\n\
                <P \"Normal\">";
    let document = whole(&Made::flow(flow));
    let blocks = &document.sections[0].blocks;
    assert_eq!(text(blocks), "a¶{b¶c|d/}¶e");
    let Block::Table(table) = &blocks[1] else { panic!("no table") };
    let row = &table.rows[0];
    assert_eq!((row.left, row.heading, table.rows[1].heading), (mils(1240), true, false));
    assert_eq!(table.rows[1].alignment, Alignment::Center);
    assert_eq!(row.padding, Sides { left: mils(100), right: mils(50), ..Sides::default() });
    assert_eq!((row.cells[0].width, row.cells[1].width), (mils(1500), mils(2500)));
    assert_eq!(row.cells[0].align, VerticalAlign::Middle);
    assert_eq!(row.cells[0].borders.top.map(|line| line.width), Some(mils(27)));
    assert_eq!(row.cells[1].borders.top, None);
}

#[test]
fn sections() {
    let band = |name: &str, text: &str| {
        format!("<start_hdrftr \"{name}\">\n<T \"{text}\">\n<P \"Normal\">\n<end_hdrftr>\n")
    };
    let made = Made {
        globals: "levelIndent:0 facingPages headerMargin:400 footerMargin:300".into(),
        styles: "<S_G \"foot\">\n<T \"g\">\n<P \"Normal\">\n<E_G>".into(),
        flow: "<T \"a\">\n<P \"Normal\">\n<section pageWidth:8500 pageHeight:11000 leftMargin:1000 rightMargin:750 \
               topMargin:1250 bottomMargin:500 bindingMargin:250 oddHeader:Normal \"_AX_HF_1\" \
               firstHeader:None evenHeader:Normal \"_AX_HF_2\" oddFooter:UseGlossary \"foot\" pageNumFmt:4 pageNumCtl:1 \
               pageNumVal:7>\n\
               <T \"b\">\n<P \"Normal\">\n<section odd_page landscape pageWidth:8500 pageHeight:11000 columns:2 \
               gutterWidth:250 oddHeader:Inherit oddFooter:None>"
            .into(),
        rest: band("_AX_HF_1", "one") + &band("_AX_HF_2", "two"),
        ..Made::default()
    };
    let document = whole(&made);
    let [one, two] = &document.sections[..] else { panic!("{}", document.sections.len()) };
    assert_eq!((text(&one.blocks), text(&two.blocks)), ("a".into(), "b".into()));
    assert_eq!((one.start, two.start), (SectionStart::Page, SectionStart::OddPage));
    assert_eq!((one.page.width, one.page.height), (mils(8500), mils(11_000)));
    assert_eq!((two.page.width, two.page.height), (mils(11_000), mils(8500)));
    let margins = Sides { top: mils(1250), right: mils(750), bottom: mils(500), left: mils(1000) };
    assert_eq!((one.page.margins, one.page.gutter), (margins, mils(250)));
    assert_eq!((one.page.header, one.page.footer), (mils(400), mils(300)));
    assert_eq!((one.first_page, one.page_numbers, two.first_page), (Some(7), NumberKind::LowerRoman, None));
    assert_eq!((two.columns.count, two.columns.gap), (2, mils(250)));
    assert!(document.mirrored_margins && document.even_pages_differ);
    assert_eq!((one.first_page_differs, two.first_page_differs), (true, false));
    let shown = |band: &Option<Vec<Block>>| band.as_deref().map(text);
    let headers = &one.headers;
    assert_eq!(
        [&headers.other, &headers.first, &headers.even].map(shown),
        [Some("one".into()), None, Some("two".into())]
    );
    assert_eq!([&one.footers.other, &one.footers.even].map(shown), [Some("g".into()), Some("g".into())]);
    assert_eq!([&two.headers.other, &two.footers.other].map(shown), [None, Some(String::new())]);
}

#[test]
fn help() {
    let made = Made {
        styles: format!("<S_G \"helpGlossary@\" live>\n<T \"a\">\n<P \"Normal\">\n{SECTION}\n<E_G>"),
        ..Made::flow("<P \"Normal\">")
    };
    assert_eq!(text(&whole(&made).sections[0].blocks), "a");
    // What is in a glossary is no text of a document that has its own.
    assert_eq!(
        text(&whole(&Made { flow: "<T \"b\">\n<P \"Normal\">".into(), ..made }).sections[0].blocks),
        "b"
    );
}

#[test]
fn facts() {
    let made = Made {
        variables: "<V \"title@\" \"A title\">\n<V \"CreationUser$\" \"somebody\">\n<V \"Language@\" 3>\n<V \"x\" <1 2>>".into(),
        ..Made::default()
    };
    let document = whole(&made);
    assert_eq!(
        (document.info.title.as_deref(), document.info.author.as_deref()),
        (Some("A title"), Some("somebody"))
    );
    assert_eq!(document.default_chars.language.as_deref(), Some("fr-FR"));
}

#[test]
fn what_is_left_out() {
    let made = Made {
        rest: "<object \"one\" docType:201 appType:2>\n<start_data Applix>\n<T \"no text\">\n<end_data>"
            .into(),
        ..Made::flow("<picture \"one\" appId:2 width:0 height:0>\n<equation \"a\">\n<P \"Normal\">")
    };
    let (document, losses) = read(&made);
    assert_eq!(text(&document.sections[0].blocks), "");
    assert_eq!(lost(&losses), [(What::Picture, How::Dropped), (What::Object, How::Dropped)]);
}
