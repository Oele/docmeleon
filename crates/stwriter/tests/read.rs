//! What is read of files that are made here.

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_stwriter::{File, is_st_writer, open};
use docmeleon_text::{
    Alignment, Block, Break, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Paragraph,
    Position, Section, SectionStart, Underline,
};

mod made;

use made::{MARK, file, usual};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which nothing may be lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// What is lost of a file.
fn lost(data: &[u8]) -> Vec<(What, How, u64)> {
    read(data).1.iter().map(|loss| (loss.what, loss.how, u64::from(loss.count))).collect()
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

fn first(document: &Document) -> &Paragraph {
    paragraphs(&document.sections[0].blocks)[0]
}

/// The text of a paragraph, with `@` for the number of the page and `|` for a new column.
fn text(paragraph: &Paragraph) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Field(Field { kind: FieldKind::PageNumber, .. }) => "@".into(),
        InlineKind::Break(Break::Column) => "|".into(),
        other => format!("{other:?}"),
    };
    paragraph.typed_label().iter().chain(&paragraph.inlines).map(one).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).into_iter().map(text).collect()
}

fn band(blocks: &Option<Vec<Block>>) -> Vec<String> {
    blocks.as_deref().map(texts).unwrap_or_default()
}

/// Tenths of an inch.
fn tenths(n: i64) -> Length {
    Length::points(72).scaled(n, 10)
}

