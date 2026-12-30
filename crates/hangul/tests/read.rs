//! Files made here, and the documents that come of them.

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_hangul::{File, NOTICE, Version, is_hangul, open};
use docmeleon_text::{
    Alignment, Block, Bookmark, BorderKind, Break, CellJoin, Document, FieldKind, Inline, InlineKind,
    LineSpacing, NoteKind, NumberKind, Paragraph, Position, SectionStart, TabKind, TabLeader, Table,
    Underline, VerticalAlign,
};

mod made;

use made::{five, gif, longs, three, with, words};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document in a file of which nothing is lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// The document in a file, and what is lost of it.
fn lossy(data: &[u8]) -> (Document, Vec<(What, How, usize)>) {
    let (document, losses) = read(data);
    let mut lost: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how, loss.count as usize)).collect();
    lost.sort_by_key(|loss| format!("{loss:?}"));
    (document, lost)
}

/// Lengths of version 3, and of version 5.
fn units(n: i64) -> Length {
    Length::new(n, Unit::per_inch(1800))
}

fn fine(n: i64) -> Length {
    Length::new(n, Unit::per_inch(7200))
}

fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color::Rgb(Rgb::from_bytes([red, green, blue]))
}

fn paragraph(block: &Block) -> &Paragraph {
    let Block::Paragraph(paragraph) = block else { panic!("{block:?}") };
    paragraph
}

fn table(block: &Block) -> &Table {
    let Block::Table(table) = block else { panic!("{block:?}") };
    table
}

fn inlines(inlines: &[Inline]) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".into(),
        InlineKind::LineBreak => "↵".into(),
        InlineKind::Break(Break::Column) => "[column]".into(),
        InlineKind::Note(id) => format!("[note {}]", id.0),
        InlineKind::NoteNumber => "[number]".into(),
        InlineKind::Picture(placed) => format!("[picture {}]", placed.picture.0),
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("[{name}:"),
        InlineKind::Bookmark(Bookmark::End(name)) => format!(":{name}]"),
        InlineKind::Field(field) => match &field.kind {
            FieldKind::PageNumber => "#".into(),
            FieldKind::Link(to) => format!("<{to}|{}>", self::inlines(&field.result)),
            other => format!("{other:?}({})", self::inlines(&field.result)),
        },
        other => panic!("{other:?}"),
    };
    inlines.iter().map(one).collect()
}

/// A line for each paragraph, with its label before it; a table with its cells between bars.
fn texts(blocks: &[Block]) -> Vec<String> {
    let one = |block: &Block| match block {
        Block::Paragraph(paragraph) => {
            let label = paragraph.label.as_ref().map(|label| inlines(&label.inlines)).unwrap_or_default();
            label + &inlines(&paragraph.inlines)
        }
        Block::Table(table) => {
            let cells = |row: &docmeleon_text::Row| {
                row.cells.iter().map(|cell| texts(&cell.blocks).join("/")).collect::<Vec<_>>().join("|")
            };
            format!("[{}]", table.rows.iter().map(cells).collect::<Vec<_>>().join("||"))
        }
    };
    blocks.iter().map(one).collect()
}

fn main_text(document: &Document) -> Vec<String> {
    document.sections.iter().flat_map(|section| texts(&section.blocks)).collect()
}

#[test]
fn the_sentence_that_is_asked_for() {
    assert!(NOTICE.starts_with("본 제품은") && NOTICE.ends_with("개발하였습니다."));
}

#[test]
fn what_is_opened_and_what_not() {
    let limits = Limits::default();
    let old = three::file(vec![three::para("a")]);
    let new = five::made(&[five::first("a")]);
    assert!(is_hangul(&old) && is_hangul(&new.file()));
    assert!(!is_hangul(b"HWP Document File") && !is_hangul(b"{\\rtf1}") && !is_hangul(b""));
    assert_eq!(File::parse(&old, &limits).unwrap().version(), Version([3, 0, 0, 0]));
    let file = new.file();
    let parsed = File::parse(&file, &limits).unwrap();
    assert_eq!(parsed.version(), Version([5, 0, 3, 4]));
    assert_eq!(parsed.names(&limits).unwrap().len(), 3);
    assert_eq!(parsed.clone().into_owned().to_bytes(), file);

    let error = |data: &[u8]| open(data, &limits).map(|_| ()).unwrap_err();
    let early = three::Made { version: b"2.00", ..three::made(Vec::new()) };
    assert!(matches!(error(&early.file()), Error::UnsupportedVersion));
    let locked = three::made(Vec::new()).paper(&[(96, &[1])]);
    assert!(matches!(error(&locked.file()), Error::Protected));
    assert!(matches!(error(&old[..200]), Error::NotThisFormat));
    // A password, a document for distribution, management of rights.
    for flags in [2, 4, 16] {
        assert!(matches!(error(&five::Made { flags, ..new.clone() }.file()), Error::Protected));
    }
    let later = five::Made { version: 0x0600_0000, ..new };
    assert!(matches!(error(&later.file()), Error::UnsupportedVersion));
}

