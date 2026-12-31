//! What is read of files that are made here.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_protext::{Codes, File, Machine, is_protext, open};
use docmeleon_text::{
    Alignment, Block, Break, CharProps, Document, FieldKind, Inline, InlineKind, LineSpacing, NoteKind,
    NumberKind, Paragraph, Position, SectionStart, TabKind, TabLeader, Underline,
};

mod made;

use made::{Made, PAPER, on_cpc};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which nothing may be lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// The document of a text of version 6, of which nothing may be lost.
fn new(text: &[u8]) -> Document {
    whole(&Made { text, ..Made::default() }.file())
}

fn told(losses: &Losses) -> Vec<(What, How)> {
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    blocks.iter().map(of).collect()
}

/// The text of inlines: `»` is a tab, `#` the number of a page, `*` a note, `|` the end of a page or a column.
fn text(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        InlineKind::Note(_) => "*".into(),
        InlineKind::Break(Break::Page | Break::Column) => "|".into(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| text(&paragraph.inlines)).collect()
}

/// The runs of the first paragraph with what they look like.
fn runs(document: &Document) -> Vec<(String, &CharProps)> {
    let first = paragraphs(&document.sections[0].blocks)[0];
    first.inlines.iter().map(|inline| (text(std::slice::from_ref(inline)), &inline.props)).collect()
}

/// The width of so many letters.
fn columns(count: i64) -> Option<Length> {
    Some(Length::new(count, Unit::per_inch(10)))
}

#[test]
fn only_its_own_files() {
    let file = Made { text: b"Text\r\n", ..Made::default() }.file();
    assert!(is_protext(&file));
    let parsed = File::parse(&file).unwrap();
    assert_eq!(parsed.to_bytes(), file);
    let owned = parsed.clone().into_owned();
    assert_eq!(owned.parts(), parsed.parts());
    let parts = owned.parts();
    assert_eq!((parts.has_head, parts.is_whole, parts.unknown), (true, true, 0));
    assert_eq!(
        (parts.machine, parts.codes, parts.text.data),
        (Some(Machine::Pc), Codes::AfterFive, &b"Text\r\n"[..])
    );
    assert_eq!(parts.paper.map(|paper| (paper.height, paper.footer)), Some((42128, 1200)));
    for other in [
        &b""[..],
        b"A text.\r\nOf two lines.\r\n",
        b"\0\0PROT",
        b"\0\0PROTxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
        b">co this\r\n>pa\r\n",
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR",
    ] {
        assert!(!is_protext(other), "{other:?}");
        assert_eq!(File::parse(other), Err(Error::NotThisFormat));
    }
    for text in [&b"A line \r\x8agoes on.\r\n"[..], b"\0\xe9It\0\xe9\r\n", b"\x05\xe9It\x05\xe9\r\n"] {
        assert!(is_protext(text), "{text:?}");
        assert!(is_protext(&on_cpc(text)), "{text:?}");
        assert_eq!(whole(&on_cpc(text)), whole(text));
    }
}

#[test]
fn explicit_format_reads_a_code_far_from_either_end() {
    let line = b"A line without formatting.\r\n".repeat(500);
    let data = [&line[..], b"A long \r\x8aline.\r\n", &line].concat();
    assert!(!is_protext(&data));
    let document = whole(&data);
    assert_eq!(texts(&document.sections[0].blocks)[500], "A long line.");
}

#[test]
fn lines_run_on() {
    let is = |text: &[u8], expected: &[&str]| {
        assert_eq!(texts(&new(text).sections[0].blocks), expected);
    };
    is(b"One line \r\x8agoes on.\r\n\r\nTwo\r\n", &["One line goes on.", "", "Two"]);
    // Without a space at the end, and with hyphens.
    is(
        b"One\r\x8atwo half-\r\x8away co\x05_\r\x8aming ho\x05\x8eme",
        &["One two half-way coming ho\u{ad}me"],
    );
    // The program ended the last line of a paragraph.
    is(b"One \r\x8atwo.\r\x8a\r\nThree", &["One two.", "", "Three"]);
    // Spaces that fill a line, and one that took the place of the only space.
    is(b"a \x05\x90b \x05\x90\x05\x90c\x05\x90d\x05\x90\r\x8ae\r\n", &["a b c d e"]);
    is(b"12\x05\x91a\x05\x92b\r\n", &["12\u{a0}a\u{2011}b"]);
    is(b"a\x0cb\r\n", &["a|b"]);
    is(b"", &[""]);
    // One file from the Amiga has other ends of lines.
    let document = whole(b"\x05\xe9One\x05\xe9 line\rgoes on.\nTwo\n");
    assert_eq!(texts(&document.sections[0].blocks), ["One line goes on.", "Two"]);
}

