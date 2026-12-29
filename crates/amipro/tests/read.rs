//! Files made by hand, and what is read from them.

mod made;

use docmeleon_amipro::{File, is_amipro, is_word_pro, open};
use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use made::{
    FREE, IN_TEXT, Made, Sheet, Style as Tag, frame, layout, picture, section, sheet, snapshot, style, table,
};

fn read(made: &Made) -> (Document, Losses) {
    open(&made.bytes(), &Limits::default()).unwrap()
}

/// What is read without any loss.
fn whole(made: &Made) -> Document {
    let (document, losses) = read(made);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// What is lost, how, and how often.
fn lost(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn paragraph(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn main(document: &Document) -> Vec<&Paragraph> {
    document.sections.iter().flat_map(|section| &section.blocks).map(paragraph).collect()
}

/// The text of a block, with signs for what is no text.
fn text(block: &Block) -> String {
    let inline = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::LineBreak => "↵".into(),
        InlineKind::Break(kind) => format!("<{kind:?}>"),
        InlineKind::Note(note) => format!("<note {}>", note.0),
        InlineKind::Picture(picture) => format!("<picture {}>", picture.picture.0),
        InlineKind::Field(Field { kind: FieldKind::Word(field), result }) => {
            format!("<{field}={}>", result.iter().map(shown).collect::<String>())
        }
        InlineKind::Field(field) => format!("<{:?}>", field.kind),
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("<{name}"),
        InlineKind::Bookmark(Bookmark::End(name)) => format!("{name}>"),
        other => panic!("{other:?}"),
    };
    match block {
        Block::Paragraph(paragraph) => {
            let label =
                paragraph.label.iter().flat_map(|label| &label.inlines).map(shown).collect::<String>();
            label + &paragraph.inlines.iter().map(inline).collect::<String>()
        }
        Block::Table(table) => {
            let cell = |cell: &Cell| texts(&cell.blocks).join("¶");
            let row = |row: &Row| row.cells.iter().map(cell).collect::<Vec<_>>().join("|");
            format!("[{}]", table.rows.iter().map(row).collect::<Vec<_>>().join("/"))
        }
    }
}

fn shown(inline: &Inline) -> &str {
    match &inline.kind {
        InlineKind::Text(text) => text,
        _ => "",
    }
}

fn texts(blocks: &[Block]) -> Vec<String> {
    blocks.iter().map(text).collect()
}

/// The piece that has this text.
fn piece<'d>(document: &'d Document, piece: &str) -> &'d Inline {
    let mut inlines = main(document).into_iter().flat_map(|paragraph| &paragraph.inlines);
    let is_it = |inline: &&Inline| matches!(&inline.kind, InlineKind::Text(text) if text == piece);
    inlines.find(is_it).unwrap_or_else(|| panic!("no {piece:?}"))
}

fn twips(n: i32) -> Option<Length> {
    Some(Length::twips(n.into()))
}

#[test]
fn a_file_is_known_by_its_start() {
    let data = Made::new("A text").bytes();
    assert!(is_amipro(&data) && !is_word_pro(&data));
    assert_eq!(File::parse(&data).unwrap().to_bytes(), data);
    assert_eq!(File::parse(&data).unwrap().into_owned().to_bytes(), data);
    assert!(is_word_pro(b"WordPro\0\0") && !is_amipro(b"WordPro\0\0"));
    let limits = Limits::default();
    assert_eq!(open(b"WordPro\0\0", &limits).unwrap_err(), Error::UnsupportedVersion);
    assert_eq!(open(b"some text", &limits).unwrap_err(), Error::NotThisFormat);
    assert_eq!(open(b"[ver]\r\n\t4\r\n[sty]\r\n", &limits).unwrap_err(), Error::NoText);
    let little = Limits { memory: 1000, ..Limits::default() };
    assert!(matches!(open(&data, &little), Err(Error::Limit(_))));
}

