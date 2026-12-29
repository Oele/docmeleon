//! What a document has of a file, from files made here line by line.

use docmeleon_core::{Color, Error, How, Length, Limit, Limits, Losses, What};
use docmeleon_firstword::{File, is_first_word, open};
use docmeleon_text::{
    Alignment, Block, Break, Document, FieldKind, Inline, InlineKind, LineSpacing, NoteId, Paragraph,
    Position, TabKind, Underline,
};

const PAGE: &str = "\x1f0660103030566";
/// 20 letters to a line, and tab stops at 5, 10 and 15.
const RULER: &str = "\x1f9[....\x7f....\x7f....\x7f...]";

/// A file of these lines. In text `_` is a space between words, `>` an indent, `~` what fills a line.
fn file(lines: &[&str]) -> Vec<u8> {
    let mut data = Vec::new();
    for line in [PAGE, RULER].iter().chain(lines) {
        let is_text = !line.starts_with('\x1f');
        data.extend(line.chars().map(|letter| match letter {
            '_' if is_text => 0x1e,
            '>' if is_text => 0x1d,
            '~' if is_text => 0x1c,
            letter => u8::try_from(u32::from(letter)).expect("a byte"),
        }));
        data.extend(b"\r\n");
    }
    data
}

fn read(lines: &[&str]) -> (Document, Losses) {
    open(&file(lines), &Limits::default()).expect("a file of 1st Word")
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let mut all = Vec::new();
    for block in blocks {
        let Block::Paragraph(paragraph) = block else { panic!("a table") };
        all.push(paragraph);
    }
    all
}

/// The text of inlines: `»` is a tab, `¶` a new page, `*` the mark of a note, `#` a number.
fn text(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::Break(Break::Page) => "¶".into(),
        InlineKind::Note(_) => "*".into(),
        InlineKind::NoteNumber => "#".into(),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| text(&paragraph.inlines)).collect()
}

/// The texts of the paragraphs that lines make.
fn made(lines: &[&str]) -> Vec<String> {
    texts(&read(lines).0.sections[0].blocks)
}

/// The width of so many letters.
fn letters(count: i64) -> Option<Length> {
    Some(Length::points(72).scaled(count, 10))
}

#[test]
fn only_its_own_files() {
    assert!(is_first_word(&file(&[])));
    assert!(is_first_word(b"\x1f06601030305800\n"));
    for other in [
        &b""[..],
        b"\x1f0",
        b"0660103030566\r\n",
        b"\x1f0660103030566",
        b"\x1f06601\r\n",
        b"\x1f0-lh5-\xfa\x03\x00\x00",
        b"\x1f0191717,0191717\r\n",
        b"\x1f1660103030566\r\n",
        b"Plain text.\r\n",
    ] {
        assert!(!is_first_word(other), "{other:?}");
        assert_eq!(open(other, &Limits::default()), Err(Error::NotThisFormat));
    }
    let data = file(&["Text"]);
    let parsed = File::parse(&data).expect("a file of 1st Word");
    assert_eq!(parsed.to_bytes(), data);
    assert_eq!(parsed.clone().into_owned(), parsed);
}

#[test]
fn pages() {
    let (document, _) = read(&["Text"]);
    let page = document.sections[0].page;
    let line = |count: i64| Length::points(12 * count);
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    assert_eq!((page.header, page.margins.top), (line(1), line(4)));
    assert_eq!((page.margins.bottom, page.footer), (line(8), line(5)));
    // 20 letters, in the middle.
    assert_eq!((page.margins.left, page.margins.right), (Length::points(234), Length::points(234)));

    let sized = |digits: &str| {
        let data = format!("\x1f0{digits}\r\n{RULER}\r\nText\r\n");
        let (document, losses) = open(data.as_bytes(), &Limits::default()).expect("a file of 1st Word");
        assert!(losses.is_empty());
        document.sections[0].page
    };
    // The same in half lines, which goes before.
    let page = sized("72010303050000145003006006010000");
    assert_eq!((page.height, page.header), (Length::points(870), Length::points(18)));
    // A4.
    let page = sized("7000000000800");
    assert_eq!((page.width.smallest(), page.height.smallest()), (210 * 36_000, 297 * 36_000));
    assert_eq!((page.margins.top, page.footer), (Length::ZERO, Length::ZERO));
    // Margins that leave no room, and no paper at all.
    assert_eq!(sized("1005050505800").margins.top, Length::ZERO);
    assert_eq!(sized("0005050505800").height, Length::points(792));
}

