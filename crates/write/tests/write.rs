//! What is written, from documents made by hand.

use std::sync::Arc;

use docmeleon_core::{How, Length, Limits, Losses, What};
use docmeleon_text::*;
use docmeleon_write::{Alignment as Along, Band, File, Look, Paper, Ruler, Stop, write};

fn twips(n: i64) -> Length {
    Length::twips(n)
}

fn paragraph(text: &str) -> Paragraph {
    Paragraph { inlines: vec![Inline::text(text)], ..Paragraph::default() }
}

fn document(blocks: Vec<Block>) -> Document {
    Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() }
}

fn file(document: &Document) -> (File<'static>, Vec<(What, How)>) {
    let (file, losses): (_, Losses) = write(document, &Limits::default()).unwrap();
    (file, losses.iter().map(|loss| (loss.what, loss.how)).collect())
}

fn text_of(document: &Document) -> Vec<u8> {
    file(document).0.parts(&Limits::default()).unwrap().text.to_vec()
}

#[test]
fn paragraphs_and_pages() {
    let mut second = paragraph("Two");
    second.props.page_break_before = Some(true);
    let mut third = paragraph("Three");
    third
        .inlines
        .extend([InlineKind::LineBreak, InlineKind::Tab, InlineKind::Break(Break::Page)].map(Inline::new));
    let all = vec![paragraph("One"), second, third, Paragraph::default()];
    let document = document(all.into_iter().map(Block::Paragraph).collect());
    let (file, lost) = file(&document);
    let parts = file.parts(&Limits::default()).unwrap();
    assert_eq!(&parts.text[..], b"One\r\n\x0cTwo\r\nThree\r\n\t\r\n\x0c\r\n");
    assert_eq!(lost, [(What::ParagraphFormat, How::Approximated)]);
    // The last paragraph is empty, and has a place after the text.
    let ends: Vec<_> = parts.rulers.iter().map(|ruler| ruler.0).collect();
    assert_eq!(ends, [5, 6, 11, 18, 21, 22, 24, 26]);
    assert_eq!(text_of(&Document::default()), b"");
}

/// What Write and other programs look at first.
#[test]
fn the_head() {
    let (file, _) = file(&document(vec![Block::Paragraph(paragraph("One"))]));
    let data = file.to_bytes();
    let word = |at: usize| u16::from_le_bytes([data[2 * at], data[2 * at + 1]]);
    assert_eq!([0, 1, 2, 7, 8].map(word), [0xbe31, 0, 0xab00, 131, 0]);
    // The paper is not the usual one, so there are pages for it.
    assert_eq!([9, 10, 11, 12, 13, 14, 48].map(word), [3, 4, 4, 5, 6, 6, 7]);
    assert_eq!(data.len(), 7 * 128);
    let looks = &data[2 * 128..3 * 128];
    assert_eq!((&looks[..8], looks[127]), (&[128, 0, 0, 0, 131, 0, 0, 0][..], 1));
}

#[test]
fn letters() {
    let half_points = |n: i64| Some(twips(10 * n));
    let props = [
        CharProps {
            font: Some("Arial".into()),
            size: half_points(20),
            bold: Some(true),
            ..CharProps::default()
        },
        CharProps { position: Some(Position::Super), size: half_points(20), ..CharProps::default() },
        CharProps { strike: Some(Strike::Single), size: half_points(20), ..CharProps::default() },
    ];
    let inlines = props.into_iter().map(|props| Inline { props, ..Inline::text("x") }).collect();
    let p = Paragraph { inlines, ..Paragraph::default() };
    let (file, lost) = file(&document(vec![Block::Paragraph(p)]));
    let parts = file.parts(&Limits::default()).unwrap();
    let arial = parts.fonts.iter().position(|font| &font.name[..] == b"Arial").unwrap() as u16;
    let plain = Look { size: 20, font: parts.looks[2].1.font, ..Look::default() };
    let expected = [
        (1, Look { bold: true, font: arial, ..plain }),
        (2, Look { size: 16, raised: 3, ..plain }),
        (3, plain),
    ];
    assert_eq!(parts.looks, expected);
    assert_eq!(lost, [(What::CharacterFormat, How::Dropped), (What::CharacterFormat, How::Approximated)]);
}