#[test]
fn letters_and_paragraphs() {
    let words = "One line \nand the next\n\n\n@Body Text@a\tb<*9>c<<d<;>e>>f<[>\n\n@@home\n\n</R>caf<\\i></T> <*0>end";
    for line_end in ["\r\n", "\n", "\r"] {
        let made = Made { line_end, ..Made::new(words) };
        let expected = ["One line and the next", "", "a→b✓c<d>e>f[", "@home", "’café” •end"];
        let found = texts(&whole(&made).sections[0].blocks);
        assert_eq!(found, expected);
    }
    // The file ends with its text: it is whole if its last line is.
    let mut made = Made::new("");
    made.text = b"Whole\n".to_vec();
    let bytes = made.bytes();
    let end = bytes.windows(10).position(|part| part == b"[Embedded]").unwrap();
    let (document, losses) = open(&bytes[..end], &Limits::default()).unwrap();
    assert!(losses.is_empty());
    assert_eq!(texts(&document.sections[0].blocks), ["Whole"]);
    let (_, losses) = open(&bytes[..end - 3], &Limits::default()).unwrap();
    assert_eq!(lost(&losses), [(What::Damage, How::Dropped, 1)]);
}

#[test]
fn letters_of_other_sets() {
    let set = |name: &str| section(0, "charset", &["82", name]);
    let mut made = Made::new("@@");
    made.head.push(set("SHIFTJIS (Windows)"));
    made.text = b"\x93\xfa\x96{ \x83\x5c<\\i>\n\n>\n".to_vec();
    assert_eq!(texts(&whole(&made).sections[0].blocks), ["日本 ソé"]);
    let mut made = Made::new("");
    made.head.push(set("ANSI (Windows, IBM CP 1250)"));
    made.text = b"<\\9>\xbe <:f240,2Arial CE,0,0,0>\xbe<:f240,2Wingdings,0,0,0>\x4a\n\n>\n".to_vec();
    assert_eq!(texts(&whole(&made).sections[0].blocks), ["ąľ ľ\u{f04a}"]);
}

#[test]
fn how_letters_look() {
    let looks = [
        ("!", CharProps { bold: Some(true), ..CharProps::default() }),
        ("\"", CharProps { italic: Some(true), ..CharProps::default() }),
        ("#", CharProps { underline: Some(Underline::Single), ..CharProps::default() }),
        ("$", CharProps { underline: Some(Underline::Words), ..CharProps::default() }),
        ("%", CharProps { strike: Some(Strike::Single), ..CharProps::default() }),
        ("&", CharProps { position: Some(Position::Super), ..CharProps::default() }),
        ("'", CharProps { position: Some(Position::Sub), ..CharProps::default() }),
        ("(", CharProps { capitals: Some(Capitals::Small), ..CharProps::default() }),
        (")", CharProps { underline: Some(Underline::Double), ..CharProps::default() }),
        ("+", CharProps { capitals: Some(Capitals::All), ..CharProps::default() }),
    ];
    for (code, props) in looks {
        let document = whole(&Made::new(&format!("a<+{code}>b<-{code}>c")));
        assert_eq!(piece(&document, "a").props, CharProps::default());
        assert_eq!(piece(&document, "b").props, props, "{code}");
        assert_eq!(piece(&document, "c").props, CharProps::default());
    }
    let document = whole(&Made::new("a<:f480,2Times New Roman,255,128,0>b<:f>c<:f,,0,0,255>d<+!><-!><+\">e"));
    let red = Color::Rgb(Rgb::from_bytes([255, 128, 0]));
    let font = Some("Times New Roman".into());
    let own = CharProps { font, size: twips(480), color: Some(red), ..CharProps::default() };
    assert_eq!(piece(&document, "b").props, own);
    assert_eq!(piece(&document, "c").props, CharProps::default());
    assert_eq!(piece(&document, "d").props.color, Some(Color::Rgb(Rgb::from_bytes([0, 0, 255]))));
    assert_eq!(piece(&document, "e").props.italic, Some(true));
}

#[test]
fn letters_that_change_or_are_told() {
    let (document, losses) =
        read(&Made::new("<+,>LOW<-,> <+->first of o'clock<-->\n\n<:O+x>struck<:O-> on\n\n<+*>safe<-*>"));
    assert_eq!(texts(&document.sections[0].blocks), ["low First Of O'clock", "struck on", "safe"]);
    assert_eq!(piece(&document, "struck").props.strike, Some(Strike::Single));
    let expected = [
        (What::CharacterFormat, How::Replaced, 2),
        (What::CharacterFormat, How::Approximated, 1),
        (What::Own, How::Dropped, 1),
    ];
    for one in expected {
        assert!(lost(&losses).contains(&one), "{losses:?}");
    }
    let (_, losses) = read(&Made::new("<+.>a<+P>b<:U1>c<:?>d<* >"));
    let expected = [
        (What::CharacterFormat, How::Dropped, 3),
        (What::Unknown, How::Dropped, 1),
        (What::Character, How::Dropped, 1),
    ];
    assert_eq!(lost(&losses).len(), 3);
    for one in expected {
        assert!(lost(&losses).contains(&one), "{losses:?}");
    }
}

