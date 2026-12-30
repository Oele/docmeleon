//! What is read of files that are made here.

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_deskmate::{File, is_deskmate, open};
use docmeleon_text::{
    Alignment, Block, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Paragraph, Underline,
};

mod made;

use made::{HEAD, drawing, file};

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
fn lost(data: &[u8]) -> Vec<(What, How)> {
    read(data).1.iter().map(|loss| (loss.what, loss.how)).collect()
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    document.sections[0].blocks.iter().map(of).collect()
}

/// The text of the paragraphs, with `#` for the number of the page and `|` for a tab.
fn texts(document: &Document) -> Vec<String> {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Field(Field { kind: FieldKind::PageNumber, .. }) => "#".into(),
        InlineKind::Tab => "|".into(),
        other => format!("{other:?}"),
    };
    let text = |paragraph: &Paragraph| paragraph.inlines.iter().map(one).collect();
    paragraphs(document).into_iter().map(text).collect()
}

/// So many letters.
fn letters(count: i64) -> Length {
    Length::points(36).scaled(count, 5)
}

#[test]
fn a_letter() {
    let document = whole(&file(b"Dear Ann,\r\n\r\n\tCaf\x82 \xc4 \x7f\nEnd"));
    assert_eq!(texts(&document), ["Dear Ann,", "", "|Café ─ ⌂", "End"]);
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(document.default_paras.line_spacing, Some(LineSpacing::Exactly(Length::points(12))));
    let page = &document.sections[0].page;
    assert_eq!((page.width, page.height), (Length::points(612), Length::points(792)));
    // 70 letters on a line, and 60 lines of 66.
    assert_eq!((page.margins.left, page.margins.right), (Length::points(54), Length::points(53)));
    assert_eq!((page.margins.top, page.margins.bottom), (Length::points(36), Length::points(36)));
}

#[test]
fn memory_for_decoded_text() {
    let data = file(b"a\x82\xc4\x7f");
    let bytes = size_of::<Block>() + size_of::<Inline>() + "aé─⌂".len();
    let mut limits = Limits { memory: bytes as u64, ..Limits::default() };
    let (document, _) = open(&data, &limits).unwrap();
    assert_eq!(texts(&document), ["aé─⌂"]);
    limits.memory -= 1;
    assert_eq!(open(&data, &limits).unwrap_err(), Error::Limit(docmeleon_core::Limit::Memory));
}

#[test]
fn what_is_one_of_these() {
    let data = file(b"Text");
    assert!(is_deskmate(&data) && is_deskmate(HEAD));
    assert!(!is_deskmate(&HEAD[..21]) && !is_deskmate(b"\rDOCUMENTATION OF A PROGRAM") && !is_deskmate(&[]));
    assert_eq!(File::parse(b"\rDOC\0\0").unwrap_err(), Error::NotThisFormat);
    assert_eq!(File::parse(&data).unwrap().into_owned().to_bytes(), data);
    assert_eq!(File::parse(&data).unwrap().lines(), 60);
    // Nothing is behind the end of the text.
    assert_eq!(texts(&whole(&file(b"One\r\n\x1aTwo"))), ["One"]);
    assert_eq!(texts(&whole(HEAD)), [""]);
    let mut data = data;
    data[18] = 1;
    assert_eq!(lost(&data), [(What::Unknown, How::Dropped)]);
}

#[test]
fn looks_of_letters() {
    let document = whole(&file(b"a\x13b\r\n\x11c\x12d\x10e"));
    let lines = paragraphs(&document);
    let looks = |inline: &Inline| (inline.props.bold.is_some(), inline.props.underline);
    let looks: Vec<_> = lines.iter().flat_map(|line| line.inlines.iter().map(looks)).collect();
    let under = Some(Underline::Single);
    assert_eq!(looks, [(false, None), (true, None), (true, under), (false, under), (false, None)]);
}

#[test]
fn indents() {
    let text = b"\x03\x0a\x05\x03\x04One\r\n\r\nTwo\r\n\x03\0\0\0\x04Three\r\n\x03\xff\xff\xff\x04Four\r\n";
    let document = whole(&file(text));
    let lines = paragraphs(&document);
    let props: Vec<_> = lines.iter().map(|line| &line.props).collect();
    for at in [0, 2] {
        assert_eq!((props[at].first_line, props[at].left), (Some(letters(5)), Some(letters(5))));
        assert_eq!(props[at].right, Some(letters(3)));
    }
    assert!(props[1].is_empty() && props[3].is_empty());
    // There is room for text whatever the file says.
    assert_eq!((props[4].left, props[4].right, props[4].first_line), (Some(letters(60)), None, None));
}

#[test]
fn lines_in_the_middle() {
    let document = whole(&file(
        b"\x03\x1d\0\0\x04ORDER FORM\r\n\x03\x21\0\0\x04\x05\x09###\x06\r\n\x03\x05\0\0\x04Text\r\n",
    ));
    let lines = paragraphs(&document);
    assert_eq!(texts(&document), ["ORDER FORM", "#", "Text"]);
    let alignments: Vec<_> = lines.iter().map(|line| line.props.alignment).collect();
    assert_eq!(alignments, [Some(Alignment::Center), Some(Alignment::Center), None]);
    assert_eq!((lines[0].props.first_line, lines[2].props.first_line), (None, Some(letters(5))));
}

#[test]
fn what_is_lost() {
    let data = file(&[b"One ", &drawing(b"a \r\n picture")[..], b" two\x05\x02May 5\x06\x0c"].concat());
    let expected =
        [(What::Character, How::Dropped), (What::Picture, How::Dropped), (What::Field, How::Replaced)];
    assert_eq!(lost(&data), expected);
    assert_eq!(texts(&read(&data).0), ["One  twoMay 5"]);
    // A drawing without its end is none.
    assert_eq!(lost(&file(b"\x01\x05\0\0\0abc")), [(What::Character, How::Dropped)]);
}

#[test]
fn pages() {
    let sized = |lines: u8, text: &[u8]| {
        let mut data = file(text);
        data[16] = lines;
        whole(&data).sections[0].page
    };
    let page = sized(55, b"");
    assert_eq!((page.margins.top, page.margins.bottom), (Length::points(60), Length::points(72)));
    let page = sized(84, b"");
    assert_eq!((page.height, page.margins.top), (Length::points(1008), Length::ZERO));
    // Lines that somebody ended at the edge of the screen.
    let page = sized(60, &[&[b'a'; 78][..], b"  \r\nb"].concat());
    assert_eq!(page.margins.left, Length::points(306) - letters(39));
    // They run on.
    assert_eq!(sized(60, &[b'a'; 200]).margins.left, Length::points(54));
}