#[test]
fn letters_of_other_countries() {
    let mut document =
        document(vec![Block::Paragraph(paragraph("a“é” Привет, ελ 日本 \u{2011}\u{1f600}\u{ad}"))]);
    document.default_chars.font = Some("Arial".into());
    let (file, lost) = file(&document);
    let parts = file.parts(&Limits::default()).unwrap();
    let names: Vec<_> = parts.fonts.iter().map(|font| font.name.to_vec()).collect();
    assert_eq!(names, [&b"Arial"[..], b"Arial CYR", b"Arial Greek", b"\x82l\x82r \x96\xbe\x92\xa9"]);
    assert_eq!(&parts.text[..], b"a\x93\xe9\x94 \xcf\xf0\xe8\xe2\xe5\xf2, \xe5\xeb \x93\xfa\x96{ -?\x1f");
    let expected =
        [(What::Font, How::Replaced), (What::Character, How::Approximated), (What::Character, How::Replaced)];
    assert!(expected.iter().all(|loss| lost.contains(loss)) && lost.len() == 3, "{lost:?}");
    let (again, _) = docmeleon_write::read(&file, &Limits::default()).unwrap();
    let Block::Paragraph(p) = &again.sections[0].blocks[0] else { panic!() };
    let text: String =
        p.inlines.iter().map(|i| if let InlineKind::Text(t) = &i.kind { &t[..] } else { "" }).collect();
    assert_eq!(text, "a“é” Привет, ελ 日本 -?\u{ad}");
}

#[test]
fn rulers() {
    let mut p = paragraph("1.");
    p.inlines.extend([Inline::new(InlineKind::Tab), Inline::text("One")]);
    let tab = |at, kind| TabStop { position: twips(at), kind, ..TabStop::default() };
    p.props = ParaProps {
        alignment: Some(Alignment::Justify),
        left: Some(twips(500)),
        first_line: Some(twips(-500)),
        line_spacing: Some(LineSpacing::Multiple(Lines::new(3, 2))),
        tabs: Some(vec![tab(2000, TabKind::Decimal), tab(3000, TabKind::Center)]),
        above: Some(twips(120)),
        ..ParaProps::default()
    };
    let (file, lost) = file(&document(vec![Block::Paragraph(p)]));
    let parts = file.parts(&Limits::default()).unwrap();
    let stop = |at, is_decimal| Stop { at, is_decimal };
    let expected = Ruler {
        alignment: Along::Justify,
        left: 500,
        first: -500,
        spacing: 360,
        // The first one is where the text goes on after the number.
        stops: vec![stop(500, false), stop(2000, true), stop(3000, false)],
        ..Ruler::default()
    };
    assert_eq!(parts.rulers, [(8, expected)]);
    let expected = [(What::ParagraphFormat, How::Dropped), (What::ParagraphFormat, How::Approximated)];
    assert_eq!(lost, expected);
}

#[test]
fn headers_and_footers() {
    let blocks = |all: &[&str]| all.iter().map(|text| Block::Paragraph(paragraph(text))).collect::<Vec<_>>();
    let mut document = document(blocks(&["Text"]));
    let section = &mut document.sections[0];
    section.first_page_differs = true;
    section.first_page = Some(3);
    section.headers =
        Bands { other: Some(blocks(&["Head", "More"])), first: Some(blocks(&["Head"])), even: None };
    let mut page = paragraph("Page ");
    page.inlines
        .push(Inline::new(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() })));
    section.footers.other = Some(vec![Block::Paragraph(page)]);
    let (file, lost) = file(&document);
    assert_eq!(lost, []);
    let parts = file.parts(&Limits::default()).unwrap();
    assert_eq!(&parts.text[..], b"Head\r\nMore\r\nPage \x01\r\nText");
    let band = |is_footer, on_first_page| Some(Band { is_footer, on_first_page });
    let bands: Vec<_> = parts.rulers.iter().map(|ruler| (ruler.1.left, ruler.1.band)).collect();
    let expected =
        [(1440, band(false, true)), (1440, band(false, false)), (1440, band(true, false)), (0, None)];
    assert_eq!(bands, expected);
    let expected = Paper {
        first_page: Some(3),
        left: 1440,
        text_width: 9360,
        header: 720,
        footer: 15_120,
        ..Paper::default()
    };
    assert_eq!(parts.paper, expected);
    // The first page has something else: it goes without.
    document.sections[0].headers.first = Some(blocks(&["Other"]));
    assert_eq!(self::file(&document).1, [(What::Header, How::Dropped)]);
}

