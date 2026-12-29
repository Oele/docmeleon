//! What a document has of a file, from files made here line by line.

use docmeleon_core::{Error, How, Length, Limit, Limits, Losses, What};
use docmeleon_text::{
    Alignment, Block, Document, FieldKind, Inline, InlineKind, LineSpacing, Paragraph, Position, Section,
    Underline,
};
use docmeleon_text602::{File, is_text602, open};

/// Lines of thirty letters, on pages of ten lines with one above and below.
const HEAD: &[u8] = b"@CT 1\r\n@LM 1\r\n@RM 30\r\n@PL 12\r\n@TB -----T-----T-----T\r\n@MT 1\r\n@MB 1\r\n@PO 6\r\n@PN 1\r\n@OP \r\n@LH 6\r\n";

fn file(text: &[u8]) -> Vec<u8> {
    [HEAD, text].concat()
}

fn read(text: &[u8]) -> (Document, Losses) {
    open(&file(text), &Limits::default()).expect("a file of Text602")
}

/// The document of a text of which nothing is lost.
fn whole(text: &[u8]) -> Document {
    let (document, losses) = read(text);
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

/// The text of inlines: `»` is a tab, `#` the number of a page.
fn text(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| text(&paragraph.inlines)).collect()
}

/// The texts of the paragraphs that lines make.
fn made(lines: &[u8]) -> Vec<String> {
    texts(&whole(lines).sections[0].blocks)
}

/// The width of so many letters.
fn letters(count: i64) -> Option<Length> {
    Some(Length::points(72).scaled(count, 10))
}

fn band(band: &Option<Vec<Block>>) -> Option<Vec<String>> {
    band.as_deref().map(texts)
}

#[test]
fn only_its_own_files() {
    assert!(is_text602(&file(b"")));
    assert!(is_text602(b"@CT 0\r\n"));
    for other in [&b""[..], b"@CT", b"@CT 0", b"@CT x\r\n", b"@LM 1\r\n", b" @CT 0\r\n", b"@CTRL 0\r\n"] {
        assert!(!is_text602(other), "{other:?}");
        assert_eq!(File::parse(other), Err(Error::NotThisFormat));
    }
    let data = file(b"text\r\n\x1a");
    assert_eq!(File::parse(&data).expect("a file").to_bytes(), data);
}

#[test]
fn lines_that_the_program_ended_go_on() {
    // The next word had no room, the second time by one letter.
    let lines =
        b"The first line of a paragraph\x8d\ngoes on in the one that is nex\x8d\nto it.\r\nAnother.\r\n";
    assert_eq!(
        made(lines),
        ["The first line of a paragraph goes on in the one that is nex to it.", "Another."]
    );
    // One that somebody ended stays, and so do blank ones.
    assert_eq!(
        made(b"The first line of a paragraph\r\ngoes on.\r\n\r\n   \r\nMore"),
        ["The first line of a paragraph", "goes on.", "", "", "More"]
    );
    // The end of a line is written in three ways.
    assert_eq!(
        made(b"The first line of a paragraph\x8d\r\ngoes on.\r\r\nMore\n"),
        ["The first line of a paragraph goes on.", "More"]
    );
    // There would have been room.
    assert_eq!(made(b"Short\x8d\nlines\x8d\nof a poem\r\n"), ["Short", "lines", "of a poem"]);
    // Lines of a table, and of a list.
    let table = b"one           three     and more\x8d\nseven         eight     and nothing\r\n";
    assert_eq!(made(table).len(), 2);
    assert_eq!(made(b"- a line that is long\x8d\n- another\r\n").len(), 2);
}