#[test]
fn letters_of_version_3() {
    let para = three::para("한글 abc")
        .tab()
        .codes(&[0x4000, 0x3404, 0x81, 0x82, 0x2e03, 0xd3c5, 0x1f01])
        .short(30, 2, &[])
        .text("x");
    let mut made = three::made(vec![para.clone(), three::para("")]);
    made.info = with(made.info, &[(0, &words(&[three::code('책'), 0x41])), (224, &words(&[0x42]))]);
    let document = whole(&made.file());
    assert_eq!(main_text(&document), ["한글 abc→伽·“”③\u{1112}\u{119e}\u{11ab}ぁ\u{a0}x", ""]);
    assert_eq!(document.info.title.as_deref(), Some("책A"));
    assert_eq!(document.info.author.as_deref(), Some("B"));
    assert_eq!(whole(&three::Made { is_packed: true, ..made }.file()), document);

    // A key, a sign that is nearly the same, one that nobody knows, a fixed space, and two letters over each other.
    let over = words(&[0x2e0a, 0x2e14]);
    let para =
        three::para("").codes(&[0x330e, 0x2f01, 0x5fff]).short(31, 2, &[]).short(23, 5, &over).text(".");
    let (document, lost) = lossy(&three::file(vec![para]));
    assert_eq!(main_text(&document), ["Ctrl□\u{fffd} ⑪."]);
    assert_eq!(lost, [(What::Character, How::Approximated, 3), (What::Character, How::Replaced, 1)]);
}

#[test]
fn looks_of_version_3() {
    let heading = three::look(500, 1, &[(26, &[2])]);
    let mut made = three::made(vec![
        three::para("가")
            .look(250, 0, &[(26, &[1 | 4]), (24, &[4])])
            .text("나a")
            .look(200, 1, &[(26, &[32]), (16, &[5; 7]), (25, &[50])])
            .text("b"),
        three::Para { style: 1, looks: vec![(0, heading.clone())], ..three::para("Head") },
        three::para("c").standing(&[
            (0, &words(&[500, 100])),
            (4, &(-200i16).to_le_bytes()),
            (6, &words(&[0x8000 | 400, 90])),
            (11, &[3]),
            // Three tab stops, of which the last one has dots before it.
            (12, &[1, 0]),
            (14, &words(&[900])),
            (16, &[0, 0]),
            (18, &words(&[1700])),
            (20, &[2, 1]),
            (22, &words(&[3000])),
            (181, &[1]),
            (183, &words(&[80])),
        ]),
        three::Para { paras: None, ..three::para("d") },
    ]);
    made.styles.push(("Heading", heading, three::paras(&[])));
    let document = whole(&made.file());
    let [first, head, third, fourth] = &document.sections[0].blocks[..] else { panic!() };
    let first = paragraph(first);
    assert_eq!(first.inlines.len(), 3, "{first:?}");
    assert_eq!(first.inlines[0].props, Default::default());
    let second = &first.inlines[1].props;
    assert_eq!((second.italic, second.underline), (Some(true), Some(Underline::Single)));
    assert_eq!(second.color, Some(rgb(255, 0, 0)));
    let last = &first.inlines[2].props;
    assert_eq!((last.font.as_deref(), last.size), (Some("Dotum"), Some(units(200))));
    assert_eq!((last.position, last.spacing), (Some(Position::Super), Some(units(10))));
    assert!(matches!(last.background, Some(Color::Rgb(grey)) if grey.red == grey.blue && grey.red > 0x7000));
    // The style has what the paragraph would have said.
    let head = paragraph(head);
    assert_eq!((head.style.unwrap().0, &head.inlines[0].props), (1, &Default::default()));
    assert_eq!((document.styles[1].name.as_str(), document.styles[1].chars.bold), ("Heading", Some(true)));

    let third = paragraph(third);
    let props = &third.props;
    assert_eq!((props.alignment, props.right), (Some(Alignment::Center), Some(units(100))));
    // The first line hangs out: the others stand further in.
    assert_eq!((props.left, props.first_line), (Some(units(700)), Some(units(-200))));
    assert_eq!((props.above, props.below), (Some(units(80)), Some(units(90))));
    assert_eq!(props.line_spacing, Some(LineSpacing::Exactly(units(400))));
    let tabs = props.tabs.as_ref().unwrap();
    assert_eq!(tabs.iter().map(|tab| tab.position).collect::<Vec<_>>(), [1400, 2200, 3500].map(units));
    assert_eq!((tabs[0].kind, tabs[2].kind), (TabKind::Right, TabKind::Center));
    assert_eq!((tabs[1].leader, tabs[2].leader), (TabLeader::None, TabLeader::Dots));
    assert!(props.borders.is_some());
    assert_eq!(&paragraph(fourth).props, props);
    assert_eq!(document.styles[0].paras.line_spacing, Some(LineSpacing::AtLeast(units(400))));
}

