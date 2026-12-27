//! What a document becomes in a file.

use docmeleon_core::{Color, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use docmeleon_wordstar::{Code, File, Version, codes, open, write};

fn document(blocks: Vec<Block>) -> Document {
    let page = Page { width: inches(850), height: inches(1100), ..Page::default() };
    let sides = Sides { top: inches(100), right: inches(100), bottom: inches(100), left: inches(100) };
    let page = Page { margins: sides, ..page };
    Document { sections: vec![Section { page, blocks, ..Section::default() }], ..Document::default() }
}

fn inches(hundredths: i64) -> Length {
    Length::points(72).scaled(hundredths, 100)
}

fn paragraph(text: &str) -> Paragraph {
    Paragraph { inlines: vec![Inline::text(text)], ..Paragraph::default() }
}

fn with(props: ParaProps, inlines: Vec<Inline>) -> Block {
    Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() })
}

fn looks(text: &str, props: CharProps) -> Inline {
    Inline { props, ..Inline::text(text) }
}

/// The text of the file, with sequences as `<9>` and other codes as Rust writes them; without the commands of the page.
fn written(document: &Document) -> (String, Losses) {
    let (file, losses) = write(document, &Limits::default()).unwrap();
    let parts = file.parts(&Limits::default()).unwrap();
    assert_eq!((parts.version, parts.damaged, parts.styles.len()), (Version::V55, 0, 0));
    let mut out = String::new();
    for (_, code) in codes(&parts.text, Version::V55) {
        match code {
            Code::Letter(byte) => out.push(byte.into()),
            Code::SoftSpace => out.push('\u{a0}'),
            Code::Extended(byte) => out.push_str(&format!("[{byte:02x}]")),
            Code::Control(byte) => out.push_str(&format!("^{}", char::from(byte + 0x40))),
            Code::Sequence { kind: 9, data } => {
                let to = u16::from_le_bytes([data[2], data[3]]);
                let letter = if data[4] == 0xa0 { '~' } else { data[4].into() };
                out.push_str(&format!("<{letter}{}>", f64::from(to) / 1800.0));
            }
            Code::Sequence { kind, .. } => out.push_str(&format!("<{kind}>")),
            Code::Return { soft } => out.push_str(if soft { "/\n" } else { "\n" }),
            Code::Overprint | Code::Damaged => panic!(),
        }
    }
    (out, losses)
}

/// The same after the commands that every file of these tests begins with.
fn after(document: &Document) -> String {
    let (text, losses) = written(document);
    assert!(losses.is_empty(), "{losses:?}");
    let start = ".pf on\n.mt 6\n.mb 6\n.po 1.00\"\n.op\n";
    text.strip_prefix(start).unwrap_or_else(|| panic!("{text}")).to_string()
}

fn told(document: &Document) -> Vec<(What, How)> {
    written(document).1.iter().map(|loss| (loss.what, loss.how)).collect()
}

#[test]
fn text_and_print_controls() {
    let on = Some(true);
    let line = vec![
        Inline::text("a "),
        looks("bold", CharProps { bold: on, ..CharProps::default() }),
        looks("both", CharProps { bold: on, italic: on, ..CharProps::default() }),
        looks("up", CharProps { position: Some(Position::Super), ..CharProps::default() }),
        looks("gone", CharProps { strike: Some(Strike::Single), ..CharProps::default() }),
    ];
    let text = after(&document(vec![with(ParaProps::default(), line)]));
    assert_eq!(text, ".oj off\na ^Bbold^Yboth^B^Y^Tup^T^Xgone^X\n");
    let line = |underline| looks("x y", CharProps { underline: Some(underline), ..CharProps::default() });
    let blocks =
        [Underline::Single, Underline::Words].map(|kind| with(ParaProps::default(), vec![line(kind)]));
    assert_eq!(after(&document(blocks.into())), ".ul on\n.oj off\n^Sx y^S\n.ul off\n^Sx y^S\n");
}