#[test]
fn codes_of_three_kinds() {
    let expected = ["A bold word goes on."];
    for file in [
        &b"A \xe2bold\xe2 word \x90\r\x8agoes on.\r\n\x1a\x1a\x1a"[..],
        b"A \0\xe2bold\0\xe2 word \0\x90\r\x8agoes on.\r\n",
        b"A \x05\xe2bold\x05\xe2 word \x05\x90\r\x8agoes on.\r\n",
    ] {
        let document = whole(file);
        assert_eq!(texts(&document.sections[0].blocks), expected);
        let bold: Vec<_> = runs(&document).iter().map(|run| run.1.bold).collect();
        assert_eq!(bold, [None, Some(true), None]);
        let props = &paragraphs(&document.sections[0].blocks)[0].props;
        assert_eq!(props.alignment, Some(Alignment::Justify));
    }
}

#[test]
fn looks() {
    let document = new(b"\x05\xe2b\x05\xe2\x05\xe9i\x05\xe9\x05\xf5u\x05\xf5\x05\xf3s\x05\xf3\x05\xf4t\x05\xf4\x05\xf6v\x05\xf6\x05\xe5e\x05\xe5E\x05\xeen\x05\xf1q\r\n");
    let black = Some(Color::Rgb(Rgb::from_bytes([0; 3])));
    let expected = [
        ("b", CharProps { bold: Some(true), ..CharProps::default() }),
        ("i", CharProps { italic: Some(true), ..CharProps::default() }),
        ("u", CharProps { underline: Some(Underline::Single), ..CharProps::default() }),
        ("s", CharProps { position: Some(Position::Sub), ..CharProps::default() }),
        ("t", CharProps { position: Some(Position::Super), ..CharProps::default() }),
        ("v", CharProps { color: Some(Color::Rgb(Rgb::WHITE)), background: black, ..CharProps::default() }),
        // The second code for narrow letters does not end them.
        ("eE", CharProps { size: Some(Length::points(10)), ..CharProps::default() }),
        ("n", CharProps::default()),
        ("q", CharProps::default()),
    ];
    let found = runs(&document);
    let found: Vec<_> = found.iter().map(|run| (run.0.as_str(), run.1.clone())).collect();
    assert_eq!(found, expected);
    // A code holds until the next one, also in the paragraphs behind it.
    let document = new(b"a\x05\xe2b\r\n\r\nc\x05\xe2\r\n");
    let last = &paragraphs(&document.sections[0].blocks)[2].inlines[0];
    assert_eq!(last.props.bold, Some(true));
    // What is not the same, and what only one printer knows.
    let (document, losses) = read(
        &Made { text: b"\x05\xecl\x05\xec\x05\xf0p\x05\xf0\x05\xe7g\x05\xe4d", ..Made::default() }.file(),
    );
    assert_eq!(runs(&document)[0].1.spacing, columns(1));
    assert_eq!(runs(&document)[1].1.font.as_deref(), Some("Times New Roman"));
    assert_eq!(
        told(&losses),
        [
            (What::CharacterFormat, How::Dropped),
            (What::CharacterFormat, How::Approximated),
            (What::Font, How::Approximated)
        ]
    );
}

#[test]
fn styles() {
    let styles = b"STYLE A \"Head\" \"Univers\" 15 PS b 1.2\r\nSTYLE B \"Small\" \"Courier\" 10 12 1.0\r\n";
    let text = b"\x05\xc1Title\x05\xbf more\r\n\x05\xc2small\r\n";
    let document = whole(&Made { styles, text, ..Made::default() }.file());
    let names: Vec<_> = document.styles.iter().map(|style| style.name.as_str()).collect();
    assert_eq!(names, ["Head", "Small"]);
    let head = &document.styles[0].chars;
    assert_eq!(
        (head.font.as_deref(), head.size, head.bold),
        (Some("Univers"), Some(Length::points(15)), Some(true))
    );
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all[0].inlines[0].style.map(|id| id.0), Some(0));
    assert!(all[0].inlines[0].props.is_empty());
    assert_eq!(all[0].inlines[1].style, None);
    assert_eq!(all[0].props.line_spacing, Some(LineSpacing::Exactly(Length::points(18))));
    assert_eq!(all[1].props.line_spacing, Some(LineSpacing::Exactly(Length::points(10))));
    // One that the file does not have.
    let (_, losses) = read(&Made { text: b"\x05\xc7a", ..Made::default() }.file());
    assert_eq!(told(&losses), [(What::Style, How::Dropped)]);
    // A command can take one for all that follows.
    let document = whole(&Made { styles, text: b">US =b\r\na\r\n>us $\r\nb", ..Made::default() }.file());
    let ids: Vec<_> =
        paragraphs(&document.sections[0].blocks).iter().map(|p| p.inlines[0].style.map(|id| id.0)).collect();
    assert_eq!(ids, [Some(1), None]);
}