#[test]
fn pages_of_version_3() {
    let band = |kind: u8, on: u8| [&[0; 8][..], &[kind, on]].concat();
    let numbers = words(&[5, 3]);
    let paras = vec![
        three::para("one")
            .long(16, &band(0, 1), &[vec![three::para("even")]])
            .long(16, &band(0, 2), &[vec![three::para("odd").short(18, 4, &words(&[0, 1]))]])
            .short(20, 4, &numbers),
        three::Para { flags: 2, ..three::para("two") },
        three::para("three").standing(&[(172, &[2, 2]), (174, &words(&[400]))]),
        three::Para { paras: None, flags: 1, ..three::para("four") },
    ];
    let made = three::made(paras).paper(&[(5, &[1]), (98, &words(&[7]))]);
    let document = whole(&made.file());
    let [first, second] = &document.sections[..] else { panic!("{:?}", document.sections.len()) };
    // The paper lies on its side.
    assert_eq!((first.page.width, first.page.height), (units(21048), units(14880)));
    assert_eq!((first.page.margins.top, first.page.header), (units(1700), units(1000)));
    assert_eq!((first.page.margins.left, first.first_page), (units(2000), Some(7)));
    assert!(document.even_pages_differ);
    assert_eq!(texts(first.headers.even.as_ref().unwrap()), ["even"]);
    assert_eq!(texts(first.headers.other.as_ref().unwrap()), ["odd#"]);
    assert_eq!(texts(first.footers.other.as_ref().unwrap()), ["- # -"]);
    assert_eq!(texts(&first.blocks), ["one", "two"]);
    assert_eq!(paragraph(&first.blocks[1]).props.page_break_before, Some(true));
    assert_eq!((second.start, second.columns.count), (SectionStart::Continuous, 2));
    assert_eq!((second.columns.gap, second.columns.line), (units(400), true));
    assert_eq!(texts(&second.blocks), ["three", "[column]four"]);
}

#[test]
fn notes_and_fields_of_version_3() {
    let note = |number: u16, kind: u16, text: &str| {
        let text = three::para("").short(18, 4, &words(&[1 + kind, number])).text(text);
        ([&[0; 8][..], &words(&[number, kind, 0])].concat(), vec![vec![text]])
    };
    let mark = |kind: u16| {
        let name: Vec<u16> = "mark".bytes().map(u16::from).chain([0; 12]).collect();
        [words(&name), words(&[kind])].concat()
    };
    let mut para = three::para("a");
    for (number, kind, text) in [(3, 0, " foot"), (4, 0, " more"), (1, 1, " end")] {
        let (data, lists) = note(number, kind, text);
        para = para.long(17, &data, &lists);
    }
    let para = para.long(6, &mark(1), &[]).text("b").long(6, &mark(2), &[]).short(24, 3, &words(&[0]));
    let document = whole(&three::file(vec![para]));
    assert_eq!(main_text(&document), ["a[note 0][note 1][note 2][mark:b:mark]\u{ad}"]);
    let notes: Vec<_> = document.notes.iter().map(|note| (note.kind, texts(&note.blocks).concat())).collect();
    assert_eq!(notes[0], (NoteKind::Footnote, "[number] foot".to_owned()));
    assert_eq!(notes[2], (NoteKind::Endnote, "[number] end".to_owned()));
    assert_eq!((document.footnotes.start, document.endnotes.start), (3, 1));

    // The number of a heading of the second level, a remark that shows nowhere, and the number of a figure.
    let outline = with(vec![0; 60], &[(0, &words(&[1])), (2, &[1, 1]), (4, &words(&[1, 4]))]);
    let para = three::para("").short(28, 32, &outline).text("Head");
    let hidden = three::para("x").long(15, &[0; 8], &[vec![three::para("remark")]]);
    let figure = hidden.short(18, 4, &words(&[3, 12]));
    let (document, lost) = lossy(&three::file(vec![para, figure]));
    assert_eq!(main_text(&document), ["2.5.Head", "x12"]);
    let expected = [
        (What::Comment, How::Dropped, 1),
        (What::Field, How::Approximated, 1),
        (What::List, How::Approximated, 1),
    ];
    assert_eq!(lost, expected);
}

