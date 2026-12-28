//! What is written, from documents made by hand.

use docmeleon_core::{Color, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_dosword::{
    Alignment as Along, Band, Capitals as Large, Division, File, Frame, FrameSides, Look, Parts, Ruler, Stop,
    open, write,
};
use docmeleon_text::*;

fn twips(n: i64) -> Length {
    Length::twips(n)
}

fn paragraph(text: &str) -> Paragraph {
    Paragraph { inlines: vec![Inline::text(text)], ..Paragraph::default() }
}

fn of(kinds: impl IntoIterator<Item = InlineKind>) -> Paragraph {
    Paragraph { inlines: kinds.into_iter().map(Inline::new).collect(), ..Paragraph::default() }
}

fn words(text: &str) -> InlineKind {
    InlineKind::Text(text.into())
}

fn blocks(all: impl IntoIterator<Item = Paragraph>) -> Vec<Block> {
    all.into_iter().map(Block::Paragraph).collect()
}

/// A document with Word's own usual letters, lines and paper.
fn document(blocks: Vec<Block>) -> Document {
    let margins = Sides { top: twips(1440), right: twips(1800), bottom: twips(1440), left: twips(1800) };
    let page = Page { margins, header: twips(720), footer: twips(720), ..Page::default() };
    Document {
        default_chars: CharProps {
            font: Some("Courier New".into()),
            size: Some(Length::points(12)),
            ..CharProps::default()
        },
        default_paras: ParaProps {
            line_spacing: Some(LineSpacing::Exactly(twips(240))),
            ..ParaProps::default()
        },
        sections: vec![Section { blocks, page, ..Section::default() }],
        ..Document::default()
    }
}

fn parts(document: &Document) -> (Parts<'static>, Vec<(What, How, u32)>) {
    let (file, losses): (File<'static>, Losses) = write(document, &Limits::default()).unwrap();
    // What is written can be opened.
    open(&file.to_bytes(), &Limits::default()).unwrap();
    // A few bytes for as long as the tests go on.
    let file: &'static File<'static> = Box::leak(Box::new(file));
    let parts = file.parts(&Limits::default()).unwrap();
    assert_eq!(parts.damaged, 0);
    (parts, losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect())
}

fn well(document: &Document) -> Parts<'static> {
    let (parts, lost) = parts(document);
    assert_eq!(lost, []);
    parts
}

/// The text of a document in one line, and what is lost of it.
fn line(text: &str) -> (Vec<u8>, Vec<(What, How, u32)>) {
    let (parts, lost) = parts(&document(blocks([paragraph(text)])));
    (parts.text.strip_suffix(b"\r\n").unwrap().to_vec(), lost)
}

#[test]
fn paragraphs_and_pages() {
    let mut second = paragraph("Two");
    second.props.page_break_before = Some(true);
    let third = of([
        words("Three"),
        InlineKind::LineBreak,
        InlineKind::Tab,
        InlineKind::Break(Break::Page),
        words("x"),
    ]);
    let made = document(blocks([paragraph("One"), second.clone(), third, Paragraph::default()]));
    let parts = well(&made);
    assert_eq!(&parts.text[..], b"One\r\n\x0cTwo\r\nThree\x0b\t\x0cx\r\n\r\n");
    // All of it is as usual, and says so.
    assert_eq!(parts.looks, [(parts.text.len(), Look::default())]);
    let ends: Vec<_> = parts.rulers.iter().map(|ruler| ruler.0).collect();
    assert_eq!(ends, [5, 11, 22, 24]);
    assert!(parts.rulers.iter().all(|(_, ruler)| *ruler == Ruler::default()));
    // So is the paper, which needs no mark then.
    assert_eq!(parts.divisions, []);
    // A page starts by itself at the start of a section.
    assert_eq!(&well(&document(blocks([second]))).text[..], b"Two\r\n");
    assert_eq!(&well(&document(Vec::new())).text[..], b"\r\n");
}

#[test]
fn the_head() {
    let mut made = document(blocks([paragraph("One")]));
    made.sections[0].page.width = twips(11_906);
    let (file, _) = write(&made, &Limits::default()).unwrap();
    let data = file.to_bytes();
    let word = |at: usize| u16::from_le_bytes([data[2 * at], data[2 * at + 1]]);
    assert_eq!([0, 1, 2, 7, 8].map(word), [0xbe31, 0, 0xab00, 134, 0]);
    // Looks, rulers, no notes and no names, the division and where it is, and no summary. Word itself puts no number of pages at 48.
    assert_eq!([9, 10, 11, 12, 13, 14, 48].map(word), [3, 4, 4, 5, 6, 6, 0]);
    assert_eq!((data.len(), word(63)), (6 * 128, 437));
}

#[test]
fn letters() {
    assert_eq!(line("é§►•⌂\u{a0}—\u{ad}"), (b"\x82\x15\x10\x07\x7f\xff\x0f\x1f".to_vec(), vec![]));
    assert_eq!(line("a‑b ─── ┌─┐"), (b"a\xc4b \xc4\xc4\xc4 \xda\xc4\xbf".to_vec(), vec![]));
    let nearly = |count| vec![(What::Character, How::Approximated, count)];
    // A line that would be read as a hyphen, and the other way round.
    assert_eq!(line("─ │‑"), (b"\x0f \xb3-".to_vec(), nearly(2)));
    assert_eq!(
        line("“a” … €5 e\u{301}Š¢¥"),
        (b"\"a\" ... EUR5 eS\x9b\x9d".to_vec(), {
            let mut lost = nearly(5);
            lost.insert(0, (What::Character, How::Dropped, 1));
            lost
        })
    );
    assert_eq!(line("日"), (b"?".to_vec(), vec![(What::Character, How::Replaced, 1)]));
    // The set that has most of the letters.
    let set = |text: &str| parts(&document(blocks([paragraph(text)]))).0.code_page;
    assert_eq!([set("é"), set("ø©"), set("łąż é"), set("Привет")], [437, 850, 852, 866]);
}

#[test]
fn looks() {
    let props = [
        CharProps {
            font: Some("Garamond".into()),
            size: Some(Length::points(10)),
            bold: Some(true),
            underline: Some(Underline::Single),
            color: Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))),
            ..CharProps::default()
        },
        CharProps {
            font: Some("arial".into()),
            italic: Some(true),
            underline: Some(Underline::Double),
            strike: Some(Strike::Single),
            position: Some(Position::Super),
            capitals: Some(Capitals::Small),
            hidden: Some(true),
            ..CharProps::default()
        },
        CharProps {
            size: Some(twips(205)),
            position: Some(Position::Raised(twips(-20))),
            underline: Some(Underline::Wave),
            shadow: Some(true),
            language: Some("nl-NL".into()),
            ..CharProps::default()
        },
    ];
    let inlines = props.into_iter().map(|props| Inline { props, ..Inline::text("a") }).collect();
    let (parts, lost) = parts(&document(blocks([Paragraph { inlines, ..Paragraph::default() }])));
    let plain = Look { is_styled: false, ..Look::default() };
    let wanted = [
        Look { font: 16, size: 20, bold: true, underline: true, color: 1, ..plain },
        Look {
            font: 8,
            italic: true,
            double_underline: true,
            strike: true,
            raised: 12,
            capitals: Large::Small,
            hidden: true,
            ..plain
        },
        Look { size: 21, raised: -12, underline: true, ..plain },
        Look::default(),
    ];
    assert_eq!(parts.looks, [1, 2, 3, 5].into_iter().zip(wanted).collect::<Vec<_>>());
    let wanted = [
        (What::CharacterFormat, How::Dropped, 1),
        (What::CharacterFormat, How::Approximated, 3),
        (What::Font, How::Approximated, 1),
        (What::Language, How::Dropped, 1),
    ];
    assert_eq!(lost, wanted);
}

