//! What a document has of a file, from files made here part by part.

mod maker;

use docmeleon_core::{Error, How, Length, Limits, Losses, Unit, What};
use docmeleon_fullwrite::{File, is_fullwrite, open};
use docmeleon_testing::Random;
use docmeleon_text::*;
use maker::{Maker, columns, fixed, line, lines, ruler, with, words};

const ONE: i32 = 0x1_0000;

/// The document in a file of one chapter with these lines, and all that is lost.
fn chapter(mut maker: Maker, lines: &[u8]) -> (Document, Losses) {
    let columns = maker.item(0, &columns(&[[0, 468]]));
    maker.chapter(columns, [1, 1, 1], lines);
    opened(&maker)
}

fn opened(maker: &Maker) -> (Document, Losses) {
    open(&maker.file(), &Limits::default()).unwrap()
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    fn paragraph(block: &Block) -> &Paragraph {
        if let Block::Paragraph(paragraph) = block { paragraph } else { panic!("a table") }
    }
    blocks.iter().map(paragraph).collect()
}

/// The letters of a paragraph, and marks for what else is in it.
fn plain(inlines: &[Inline]) -> String {
    let shown = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "\t".into(),
        InlineKind::LineBreak => "\n".into(),
        InlineKind::Break(Break::Column) => "<column>".into(),
        InlineKind::Note(note) => format!("<note {}>", note.0),
        InlineKind::NoteNumber => "<number>".into(),
        InlineKind::Picture(picture) => format!("<picture {}>", picture.picture.0),
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("<{name}>"),
        InlineKind::Bookmark(Bookmark::End(_)) => "</>".into(),
        InlineKind::Field(Field { kind, result }) => format!("<{kind:?}: {}>", plain(result)),
        other => format!("{other:?}"),
    };
    inlines.iter().map(shown).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| plain(&paragraph.inlines)).collect()
}

