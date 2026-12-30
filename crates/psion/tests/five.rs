//! What a document has of a file of the Series 5, from files made here part by part.

mod parts;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_psion::{Edition, File, is_psion, open};
use docmeleon_text::{
    Alignment, Block, BorderKind, Break, Document, FieldKind, FontFamily, Inline, InlineKind, LineSpacing,
    Paragraph, PictureKind, Position, StyleId, TabKind, Underline,
};
use parts::*;

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).expect("a file")
}

/// The document of a file of which nothing is lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    fn of(block: &Block) -> &Paragraph {
        match block {
            Block::Paragraph(paragraph) => paragraph,
            Block::Table(_) => panic!("a table"),
        }
    }
    blocks.iter().map(of).collect()
}

/// The text of inlines: `»` is a tab, `/` a new line, `^` a new page, and what fields showed is between `#`.
fn said(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Break(Break::Page) => "^".into(),
        InlineKind::Field(field) => format!("#{}#", said(&field.result)),
        InlineKind::Picture(_) => "[picture]".into(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|paragraph| said(&paragraph.inlines)).collect()
}

const fn twips(n: i64) -> Length {
    Length::twips(n)
}

#[test]
fn only_its_own_files() {
    let data = plain(b"text\x06");
    assert!(is_psion(&data));
    let file = File::parse(&data).expect("a file");
    assert_eq!((file.to_bytes(), file.edition()), (data.clone(), Edition::Series5));
    assert_eq!(file.into_owned().to_bytes(), data);
    // A sheet has another number in its place.
    let mut sheet = data.clone();
    sheet[8] = 0x88;
    for other in [&b""[..], &data[..15], &sheet, b"PSIONWPDATAFILE"] {
        assert!(!is_psion(other));
        assert_eq!(open(other, &Limits::default()).unwrap_err(), Error::NotThisFormat);
    }
}

#[test]
fn letters_and_signs() {
    let text =
        b"one\x09two\x0athree\x07four\x06\x06a\x0bb\x0cc\x0fd\x10e\x00\x0d\x06\x80 \x93\xe9\x94 \x08last\x06";
    let document = whole(&plain(text));
    let expected = ["one»two»three/four", "", "a\u{2011}b\u{ad}c d\u{a0}e", "€ “é” ^last"];
    assert_eq!(texts(&document.sections[0].blocks), expected);
    // The sign at the end of the last paragraph may be missing.
    assert_eq!(texts(&whole(&plain(b"one\x06two")).sections[0].blocks), ["one", "two"]);
    assert_eq!(texts(&whole(&plain(b"")).sections[0].blocks), [""]);
    let (document, losses) = read(&plain(b"a\x01b\x06"));
    assert_eq!(texts(&document.sections[0].blocks), ["ab"]);
    assert_eq!(losses.count(What::Character), 1);
}

#[test]
fn a_long_text_has_a_longer_count() {
    for len in [1, 127, 128, 0x3fff, 0x4000, 70_000] {
        let text = vec![b'x'; len];
        let document = whole(&plain(&text));
        assert_eq!(texts(&document.sections[0].blocks)[0].len(), len);
    }
}

#[test]
fn one_with_a_password() {
    let data = file(b"", &[(PASSWORD, long(0)), (TEXT, counted(b"....."))]);
    assert_eq!(open(&data, &Limits::default()).unwrap_err(), Error::Protected);
}