#[test]
fn a_hyphen_at_the_end_of_a_line() {
    // One of the program's is no letter, whatever codes stand beside it.
    assert_eq!(
        made(b"There is no room for a hyphen\xad\x8d\nated word.\r\n"),
        ["There is no room for a hyphen\u{ad}ated word."]
    );
    assert_eq!(
        made(b"There is no room for a \x04hyphen\x04\xad\x8d\n\x04ated\x04 word.\r\n"),
        ["There is no room for a hyphen\u{ad}ated word."]
    );
    // One that was typed stays, without a space after it.
    assert_eq!(
        made(b"There is no room for a hyphen-\x8d\nated word.\r\n"),
        ["There is no room for a hyphen-ated word."]
    );
    // Elsewhere it is a letter of the set.
    assert_eq!(made(b"a \xad b\r\n"), ["a ş b"]);
    assert_eq!(
        texts(&open(b"@CT 0\r\n\xad 12\r\n", &Limits::default()).expect("a file").0.sections[0].blocks),
        ["§ 12"]
    );
}

#[test]
fn where_text_begins() {
    let document = whole(
        b"   The first line is further\x8d\nto the right than the others.\r\n1. This one is an item, that\x8d\n   goes on below its text.\r\n     alone\r\n",
    );
    let all = paragraphs(&document.sections[0].blocks);
    let places: Vec<_> = all.iter().map(|p| (p.props.left, p.props.first_line)).collect();
    assert_eq!(places, [(None, letters(3)), (letters(3), letters(-3)), (letters(5), None)]);
    // The text of a page starts at the left margin of the file, and spaces fill the lines up to it.
    let document =
        open(b"@CT 1\r\n@LM 6\r\n@RM 40\r\n@PO 5\r\n     text\r\n  before it\r\n", &Limits::default());
    let document = document.expect("a file").0;
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all.iter().map(|p| p.props.left).collect::<Vec<_>>(), [None, letters(-3)]);
    assert_eq!(Some(document.sections[0].page.margins.left), letters(10));
}

#[test]
fn filled_lines() {
    let lines = b"The  program  put  in  spaces\x8d\nto  fill  these  three  lines,\x8d\nand not the last  one.\r\none  line\r\n";
    // The first line ends one letter before the margin: two of three are full.
    let document = whole(lines);
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all[0].props.alignment, Some(Alignment::Justify));
    assert_eq!(
        text(&all[0].inlines),
        "The program put in spaces to fill these three lines, and not the last  one."
    );
    assert_eq!((all[1].props.alignment, text(&all[1].inlines)), (None, "one  line".into()));
}

#[test]
fn looks() {
    let document = whole(b"\x02bold\x02 \x04ital\r\nic\x04 \x13line\x13 \x14up\x14 \x16down\x16 \x01elite\x01 \x03small\x03\r\n");
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(texts(&document.sections[0].blocks), ["bold ital", "ic line up down elite small"]);
    // A look goes on in the next line.
    assert_eq!(all[0].inlines[0].props.bold, Some(true));
    assert_eq!(all[0].inlines[1].props.bold, None);
    assert_eq!((all[0].inlines[2].props.italic, all[1].inlines[0].props.italic), (Some(true), Some(true)));
    let of = |word: &str| {
        let is = |inline: &&Inline| matches!(&inline.kind, InlineKind::Text(text) if text == word);
        &all[1].inlines.iter().find(is).expect("the word").props
    };
    assert_eq!(of("line").underline, Some(Underline::Single));
    assert_eq!(of("up").position, Some(Position::Super));
    assert_eq!(of("down").position, Some(Position::Sub));
    assert_eq!(of("elite").size, Some(Length::points(10)));
    assert_eq!(of("small").size, Some(Length::points(7)));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
}

#[test]
fn large_letters() {
    let (document, losses) = read(b"\x0fwide\x0f \x10tall\x10 \x1dbig\x1d\r\n");
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::CharacterFormat, How::Approximated)]
    );
    let all = paragraphs(&document.sections[0].blocks);
    let props: Vec<_> = all[0].inlines.iter().map(|i| (i.props.size, i.props.spacing)).collect();
    // A wide one takes as much room as two, a big one is twice as large, a tall one is no wider than others.
    let less = Length::ZERO - Length::twips(24);
    assert_eq!(
        props,
        [
            (None, letters(1)),
            (None, None),
            (Some(Length::points(14)), Some(less)),
            (None, None),
            (Some(Length::points(24)), None)
        ]
    );
    assert_eq!(all[0].props.line_spacing, Some(LineSpacing::AtLeast(Length::points(12))));
    // What a printer makes of these the file does not say.
    let (document, losses) = read(b"\x15own\x15\r\n");
    assert_eq!(texts(&document.sections[0].blocks), ["own"]);
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::CharacterFormat, How::Dropped)]
    );
}

