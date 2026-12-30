//! What is read of files that are made here.

use docmeleon_core::{Error, How, Length, Limits, Losses, Unit, What};
use docmeleon_signum::{File, open};
use docmeleon_text::{
    Alignment, Block, CharProps, Document, FieldKind, InlineKind, LineSpacing, Paragraph, PictureKind,
    PlacedPicture, Position, Sides, TabKind, Underline,
};

mod made;

use made::{
    BOLD, FIRST, HEADER, HEIGHT, ITALIC, MAIN, PITCH, RIGHT, SMALL, TALL, UNDERLINED, WIDE, at, begin, end,
    file, letter_at, line, looking, page, picture, pictures, placed, sheet, simple, wide,
};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which only the sizes of letters may be told: they are worked out.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.iter().all(|loss| (loss.what, loss.how) == (What::Font, How::Approximated)), "{losses:?}");
    document
}

fn count(losses: &Losses, what: What, how: How) -> u32 {
    losses.iter().filter(|loss| (loss.what, loss.how) == (what, how)).map(|loss| loss.count).sum()
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    document.sections.iter().flat_map(|section| &section.blocks).map(of).collect()
}

/// The text of a paragraph, with a line for a tab.
fn text(paragraph: &Paragraph) -> String {
    let one = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        InlineKind::Picture(_) => "@".into(),
        _ => "?".into(),
    };
    paragraph.inlines.iter().map(|inline| one(&inline.kind)).collect()
}

fn texts(document: &Document) -> Vec<String> {
    paragraphs(document).into_iter().map(text).collect()
}

/// The texts of a paragraph with what they look like.
fn runs(paragraph: &Paragraph) -> Vec<(&str, &CharProps)> {
    let mut runs = Vec::new();
    for inline in &paragraph.inlines {
        let text = if let InlineKind::Text(text) = &inline.kind { text } else { "" };
        runs.push((text, &inline.props));
    }
    runs
}

fn across(n: i64) -> Length {
    Length::new(n, Unit::per_inch(90))
}

fn down(n: i64) -> Length {
    Length::new(n, Unit::per_inch(54))
}

/// A line of the text.
fn next(text: &str) -> Vec<u8> {
    line(PITCH, MAIN, &at(0, text))
}

/// The first of a paragraph.
fn first(text: &str) -> Vec<u8> {
    line(PITCH, MAIN | FIRST, &at(0, text))
}

/// Letters that end at the right margin: the room between the words is stretched.
fn stretched(text: &str) -> Vec<u8> {
    let words: Vec<&str> = text.split(' ').collect();
    let room = RIGHT - words.iter().map(|word| wide(word)).sum::<u16>();
    let gaps = words.len() as u16 - 1;
    let mut letters = Vec::new();
    let mut distance = 0;
    for (n, word) in words.iter().enumerate() {
        letters.extend(at(distance, word));
        // From where the last letter begins.
        let last = word.bytes().last().map_or(0, made::width);
        distance = last + room / gaps + u16::from((n as u16) < room % gaps);
    }
    letters
}

const LONG: &str = "The quick brown fox jumps over the lazy dog and runs into the deep forest,";
const OTHER: &str = "where all the other animals of the land have waited for its return since that";

#[test]
fn a_letter() {
    let lines = [
        first(LONG),
        next(OTHER),
        next("old spring."),
        first("A new one, with a break~"),
        next(""),
        next(""),
        first("The end."),
    ];
    let document = whole(&simple(&lines));
    let one = format!("{LONG} {OTHER} old spring.");
    assert_eq!(texts(&document), [one.as_str(), "A new one, with a break-", "The end."]);
    let all = paragraphs(&document);
    assert_eq!(all[2].props.above, Some(down(22)));
    assert_eq!(document.default_paras.line_spacing, Some(LineSpacing::Exactly(down(PITCH.into()))));
    assert_eq!(document.default_chars.font.as_deref(), Some("GROTMED"));
    let paper = &document.sections[0].page;
    let a4 = [210, 297].map(|n| Length::new(n * 10, Unit::per_inch(254)));
    assert_eq!([paper.width, paper.height].map(Length::smallest), a4.map(Length::smallest));
}

