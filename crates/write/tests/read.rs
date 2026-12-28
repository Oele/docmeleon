//! What is read, from files made by hand.

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_text::*;
use docmeleon_write::{
    Alignment as Along, Band, File, Font, Look, Paper, Parts, Ruler, Stop, is_write, read, write,
};

fn twips(n: i64) -> Length {
    Length::twips(n)
}

fn font(name: &[u8]) -> Font<'_> {
    Font { family: 0, name: name.into() }
}

/// Parts with this text in one font, each line a paragraph as usual.
fn parts(text: &[u8]) -> Parts<'_> {
    let mut parts = Parts { text: text.into(), fonts: vec![font(b"Arial")], ..Parts::default() };
    parts.looks.extend((!text.is_empty()).then_some((text.len(), Look::default())));
    let ends = text.iter().enumerate().filter(|(_, b)| matches!(b, b'\n' | 0x0c)).map(|(at, _)| at + 1);
    parts.rulers = ends.map(|end| (end, Ruler::default())).collect();
    parts.rulers.push((text.len() + 2, Ruler::default()));
    parts
}

fn open(parts: &Parts<'_>) -> (Document, Losses) {
    let file = File::from_parts(parts).unwrap();
    let bytes = file.to_bytes();
    assert!(is_write(&bytes));
    let again = File::parse(&bytes).unwrap();
    assert_eq!(&again.parts(&Limits::default()).unwrap(), parts);
    read(&again, &Limits::default()).unwrap()
}

fn open_well(parts: &Parts<'_>) -> Document {
    let (document, losses) = open(parts);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let paragraph = |block: &Block| matches!(block, Block::Paragraph(_));
    assert!(blocks.iter().all(paragraph));
    blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect()
}

fn body(document: &Document) -> Vec<&Paragraph> {
    paragraphs(&document.sections[0].blocks)
}

/// The text of a paragraph, with a sign for what is not text.
fn text(p: &Paragraph) -> String {
    let piece = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::LineBreak => "↵".into(),
        InlineKind::Field(Field { kind: FieldKind::PageNumber, .. }) => "№".into(),
        InlineKind::Picture(_) => "▣".into(),
        other => panic!("{other:?}"),
    };
    p.inlines.iter().map(piece).collect()
}

fn texts(document: &Document) -> Vec<String> {
    body(document).into_iter().map(text).collect()
}

#[test]
fn lines_of_every_kind() {
    let document = open_well(&parts(b"One\r\nTwo\tand\x0bmore\r\nThree\nFo\x1fur\r\nFive"));
    assert_eq!(texts(&document), ["One", "Two→and↵more", "Three", "Fo\u{ad}ur", "Five"]);
    // Where the text ends with the end of a paragraph, there is an empty one after it.
    assert_eq!(texts(&open_well(&parts(b"One\r\n"))), ["One", ""]);
    assert_eq!(texts(&open_well(&parts(b""))), [""]);
    // A carriage return alone ends nothing.
    let (document, losses) = open(&parts(b"a\x02b\r\r\n"));
    assert_eq!(texts(&document), ["ab", ""]);
    assert_eq!(
        losses.iter().map(|l| (l.what, l.how, l.count)).collect::<Vec<_>>(),
        [(What::Character, How::Dropped, 2)]
    );
}

#[test]
fn pages() {
    let document = open_well(&parts(b"One\r\n\x0cTwo\x0c\x0cThree\r\n\x0c"));
    assert_eq!(texts(&document), ["One", "Two", "", "Three", ""]);
    let breaks: Vec<_> = body(&document).iter().map(|p| p.props.page_break_before).collect();
    assert_eq!(breaks, [None, Some(true), Some(true), Some(true), Some(true)]);
    // A page break at the start leaves the first page empty.
    let document = open_well(&parts(b"\x0cOne"));
    assert_eq!(texts(&document), ["", "One"]);
}

#[test]
fn looks() {
    let mut parts = parts(b"plain, bold, up and more");
    parts.fonts.push(font(b"Times New Roman"));
    let plain = Look { size: 20, ..Look::default() };
    parts.looks = vec![
        (7, plain),
        (13, Look { bold: true, italic: true, underline: true, ..plain }),
        (15, Look { size: 16, raised: 3, ..plain }),
        (19, Look { size: 21, raised: -2, font: 1, ..plain }),
        (24, plain),
    ];
    let document = open_well(&parts);
    let half_points = |n: i64| twips(10 * n);
    let chars = &document.default_chars;
    assert_eq!((chars.font.as_deref(), chars.size), (Some("Arial"), Some(half_points(20))));
    let inlines = &body(&document)[0].inlines;
    assert_eq!(inlines.len(), 5);
    let expected = CharProps {
        bold: Some(true),
        italic: Some(true),
        underline: Some(Underline::Single),
        ..CharProps::default()
    };
    assert_eq!((&inlines[0].props, &inlines[1].props), (&CharProps::default(), &expected));
    let raised = |by: i64| Some(Position::Raised(half_points(by)));
    assert_eq!((inlines[2].props.size, inlines[2].props.position), (Some(half_points(16)), raised(3)));
    assert_eq!(
        (inlines[3].props.font.as_deref(), inlines[3].props.position),
        (Some("Times New Roman"), raised(-2))
    );
}