fn lost(losses: &Losses) -> Vec<(What, How)> {
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

/// A paragraph may have many lines, and a line may have bytes at its end that are none of its text. The sign of its start may stand
/// in its middle too, where it means nothing.
#[test]
fn letters_and_signs() {
    let start = line(Some(1 << 24), Some((20, 14, ONE)), b"\xabTwo\0words,\xa7a\xb3\x8e ");
    let more = line(None, None, b"\xc1\0\x03pl\xabain\x98line\xae1\xa1x\xa0y\x81\xa0z\x81\xa8");
    let mut short = line(None, None, b"\xab\xc1\0\0\x11Q\x05\xc1\0\x17a\xa8rest");
    short[1] |= 4;
    short.extend(words(&[4]));
    let long = [&b"\xab\xc1\0\x03"[..], &b"l".repeat(300), b"\xa8"].concat();
    let long = line(None, None, &long);
    let (document, losses) = chapter(Maker::default(), &[start, more, short, long, lines(&[])].concat());
    let blocks = &document.sections[0].blocks;
    let expected = ["Two words,\ta\u{e9} plain\nline-1\u{a0}x\u{ad}yz", "\u{2318}Q\u{f061}"];
    assert_eq!(texts(blocks)[..2], expected);
    assert_eq!(texts(blocks)[2].chars().count(), 300);
    assert_eq!(texts(blocks).len(), 3);
    let first = &paragraphs(blocks)[0].inlines;
    // Most of the text is in Geneva, so that only the other font is said.
    assert_eq!(document.default_chars.font.as_deref(), Some("Geneva"));
    assert_eq!(first[0].props.font.as_deref(), Some("Times"));
    assert_eq!(first[4].props.font, None);
    assert_eq!(lost(&losses), [(What::Character, How::Dropped)]);
}

/// Every sign that turns a look on, and the same look by the bits at the start of a line.
#[test]
fn looks() {
    let look = |set: fn(&mut CharProps)| {
        let mut props = CharProps::default();
        set(&mut props);
        props
    };
    let looks: [(u8, Option<u8>, CharProps); 16] = [
        (0x83, Some(0), look(|props| props.bold = Some(true))),
        (0x84, Some(1), look(|props| props.italic = Some(true))),
        (0x85, Some(2), look(|props| props.underline = Some(Underline::Single))),
        (0x86, Some(3), look(|props| props.outline = Some(true))),
        (0x87, Some(4), look(|props| props.shadow = Some(true))),
        (0x88, Some(8), look(|props| props.capitals = Some(Capitals::Small))),
        (0x8a, None, look(|props| props.position = Some(Position::Super))),
        (0x8b, None, look(|props| props.position = Some(Position::Sub))),
        (0x8c, None, look(|props| props.strike = Some(Strike::Single))),
        (0x8e, None, look(|props| props.underline = Some(Underline::Words))),
        (0x8f, None, look(|props| props.underline = Some(Underline::Double))),
        (0x90, None, look(|props| props.spacing = Some(Length::points(-1)))),
        (0x91, None, look(|props| props.spacing = Some(Length::points(1)))),
        (0x92, None, look(|props| props.underline = Some(Underline::Dotted))),
        (0x94, None, look(|props| props.capitals = Some(Capitals::All))),
        (0x95, None, look(|_| {})),
    ];
    for (sign, bit, expected) in looks {
        let signs = [b"\xabNo", &[sign][..], b"Yes", &[sign], b"no\xa8"].concat();
        let (document, losses) = chapter(Maker::default(), &lines(&[&signs]));
        assert_eq!(lost(&losses), [], "{sign:x}");
        let turned = &paragraphs(&document.sections[0].blocks)[0].inlines;
        assert!(turned.len() <= 3, "{sign:x}");
        assert!(turned.iter().any(|inline| inline.props == expected), "{sign:x}");
        // The line that starts with the look says it again; the sign after it turns it off.
        let Some(bit) = bit else { continue };
        let start = line(Some(1 << 24 | 1 << bit), None, &[b"\xabYes", &[sign][..], b"No\xa8"].concat());
        let (document, losses) = chapter(Maker::default(), &[start, lines(&[])].concat());
        assert_eq!(lost(&losses), [], "{sign:x}");
        let turned = &paragraphs(&document.sections[0].blocks)[0].inlines;
        assert_eq!([&turned[0].props, &turned[1].props], [&expected, &CharProps::default()], "{sign:x}");
    }
    // A bit that is not known is for what was on before it, and told if nothing was.
    let start = line(Some(1 << 24 | 1 << 12), None, b"more\xa8");
    let on = [line(None, None, b"\xab\x8cStruck\0"), start.clone(), lines(&[])].concat();
    let (document, losses) = chapter(Maker::default(), &on);
    assert_eq!(texts(&document.sections[0].blocks), ["Struck more"]);
    assert_eq!(paragraphs(&document.sections[0].blocks)[0].inlines.len(), 1);
    assert_eq!(lost(&losses), []);
    let (_, losses) = chapter(Maker::default(), &[start, lines(&[])].concat());
    assert_eq!(lost(&losses), [(What::Unknown, How::Dropped)]);
    // Capitals that are shown as small letters are small letters.
    let (document, _) = chapter(Maker::default(), &lines(&[b"\xab\x95SMALL\x95 A\xa8"]));
    assert_eq!(texts(&document.sections[0].blocks), ["small A"]);
    let (_, losses) = chapter(Maker::default(), &lines(&[b"\xab\x97a\x97\x93b\x93\x82c\x82\xf0\xa8"]));
    let expected = [
        (What::CharacterFormat, How::Dropped),
        (What::Revision, How::Dropped),
        (What::Unknown, How::Dropped),
    ];
    assert_eq!(lost(&losses), expected);
}

#[test]
fn how_paragraphs_stand() {
    let mut maker = Maker::default();
    let tabs = [(200, b'.', 2), (100, b' ', 1), (300, b' ', 3), (90, b'_', 0)];
    let set = maker.item(1, &ruler(468, [36, 432, 18], &tabs));
    let all = maker.item(1, &ruler(468, [0, 468, 0], &[]));
    let signs = |ruler: u16| [&b"\xab\xc6"[..], &ruler.to_be_bytes()].concat();
    let first = [&signs(set)[..], b"\x9c\xa7\x9fBoth\x9d \x9fedges\x9d"].concat();
    // A line with a ruler only is no paragraph. If there is text before the ruler, that is one, with the ruler before.
    let second = [&signs(all)[1..], b"\x9b"].concat();
    let third = b"\xab\xe8\xff\xf0\0\0Right\xa8\xab\x9c\x9d\xa8\xab\x9e\x81Middle\x81\xaa";
    let text = lines(&[&first, &second, third, b"\xabNew page\xa9", b"\xabNew column\xa8"]);
    let (document, losses) = chapter(maker, &text);
    assert_eq!(lost(&losses), []);
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["\tBoth edges", "Right", "", "Middle", "New page", "<column>New column"]);
    let props: Vec<_> = paragraphs(blocks).iter().map(|paragraph| paragraph.props.clone()).collect();
    let tab = |at, kind, leader| TabStop { position: Length::points(at), kind, leader };
    let expected = ParaProps {
        left: Some(Length::points(36)),
        right: Some(Length::points(36)),
        first_line: Some(Length::points(-18)),
        alignment: Some(Alignment::Justify),
        line_spacing: Some(LineSpacing::Multiple(docmeleon_text::Lines::new(2, 1))),
        tabs: Some(vec![
            tab(90, TabKind::Left, TabLeader::Line),
            tab(100, TabKind::Center, TabLeader::None),
            tab(200, TabKind::Right, TabLeader::Dots),
            tab(300, TabKind::Decimal, TabLeader::None),
        ]),
        ..ParaProps::default()
    };
    assert_eq!(props[0], expected);
    assert_eq!(props[1].alignment, Some(Alignment::Right));
    assert_eq!(props[1].line_spacing, Some(LineSpacing::Exactly(Length::points(16))));
    assert_eq!((props[1].left, props[1].tabs.clone()), (None, None));
    // What the first letter of a paragraph has holds for all of it, or what is there if it has none.
    assert_eq!((props[2].alignment, props[2].line_spacing), (Some(Alignment::Center), None));
    let spacing = LineSpacing::Multiple(docmeleon_text::Lines::new(3, 2));
    assert_eq!((props[3].line_spacing, props[3].hyphenation), (Some(spacing), Some(true)));
    assert_eq!(props[4].page_break_before, Some(true));
    assert_eq!(props[5].page_break_before, None);
}