#[test]
fn lines_that_go_on() {
    // The program parted a word in the first one, and the writer one in the second.
    let lines = [
        first("The quick brown fox jumps over the lazy dog and runs into the deep fo~"),
        next("rest, where all the other animals of the land have waited for the owl to re-"),
        next("turn. A line that is not full"),
        next("does not go on in the next."),
    ];
    let document = whole(&simple(&lines));
    let one = "The quick brown fox jumps over the lazy dog and runs into the deep forest, where all the other animals \
               of the land have waited for the owl to re-turn. A line that is not full";
    assert_eq!(texts(&document), [one, "does not go on in the next."]);
}

#[test]
fn letters_of_fonts() {
    let lines = [
        line(PITCH, MAIN | FIRST, &at(0, "Gr[~e: @[]\\{}\x7f \"x\" ^ |")),
        line(PITCH, MAIN | FIRST, &[at(0, "ab "), looking(30, 1, 0, "AB"), looking(40, 2, 0, "D")].concat()),
    ];
    let data = file(&[b"GROTMED", b"GRAPH1", b"RUSS_10"], &[sheet(0, 1)], &[page(0, &lines)], &[]);
    let (document, losses) = read(&data);
    let texts = texts(&document);
    assert_eq!(texts[0], "Grö-e: üöäÜÖÄß \"x\" ^ |");
    assert!(texts[1].starts_with("ab \u{f041}\u{f042}"), "{texts:?}");
    assert_eq!(count(&losses, What::Character, How::Replaced), 2);
    let all = paragraphs(&document);
    let runs = runs(all[1]);
    assert_eq!(runs[1].1.font.as_deref(), Some("GRAPH1"));
    assert_eq!(runs[2].1.font.as_deref(), Some("RUSS_10"));
    assert!(runs[2].0.chars().all(|letter| ('а'..='я').contains(&letter.to_lowercase().next().unwrap())));
}

#[test]
fn looks_of_letters() {
    let part = |look, text: &str| looking(20, 0, look, text);
    let lines = [
        line(
            PITCH,
            MAIN | FIRST,
            &[
                at(0, "plain words"),
                part(BOLD, "bold"),
                part(ITALIC, "slanted"),
                part(UNDERLINED, "two words"),
                part(WIDE | TALL, "Large"),
                part(SMALL, "small"),
            ]
            .concat(),
        ),
        next("more plain words"),
    ];
    let document = whole(&simple(&lines));
    let all = paragraphs(&document);
    let runs = runs(all[0]);
    let texts: Vec<&str> = runs.iter().map(|run| run.0.trim()).collect();
    assert_eq!(texts, ["plain words", "bold", "slanted", "two words", "Large", "small"]);
    assert_eq!(*runs[0].1, CharProps::default());
    assert_eq!(runs[1].1.bold, Some(true));
    assert_eq!(runs[2].1.italic, Some(true));
    assert_eq!(runs[3].1.underline, Some(Underline::Single));
    let size = document.default_chars.size.unwrap();
    assert_eq!(runs[4].1.size, Some(size.scaled(2, 1)));
    assert!(runs[5].1.size.unwrap() < size);
}

#[test]
fn lines_between_lines() {
    let lines = [
        first("Water is H O, and area is in m  here."),
        // Below the line, above it, and a line of dashes below a word of it.
        line(3, 0, &looking(wide("Water is H"), 0, SMALL, "2")),
        line(PITCH - 6, 0, &looking(wide("Area"), 0, SMALL, "2")),
        line(3, MAIN | FIRST, &at(0, "Area ")),
    ];
    let document = whole(&simple(&lines));
    let all = paragraphs(&document);
    assert_eq!(text(all[0]), "Water is H2O, and area is in m here.");
    let raised = |paragraph| -> Vec<(String, Option<Position>)> {
        let is_moved = |run: &(&str, &CharProps)| run.1.position.is_some();
        runs(paragraph).into_iter().filter(is_moved).map(|run| (run.0.to_owned(), run.1.position)).collect()
    };
    assert_eq!(raised(all[0]), [("2".to_owned(), Some(Position::Sub))]);
    assert_eq!(text(all[1]), "Area2");
    assert_eq!(raised(all[1]), [("2".to_owned(), Some(Position::Super))]);
}