#[test]
fn styles() {
    let normal = Look {
        paras: list(&[&[0x05, 3], &code(0x0a, 100)]),
        chars: list(&[&code(0x1c, 220), &font("Arial", 1)]),
    };
    let heading = Look { paras: list(&[&[0x0c, 1], &[0x05, 0]]), chars: list(&[&[0x1e, 1]]) };
    let list_style = Look { paras: list(&[]), chars: list(&[]) };
    let styles = styles_part(&normal, &[("Heading 1", 1, heading), ("Bulleted list", 0, list_style)]);
    // The numbers in the text go down from 255.
    let layout = Layout {
        kinds: vec![],
        paras: vec![own(4, &[], 255, 0), own(4, &[], 0, 0), own(4, &[], 254, 0), own(4, &[], 9, 0)],
        runs: vec![],
    };
    let data = file(
        b"",
        &[
            (STYLES, styles),
            (PAGES, pages()),
            (LAYOUT, layout.bytes()),
            (TEXT, counted(b"one\x06two\x06six\x06ten\x06")),
        ],
    );
    let document = whole(&data);
    let names: Vec<_> = document.styles.iter().map(|style| (&style.name[..], style.based_on)).collect();
    assert_eq!(
        names,
        [("Normal", None), ("Heading 1", Some(StyleId(0))), ("Bulleted list", Some(StyleId(0)))]
    );
    let styles: Vec<_> =
        paragraphs(&document.sections[0].blocks).iter().map(|p| p.style.map(|id| id.0)).collect();
    // There is no ninth.
    assert_eq!(styles, [Some(1), Some(0), Some(2), Some(0)]);
    let normal = &document.styles[0];
    assert_eq!((normal.paras.alignment, normal.paras.below), (Some(Alignment::Justify), Some(twips(100))));
    assert_eq!((normal.chars.size, normal.chars.font.as_deref()), (Some(twips(220)), Some("Arial")));
    let heading = &document.styles[1];
    assert_eq!((heading.paras.outline_level, heading.paras.keep_with_next), (Some(1), Some(true)));
    assert_eq!((heading.paras.alignment, heading.chars.bold), (Some(Alignment::Left), Some(true)));
}

#[test]
fn looks_of_letters() {
    let runs = vec![
        run(2, &[&[0x1e, 1], &[0x1d, 1]]),
        run(2, &[&[0x20, 1], &[0x21, 1], &[0x19, 255, 0, 0]]),
        run(2, &[&[0x1f, 1], &code(0x1c, 480)]),
        run(2, &[&[0x1f, 2], &font("Odd One", 2)]),
        // What Word shows nothing of.
        run(2, &[&[0x18, 1], &[0x1a, 9, 9, 9], &[0x1b, 1], &[0x23, 3], &[0x24, 1], &[0x19, 0, 0, 0]]),
        run(1, &[&code(0x1c, 300)]),
    ];
    let layout = Layout { kinds: vec![], paras: vec![own(11, &[], 0, 6)], runs };
    let document = whole(&laid_out(&layout, b"aabbccddee\x06"));
    let blocks = paragraphs(&document.sections[0].blocks);
    let props: Vec<_> = blocks[0].inlines.iter().map(|inline| &inline.props).collect();
    assert_eq!((props[0].bold, props[0].italic), (Some(true), Some(true)));
    assert_eq!(props[1].underline, Some(Underline::Single));
    assert_eq!(props[1].color, Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))));
    assert_eq!((props[2].position, props[2].size), (Some(Position::Super), Some(twips(480))));
    assert_eq!((props[3].position, props[3].font.as_deref()), (Some(Position::Sub), Some("Odd One")));
    assert_eq!((props[4].hidden, props[4].background, props[4].color), (None, None, Some(Color::Auto)));
    assert_eq!(blocks[0].mark.size, Some(twips(300)));
    // Of a font whose name tells nothing the one on the screen does.
    let fonts: Vec<_> = document.fonts.iter().map(|font| (&*font.name, font.family, font.is_fixed)).collect();
    assert_eq!(fonts, [("Odd One", FontFamily::Modern, Some(true))]);
}

/// What programs have for signs, by their numbers in the font.
#[test]
fn letters_of_a_font_with_signs() {
    let runs = vec![run(3, &[&font("Symbol", 1)]), run(2, &[])];
    let layout = Layout { kinds: vec![], paras: vec![own(5, &[], 0, 2)], runs };
    let document = whole(&laid_out(&layout, b"a \xb7b\x06"));
    assert_eq!(texts(&document.sections[0].blocks), ["\u{f061} \u{f0b7}b"]);
}