#[test]
fn signs() {
    let mut inline = Inline::text("\u{f061} b\u{f0b7}");
    inline.props.font = Some("Symbol".into());
    let paragraph = Paragraph { inlines: vec![inline], ..Paragraph::default() };
    let (parts, lost) = parts(&document(blocks([paragraph])));
    // Letters in a font of signs would become signs.
    assert_eq!(&parts.text[..], b"a b\xb7\r\n");
    let fonts: Vec<_> = parts.looks.iter().map(|(end, look)| (*end, look.font)).collect();
    assert_eq!(fonts, [(1, 56), (3, 16), (4, 56), (6, 0)]);
    assert_eq!(lost, [(What::Font, How::Replaced, 1)]);
}

#[test]
fn rulers() {
    let side = |width, color| {
        Some(Border { kind: BorderKind::Single, width: Length::new(width, Unit::QUARTER_POINT), color })
    };
    let blue = Color::Rgb(Rgb::from_bytes([0, 0, 255]));
    let line = side(12, blue);
    let tab = |at, kind, leader| TabStop { position: twips(at), kind, leader };
    let props = ParaProps {
        alignment: Some(Alignment::Right),
        left: Some(twips(300)),
        right: Some(twips(-100)),
        first_line: Some(twips(-300)),
        above: Some(twips(120)),
        below: Some(twips(60)),
        line_spacing: Some(LineSpacing::Exactly(twips(480))),
        keep_together: Some(true),
        keep_with_next: Some(true),
        outline_level: Some(2),
        tabs: Some(vec![
            tab(2000, TabKind::Decimal, TabLeader::Line),
            tab(1000, TabKind::Center, TabLeader::Dots),
            tab(-5, TabKind::Left, TabLeader::None),
        ]),
        borders: Some(Borders {
            sides: Sides { top: line, bottom: line, ..Sides::default() },
            ..Borders::default()
        }),
        background: Some(Color::Rgb(Rgb::from_bytes([128, 128, 255]))),
        ..ParaProps::default()
    };
    let around = Borders {
        sides: {
            let line = side(3, Color::Auto);
            Sides { top: line, right: line, bottom: line, left: line }
        },
        ..Borders::default()
    };
    let framed = ParaProps { borders: Some(around), ..ParaProps::default() };
    let made = [props, framed].map(|props| Paragraph { props, ..paragraph("a") });
    let (parts, lost) = parts(&document(blocks(made)));
    let plain = Ruler { is_styled: false, ..Ruler::default() };
    let wanted = Ruler {
        alignment: Along::Right,
        left: 300,
        right: -100,
        first: -300,
        above: 120,
        below: 60,
        spacing: 480,
        keep_together: true,
        keep_with_next: true,
        level: 2,
        stops: vec![Stop { at: 1000, kind: 1, leader: 1 }, Stop { at: 2000, kind: 3, leader: 3 }],
        frame: Frame { sides: FrameSides::Lines([false, false, true, true]), line: 3, color: 3 },
        shade: 50,
        shade_color: 3,
        ..plain.clone()
    };
    assert_eq!(parts.rulers[0].1, wanted);
    let frame = Frame { sides: FrameSides::Box, line: 0, color: 0 };
    assert_eq!(parts.rulers[1].1, Ruler { frame, ..plain });
    assert_eq!(lost, [(What::ParagraphFormat, How::Dropped, 1)]);
}