#[test]
fn rulers() {
    let mut parts = parts(b"a\r\nb\r\nc\r\nd");
    let stops = vec![Stop { at: 700, is_decimal: false }, Stop { at: 1500, is_decimal: true }];
    parts.rulers[0].1 =
        Ruler { alignment: Along::Justify, left: 720, right: 360, first: -360, stops, ..Ruler::default() };
    parts.rulers[1].1 = Ruler { alignment: Along::Center, spacing: 360, ..Ruler::default() };
    parts.rulers[2].1 = Ruler { alignment: Along::Right, spacing: 480, ..Ruler::default() };
    let document = open_well(&parts);
    let props: Vec<_> = body(&document).into_iter().map(|p| p.props.clone()).collect();
    let stop = |at, kind| TabStop { position: twips(at), kind, ..TabStop::default() };
    let first = ParaProps {
        alignment: Some(Alignment::Justify),
        left: Some(twips(720)),
        right: Some(twips(360)),
        first_line: Some(twips(-360)),
        tabs: Some(vec![stop(700, TabKind::Left), stop(1500, TabKind::Decimal)]),
        ..ParaProps::default()
    };
    assert_eq!((&props[0], &props[3]), (&first, &ParaProps::default()));
    let spacing = |halves| Some(LineSpacing::Multiple(Lines::new(halves, 2)));
    assert_eq!((props[1].alignment, props[1].line_spacing), (Some(Alignment::Center), spacing(3)));
    assert_eq!((props[2].alignment, props[2].line_spacing), (Some(Alignment::Right), spacing(4)));
    assert_eq!(document.default_tab, Some(twips(720)));
}

#[test]
fn paper() {
    let mut parts = parts(b"a");
    parts.paper = Paper {
        height: 16_840,
        width: 11_900,
        first_page: Some(7),
        top: 1000,
        text_height: 14_000,
        left: 1700,
        text_width: 9000,
        header: 500,
        footer: 16_000,
    };
    let document = open_well(&parts);
    let Section { page, first_page, .. } = &document.sections[0];
    assert_eq!((page.width, page.height, *first_page), (twips(11_900), twips(16_840), Some(7)));
    let Sides { top, right, bottom, left } = page.margins;
    assert_eq!([top, right, bottom, left], [1000, 1200, 1840, 1700].map(twips));
    assert_eq!([page.header, page.footer], [500, 840].map(twips));
    // Text that is wider than its paper: the paper is taken as if nothing was said.
    parts.paper.text_width = 20_000;
    let (document, losses) = open(&parts);
    assert_eq!(document.sections[0].page.width, twips(12_240));
    assert!(losses.iter().any(|loss| (loss.what, loss.how) == (What::Section, How::Replaced)));
}

#[test]
fn headers_and_footers() {
    let mut parts = parts(b"Head\r\nMore\r\nPage \x01\r\nText");
    let band = |is_footer, on_first_page| Some(Band { is_footer, on_first_page });
    let edges = Ruler { left: 1800, right: 1800, ..Ruler::default() };
    parts.rulers[0].1 = Ruler { band: band(false, true), ..edges.clone() };
    parts.rulers[1].1 = Ruler { band: band(false, false), left: 2000, ..edges.clone() };
    parts.rulers[2].1 = Ruler { band: band(true, false), ..edges };
    let number = Look { is_page_number: true, ..Look::default() };
    parts.looks = vec![(17, Look::default()), (18, number), (24, Look::default())];
    let document = open_well(&parts);
    let section = &document.sections[0];
    assert_eq!(texts(&document), ["Text"]);
    assert!(section.first_page_differs);
    let all = |blocks: &Option<Vec<Block>>| {
        blocks.as_ref().map(|blocks| paragraphs(blocks).into_iter().map(text).collect::<Vec<_>>())
    };
    let named = |names: &[&str]| Some(names.iter().map(|name| (*name).to_owned()).collect());
    assert_eq!(
        (all(&section.headers.other), all(&section.headers.first)),
        (named(&["Head", "More"]), named(&["Head"]))
    );
    assert_eq!((all(&section.footers.other), all(&section.footers.first)), (named(&["Page №"]), None));
    // Another header among the text is of a section that Write does not have.
    parts.rulers.rotate_right(1);
    let ends = [6, 12, 20, 26];
    parts.rulers.iter_mut().zip(ends).for_each(|(ruler, end)| ruler.0 = end);
    let (other, losses) = open(&parts);
    assert_eq!((texts(&other), &other.sections[0].headers.other), (vec!["Head".to_owned()], &None));
    assert_eq!(
        losses.iter().map(|l| (l.what, l.how, l.count)).collect::<Vec<_>>(),
        [(What::Header, How::Dropped, 3)]
    );
    // Their edges are said from those of the paper.
    let header = paragraphs(section.headers.other.as_ref().unwrap());
    assert_eq!([header[0].props.left, header[1].props.left], [None, Some(twips(200))]);
}