#[test]
fn wide_text_has_a_wide_page() {
    let ruler = format!("\x1f9[{}]201", ".".repeat(98));
    let (document, _) = read(&[&ruler, "Text"]);
    assert_eq!(document.sections[0].page.width, Length::points(612));
    assert_eq!(document.default_chars.size, Some(Length::points(7)));
    let ruler = format!("\x1f9[{}]001", ".".repeat(98));
    let (document, _) = read(&[&ruler, "Text"]);
    assert_eq!(document.sections[0].page.width, Length::points(720 + 36));
    // Lines may be longer than their ruler, which holds for the others.
    let long = "=".repeat(40);
    let (document, _) = read(&[&long]);
    let page = document.sections[0].page;
    assert_eq!(page.width - page.margins.left - page.margins.right, Length::points(288));
    assert_eq!(document.default_paras.right, letters(20));
    assert_eq!(page.margins.left, Length::points(234));
    let (document, _) = read(&[&long, "Text"]);
    let right: Vec<_> = paragraphs(&document.sections[0].blocks).iter().map(|p| p.props.right).collect();
    assert_eq!(right, [Some(Length::ZERO), None]);
}

#[test]
fn headers_and_footers() {
    let (document, losses) =
        read(&["\x1f1Left\x1f\x1b\u{81}Middle\x1b\u{80}\x1fRight\x1f0", "\x1f2\x1fPage #\x1f", "Text"]);
    assert!(losses.is_empty());
    let section = &document.sections[0];
    let header = section.headers.other.as_ref().expect("a header");
    let footer = section.footers.other.as_ref().expect("a footer");
    assert_eq!(texts(header), ["Left»Middle»Right"]);
    assert_eq!(texts(footer), ["»Page #"]);
    let header = paragraphs(header)[0];
    assert_eq!(header.inlines[2].props.bold, Some(true));
    let tabs = header.props.tabs.as_ref().expect("tab stops");
    let tabs: Vec<_> = tabs.iter().map(|tab| (Some(tab.position), tab.kind)).collect();
    assert_eq!(tabs, [(letters(10), TabKind::Center), (letters(20), TabKind::Right)]);
    // One without text is none.
    let (document, _) = read(&["\x1f1\x1f\x1f", "\x1f\x02Foot\x1f\x1f"]);
    assert_eq!(document.sections[0].headers.other, None);
    assert_eq!(texts(document.sections[0].footers.other.as_ref().expect("a footer")), ["Foot"]);
}

#[test]
fn lines_make_paragraphs() {
    // A space at the end says that a line goes on, if the next word had no room.
    assert_eq!(
        made(&["A_line_that_goes_", "on_in_the_next.", "Another."]),
        ["A line that goes on in the next.", "Another."]
    );
    assert_eq!(made(&["A_line_that_goes_", "", "on"]), ["A line that goes", "", "on"]);
    assert_eq!(made(&["Apples_", "Pears_", "Plums_"]), ["Apples", "Pears", "Plums"]);
    assert_eq!(made(&["A line that ends", "where_it_ends_with"]), ["A line that ends", "where it ends with"]);
    // Hyphens: those of the program are only seen where a line ends.
    assert_eq!(made(&["A_line_that_is_par\x19", "ted."]), ["A line that is par\u{ad}ted."]);
    let hyphens = ["A_text_with_a_well-", "known_word,_well,_", "a_word\x19"];
    assert_eq!(made(&hyphens), ["A text with a well-known word, well, a word-"]);
    assert_eq!(made(&["--------------------", "--------------------"]).len(), 2);
    assert_eq!(made(&["A text_with a well-", "known word_"]).len(), 2);
    assert_eq!(made(&["A_text_with_a_well-", "known_word"]).len(), 1);
    assert_eq!(made(&["A_text_with_a_long", "line_and_with_a_well-", "known_word"]).len(), 3);
    // A space that is always as wide as a letter stays so where lines are filled.
    assert_eq!(made(&["A_line_with_10 km_in_", "it.", "10 km"]), ["A line with 10\u{a0}km in it.", "10 km"]);
    // The last line has an end or not.
    let mut data = file(&["One", "Two"]);
    data.truncate(data.len() - 2);
    let (document, _) = open(&data, &Limits::default()).expect("a file of 1st Word");
    assert_eq!(texts(&document.sections[0].blocks), ["One", "Two"]);
}