#[test]
fn how_far_lines_are_apart() {
    let spacing = |line_spacing: LineSpacing| {
        let props = ParaProps { line_spacing: Some(line_spacing), ..ParaProps::default() };
        let (parts, lost) = parts(&document(blocks([Paragraph { props, ..paragraph("a") }])));
        (parts.rulers[0].1.spacing, lost.len())
    };
    assert_eq!(spacing(LineSpacing::default()), (Ruler::AUTO, 0));
    // A line and a half of twelve points, with a fifth between them.
    assert_eq!(spacing(LineSpacing::Multiple(Lines::new(3, 2))), (432, 1));
    assert_eq!(spacing(LineSpacing::Multiple(Lines::new(1, 2))), (Ruler::AUTO, 1));
    assert_eq!(spacing(LineSpacing::AtLeast(twips(200))), (Ruler::AUTO, 0));
    assert_eq!(spacing(LineSpacing::AtLeast(twips(500))), (500, 0));
    assert_eq!(spacing(LineSpacing::Exactly(twips(200))), (200, 0));
}

/// Word has its own names for styles, and what they look like is in another file.
#[test]
fn styles() {
    let style = |name: &str, kind, level| Style {
        name: name.into(),
        kind,
        paras: ParaProps { outline_level: level, ..ParaProps::default() },
        ..Style::default()
    };
    let mut made = document(blocks(["Title", "Own", "Text"].map(paragraph)));
    made.styles = vec![
        style("Heading Level 1", StyleKind::Paragraph, Some(1)),
        style("Body", StyleKind::Paragraph, None),
        style("Character 2", StyleKind::Character, None),
    ];
    made.styles[1].paras.left = Some(twips(500));
    let Block::Paragraph(p) = &mut made.sections[0].blocks[0] else { panic!() };
    p.style = Some(StyleId(0));
    p.inlines[0].style = Some(StyleId(2));
    let Block::Paragraph(p) = &mut made.sections[0].blocks[1] else { panic!() };
    p.style = Some(StyleId(1));
    let Block::Paragraph(p) = &mut made.sections[0].blocks[2] else { panic!() };
    (p.style, p.props.alignment) = (Some(StyleId(0)), Some(Alignment::Center));
    let (parts, lost) = parts(&made);
    let rulers: Vec<_> =
        parts.rulers.iter().map(|(_, r)| (r.is_styled, r.style, r.char_style, r.left)).collect();
    // One that says something itself has it all, and the name.
    assert_eq!(rulers, [(true, 88, 88, 0), (false, 30, 30, 500), (false, 30, 88, 0)]);
    assert_eq!(parts.looks[0], (5, Look { style: 2, ..Look::default() }));
    assert_eq!(lost, [(What::Style, How::Dropped, 1)]);
}