/// The number of a paragraph is in the sign that ends the one before.
#[test]
fn numbered_paragraphs() {
    let mut maker = Maker::default();
    let number = |at: u8, shown: u8| with(with(vec![0; 25], 9, &[at]), 16, &[shown]);
    let [one, two] = [(7, 1), (8, 0)].map(|(at, shown)| maker.item(2, &number(at, shown)));
    let first = [&b"\xabFirst\xc7"[..], &one.to_be_bytes()].concat();
    let second = [&b"\xac\x83Second\x83\xc7"[..], &two.to_be_bytes()].concat();
    let (document, losses) = chapter(maker, &lines(&[&first, &second, b"\xacThird\xa8"]));
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["First", "Second", "Third"]);
    let labels = paragraphs(blocks)
        .iter()
        .map(|paragraph| paragraph.label.as_ref())
        .map(|label| label.map(|label| plain(&label.inlines)))
        .collect::<Vec<_>>();
    assert_eq!(labels, [None, Some("7. ".to_owned()), None]);
    assert_eq!(lost(&losses), [(What::List, How::Approximated)]);
}

/// The chapters are in the order that they say, each with its columns, its headers and the numbers of its pages.
#[test]
fn chapters() {
    let mut maker = Maker::default();
    let one = maker.item(0, &columns(&[[0, 468]]));
    let two = maker.item(0, &columns(&[[0, 200], [220, 420]]));
    let three = maker.item(0, &columns(&[[0, 100], [110, 300], [320, 468]]));
    let all = maker.text(0x11, &[b"\xabOn all\xa8"]);
    let [even, odd] = [0x12, 0x12].map(|kind| maker.text(kind, &[b"\xabFooter\xa8"]));
    maker.items[usize::from(even) - 1].2[44] = 1;
    maker.items[usize::from(odd) - 1].2[44..46].copy_from_slice(&[2, 1]);
    let bands = |sign: u8, number: u16| [&[sign][..], &number.to_be_bytes()].concat();
    maker.chapter(one, [0xfffe, 1, 2], &lines(&[b"\xabContents\xa8"]));
    let start = [b"\xab".to_vec(), bands(0xd0, all), bands(0xd1, even), bands(0xd1, odd)].concat();
    let late = [&b"\xabPage two"[..], &bands(0xd1, even), b"\xa8"].concat();
    maker.chapter(two, [1, 1, 4], &lines(&[&start, b"One\xaa", &late]));
    maker.chapter(three, [2, 5, 1], &lines(&[b"\xabTwo\xa8"]));
    let (document, losses) = opened(&maker);
    assert_eq!(lost(&losses), [(What::Header, How::Dropped)]);
    let sections = &document.sections;
    let all_texts: Vec<_> = sections.iter().map(|section| texts(&section.blocks)).collect();
    assert_eq!(all_texts, [vec!["Contents"], vec!["One", "Page two"], vec!["Two"]]);
    assert_eq!(sections.iter().map(|section| section.first_page).collect::<Vec<_>>(), [None, Some(1), None]);
    let points = |side: Length| side.in_units(Unit::POINT);
    let page = &sections[0].page;
    let sides = [page.width, page.height, page.margins.top, page.margins.right, page.margins.bottom];
    assert_eq!(sides.map(points), [612, 792, 72, 72, 54]);
    assert_eq!([page.margins.left, page.header, page.footer].map(points), [72, 36, 36]);
    // Columns that do not fill the page leave the rest to the margin.
    assert_eq!(points(sections[1].page.margins.right), 120);
    assert_eq!((sections[1].columns.count, points(sections[1].columns.gap)), (2, 20));
    assert_eq!(sections[1].columns.uneven, []);
    let uneven = &sections[2].columns.uneven;
    let widths: Vec<_> = uneven.iter().map(|column| [column.width, column.gap].map(points)).collect();
    assert_eq!(widths, [[100, 10], [190, 20], [148, 0]]);
    assert!(document.even_pages_differ);
    assert_eq!(
        sections.iter().map(|section| section.first_page_differs).collect::<Vec<_>>(),
        [false, true, false]
    );
    let shown = |blocks: &Option<Vec<Block>>| blocks.as_ref().map(|blocks| texts(blocks).join("|"));
    let of = |bands: &Bands| [&bands.first, &bands.even, &bands.other].map(shown);
    let [on_all, footer, none] = ["On all", "Footer", ""].map(|text| Some(text.to_owned()));
    assert_eq!(of(&sections[1].headers), [on_all.clone(), on_all.clone(), on_all]);
    assert_eq!(of(&sections[1].footers), [none.clone(), footer.clone(), footer]);
    // A chapter without them has none, and not those of the one before.
    assert_eq!(of(&sections[2].headers), [None, none.clone(), none]);
}