#[test]
fn tables_of_version_3() {
    let mut cells = vec![
        three::cell([0, 0, 3000, 400], "wide"),
        // A unit or two off: that is no line of its own.
        three::cell([0, 402, 1000, 800], "tall"),
        three::cell([1001, 400, 2000, 400], "b"),
        three::cell([1001, 800, 2000, 402], "c"),
    ];
    cells[0].lines = [0, 2, 3, 4];
    cells[0].more = vec![(24, &[100]), (19, &[1])];
    let margins = words(&[10, 20, 30, 40]);
    let para = three::para("before").standing(&[(11, &[3])]);
    let document = whole(&three::file(vec![para.table(&[(34, &margins)], &cells).text("after")]));
    assert_eq!(
        main_text(&document),
        ["before", "[wide||tall|b||tall|c]".replace("||tall|c", "|||c").as_str(), "after"]
    );
    let table = table(&document.sections[0].blocks[1]);
    assert_eq!((table.rows.len(), table.rows[1].cells.len()), (3, 2));
    let wide = &table.rows[0].cells[0];
    assert_eq!((wide.width, wide.align), (units(3000), VerticalAlign::Middle));
    let kinds = [wide.borders.left, wide.borders.right, wide.borders.top, wide.borders.bottom];
    let kinds = kinds.map(|line| line.map(|line| (line.kind, line.width)));
    let half = Length::points(1).scaled(1, 2);
    let expected = [
        None,
        Some((BorderKind::Single, Length::points(3).scaled(1, 2))),
        Some((BorderKind::Dotted, half)),
        Some((BorderKind::Double, half)),
    ];
    assert_eq!(kinds, expected);
    assert_eq!(wide.fill, rgb(0, 0, 0));
    let joins: Vec<_> = table.rows.iter().map(|row| row.cells[0].join).collect();
    assert_eq!(joins, [CellJoin::None, CellJoin::First, CellJoin::WithAbove]);
    let row = &table.rows[1];
    assert_eq!(
        (row.alignment, row.padding.left, row.padding.bottom),
        (Alignment::Center, units(10), units(40))
    );
}

#[test]
fn boxes_and_links_of_version_3() {
    let link = |to: &str| with(vec![0; 617], &[(0, &three::name(to, 200))]);
    let words_of = |kind: u16, options: u16| (words(&[options]), words(&[kind]));
    let mut button = three::cell([0, 0, 500, 300], "here");
    button.lines = [0; 4];
    let (options, kind) = words_of(3, 16);
    let para = three::para("go ")
        .table(&[(14, &options), (78, &kind)], std::slice::from_ref(&button))
        .text(" and on");
    let mut made = three::made(vec![para]);
    made.tail.push((3, [link("http://example.org/"), link("")].concat()));
    let document = whole(&made.file());
    assert_eq!(main_text(&document), ["go <http://example.org/|here> and on"]);

    // A box with a line around it, beside the text; and an equation.
    let (_, kind) = words_of(1, 0);
    let head: [(usize, &[u8]); 3] = [(8, &[1]), (10, &(-2i16).to_le_bytes()), (78, &kind)];
    let boxed = three::para("x").table(&head, &[three::cell([0, 0, 900, 300], "box")]);
    let (_, kind) = words_of(2, 0);
    let equation = three::cell([0, 0, 900, 300], "1 over a");
    let equation = three::para("y = ").table(&[(78, &kind)], &[equation]);
    let (document, lost) = lossy(&three::file(vec![boxed, equation]));
    assert_eq!(main_text(&document), ["x", "[box]", "y = 1 over a"]);
    assert_eq!(table(&document.sections[0].blocks[1]).rows[0].alignment, Alignment::Right);
    assert_eq!(lost, [(What::Object, How::Approximated, 2)]);
}

#[test]
fn pictures_of_version_3() {
    let name = three::name("dir\\Pic.gif", 256);
    let head: [(usize, &[u8]); 3] = [(74, &[2]), (83, &name), (42, &words(&[600, 400]))];
    let caption = [three::para("below")];
    let para = three::para("a").picture(&head, &[], &caption).picture(&head, &[], &[]);
    let mut made = three::made(vec![para]);
    let inside = [three::name("pic.gif", 32), gif(6, 4)].concat();
    made.tail.push((1, inside));
    let document = whole(&made.file());
    assert_eq!(main_text(&document), ["a[picture 0]", "below", "[picture 0]"]);
    assert_eq!((document.pictures.len(), &document.pictures[0].data[..]), (1, &gif(6, 4)[..]));
    let first = paragraph(&document.sections[0].blocks[0]);
    let InlineKind::Picture(placed) = &first.inlines[1].kind else { panic!() };
    assert_eq!((placed.width, placed.height), (Some(units(600)), Some(units(400))));

    // One that is not there, one of another program, and drawings: a box with text, and a round shape with text in it.
    let text = three::list(&[three::para("drawn")]);
    let object = |kind: u16, bits: i32, more: &[u8]| {
        let mut head = with(vec![0; 124], &[(4, &words(&[kind])), (88, &longs(&[1 << 17 | bits]))]);
        head.extend(more);
        let length = longs(&[head.len() as i32 - 4]);
        with(head, &[(0, &length)])
    };
    let details = |text: &[u8]| [longs(&[0, text.len() as i32]), text.to_vec()].concat();
    let frame = |count: i32| longs(&[24, 0, count, 0, 0, 0, 0]);
    let round = object(3, 1 << 19, &details(&text));
    let drawing = [frame(2), object(6, 0, &[]), details(&text), round, details(&[])].concat();
    let line = [frame(1), object(1, 0, &[]), longs(&[4, 0, 0])].concat();
    let para = three::para("b")
        .picture(&[(74, &[0])], &[], &[])
        .picture(&[(74, &[1])], &[], &[])
        .picture(&[(74, &[3])], &drawing, &[])
        .picture(&[(74, &[3])], &line, &[]);
    let (document, lost) = lossy(&three::file(vec![para]));
    assert_eq!(main_text(&document), ["b", "drawn", "drawn"]);
    let expected = [
        (What::Object, How::Approximated, 1),
        (What::Object, How::Dropped, 2),
        (What::Picture, How::Dropped, 1),
    ];
    assert_eq!(lost, expected);
}

