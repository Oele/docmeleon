//! What is read, from files made by hand.

use docmeleon_core::{Color, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_dosword::{
    Alignment as Along, Band, Capitals as Large, Count, Division, File, Frame, FrameSides, Look,
    Note as Placed, Parts, Place, Reference, Ruler, Stop, Summary, is_dos_word, read,
};
use docmeleon_text::*;

fn twips(n: i64) -> Length {
    Length::twips(n)
}

/// Parts with this text, each line a paragraph as usual.
fn parts(text: &[u8]) -> Parts<'_> {
    let mut parts = Parts { text: text.into(), code_page: 437, ..Parts::default() };
    parts.looks.extend((!text.is_empty()).then_some((text.len(), Look::default())));
    let ends = text.iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(at, _)| at + 1);
    parts.rulers = ends.map(|end| (end, Ruler::default())).collect();
    parts
}

/// Paragraphs with a ruler each.
fn ruled<'a>(all: &[(&'a [u8], Ruler)]) -> Parts<'a> {
    let text: Vec<u8> = all.iter().flat_map(|(text, _)| [*text, b"\r\n"].concat()).collect();
    let mut end = 0;
    let rulers = all.iter().map(|(text, ruler)| {
        end += text.len() + 2;
        (end, ruler.clone())
    });
    let rulers = rulers.collect();
    Parts { looks: vec![(text.len(), Look::default())], text: text.into(), rulers, ..Parts::default() }
}

fn open(parts: &Parts<'_>) -> (Document, Vec<(What, How, u32)>) {
    let file = File::from_parts(parts).unwrap();
    let bytes = file.to_bytes();
    assert!(is_dos_word(&bytes));
    let again = File::parse(&bytes).unwrap();
    assert_eq!(&again.parts(&Limits::default()).unwrap(), parts);
    let (document, losses): (_, Losses) = read(&again, &Limits::default()).unwrap();
    (document, losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect())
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
        InlineKind::Break(Break::Page) => "¶".into(),
        InlineKind::Break(Break::Column) => "‖".into(),
        InlineKind::Note(id) => format!("[{}]", id.0),
        InlineKind::NoteNumber => "[]".into(),
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("<{name}>"),
        InlineKind::Bookmark(Bookmark::End(name)) => format!("</{name}>"),
        InlineKind::Field(Field { kind, result }) => {
            let result: Vec<_> = result.iter().map(|inline| &inline.kind).collect();
            match result[..] {
                [InlineKind::Text(result)] => format!("{{{}={result}}}", kind.to_word()),
                _ => format!("{{{}}}", kind.to_word()),
            }
        }
        other => panic!("{other:?}"),
    };
    p.inlines.iter().map(piece).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).into_iter().map(text).collect()
}

fn text_of(document: &Document) -> Vec<String> {
    texts(&document.sections[0].blocks)
}

#[test]
fn lines_of_every_kind() {
    let document = open_well(&parts(b"One\r\nTwo\tand\x0bmore\r\nThree\nFo\x1fur \x0f 5\x0eA\r\nFive"));
    assert_eq!(text_of(&document), ["One", "Two→and↵more", "Three", "Fo\u{ad}ur — 5‖A", "Five"]);
    // The text ends with its last paragraph, unless there is one that starts there.
    assert_eq!(text_of(&open_well(&parts(b"One\r\n"))), ["One"]);
    assert_eq!(text_of(&open_well(&parts(b""))), [""]);
    let mut empty = parts(b"One\r\n");
    empty.rulers.push((7, Ruler::default()));
    assert_eq!(text_of(&open_well(&empty)), ["One", ""]);
    // A file that lost its line feeds has its lines still.
    let (document, losses) = open(&parts(b"a\rb\r\n"));
    assert_eq!(text_of(&document), ["a↵b"]);
    assert_eq!(losses, [(What::Character, How::Approximated, 1)]);
}

