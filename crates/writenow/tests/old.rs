//! What a document becomes in a file of WriteNow 2.2.

use std::sync::Arc;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use docmeleon_writenow::{
    Alignment as Along, File, Item, Pages, Parts, Start, Text, Version, open, save, version,
};

fn paragraph(text: &str) -> Paragraph {
    Paragraph { inlines: vec![Inline::text(text)], ..Paragraph::default() }
}

fn document(all: Vec<Paragraph>) -> Document {
    let blocks = all.into_iter().map(Block::Paragraph).collect();
    Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() }
}

fn points(n: i64) -> Option<Length> {
    Some(Length::points(n))
}

/// Has a look at the file and its parts, and gives the document that it is and what was lost.
fn written(document: &Document, look: impl FnOnce(&[u8], &Parts<'_>)) -> (Document, Losses) {
    let limits = Limits::default();
    let (data, losses) = save(document, Version::Old, &limits).expect("a file");
    let file = File::parse(&data).unwrap();
    assert_eq!(file.version(), Version::Old);
    let parts = file.parts(&limits).unwrap();
    assert_eq!(parts.damaged, 0);
    look(&data, &parts);
    (open(&data, &limits).unwrap().0, losses)
}

fn kinds(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

/// The letters of a text, with a field as its number.
fn words(text: &Text) -> String {
    let word = |item: &Item| match item {
        Item::Letters(letters) => letters.escape_ascii().to_string(),
        Item::Field(what) => format!("[{what}]"),
        Item::Note => "[note]".to_owned(),
        Item::Header => "[header]".to_owned(),
        _ => String::new(),
    };
    text.items.iter().map(word).collect()
}

fn all_words(texts: &[Text]) -> Vec<String> {
    texts.iter().map(words).collect()
}

/// A picture of QuickDraw's that is as long as this and shows nothing.
fn picture(len: usize) -> Picture {
    let mut data = vec![0; len];
    data[..10].copy_from_slice(&[0, 0, 0, 0, 0, 0, 0, 40, 0, 60]);
    Picture { kind: PictureKind::Pict, data: Arc::from(data) }
}

fn placed(number: u32) -> Inline {
    Inline::new(InlineKind::Picture(PlacedPicture::new(PictureId(number))))
}

#[test]
fn the_head_is_there_twice() {
    written(&document(vec![paragraph("Hello")]), |data, parts| {
        assert_eq!(version(data), Some(Version::Old));
        assert_eq!(data[..8], [0; 8]);
        assert_eq!(data[0x008..0x104], data[0x104..0x200]);
        // How long the file is.
        assert_eq!(data[0xc0..0xc4], (data.len() as u32).to_be_bytes());
        // A page of 612 by 792 points, at 72 to an inch.
        assert_eq!(data[0x84..0x88], [3, 0x18, 2, 0x64]);
        assert_eq!(data[0x7c..0x80], [0, 72, 0, 72]);
        assert_eq!(all_words(&parts.main), ["Hello\\r"]);
    });
}

#[test]
fn what_it_has_not() {
    let look = CharProps {
        color: Some(Color::Rgb(Rgb { red: 0xffff, green: 0, blue: 0 })),
        strike: Some(Strike::Single),
        underline: Some(Underline::Double),
        ..CharProps::default()
    };
    let mut p = paragraph("a");
    p.inlines[0].props = look;
    p.style = Some(StyleId(0));
    let mut document = document(vec![p]);
    let of_style = CharProps { bold: Some(true), font: Some("Garamond".into()), ..CharProps::default() };
    document.styles = vec![Style { name: "Loud".to_owned(), chars: of_style, ..Style::default() }];
    let (again, losses) = written(&document, |_, _| ());
    // The text has the look of its style.
    let Block::Paragraph(p) = &again.sections[0].blocks[0] else { panic!("a paragraph") };
    let props = again.chars_at(&p.inlines[0].props, None, None);
    assert_eq!((props.bold, props.underline), (Some(true), Some(Underline::Single)));
    assert_eq!((props.color, props.strike, props.font.as_deref()), (None, None, Some("Geneva")));
    assert!(again.styles.is_empty());
    let mut kinds = kinds(&losses);
    kinds.sort_by_key(|kind| format!("{kind:?}"));
    let expected = [
        (What::CharacterFormat, How::Approximated, 1),
        (What::CharacterFormat, How::Dropped, 2),
        (What::Font, How::Replaced, 1),
        (What::Style, How::Dropped, 1),
    ];
    assert_eq!(kinds, expected);
}

#[test]
fn a_table_becomes_lines() {
    let cell = |text: &str| {
        let blocks = vec![Block::Paragraph(paragraph(text))];
        Cell { width: Length::points(100), blocks, ..Cell::default() }
    };
    let row = |a, b| Row { cells: vec![cell(a), cell(b)], ..Row::default() };
    let mut document = document(vec![paragraph("before")]);
    let blocks = &mut document.sections[0].blocks;
    blocks.push(Block::Table(Table { rows: vec![row("a", "b"), row("c", "d")] }));
    blocks.push(Block::Paragraph(paragraph("after")));
    let (_, losses) = written(&document, |_, parts| {
        assert_eq!(all_words(&parts.main), ["before\\ra\\tb\\rc\\td\\rafter\\r"]);
        let ruler = parts.main[0].items.iter().filter_map(|item| match item {
            Item::Ruler(ruler) => Some(ruler.tabs.iter().map(|tab| tab.position).collect::<Vec<_>>()),
            _ => None,
        });
        // From the edge of the paper, with a margin of an inch.
        assert_eq!(ruler.collect::<Vec<_>>(), [vec![], vec![172, 272], vec![]]);
    });
    assert_eq!(kinds(&losses), [(What::Table, How::Approximated, 1)]);
    // The first layer has no other way for one.
    let limits = Limits::default();
    let new = save(&document, Version::New, &limits).unwrap().0;
    let parts = File::parse(&new).unwrap();
    let parts = parts.parts(&limits).unwrap();
    assert_eq!(File::from_parts(&parts, Version::Old), Err(Error::DoesNotFit(What::Table)));
}

#[test]
fn a_new_column_is_a_new_page() {
    let mut p = paragraph("b");
    p.inlines.insert(0, Inline::new(InlineKind::Break(Break::Column)));
    let mut document = document(vec![paragraph("a"), p]);
    document.sections[0].columns.count = 2;
    let (_, losses) = written(&document, |_, parts| {
        assert_eq!(all_words(&parts.main), ["a\\r", "b\\r"]);
        assert_eq!(parts.main[1].start, Start::Page);
        assert_eq!(parts.setup.columns, 2);
    });
    assert_eq!(kinds(&losses), [(What::ParagraphFormat, How::Approximated, 1)]);
}

#[test]
fn headers_make_room_for_the_text() {
    let band = |text: &str| Some(vec![Block::Paragraph(paragraph(text))]);
    let mut document = document(vec![paragraph("a")]);
    document.even_pages_differ = true;
    let section = &mut document.sections[0];
    section.page.margins.top = Length::points(144);
    section.page.header = Length::ZERO;
    section.headers = Bands { other: band("odd"), even: band("even"), ..Bands::default() };
    let (again, _) = written(&document, |_, parts| {
        // The text of the page starts below the header, which is as high as its text: so an empty line fills it.
        assert_eq!(words(&parts.bands[0]), "odd\\r\\r");
        assert_eq!(i64::from(parts.bands[0].height) + 1, i64::from(parts.setup.header));
        assert_eq!(all_words(&parts.main), ["[header]a\\r"]);
        assert_eq!(
            (words(&parts.bands[2]), &parts.band_pages[..]),
            ("even\\r\\r".to_owned(), &[Pages::Even][..])
        );
    });
    let section = &again.sections[0];
    assert_eq!(section.page.margins, document.sections[0].page.margins);
    assert!(again.even_pages_differ && section.headers.even.is_some());
}

#[test]
fn the_first_line_of_the_first_header_has_no_look() {
    let band = |text: &str| Some(vec![Block::Paragraph(paragraph(text))]);
    let mut document = document(vec![paragraph("a")]);
    let section = &mut document.sections[0];
    section.page.margins.top = Length::points(144);
    section.page.header = Length::points(36);
    section.headers = Bands { other: band("header"), ..Bands::default() };
    let mut second = document.sections[0].clone();
    second.headers = Bands { other: band("another"), ..Bands::default() };
    let third = document.sections[0].clone();
    document.sections.extend([second, third]);
    written(&document, |_, parts| {
        // WriteNow 4 forgets it, and gives the line 16 points; the next one makes up the rest.
        let rulers = parts.bands[0].items.iter().filter_map(|item| match item {
            Item::Ruler(ruler) => Some((ruler.spacing, ruler.fixed)),
            _ => None,
        });
        assert_eq!(rulers.take(2).collect::<Vec<_>>(), [(16, false), (20, true)]);
        assert!(words(&parts.bands[0]).starts_with("\\r\\rheader\\r"), "{}", words(&parts.bands[0]));
        // In a later one that line would look as the text before it.
        let headers: Vec<_> = parts.bands.iter().filter(|band| words(band).contains("er\\r")).collect();
        assert_eq!(headers.len(), 3);
        for header in &headers[1..] {
            assert!(
                matches!(&header.items[0], Item::Ruler(ruler) if (ruler.spacing, ruler.fixed) == (36, true))
            );
            assert_eq!(words(header).split("er").next().map(|before| before.matches("\\r").count()), Some(1));
        }
    });
}

#[test]
fn a_long_text_is_in_blocks() {
    let kept = ParaProps { keep_together: Some(true), ..ParaProps::default() };
    let line = "word ".repeat(20);
    let mut all: Vec<_> = (0..100).map(|_| paragraph(&line)).collect();
    all.push(Paragraph { props: kept, ..paragraph(&line.repeat(8)) });
    let (again, losses) = written(&document(all), |_, parts| {
        let letters: Vec<_> = parts.main.iter().map(|text| (words(text).len(), text.keep)).collect();
        assert_eq!(letters.len(), 21);
        // The return is two letters here.
        assert!(letters[..20].iter().all(|&text| text == (5 * 102, false)), "{letters:?}");
        assert_eq!(letters[20], (802, true));
    });
    assert_eq!(losses, Losses::new());
    assert_eq!(again.sections[0].blocks.len(), 101);
}

#[test]
fn what_is_too_long_for_a_block() {
    let limits = Limits::default();
    let mut p = paragraph("a");
    p.inlines.extend([placed(0), Inline::text("b"), placed(1), Inline::text("c"), placed(2)]);
    let mut document = document(vec![paragraph(&"word ".repeat(12_000)), p]);
    document.pictures = vec![picture(40_000), picture(30_000), picture(70_000)];
    let (again, losses) = written(&document, |data, parts| {
        assert_eq!(parts.pictures.iter().map(|data| data.len()).collect::<Vec<_>>(), [40_000, 30_000]);
        assert_eq!(all_words(&parts.main)[2..], ["ab\\r", "c\\r"]);
        assert!(data.len() > 130_000);
    });
    assert_eq!(again.sections[0].blocks.len(), 4);
    let expected = [(What::Picture, How::Dropped, 1), (What::ParagraphFormat, How::Approximated, 2)];
    let mut kinds = kinds(&losses);
    kinds.sort_by_key(|kind| kind.2);
    assert_eq!(kinds, expected);

    // A place in a file has three bytes.
    let many = (0..500).map(|_| Paragraph { inlines: vec![placed(0)], ..Paragraph::default() });
    let mut document = self::document(many.collect());
    document.pictures = vec![picture(40_000)];
    let result = save(&document, Version::Old, &limits);
    assert!(matches!(result, Err(Error::DoesNotFit(_))), "{:?}", result.map(|saved| saved.0.len()));
}

#[test]
fn a_picture_is_whole() {
    let mut document = document(vec![paragraph("a")]);
    let crop = Sides { left: Length::points(20), ..Sides::default() };
    let cut =
        PlacedPicture { width: points(40), height: points(40), crop, ..PlacedPicture::new(PictureId(0)) };
    document.sections[0].blocks = vec![Block::Paragraph(Paragraph {
        inlines: vec![Inline::new(InlineKind::Picture(cut))],
        ..Paragraph::default()
    })];
    document.pictures = vec![picture(100)];
    let (_, losses) = written(&document, |_, parts| {
        let placed = parts.main[0].items.iter().find_map(|item| match item {
            Item::Picture(placed) => Some(placed.shown),
            _ => None,
        });
        assert_eq!(placed, Some([-40, 0, 0, 60]));
    });
    assert_eq!(kinds(&losses), [(What::Picture, How::Approximated, 1)]);
}

#[test]
fn what_it_does_not_show_is_in_the_file() {
    let mut note = paragraph(" Łódź");
    note.inlines.insert(0, Inline::new(InlineKind::NoteNumber));
    let mut p = paragraph("Żółw");
    p.props.above = points(6);
    p.props.alignment = Some(Alignment::Center);
    p.inlines.push(Inline::new(InlineKind::Note(NoteId(0))));
    let mut document = document(vec![p]);
    document.notes = vec![Note { blocks: vec![Block::Paragraph(note)], ..Note::default() }];
    let (again, losses) = written(&document, |_, parts| {
        assert_eq!(all_words(&parts.main), ["\\x97w[note]\\r"]);
        assert_eq!(all_words(&parts.notes), ["[3] \\x97d\\r"]);
        let Some(Item::Ruler(ruler)) = parts.main[0].items.first() else { panic!("a ruler") };
        assert_eq!(ruler.alignment, Along::Center);
    });
    let Block::Paragraph(p) = &again.sections[0].blocks[0] else { panic!("a paragraph") };
    assert_eq!((&p.inlines[0].kind, p.props.above), (&InlineKind::Text("Żółw".to_owned()), points(6)));
    let Block::Paragraph(note) = &again.notes[0].blocks[0] else { panic!("a paragraph") };
    assert_eq!(note.inlines[1].kind, InlineKind::Text(" Łódź".to_owned()));
    // It is told, as WriteNow does not show it.
    let expected = [(What::Character, How::Replaced, 4), (What::ParagraphFormat, How::Dropped, 1)];
    assert_eq!(kinds(&losses), expected);
}