#[test]
fn version_2_1() {
    let mut made = three::made(vec![three::para("이").long(11, &[0; 156], &[Vec::new()]).text("a")]);
    made.version = b"2.10";
    let (document, lost) = lossy(&made.file());
    assert_eq!(main_text(&document), ["이a"]);
    assert_eq!(lost, [(What::Picture, How::Dropped, 1)]);
}

#[test]
fn a_file_of_version_3_that_was_cut_off() {
    let made = three::made((0..9).map(|n| three::para(&format!("paragraph {n}"))).collect());
    let data = made.file();
    let (document, lost) = lossy(&data[..data.len() - 800]);
    assert!(main_text(&document).len() > 4);
    assert_eq!(lost, [(What::Damage, How::Dropped, 1)]);
}

#[test]
fn letters_of_version_5() {
    let first = five::first("한글 a").code(9, &[]).text("b\n\u{1f600}\u{1e}\u{18}");
    let mut made = five::made(&[first, five::para("next")]);
    let summary = {
        let title: Vec<u16> = "제목\0".encode_utf16().collect();
        let property = [longs(&[31, title.len() as i32]), words(&title)].concat();
        let mut data = vec![0; 28];
        data.extend([0; 16]);
        data.extend(longs(&[48, 0, 1, 2, 16]));
        data.extend(property);
        with(data, &[(48, &longs(&[0, 1, 2, 16]))])
    };
    made.streams.push(("\u{5}HwpSummaryInformation", summary));
    let document = whole(&made.file());
    assert_eq!(main_text(&document), ["한글 a→b↵\u{1f600}\u{a0}-", "next"]);
    assert_eq!(document.info.title.as_deref(), Some("제목"));
    assert_eq!(whole(&five::Made { is_packed: true, ..made }.file()), document);

    // A number in a circle that only the program knows, another sign of its own, and two halves over each other.
    let halves = [words(&[2, 0xa289, 0xa293])].concat();
    let para = five::first("\u{f02b2}\u{f0999}\u{1f}").control(23, "tcps", &halves, Vec::new());
    let (document, lost) = lossy(&five::made(&[para]).file());
    assert_eq!(main_text(&document), ["②\u{f0999} ⑪"]);
    assert_eq!(lost, [(What::Character, How::Approximated, 3)]);
}

#[test]
fn looks_of_version_5() {
    let bits = longs(&[1 | 2 | 1 << 2 | 1 << 18]);
    let color = longs(&[0x0000ff, 0, 0x00ffff]);
    let style = [five::text("바탕"), five::text("Normal"), vec![0, 0], words(&[0, 0, 0])].concat();
    let paras = five::paras(&[
        (0, &longs(&[3 << 2 | 1 << 16 | 1 << 17 | 1 << 18 | 1 << 23 | 1 << 25])),
        (4, &longs(&[2000, 1000, -400, 600, 800])),
        (28, &words(&[1, 0, 1])),
        (46, &longs(&[1, 2832])),
    ]);
    let tabs = [longs(&[0, 1, 5000]), vec![1, 3, 0, 0]].concat();
    let lines = five::fill([(1, 1, 0), (0, 0, 0), (8, 6, 255), (0, 0, 0)], &five::plain(0x00ff00));
    let made = five::made(&[
        five::first("one").look(1).text("two").look(2).text("three"),
        five::para("standing").standing(1),
    ]);
    let made = made
        .with(5, five::look(1000, 1, &[(46, &bits), (52, &color)]))
        .with(5, five::look(1000, 0, &[(21, &[5; 7]), (28, &[50; 7]), (46, &longs(&[1 << 16]))]))
        .with(4, lines)
        .with(6, tabs)
        .with(9, paras)
        .with(10, style);
    let document = whole(&made.file());
    let first = paragraph(&document.sections[0].blocks[0]);
    assert_eq!(first.style.map(|style| style.0), Some(0));
    assert_eq!(document.styles[0].name, "바탕");
    let [one, two, three] = &first.inlines[..] else { panic!("{first:?}") };
    assert_eq!(one.props, Default::default());
    assert_eq!((two.props.font.as_deref(), two.props.bold), (Some("Dotum"), Some(true)));
    assert_eq!((two.props.italic, two.props.underline), (Some(true), Some(Underline::Single)));
    assert_eq!((two.props.color, two.props.background), (Some(rgb(255, 0, 0)), Some(rgb(255, 255, 0))));
    assert!(two.props.strike.is_some());
    assert_eq!((three.props.size, three.props.spacing), (Some(fine(500)), Some(fine(25))));
    assert_eq!(three.props.position, Some(Position::Sub));

    // Lengths of paragraphs are in halves of the units that all else is in.
    let props = &paragraph(&document.sections[0].blocks[1]).props;
    assert_eq!((props.left, props.first_line), (Some(fine(1200)), Some(fine(-200))));
    assert_eq!((props.right, props.above, props.below), (Some(fine(500)), Some(fine(300)), Some(fine(400))));
    assert_eq!(props.alignment, Some(Alignment::Center));
    assert_eq!(props.line_spacing, Some(LineSpacing::Exactly(fine(1416))));
    assert_eq!((props.keep_with_next, props.keep_together), (Some(true), Some(true)));
    assert_eq!((props.widow_control, props.outline_level), (Some(true), Some(2)));
    let tab = &props.tabs.as_ref().unwrap()[0];
    assert_eq!((tab.position, tab.kind, tab.leader), (fine(3500), TabKind::Right, TabLeader::Dots));
    let borders = props.borders.as_ref().unwrap().sides;
    assert_eq!(borders.left.unwrap().kind, BorderKind::Single);
    assert_eq!(borders.top.map(|line| (line.kind, line.color)), Some((BorderKind::Double, rgb(255, 0, 0))));
    assert_eq!((borders.right, props.background), (None, Some(rgb(0, 255, 0))));
}