#[test]
fn styles() {
    let mut made = Made::new(
        "Body\n\n@Head@<+!>Bold<-!> and not\n\n@Quote@<+B><:S+-2><:I100,200,50,30><:R1,1,32770,5000,>Q",
    );
    made.styles.push(Tag {
        font: "Times New Roman",
        size: 480,
        color: 0x0080_00ff,
        looks: 0xc000 | 1 | 2 | 8 | 256,
        alignment: [4 | 256, 1, 0, 0, 0],
        spacing: [2, 240, 1, 120, 60, 1, 100],
        breaks: 1 | 16,
        lines: [1 | 2 | 8, 0, 1, 0x0000_00ff, 1, 8, 3, 20, 40, 1],
        next: "Body Text",
        ..style("Head")
    });
    made.styles.push(Tag {
        alignment: [8 | 16, 1, 720, 360, 0],
        spacing: [8, 300, 1, 0, 0, 1, 100],
        breaks: 4,
        tabs: vec![(3, 4000), (0x4002, 2000)],
        ..style("Quote")
    });
    let document = whole(&made);
    assert_eq!(document.default_chars.font.as_deref(), Some("Arial"));
    assert_eq!((document.default_chars.size, document.default_tab), (twips(240), twips(720)));
    let [body, head, quote] = &document.styles[..] else { panic!() };
    assert_eq!((&*body.name, &*head.name, &*quote.name), ("Body Text", "Head", "Quote"));
    assert_eq!((body.next, head.next), (None, Some(StyleId(0))));
    let line = |kind, width| {
        let color = Color::Rgb(Rgb::from_bytes([255, 0, 0]));
        Some(Border { kind, width: Length::points(width), color })
    };
    let expected = CharProps {
        bold: Some(true),
        italic: Some(true),
        underline: Some(Underline::Words),
        position: Some(Position::Super),
        color: Some(Color::Rgb(Rgb::from_bytes([255, 0, 128]))),
        font: Some("Times New Roman".into()),
        size: twips(480),
        ..CharProps::default()
    };
    assert_eq!(head.chars, expected);
    let sides =
        Sides { top: line(BorderKind::Double, 1), bottom: line(BorderKind::Single, 2), ..Sides::default() };
    let room = Sides { top: Length::twips(20), bottom: Length::twips(40), ..Sides::default() };
    let expected = ParaProps {
        alignment: Some(Alignment::Center),
        above: twips(120),
        below: twips(60),
        line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))),
        keep_with_next: Some(true),
        page_break_before: Some(true),
        hyphenation: Some(true),
        borders: Some(Borders { sides, between: None, room }),
        ..ParaProps::default()
    };
    assert_eq!(ParaProps { keep_together: None, ..head.paras.clone() }, expected);
    let paras = &quote.paras;
    assert_eq!((paras.left, paras.first_line, paras.right), (twips(720), twips(360), twips(720)));
    assert_eq!(paras.line_spacing, Some(LineSpacing::Exactly(Length::twips(300))));
    assert_eq!(paras.alignment, Some(Alignment::Justify));
    let stop = |position, kind, leader| TabStop { position: Length::twips(position), kind, leader };
    let stops =
        vec![stop(2000, TabKind::Center, TabLeader::Hyphens), stop(4000, TabKind::Right, TabLeader::None)];
    assert_eq!(paras.tabs, Some(stops));

    let found = main(&document);
    assert_eq!((found[0].style, found[1].style), (Some(StyleId(0)), Some(StyleId(1))));
    // It has nothing that its style does not have.
    assert_eq!(
        (&found[1].props, &piece(&document, "Bold").props),
        (&ParaProps::default(), &CharProps::default())
    );
    let own = &found[2].props;
    assert_eq!(own.alignment, Some(Alignment::Center));
    assert_eq!(own.line_spacing, Some(LineSpacing::Multiple(Lines::new(3, 2))));
    assert_eq!((own.left, own.first_line, own.right), (twips(150), twips(150), twips(30)));
    assert_eq!(own.tabs, Some(vec![stop(5000, TabKind::Center, TabLeader::Dots)]));
}