#[test]
fn notes() {
    let note = |id| InlineKind::Note(NoteId(id));
    let made = |marks: [Option<&str>; 2]| {
        let mut made = document(blocks([of([words("A"), note(1), words("b"), note(0)]), paragraph("C")]));
        made.notes = ["zero", "one"]
            .into_iter()
            .zip(marks)
            .map(|(text, mark)| Note {
                mark: mark.map(Into::into),
                blocks: blocks([of([InlineKind::NoteNumber, words(text)])]),
                ..Note::default()
            })
            .collect();
        made
    };
    let first = well(&made([None, Some("*")]));
    // Their text comes after all other, in the order in which they are named.
    assert_eq!(&first.text[..], b"A*b\x05\r\nC\r\n*one\r\n\x05zero\r\n");
    let places: Vec<_> = first.notes.iter().map(|note| (note.at, note.text)).collect();
    assert_eq!(places, [(1, 9), (3, 15)]);
    let special: Vec<_> =
        first.looks.iter().filter(|(_, look)| look.is_special).map(|(end, _)| *end).collect();
    assert_eq!(special, [4, 16]);
    // Endnotes come at the end of the division.
    let mut second = made([None, None]);
    second.notes.iter_mut().for_each(|note| note.kind = NoteKind::Endnote);
    assert!(well(&second).divisions[0].1.notes_at_end);
    second.notes[0].kind = NoteKind::Footnote;
    assert_eq!(parts(&second).1, [(What::Note, How::Approximated, 1)]);
    // A note twice, one in a note, and one that nothing names.
    let mut third = made([None, None]);
    third.sections[0].blocks = blocks([of([note(0), note(0)])]);
    third.notes[0].blocks = blocks([of([note(1)])]);
    assert_eq!(parts(&third).1, [(What::Note, How::Dropped, 3)]);
}

#[test]
fn fields_and_places() {
    let field = |kind: FieldKind| InlineKind::Field(Field { kind, result: vec![Inline::text("9")] });
    let word = |text: &str| field(FieldKind::Word(text.into()));
    let mark = |is_start: bool, name: &str| {
        InlineKind::Bookmark(if is_start { Bookmark::Start(name.into()) } else { Bookmark::End(name.into()) })
    };
    let made = document(blocks([of([
        field(FieldKind::PageNumber),
        field(FieldKind::Date),
        field(FieldKind::Time),
        mark(true, "here"),
        word("SEQ Figure \\* ARABIC"),
        mark(false, "here"),
        word("SEQ Figure \\r5 \\h"),
        word("PAGEREF here \\h"),
        word("SEQ Figure here"),
        // What Word cannot count is text.
        word("SEQ Figure \\* ROMAN"),
        field(FieldKind::PageCount),
        mark(true, "a name that is too long for Word for DOS"),
        mark(false, "a name that is too long for Word for DOS"),
        mark(true, "without an end"),
    ])]));
    let (parts, lost) = parts(&made);
    assert_eq!(&parts.text[..], b"\x01\x02\x03\x07\x07\x08\x0899\r\n");
    assert_eq!((parts.looks[0].0, parts.looks[0].1.is_special), (7, true));
    let counts: Vec<_> = parts.counts.iter().map(|c| (c.at, &c.name[..], c.value, c.action)).collect();
    assert_eq!(counts, [(3, &b"Figure"[..], 1, 0), (4, b"Figure", 5, 2)]);
    let references: Vec<_> = parts.references.iter().map(|r| (r.at, &r.name[..], &r.bookmark[..])).collect();
    assert_eq!(references, [(5, &b"page"[..], &b"here"[..]), (6, b"Figure", b"here")]);
    let places: Vec<_> = parts.bookmarks.iter().map(|b| (&b.name[..], b.start, b.end)).collect();
    assert_eq!(places, [(&b"here"[..], 3, 4)]);
    assert_eq!(lost, [(What::Field, How::Replaced, 2), (What::Bookmark, How::Dropped, 2)]);
}