#[test]
fn a_letter() {
    let document = whole(&usual(b"Dear Ann,\0\0A \x82t\x82.\0"));
    assert_eq!(texts(&document.sections[0].blocks), ["Dear Ann,", "", "A été."]);
    assert_eq!(document.default_chars.font.as_deref(), Some("Courier"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(document.default_paras.line_spacing, Some(LineSpacing::Exactly(Length::points(12))));
    assert_eq!(document.default_paras.widow_control, Some(false));
    assert_eq!(document.default_tab, Some(tenths(5)));
    let page = &document.sections[0].page;
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    assert_eq!((page.margins.left, page.margins.top), (tenths(10), Length::points(72)));
    // Up to column 70 of 85, and a little more; and one line more than the bottom margin leaves room for.
    assert_eq!(page.margins.right, tenths(15) - Length::points(2));
    assert_eq!(page.margins.bottom, Length::points(60));
}

#[test]
fn what_is_one_of_these() {
    let data = usual(b"Text");
    assert!(is_st_writer(&data) && is_st_writer(MARK));
    assert!(!is_st_writer(b"Do Run Run STWRITER.PRG and see") && !is_st_writer(b"10 PRINT\r\n"));
    assert_eq!(File::parse(b"Text").unwrap_err(), Error::NotThisFormat);
    assert_eq!(File::parse(&data).unwrap().into_owned().to_bytes(), data);
    assert_eq!(File::parse(&data).unwrap().tabs().take(3).collect::<Vec<_>>(), [4, 9, 14]);
    // The tab stops are not all there.
    assert_eq!(lost(&data[..30]), [(What::Damage, How::Dropped, 1)]);
}

#[test]
fn looks_of_letters() {
    let document = whole(&usual(b"a\x071 b\x074-c\x0712 d\x070 e\x1df\x1dg\x1bh\x1ci\x1cj\x1bk\0"));
    let props: Vec<_> = first(&document).inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!(text(first(&document)), "abcdefghijk");
    assert_eq!((props[1].bold, props[2].italic, props[3].italic), (Some(true), Some(true), Some(true)));
    assert_eq!(props[3].size, Some(Length::points(10)));
    assert_eq!((props[5].underline, props[6].underline), (Some(Underline::Single), None));
    let positions: Vec<_> = props[6..].iter().map(|props| props.position).collect();
    assert_eq!(positions, [None, Some(Position::Super), None, Some(Position::Sub), None]);
}

#[test]
fn wide_letters() {
    let data = usual(b"\x1ewide\0still\x1e not\0");
    assert_eq!(lost(&data), [(What::CharacterFormat, How::Approximated, 1)]);
    let document = read(&data).0;
    let lines = paragraphs(&document.sections[0].blocks);
    assert_eq!(lines[0].inlines[0].props.spacing, Some(tenths(1)));
    assert_eq!(lines[1].inlines[0].props.spacing, Some(tenths(1)));
    assert_eq!(lines[1].inlines[1].props.spacing, None);
}

#[test]
fn paragraphs_and_lines() {
    let document = whole(&usual(
        b"\x10First\0\x09-3 \x10Second\0\x03Middle\0\x03\x03Right\0\x0c20 \x1260 Narrow\0\x134 Double\0\x0a1 Filled\0a\x10b\0",
    ));
    let lines = paragraphs(&document.sections[0].blocks);
    let props: Vec<_> = lines.iter().map(|line| &line.props).collect();
    assert_eq!((props[0].first_line, props[0].above), (Some(tenths(5)), Some(Length::points(12))));
    assert_eq!((props[1].first_line, props[1].left), (Some(tenths(-3)), Some(tenths(3))));
    assert_eq!((props[2].alignment, props[3].alignment), (Some(Alignment::Center), Some(Alignment::Right)));
    assert_eq!((props[2].first_line, props[2].above), (None, None));
    assert_eq!((props[4].left, props[4].right), (Some(tenths(10)), Some(tenths(10))));
    assert_eq!(props[5].line_spacing, Some(LineSpacing::Exactly(Length::points(24))));
    // Filled lines go a letter further.
    assert_eq!((props[6].alignment, props[6].right), (Some(Alignment::Justify), Some(tenths(9))));
    assert_eq!((text(lines[7]), text(lines[8])), ("a".into(), "b".into()));
}

#[test]
fn lines_that_only_say_something() {
    // The first line is not printed, and the others are.
    let document = whole(&usual(b"One\0\x070 \0Two\0"));
    assert_eq!(texts(&document.sections[0].blocks), ["One", "", "Two"]);
    let data = usual(b"\x0bA remark\0One\0\x16NEXT.DOC\0");
    assert_eq!(lost(&data), [(What::Object, How::Dropped, 1), (What::Comment, How::Dropped, 1)]);
    assert_eq!(texts(&read(&data).0.sections[0].blocks), ["One"]);
    assert_eq!(lost(&usual(b"a\x18\x1bE\x18b\x0f27 c")), [(What::CharacterFormat, How::Dropped, 2)]);
}

#[test]
fn headers_and_footers() {
    let document = whole(&usual(b"\x08Title\0\x08\x03- @ -\0\x06\x070\x0c20 At @\0One\0"));
    let Section { headers, footers, page, first_page_differs, .. } = &document.sections[0];
    assert_eq!(
        (band(&headers.other), band(&footers.other)),
        (vec!["Title".into(), "- @ -".into()], vec!["At @".into()])
    );
    assert!(!first_page_differs && !document.even_pages_differ);
    assert_eq!((page.header, page.footer), (Length::points(12), Length::points(24)));
    // What a header says of its margins is not for the text.
    assert_eq!(paragraphs(footers.other.as_deref().unwrap())[0].props.left, Some(tenths(10)));
    assert_eq!(first(&document).props.left, None);
}

#[test]
fn headers_after_text_are_for_the_next_page() {
    let document = whole(&usual(b"One\0\x08Title\0\x06Foot\0Two\0"));
    let Section { headers, footers, first_page_differs, .. } = &document.sections[0];
    assert!(first_page_differs);
    assert_eq!((band(&headers.first), band(&headers.other)), (vec![], vec!["Title".into()]));
    assert_eq!((band(&footers.first), band(&footers.other)), (vec!["Foot".into()], vec!["Foot".into()]));
    // Two empty ones end it, and a number that is first said on a later page begins there.
    let document = whole(&usual(b"\x08Title\0One\0\x08\0\x08\0\x05\0\x06@\0Two\0"));
    assert_eq!(document.sections.len(), 2);
    assert_eq!(band(&document.sections[0].headers.other), ["Title"]);
    assert_eq!(document.sections[1].first_page, Some(1));
    assert_eq!(document.sections[1].headers.other.as_deref(), Some([].as_slice()));
}

#[test]
fn a_footer_can_end_the_page() {
    let document = whole(&usual(b"\x08Title\0One\0\x06First\0\x05\0Two\0\x06Last @\0\x11-4"));
    let [first, last] = &document.sections[..] else { panic!("expected two sections") };
    assert_eq!(texts(&first.blocks), ["One"]);
    assert_eq!(texts(&last.blocks), ["Two"]);
    assert_eq!(band(&first.footers.other), ["First"]);
    assert_eq!(band(&last.footers.other), ["Last @"]);
    assert_eq!(last.first_page, Some(4));
    assert!(document.even_pages_differ);

    // The change still belongs to the page if a final command ejects it.
    let document = whole(&usual(b"Text\0\x06One\0\x06Two\0\x05\0"));
    assert_eq!(band(&document.sections[0].footers.other), ["One", "Two"]);
}

#[test]
fn a_footer_can_be_cleared_after_the_last_paragraph() {
    let document = whole(&usual(b"\x06Foot\0First\0\x05\0Last\0\x06\x06\0"));
    let [first, last] = &document.sections[..] else { panic!("expected two sections") };
    assert_eq!(band(&first.footers.other), ["Foot"]);
    assert_eq!(last.footers.other.as_deref(), Some([].as_slice()));
    assert_eq!(texts(&last.blocks), ["Last"]);
}

#[test]
fn a_trailing_footer_does_not_replace_one_on_earlier_automatic_pages() {
    let mut text = b"\x06Old\0".to_vec();
    for _ in 0..60 {
        text.extend_from_slice(b"Line\0");
    }
    text.extend_from_slice(b"\x06New\0");
    let data = usual(&text);
    assert_eq!(lost(&data), [(What::Header, How::Dropped, 1)]);
    assert_eq!(band(&read(&data).0.sections[0].footers.other), ["Old"]);
}

#[test]
fn left_and_right_change_places() {
    let document = whole(&usual(b"\x08\x03\x03@\0\x11-3 One\0"));
    let headers = &document.sections[0].headers;
    let alignment = |blocks: &Option<Vec<Block>>| paragraphs(blocks.as_deref().unwrap())[0].props.alignment;
    assert!(document.even_pages_differ);
    assert_eq!(document.sections[0].first_page, Some(3));
    assert_eq!((alignment(&headers.other), alignment(&headers.even)), (Some(Alignment::Right), None));
}

#[test]
fn new_pages() {
    let document = whole(&usual(b"One\0\x05\0Two\0\x053 \0Three\0Four\0Five\0\x05\0"));
    let lines = paragraphs(&document.sections[0].blocks);
    // The line of a condition is printed, and that of a new page is not.
    assert_eq!(texts(&document.sections[0].blocks), ["One", "Two", "", "Three", "Four", "Five"]);
    let breaks: Vec<_> = lines.iter().map(|line| line.props.page_break_before.is_some()).collect();
    assert_eq!(breaks, [false, true, false, false, false, false]);
    let kept: Vec<_> = lines.iter().map(|line| line.props.keep_with_next.is_some()).collect();
    assert_eq!(kept, [false, false, true, true, false, false]);
}

#[test]
fn columns() {
    let document = whole(&usual(b"\x03Title\0\x1238 \x0d42 \x0e70 \0One\0\x05\0Two\0\x0d0 \x1270 \0End\0"));
    let [title, two, end] = &document.sections[..] else { panic!("{}", document.sections.len()) };
    assert_eq!((two.start, end.start), (SectionStart::Continuous, SectionStart::Page));
    assert_eq!((title.columns.count, two.columns.count, end.columns.count), (1, 2, 1));
    assert_eq!(title.page.margins, two.page.margins);
    assert_eq!(two.columns.gap, tenths(4) - Length::points(2));
    assert_eq!(texts(&two.blocks), ["", "One", "|Two"]);
}

#[test]
fn pages_that_change() {
    // The bottom margin counts for the page that it is said on, and the top margin for the next one.
    let document = whole(&usual(b"One\0\x0224 \0Two\0"));
    assert_eq!(document.sections[0].page.margins.bottom, Length::points(132));
    let data = usual(b"One\0\x1424 \0Two\0\x05\0Three\0");
    assert_eq!(lost(&data), [(What::Section, How::Dropped, 1)]);
    assert_eq!(read(&data).0.sections[1].page.margins.top, Length::points(144));
    // Without margins above and below the text is not for pages.
    let data = file(b"\x020 \x140 \x0c0 \x1280 \0One\0");
    assert_eq!(lost(&data), [(What::Section, How::Approximated, 1)]);
    assert_eq!(read(&data).0.sections[0].page.margins.top, Length::points(72));
}

#[test]
fn how_wide_the_paper_is() {
    // Lines of 160 letters, but no text beyond the paper.
    let document = whole(&file(b"\x0c5 \x12160 \0Short\0"));
    assert_eq!(document.sections[0].page.width, Length::points(612));
    let long = [b"\x0c5 \x12160 \0", &[b'a'; 100][..], b"\0"].concat();
    assert_eq!(whole(&file(&long)).sections[0].page.width, tenths(105) + Length::points(36));
    // No margins, and lines that somebody ended at the edge of the screen.
    let document = whole(&file(&[&[b'a'; 78][..], b"\0b\0"].concat()));
    assert_eq!(document.sections[0].page.margins.left, tenths(3));
    assert_eq!(first(&document).props.right, None);
}

#[test]
fn headings_have_numbers() {
    let document = whole(&usual(b"\x011. One\0\x012 Two\0\x012 Three\0\x011 Four\0\x010\x011 Five\0"));
    let blocks = &document.sections[0].blocks;
    assert_eq!(texts(blocks), ["1. One", "1.1 Two", "1.2 Three", "2 Four", "1 Five"]);
    let lines = paragraphs(blocks);
    let item = |at: usize| lines[at].label.as_ref().unwrap().item.unwrap();
    assert_eq!((item(1).level, lines[1].props.outline_level), (1, Some(1)));
    assert_eq!((item(0).list.0, item(4).list.0, document.lists.len()), (0, 1, 2));
    assert_eq!(lost(&usual(b"See \x011 there\0")), [(What::List, How::Replaced, 1)]);
}

#[test]
fn blanks_of_a_form() {
    let document = whole(&usual(b"Dear \x1f,\0"));
    let InlineKind::Field(Field { kind, result }) = &first(&document).inlines[1].kind else { panic!() };
    assert_eq!(*kind, FieldKind::Word("MERGEFIELD \"Entry1\"".into()));
    assert_eq!(result[0].kind, InlineKind::Text("?".into()));
}

#[test]
fn the_end_of_a_file() {
    assert_eq!(texts(&whole(&usual(b"One\0\x1a\0")).sections[0].blocks), ["One"]);
    assert_eq!(texts(&whole(&usual(b"One\0junk")).sections[0].blocks), ["One", "junk"]);
    assert_eq!(texts(&whole(&file(b"")).sections[0].blocks), [""]);
    // Sectors of zeros were not copied from the disk.
    let mut data = usual(b"One\0Two");
    data.resize(2048, 0);
    assert_eq!(lost(&data), [(What::Damage, How::Dropped, 1)]);
    let _: Length = read(&data).0.sections[0].page.width;
}

#[test]
fn commands_in_odd_places() {
    let data = usual(b"The ty\x08pe\x03 of\x0c text\x01\0");
    let expected = [
        (What::ParagraphFormat, How::Dropped, 2),
        (What::List, How::Dropped, 1),
        (What::Header, How::Dropped, 1),
    ];
    assert_eq!(lost(&data), expected);
    assert_eq!(text(first(&read(&data).0)), "The type of text");
}