#[test]
fn numbers_of_version_5() {
    let standing = |head: i32, level: i32, list: u16| {
        five::paras(&[(0, &longs(&[head << 23 | level << 25])), (30, &words(&[list]))])
    };
    let levels = [(0, "^1."), (8, "(^2)"), (0, "^1-^3"), (5, "^n"), (0, ""), (0, ""), (0, "")];
    let bullet = [&[0; 8][..], &longs(&[-1]), &words(&[0x25e6]), &longs(&[0])].concat();
    let para = |text: &str, paras: u16| five::para(text).standing(paras);
    let made = five::made(&[
        five::first("a").standing(1),
        para("b", 3),
        para("c", 3),
        para("d", 2),
        para("e", 1),
        para("f", 2),
        para("g", 3),
        para("h", 4),
    ]);
    let made = made
        .with(7, five::numbers(&levels, 0, &[4, 1, 1, 1, 1, 1, 1]))
        .with(8, bullet)
        // The first as a heading, by the numbers that the section names.
        .with(9, standing(1, 0, 0))
        .with(9, standing(2, 1, 1))
        .with(9, standing(2, 2, 1))
        .with(9, standing(3, 0, 1));
    let (document, lost) = lossy(&made.file());
    assert_eq!(main_text(&document), ["4. a", "4-1 b", "4-2 c", "(가) d", "5. e", "(가) f", "5-1 g", "◦ h"]);
    // A document has no numbers in Korean letters.
    assert_eq!(lost, [(What::List, How::Approximated, 2)]);
    let items = document.sections[0].blocks.iter().map(|block| {
        paragraph(block)
            .label
            .as_ref()
            .and_then(|label| label.item)
            .map(|item| (item.list.0, item.level, item.start))
    });
    let items: Vec<_> = items.collect();
    assert_eq!((items[0], items[1], items[3]), (Some((0, 0, None)), Some((0, 2, None)), None));
    assert_eq!((items[4], items[6], items[7]), (Some((0, 0, None)), Some((0, 2, None)), Some((1, 0, None))));
    assert_eq!(paragraph(&document.sections[0].blocks[0]).props.outline_level, Some(1));
}

