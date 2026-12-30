//! What is read of files that are made here.

use docmeleon_chiwriter::{File, is_chiwriter, open};
use docmeleon_core::{Error, Length, Limits, Losses, What};
use docmeleon_text::{
    Alignment, Block, BorderKind, CharProps, Document, FieldKind, InlineKind, LineSpacing, Lines, Paragraph,
    Position, TabKind, TabLeader, Table,
};

mod made;

use made::{band, grid, main, new, old};

const FONTS: [(char, &str); 7] = [
    ('1', "STANDARD"),
    ('3', "ITALIC"),
    ('7', "GREEK"),
    ('8', "LINEDRAW"),
    ('9', "MATHI"),
    ('0', "MATHII"),
    ('!', "SMALL"),
];

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which nothing may be lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// The document of a file with something that only looks alike.
fn drawn(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    let whats: Vec<What> = losses.iter().map(|loss| loss.what).collect();
    assert_eq!(whats, [What::Object]);
    document
}

fn columns(count: i64) -> Length {
    Length::points(72).scaled(count, 10)
}

fn of(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

fn table(block: &Block) -> &Table {
    match block {
        Block::Table(table) => table,
        Block::Paragraph(_) => panic!("a paragraph"),
    }
}

fn body(document: &Document) -> &[Block] {
    &document.sections[0].blocks
}

/// The text of a paragraph, with marks for how it looks and for what is no text.
fn text(paragraph: &Paragraph) -> String {
    let one = |props: &CharProps, kind: &InlineKind| match kind {
        InlineKind::Text(text) => match (props.position, props.italic) {
            (Some(Position::Super), _) => format!("^{{{text}}}"),
            (Some(Position::Sub), _) => format!("_{{{text}}}"),
            (_, Some(true)) => format!("<{text}>"),
            _ => text.clone(),
        },
        InlineKind::Tab => "|".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Note(id) => format!("[{}]", id.0),
        InlineKind::NoteNumber => "[]".into(),
        InlineKind::Field(field) if field.kind == FieldKind::PageNumber => "#".into(),
        _ => "?".into(),
    };
    paragraph.inlines.iter().map(|inline| one(&inline.props, &inline.kind)).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    blocks.iter().map(|block| text(of(block))).collect()
}

#[test]
fn what_it_is() {
    for file in [old(&[], &[], &["Text\\,"]), new(&[&main(&["(PAR (T Text))"])])] {
        assert!(is_chiwriter(&file));
        assert_eq!(File::parse(&file).unwrap().to_bytes(), file);
        assert_eq!(texts(body(&whole(&file))), ["Text"]);
    }
    for other in [&b""[..], b"\\1", b"{\\rtf1", b"(CHIWRI", b"\\1cx"] {
        assert!(!is_chiwriter(other));
        assert!(matches!(File::parse(other), Err(Error::NotThisFormat)));
    }
}

#[test]
fn lines_of_a_paragraph() {
    // Lines of 21 columns, filled by the program; the hyphen at the end of the first one is its own.
    let file = old(
        &FONTS,
        &[("LM", 10), ("RM", 20), ("PL", 132), ("PS", 5)],
        &[
            "\\ \\ \\[This is \\ a para-\\A",
            "graph \\ of \\ \\3three\\1 li- ",
            "nes, and more \\ words",
            "than one.\\,",
            "",
            "Short",
            "lines stay.\\,",
        ],
    );
    let document = whole(&file);
    let blocks = body(&document);
    assert_eq!(
        texts(blocks),
        ["This is a paragraph of <three> li-nes, and more words than one.", "Short/lines stay."]
    );
    let props = &of(&blocks[0]).props;
    assert_eq!((props.alignment, props.first_line), (Some(Alignment::Justify), Some(columns(3))));
    let page = &document.sections[0].page;
    assert_eq!((page.margins.left, document.sections[0].first_page), (columns(10), Some(5)));
    assert_eq!(
        (page.width - page.margins.left - page.margins.right, page.height),
        (columns(21), Length::points(792))
    );
    let props = &document.default_chars;
    assert_eq!((props.font.as_deref(), props.size), (Some("Courier New"), Some(Length::points(12))));
}

#[test]
fn places_in_a_line() {
    let file = old(
        &FONTS,
        &[],
        &[
            "\\^\\ \\ \\ Middle\\ \\ \\ \\^\\,",
            &format!("\\^{}Right\\,", "\\ ".repeat(61)),
            "\\.\\.\\.\\.\\[one\\.\\.\\.\\.2.5\\].\\.\\.three\\]e\\,",
            "a\\ \\ \\ b\\,",
        ],
    );
    let document = whole(&file);
    let blocks = body(&document);
    assert_eq!(texts(blocks), ["Middle", "Right", "one|2.5|three", "a   b"]);
    assert_eq!(of(&blocks[0]).props.alignment, Some(Alignment::Center));
    assert_eq!(of(&blocks[1]).props.alignment, Some(Alignment::Right));
    let props = &of(&blocks[2]).props;
    let stops = props.tabs.as_ref().unwrap().iter().map(|stop| (stop.position, stop.kind, stop.leader));
    assert_eq!(props.left, Some(columns(5)));
    let places =
        [(columns(13), TabKind::Decimal, TabLeader::Dots), (columns(22), TabKind::Right, TabLeader::Dots)];
    assert_eq!(stops.collect::<Vec<_>>(), places);
}

#[test]
fn signs_above_and_below() {
    let file = old(
        &FONTS,
        &[],
        &[
            "\\+ \\!2",
            "\\1x   and \\7a\\1.\\,",
            "\\-  \\!i",
            "\\+\\1^",
            "H and \\8p\\,",
            "\\+\\1     x",
            "y = \\8---\\1.\\ \\ \\[(1)\\,",
            "\\-     2",
        ],
    );
    let (document, losses) = read(&file);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Object]);
    let blocks = body(&document);
    assert_eq!(texts(blocks), ["x_{i}^{2} and α.", "H\u{302} and ╷", "     x/y = ───.   (1)/     2"]);
    let first = of(&blocks[0]);
    assert!(first.inlines.iter().all(|inline| inline.props.size.is_none()));
}