#[test]
fn fonts_of_signs_and_of_other_countries() {
    let mut parts = parts(b"\xb7 \xcf\xf0\xe8 \x90V\x90\xa2");
    parts.fonts = vec![font(b"Symbol"), font(b"Arial Cyr"), font(b"\x96\xbe\x92\xa9")];
    let look = |font| Look { font, ..Look::default() };
    parts.looks = vec![(2, look(0)), (6, look(1)), (10, look(2))];
    let document = open_well(&parts);
    assert_eq!(texts(&document), ["\u{f0b7} При 新世"]);
    assert_eq!(
        body(&document)[0].inlines[2].props.font.as_deref().or(document.default_chars.font.as_deref()),
        Some("明朝")
    );
}

#[test]
fn what_is_known_of_fonts() {
    let mut parts = parts(b"abc");
    let named = |family, name: &'static [u8]| Font { family, name: name.into() };
    parts.fonts = vec![named(0x20, b"Arial"), named(0x40, b"Mine"), named(0, b"Its")];
    parts.looks = (0..3).map(|font| (usize::from(font) + 1, Look { font, ..Look::default() })).collect();
    let document = open_well(&parts);
    let known: Vec<_> = document.fonts.iter().map(|font| (&*font.name, font.family, font.is_fixed)).collect();
    assert_eq!(known, [("Mine", FontFamily::Script, None)]);
    let written = write(&document, &Limits::default()).unwrap().0;
    let written = written.parts(&Limits::default()).unwrap();
    let kinds =
        |parts: &Parts| parts.fonts.iter().map(|font| (font.family, font.name.to_vec())).collect::<Vec<_>>();
    assert_eq!(kinds(&written), kinds(&parts));
}

/// A picture as Write has it: its first word, the words with its sizes, and its bytes.
fn picture(kind: u16, words: &[(usize, u16)], data: &[u8]) -> Vec<u8> {
    let mut head = [0u16; 20];
    (head[0], head[15], head[18], head[19]) = (kind, 40, 1000, 1000);
    head[if kind == 0xe4 { 8 } else { 16 }] = data.len() as u16;
    words.iter().for_each(|&(at, word)| head[at] = word);
    let mut out: Vec<u8> = head.into_iter().flat_map(u16::to_le_bytes).collect();
    out.extend_from_slice(data);
    out
}

fn with_picture(data: &[u8]) -> (Document, Losses) {
    let text = [data, b"after"].concat();
    let mut parts = parts(b"");
    parts.text = text.clone().into();
    parts.looks = vec![(text.len(), Look::default())];
    parts.rulers = vec![
        (data.len(), Ruler { is_picture: true, left: 100, ..Ruler::default() }),
        (text.len() + 2, Ruler::default()),
    ];
    parts.has_objects = data[0] == 0xe4;
    open(&parts)
}

fn placed(document: &Document) -> (PictureKind, &[u8], [Option<Length>; 2]) {
    assert_eq!(texts(document), ["▣", "after"]);
    let InlineKind::Picture(placed) = &body(document)[0].inlines[0].kind else { panic!() };
    let picture = &document.pictures[placed.picture.0 as usize];
    (picture.kind, &picture.data, [placed.width, placed.height])
}