#[test]
fn letters() {
    let text = after(&document(vec![Block::Paragraph(paragraph("é\u{a0}x\u{ad}y £ ½ α"))]));
    assert_eq!(text, ".oj off\n[82]^Ox^^y [9c] [ab] [e0]\n");
    // Two letters that only the later set has, so all of the text is in it, and a font says so.
    let text = after(&document(vec![Block::Paragraph(paragraph("São João é"))]));
    assert_eq!(text, ".oj off\n<2>S[c6]o Jo[c6]o [82]\n");
    let other = document(vec![Block::Paragraph(paragraph("“a” – 日"))]);
    assert_eq!(written(&other).0.lines().last(), Some("\"a\" - ?"));
    let losses: Vec<_> = written(&other).1.iter().map(|loss| (loss.how, loss.count)).collect();
    assert_eq!(losses, [(How::Replaced, 1), (How::Approximated, 3)]);
}

#[test]
fn lines_that_start_with_a_dot() {
    let text = after(&document(vec![Block::Paragraph(paragraph(".pa is a command"))]));
    assert_eq!(text, ".oj off\n[2e]pa is a command\n");
}

#[test]
fn lines_are_broken() {
    // Sixty-five letters of a tenth of an inch are on a line.
    let text = "0123456789 ".repeat(7);
    let props = ParaProps { left: Some(inches(50)), first_line: Some(inches(-50)), ..ParaProps::default() };
    let line = "0123456789 ".repeat(6);
    let blocks = vec![with(props, vec![Inline::text(text.trim_end())])];
    let expected = format!(".lm 0.50\"\n.pm 0.00\"\n.oj off\n{line}/\n<~0.5>0123456789\n");
    assert_eq!(after(&document(blocks)), expected);
}

#[test]
fn how_lines_stand() {
    let along = |alignment| ParaProps { alignment: Some(alignment), ..ParaProps::default() };
    let text = |text: &str| vec![Inline::text(text)];
    let double =
        ParaProps { line_spacing: Some(LineSpacing::Multiple(Lines::new(2, 1))), ..ParaProps::default() };
    let exact = LineSpacing::Exactly(Length::points(15));
    let exact = ParaProps { line_spacing: Some(exact), right: Some(inches(100)), ..ParaProps::default() };
    let blocks = vec![
        with(along(Alignment::Center), text("middle")),
        with(along(Alignment::Right), text("right")),
        with(along(Alignment::Justify), text("both")),
        with(double, text("double")),
        with(exact, text("exact")),
    ];
    let expected = ".oj off\n.oc on\n<~2.95>middle\n.oc off\n.oj off\n<]6>right\n.oj on\nboth\n.oj off\n.ls 2\ndouble/\n\n\
        .rm 5.50\"\n.ls 1\n.lh 10\nexact\n";
    assert_eq!(after(&document(blocks)), expected);
}

#[test]
fn tabs() {
    let stop = |position, kind, leader| TabStop { position: inches(position), kind, leader };
    let line = |stops: Vec<TabStop>, text: &str| {
        let parts = text.split_inclusive('\t').flat_map(|part| {
            let tab = part.ends_with('\t').then(|| Inline::new(InlineKind::Tab));
            [Some(Inline::text(part.trim_end_matches('\t'))), tab].into_iter().flatten()
        });
        with(ParaProps { tabs: Some(stops), ..ParaProps::default() }, parts.collect())
    };
    let none = TabLeader::None;
    let blocks = vec![
        line(vec![], "a\tb"),
        line(vec![stop(200, TabKind::Left, none), stop(400, TabKind::Left, TabLeader::Dots)], "a\tb\tc"),
        line(vec![stop(300, TabKind::Decimal, none)], "a\t12.5"),
        line(vec![stop(325, TabKind::Center, none), stop(650, TabKind::Right, none)], "a\tmid\tend"),
    ];
    let expected = ".oj off\na< 0.5>b\n.tb 2.00\" 4.00\"\na< 2>b<.4>c\n.tb #3.00\"\na<#2.8>12.5\n.tb 0\na<!3.1>mid<]6.2>end\n";
    assert_eq!(after(&document(blocks)), expected);
    let strange = document(vec![line(vec![stop(100, TabKind::Center, none)], "a\tb")]);
    assert_eq!(told(&strange), [(What::ParagraphFormat, How::Approximated)]);
}