#[test]
fn letters_of_dos() {
    let document = open_well(&parts(b"\x82\x15\x10\x07\x7f\xff\xe1"));
    assert_eq!(text_of(&document), ["é§►•⌂\u{a0}ß"]);
    let document = open_well(&Parts { code_page: 850, ..parts(b"\x9b\xb8") });
    assert_eq!(text_of(&document), ["ø©"]);
    // A page that no set has is that of America.
    assert_eq!(text_of(&open_well(&Parts { code_page: 0, ..parts(b"\x9b") })), ["¢"]);
    // One code is a hyphen and a line.
    let document = open_well(&parts(b"a\xc4b \xc4\xc4\xc4 \xda\xc4\xbf\r\n\xc4\xc4"));
    assert_eq!(text_of(&document), ["a‑b ─── ┌─┐", "‑‑"]);
}

#[test]
fn pages() {
    let mut made = parts(b"One\r\n\x0cTwo\x0cand\x0c\r\nThree\r\n\x0cFour");
    assert_eq!(text_of(&open_well(&made)), ["One", "Two¶and¶", "Three", "Four"]);
    let breaks = |document: &Document| -> Vec<_> {
        body(document).iter().map(|p| p.props.page_break_before).collect()
    };
    assert_eq!(breaks(&open_well(&made)), [None, Some(true), None, Some(true)]);
    // One that is a paragraph by itself is no line of its own.
    made.rulers.insert(1, (6, Ruler::default()));
    let document = open_well(&made);
    assert_eq!(text_of(&document), ["One", "Two¶and¶", "Three", "Four"]);
    assert_eq!(breaks(&document), [None, Some(true), None, Some(true)]);
    // Before all text there is a page with nothing on it.
    let mut first = parts(b"\x0cOne\r\n");
    assert_eq!(text_of(&open_well(&first)), ["¶One"]);
    first.rulers.insert(0, (1, Ruler::default()));
    let document = open_well(&first);
    assert_eq!(
        (text_of(&document), breaks(&document)),
        (vec![String::new(), "One".into()], vec![None, Some(true)])
    );
}

#[test]
fn looks() {
    let plain = Look { is_styled: false, ..Look::default() };
    let looks = [
        Look { bold: true, font: 16, size: 20, underline: true, color: 1, ..plain },
        Look { italic: true, font: 8, double_underline: true, strike: true, raised: 12, ..plain },
        Look { hidden: true, capitals: Large::Small, raised: -12, ..plain },
        Look { capitals: Large::All, ..plain },
        plain,
    ];
    let mut made = parts(b"abcde");
    made.looks = looks.into_iter().zip(1..).map(|(look, end)| (end, look)).collect();
    let document = open_well(&made);
    let size = |points: i64| Some(Length::points(points));
    assert_eq!(
        document.default_chars,
        CharProps { font: Some("Courier New".into()), size: size(12), ..CharProps::default() }
    );
    let wanted = [
        CharProps {
            bold: Some(true),
            font: Some("Times New Roman".into()),
            size: size(10),
            underline: Some(Underline::Single),
            color: Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))),
            ..CharProps::default()
        },
        CharProps {
            italic: Some(true),
            font: Some("Arial".into()),
            underline: Some(Underline::Double),
            strike: Some(Strike::Single),
            position: Some(Position::Super),
            ..CharProps::default()
        },
        CharProps {
            hidden: Some(true),
            capitals: Some(Capitals::Small),
            position: Some(Position::Sub),
            ..CharProps::default()
        },
        CharProps { capitals: Some(Capitals::All), ..CharProps::default() },
        CharProps::default(),
    ];
    let inlines = &body(&document)[0].inlines;
    assert_eq!(inlines.iter().map(|inline| inline.props.clone()).collect::<Vec<_>>(), wanted);
    // The signs of a font, one that stands for another, and text that was typed while changes were tracked.
    let mut made = parts(b"abc");
    made.looks = vec![
        (1, Look { font: 56, ..plain }),
        (2, Look { font: 17, ..plain }),
        (3, Look { is_new: true, ..plain }),
    ];
    let (document, losses) = open(&made);
    assert_eq!(text_of(&document), ["\u{f061}bc"]);
    assert_eq!(losses, [(What::Font, How::Approximated, 1), (What::Revision, How::Dropped, 1)]);
}