#[test]
fn pages_of_version_5() {
    let bands = |on: i32, text: &str| (longs(&[on]), five::list(vec![0; 8], &[five::para(text)]));
    let (even, even_list) = bands(1, "even");
    let (odd, odd_list) = bands(2, "odd");
    let numbers = [longs(&[2 | 5 << 8]), words(&[0, 0, 0, u16::from(b'-')])].concat();
    let page = [59528, 84188, 1000, 2000, 3000, 4000, 500, 600, 0, 1];
    let (data, mut inner) = five::pages(0, 3, &page);
    let shape = |kind: i32, again: i32| {
        five::record(58, [longs(&[kind | again << 10]), vec![0; 22]].concat(), Vec::new())
    };
    inner.extend([shape(1, 2), shape(3, 0)]);
    let columns = words(&[2 << 2 | 1 << 12, 800, 0, 1, 0, 0]);
    let first = five::Para { looks: vec![[0, 0]], ..Default::default() }
        .control(2, "secd", &data, inner)
        .control(16, "head", &even, even_list)
        .control(16, "head", &odd, odd_list)
        .control(21, "pgnp", &numbers, Vec::new())
        .text("one");
    let two = five::Para { breaks: 4, ..five::para("two") };
    let three = five::Para { breaks: 2, ..five::para("") }.control(2, "cold", &columns, Vec::new()).text("x");
    let four = five::Para { breaks: 8, ..five::para("four") };
    let mut made = five::made(&[first, two, three, four]);
    made.sections.push(vec![five::first("other").record()]);
    let document = whole(&made.file());
    let [first, second, third] = &document.sections[..] else { panic!("{}", document.sections.len()) };
    assert_eq!((first.page.width, first.page.height), (fine(84188), fine(59528)));
    let margins = first.page.margins;
    assert_eq!((margins.left, margins.right), (fine(1000), fine(2000)));
    assert_eq!((margins.top, margins.bottom), (fine(3500), fine(4600)));
    assert_eq!((first.first_page, first.page_numbers), (Some(3), NumberKind::UpperRoman));
    assert_eq!(texts(first.headers.even.as_ref().unwrap()), ["even"]);
    assert_eq!(texts(first.headers.other.as_ref().unwrap()), ["odd"]);
    assert_eq!(texts(first.footers.other.as_ref().unwrap()), ["- # -"]);
    assert_eq!(texts(&first.blocks), ["one", "two"]);
    assert_eq!(paragraph(&first.blocks[1]).props.page_break_before, Some(true));
    assert_eq!(
        (document.footnotes.kind, document.endnotes.kind),
        (NumberKind::Circled, NumberKind::LowerRoman)
    );
    assert_eq!(document.footnotes.again, docmeleon_text::NumbersAgain::Page);
    assert_eq!((second.columns.count, second.columns.gap, second.columns.line), (2, fine(800), true));
    assert_eq!(texts(&second.blocks), ["x", "[column]four"]);
    assert_eq!((third.start, third.columns.count), (SectionStart::Page, 1));
}

#[test]
fn notes_and_links_of_version_5() {
    let number = |kind: i32| [longs(&[kind]), words(&[1, 0, 0, u16::from(b')')])].concat();
    let note = |kind: i32, text: &str| {
        five::list(vec![0; 8], &[five::para("").control(18, "atno", &number(kind), Vec::new()).text(text)])
    };
    let command = [&longs(&[0])[..], &[0], &five::text("http\\://example.org/a;1;0;0;"), &[0; 4]].concat();
    let bookmark = five::record(71, [&[0; 8][..], &words(&[1]), &five::text("mark")].concat(), Vec::new());
    let para = five::first("a")
        .control(17, "fn  ", &longs(&[1, 0]), note(1, " foot"))
        .control(17, "en  ", &longs(&[1, 0]), note(2, " end"))
        .control(3, "%hlk", &command, Vec::new())
        .text("shown")
        .code(4, &[])
        .control(22, "bokm", &[], vec![bookmark])
        .text("z");
    let document = whole(&five::made(&[para]).file());
    assert_eq!(main_text(&document), ["a[note 0][note 1]<http://example.org/a|shown>[mark::mark]z"]);
    assert_eq!(texts(&document.notes[0].blocks), ["[number]) foot"]);
    assert_eq!(
        (document.notes[1].kind, texts(&document.notes[1].blocks)),
        (NoteKind::Endnote, vec!["[number]) end".to_owned()])
    );

    // A formula shows what it came to; a remark, an equation, and text that was taken out while changes were tracked.
    let script = [longs(&[0]), five::text("a over b")].concat();
    let equation = vec![five::record(72, script, Vec::new())];
    let mut para = five::first("")
        .control(3, "%fmu", &command, Vec::new())
        .text("12")
        .code(4, &[])
        .control(15, "tcmt", &[], Vec::new())
        .control(11, "eqed", &five::object(1, 0, [100, 100], ""), equation)
        .text("gone");
    let end = para.codes.len() as u32;
    para.marks = vec![[end - 4, end, 0x1100_0000], [0, 2, 0x0200_ffff]];
    let (document, lost) = lossy(&five::made(&[para]).file());
    assert_eq!(main_text(&document), ["12a over b"]);
    let expected = [
        (What::Comment, How::Dropped, 1),
        (What::Field, How::Approximated, 1),
        (What::Object, How::Approximated, 1),
        (What::Revision, How::Dropped, 1),
    ];
    assert_eq!(lost, expected);
}