#[test]
fn halves_of_signs() {
    let file = old(&FONTS, &[], &["\\+\\8p  p", "p\\1ab\\8p\\,", "\\+\\0&i", "\\1  dx\\,", "\\-\\07j"]);
    let document = whole(&file);
    let blocks = body(&document);
    assert_eq!(text(of(&blocks[0])), "│ab│");
    assert_eq!(text(of(&blocks[1])), "(∫dx");
}

#[test]
fn letters_of_others() {
    let mut file = old(&[('1', "STANDARD"), ('2', "RUSS")], &[], &["\\2Vjltkm\\1 K\\,"]);
    let document = whole(&file);
    assert_eq!(texts(body(&document)), ["Модель K"]);
    // `Verze` is what the Czech ones say, and those have letters of their own.
    file = b"\\1cw  Verze 3.00\r\n\xa9\xa1dk\x98 \\6C\\1 \\8u-y\\,\r\n".to_vec();
    assert_eq!(texts(body(&whole(&file))), ["řídký © ┌─╖"]);
    let (document, losses) = read(&old(&[('1', "STANDARD"), ('2', "KLINGON")], &[], &["a\\2b\\,"]));
    assert_eq!(texts(body(&document)), ["ab"]);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Font]);
}

#[test]
fn headers_and_notes() {
    let file = old(
        &FONTS,
        &[],
        &[
            "\\HD",
            "\\+",
            "\\^- \\@ -\\^\\,",
            "\\=",
            "\\FE",
            "Even\\,",
            "\\=",
            "\\F1",
            "First\\,",
            "\\=",
            "\\S",
            "---\\,",
            "\\=",
            "\\Na",
            "\\Fa One.\\,",
            "\\=",
            "\\Nb",
            "\\Fb Two.\\,",
            "\\=",
            "A\\Fa and b\\Fb.\\,",
        ],
    );
    let document = whole(&file);
    let section = &document.sections[0];
    assert_eq!(texts(section.headers.other.as_ref().unwrap()), ["- # -"]);
    assert_eq!(texts(section.footers.even.as_ref().unwrap()), ["Even"]);
    assert_eq!(texts(section.footers.first.as_ref().unwrap()), ["First"]);
    assert!(document.even_pages_differ && section.first_page_differs);
    assert_eq!(texts(&section.blocks), ["A[0] and b[1]."]);
    let notes: Vec<Vec<String>> = document.notes.iter().map(|note| texts(&note.blocks)).collect();
    assert_eq!(notes, [["[] One."], ["[] Two."]]);
}

#[test]
fn pages_that_end_early() {
    let mut lines = vec!["a\\,"; 40];
    lines.extend(["\\/", "b\\,", "\\/", "c\\,"]);
    let document = whole(&old(&FONTS, &[], &lines));
    let starts: Vec<usize> = (0..body(&document).len())
        .filter(|&at| of(&body(&document)[at]).props.page_break_before == Some(true))
        .collect();
    assert!(starts.len() <= 1, "{starts:?}");
}

#[test]
fn paragraphs_of_version_4() {
    let styles = "(STYLESHEET (STYLE (NAME Q)(LNAME Quote)(PAR (LFT 0.50 in)(ALIGN F)(SPACE 5))))";
    let text = main(&[
        "(PAR (STYLE Q)(INDENT 0.25 in)(T One (E L)\r\ntwo \\(three\\) (F 3)four(F 1) wo\\h(S 0)rds, spl\\H(E L)\r\nit.(E L)))",
        "(PAR (ALIGN C)(SPACE 7)(T x (S 2)2 y (S -2)i (S 2)2(E L)))",
        "(PAR (ALIGN R)(T Page(E H)))",
        "(PAR (T Next(N (BLOCK (NPARS 1)(PAR (T (F 0)x(F 1) Note.)))).))",
    ]);
    let document = whole(&new(&[styles, &text]));
    let blocks = body(&document);
    assert_eq!(document.styles[0].name, "Quote");
    assert_eq!(document.info.author.as_deref(), Some("Someone"));
    let props = &of(&blocks[0]).props;
    assert_eq!((props.left, props.first_line), (None, Some(Length::points(18))));
    assert_eq!(of(&blocks[1]).props.line_spacing, Some(LineSpacing::Multiple(Lines::new(2, 1))));
    assert_eq!(of(&blocks[3]).props.page_break_before, Some(true));
    let texts = texts(blocks);
    assert_eq!(texts[0], "One two (three) <four> words, split.");
    assert_eq!(texts[2], "Page");
}