#[test]
fn where_text_stands() {
    let middle = |text: &str| (RIGHT - wide(text)) / 2;
    let lines = [
        line(PITCH, MAIN | FIRST, &at(middle("A heading"), "A heading")),
        line(PITCH, MAIN | FIRST, &stretched(LONG)),
        line(PITCH, MAIN, &stretched(OTHER)),
        line(
            PITCH,
            MAIN,
            &stretched("the spring of the year in which the lion had left them and the owl came"),
        ),
        next("back."),
        line(PITCH, MAIN | FIRST, &at(RIGHT - wide("On the right"), "On the right")),
        line(PITCH, MAIN | FIRST, &at(45, "An indent")),
        line(PITCH, MAIN | FIRST, &[at(0, "One"), at(100, "two")].concat()),
    ];
    let document = whole(&simple(&lines));
    let all = paragraphs(&document);
    let of = |n: usize| (all[n].props.alignment, all[n].props.left);
    assert_eq!(of(0), (Some(Alignment::Center), None));
    assert_eq!(of(1), (Some(Alignment::Justify), None));
    assert!(text(all[1]).ends_with("the owl came back."));
    assert_eq!(of(2), (Some(Alignment::Right), None));
    assert_eq!(of(3), (None, Some(across(45))));
    assert_eq!(text(all[4]), "One|two");
    let tabs = all[4].props.tabs.as_ref().unwrap();
    let start = wide("On") + 100;
    assert_eq!((tabs[0].position, tabs[0].kind), (across(start.into()), TabKind::Left));
}

/// A page with a header, a footer and lines from the top.
fn full_page(index: u16, header: &str, footer: &str, lines: u16) -> Vec<u8> {
    let mut text = vec![begin(index), line(20, 0, &at(0, header)), line(HEADER - 20 + 1 - PITCH, 0, &[])];
    for n in 0..lines {
        text.push(first(&format!("Line {n} of a page")));
    }
    let y = HEADER + 1 + (lines - 1) * PITCH;
    text.push(line(HEIGHT - 5 - y, 0, &at(100, footer)));
    text.push(end(index));
    text.concat()
}

#[test]
fn headers_and_footers() {
    let text: Vec<Vec<u8>> =
        (0..3).map(|n| full_page(n, "A chapter", &format!("- {} -", n + 5), 45)).collect();
    let sheets: Vec<[u16; 8]> = (0..3).map(|n| sheet(n, n + 5)).collect();
    let document = whole(&file(&[b"GROTMED"], &sheets, &text, &[]));
    assert_eq!(document.sections.len(), 1);
    let section = &document.sections[0];
    assert_eq!(section.first_page, Some(5));
    let band = |blocks: &Option<Vec<Block>>| text_of(blocks.as_deref().unwrap());
    assert_eq!(band(&section.headers.other), ["A chapter"]);
    assert_eq!(band(&section.footers.other), ["- # -"]);
    let all = paragraphs(&document);
    assert_eq!(all.len(), 135);
    assert!(all.iter().all(|paragraph| paragraph.props.page_break_before.is_none()));
}

fn text_of(blocks: &[Block]) -> Vec<String> {
    blocks.iter().map(|block| text(of(block))).collect()
}

#[test]
fn another_first_page() {
    let mut text = vec![page(0, &[first("A title")])];
    text.extend((1..4).map(|n| full_page(n, &format!("A chapter   {}", n + 1), "x", 45)));
    let sheets: Vec<[u16; 8]> = (0..4).map(|n| sheet(n, n + 1)).collect();
    let document = whole(&file(&[b"GROTMED"], &sheets, &text, &[]));
    assert_eq!(document.sections.len(), 1);
    let section = &document.sections[0];
    assert!(section.first_page_differs && section.first_page.is_none());
    assert_eq!(text_of(section.headers.first.as_deref().unwrap()), [""]);
    assert_eq!(text_of(section.headers.other.as_deref().unwrap()), ["A chapter|#"]);
    // The first page was not full.
    let all = paragraphs(&document);
    assert_eq!(all[1].props.page_break_before, Some(true));
    assert!(all[2..].iter().all(|paragraph| paragraph.props.page_break_before.is_none()));
}

/// Two blocks: one with a line of eight dots in its upper left corner, and one with all its dots, by way of the line above.
fn some_picture() -> Vec<u8> {
    picture([0, 0], "1 1 00 1000  1 01 1100  0   0", &[0x80, 0xff, 0x80, 0xff, 0x80, 0xff])
}