#[test]
fn metafiles_and_bitmaps() {
    let (document, losses) = with_picture(&picture(
        0x88,
        &[(4, 200), (5, 1440), (6, 720), (18, 500)],
        b"\x01\0\x09\0\x0d\x0a\x0c",
    ));
    assert!(losses.is_empty());
    let half = [Some(twips(720)), Some(twips(720))];
    assert_eq!(placed(&document), (PictureKind::Wmf, &b"\x01\0\x09\0\x0d\x0a\x0c"[..], half));
    assert_eq!(body(&document)[0].props.left, Some(twips(300)));
    // Without a size in twips the one in hundredths of a millimetre counts.
    let (document, _) = with_picture(&picture(8, &[(1, 2540), (2, 1270)], b"\x01\0\x09\0"));
    assert_eq!(placed(&document).2, [Some(twips(1440)), Some(twips(720))]);

    // One in the middle is there by its alignment, and not by how far it is said to be from the left.
    let mut parts = parts(b"");
    let data = picture(0x88, &[(4, 200), (5, 1440), (6, 720)], b"\x01\0\x09\0");
    parts.looks = vec![(data.len(), Look::default())];
    parts.rulers =
        vec![(data.len(), Ruler { is_picture: true, alignment: Along::Center, ..Ruler::default() })];
    parts.text = data.into();
    assert_eq!(body(&open_well(&parts))[0].props.left, None);

    // A bitmap of nine by two dots in black and white.
    let bitmap = [(9, 9), (10, 2), (11, 2), (12, 0x0101)];
    let (document, losses) = with_picture(&picture(0xe3, &bitmap, &[0x80, 0, 1, 0x80]));
    assert!(losses.is_empty());
    let (kind, data, size) = placed(&document);
    assert_eq!((kind, data.len(), data[48..52].to_vec()), (PictureKind::Dib, 56, vec![1, 0x80, 0, 0]));
    assert_eq!(size, [Some(twips(135)), Some(twips(30))]);
}

#[test]
fn objects() {
    let long = |n: usize| (n as u32).to_le_bytes().to_vec();
    let name = |name: &str| [long(name.len() + 1), name.as_bytes().to_vec(), vec![0]].concat();
    let shown = |kind: usize, name_: &str, data: &[u8]| {
        [long(0x501), long(kind), name(name_), long(2540), long(1270), long(data.len()), data.to_vec()]
            .concat()
    };
    let (document, losses) =
        with_picture(&picture(0xe4, &[(3, 1)], &shown(3, "METAFILEPICT", b"\x08\0\0\0\0\0\0\0\x01\0\x09\0")));
    assert!(losses.is_empty());
    let size = [Some(twips(1440)), Some(twips(720))];
    assert_eq!(placed(&document), (PictureKind::Wmf, &b"\x01\0\x09\0"[..], size));

    // One of Paintbrush, which has its file and no other picture.
    let mut file = b"BM\0\0\0\0\0\0\0\0\0\0\0\0\x28\0\0\0\x30\0\0\0\x60\0\0\0".to_vec();
    file.resize(80, 7);
    let object = [
        long(0x501),
        long(2),
        name("PBrush"),
        long(0),
        name("0 0 48 96"),
        long(80),
        file.clone(),
        vec![0; 8],
    ];
    let (document, losses) = with_picture(&picture(0xe4, &[(3, 2)], &object.concat()));
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    assert_eq!(lost, [(What::Object, How::Replaced)]);
    assert_eq!(placed(&document), (PictureKind::Dib, &file[14..], [Some(twips(720)), Some(twips(1440))]));

    // One that shows nothing that is known.
    let object = [long(0x501), long(2), name("Sound"), long(0), long(0), long(1), vec![1], vec![0; 8]];
    let (document, losses) = with_picture(&picture(0xe4, &[(3, 2)], &object.concat()));
    assert_eq!(texts(&document), ["", "after"]);
    assert_eq!(losses.iter().map(|l| (l.what, l.how)).collect::<Vec<_>>(), [(What::Object, How::Dropped)]);
}

#[test]
fn text_that_is_said_to_be_a_picture() {
    let line = "words ".repeat(10);
    let mut parts = parts(line.as_bytes());
    parts.rulers[0].1.is_picture = true;
    assert_eq!(texts(&open_well(&parts)), [line]);
}

#[test]
fn other_files() {
    let limits = Limits::default();
    let mut data = File::from_parts(&parts(b"a")).unwrap().to_bytes();
    assert_eq!(data.len() % 128, 0);
    // Word for DOS says no number of pages.
    data[96] = 0;
    assert_eq!(File::parse(&data), Err(Error::NotThisFormat));
    data[96] = 6;
    // It says that its text goes on after its end.
    data[17] = 1;
    let (_, losses) = read(&File::parse(&data).unwrap(), &limits).unwrap();
    assert!(losses.iter().any(|loss| loss.what == What::Damage));
    for bad in [&b""[..], b"1\xbe\0\0\0\xab", &[0x31; 200]] {
        assert_eq!(File::parse(bad), Err(Error::NotThisFormat));
    }
}