/// A page that cannot be so is not taken over.
#[test]
fn an_impossible_page() {
    let mut maker = Maker::default();
    maker.about = with(maker.about, 0xfa, &fixed(&[50, 50]));
    let (document, losses) = chapter(maker, &lines(&[b"\xabText\xa8"]));
    assert_eq!(document.sections[0].page, Page::default());
    assert_eq!(lost(&losses), [(What::Section, How::Replaced)]);
}

#[test]
fn notes() {
    let mut maker = Maker::default();
    let first = maker.text(0x0c, &[b"\xab\xa71.\xa7\x81\x8dThe first.\xa8"]);
    let other = maker.text(0x0c, &[b"\xab*\x8dA star.\xa8\xabMore.\xa8"]);
    let second = maker.text(0x0c, &[b"\xabNo number.\xa8"]);
    let end = maker.text(0x0c, &[b"\xab1. \x8dAt the end.\xa8"]);
    let mut text = b"\xabA".to_vec();
    for (sign, number, after) in
        [(0xd3, first, "B"), (0xd3, other, "C"), (0xd3, second, "D"), (0xd5, end, "E")]
    {
        text.push(sign);
        text.extend(number.to_be_bytes());
        text.extend(after.bytes());
    }
    text.extend(b"\xd3\0\0\xa8");
    let (document, losses) = chapter(maker, &lines(&[&text]));
    assert_eq!(texts(&document.sections[0].blocks), ["A<note 0>B<note 1>C<note 2>D<note 3>E"]);
    let is_raised =
        paragraphs(&document.sections[0].blocks)[0].inlines.iter().map(|inline| inline.props.position);
    let is_raised: Vec<_> = is_raised.map(|position| position == Some(Position::Super)).collect();
    assert_eq!(is_raised, [false, true, false, true, false, true, false, true, false]);
    let notes: Vec<_> = document
        .notes
        .iter()
        .map(|note| (note.kind, note.mark.as_deref(), texts(&note.blocks).join("|")))
        .collect();
    let expected = [
        (NoteKind::Footnote, None, "\t<number>.\tThe first."),
        (NoteKind::Footnote, Some("*"), "*A star.|More."),
        (NoteKind::Footnote, None, "<number> No number."),
        (NoteKind::Endnote, None, "<number>. At the end."),
    ];
    assert_eq!(notes, expected.map(|(kind, mark, text)| (kind, mark, text.to_owned())));
    assert_eq!(lost(&losses), [(What::Note, How::Dropped)]);
}