#[test]
fn headers_and_footers_keep_their_own_styles_on_each_page() {
    let styles = b"STYLE A \"Head\" \"Univers\" 15 PS b 1.2\r\nSTYLE B \"Foot\" \"Courier\" 10 12 1.0\r\n";
    let text = b">HS A\r\n>FS B\r\n>HE Top\r\n>FO Bottom\r\nOne\r\n>HS B\r\n>PA\r\nTwo";
    let document = whole(&Made { styles, text, ..Made::default() }.file());
    let styles: Vec<_> = document
        .sections
        .iter()
        .map(|section| {
            [&section.headers, &section.footers].map(|band| {
                let paragraph = of(&band.other.as_ref().unwrap()[0]);
                paragraph.inlines[0].style.map(|id| id.0)
            })
        })
        .collect();
    assert_eq!(styles, [[Some(0), Some(1)], [Some(1), Some(1)]]);
}

#[test]
fn where_text_stands() {
    let text = b">-----L--!---.---C----R\r\nTerm\twhat it \r\x8a\tmeans.\r\n\tAlone\r\n>----!----!----R\r\n\t*\x05\titem \r\x8a\t\x05\tgoes on\r\n1\t2\t3\t4\r\n";
    let document = new(text);
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(
        texts(&document.sections[0].blocks),
        ["Term»what it means.", "Alone", "»*»item goes on", "1»2»3»4"]
    );
    let places: Vec<_> = all.iter().map(|p| (p.props.left, p.props.first_line)).collect();
    assert_eq!(
        places,
        [(columns(6), columns(-6)), (columns(6), None), (columns(10), columns(-10)), (None, None)]
    );
    let stops = all[0].props.tabs.as_ref().unwrap();
    let stops: Vec<_> = stops.iter().map(|stop| (Some(stop.position), stop.kind)).collect();
    assert_eq!(
        stops,
        [
            (columns(6), TabKind::Left),
            (columns(9), TabKind::Left),
            (columns(13), TabKind::Decimal),
            (columns(17), TabKind::Center),
            (columns(23), TabKind::Right)
        ]
    );
    // Most of the text is on the wider lines, so these fill the page.
    assert_eq!((all[0].props.right, all[3].props.right), (None, columns(7)));
    // The stops of the usual ruler of older versions are eight letters apart.
    let document = whole(b"\x05\xe2a\x05\xe2\tb\r\n");
    assert_eq!(document.default_tab, columns(8));
    assert_eq!(paragraphs(&document.sections[0].blocks)[0].props.tabs, None);
    let document = new(b">TL .\r\na\tb");
    let tabs = paragraphs(&document.sections[0].blocks)[0].props.tabs.as_ref().unwrap();
    assert!(tabs.iter().all(|stop| stop.leader == TabLeader::Dots));
}

#[test]
fn commands_for_text() {
    let text = b">CE   Middle\r\n>RJ on\r\nOne \r\x8atwo\r\n>LS 1.5\r\n>WO off\r\nthree\r\n>PA 3\r\nfour\r\n\r\nfive\r\nsix\r\n>PA\r\nseven\r\n";
    let document = new(text);
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(
        texts(&document.sections[0].blocks),
        ["Middle", "One two", "three", "four", "", "five", "six", "seven"]
    );
    assert_eq!(all[0].props.alignment, Some(Alignment::Center));
    assert_eq!(all[1].props.alignment, Some(Alignment::Justify));
    assert_eq!(all[2].props.line_spacing, Some(LineSpacing::Exactly(Length::points(18))));
    assert_eq!((document.default_paras.widow_control, all[2].props.widow_control), (Some(true), Some(false)));
    let tied: Vec<_> = all.iter().map(|p| p.props.keep_with_next.is_some()).collect();
    assert_eq!(tied, [false, false, false, true, true, false, false, false]);
    assert_eq!(all[7].props.page_break_before, Some(true));
    // A line of text can begin with the same sign.
    assert_eq!(texts(&new(b">Paul wrote:\r\n> this\r\n").sections[0].blocks), [">Paul wrote:", "> this"]);
}