#[test]
fn pages() {
    let mut document = document(vec![Block::Paragraph(paragraph("One"))]);
    document.even_pages_differ = true;
    let first = document.sections[0].clone();
    let mut second = Section { blocks: vec![Block::Paragraph(paragraph("Two"))], ..first };
    let number = Inline::new(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }));
    let header = Paragraph { inlines: vec![Inline::text("No. #"), number], ..Paragraph::default() };
    let centered = ParaProps { alignment: Some(Alignment::Center), ..ParaProps::default() };
    second.headers.other = Some(vec![Block::Paragraph(header), Block::Paragraph(Paragraph::default())]);
    second.headers.even = Some(vec![with(centered, vec![Inline::text("even")])]);
    second.page.header = inches(50);
    second.first_page = Some(5);
    second.columns = Columns { count: 2, gap: inches(50), ..Columns::default() };
    document.sections.push(second);
    let expected = ".oj off\nOne\n.pa\n.rm 3.00\"\n.hm 1\n.co 2, 0.50\"\n.h1o No. \\##\n.h1e <!1.3>even\n.h2o  \n.h2e\n\
        .pn 5\n.op\nTwo\n";
    assert_eq!(after(&document), expected);
}

#[test]
fn breaks() {
    let to = |to| Inline::new(InlineKind::Break(to));
    let line =
        vec![Inline::text("a"), to(Break::Page), Inline::text("b"), to(Break::Column), Inline::text("c")];
    let on = ParaProps { page_break_before: Some(true), ..ParaProps::default() };
    let text = after(&document(vec![with(ParaProps::default(), line), with(on, vec![Inline::text("d")])]));
    assert_eq!(text, ".oj off\na/\n.pa\nb/\n.cb\nc\n.pa\nd\n");
}

#[test]
fn notes() {
    let note = |kind, mark: Option<&str>| Note {
        kind,
        mark: mark.map(Into::into),
        blocks: vec![with(
            ParaProps::default(),
            vec![Inline::new(InlineKind::NoteNumber), Inline::text(" foot")],
        )],
    };
    let named = |id| Inline::new(InlineKind::Note(NoteId(id)));
    let mut document =
        document(vec![with(ParaProps::default(), vec![Inline::text("a"), named(0), named(1), named(2)])]);
    document.notes = vec![
        note(NoteKind::Footnote, None),
        note(NoteKind::Endnote, None),
        note(NoteKind::Footnote, Some("*")),
    ];
    document.footnotes.start = 3;
    let (file, losses) = write(&document, &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    let parts = file.parts(&Limits::default()).unwrap();
    let sequences: Vec<(u8, Vec<u8>)> =
        codes(&parts.text, Version::V55)
            .filter_map(|(_, code)| {
                if let Code::Sequence { kind, data } = code { Some((kind, data.to_vec())) } else { None }
            })
            .collect();
    // Its lines, its number, what the number looks like, and the text with the sequence for the number.
    assert_eq!(sequences[0], (3, b"\x01\0\x03\0\x30\x1d\x09\0\x03\x01\0\x03\0\x30\x09\0\x1d foot".to_vec()));
    assert_eq!((sequences[1].0, &sequences[1].1[..5]), (4, &b"\x01\0\x01\0\x30"[..]));
    assert_eq!((sequences[2].0, &sequences[2].1[..5]), (5, &b"\x01\0\0\x80\0"[..]));
    let (again, _) = open(&file.to_bytes(), &Limits::default()).unwrap();
    assert_eq!((again.notes, again.footnotes.start), (document.notes, 3));
}

#[test]
fn notes_that_are_too_long() {
    let long = paragraph(&"word ".repeat(20_000));
    let mut document =
        document(vec![with(ParaProps::default(), vec![Inline::new(InlineKind::Note(NoteId(0)))])]);
    document.notes = vec![Note { blocks: vec![Block::Paragraph(long)], ..Note::default() }];
    let (file, losses) = write(&document, &Limits::default()).unwrap();
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::Note, How::Approximated)]
    );
    let (again, _) = open(&file.to_bytes(), &Limits::default()).unwrap();
    assert_eq!((again.notes.len(), again.sections[0].blocks.len()), (0, 2));
}