#[test]
fn a_file_without_its_style_sheet() {
    let made =
        Made { styles: Vec::new(), layouts: Vec::new(), ..Made::new("a\n\n@My <\\i>@b\n\n@My <\\i>@c") };
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["a", "b", "c"]);
    assert_eq!(document.styles.iter().map(|style| &*style.name).collect::<Vec<_>>(), ["My é"]);
    assert_eq!(lost(&losses), [(What::Style, How::Dropped, 1), (What::Section, How::Dropped, 1)]);
}

#[test]
fn numbers_and_signs_before_paragraphs() {
    let text =
        "@N@a\n\n@N@b\n\n@B@sign\n\nother\n\n@N@c\n\n@H1@One\n\n@H2@x\n\n@H2@y\n\n@H1@Two\n\n@H2@z\n\n@Old@o";
    let mut made = Made::new(text);
    let numbered = [0, 1, 0, 1, 4];
    made.styles.extend([
        Tag { leading: (0, 0, "<*:>.", numbered), alignment: [1, 1, 0, 360, 360], ..style("N") },
        Tag { leading: (0, 0, "<*1>", [360, 1, 0, 0, 0]), alignment: [1, 1, 100, 0, 360], ..style("B") },
        Tag { leading: (0, 1, "<*;>.", [0, 1, 1, 0, 0]), ..style("H1") },
        Tag { leading: (0, 2, "<*:>.<*:> ", [0, 1, 1, 0, 2 | 8]), ..style("H2") },
        Tag { leading: (1, 0, "", [360, 1, 0, 0, 0]), ..style("Old") },
    ]);
    let document = whole(&made);
    let expected =
        ["1.a", "2.b", "●sign", "other", "1.c", "I.One", "1.1 x", "1.2 y", "II.Two", "2.1 z", "•o"];
    assert_eq!(texts(&document.sections[0].blocks), expected);
    let found = main(&document);
    // The number stands at the edge, and the text where the first line begins.
    let [_, number, sign, first, second, _] = &document.styles[..] else { panic!() };
    assert_eq!((number.paras.left, number.paras.first_line), (twips(360), twips(-360)));
    assert_eq!((sign.paras.left, sign.paras.first_line), (twips(460), twips(-360)));
    let items = [first, second].map(|style| style.item.map(|item| (item.list, item.level)));
    assert!(items[0].is_some() && items[0].map(|item| item.0) == items[1].map(|item| item.0));
    assert_eq!((first.paras.outline_level, second.paras.outline_level), (Some(1), Some(2)));
    let label = found[0].label.as_ref().unwrap();
    assert_eq!(label.inlines[0].props.bold, Some(true));
    assert_eq!(found[4].label.as_ref().unwrap().item.unwrap().start, Some(1));

    // The program counts with one star, two stars and so on.
    let mut made = Made::new("@S@a\n\n@S@b");
    made.styles.push(Tag { leading: (0, 0, "<*?>", [360, 1, 0, 0, 0]), ..style("S") });
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["*a", "†b"]);
    assert_eq!(lost(&losses), [(What::List, How::Approximated, 2)]);
}