#[test]
fn styles() {
    let heading = Ruler { style: 89, ..Ruler::default() };
    let own = Ruler { is_styled: false, char_style: 31, alignment: Along::Center, ..Ruler::default() };
    let mut made = ruled(&[(b"Title", heading), (b"Text and 1", own)]);
    made.looks =
        vec![(16, Look::default()), (17, Look { style: 13, ..Look::default() }), (19, Look::default())];
    let (document, losses) = open(&made);
    assert_eq!(losses, [(What::Style, How::Approximated, 3)]);
    let styles: Vec<_> = document.styles.iter().map(|style| (&style.name[..], style.kind)).collect();
    let paragraph = StyleKind::Paragraph;
    assert_eq!(
        styles,
        [
            ("Footnote Reference", StyleKind::Character),
            ("Paragraph 1", paragraph),
            ("Heading Level 2", paragraph)
        ]
    );
    assert_eq!(document.styles[0].chars.position, Some(Position::Super));
    assert_eq!(document.styles[2].paras.outline_level, Some(2));
    let paragraphs = body(&document);
    assert_eq!(paragraphs.iter().map(|p| p.style).collect::<Vec<_>>(), [Some(StyleId(2)), Some(StyleId(1))]);
    assert_eq!(paragraphs[0].props, ParaProps::default());
    assert_eq!(paragraphs[1].props.alignment, Some(Alignment::Center));
    assert_eq!(paragraphs[1].inlines[1].style, Some(StyleId(0)));
}

#[test]
fn rulers() {
    let plain = Ruler { is_styled: false, ..Ruler::default() };
    let stops = (0..5).map(|n| Stop { at: 1000 + u16::from(n), kind: n, leader: n % 4 }).collect();
    let all = Ruler {
        alignment: Along::Justify,
        keep_together: true,
        keep_with_next: true,
        level: 4,
        right: 300,
        left: 700,
        first: -200,
        above: 120,
        below: 240,
        stops,
        frame: Frame { sides: FrameSides::Lines([true, false, true, false]), line: 2, color: 3 },
        shade: 100,
        shade_color: 6,
        ..plain.clone()
    };
    let document = open_well(&ruled(&[(b"a", all), (b"b", plain.clone())]));
    let line = Some(Border {
        kind: BorderKind::Double,
        width: Length::new(3, Unit::QUARTER_POINT),
        color: Color::Rgb(Rgb::from_bytes([0, 0, 255])),
    });
    use TabKind::{Bar, Center, Decimal, Left, Right};
    let tab = |(n, (kind, leader)): (i64, _)| TabStop { position: twips(1000 + n), kind, leader };
    let kinds = [
        (Left, TabLeader::None),
        (Center, TabLeader::Dots),
        (Right, TabLeader::Hyphens),
        (Decimal, TabLeader::Line),
        (Bar, TabLeader::None),
    ];
    let wanted = ParaProps {
        alignment: Some(Alignment::Justify),
        keep_together: Some(true),
        keep_with_next: Some(true),
        outline_level: Some(4),
        right: Some(twips(300)),
        left: Some(twips(700)),
        first_line: Some(twips(-200)),
        above: Some(twips(120)),
        below: Some(twips(240)),
        tabs: Some((0i64..).zip(kinds).map(tab).collect()),
        borders: Some(Borders {
            sides: Sides { left: line, top: line, right: None, bottom: None },
            ..Borders::default()
        }),
        background: Some(Color::Rgb(Rgb::from_bytes([255, 255, 0]))),
        ..ParaProps::default()
    };
    assert_eq!(body(&document)[0].props, wanted);
    assert_eq!(body(&document)[1].props, ParaProps::default());
    assert_eq!(document.default_paras.line_spacing, Some(LineSpacing::Exactly(twips(240))));
    // Lines are as high as is said, but not less than their letters.
    let spacings =
        [Ruler::AUTO, 0, 200, 240, 480].map(|spacing| (&b"a"[..], Ruler { spacing, ..plain.clone() }));
    let document = open_well(&ruled(&spacings));
    let spacings: Vec<_> = body(&document).iter().map(|p| p.props.line_spacing).collect();
    let single = Some(LineSpacing::default());
    assert_eq!(spacings, [single, single, single, None, Some(LineSpacing::Exactly(twips(480)))]);
    // What stands beside other text stands in its row here.
    let place = Place { from: 9, along: -8, ..Place::default() };
    let made = [
        (&b"a"[..], Ruler { place, ..plain.clone() }),
        (b"b", Ruler { side_by_side: true, ..plain.clone() }),
        // Most files say this of paragraphs that are not placed.
        (b"c", Ruler { place: Place { room: 240, from: 9, ..Place::default() }, ..plain }),
    ];
    assert_eq!(open(&ruled(&made)).1, [(What::ParagraphFormat, How::Dropped, 2)]);
}