#[test]
fn tables() {
    let cell = |text: &str| Cell {
        width: inches(150),
        blocks: vec![Block::Paragraph(paragraph(text))],
        ..Cell::default()
    };
    let row = Row { cells: vec![cell("a"), cell("b"), cell("c")], ..Row::default() };
    let document = document(vec![Block::Table(Table { rows: vec![row.clone(), row] })]);
    assert_eq!(told(&document), [(What::Table, How::Approximated)]);
    let text = written(&document).0;
    assert!(text.ends_with(".tb 1.50\" 3.00\"\n.oj off\na< 1.5>b< 3>c\na< 1.5>b< 3>c\n"), "{text}");
}

#[test]
fn fonts_and_colours() {
    let look = |font: &str, size, color: [u8; 3]| CharProps {
        font: Some(font.into()),
        size: Some(Length::points(size)),
        color: Some(Color::Rgb(Rgb::from_bytes(color))),
        ..CharProps::default()
    };
    let fine = looks("a", look("Times Roman", 14, [170, 0, 0]));
    let (text, losses) = written(&document(vec![with(ParaProps::default(), vec![fine])]));
    assert!(losses.is_empty() && text.ends_with("<2><1>a\n"), "{text} {losses:?}");
    let other = looks("a", look("Comic Sans MS", 14, [160, 0, 0]));
    let told = told(&document(vec![with(ParaProps::default(), vec![other])]));
    assert_eq!(told, [(What::CharacterFormat, How::Approximated), (What::Font, How::Replaced)]);
}

#[test]
fn what_is_told() {
    let mut document = document(vec![
        with(ParaProps { above: Some(inches(10)), ..ParaProps::default() }, vec![Inline::text("a")]),
        with(
            ParaProps::default(),
            vec![Inline::text("a"), Inline::new(InlineKind::LineBreak), Inline::text("b")],
        ),
    ]);
    document.info.title = Some("Title".into());
    document.styles = vec![Style { name: "One".into(), ..Style::default() }];
    document.sections[0].first_page_differs = true;
    let expected = [
        (What::ParagraphFormat, How::Dropped),
        (What::ParagraphFormat, How::Approximated),
        (What::Info, How::Dropped),
        (What::Style, How::Dropped),
        (What::Header, How::Dropped),
    ];
    let told = told(&document);
    assert_eq!(told.len(), expected.len(), "{told:?}");
    assert!(expected.iter().all(|loss| told.contains(loss)), "{told:?}");
}

#[test]
fn commands_come_back() {
    let own = |data: &[u8]| Own { format: "wordstar", key: "line", data: data.into() };
    let mut p = paragraph("a");
    p.own = vec![own(b".cp 5"), own(b".. aside"), own(b"no command\r\n")];
    let (text, losses) = written(&document(vec![Block::Paragraph(p)]));
    assert!(text.ends_with(".cp 5\n.. aside\n.oj off\na\n"), "{text}");
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Own]);
}

#[test]
fn an_empty_document() {
    let (file, losses) = write(&Document::default(), &Limits::default()).unwrap();
    assert!(losses.is_empty());
    let data = file.to_bytes();
    assert_eq!((data.len(), &data[..5]), (256, &b"\x1d\x7d\0\0\x55"[..]));
    assert_eq!(File::parse(&data).unwrap().version(), Version::V55);
}