#[test]
fn letters_of_four_sets() {
    let of = |set: u8, text: &[u8]| {
        let data = [&b"@CT "[..], &[set], b"\r\n", text].concat();
        texts(&open(&data, &Limits::default()).expect("a file").0.sections[0].blocks).concat()
    };
    let word = "Příliš žluťoučký kůň úpěl ďábelské ódy";
    assert_eq!(
        of(b'0', b"P\xa9\xa1li\xa8 \x91lu\x9fou\x87k\x98 k\x96\xa4 \xa3p\x88l \x83\xa0belsk\x82 \xa2dy"),
        word
    );
    assert_eq!(
        of(b'1', b"P\xfd\xa1li\xe7 \xa7lu\x9cou\x9fk\xec k\x85\xe5 \xa3p\xd8l \xd4\xa0belsk\x82 \xa2dy"),
        word
    );
    assert_eq!(
        of(b'2', b"P\xd2\xc9li\xd3 \xdalu\xd4ou\xc3k\xd9 k\xca\xce \xd5p\xc5l \xc4\xc1belsk\xd7 \xcfdy"),
        word
    );
    assert_eq!(
        of(b'3', b"P\xf8\xedli\xb9 \xbelu\xbbou\xe8k\xfd k\xf9\xf2 \xfap\xecl \xef\xe1belsk\xe9 \xf3dy"),
        word
    );
    // A space where no line ends, lines of a table, and what a screen shows for codes.
    assert_eq!(of(b'0', b"a\xfeb \xc9\xcd\xbb\x07\x1e"), "a\u{a0}b ╔═╗•▲");
}

#[test]
fn pages() {
    let document = whole(b"text\r\n");
    let [section] = document.sections.as_slice() else { panic!("one section") };
    let line = Length::points(12);
    let page = &section.page;
    // Short pages are in the middle of a sheet of A4.
    assert_eq!(
        (page.width.in_units(docmeleon_core::Unit::per_inch(1440)), page.height > line.scaled(70, 1)),
        (11906, true)
    );
    assert_eq!(page.margins.top, line.scaled(30, 1));
    assert_eq!(Some(page.margins.left), letters(6));
    let room = page.height - page.margins.top - page.margins.bottom;
    // Ten lines, and nearly one more for large letters.
    assert!(room >= line.scaled(10, 1) && room < line.scaled(11, 1), "{room:?}");
    assert_eq!(section.first_page, None);
    // Long and wide ones get larger paper.
    let data = b"@CT 1\r\n@LM 1\r\n@RM 130\r\n@PL 100\r\n@MT 3\r\n@MB 3\r\ntext\r\n";
    let page = open(data, &Limits::default()).expect("a file").0.sections[0].page;
    assert_eq!(page.height, line.scaled(100, 1));
    assert!(page.width > letters(130).expect("a length"));
}

#[test]
fn how_far_lines_are_apart() {
    let document = whole(b"one\r\n@LH 4\r\ntwo\r\n@LH 3\r\nthree\r\n.LH 6\r\nfour\r\n");
    let all = paragraphs(&document.sections[0].blocks);
    let exactly = |points| Some(LineSpacing::Exactly(Length::points(points)));
    assert_eq!(document.default_paras.line_spacing, exactly(12));
    assert_eq!(
        all.iter().map(|p| p.props.line_spacing).collect::<Vec<_>>(),
        [None, exactly(18), exactly(24), None]
    );
}