#[test]
fn how_paragraphs_stand() {
    let (document, losses) = read(&[
        "Lines_~that_~the_~pro",
        "gram_filled.",
        "A_line_that_it_~did_~",
        "fill.",
        "_____First_~line_in_~",
        "from_the_others.",
        "_~~>~_Third_~column_",
        "and_on.",
        ">~~~~An_~indent_for_~",
        ">~~~~all_~of_it.",
        "(a)>~Numbered,_~and_~",
        ">~~~~hanging_out.",
        ">~~~~~~In_mid",
        ">~~~~~~~~~~~~~~Right",
        ">~~~~Short",
        "A>~~~B>~~~C",
        "A>~~~~~B",
    ]);
    assert!(losses.is_empty());
    assert_eq!(document.default_paras.alignment, Some(Alignment::Justify));
    let all = paragraphs(&document.sections[0].blocks);
    let shown: Vec<_> = all.iter().map(|p| (text(&p.inlines), p.props.left, p.props.first_line)).collect();
    let expected = [
        ("Lines that the pro", None, None),
        ("gram filled.", None, None),
        ("A line that it did fill.", None, None),
        ("First line in from the others.", None, letters(5)),
        ("Third column and on.", None, letters(6)),
        ("An indent for all of it.", letters(5), None),
        ("(a)»Numbered, and hanging out.", letters(5), Some(-letters(5).unwrap_or_default())),
        ("In mid", None, None),
        ("Right", None, None),
        ("Short", letters(5), None),
        ("A»B»C", None, None),
        ("A»B", None, None),
    ];
    assert_eq!(shown, expected.map(|(text, left, first)| (text.to_owned(), left, first)));
    assert_eq!(all[7].props.alignment, Some(Alignment::Center));
    assert_eq!(all[8].props.alignment, Some(Alignment::Right));
    let tabs = |paragraph: &Paragraph| -> Option<Vec<_>> {
        Some(paragraph.props.tabs.as_ref()?.iter().map(|tab| Some(tab.position)).collect())
    };
    // These are at the stops of the ruler, but for the last one, which was typed for another.
    assert_eq!(document.default_paras.tabs.as_ref().map(Vec::len), Some(3));
    assert_eq!(tabs(all[10]), None);
    assert_eq!(tabs(all[11]), Some(vec![letters(7), letters(10), letters(15)]));
}

#[test]
fn rulers() {
    let (document, losses) = read(&[
        "One",
        "Two",
        "\x1f9[....\x07....\x07..................]110",
        "Wide_~and_~elite",
        "\x1f6L....T....R",
        "Old\x1f9[.........]3012",
        "Narrow",
    ]);
    assert!(losses.is_empty());
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all.len(), 5);
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    // The widest has 30 letters of a twelfth of an inch.
    assert_eq!(document.default_paras.right, Some(Length::points(36)));
    assert_eq!(all[2].inlines[0].props.size, Some(Length::points(10)));
    assert_eq!(all[4].inlines[0].props.spacing, Some(Length::twips(144)));
    assert_eq!(text(&all[3].inlines), "Old");
    // One that has no end says nothing.
    let (_, losses) = read(&["\x1f9[....\x7f....", "Text"]);
    assert_eq!(losses.count(What::Damage), 1);
}

#[test]
fn how_letters_look() {
    let (document, losses) = read(&[
        "plain\x1b\u{81}bold\x1b\u{84}italic\x1b\u{88}underlined\x1b\u{82}light",
        "still\x1b\u{90}up\x1b\u{a0}down\x1b\u{80}plain",
        "\x1b\x0fPrinter",
    ]);
    let all = paragraphs(&document.sections[0].blocks);
    let first: Vec<_> = all[0].inlines.iter().map(|inline| &inline.props).collect();
    assert!(first[0].is_empty());
    assert_eq!((first[1].bold, first[2].italic), (Some(true), Some(true)));
    assert_eq!((first[2].bold, first[3].underline), (None, Some(Underline::Single)));
    assert!(matches!(first[4].color, Some(Color::Rgb(_))));
    let second: Vec<_> = all[1].inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!(second[0], first[4]);
    assert_eq!((second[1].position, second[2].position), (Some(Position::Super), Some(Position::Sub)));
    assert!(second[3].is_empty());
    // What is written for a printer is not known.
    assert_eq!((text(&all[2].inlines).as_str(), losses.count(What::Unknown)), ("Printer", 1));
    // Spaces with a line below them are to be seen, but for one that ends a line.
    assert_eq!(made(&["Name:_\x1b\u{88}____\x1b\u{80}"]), ["Name:    "]);
}