#[test]
fn tables_of_version_5() {
    let cell = |place: [u16; 4], size: [i32; 2], flags: i32, text: &str| {
        five::list(five::cell(place, size, flags, 1), &[five::para(text)])
    };
    let heading = 1 << 18;
    let cells = vec![
        cell([0, 0, 2, 1], [6000, 500], heading | 1 << 5 | 1 << 16, "head"),
        cell([0, 1, 1, 2], [2000, 1000], 0, "tall"),
        cell([1, 1, 1, 1], [4000, 500], 0, "b"),
        cell([1, 2, 1, 1], [4000, 500], 0, "c"),
    ];
    let caption = five::list([longs(&[1, 0, 3]), vec![0; 10]].concat(), &[five::para("below")]);
    let mut inner = caption;
    inner.extend(five::table(4, 3, 2, cells));
    let object = five::object(2 << 8 | 1 << 10, 0, [6000, 1500], "");
    let made = five::made(&[five::first("x").control(11, "tbl ", &object, inner).text("y")]);
    let made = made.with(4, five::fill([(1, 1, 0); 4], &five::plain(0x808080)));
    let document = whole(&made.file());
    assert_eq!(main_text(&document), ["x", "[head||tall|b|||c]", "below", "y"]);
    let table = table(&document.sections[0].blocks[1]);
    assert_eq!(table.rows.iter().map(|row| row.heading).collect::<Vec<_>>(), [true, false, false]);
    // The first row has margins of its own.
    let padding = [table.rows[0].padding, table.rows[1].padding].map(|sides| (sides.left, sides.bottom));
    assert_eq!(padding, [(fine(10), fine(40)), (fine(141), fine(0))]);
    assert_eq!(table.rows[0].alignment, Alignment::Center);
    let head = &table.rows[0].cells[0];
    assert_eq!((head.width, head.align, head.fill), (fine(6000), VerticalAlign::Middle, rgb(128, 128, 128)));
    assert!(head.borders.left.is_some());
    let joins: Vec<_> = table.rows.iter().map(|row| row.cells[0].join).collect();
    assert_eq!(joins, [CellJoin::None, CellJoin::First, CellJoin::WithAbove]);
}

#[test]
fn pictures_and_shapes_of_version_5() {
    let object = five::object(1, 0, [1500, 1000], "a view");
    let pic = |shown: [i32; 4], number: u16| {
        vec![five::shape("$pic", true, [1500, 1000], &[], vec![five::picture(shown, number)])]
    };
    let item = [words(&[1, 1]), five::text("gif")].concat();
    let raw = [words(&[1 | 2 << 4, 2]), five::text("gif")].concat();
    // The first is all of it; of the second a third is cut off at the left.
    let para = five::first("").control(11, "gso ", &object, pic([0, 0, 750, 300], 1)).control(
        11,
        "gso ",
        &object,
        pic([250, 0, 750, 300], 2),
    );
    let mut made = five::made(&[para]).with(2, item).with(2, raw);
    made.is_packed = true;
    made.streams.push(("BinData/BIN0001.gif", made::pack(&gif(10, 4))));
    made.streams.push(("BinData/BIN0002.gif", gif(10, 4)));
    let document = whole(&made.file());
    assert_eq!(main_text(&document), ["[picture 0][picture 1]"]);
    let placed = paragraph(&document.sections[0].blocks[0]).inlines.iter().map(|inline| match &inline.kind {
        InlineKind::Picture(placed) => placed.clone(),
        other => panic!("{other:?}"),
    });
    let placed: Vec<_> = placed.collect();
    assert_eq!((placed[0].width, placed[0].height), (Some(fine(1500)), Some(fine(1000))));
    assert_eq!((placed[0].crop, placed[0].description.as_deref()), (Default::default(), Some("a view")));
    assert_eq!((placed[1].crop.left, placed[1].crop.right), (fine(750), fine(0)));

    // A box with text and a line around it, a line, and two boxes that belong together.
    let line = |kind: i32| [longs(&[0, 33, kind]), vec![0], five::plain(0x00ffff), vec![0; 4]].concat();
    let text = |text: &str| five::list([longs(&[1, 0]), words(&[283; 4])].concat(), &[five::para(text)]);
    let boxed = |is_outer: bool, kind: i32, of: &str| {
        five::shape("$rec", is_outer, [3000, 800], &line(kind), text(of))
    };
    let both = vec![boxed(false, 1, "one"), boxed(false, 1, "two")];
    let object = five::object(1, 0, [3000, 800], "");
    let para = five::first("a")
        .control(11, "gso ", &object, vec![boxed(true, 1, "box")])
        .control(11, "gso ", &object, vec![five::shape("$lin", true, [9, 0], &line(1), Vec::new())])
        .control(11, "gso ", &object, vec![five::shape("$con", true, [9, 9], &[], both)]);
    let (document, lost) = lossy(&five::made(&[para]).file());
    assert_eq!(main_text(&document), ["a", "[box]", "[one]", "[two]"]);
    let cell = &table(&document.sections[0].blocks[1]).rows[0].cells[0];
    assert_eq!((cell.width, cell.fill), (fine(3000), rgb(255, 255, 0)));
    assert_eq!(lost, [(What::Object, How::Approximated, 4), (What::Object, How::Dropped, 1)]);
}

#[test]
fn a_section_that_was_cut_off() {
    let made = five::made(&[five::first("one"), five::para("two")]);
    let section = five::stream(&made.sections[0]);
    let mut file = made.file();
    let at = file.windows(section.len()).position(|part| part == section).unwrap();
    // The last record says that it is longer than it is.
    file[at + section.len() - 9] = 0x7f;
    let (document, lost) = lossy(&file);
    assert_eq!(main_text(&document), ["one", "two"]);
    assert_eq!(lost, [(What::Damage, How::Dropped, 1)]);
}