/// The rows of a picture, from the top: 1 is black.
fn dots(document: &Document, placed: &PlacedPicture) -> Vec<String> {
    let picture = &document.pictures[placed.picture.0 as usize];
    assert_eq!(picture.kind, PictureKind::Dib);
    let row_len = 8;
    let rows: Vec<String> = picture.data[48..]
        .chunks(row_len)
        .rev()
        .map(|row| row[..5].iter().map(|byte| format!("{:08b}", !byte)).collect())
        .collect();
    assert_eq!(rows.len(), 30);
    rows
}

fn shown(paragraph: &Paragraph) -> Vec<&PlacedPicture> {
    let mut all = Vec::new();
    for inline in &paragraph.inlines {
        if let InlineKind::Picture(placed) = &inline.kind {
            all.push(placed);
        }
    }
    all
}

#[test]
fn a_picture() {
    // It stands in the room below the first line, and the place that is said is that of its 18th row.
    let (width, height) = (80, 60);
    let stands = placed(1, [50, HEADER + 10 + 18], [width, height], 36, [0, 0, 40, 30], 0);
    let gap = line(PITCH + 50, MAIN | FIRST, &at(0, "Below it"));
    let text = page(0, &[first("Above it"), gap]);
    let data = file(&[b"GROTMED"], &[sheet(0, 1)], &[text], &pictures(&[stands], &[some_picture()]));
    let document = whole(&data);
    assert_eq!(texts(&document), ["Above it", "@", "Below it"]);
    let all = paragraphs(&document);
    assert_eq!(all[1].props.left, Some(across(50)));
    assert_eq!(all[1].props.above, Some(down(9)));
    assert_eq!(all[2].props.above, Some(down(11)));
    let placed = shown(all[1])[0];
    let sizes = [placed.width, placed.height];
    assert_eq!(sizes, [Some(across(80)), Some(down(30))]);
    assert_eq!(placed.crop, Sides::default());
    let rows = dots(&document, placed);
    assert_eq!(rows[0], format!("{}{}{}{}", "1".repeat(8), "0".repeat(8), "1".repeat(16), "0".repeat(8)));
    assert_eq!(rows[15], format!("{}{}{}", "0".repeat(16), "1".repeat(16), "0".repeat(8)));
    assert_eq!(rows[16], "0".repeat(40));
}

#[test]
fn packed_pictures() {
    let raw: Vec<u8> = (0..32).collect();
    // With the row two above it; as it is; and with nothing but the pattern.
    let bytes = [&[0xc0, 0xaa, 0x55][..], &raw].concat();
    let packed = picture([0xf0, 0x0f], "1 1 10 0100  1 11  0   0", &bytes);
    let stands = placed(1, [0, HEADER + 2], [40, 30], 0, [16, 6, 20, 15], 0);
    let data = file(&[b"GROTMED"], &[sheet(0, 1)], &[page(0, &[])], &pictures(&[stands], &[packed]));
    let document = whole(&data);
    let all = paragraphs(&document);
    let placed = shown(all[0])[0];
    // It shows a part of it: half as many dots as it has units.
    let [left, right] = [32, 8].map(across);
    let [top, bottom] = [6, 9].map(down);
    assert_eq!(placed.crop, Sides { top, right, bottom, left });
    let rows = dots(&document, placed);
    for (y, row) in rows.iter().enumerate() {
        let pattern = [0xf0_u8, 0x0f][y % 2];
        let mut expected = [pattern; 5];
        if y < 16 {
            // The upper right quarter of the first block. The rows below it are those above again.
            expected[1] ^= [0xaa, 0x55][y % 2];
            expected[2] ^= raw[2 * y];
            expected[3] ^= raw[2 * y + 1];
        }
        let expected: String = expected.iter().map(|byte| format!("{byte:08b}")).collect();
        assert_eq!(*row, expected, "row {y}");
    }
}