#[test]
fn tables_and_notes() {
    let cell = |text: &str, width| Cell {
        width: twips(width),
        blocks: vec![Block::Paragraph(paragraph(text))],
        ..Cell::default()
    };
    let row = Row { cells: vec![cell("a", 2000), cell("b", 1000), cell("c", 900)], ..Row::default() };
    let mut p = paragraph("Text");
    p.inlines.push(Inline::new(InlineKind::Note(NoteId(0))));
    let mut document = document(vec![Block::Table(Table { rows: vec![row] }), Block::Paragraph(p)]);
    let mut note = paragraph(" the note");
    note.inlines.insert(0, Inline::new(InlineKind::NoteNumber));
    document.notes.push(Note { kind: NoteKind::Footnote, mark: None, blocks: vec![Block::Paragraph(note)] });
    let (file, lost) = file(&document);
    let parts = file.parts(&Limits::default()).unwrap();
    assert_eq!(&parts.text[..], b"a\tb\tc\r\nText1\r\n1 the note");
    assert_eq!(parts.rulers[0].1.stops, [2000, 3000].map(|at| Stop { at, is_decimal: false }));
    assert_eq!(lost, [(What::Table, How::Approximated), (What::Note, How::Approximated)]);
}

#[test]
fn pictures() {
    let mut document = Document::default();
    let mut dib = vec![0; 56];
    dib[..16].copy_from_slice(&[40, 0, 0, 0, 96, 0, 0, 0, 48, 0, 0, 0, 1, 0, 1, 0]);
    for (kind, data) in [
        (PictureKind::Wmf, vec![1, 0, 9, 0]),
        (PictureKind::Dib, dib.clone()),
        (PictureKind::Png, vec![1; 50]),
    ] {
        document.pictures.push(Picture { kind, data: Arc::from(data) });
    }
    let placed = |n, size: Option<Length>| {
        Inline::new(InlineKind::Picture(PlacedPicture {
            picture: PictureId(n),
            width: size,
            height: size,
            crop: Sides::default(),
            description: None,
        }))
    };
    let alone = |inline| Block::Paragraph(Paragraph { inlines: vec![inline], ..Paragraph::default() });
    let mut among = paragraph("a");
    among.inlines.extend([placed(1, None), Inline::text("b")]);
    let blocks = vec![alone(placed(0, Some(twips(2880)))), Block::Paragraph(among), alone(placed(2, None))];
    document.sections.push(Section { blocks, ..Section::default() });
    let (file, lost) = file(&document);
    assert_eq!(lost, [(What::ParagraphFormat, How::Approximated), (What::Picture, How::Dropped)]);
    let parts = file.parts(&Limits::default()).unwrap();
    assert!(parts.has_objects);
    let are_pictures: Vec<_> = parts.rulers.iter().map(|ruler| ruler.1.is_picture).collect();
    assert_eq!(are_pictures, [true, false, true, false, false]);
    let (again, losses) = docmeleon_write::read(&file, &Limits::default()).unwrap();
    assert!(losses.is_empty());
    assert_eq!(again.pictures, document.pictures[..2]);
    let sizes = again.sections[0].blocks.iter().filter_map(|block| match block {
        Block::Paragraph(p) => p.inlines.iter().find_map(|inline| match &inline.kind {
            InlineKind::Picture(placed) => Some([placed.width, placed.height]),
            _ => None,
        }),
        _ => None,
    });
    let expected = [[Some(twips(2880)); 2], [Some(twips(1440)), Some(twips(720))]];
    assert_eq!(sizes.collect::<Vec<_>>(), expected);
}