#[test]
fn formulas() {
    let one = |grid: String| {
        let document = drawn(&new(&[&main(&[&format!("(PAR (T a {grid} b(E L)))")])]));
        texts(body(&document)).remove(0)
    };
    let brackets = band("Leftparen", "V 0", 0, 1) + &band("Rightparen", "V 2", 0, 1);
    let sides = [(1, 'L'), (3, 'C'), (1, 'L')];
    let bar = |name: &str| band(name, "H 1", 0, 0);
    assert_eq!(one(grid("Fraction", 3, &[(3, 'C')], &bar("HNormalF"), &["x+1", "\\c", "2"])), "a (x+1)/2 b");
    let root = band("Vrootbar", "V 0", 0, 1) + &band("Hrootbar", "H 0", 1, 1);
    assert_eq!(
        one(grid("Root", 2, &[(1, 'L'), (3, 'L')], &root, &["\\c", "\\c", "\\c", "x+y"])),
        "a √(x+y) b"
    );
    let cells = ["\\c", "n", "\\c", "\\c", "k", "\\c"];
    assert_eq!(one(grid("Binomial", 2, &sides, &brackets, &cells)), "a (n¦k) b");
    assert_eq!(one(grid("Matrix", 2, &sides, &brackets, &cells)), "a (n; k) b");
    let sum = band("Sum", "V 0", 1, 1);
    assert_eq!(one(grid("Sum", 3, &[(3, 'C')], &sum, &["n", "\\c", "i=1"])), "a ∑_(i=1)^n b");
    assert_eq!(
        one(grid("Overbar", 2, &[(1, 'C')], &band("HNormalF", "H 0", 0, 0), &["\\c", "x"])),
        "a x\u{305} b"
    );
    let brace = band("Top{", "H 1", 0, 0);
    assert_eq!(one(grid("Over{", 3, &[(3, 'C')], &brace, &["k", "\\c", "xyz"])), "a xyz^k b");
}

#[test]
fn tables() {
    // The first row, a line below it, and a cell of both columns; with an upright line between them.
    let bands = band("HNormalF", "H 1", 0, 2) + &band("VDoubleF", "V 1", 0, 0);
    let said = grid(
        "Table",
        3,
        &[(4, 'R'), (1, 'L'), (10, 'L')],
        &bands,
        &["1", "\\c", "one", "\\c", "\\c", "\\c", "(MCELL C 3)all", "\\c", "\\c"],
    );
    let tab = grid("tab", 1, &[(5, 'L'), (7, 'C')], "", &["(F 3)a", "b"]);
    let file = new(&[&main(&[
        &format!("(PAR (T {said}(E L)))"),
        "(PAR (T Between))",
        &format!("(PAR (ALIGN T)(T {tab}(E L)\r\n{tab}(E L)))"),
    ])]);
    let document = whole(&file);
    let blocks = body(&document);
    let first = table(&blocks[0]);
    let cells: Vec<Vec<String>> = first
        .rows
        .iter()
        .map(|row| row.cells.iter().map(|cell| texts(&cell.blocks).concat()).collect())
        .collect();
    assert_eq!(cells, [vec!["1", "one"], vec!["all"]]);
    let cell = &first.rows[0].cells[0];
    assert_eq!(of(&cell.blocks[0]).props.alignment, Some(Alignment::Right));
    assert_eq!(cell.borders.right.unwrap().kind, BorderKind::Double);
    assert!(cell.borders.bottom.is_some() && cell.borders.top.is_none());
    let second = table(&blocks[2]);
    assert_eq!(second.rows.len(), 2);
    assert_eq!(second.rows[0].cells[1].width, columns(8));
}

#[test]
fn what_is_lost() {
    let file = new(&[
        "(HEADER 3 (BLOCK (NPARS 1)(PAR (T Third page))))",
        &main(&["(PAR (T a(I (BLOCK (NPARS 1)(PAR (T index)))) b(XYZ 1)))"]),
        "(OTHER 1)",
    ]);
    let (document, losses) = read(&file);
    assert_eq!(texts(body(&document)), ["a b"]);
    let whats: Vec<What> = losses.iter().map(|loss| loss.what).collect();
    for what in [What::Header, What::Field, What::Unknown] {
        assert!(whats.contains(&what), "{whats:?}");
    }
    // The end of the file is gone.
    let file = new(&[&main(&["(PAR (T One))", "(PAR (T Two))"])]);
    let end = file.windows(3).position(|part| part == b"Two").unwrap() + 2;
    let (document, losses) = read(&file[..end]);
    assert_eq!(texts(body(&document)), ["One", "Tw"]);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Damage]);
}