#[test]
fn pages() {
    let two = vec![([1440, 5760], vec![(1, 2880)]), ([6480, 10800], Vec::new())];
    let sheets = [Sheet { options: 2, columns: two, ..sheet() }, Sheet { size: [12240, 15840], ..sheet() }];
    let mut made = Made::new("");
    // The number in the mark for a page is one byte.
    made.text = b"One<:p<* >>\n\nTwo<:c>\n\nThree<:p<\\ >Wide>\n\nFour\n\n>\n".to_vec();
    made.layouts = vec![
        layout("Standard", 0x200, &sheet(), None, &[("hrght", "Not used\n\n")]),
        layout("Two", 0x200, &sheets[0], None, &[("hrght", "Head\t<:P10,0,p. >\n\n"), ("frght", "\n\n")]),
        layout("Wide", 0x200, &sheets[1], None, &[]),
    ];
    made.pages = vec![(1, "Two"), (3, "Two"), (4, "Wide")];
    let document = whole(&made);
    assert_eq!(document.sections.len(), 2);
    let [first, wide] = &document.sections[..] else { panic!() };
    assert_eq!(texts(&first.blocks), ["One", "<Page>Two", "<Column>Three"]);
    assert_eq!(texts(&wide.blocks), ["Four"]);
    assert_eq!((first.columns.count, first.columns.gap, first.columns.line), (2, Length::twips(720), true));
    assert_eq!(
        (wide.page.width, wide.page.height, wide.columns.count),
        (Length::twips(15840), Length::twips(12240), 1)
    );
    let inch = Length::points(72);
    assert_eq!(first.page.margins, Sides { top: inch, right: inch, bottom: inch, left: inch });
    assert_eq!(first.page.header, Length::twips(700));
    assert_eq!(first.headers.other.as_deref().map(texts), Some(vec!["Head→p. <PageNumber>".into()]));
    // The one before has a header, and this one has none.
    assert_eq!(wide.headers.other.as_deref().map(texts), Some(vec![String::new()]));
    let head = first.headers.other.as_ref().map(|blocks| paragraph(&blocks[0]).props.tabs.clone());
    let stops = head.flatten().unwrap().iter().map(|tab| (tab.kind, tab.position)).collect::<Vec<_>>();
    assert_eq!(stops, [(TabKind::Center, Length::twips(4680)), (TabKind::Right, Length::twips(9360))]);
}

#[test]
fn left_pages_and_first_pages() {
    let bands = [
        ("hrght", "Right\n\n"),
        ("frght", "<:Pi2,1,- >\n\n"),
        ("hlft", "Left\n\n"),
        ("flft", "<:Pi2,1,>\n\n"),
    ];
    let mut made = Made::new("Text");
    let narrow = Sheet { margins: [2000, 1440, 1440, 1000], ..sheet() };
    let left = Sheet { margins: [1000, 1440, 1440, 2000], ..sheet() };
    made.layouts = vec![layout("Standard", 0x400 | 0x800, &narrow, Some(&left), &bands)];
    let document = whole(&made);
    assert!(document.even_pages_differ && document.mirrored_margins);
    let section = &document.sections[0];
    let of = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(texts);
    assert_eq!(
        (of(&section.headers.other), of(&section.headers.even)),
        (Some(vec!["Right".into()]), Some(vec!["Left".into()]))
    );
    // The header begins on the second page, and so does the number, which is 1 there.
    assert!(section.first_page_differs && section.headers.first.is_none());
    assert_eq!(of(&section.footers.other), Some(vec!["- <PageNumber>".into()]));
    assert_eq!((section.page_numbers, section.first_page), (NumberKind::LowerRoman, Some(0)));
}

#[test]
fn headers_that_begin_in_the_text() {
    let text = "a\n\n<:H<*->\nTop\n\n>\nb<:p<* >>\n\nc\n\nd<:h<*.>\n<:P13,7,>\n\n>\n\n\ne\n\n<:H<*->\n\n>\nf";
    let mut made = Made::new(text);
    made.layouts = vec![layout("Standard", 0x200, &sheet(), None, &[("hrght", "Not used\n\n")])];
    made.pages = vec![(2, "Standard"), (5, "Standard"), (7, "Standard")];
    let document = whole(&made);
    // They hold from the start of the page on which they are.
    let found: Vec<_> = document.sections.iter().map(|section| texts(&section.blocks).join("¶")).collect();
    assert_eq!(found, ["a¶b", "c¶d¶", "e¶f"]);
    let of = |at: usize| {
        let section = &document.sections[at];
        [&section.headers, &section.footers].map(|bands| bands.other.as_deref().map(texts))
    };
    let one = |text: &str| Some(vec![text.to_owned()]);
    assert_eq!(of(0), [one("Top"), None]);
    // What does not change is that of the section before.
    assert_eq!(of(1), [None, one("<PageNumber>")]);
    assert_eq!(of(2), [one(""), None]);
    let starts: Vec<_> = document.sections.iter().map(|section| section.start).collect();
    assert_eq!(starts, [SectionStart::Page, SectionStart::Page, SectionStart::Continuous]);

    // Of two on a page the last one holds.
    let (document, losses) = read(&Made::new("a<:H<*->\nOne\n\n>\n\n\nb<:H<*->\nTwo\n\n>\n"));
    assert_eq!(document.sections[0].headers.other.as_deref().map(texts), one("Two"));
    assert_eq!(lost(&losses), [(What::Header, How::Dropped, 1)]);
}