#[test]
fn pictures_among_text() {
    let size = [60, 60];
    let part = [0, 0, 40, 30];
    let top = HEADER + 1 + PITCH;
    let stand = [
        // Two beside each other.
        placed(1, [0, top], size, 0, part, 0),
        placed(1, [100, top], size, 0, part, 0),
        // Beside text, a damaged one, one that is not there, and one on a page that is not there.
        placed(1, [200, top + 90], size, 0, part, 0),
        placed(1, [0, top + 200], size, 0, part, 1),
        placed(1, [0, top + 250], size, 0, part, 9),
        placed(3, [0, top], size, 0, part, 0),
    ];
    let text =
        page(0, &[first("One"), line(100, MAIN | FIRST, &at(0, "Two")), first("Three"), first("Four")]);
    let damaged = picture([0, 0], "1 1 11 0 0 0", &[1, 2, 3]);
    let all = pictures(&stand, &[some_picture(), damaged, some_picture()]);
    let (document, losses) = read(&file(&[b"GROTMED"], &[sheet(0, 1)], &[text], &all));
    assert_eq!(texts(&document), ["One", "@|@", "Two", "@", "Three", "Four", "", ""]);
    assert_eq!(document.pictures.len(), 1);
    assert_eq!(count(&losses, What::Picture, How::Approximated), 1);
    // The three that are not there, and the one that stands nowhere.
    assert_eq!(count(&losses, What::Picture, How::Dropped), 4);
}

#[test]
fn damaged_lines() {
    let lines: Vec<Vec<u8>> = (0..12).map(|n| first(&format!("Line {n}"))).collect();
    let mut some = lines.clone();
    some.insert(3, b"\x0a\x0b\x0c".to_vec());
    let (document, losses) = read(&simple(&some));
    assert_eq!(texts(&document).len(), 12);
    assert_eq!(count(&losses, What::Damage, How::Dropped), 1);
    // The end of the file is not there: then the last line that is whole is the last.
    let data = simple(&lines);
    let place = data.windows(4).rposition(|four| four == [0xc0, 0x80, 0, 0]).unwrap();
    let (document, losses) = read(&data[..place + 200]);
    assert!((5..12).contains(&texts(&document).len()));
    assert!(count(&losses, What::Damage, How::Dropped) > 0);
}

#[test]
fn letters_with_more() {
    let mut letters = at(0, "Some");
    letters.extend(letter_at(b'1', 0, SMALL, 10).iter().enumerate().map(|(n, byte)| byte | [4, 0, 0, 0][n]));
    letters.extend(at(20, "words"));
    let (document, losses) = read(&simple(&[line(PITCH, MAIN | FIRST, &letters), next("a")]));
    assert_eq!(texts(&document)[0], "Some1 words");
    assert_eq!(count(&losses, What::Unknown, How::Dropped), 1);
}

#[test]
fn files_that_are_not() {
    let is_other = |data: &[u8]| matches!(open(data, &Limits::default()), Err(Error::NotThisFormat));
    assert!(is_other(b""));
    assert!(is_other(b"sdoc"));
    assert!(is_other(&[0; 500]));
    // Without any text there is nothing to read, and that is told.
    let (document, losses) = read(b"sdoc0001");
    assert_eq!(texts(&document), [""]);
    assert!(count(&losses, What::Damage, How::Dropped) > 0);
}

#[test]
fn limits() {
    let lines: Vec<Vec<u8>> = (0..40).map(|_| first(LONG)).collect();
    let data = simple(&lines);
    let is_limit = |limits: Limits| matches!(open(&data, &limits), Err(Error::Limit(_)));
    assert!(is_limit(Limits { memory: 10_000, ..Limits::default() }));
    assert!(is_limit(Limits { work: 1000, ..Limits::default() }));
}

#[test]
fn the_first_layer() {
    let data = simple(&[first("Some words")]);
    let parsed = File::parse(&data).unwrap();
    assert_eq!(parsed.to_bytes(), data);
    assert_eq!(parsed.fonts()[0], b"GROTMED");
    let names: Vec<[u8; 4]> = parsed.chunks().map(|chunk| chunk.name).collect();
    assert_eq!(names, [*b"sdoc", *b"cset", *b"sysp", *b"pbuf", *b"tebu", *b"hcim"]);
    let of = parsed.pages().next().unwrap();
    assert_eq!((of.index, of.order, of.number, of.height), (0, 1, 1, HEIGHT));
    assert_eq!(parsed.settings().pitch, PITCH);
    let owned = parsed.clone().into_owned();
    assert_eq!(owned.to_bytes(), data);
}