#[test]
fn pages() {
    let document = new(b"Text");
    let page = document.sections[0].page;
    assert_eq!(
        (page.width.in_units(Unit::per_inch(100)), page.height.in_units(Unit::per_inch(100))),
        (827, 1169)
    );
    assert_eq!((page.margins.left, page.margins.top), (Length::points(72), Length::points(72)));
    // 88 lines of an eighth of an inch are the paper of America.
    let text = b">pl88\r\n>tm 6\r\n>bm12\r\n>fm 3\r\n>sm 10\r\n>oc 27,48\r\n>fo     %\r\n\x05\xe5Small\x05\xf1\r\n\r\nletters\r\n";
    let document = whole(text);
    let section = &document.sections[0];
    let page = section.page;
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    // The columns are as wide as those of the letters.
    assert_eq!(page.margins.left, Length::points(60));
    assert_eq!((page.margins.top, page.footer), (Length::points(54), Length::points(108)));
    assert_eq!(page.margins.bottom, Length::points(9 * (12 + 1 + 3)));
    assert_eq!(document.default_paras.line_spacing, Some(LineSpacing::Exactly(Length::points(9))));
    assert_eq!(texts(section.footers.other.as_ref().unwrap()), ["    #"]);
    // Nothing is free anywhere, but no printer can do that.
    let document = whole(b">zm\r\n>SM 1\"\r\nA \r\x8atext\r\n");
    let margins = document.sections[0].page.margins;
    assert_eq!(
        (margins.left, margins.top, margins.bottom),
        (Length::points(72), Length::points(18), Length::points(18))
    );
    let page = whole(b">la on\r\nA \r\x8atext\r\n").sections[0].page;
    assert!(page.width > page.height);
}

#[test]
fn sections() {
    let text = b">HE1 One\t\t%\r\n>HE2 more\r\n>PN iv\r\nfirst\r\n>EH even\r\n>PA\r\nsecond\r\n>HE off\r\n>PN 9\r\n>OP\r\nthird\r\n>PC 2 5\r\ntwo\r\n>EC\r\ncolumns\r\n";
    let document = new(text);
    let all: Vec<_> = document
        .sections
        .iter()
        .map(|section| (section.start, section.first_page, section.page_numbers, texts(&section.blocks)))
        .collect();
    let is = |start, number, kind, texts: &[&str]| {
        (start, number, kind, texts.iter().map(|&text| text.to_owned()).collect::<Vec<_>>())
    };
    assert_eq!(
        all,
        [
            is(SectionStart::Page, Some(4), NumberKind::LowerRoman, &["first"]),
            is(SectionStart::Page, None, NumberKind::LowerRoman, &["second"]),
            is(SectionStart::OddPage, Some(9), NumberKind::Decimal, &["third"]),
            is(SectionStart::Continuous, None, NumberKind::Decimal, &["two", "|", "columns"]),
        ]
    );
    let [first, second, third, columns] = &document.sections[..] else { panic!() };
    assert_eq!(texts(first.headers.other.as_ref().unwrap()), ["One»»#", "more"]);
    assert_eq!(first.headers.even, None);
    assert!(document.even_pages_differ);
    assert_eq!(texts(second.headers.even.as_ref().unwrap()), ["even", "more"]);
    assert_eq!(first.page.margins.top, Length::points(72 + 24 + 24));
    assert_eq!((&third.headers.other, third.page.margins.top), (&None, Length::points(72)));
    assert_eq!((columns.columns.count, columns.columns.gap), (2, Length::points(36)));
    // The ruler of headers has a stop in the middle.
    let tabs = paragraphs(first.headers.other.as_ref().unwrap())[0].props.tabs.as_ref().unwrap();
    assert_eq!(tabs.iter().map(|stop| stop.kind).collect::<Vec<_>>(), [TabKind::Center, TabKind::Right]);
}