#[test]
fn notes_and_marks() {
    let text = "Word<:F\n@Footnote@The <+!>note<-!>\n\n@Footnote@goes on\n\n>\n more<:Zspot>here<:Z~spot>";
    let mut made = Made::new(text);
    made.styles.push(style("Footnote"));
    made.head.push(section(0, "fopts", &[2, 3, 0, 0]));
    let document = whole(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["Word<note 0> more<spothere".to_owned() + "spot>"]);
    assert_eq!(texts(&document.notes[0].blocks), ["The note", "goes on"]);
    assert_eq!(document.notes[0].kind, NoteKind::Footnote);
    assert_eq!((document.footnotes.start, document.footnotes.again), (3, NumbersAgain::Page));
    made.head.push(section(0, "x", &[0]));
    made.head[2] = section(0, "fopts", &[1, 1, 0, 0]);
    assert_eq!(whole(&made).notes[0].kind, NoteKind::Endnote);

    let (document, losses) = read(&Made::new("a<:N\nA remark\n\n>\nb"));
    assert_eq!(texts(&document.sections[0].blocks), ["ab"]);
    assert_eq!(lost(&losses), [(What::Comment, How::Dropped, 1)]);
}

#[test]
fn fields() {
    let text = "<:X3,0;NumPages>7<:X~3,0;NumPages> <:X4,-32766;Seq figure> <:X8,1;Index \"dog\"#\"\" #>\
                <:X11,0;TOC 2 \"Head\"> <:MNAME>you<:M> <:e1,2,CITY>there<:e>";
    let document = whole(&Made::new(text));
    let expected = "<PageCount> <SEQ figure=2> <XE \"dog\"=><TC \"Head\" \\l 2=> <MERGEFIELD NAME=you> <MERGEFIELD CITY=there>";
    assert_eq!(texts(&document.sections[0].blocks), [expected]);

    let mut made = Made::new("<:X3,0;Total + 1>42<:X~3,0;Total> <:Dc> <:rB> <:X3,0;NumWords>9");
    let (document, losses) = read(&made);
    let expected = "42 <DATE \\@ \"d MMMM yyyy\"=> <SAVEDATE \\@ \"MMMM d, yyyy\" \\* Upper=> 9";
    assert_eq!(texts(&document.sections[0].blocks), [expected]);
    assert_eq!(lost(&losses), [(What::Field, How::Replaced, 2), (What::Field, How::Approximated, 2)]);

    // Something that the document says of itself.
    made.text = b"<:dc<*!><* >> by <:dc<*(><* >>\n\n>\n".to_vec();
    made.head.push(section(0, "desc", &["About it", "Somebody", "", "", ""]));
    let (document, losses) = read(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["<FILENAME=> by Somebody"]);
    assert_eq!(document.info.comment.as_deref(), Some("About it"));
    assert!(lost(&losses).contains(&(What::Info, How::Dropped, 1)));
}

/// A metafile that draws nothing.
const METAFILE: &[u8] = &[1, 0, 9, 0, 0, 3, 12, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0];

#[test]
fn frames_and_pictures() {
    let mut made = Made::new("Before<:A1> it<:A0>\n\n@Body Text@Last");
    let box_ = |top| [2000, top, 5000, top + 1500];
    made.frames = vec![
        frame(1, FREE, box_(12000), 9, &[made::text("Below\n\n")]),
        frame(1, IN_TEXT, box_(3000), 8, &[picture(8, [3000, 1500])]),
        frame(1, FREE, box_(1000), 7, &[made::text("Above\n\n")]),
        frame(1, IN_TEXT, box_(3000), 6, &[picture(6, [4000, 1500])]),
    ];
    made.objects = vec![
        (8, ".wmf", METAFILE.to_vec(), Vec::new()),
        (6, ".sdw", b"SM\x02\x01 a drawing".to_vec(), snapshot(32, 16)),
    ];
    let (document, losses) = read(&made);
    let expected = ["Above", "Before it", "<picture 0>", "<picture 1>", "Last", "Below"];
    assert_eq!(texts(&document.sections[0].blocks), expected);
    let kinds: Vec<_> = document.pictures.iter().map(|picture| picture.kind).collect();
    assert_eq!(kinds, [PictureKind::Dib, PictureKind::Wmf]);
    let expected = [(What::Object, How::Approximated, 2), (What::Picture, How::Approximated, 1)];
    assert!(lost(&losses).len() == 2 && expected.iter().all(|one| lost(&losses).contains(one)), "{losses:?}");
    let placed = |at: usize| match &paragraph(&document.sections[0].blocks[at]).inlines[0].kind {
        InlineKind::Picture(placed) => placed.clone(),
        other => panic!("{other:?}"),
    };
    // The frame shows no more than there is room for.
    let first = placed(2);
    assert_eq!(
        (first.width, first.height, first.crop.right),
        (twips(3000), twips(1500), Length::twips(1000))
    );
    let second = placed(3);
    assert_eq!((second.width, second.height, second.crop), (twips(3000), twips(1500), Sides::default()));
    assert_eq!(&document.pictures[1].data[..], METAFILE);

    // Without its picture, and a line, which is a frame with nothing in it.
    made.objects.clear();
    made.frames[0] = frame(1, FREE, [1000, 1000, 9000, 1010], 9, &[]);
    let (_, losses) = read(&made);
    let expected = [(What::Picture, How::Dropped, 2), (What::Object, How::Dropped, 1)];
    assert!(expected.iter().all(|one| lost(&losses).contains(one)), "{losses:?}");
}