#[test]
fn sections_and_headers() {
    let some = |text: &str| Some(blocks([paragraph(text)]));
    let mut made = document(blocks([paragraph("One")]));
    made.even_pages_differ = true;
    let first = &mut made.sections[0];
    first.headers = Bands { other: some("Odd"), even: some("Even"), first: Some(Vec::new()) };
    first.footers = Bands { other: some("Foot"), even: some("Foot"), first: some("Foot") };
    first.first_page_differs = true;
    first.first_page = Some(3);
    let page = Page {
        width: twips(11_906),
        height: twips(16_838),
        margins: Sides { top: twips(1000), right: twips(1106), bottom: twips(1838), left: twips(1200) },
        gutter: twips(400),
        header: twips(500),
        footer: twips(700),
    };
    made.sections.push(Section {
        start: SectionStart::Continuous,
        page,
        columns: Columns { count: 2, gap: twips(400), ..Columns::default() },
        page_numbers: NumberKind::UpperLetter,
        headers: Bands { even: some("Odd"), ..Bands::default() },
        blocks: blocks([paragraph("Two")]),
        ..Section::default()
    });
    let parts = well(&made);
    assert_eq!(&parts.text[..], b"Odd\r\nEven\r\nFoot\r\nOne\r\n\x0cOdd\r\nTwo\r\n\x0c");
    let bands: Vec<_> = parts.rulers.iter().map(|(_, ruler)| ruler.band).collect();
    let band = |is_footer, [on_odd, on_even, on_first]: [bool; 3]| {
        Some(Band { is_footer, on_odd, on_even, on_first })
    };
    assert_eq!(
        bands[..3],
        [band(false, [true, false, false]), band(false, [false, true, false]), band(true, [true; 3])]
    );
    // The footer goes on in the second section, and the header is the same on all pages.
    assert_eq!(bands[3..], [None, None, band(false, [true; 3]), None, None]);
    let [(at, one), (end, two)] = parts.divisions[..] else { panic!() };
    assert_eq!((at, end, one.first_page, one.start), (23, 34, Some(3), 2));
    let wanted = Division {
        is_styled: false,
        start: 0,
        numbers: 3,
        width: 11_906,
        height: 16_838,
        top: 1000,
        text_height: 14_000,
        left: 1200,
        text_width: 4400,
        columns: 2,
        gap: 400,
        gutter: 400,
        header: 500,
        footer: 16_138,
        ..Division::default()
    };
    assert_eq!(two, wanted);
    // Paper that Word cannot have.
    made.sections[1].page.width = twips(40_000);
    assert_eq!(self::parts(&made).1, [(What::Section, How::Replaced, 1)]);
}

#[test]
fn a_table() {
    let cell = |all: &[&str]| Cell {
        blocks: blocks(all.iter().copied().map(paragraph)),
        ..Cell { width: twips(2000), ..Cell::default() }
    };
    let row = Row { cells: vec![cell(&["a", "b"]), cell(&["c"]), cell(&[""])], ..Row::default() };
    let table = Table { rows: vec![row] };
    let (parts, lost) = parts(&document(vec![Block::Table(table)]));
    assert_eq!(&parts.text[..], b"a b\tc\t\r\n");
    let stops: Vec<_> = parts.rulers[0].1.stops.iter().map(|stop| stop.at).collect();
    assert_eq!((stops, lost), (vec![2000, 4000], vec![(What::Table, How::Approximated, 1)]));
}

#[test]
fn the_summary() {
    let mut made = document(blocks([paragraph("One")]));
    made.info.title = Some("Één – titel".into());
    made.info.keywords = Some("k".repeat(100));
    made.info.subject = Some("s".into());
    made.default_tab = Some(twips(567));
    let (parts, lost) = parts(&made);
    assert_eq!((&parts.summary.title[..], parts.summary.keywords.len()), (&b"\x90\x82n - titel"[..], 80));
    assert_eq!(parts.default_tab, 567);
    assert_eq!(lost, [(What::Info, How::Dropped, 2), (What::Info, How::Approximated, 1)]);
}