#[test]
fn letters_of_both_machines() {
    assert_eq!(made(&["\u{81}\u{84}\u{94}\u{9e} \u{9c} \u{dd} \x01\x7f"]), ["üäöß £ § ⇧⌂"]);
    let data = b"\x1f06601030305800\n\x1f9[........]000\n\xa3 \xa9 \xbd \x91\x96\xfc\n";
    let (document, losses) = open(data, &Limits::default()).expect("a file of 1st Word");
    assert_eq!(texts(&document.sections[0].blocks), ["£ © ½ ’„ü"]);
    assert!(losses.is_empty());
    let (document, losses) = read(&["a\x0eb\x18c"]);
    assert_eq!(texts(&document.sections[0].blocks), ["abc"]);
    assert_eq!(losses.count(What::Character), 2);
}

#[test]
fn lines_and_pages() {
    // The program puts a line with an indent of two below each line if a text is set wider.
    let (document, _) = read(&["A_line_that_goes_", ">~", "on.", ">~", "", "Text", ""]);
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all.len(), 4);
    assert_eq!(document.default_paras.line_spacing, Some(LineSpacing::Exactly(Length::points(12))));
    assert_eq!(all[0].props.line_spacing, Some(LineSpacing::Exactly(Length::points(24))));
    assert_eq!(all[1].props.line_spacing, None);

    let (document, _) = read(&["One", "\x0cTwo", "\x0c", "A_line_that_goes_", "\x0con."]);
    let all = paragraphs(&document.sections[0].blocks);
    let breaks: Vec<_> = all.iter().map(|paragraph| paragraph.props.page_break_before).collect();
    assert_eq!(breaks, [None, Some(true), Some(true), None]);
    assert_eq!(text(&all[3].inlines), "A line that goes ¶on.");

    // Three lines that stay together; the page ended before the two after them, which count down from 100.
    let (document, _) =
        read(&["\x0b\x13One", "", "Two", "Three", "\x0b\u{fe}A_line_that_goes_", "on.", "Last"]);
    let all = paragraphs(&document.sections[0].blocks);
    let keep: Vec<_> = all.iter().map(|p| (p.props.keep_with_next, p.props.keep_together)).collect();
    let next = (Some(true), None);
    assert_eq!(keep, [next, next, (None, None), (None, None), (None, Some(true)), (None, None)]);
}

#[test]
fn footnotes() {
    let (document, losses) = read(&[
        "\x1fF0110030",
        "\x1fR   [....]",
        "A_word\x1b\u{90}\x1802,1\x18\x1b\u{80}_that_goes_",
        "\x1fN001:002100320003",
        ">~~The_text_of_it.",
        "",
        "\x1fE",
        "on.\x1801,2\x18_And\x1801,9\x18",
        "\x1fN002:002100320003",
        "Two",
        "\x1fN003:002100320003",
        "Three",
        "\x1fE",
        "End",
    ]);
    assert_eq!(texts(&document.sections[0].blocks), ["A word* that goes on.* And**", "End"]);
    let notes: Vec<_> = document.notes.iter().map(|note| texts(&note.blocks)).collect();
    assert_eq!(notes, [vec!["#»The text of it."], vec!["# Two"], vec![], vec!["# Three"]]);
    let first = &paragraphs(&document.sections[0].blocks)[0].inlines;
    assert_eq!(
        (&first[1].kind, first[1].props.position),
        (&InlineKind::Note(NoteId(0)), Some(Position::Super))
    );
    let props = &paragraphs(&document.notes[0].blocks)[0].props;
    assert_eq!((props.left, props.first_line), (letters(3), Some(-letters(3).unwrap_or_default())));
    // The third mark has no text.
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect();
    assert_eq!(lost, [(What::Note, How::Dropped, 1)]);
}

#[test]
fn what_is_lost() {
    let (document, losses) =
        read(&["Text", "\x1f8000300001\\OUTPUT1.IMG", "", "\x1fQ?", "\x1f\x1b\u{81}Bold", "a\0\0b"]);
    assert_eq!(texts(&document.sections[0].blocks), ["Text", "", "Bold", "ab"]);
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.count)).collect();
    assert_eq!(lost, [(What::Damage, 1), (What::Picture, 1), (What::Unknown, 1)]);
    // What a disk put behind it is not.
    let mut data = file(&["Text"]);
    data.extend([0; 100]);
    let (document, losses) = open(&data, &Limits::default()).expect("a file of 1st Word");
    assert_eq!(document.sections[0].blocks.len(), 1);
    assert!(losses.is_empty());
}

#[test]
fn limits() {
    let data = file(&["Text"; 1000]);
    let small = Limits { memory: 10_000, ..Limits::default() };
    assert_eq!(open(&data, &small), Err(Error::Limit(Limit::Memory)));
    let short = Limits { work: 1000, ..Limits::default() };
    assert_eq!(open(&data, &short), Err(Error::Limit(Limit::Work)));
}