#[test]
fn tables() {
    let cells = [
        ("0 0 384 1 2 0 0 0 1 0 0 0", "Both", ""),
        ("0 1 128 0 0 0 0 0 0 0 0 0", "", ""),
        ("0 2 512 0 0 11 4371 0 1 255 0 0", "Red", ""),
        ("1 0 64 0 0 0 0 1 1 0 0 0", "12", "6+6"),
        ("1 2 0 0 0 0 0 0 0 0 1 0", "", ""),
    ];
    // The eighth number says that there is text.
    let cells = cells.map(|(numbers, text, formula)| {
        let mut words: Vec<_> = numbers.split(' ').collect();
        words[7] = if text.is_empty() { "0" } else { "1" };
        (words.join(" "), text, formula)
    });
    let cells: Vec<_> = cells.iter().map(|(numbers, text, formula)| (&**numbers, *text, *formula)).collect();
    let table = table("2 3 300 20 2000 100 1", &["1 500 20"], &["2 3000 100"], &cells);
    let mut made = Made::new("Here<:t0>\n\nEnd");
    made.frames = vec![
        frame(1, FREE, [1440, 9000, 2440, 10000], 3, &[picture(3, [1000, 1000])]),
        frame(1, IN_TEXT, [1440, 3000, 9000, 4000], 2, &[table]),
    ];
    made.objects = vec![(3, ".wmf", METAFILE.to_vec(), Vec::new())];
    let document = whole(&made);
    assert_eq!(texts(&document.sections[0].blocks), ["Here", "[Both|Red/12||<picture 0>]", "End"]);
    let Block::Table(table) = &document.sections[0].blocks[1] else { panic!() };
    let widths: Vec<_> =
        table.rows.iter().map(|row| row.cells.iter().map(|cell| cell.width).collect::<Vec<_>>()).collect();
    let [wide, single, last] = [4200, 2100, 3100].map(Length::twips);
    assert_eq!(widths, [vec![wide, last], vec![single, single, last]]);
    let heights: Vec<_> = table.rows.iter().map(|row| row.height).collect();
    assert_eq!(heights, [300, 500].map(|height| RowHeight::AtLeast(Length::twips(height))));
    let red = &table.rows[0].cells[1];
    assert_eq!(red.fill, Color::Rgb(Rgb::from_bytes([255, 0, 0])));
    let widths = [red.borders.left, red.borders.right, red.borders.top, red.borders.bottom];
    // Of 0x1113 the lowest four bits are the left side: 3 is a line of two points.
    assert_eq!(
        widths.map(|line| line.map(|line| line.width)),
        [Some(Length::points(2)), quarter(), quarter(), quarter()]
    );
}

fn quarter() -> Option<Length> {
    Some(Length::points(1).scaled(1, 4))
}

#[test]
fn a_mark_that_names_nothing_is_damage() {
    let (document, losses) = read(&Made::new("a<:t5>b<:A-1>c"));
    assert_eq!(texts(&document.sections[0].blocks), ["abc"]);
    assert_eq!(lost(&losses), [(What::Damage, How::Dropped, 2)]);
}