#[test]
fn numbers_of_word_itself() {
    let mut made = parts(b"\x01 \x02 \x03 \x07 \x07 \x07 \x08 \x08 \x09 5\x05.\r\n");
    let special = Look { is_special: true, ..Look::default() };
    made.looks = (0..20)
        .map(|at| (at + 1, if at % 2 == 0 && at < 18 { special } else { Look::default() }))
        .chain([(23, Look::default())])
        .collect();
    let count = |at, value, action| Count { at, name: b"fig"[..].into(), value, action };
    made.counts = vec![count(6, 1, 0), count(8, 7, 2), count(10, 8, 0)];
    made.references = vec![
        Reference { at: 12, name: b"page"[..].into(), bookmark: b"here"[..].into() },
        Reference { at: 14, name: b"fig"[..].into(), bookmark: b"here"[..].into() },
    ];
    made.bookmarks = vec![docmeleon_dosword::Bookmark { name: b"here"[..].into(), start: 6, end: 7 }];
    let (document, losses) = open(&made);
    assert_eq!(
        text_of(&document),
        [
            "{PAGE} {DATE} {TIME} <here>{SEQ fig=1}</here> {SEQ fig \\r7 \\h} {SEQ fig=8} {PAGEREF here} {SEQ fig here}  5♣."
        ]
    );
    // The number of the next page.
    assert_eq!(losses, [(What::Field, How::Dropped, 1)]);
}