#[test]
fn pictures_and_frames() {
    let mut maker = Maker::default();
    let picture = maker.picture(100, 50);
    let again = maker.item(0x1e, &words(&[picture]));
    let inner = [&b"\xab\xdc"[..], &picture.to_be_bytes(), b"In a frame\xa8"].concat();
    let frame = [vec![0; 98], lines(&[&inner])].concat();
    let frame = maker.with_piece(0x14, vec![0; 219], frame);
    let text = [
        &b"\xabBefore\xaa\xab\xe4"[..],
        &again.to_be_bytes(),
        b"\x96 and\xda",
        &frame.to_be_bytes(),
        b" after\xa8\xab\xdc\0\x63\xa8",
    ]
    .concat();
    let (document, losses) = chapter(maker, &lines(&[&text]));
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["Before", "<picture 0>In a frame", "<picture 0> and after", ""]);
    // What stands before the first paragraph of a page starts the page.
    let breaks: Vec<_> =
        paragraphs(blocks).iter().map(|paragraph| paragraph.props.page_break_before).collect();
    assert_eq!(breaks, [None, Some(true), None, None]);
    assert_eq!(document.pictures.len(), 1);
    assert_eq!(document.pictures[0].data[..], words(&[12, 0, 0, 50, 100, 0x1101]));
    let InlineKind::Picture(placed) = &paragraphs(blocks)[2].inlines[0].kind else { panic!("no picture") };
    assert_eq!((placed.width, placed.height), (Some(Length::points(100)), Some(Length::points(50))));
    assert_eq!(lost(&losses), [(What::Picture, How::Dropped), (What::Object, How::Approximated)]);
}

#[test]
fn variables() {
    let mut maker = Maker::default();
    let kinds = [0, 2, 2, 3, 4, 5, 6, 7, 9].map(|kind| maker.variable(kind));
    let shown = ["Own", "Sunday, May 3, 1992", "3/5/92", "1:30 PM", "", "", "4", "", "New"];
    let mut text = b"\xab".to_vec();
    for (number, shown) in kinds.iter().zip(shown) {
        text.push(0xe4);
        text.extend(number.to_be_bytes());
        text.extend(shown.bytes());
        text.extend(b"\x96;");
    }
    text.extend(b"\xa8");
    let (document, losses) = chapter(maker, &lines(&[&text]));
    let expected = "Own;<Word(\"SAVEDATE \\\\@ \\\"dddd, MMMM d, yyyy\\\"\"): Sunday, May 3, 1992>;\
        <Word(\"SAVEDATE\"): 3/5/92>;<Word(\"SAVEDATE \\\\@ \\\"h:mm AM/PM\\\"\"): 1:30 PM>;\
        <Word(\"SECTIONPAGES\"): 1>;<SectionNumber: 1>;<PageCount: 4>;<PageNumber: >;New;";
    assert_eq!(texts(&document.sections[0].blocks), [expected]);
    assert_eq!(lost(&losses), [(What::Field, How::Replaced)]);
}

/// A place says what kind of thing is numbered there, and a reference to it shows its page or its number.
#[test]
fn references() {
    let mut maker = Maker::default();
    let mut name = 0x106_u32.to_be_bytes().to_vec();
    name.extend([0; 4]);
    name.extend(b"\x07Listing");
    name.resize(0x108, 0);
    name.extend(words(&[10]));
    maker.about.extend(name);
    maker.about.extend([0; 4]);
    let target = maker.item(0x19, &words(&[10, 77, 6, 3, 0, 0, 0, 0, 0, 0, 0]));
    let [page, number, none] = [(target, 2), (target, 0), (99, 2)]
        .map(|(target, shows)| maker.item(0x1a, &words(&[target, 77, 0x0202, 0x0200 | shows, 0, 0])));
    let mut text = b"\xab\xe1".to_vec();
    text.extend(target.to_be_bytes());
    text.extend(b"Here. See ");
    for number in [page, number, none] {
        text.push(0xe2);
        text.extend(number.to_be_bytes());
        text.push(b';');
    }
    text.extend(b"\xa8");
    let (document, losses) = chapter(maker, &lines(&[&text]));
    let expected = "<place_1></>Here. See page <Word(\"PAGEREF place_1 \\\\h\"): 6>;Listing 3;;";
    assert_eq!(texts(&document.sections[0].blocks), [expected]);
    assert_eq!(lost(&losses), [(What::Field, How::Dropped), (What::Field, How::Replaced)]);
}