#[test]
fn how_paragraphs_stand() {
    let border = |code: u8, kind: u8, width: u32| [&[code, kind][..], &long(width), &[0, 0, 255, 1]].concat();
    let codes: [Vec<u8>; 15] = [
        code(0x02, 720),
        code(0x03, 360),
        code(0x04, -360_i32 as u32),
        vec![0x05, 1],
        code(0x07, 300),
        vec![0x08, 1],
        code(0x09, 120),
        code(0x0a, 240),
        vec![0x0b, 1],
        vec![0x0d, 1],
        vec![0x0e, 1],
        code(0x10, 80),
        border(0x11, 1, 20),
        border(0x14, 2, 1),
        vec![0x01, 255, 255, 0],
    ];
    let codes: Vec<&[u8]> = codes.iter().map(|code| &code[..]).collect();
    let tab = |place: u32, kind: u8| [code(0x17, place), vec![kind]].concat();
    let stops: Vec<Vec<u8>> = vec![tab(2880, 3), tab(1440, 2), tab(4000, 1)];
    let stops: Vec<&[u8]> = stops.iter().map(|stop| &stop[..]).collect();
    let layout =
        Layout { kinds: vec![], paras: vec![own(2, &codes, 0, 0), own(2, &stops, 0, 0)], runs: vec![] };
    let document = whole(&laid_out(&layout, b"a\x06b\x06"));
    let blocks = paragraphs(&document.sections[0].blocks);
    let props = &blocks[0].props;
    assert_eq!(
        (props.left, props.right, props.first_line),
        (Some(twips(720)), Some(twips(360)), Some(twips(-360)))
    );
    assert_eq!(
        (props.alignment, props.line_spacing),
        (Some(Alignment::Center), Some(LineSpacing::Exactly(twips(300))))
    );
    assert_eq!((props.above, props.below), (Some(twips(120)), Some(twips(240))));
    assert_eq!(
        (props.keep_together, props.page_break_before, props.widow_control),
        (Some(true), Some(true), Some(false))
    );
    assert_eq!(props.background, Some(Color::Rgb(Rgb::from_bytes([255, 255, 0]))));
    let borders = props.borders.as_ref().expect("lines");
    let top = borders.sides.top.expect("one above");
    assert_eq!((top.kind, top.width), (BorderKind::Single, twips(20)));
    assert_eq!(borders.sides.right.expect("one at the right").kind, BorderKind::Double);
    assert_eq!((borders.sides.left, borders.room.top, borders.room.left), (None, twips(80), Length::ZERO));
    let stops: Vec<_> =
        blocks[1].props.tabs.iter().flatten().map(|stop| (stop.position, stop.kind)).collect();
    assert_eq!(
        stops,
        [(twips(1440), TabKind::Center), (twips(2880), TabKind::Right), (twips(4000), TabKind::Left)]
    );
}

/// A document has one distance between the tab stops that nobody set. Here paragraphs may each have their own.
#[test]
fn tab_stops_at_even_distances() {
    let wide = code(0x16, 3000);
    let stop = [code(0x17, 3500), vec![1]].concat();
    let layout = Layout {
        kinds: vec![],
        paras: vec![
            own(4, &[&code(0x16, 720)], 0, 0),
            own(4, &[&code(0x16, 720)], 0, 0),
            own(4, &[&wide], 0, 0),
            own(4, &[&wide, &stop], 0, 0),
            // Without a tab it does not matter.
            own(4, &[&wide], 0, 0),
        ],
        runs: vec![],
    };
    let document = whole(&laid_out(&layout, b"a\x09b\x06c\x09d\x06e\x09f\x06g\x09h\x06i j\x06"));
    assert_eq!(document.default_tab, Some(twips(720)));
    let blocks = paragraphs(&document.sections[0].blocks);
    let stops = |at: usize| -> Option<Vec<Length>> {
        blocks[at].props.tabs.as_ref().map(|tabs| tabs.iter().map(|stop| stop.position).collect())
    };
    // The text is 8306 twips wide.
    let expected =
        [None, None, Some(vec![twips(3000), twips(6000)]), Some(vec![twips(3500), twips(6000)]), None];
    assert_eq!([0, 1, 2, 3, 4].map(stops), expected);
}