#[test]
fn notes() {
    let mut made = parts(b"One\x05 and *\x04\r\n\x05 First.\r\n* Second.\r\nMore.\r\n\x04 Third.\r\n");
    let special = Look { is_special: true, ..Look::default() };
    let numbers = [3, 10, 13, 41];
    made.looks = numbers
        .iter()
        .flat_map(|&at| [(at, Look::default()), (at + 1, special)])
        .chain([(made.text.len(), Look::default())])
        .collect();
    made.notes = vec![Placed { at: 3, text: 13 }, Placed { at: 9, text: 23 }, Placed { at: 10, text: 41 }];
    let (document, losses) = open(&made);
    assert_eq!(text_of(&document), ["One[0] and [1][2]"]);
    let notes: Vec<_> =
        document.notes.iter().map(|note| (note.mark.as_deref(), texts(&note.blocks))).collect();
    assert_eq!(notes[0], (None, vec!["[] First.".to_owned()]));
    assert_eq!(notes[1], (Some("*"), vec!["* Second.".to_owned(), "More.".to_owned()]));
    assert_eq!(notes[2], (None, vec!["[] Third.".to_owned()]));
    assert!(document.notes.iter().all(|note| note.kind == NoteKind::Footnote));
    // Remarks are notes here.
    assert_eq!(losses, [(What::Comment, How::Approximated, 1)]);
    assert_eq!(document.footnotes, NoteNumbers::default());
    // At the end of a division they are endnotes, and each division counts its own.
    let mut made = parts(b"a\x05\r\n\x0cb\x05\r\n\x0c\x05 A\r\n\x05 B\r\n");
    made.looks = [1, 6, 10, 15]
        .iter()
        .flat_map(|&at| [(at, Look::default()), (at + 1, special)])
        .chain([(19, Look::default())])
        .collect();
    made.rulers = [4, 5, 9, 10, 15, 19].map(|end| (end, Ruler::default())).to_vec();
    made.notes = vec![Placed { at: 1, text: 10 }, Placed { at: 6, text: 15 }];
    let at_end = Division { is_styled: false, notes_at_end: true, ..Division::default() };
    made.divisions = vec![(5, at_end), (10, at_end)];
    let document = open_well(&made);
    assert_eq!(document.sections.len(), 2);
    assert!(document.notes.iter().all(|note| note.kind == NoteKind::Endnote));
    assert_eq!(document.endnotes.again, NumbersAgain::Section);
}

#[test]
fn divisions() {
    let division = Division {
        is_styled: false,
        start: 4,
        numbers: 2,
        height: 16_838,
        width: 11_906,
        first_page: Some(5),
        top: 1000,
        text_height: 14_000,
        left: 1200,
        text_width: 4000,
        mirrored: true,
        columns: 2,
        header: 500,
        footer: 16_000,
        gap: 600,
        gutter: 300,
        ..Division::default()
    };
    let mut made = parts(b"One\r\n\x0cTwo\r\n");
    made.rulers.insert(1, (6, Ruler::default()));
    made.divisions = vec![(6, division)];
    let document = open_well(&made);
    assert!(document.mirrored_margins);
    let [first, second] = &document.sections[..] else { panic!() };
    assert_eq!([texts(&first.blocks), texts(&second.blocks)], [["One"], ["Two"]]);
    let wanted = Page {
        width: twips(11_906),
        height: twips(16_838),
        margins: Sides { top: twips(1000), right: twips(1806), bottom: twips(1838), left: twips(1200) },
        gutter: twips(300),
        header: twips(500),
        footer: twips(838),
    };
    assert_eq!(first.page, wanted);
    assert_eq!((first.columns.count, first.columns.gap), (2, twips(600)));
    assert_eq!((first.start, first.first_page), (SectionStart::EvenPage, Some(5)));
    assert_eq!(first.page_numbers, NumberKind::LowerRoman);
    // Letter, with an inch and a quarter at the sides.
    assert_eq!(
        [second.page.width, second.page.margins.left, second.page.margins.right],
        [12_240, 1800, 1800].map(twips)
    );
    assert_eq!((second.start, second.page_numbers), (SectionStart::Page, NumberKind::Decimal));
    // One that cannot be, and lines with numbers.
    made.divisions = vec![(6, Division { width: 0, ..division })];
    let (document, losses) = open(&made);
    assert_eq!((document.sections[0].page, losses), (second.page, vec![(What::Section, How::Replaced, 1)]));
    made.divisions = vec![(6, Division { has_line_numbers: true, ..division })];
    assert_eq!(open(&made).1, [(What::Section, How::Dropped, 1)]);
}

fn band(is_footer: bool, [on_odd, on_even, on_first]: [bool; 3]) -> Ruler {
    let band = Some(Band { is_footer, on_odd, on_even, on_first });
    Ruler { is_styled: false, from_margin: true, band, ..Ruler::default() }
}

fn band_texts(bands: &Bands) -> [Option<Vec<String>>; 3] {
    [&bands.other, &bands.even, &bands.first].map(|blocks| blocks.as_deref().map(texts))
}

