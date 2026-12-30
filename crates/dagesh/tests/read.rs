//! What is read of files that are made here.

use docmeleon_core::{Color, Error, Length, Limits, Losses, Rgb, What};
use docmeleon_dagesh::{File, is_dagesh, open};
use docmeleon_text::{
    Alignment, Block, Bookmark, Break, CharProps, Document, FieldKind, InlineKind, LineSpacing, NumberKind,
    ParaProps, Paragraph, PictureKind, Position, RowHeight, SectionStart, Strike, StyleKind, TabKind, Table,
    Underline,
};

mod made;

use made::{START, STYLES, bitmap, bytes, file, metafile, packed, picture, whole};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which nothing may be lost.
fn all(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// What is lost of a file with this text, and how often.
fn lost(text: &str) -> Vec<(What, u32)> {
    read(&file(text)).1.iter().map(|loss| (loss.what, loss.count)).collect()
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn table(block: &Block) -> &Table {
    match block {
        Block::Table(table) => table,
        Block::Paragraph(_) => panic!("a paragraph"),
    }
}

/// The text of a paragraph, with signs for what is no text.
fn text(paragraph: &Paragraph) -> String {
    let one = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Break(Break::Page) => "=".into(),
        InlineKind::Break(Break::Column) => "-".into(),
        InlineKind::Field(field) => {
            let inside = field.result.iter().map(|inline| match &inline.kind {
                InlineKind::Text(text) => text.clone(),
                _ => "?".into(),
            });
            format!("[{}]", inside.collect::<String>())
        }
        _ => "?".into(),
    };
    paragraph.inlines.iter().map(|inline| one(&inline.kind)).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    blocks.iter().map(|block| text(of(block))).collect()
}

fn body(document: &Document) -> Vec<String> {
    texts(&document.sections[0].blocks)
}

/// How the letters of each piece of the first paragraph look, with what the styles say.
fn chars(document: &Document) -> Vec<CharProps> {
    let paragraph = of(&document.sections[0].blocks[0]);
    paragraph
        .inlines
        .iter()
        .map(|inline| document.chars_at(&inline.props, inline.style, paragraph.style))
        .collect()
}

/// How the paragraphs of the first section stand, with what their styles say.
fn stands(document: &Document) -> Vec<ParaProps> {
    let own = |paragraph: &Paragraph| document.paras_at(&paragraph.props, paragraph.style);
    document.sections[0].blocks.iter().map(|block| own(of(block))).collect()
}

fn points(n: i64) -> Option<Length> {
    Some(Length::points(n))
}

#[test]
fn a_letter() {
    let data = file("<P><M NormalPar>Dear \r\nAnn,</P>\r\n<P></P>\r\n<P>one\ttwo<NL>three</P>\r\n");
    assert!(is_dagesh(&data));
    let document = all(&data);
    assert_eq!(body(&document), ["Dear Ann,", "", "one|two/three"]);
    let page = document.sections[0].page;
    let sides = [page.width, page.height, page.margins.left, page.margins.right, page.margins.top];
    assert_eq!(sides, [612, 720, 90, 72, 72].map(Length::points));
    assert_eq!([page.margins.bottom, page.header, page.footer], [54, 36, 30].map(Length::points));
    assert_eq!(document.default_tab, points(36));
    let look = &chars(&document)[0];
    assert_eq!((look.font.as_deref(), look.language.as_deref()), (Some("Arial"), Some("en-US")));
    assert_eq!(File::parse(&data).unwrap().into_owned().to_bytes(), data);
}

#[test]
fn others() {
    assert_eq!(File::parse(b"<VER Another for Windows>"), Err(Error::NotThisFormat));
    assert_eq!(File::parse(b"Accent for Windows"), Err(Error::NotThisFormat));
    let kept = |how: &str| {
        let data = [START.as_bytes(), how.as_bytes(), b"<P>x</P>"].concat();
        open(&data, &Limits::default()).map(|(document, _)| body(&document))
    };
    // A sheet with styles, one that is kept in a way that was never seen, and the first version.
    assert_eq!(kept("<FILEFORMAT 4 3>"), Err(Error::NoText));
    assert_eq!(kept("<FILEFORMAT 1 4>"), Err(Error::UnsupportedVersion));
    assert_eq!(kept("<FILEFORMAT 0>").unwrap(), ["x"]);
}

#[test]
fn packed_files() {
    let plain = file(&"<P>All that is said twice is said twice.</P>\r\n".repeat(900));
    let small = packed(&plain);
    assert!(small.len() < plain.len() / 5);
    let document = all(&small);
    assert_eq!(document, all(&plain));
    assert_eq!(body(&document).len(), 900);
    let (_, losses) = read(&small[..small.len() - 2]);
    assert_eq!(losses.count(What::Damage), 1);
}

#[test]
fn line_ends_without_a_space() {
    let document = all(&file("<P>one\r\ntwo<B>\r\nthree</B>, a\t\r\nb</P>"));
    assert_eq!(body(&document), ["one twothree, a|b"]);
}

#[test]
fn looks() {
    let document = all(&file(
        "<P><M NormalPar><B>a</B><I>b</I><U>c</U><S>d</S><H>e</H><SZ 10.5>f<FT 4><LANG 0x85183d00>д\
         <COLORF DKRED><COLORB YELLOW>ж<POS 3>з<POS 0><COLORF DEFAULT><COLORB DEFAULT>и</P>",
    ));
    let looks = chars(&document);
    let is = |of: fn(&CharProps) -> bool| looks.iter().map(|look| u8::from(of(look))).collect::<Vec<_>>();
    assert_eq!(is(|look| look.bold == Some(true)), [1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(is(|look| look.italic == Some(true)), [0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(is(|look| look.underline == Some(Underline::Single)), [0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(is(|look| look.strike == Some(Strike::Single)), [0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    assert_eq!(is(|look| look.hidden == Some(true)), [0, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
    assert_eq!(looks[5].size, Some(Length::twips(210)));
    assert_eq!(looks[6].language.as_deref(), Some("ru-RU"));
    assert_eq!(looks[7].color, Some(Color::Rgb(Rgb::from_bytes([128, 0, 0]))));
    assert_eq!(looks[7].background, Some(Color::Rgb(Rgb::from_bytes([255, 255, 0]))));
    assert_eq!(looks[8].position, Some(Position::Raised(Length::points(3))));
    // At the end it is as in the style again, but for the font, the size and the language.
    let last = &of(&document.sections[0].blocks[0]).inlines[9].props;
    assert_eq!((last.color, last.background, last.position), (None, None, None));
    assert_eq!(last.size, Some(Length::twips(210)));
    assert_eq!(body(&document), ["abcdefджзи"]);
}

#[test]
fn what_is_said_holds_until_something_else_is_said() {
    let document = all(&file(
        "<P><M NormalPar><AC><SPB 6><B><SZ 20>one</P><P>two</P><P><AN AS><SPB NONE 0><B X /B>three\
         <SZ NONE 12></P><P>four</P>",
    ));
    let stands = stands(&document);
    let sides: Vec<_> = stands.iter().map(|stand| stand.alignment).collect();
    assert_eq!(sides, [Alignment::Center, Alignment::Center, Alignment::Left, Alignment::Left].map(Some));
    let above: Vec<_> = stands.iter().map(|stand| stand.above.unwrap_or_default()).collect();
    assert_eq!(above, [6, 6, 0, 0].map(Length::points));
    let look = |at: usize| {
        let paragraph = of(&document.sections[0].blocks[at]);
        let look = document.chars_at(&paragraph.inlines[0].props, None, paragraph.style);
        (look.bold.unwrap_or_default(), look.size)
    };
    assert_eq!([look(1), look(2)], [(true, points(20)), (false, points(20))]);
    assert_eq!(look(3), (false, points(12)));
    assert!(of(&document.sections[0].blocks[3]).props.is_empty());
}

#[test]
fn styles() {
    let styles = format!(
        "{STYLES}<DMP Heading1><RP><M NormalPar><SZ 20><B><SPA 6></DM><DMC Key><FT 3><U></DM>\
         <DMP Next><P><M Heading1></B></DM>"
    );
    let document = all(&whole(&styles, "<SECT><P><M Heading1><M Key>q<M _NOC>x</P><P><M Next>y</P></SECT>"));
    let names: Vec<_> = document.styles.iter().map(|style| &style.name[..]).collect();
    assert_eq!(names, ["NormalPar", "NormalChar", "Heading1", "Key", "Next"]);
    let heading = &document.styles[2];
    assert_eq!((heading.chars.bold, heading.chars.size), (Some(true), points(20)));
    // The start of a line is at the right now, although only the style below says that the lines stand at the start.
    assert_eq!(heading.paras.alignment, Some(Alignment::Right));
    assert_eq!((heading.paras.outline_level, heading.paras.right_to_left), (Some(1), Some(true)));
    assert_eq!(document.styles[3].kind, StyleKind::Character);
    assert_eq!(document.styles[4].chars, CharProps { bold: Some(false), ..CharProps::default() });
    let first = of(&document.sections[0].blocks[0]);
    assert_eq!(first.inlines[0].style.map(|id| id.0), Some(3));
    assert_eq!(text(first), "\u{f071}x");
    assert!(first.inlines.iter().all(|inline| inline.props.is_empty()));
    assert!(first.props.is_empty());
}

#[test]
fn styles_that_are_not_in_the_file() {
    let document = all(&file("<P><M H1>a</P><P><M Quotation>b</P>"));
    let paragraph = of(&document.sections[0].blocks[0]);
    let look = document.chars_at(&paragraph.inlines[0].props, None, paragraph.style);
    assert_eq!((look.bold, look.size, look.font.as_deref()), (Some(true), points(24), Some("Arial")));
    let stands = stands(&document);
    assert_eq!((stands[0].above, stands[1].above), (points(12), points(12)));
    assert_eq!(stands[1].left.map(|left| left.in_units(docmeleon_core::Unit::per_inch(254))), Some(100));
    let (document, losses) = read(&file("<P><M Whatever><SZ 9><SZ NONE 30>a</P>"));
    assert_eq!(losses.count(What::Style), 1);
    // What a tag says that the style says.
    assert_eq!(chars(&document)[0].size, points(30));
}

#[test]
fn from_right_to_left() {
    let document = all(&file(
        "<RP><M NormalPar><FT 2><LANG 0x4f1b4a00><IR 1><TB0><TBR 2><TBL 5>שלום )טוב(\t1995</P>\
         <P><R>72\\~א\\~5991<DIRA></P><P><L>02 - 79<DIRA></P><LP><FT 1><LANG 0xae160304>(a)</P>",
    ));
    let texts = body(&document);
    assert_eq!(texts[0], "שלום (טוב)|1995");
    assert_eq!(texts[1], "27\u{a0}א\u{a0}1995");
    assert_eq!(texts[2], "\u{202a}02 - 79\u{202c}");
    assert_eq!(texts[3], "(a)");
    let stands = stands(&document);
    assert_eq!((stands[0].alignment, stands[0].right_to_left), (Some(Alignment::Right), Some(true)));
    assert_eq!((stands[0].right, stands[0].left.unwrap_or_default()), (points(72), Length::ZERO));
    let kinds: Vec<_> = stands[0].tabs.iter().flatten().map(|tab| tab.kind).collect();
    assert_eq!(kinds, [TabKind::Left, TabKind::Right]);
    assert_eq!(stands[3].alignment.unwrap_or_default(), Alignment::Left);
    assert_eq!(chars(&document)[0].language.as_deref(), Some("he-IL"));
}

#[test]
fn paragraphs() {
    let document = all(&file(
        "<P><M NormalPar><AJ><IL 0.5><IFL -0.25><DPL 14><SPA 3><BORD 2 1.5 1 BLUE><TB0><TBD 2><TBC 1>a</P>\
         <P><ALS><BORD 0 ><TBX><AN AS><IL NONE 0><IFL NONE 0>b</P><P><DPL 14>",
    ));
    let first = &stands(&document)[0];
    assert_eq!(
        (first.alignment, first.left, first.first_line),
        (Some(Alignment::Justify), points(36), points(-18))
    );
    assert_eq!(first.line_spacing, Some(LineSpacing::Exactly(Length::points(14))));
    let bottom = first.borders.and_then(|borders| borders.sides.bottom).unwrap();
    assert_eq!((bottom.width, bottom.color), (Length::twips(30), Color::Rgb(Rgb::from_bytes([0, 0, 255]))));
    let tabs = first.tabs.as_ref().unwrap();
    assert_eq!(
        [tabs[0], tabs[1]].map(|tab| (tab.position, tab.kind)),
        [(Length::points(72), TabKind::Center), (Length::points(144), TabKind::Decimal)]
    );
    let second = of(&document.sections[0].blocks[1]);
    assert_eq!(second.props, ParaProps { below: points(3), ..ParaProps::default() });
}

#[test]
fn pages_and_sections() {
    let document = all(&whole(
        STYLES,
        "<SECT><SXBCONT><HDROFF><FTROFF><FTR F><P>first</P></FTR F><FTR A><P>page <FLD PGNO 1></P></FTR A>\
         <P>one</P></SECT><SECT><SXCOLS 2><SXCOLW 1 3><SXCOLG 1 0.25><SXCOLW 2 3><SXLINEBETCOL 1 0 0.75>\
         <P>two<CB>three<PB></P></SECT><SECT><SXCOLS 2><SXCOLW 1 2><SXCOLW 2 4><SXBPAGE><SXPAW 11><SXTM 90>\
         <HDROFF><FTROFF><P>four</P></SECT>",
    ));
    let [one, two, three] = &document.sections[..] else { panic!() };
    let starts = [one.start, two.start, three.start];
    assert_eq!(starts, [SectionStart::Continuous, SectionStart::Continuous, SectionStart::Page]);
    assert_eq!(texts(one.footers.first.as_ref().unwrap()), ["first"]);
    assert_eq!(texts(one.footers.other.as_ref().unwrap()), ["page [1]"]);
    assert!(one.first_page_differs && one.headers.other.is_none());
    // The second has the footers of the first.
    assert_eq!(two.footers, docmeleon_text::Bands::default());
    assert_eq!((two.columns.count, two.columns.gap, two.columns.line), (2, Length::points(18), true));
    assert!(two.columns.uneven.is_empty());
    assert_eq!(texts(&two.blocks), ["two-three="]);
    assert_eq!(three.columns.uneven.len(), 2);
    assert_eq!((three.page.width, three.page.margins.top), (Length::points(792), Length::points(90)));
    // And the third has none.
    assert_eq!(texts(three.footers.other.as_ref().unwrap()), [""]);
    assert!(!three.first_page_differs);
}

#[test]
fn even_pages() {
    let document = all(&whole(
        STYLES,
        "<SECT><HDR E><P>even</P></HDR E><HDR O><P>odd</P></HDR O><FTR A><P>all</P></FTR A><P>x</P></SECT>",
    ));
    let section = &document.sections[0];
    assert!(document.even_pages_differ);
    assert_eq!(texts(section.headers.even.as_ref().unwrap()), ["even"]);
    assert_eq!(texts(section.headers.other.as_ref().unwrap()), ["odd"]);
    assert_eq!(section.footers.even, section.footers.other);
}

#[test]
fn tables() {
    let row = "<ROW><ROWHGHT 20 20><CLMARG 2 3 0.25 0.5><CLCOLOR BLACK 50><CLBRDR 15 1 1 RED><CELLW 2><CELLW 1>\
        <CELL><P>a</P><P>b</P></CELL><CELL><P>c</P></CELL></ROW>";
    let tables = format!("<P><M NormalPar></P><T><IL 1>{row}</T><P><IL 0></P><RT>{row}</T><LP>end</P>");
    let document = all(&file(&tables));
    let blocks = &document.sections[0].blocks;
    let first = &table(&blocks[1]).rows[0];
    assert_eq!((first.left, first.alignment), (Length::points(72), Alignment::Left));
    assert_eq!(first.height, RowHeight::AtLeast(Length::points(20)));
    let room = [first.padding.top, first.padding.bottom, first.padding.left, first.padding.right];
    assert_eq!(room, [2, 3, 18, 36].map(Length::points));
    assert_eq!(
        first.cells.iter().map(|cell| texts(&cell.blocks)).collect::<Vec<_>>(),
        [vec!["a", "b"], vec!["c"]]
    );
    let cell = &first.cells[0];
    assert_eq!((cell.width, cell.fill), (Length::points(144), Color::Rgb(Rgb::from_bytes([128; 3]))));
    assert_eq!(cell.borders.left.map(|line| line.width), points(1));
    // The first cell is at the right.
    let second = &table(&blocks[3]).rows[0];
    assert_eq!(
        second.cells.iter().map(|cell| texts(&cell.blocks)).collect::<Vec<_>>(),
        [vec!["c"], vec!["a", "b"]]
    );
    assert_eq!(second.alignment, Alignment::Right);
    assert_eq!(text(of(&blocks[4])), "end");
}

#[test]
fn tables_that_stop() {
    let start = "<T><ROW><CELLW 1><CELL><P>a";
    let document = read(&file(start)).0;
    assert_eq!(texts(&table(&document.sections[0].blocks[0]).rows[0].cells[0].blocks), ["a"]);
    for (rest, what) in [("</P></ROW></T><P>b</P>", 2), ("</P></CELL><CELL><P>b</P></CELL></ROW></T>", 1)] {
        let (document, _) = read(&file(&format!("{start}{rest}")));
        assert_eq!(document.sections[0].blocks.len(), what, "{rest}");
    }
    assert_eq!(lost("<CELL></CELL><P>x</P>"), [(What::Damage, 2)]);
}

#[test]
fn lists() {
    let styles = format!(
        "{STYLES}<DMPN dots><PNLEVELDEF 1><PNBLT><PNF 1><PNFS 20><PNTXTB \u{95}><PNTXTA .><PNCF DEFAULT>\
         <PNCB DEFAULT><PNLANG 0xae160304><PNHANG 1><PNPREV 1><PNSP 0.25><PNINDENT 1></DM>\
         <DMPN numbers><PNLEVELDEF 1><PNUCRM><PNFS 10><PNTXTA .><PNSP 0.5><PNMINSPACE 0.1></DM>"
    );
    let document = all(&whole(
        &styles,
        "<SECT><P><M NormalPar><PNM dots><PNLEVEL 1>a</P><P><PNLAST>b</P><P>c</P>\
         <RP><PNM numbers><PNLEVEL 1>d</P><P><PNLAST>e</P></SECT>",
    ));
    let label = |at: usize| of(&document.sections[0].blocks[at]).label.as_ref();
    let shown = |at: usize| label(at).map(|label| label.inlines[0].kind.clone());
    let text = |text: &str| Some(InlineKind::Text(text.into()));
    assert_eq!([0, 1, 2, 3, 4].map(shown), [text("•"), text("•"), None, text("I."), text("II.")]);
    let kinds: Vec<_> = document.lists.iter().map(|list| list.levels[0].kind).collect();
    assert_eq!(kinds, [NumberKind::None, NumberKind::UpperRoman]);
    let stands = stands(&document);
    // Eight points for the sign, and eighteen behind it.
    assert_eq!((stands[0].left, stands[0].first_line), (points(26), points(-26)));
    assert_eq!((stands[3].right, stands[3].first_line), (points(36), points(-36)));
}

#[test]
fn links_and_fields() {
    let document = all(&file(
        "<P>see <HYPERLINK URL http://example.org/>this<B>!</B></HYPERLINK>.<FLD ANCHOR \"here\"></P>\
         <P><HYPERLINK URL #here>one</P><P>two</HYPERLINK></P>\
         <P><FLD PGNO 3><FLD DATE 14><FLD TIME 1><FLD DATA FIRST NAME></P><P><FLD HR SIZE 4></P>",
    ));
    assert_eq!(body(&document), ["see [this!].??", "[one]", "[two]", "[I][][][«FIRST NAME»]", ""]);
    let paragraph = |at: usize| of(&document.sections[0].blocks[at]);
    let kinds = |at: usize| {
        let kinds = paragraph(at).inlines.iter().filter_map(|inline| match &inline.kind {
            InlineKind::Field(field) => Some(field.kind.clone()),
            _ => None,
        });
        kinds.collect::<Vec<_>>()
    };
    assert_eq!(kinds(0), [FieldKind::Link("http://example.org/".into())]);
    assert_eq!(kinds(2), [FieldKind::Link("#here".into())]);
    let words =
        ["PAGE \\* ROMAN", "DATE \\@ \"MMM d yyyy\"", "TIME \\@ \"H:mm\"", "MERGEFIELD \"FIRST NAME\""];
    assert_eq!(kinds(3), words.map(|word| FieldKind::Word(word.into())));
    let last = &paragraph(0).inlines.last().unwrap().kind;
    assert_eq!(*last, InlineKind::Bookmark(Bookmark::End("here".into())));
    let line = paragraph(4).props.borders.and_then(|borders| borders.sides.bottom);
    assert_eq!(line.map(|line| line.width), points(3));
}

#[test]
fn pictures() {
    let text =
        [&b"<SECT><P><DPL 10>"[..], &picture(&metafile()), b"</P><P>", &bitmap(), b"</P></SECT>"].concat();
    let document = all(&[whole(STYLES, ""), text].concat());
    let placed: Vec<_> = document.sections[0]
        .blocks
        .iter()
        .map(|block| match &of(block).inlines[0].kind {
            InlineKind::Picture(placed) => placed.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!((placed[0].width, placed[0].height), (points(36), points(72)));
    assert_eq!(placed[0].description.as_deref(), Some("A line"));
    assert_eq!(document.pictures[0].kind, PictureKind::Wmf);
    assert_eq!(document.pictures[0].data[..], metafile());
    assert_eq!(document.pictures[1].kind, PictureKind::Dib);
    assert_eq!((placed[1].width, placed[1].height), (Some(Length::twips(30)), Some(Length::twips(15))));
    // A picture makes room for itself.
    let stand = stands(&document)[0].line_spacing;
    assert_eq!(stand, Some(LineSpacing::AtLeast(Length::points(10))));
}

#[test]
fn what_is_told() {
    assert_eq!(lost("<P>a<FLD LNKGRPH WIDTH 9 HEIGHT 9 FNAME \"a>b.jpg\">b</P>"), [(What::Picture, 1)]);
    assert_eq!(lost("<P><FLD HTMLFORM><FLD EDITBOX><FLD ENDFORM></P>"), [(What::Field, 2)]);
    assert_eq!(
        lost("<P><EXPAND 3><LANG 0xae16fe04>x</P>"),
        [(What::CharacterFormat, 1), (What::Language, 1)]
    );
    assert_eq!(lost("<P><QC><INFN 3>x</P>"), [(What::ParagraphFormat, 2)]);
    assert_eq!(lost("<P>a\u{1}<WHAT>b</P>"), [(What::Character, 1), (What::Unknown, 1)]);
    assert_eq!(lost("<P>a<P>b</P>c"), [(What::Damage, 2)]);
    let (document, _) = read(&file("<P>a<P>b</P>c<FLD EDITBOX>d"));
    assert_eq!(body(&document), ["a", "b", "c d"]);
    // Columns from right to left.
    let columns = "<SECT><SXDD R><SXCOLS 2><SXCOLW 1 3><SXCOLW 2 3><P>x</P></SECT>";
    assert_eq!(read(&whole(STYLES, columns)).1.count(What::Section), 1);
}

#[test]
fn the_first_version() {
    // Without sections and without the styles that it has itself, and with other numbers for the sets.
    let text = "<VER Maker of this, Dagesh for Windows, Version 1.0><FILEFORMAT 0><FTNUM 1 1 Arial><FTNUM 2 8 David>\
        <DHM CM><TM 72><BM 72><LM 2.54><RM 2.54><DD R><TITLE A title><P><M NormalParH><FT 2>שלום</P><P><M NormalParL>\
        <FT 1>é</P>";
    let document = all(&bytes(text));
    assert_eq!(body(&document), ["שלום", "é"]);
    let stands = stands(&document);
    assert_eq!(stands[0].alignment, Some(Alignment::Right));
    assert_eq!((stands[1].alignment, stands[1].right_to_left), (Some(Alignment::Left), Some(false)));
    assert_eq!(document.info.title.as_deref(), Some("A title"));
    assert_eq!(document.sections[0].page.margins.left, Length::points(72));
}

#[test]
fn limits() {
    let deep = "<T><ROW><CELLW 1><CELL>".repeat(300);
    assert!(matches!(open(&file(&deep), &Limits::default()), Err(Error::Limit(_))));
    let much = file(&"<P>word</P>".repeat(20_000));
    let small = Limits { memory: 1 << 20, ..Limits::default() };
    assert!(matches!(open(&much, &small), Err(Error::Limit(_))));
    let little = Limits { work: 10_000, ..Limits::default() };
    assert!(matches!(open(&much, &little), Err(Error::Limit(_))));
}