/// What says the same as the style is not said again, and what the style says holds.
#[test]
fn over_a_style() {
    let normal = Look { paras: list(&[&code(0x02, 500), &code(0x07, 240)]), chars: list(&[&[0x1e, 1]]) };
    let styles = styles_part(&normal, &[]);
    let layout = Layout {
        kinds: vec![(5, list(&[&[0x08, 1]]), 0, list(&[&[0x1e, 1], &[0x1d, 1]]))],
        paras: vec![by_kind(2, 5), own(2, &[&code(0x02, 500)], 0, 1)],
        runs: vec![run(2, &[&[0x1e, 0]])],
    };
    let parts =
        [(STYLES, styles), (PAGES, pages()), (LAYOUT, layout.bytes()), (TEXT, counted(b"a\x06b\x06"))];
    let document = whole(&file(b"", &parts));
    let blocks = paragraphs(&document.sections[0].blocks);
    assert_eq!(blocks[0].props.line_spacing, Some(LineSpacing::Exactly(twips(240))));
    assert_eq!((blocks[0].inlines[0].props.bold, blocks[0].inlines[0].props.italic), (None, Some(true)));
    assert_eq!((blocks[1].props.left, blocks[1].inlines[0].props.bold), (None, Some(false)));
}

#[test]
fn signs_before_paragraphs() {
    let bullet = |sign: u8, beside: u8| {
        let what = [&long(179)[..], &[sign, beside, 0, 0, 0], b"\x06Swiss\0"].concat();
        [&[0x15, what.len() as u8][..], &what].concat()
    };
    let first = code(0x04, 283);
    let layout = Layout {
        kinds: vec![],
        paras: vec![
            own(2, &[&bullet(0x95, 1), &first], 0, 0),
            own(2, &[&bullet(0x95, 1), &first], 0, 0),
            own(2, &[&bullet(0x90, 0), &code(0x02, 100), &code(0x04, -50_i32 as u32)], 0, 0),
        ],
        runs: vec![],
    };
    let document = whole(&laid_out(&layout, b"a\x06b\x06c\x06"));
    let blocks = paragraphs(&document.sections[0].blocks);
    let items: Vec<_> =
        blocks.iter().map(|p| p.label.as_ref().and_then(|label| label.item).unwrap().list.0).collect();
    assert_eq!(items, [0, 0, 1]);
    let label = blocks[0].label.as_ref().unwrap();
    assert_eq!((said(&label.inlines), label.inlines[0].props.size), ("•»".into(), Some(twips(179))));
    // The sign is where the first line would start, and the text beside it.
    assert_eq!((blocks[0].props.left, blocks[0].props.first_line), (Some(twips(283)), Some(twips(-283))));
    assert_eq!(said(&blocks[2].label.as_ref().unwrap().inlines), "•");
    assert_eq!((blocks[2].props.left, blocks[2].props.first_line), (Some(twips(100)), Some(twips(-50))));
}