#[test]
fn headers_and_footers() {
    let usual = Ruler::default();
    let made = ruled(&[
        (b"All", band(false, [true, true, false])),
        (b"Foot", band(true, [true, true, true])),
        (b"Odd", band(true, [true, false, true])),
        (b"Even", band(true, [false, true, true])),
        (b"One", usual.clone()),
        (b"Two", usual.clone()),
        (b"Later", band(false, [true, true, false])),
        (b"Three", usual.clone()),
        (b"", band(false, [true, true, true])),
    ]);
    let document = open_well(&made);
    assert!(document.even_pages_differ);
    let [first, second] = &document.sections[..] else { panic!() };
    let some = |all: &[&str]| Some(all.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>());
    // Paragraphs below each other add up, and on a first page the ones for odd numbers hold.
    assert!(first.first_page_differs);
    assert_eq!(band_texts(&first.headers), [some(&["All"]), some(&["All"]), None]);
    assert_eq!(
        band_texts(&first.footers),
        [some(&["Foot", "Odd"]), some(&["Foot", "Even"]), some(&["Foot", "Odd"])]
    );
    assert_eq!(texts(&first.blocks), ["One", "Two"]);
    // One after text holds from the next page on. What comes after all text holds nowhere.
    assert_eq!((second.start, second.first_page_differs), (SectionStart::Continuous, false));
    assert_eq!(band_texts(&second.headers), [some(&["Later"]), some(&["Later"]), None]);
    assert_eq!(band_texts(&second.footers), [None, None, None]);
    assert_eq!(texts(&second.blocks), ["Three"]);
    // From the edge of the paper: the left margin is 1800. The tab stops count from the margin.
    let edge = Ruler {
        from_margin: false,
        left: 1000,
        right: 1800,
        stops: vec![Stop { at: 3000, ..Stop::default() }],
        ..band(false, [true; 3])
    };
    let document = open_well(&ruled(&[(b"Head", edge), (b"One", usual)]));
    let header = document.sections[0].headers.other.as_deref().unwrap();
    let props = &paragraphs(header)[0].props;
    assert_eq!((props.left, props.right), (Some(twips(-800)), None));
    assert_eq!(props.tabs.as_ref().unwrap()[0].position, twips(3000));
    assert!(!document.even_pages_differ && !document.sections[0].first_page_differs);
}

/// The number that Word puts on each page by itself becomes a line of the footer.
#[test]
fn page_numbers() {
    let division = Division {
        is_styled: false,
        has_page_numbers: true,
        number_top: 15_000,
        number_left: 6000,
        ..Division::default()
    };
    let mut made = parts(b"One\r\n\x0c");
    made.rulers.push((6, Ruler::default()));
    made.divisions = vec![(6, division)];
    let document = open_well(&made);
    let section = &document.sections[0];
    assert_eq!(band_texts(&section.headers), [None, None, None]);
    let footer = section.footers.other.as_deref().unwrap();
    assert_eq!((texts(footer), paragraphs(footer)[0].props.left), (vec!["{PAGE}".into()], Some(twips(4200))));
    assert_eq!(section.page.footer, twips(840));
}

#[test]
fn the_summary() {
    let summary = Summary {
        title: b"A \x82"[..].into(),
        author: b" Me "[..].into(),
        operator: b"You"[..].into(),
        keywords: b"x y"[..].into(),
        ..Summary::default()
    };
    let made = Parts { summary, default_tab: 567, widow_control: true, ..parts(b"One\r\n") };
    let (document, losses) = open(&made);
    let some = |text: &str| Some(text.to_owned());
    let wanted = Info { title: some("A é"), author: some("Me"), keywords: some("x y"), ..Info::default() };
    assert_eq!(document.info, wanted);
    assert_eq!(losses, [(What::Info, How::Dropped, 1)]);
    assert_eq!(document.default_tab, Some(twips(567)));
    assert_eq!(document.default_paras.widow_control, Some(true));
}