/// Remarks, what is there for a list of contents and the names of looks are told, not taken over.
#[test]
fn what_is_left_out() {
    let mut maker = Maker::default();
    let remark = with(vec![0; 80], 74, &words(&[3]));
    let remark = maker.with_piece(0x0b, remark, [vec![0; 98], lines(&[b"\xabHidden\xa8"])].concat());
    let entry = maker.text(0x0f, &[b"\xabEntry\xa8"]);
    maker.item(3, &words(&[6, 1, 2, 3]));
    let text =
        [&b"\xabA\xd2"[..], &remark.to_be_bytes(), b"\xd4", &entry.to_be_bytes(), b"\xc1\x40\x01B\xa8"];
    let (document, losses) = chapter(maker, &lines(&[&text.concat()]));
    assert_eq!(texts(&document.sections[0].blocks), ["AB"]);
    let expected = [What::Font, What::Style, What::Comment, What::Own].map(|what| (what, How::Dropped));
    assert_eq!(lost(&losses), expected);
}

/// Numbers that are free, and things of a kind that is not known.
#[test]
fn things_of_other_kinds() {
    let mut maker = Maker::default();
    maker.item(0x77, &[]);
    maker.item(0x77, &[9; 31]);
    let note = maker.text(0x0c, &[b"\xab1.\x8dNote\xa8"]);
    let text = [&b"\xabText\xd3"[..], &note.to_be_bytes(), b"\xa8"].concat();
    let (document, losses) = chapter(maker, &lines(&[&text]));
    assert_eq!(texts(&document.sections[0].blocks), ["Text<note 0>"]);
    assert_eq!(lost(&losses), []);
    // If nothing after it can be found, what was found before it stays.
    let mut maker = Maker::default();
    let columns = maker.item(0, &columns(&[[0, 468]]));
    maker.chapter(columns, [1, 1, 1], &lines(&[b"\xabText\xa8"]));
    maker.item(0x77, &[9; 31]);
    maker.item(6, &[9; 1000]);
    let (document, losses) = opened(&maker);
    assert_eq!(texts(&document.sections[0].blocks), ["Text"]);
    assert_eq!(lost(&losses), [(What::Damage, How::Dropped)]);
    // Without its thing the text of a chapter is still found, on a page as the document says.
    maker.items.remove(1);
    maker.items.swap(0, 1);
    let (document, losses) = opened(&maker);
    assert_eq!(texts(&document.sections[0].blocks), ["Text"]);
    assert_eq!(document.sections[0].page.margins.left, Length::points(72));
    assert_eq!(lost(&losses), [(What::Damage, How::Dropped)]);
    // Without any text there is nothing to show.
    let mut maker = Maker::default();
    maker.text(0x0c, &[b"\xabA note.\xa8"]);
    assert_eq!(open(&maker.file(), &Limits::default()).unwrap_err(), Error::NotThisFormat);
    maker.item(0x77, &[9; 31]);
    maker.item(6, &[9; 1000]);
    assert_eq!(open(&maker.file(), &Limits::default()).unwrap_err(), Error::UnsupportedVersion);
}

/// A text that stops in the middle is read up to there.
#[test]
fn a_text_without_an_end() {
    let text = [line(None, None, b"\xabWhole\xa8"), vec![0, 0, 200, b'x']].concat();
    let (document, losses) = chapter(Maker::default(), &text);
    assert_eq!(texts(&document.sections[0].blocks), ["Whole"]);
    assert_eq!(lost(&losses), [(What::Damage, How::Dropped)]);
}

/// A file is known by the tables at its end.
#[test]
fn which_files() {
    let mut maker = Maker::default();
    maker.chapter(0, [1, 1, 1], &lines(&[b"\xabText\xa8"]));
    let data = maker.file();
    assert!(is_fullwrite(&data));
    assert_eq!(File::parse(&data).unwrap().to_bytes(), data);
    for other in [&data[1..], &data[..data.len() - 1], b"FullWrite", b"", &[0; 200]] {
        assert!(!is_fullwrite(other));
        assert_eq!(File::parse(other).unwrap_err(), Error::NotThisFormat);
    }
    let mut random = Random::new(1);
    let noise: Vec<u8> = (0..5000).map(|_| random.below(256) as u8).collect();
    assert!(!is_fullwrite(&noise));
    let small = Limits { memory: 100, ..Limits::default() };
    assert!(matches!(open(&data, &small), Err(Error::Limit(_))));
}