#[test]
fn new_pages() {
    let document = whole(b"one\r\n@PA\r\ntwo\r\n.PA\r\n\x02.PA\r\nbold\x02\r\n");
    let [section] = document.sections.as_slice() else { panic!("one section") };
    let all = paragraphs(&section.blocks);
    let starts: Vec<_> =
        all.iter().map(|p| (text(&p.inlines), p.props.page_break_before.is_some())).collect();
    // Two in a row leave a page free.
    assert_eq!(
        starts,
        [("one".into(), false), ("two".into(), true), (String::new(), true), ("bold".into(), true)]
    );
    assert_eq!(all[3].inlines[0].props.bold, Some(true));
}

#[test]
fn headers_and_footers() {
    let data = b"@CT 1\r\n@LM 1\r\n@RM 30\r\n@PL 66\r\n@MT 4\r\n@MB 4\r\n@PN 5\r\n@HE    first\x0bsecond\r\n@FO \x02page\x02 #\r\none\r\n";
    let (document, losses) = open(data, &Limits::default()).expect("a file");
    assert!(losses.is_empty(), "{losses:?}");
    let [section] = document.sections.as_slice() else { panic!("one section") };
    assert_eq!(band(&section.headers.other), Some(vec!["first".into(), "second".into()]));
    assert_eq!(band(&section.footers.other), Some(vec!["page #".into()]));
    assert_eq!(section.first_page, Some(5));
    // They are in the margins, with a line between them and the text.
    assert_eq!(section.page.margins.top - section.page.header, Length::points(36));

    // Others start with the page on which they are, and a number too.
    let document =
        whole(b".FO\r\n.OP\r\ntitle\r\n.PA\r\n.FO  part #\r\none\r\n.PN 1\r\ntwo\r\n@PA\r\n@HE\r\nthree\r\n");
    let of = |section: &Section| (texts(&section.blocks), band(&section.footers.other), section.first_page);
    let footer = Some(vec!["part #".to_owned()]);
    assert_eq!(
        document.sections.iter().map(of).collect::<Vec<_>>(),
        [
            (vec!["title".into()], None, None),
            (vec!["one".into(), "two".into(), "three".into()], footer, Some(1)),
        ]
    );
}

#[test]
fn chapters_and_lines_that_stay_together() {
    let document = whole(b".KP\r\n\r\n1. One\r\n.KP\r\n1.2 Two\r\n@CP 2\r\ntext\r\nmore\r\nlast\r\n");
    let all = paragraphs(&document.sections[0].blocks);
    let levels: Vec<_> = all.iter().map(|p| p.props.outline_level).collect();
    assert_eq!(levels, [None, Some(1), Some(2), None, None, None]);
    let tied: Vec<_> = all.iter().map(|p| p.props.keep_with_next).collect();
    assert_eq!(tied, [None, None, None, Some(true), None, None]);
}

#[test]
fn what_is_no_command() {
    assert_eq!(
        made(b".TXT\r\n...and\r\n@home\r\n.pa\r\n@\r\n.\r\n"),
        [".TXT", "...and", "@home", ".pa", "@", "."]
    );
    // A word for an index is told as lost.
    let (document, losses) = read(b".IX word\r\ntext\r\n");
    assert_eq!(texts(&document.sections[0].blocks), ["text"]);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Field]);
}

#[test]
fn the_end_of_the_text() {
    assert_eq!(made(b"text\r\n\x1a\x1a\x00"), ["text"]);
    let (document, losses) = read(b"text\x1amore");
    assert_eq!(texts(&document.sections[0].blocks), ["text"]);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Damage]);
    // Nothing but settings is an empty document.
    let document = whole(b"");
    assert_eq!(texts(&document.sections[0].blocks), [""]);
}

#[test]
fn limits() {
    let data = file(&b"word ".repeat(1000));
    let small = Limits { memory: 1000, ..Limits::default() };
    assert_eq!(open(&data, &small).err(), Some(Error::Limit(Limit::Memory)));
    let short = Limits { work: 1000, ..Limits::default() };
    assert_eq!(open(&data, &short).err(), Some(Error::Limit(Limit::Work)));
}