#[test]
fn pages_with_a_header_and_a_footer() {
    // The fields and the look of the footer come first in the file.
    let pattern = b"\x04%H%T";
    let fields = [
        long(4),
        [long(5), long(2), long(0x1000_0060), long(0)].concat(),
        [long(4), long(1), long(0x1000_0061), long(0)].concat(),
        [long(1), long(5), long(0x1000_005f), long(HEAD as u32)].concat(),
        long(1),
    ]
    .concat();
    let look = Layout {
        kinds: vec![],
        paras: vec![own(19, &[&[0x05, 2]], 0, 1)],
        runs: vec![run(19, &[&[0x1d, 1]])],
    };
    let look = look.bytes_without_styles();
    let before = [&pattern[..], &fields, &look].concat();
    let at = HEAD + pattern.len();
    let band = |text: &[u8], is_first: u8, fields: usize, layout: usize| {
        let base = [list(&[&code(0x07, 240)]), list(&[&code(0x1c, 178)])].concat();
        let inner =
            [long(0x1000_005c), long(0x1000_0063), long(fields as u32), long(0x1000_0065), long(0)].concat();
        let inner =
            [inner, long(0x1000_0066), long(layout as u32), long(0x1000_0064), counted(text)].concat();
        [vec![1, is_first, 0, 0, 0], base, inner].concat()
    };
    let header = band(b"Name\x06", 1, 0, 0);
    let footer = band(b"Page 12 of 9\x0912:30\x06", 0, at, at + fields.len());
    let pages = pages_part(3, [720, 700, 1800, 1700, 1440, 1400], &header, &footer, [11906, 16838]);
    let document =
        whole(&file(&before, &[(STYLES, no_styles()), (PAGES, pages), (TEXT, counted(b"text\x06"))]));
    let section = &document.sections[0];
    assert_eq!((section.page.width, section.page.height), (twips(11906), twips(16838)));
    let margins = section.page.margins;
    assert_eq!(
        [margins.left, margins.right, margins.top, margins.bottom].map(|n| n == Length::ZERO),
        [false; 4]
    );
    assert_eq!((margins.right, margins.bottom, section.page.footer), (twips(1700), twips(1400), twips(700)));
    assert_eq!((section.first_page, section.first_page_differs), (Some(3), true));
    // The header is not on the first page, and the footer is on all of them.
    assert_eq!(texts(section.headers.other.as_ref().unwrap()), ["Name"]);
    assert_eq!(section.headers.first, None);
    assert_eq!(section.footers.first, section.footers.other);
    let footer = section.footers.other.as_ref().unwrap();
    assert_eq!(texts(footer), ["Page #12# of #9#»#12:30#"]);
    let line = paragraphs(footer)[0];
    assert_eq!((line.props.alignment, line.inlines[0].props.italic), (Some(Alignment::Right), Some(true)));
    // What holds for the whole of it is said in it.
    assert_eq!(line.inlines[0].props.size, Some(twips(178)));
    let kinds: Vec<_> = line
        .inlines
        .iter()
        .filter_map(
            |inline| if let InlineKind::Field(field) = &inline.kind { Some(&field.kind) } else { None },
        )
        .collect();
    assert_eq!(kinds, [&FieldKind::PageNumber, &FieldKind::PageCount, &FieldKind::Time]);
}

#[test]
fn a_header_with_nothing_in_it_is_none() {
    let empty =
        [vec![1, 1, 0, 0, 0], list(&[]), list(&[]), long(0x1000_005c), long(0x1000_0064), counted(b"\x06")]
            .concat();
    let pages = pages_part(1, [720, 720, 1440, 1440, 1440, 1440], &empty, &[0; 5], [12240, 15840]);
    let document = whole(&file(b"", &[(STYLES, no_styles()), (PAGES, pages), (TEXT, counted(b"text\x06"))]));
    let section = &document.sections[0];
    assert_eq!(
        (&section.headers.other, section.first_page_differs, section.first_page),
        (&None, false, None)
    );
}

/// The dots of a picture as they are in a picture of Windows: from the bottom up.
fn dots(document: &Document) -> &[u8] {
    let [picture] = &document.pictures[..] else { panic!("{} pictures", document.pictures.len()) };
    assert_eq!(picture.kind, PictureKind::Dib);
    &picture.data
}