#[test]
fn notes() {
    let text =
        b"Text\r\n>FN a note\r\nmore\r\n>EN on\r\n>FN\r\nof two \r\x8alines\r\nand more\r\n>FE\r\nend\r\n";
    let (document, losses) = read(&Made { text, ..Made::default() }.file());
    assert_eq!(texts(&document.sections[0].blocks), ["Text*", "more*", "end"]);
    let notes: Vec<_> = document.notes.iter().map(|note| (note.kind, texts(&note.blocks))).collect();
    let is = |texts: &[&str]| texts.iter().map(|&text| text.to_owned()).collect::<Vec<_>>();
    assert_eq!(
        notes,
        [(NoteKind::Footnote, is(&["a note"])), (NoteKind::Endnote, is(&["of two lines", "and more"]))]
    );
    // The code for the place in the text has not been seen.
    assert_eq!(told(&losses), [(What::Note, How::Approximated)]);
}

#[test]
fn what_is_lost_is_told() {
    let of = |text: &[u8]| told(&read(&Made { text, ..Made::default() }.file()).1);
    let dropped = |what| vec![(what, How::Dropped)];
    assert_eq!(of(b">CO who\r\na"), dropped(What::Comment));
    assert_eq!(of(b">>> who\r\na"), dropped(What::Comment));
    assert_eq!(of(b">fd r\r\na"), dropped(What::Unknown));
    assert_eq!(of(b"a\x05\x95b"), dropped(What::Unknown));
    assert_eq!(of(b">IF a=1\r\na"), dropped(What::Field));
    assert_eq!(of(b">IN more.ptx\r\na"), dropped(What::Object));
    assert_eq!(of(b">IG a.pcx\r\na"), dropped(What::Picture));
    assert_eq!(of(b">CP on\r\na"), dropped(What::Own));
    assert_eq!(of(b">OC 27,1\r\na"), dropped(What::CharacterFormat));
    assert_eq!(of(b"a\r\n>TM 3\r\nb"), dropped(What::Section));
    assert_eq!(of(b">EM 3\r\na"), vec![(What::Section, How::Approximated)]);
    // More or less than the head says.
    let mut file = Made { text: b"Text", ..Made::default() }.file();
    file.extend(b"more");
    assert_eq!(told(&read(&file).1), dropped(What::Damage));
    assert_eq!(texts(&read(&file).0.sections[0].blocks), ["Text"]);
    file.truncate(file.len() - 6);
    assert_eq!(told(&read(&file).1), dropped(What::Damage));
    assert_eq!(texts(&read(&file).0.sections[0].blocks), ["Te"]);
}

#[test]
fn letters_of_each_machine() {
    let of = |machine: u16, text: &[u8]| {
        let document = whole(&Made { machine, text, ..Made::default() }.file());
        texts(&document.sections[0].blocks).concat()
    };
    assert_eq!(of(1, b"\x82 \x9c5 \x9b \xdb\xa2d\x86 \x05\xa3c \x04"), "é £5 ø Łódå č ♦");
    assert_eq!(of(2, b"\x82 \xbe \x9e"), "é ® ß");
    assert_eq!(of(3, b"\xe9 \xa35 \xf8 \x93\xf3d\x9c \x05\xa3c"), "é £5 ø Łód─ č");
    let cpc = whole(b"\x96\x9a\x9c \xa35\r\n\x90\xe2b\xe2 \r\x8aa\r\n");
    assert_eq!(texts(&cpc.sections[0].blocks), ["┌─┐ £5", "b a"]);
}

#[test]
fn text_that_is_wider_than_its_ruler() {
    // Letters that are not as wide as each other: more of them go on a line.
    let long =
        b"The quick brown fox jumps over the lazy dog and then it goes on to the next line \r\x8a".repeat(4);
    let (document, losses) = read(&Made { text: &long, ..Made::default() }.file());
    assert_eq!(document.default_chars.font.as_deref(), Some("Times New Roman"));
    assert_eq!(told(&losses), [(What::Font, How::Approximated)]);
    // By hand somebody made lines of eighty letters, without a ruler.
    let line = [&b"x".repeat(80)[..], b"\r\n"].concat();
    let document = whole(&[&b"a \r\x8ab\r\n"[..], &line.repeat(3)].concat());
    let page = document.sections[0].page;
    assert!(page.width - page.margins.left - page.margins.right > columns(80).unwrap());
}

#[test]
fn a_file_that_costs_too_much() {
    let limits = Limits { memory: 1000, ..Limits::default() };
    let file = Made { text: &b"a line\r\n".repeat(100), paper: PAPER, ..Made::default() }.file();
    assert!(matches!(open(&file, &limits), Err(Error::Limit(_))));
}