#[test]
fn sketches_are_pictures() {
    // Five dots on each of two rows, in two bits each, the first dot in the lowest: 0 1 2 3 0 and 3 3 3 3 3.
    let plain_rows = [0b1110_0100, 0b1111_1100, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
    // The same: two bytes as they are, and then six times the same.
    let packed = [0xfe, 0b1110_0100, 0b1111_1100, 5, 0xff];
    for (rows, is_packed) in [(&plain_rows[..], 0), (&packed[..], 1)] {
        let object = object(HEAD, &sketch([5, 2, 2, is_packed], rows, 0));
        let layout = Layout {
            kinds: vec![],
            paras: vec![own(4, &[], 0, 3)],
            runs: vec![run(1, &[]), placed(HEAD, 1000, 400), run(2, &[])],
        };
        let parts = [
            (STYLES, no_styles()),
            (PAGES, pages()),
            (LAYOUT, layout.bytes()),
            (TEXT, counted(b"a\x0eb\x06")),
        ];
        let document = whole(&file(&object, &parts));
        let blocks = paragraphs(&document.sections[0].blocks);
        assert_eq!(said(&blocks[0].inlines), "a[picture]b");
        let InlineKind::Picture(picture) = &blocks[0].inlines[1].kind else { panic!("no picture") };
        assert_eq!((picture.width, picture.height), (Some(twips(1000)), Some(twips(400))));
        let dib = dots(&document);
        assert_eq!((&dib[..4], &dib[4..8], &dib[8..12]), (&long(40)[..], &long(5)[..], &long(2)[..]));
        // Four grays, and then rows of four bits a dot.
        assert_eq!(&dib[40..56], [0, 0, 0, 0, 85, 85, 85, 0, 170, 170, 170, 0, 255, 255, 255, 0]);
        assert_eq!(dib[40 + 64..], [0x33, 0x33, 0x30, 0, 0x01, 0x23, 0, 0]);
    }
}

#[test]
fn a_sketch_with_colours() {
    let object = object(HEAD, &sketch([3, 1, 8, 0], &[0, 5, 255, 0], 6));
    let layout = Layout {
        kinds: vec![],
        paras: vec![own(2, &[], 0, 2)],
        runs: vec![placed(HEAD, 100, 100), run(1, &[])],
    };
    let parts =
        [(STYLES, no_styles()), (PAGES, pages()), (LAYOUT, layout.bytes()), (TEXT, counted(b"\x0e\x06"))];
    let (document, losses) = read(&file(&object, &parts));
    // A part of it is not to be seen, which the picture does not say.
    let lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    assert_eq!(lost, [(What::Picture, How::Approximated)]);
    let dib = dots(&document);
    let color = |number: usize| &dib[40 + 4 * number..][..3];
    // Blue, green, red.
    assert_eq!([color(0), color(5), color(30), color(255)], [[0; 3], [0, 0, 255], [0, 255, 0], [255; 3]]);
    assert_eq!(
        [color(108), color(113), color(128), color(147)],
        [[0x11; 3], [0, 0, 0x11], [0x88, 0, 0], [0xee; 3]]
    );
    assert_eq!(dib[40 + 1024..], [0, 5, 255, 0]);
}

#[test]
fn other_objects_are_told() {
    let layout = |place| Layout {
        kinds: vec![],
        paras: vec![own(3, &[], 0, 2)],
        runs: vec![placed(place, 9, 9), run(2, &[])],
    };
    for (place, before) in [(HEAD, object(HEAD, &inner(0x1000_0088, &[0; 40]))), (0xffff_0000, vec![])] {
        let parts = [
            (STYLES, no_styles()),
            (PAGES, pages()),
            (LAYOUT, layout(place).bytes()),
            (TEXT, counted(b"\x0ea\x06")),
        ];
        let (document, losses) = read(&file(&before, &parts));
        assert_eq!(texts(&document.sections[0].blocks), ["a"]);
        assert_eq!((losses.count(What::Object), losses.iter().count()), (1, 1));
    }
}

#[test]
fn a_damaged_layout_leaves_the_text() {
    let layout =
        Layout { kinds: vec![], paras: vec![own(4, &[&[0x05, 1]], 0, 0), own(4, &[], 0, 0)], runs: vec![] };
    let bytes = layout.bytes();
    for len in 0..bytes.len() {
        let parts = [
            (STYLES, no_styles()),
            (PAGES, pages()),
            (TEXT, counted(b"one\x06two\x06")),
            (LAYOUT, bytes[..len].to_vec()),
        ];
        let (mut data, end) = file_and_end(b"", &parts);
        data.truncate(end);
        // The table has to be there still.
        let data = with_table_first(&data, &parts);
        let (document, losses) = read(&data);
        assert_eq!(texts(&document.sections[0].blocks), ["one", "two"], "{len}");
        assert!(losses.count(What::Damage) > 0, "{len}");
    }
}

#[test]
fn codes_that_are_not_known() {
    // Zeros behind the last code are none; anything else is.
    for (codes, lost) in [(vec![0x05, 1, 0, 0], 0), (vec![0x05, 1, 0x77, 1], 1)] {
        let layout = Layout { kinds: vec![], paras: vec![own(4, &[&codes], 0, 0)], runs: vec![] };
        let (document, losses) = read(&laid_out(&layout, b"one\x06"));
        assert_eq!(paragraphs(&document.sections[0].blocks)[0].props.alignment, Some(Alignment::Center));
        assert_eq!(losses.count(What::Unknown), lost);
    }
}
