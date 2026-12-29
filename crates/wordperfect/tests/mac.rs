//! Small files of WordPerfect for the Macintosh, put together byte by byte.

mod mac_made;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_text::*;
use docmeleon_wordperfect::mac::{File, is_wordperfect, open};

use mac_made::*;

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// Reads a text of which nothing is lost.
fn whole(text: &[u8]) -> Document {
    let (document, losses) = read(&file(text));
    assert!(losses.is_empty(), "{losses:?}");
    document
}

/// Reads a text, and says what is lost.
fn with_losses(text: &[u8]) -> (Document, Vec<(What, How)>) {
    let (document, losses) = read(&file(text));
    (document, losses.iter().map(|loss| (loss.what, loss.how)).collect())
}

fn blocks(document: &Document) -> &[Block] {
    assert_eq!(document.sections.len(), 1);
    &document.sections[0].blocks
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    fn of(block: &Block) -> &Paragraph {
        let Block::Paragraph(paragraph) = block else { panic!("{block:?}") };
        paragraph
    }
    blocks.iter().map(of).collect()
}

/// The text, with a mark for what is no letter, and the looks before it between brackets.
fn text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for Inline { kind, props, .. } in inlines {
        let shown = match kind {
            InlineKind::Text(text) => text.clone(),
            InlineKind::Tab => "→".to_owned(),
            InlineKind::NoteNumber => "#".to_owned(),
            InlineKind::Note(id) => format!("[{}]", id.0),
            InlineKind::Field(Field { kind, result }) => format!("{{{kind:?} {}}}", text(result)),
            InlineKind::Break(kind) => format!("<{kind:?}>"),
            InlineKind::Bookmark(Bookmark::Start(name)) => format!("<{name}>"),
            InlineKind::Bookmark(Bookmark::End(name)) => format!("</{name}>"),
            InlineKind::Picture(placed) => format!("<picture {}>", placed.picture.0),
            other => panic!("{other:?}"),
        };
        let mut looks = String::new();
        looks += if props.bold == Some(true) { "b" } else { "" };
        looks += if props.italic == Some(true) { "i" } else { "" };
        looks += match props.underline {
            Some(Underline::Single) => "u",
            Some(Underline::Double) => "U",
            _ => "",
        };
        looks += match props.position {
            Some(Position::Super) if !matches!(kind, InlineKind::Note(_) | InlineKind::NoteNumber) => "^",
            Some(Position::Sub) => "_",
            _ => "",
        };
        out += &if looks.is_empty() { shown } else { format!("({looks} {shown})") };
    }
    out
}

/// The texts of paragraphs.
fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).iter().map(|p| text(&p.inlines)).collect()
}

fn points(n: i32) -> Option<Length> {
    Some(Length::points(n.into()))
}

#[test]
fn what_a_file_is() {
    let data = file(b"Hello");
    assert!(is_wordperfect(&data));
    assert_eq!(File::parse(&data).unwrap().to_bytes(), data);
    let error = |data: &[u8]| File::parse(data).map(|_| ()).unwrap_err();
    assert_eq!(error(b""), Error::NotThisFormat);
    // One for the PC, a version that is not there, and a password.
    for (at, value, expected) in
        [(9, 0x0a, Error::NotThisFormat), (10, 5, Error::NotThisFormat), (12, 1, Error::Protected)]
    {
        let mut other = data.clone();
        other[at] = value;
        assert_eq!(error(&other), expected);
    }
    // The text would start after the end.
    let (document, losses) = read(&data[..12]);
    assert_eq!(texts(blocks(&document)), [""]);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Damage]);
}

#[test]
fn resources() {
    let data = file_with(&[(b"PtPt", 1, b"one"), (b"PtPt", 7, b""), (b"WBOX", 1, b"three")], b"Text");
    let file = File::parse(&data).unwrap();
    let parts = file.parts(&Limits::default()).unwrap();
    assert_eq!(parts.text, b"Text");
    assert_eq!(parts.resource(b"PtPt", 1), Some(&b"one"[..]));
    assert_eq!(parts.resource(b"PtPt", 7), Some(&b""[..]));
    assert_eq!(parts.resource(b"WBOX", 1), Some(&b"three"[..]));
    assert_eq!(parts.resource(b"WBOX", 7), None);
}

#[test]
fn the_paper() {
    let mut record = [0; 120];
    for (i, edge) in [-18i16, -18, 824, 577].into_iter().enumerate() {
        record[16 + 2 * i..][..2].copy_from_slice(&edge.to_be_bytes());
    }
    let (document, _) = read(&file_with(&[(b"PtPt", 1, &record)], b"A"));
    let page = &document.sections[0].page;
    assert_eq!(page.width.in_units(Unit::POINT), 595);
    assert_eq!(page.height.in_units(Unit::POINT), 842);
}

#[test]
fn letters() {
    let text = [
        b"Plain ".to_vec(),
        on(0),
        b"bold ".to_vec(),
        on(1),
        b"both".to_vec(),
        off(0),
        off(1),
        on(2),
        b"line".to_vec(),
        off(2),
        on(12),
        b"two".to_vec(),
        off(12),
        on(11),
        b"up".to_vec(),
        off(11),
        // An e with an accent, as the Macintosh has it and as WordPerfect does, and one without a number of WordPerfect's.
        sign(0x8e, 1, 41),
        sign(0x8e, 0xff, 0xff),
        // The bullet of the Macintosh is meant, and a Greek letter that it does not have in this font.
        sign(0xa5, 4, 0),
        sign(0, 8, 1),
        b"\xa0\x97\x96".to_vec(),
    ]
    .concat();
    let document = whole(&text);
    assert_eq!(texts(blocks(&document)), ["Plain (b bold )(bi both)(u line)(U two)(^ up)éé•α\u{a0}\u{ad}-"]);
}

#[test]
fn fonts() {
    let text = [
        b"Most of the text ".to_vec(),
        font(22, "Courier"),
        size(18),
        color([0xffff, 0, 0]),
        b"a".to_vec(),
        font(23, "Symbol"),
        b"a b".to_vec(),
        // One that only has a number.
        font(20, ""),
        size(12),
        color([0; 3]),
        b"c".to_vec(),
    ]
    .concat();
    let document = whole(&text);
    let all = &paragraphs(blocks(&document))[0].inlines;
    let look = |inline: &Inline| document.chars_at(&inline.props, inline.style, None);
    let looks: Vec<_> = all.iter().map(|inline| (look(inline).font.unwrap(), look(inline).size)).collect();
    let expected =
        [("Geneva", 12), ("Courier", 18), ("Symbol", 18), ("Times", 12)].map(|(n, s)| (n.into(), points(s)));
    assert_eq!(looks, expected);
    let red = Rgb { red: 0xffff, green: 0, blue: 0 };
    assert_eq!(look(&all[1]).color, Some(Color::Rgb(red)));
    assert_eq!(look(&all[3]).color, Some(Color::Auto));
    assert_eq!(self::text(&all[2..3]), "\u{f061} \u{f062}");
}

#[test]
fn lines_and_paragraphs() {
    let text = [
        b"One line,".to_vec(),
        end(0),
        b"a hard".to_vec(),
        end(12),
        b"hyphen, a sof".to_vec(),
        end(16),
        b"t one, and an o".to_vec(),
        end(14),
        b"ther.".to_vec(),
        end(2),
        group(0xd0, 6, &[0, 1]),
        b"Middle".to_vec(),
        end(2),
        group(0xd0, 6, &[1, 3]),
        group(0xd0, 1, &longs(&[72, 72, 90, 108])),
        group(0xd0, 12, &longs(&[0, 18])),
        // One and a half lines, and room before and after.
        group(0xd0, 2, &[0, 1, 0, 0, 0, 1, 0x80, 0]),
        group(0xd0, 9, &[&[0; 9][..], &[1], &longs(&[6, 12])].concat()),
        b"Wide".to_vec(),
        end(10),
        b"Last".to_vec(),
    ]
    .concat();
    let document = whole(&text);
    let blocks = blocks(&document);
    assert_eq!(
        texts(blocks),
        ["One line, a hard-hyphen, a soft one, and an o\u{ad}ther.", "Middle", "Wide", "Last"]
    );
    let props: Vec<_> = paragraphs(blocks).iter().map(|p| document.paras_at(&p.props, p.style)).collect();
    assert_eq!(props[1].alignment, Some(Alignment::Center));
    let wide = &props[2];
    assert_eq!(wide, &props[3]);
    assert_eq!(wide.alignment, Some(Alignment::Justify));
    assert_eq!([wide.left, wide.right, wide.first_line], [points(18), points(36), points(18)]);
    assert_eq!([wide.above, wide.below], [points(6), points(12)]);
    assert_eq!(wide.line_spacing, Some(LineSpacing::Multiple(Lines::new(3, 2))));
}

/// A file keeps text that was taken out, so that this can be undone.
#[test]
fn text_that_was_taken_out() {
    let text = [
        change(0, 1),
        b"gone ".to_vec(),
        change(2, 2),
        change(1, 1),
        b"new ".to_vec(),
        change(3, 2),
        // Two pieces that went at the same time, and one that never ends.
        b"stays ".to_vec(),
        change(0, 3),
        end(2),
        change(1, 3),
        b"and ".to_vec(),
        change(0, 3),
        b"this too".to_vec(),
        change(1, 3),
        change(0, 4),
        b"this".to_vec(),
    ]
    .concat();
    assert_eq!(texts(blocks(&whole(&text))), ["new stays and this"]);
}

#[test]
fn tabs() {
    let stops = [
        &[0, 0xff][..],
        // Relative to nothing: from the edge of the paper.
        &[0, 0],
        &longs(&[108]),
        &[0x12],
        &longs(&[360]),
        &[0xff],
    ]
    .concat();
    let text = [
        group(0xd0, 4, &stops),
        tab(0, 36),
        b"a".to_vec(),
        tab(0x12, 200),
        b"9".to_vec(),
        end(2),
        // To the right, and in the middle as a whole.
        b"Left".to_vec(),
        tab2(2, 0, 300),
        b"right".to_vec(),
        end(2),
        tab2(1, 0, 200),
        b"Middle".to_vec(),
    ]
    .concat();
    let document = whole(&text);
    let blocks = blocks(&document);
    assert_eq!(texts(blocks), ["→a→9", "Left→right", "Middle"]);
    let props: Vec<_> = paragraphs(blocks).iter().map(|p| document.paras_at(&p.props, p.style)).collect();
    let stop = |place, kind, leader| TabStop { position: Length::points(place), kind, leader };
    let expected = [stop(36, TabKind::Left, TabLeader::None), stop(288, TabKind::Right, TabLeader::Dots)];
    assert_eq!(props[0].tabs.as_deref(), Some(&expected[..]));
    assert_eq!(props[1].tabs.as_deref(), Some(&[stop(468, TabKind::Right, TabLeader::None)][..]));
    assert_eq!(props[2].alignment, Some(Alignment::Center));
}

#[test]
fn indents() {
    let text = [
        b"1.".to_vec(),
        indent(0, 36),
        b"Hangs over more than one line, as an item of a list does that has much to say about something, and more."
            .to_vec(),
        end(2),
        indent(1, 36),
        b"Both".to_vec(),
        end(2),
        // Starts a line one stop back.
        indent(0, 72),
        tab2(3, 0, -36),
        b"Back".to_vec(),
    ]
    .concat();
    let document = whole(&text);
    let blocks = blocks(&document);
    let props: Vec<_> = paragraphs(blocks).iter().map(|p| document.paras_at(&p.props, p.style)).collect();
    let sides = |i: usize| [props[i].left, props[i].first_line, props[i].right];
    assert_eq!(sides(0), [points(36), points(-36), points(0)]);
    assert_eq!(sides(1), [points(36), points(0), points(36)]);
    assert_eq!(sides(2), [points(72), points(-36), points(0)]);
    assert!(texts(blocks)[0].starts_with("1.→Hangs"));
}

/// A line of a table of contents: what is indented is a link.
#[test]
fn links_and_bookmarks() {
    let link = |name: &[u8], address: &[u8], text: &[u8]| {
        let name = [&[0; 5][..], &[name.len() as u8], name, address, &[0]].concat();
        [&group(0xd9, 3, &name)[..], text, &[0x91]].concat()
    };
    let text = [
        link(b"Two", b"", &[&indent(0, 72)[..], &tab2(3, 0, -36), b"there"].concat()),
        end(2),
        link(b"", b"http://example.com/", b"there"),
        end(2),
        group(0xd9, 2, b"\0\0\0\0\0\0\x03Two"),
        group(0xd0, 6, &[0, 1]),
        b"Here".to_vec(),
        vec![0x90],
    ]
    .concat();
    let document = whole(&text);
    let blocks = blocks(&document);
    assert_eq!(
        texts(blocks),
        [
            "{Link(\"#Two\") there}".to_owned(),
            "{Link(\"http://example.com/\") there}".to_owned(),
            "<Two>Here</Two>".to_owned(),
        ]
    );
    // What comes after a bookmark at its start holds for the whole paragraph.
    assert_eq!(paragraphs(blocks)[2].props.alignment, Some(Alignment::Center));
}

#[test]
fn notes() {
    let note = |which, before: usize, text: &[u8]| {
        group(0xd6, which, &[&vec![7; before][..], &end(19), &group(0xd8, 7, b""), text].concat())
    };
    let text = [
        // From 5 on, and with signs that start again on each page.
        group(0xd3, 12, &[0, 1, 0, 5]),
        b"A".to_vec(),
        note(0, 3, b" foot"),
        b"b".to_vec(),
        note(1, 20, &[&b" end"[..], &end(2), b"more"].concat()),
    ]
    .concat();
    let document = whole(&text);
    assert_eq!(texts(blocks(&document)), ["A[0]b[1]"]);
    let [foot, last] = &document.notes[..] else { panic!("{:?}", document.notes) };
    assert_eq!((foot.kind, last.kind), (NoteKind::Footnote, NoteKind::Endnote));
    assert_eq!(texts(&foot.blocks), ["# foot"]);
    assert_eq!(texts(&last.blocks), ["# end", "more"]);
    assert_eq!(document.footnotes.start, 5);
}

#[test]
fn headers() {
    let band = |which, pages, text: &[u8]| {
        let record = |pages: u8, text: &[u8]| {
            [&[pages][..], &longs(&[24]), &(text.len() as u16).to_be_bytes(), text].concat()
        };
        group(0xd5, which, &[&[0; 9][..], &record(3, b"old"), &record(pages, text)].concat())
    };
    let text = [band(0, 2, b"odd"), band(1, 1, b"even"), band(2, 3, &group(0xd8, 6, b"")), b"Text".to_vec()]
        .concat();
    let document = whole(&text);
    let Section { headers, footers, .. } = &document.sections[0];
    let of = |band: &Option<Vec<Block>>| band.as_deref().map(texts);
    assert_eq!(of(&headers.other), Some(vec!["odd".to_owned()]));
    assert_eq!(of(&headers.even), Some(vec!["even".to_owned()]));
    let number = Some(vec!["{PageNumber }".to_owned()]);
    assert_eq!(of(&footers.other), number);
    assert_eq!(of(&footers.even), number);
}

#[test]
fn numbers() {
    let number = |level, shape| [group(0xd8, 1, &[level, shape, 0]), tab(0, 18)].concat();
    let text = [
        number(0, 0x14),
        b"One".to_vec(),
        end(2),
        number(1, 0x23),
        b"One a".to_vec(),
        end(2),
        number(1, 0x23),
        b"One b".to_vec(),
        end(2),
        number(0, 0x14),
        b"Two".to_vec(),
    ]
    .concat();
    let document = whole(&text);
    let blocks = paragraphs(blocks(&document));
    let labels: Vec<_> =
        blocks.iter().map(|p| self::text(&p.label.as_ref().expect("a label").inlines)).collect();
    assert_eq!(labels, ["1.→", "a)→", "b)→", "2.→"]);
}

#[test]
fn styles() {
    let style = |number: u8, name: &str, codes: &[u8], text: &[u8]| {
        let head = [&[0, 0, 0, 0, 0, number, name.len() as u8][..], name.as_bytes()].concat();
        [&group(0xdb, 1, &head)[..], codes, &group(0xdb, 0, b""), text, &group(0xdb, 2, b""), &off(0)]
            .concat()
    };
    let text = [
        b"Plain and long. ".to_vec(),
        style(3, "Strong", &on(0), b"bold"),
        b" and ".to_vec(),
        style(3, "Strong", &on(0), b"again"),
        style(4, "{WP}Note", b"", b" own"),
    ]
    .concat();
    let document = whole(&text);
    let all = &paragraphs(blocks(&document))[0].inlines;
    let named: Vec<_> = all.iter().map(|inline| inline.style.map(|id| document.style(id).unwrap())).collect();
    let names: Vec<_> = named.iter().map(|style| style.map(|style| style.name.as_str())).collect();
    assert_eq!(names, [None, Some("Strong"), None, Some("Strong"), None]);
    assert_eq!(named[1].unwrap().chars.bold, Some(true));
    assert_eq!(all[1].props.bold, None);
}

#[test]
fn a_table() {
    let row = |cells: &[&[u8]]| {
        let cells = cells.iter().enumerate();
        cells.flat_map(|(i, cell)| [if i == 0 { vec![] } else { end(22) }, cell.to_vec()].concat()).collect()
    };
    let gray = [0x80u8; 6];
    let rows: [Vec<u8>; 3] = [
        // A cell over two columns, and one that is gray.
        row(&[
            &[&group(0xe2, 2, &[0, 1, 0, 0])[..], b"Wide"].concat(),
            &[&group(0xe2, 11, &[&gray[..], &[1]].concat())[..], b"Gray"].concat(),
        ]),
        // One over two rows, with a thick line below it.
        row(&[
            &[&group(0xe2, 2, &[0, 0, 0, 1])[..], &group(0xe2, 5, &[3]), b"High"].concat(),
            &[&group(0xe2, 13, &[1])[..], b"Middle"].concat(),
            b"c",
        ]),
        row(&[b"e", b"f"]),
    ];
    let text = [
        b"Before".to_vec(),
        end(2),
        table(0, &[72, 144, 72]),
        rows.join(&end(24)[..]),
        end(26),
        b"After".to_vec(),
    ]
    .concat();
    let document = whole(&text);
    let [before, Block::Table(table), after] = blocks(&document) else { panic!("{document:?}") };
    assert_eq!(texts(std::slice::from_ref(before)), ["Before"]);
    assert_eq!(texts(std::slice::from_ref(after)), ["After"]);
    let cells: Vec<Vec<_>> = table
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| (texts(&cell.blocks).concat(), cell.width.in_units(Unit::POINT)))
                .collect()
        })
        .collect();
    let expected: [&[(&str, i64)]; 3] = [
        &[("Wide", 216), ("Gray", 72)],
        &[("High", 72), ("Middle", 144), ("c", 72)],
        &[("", 72), ("e", 144), ("f", 72)],
    ];
    let expected: [Vec<_>; 3] =
        expected.map(|row| row.iter().map(|&(text, wide)| (text.to_owned(), wide)).collect());
    assert_eq!(cells, expected);
    let [first, second, third] = &table.rows[..] else { panic!("{table:?}") };
    let gray = Rgb { red: 0x8080, green: 0x8080, blue: 0x8080 };
    assert_eq!(first.cells[1].fill, Color::Rgb(gray));
    assert_eq!(first.cells[0].fill, Color::Auto);
    assert_eq!(second.cells[0].join, CellJoin::First);
    assert_eq!(third.cells[0].join, CellJoin::WithAbove);
    assert_eq!(second.cells[1].align, VerticalAlign::Middle);
}

#[test]
fn lines_around_paragraphs() {
    let mut head = vec![0; 62];
    head[0..2].copy_from_slice(&[0x80, 0x0f]);
    head[18..22].copy_from_slice(&longs(&[3]));
    head[61] = 1;
    let line = [0x0f, 2, 0, 0, 0, 0, 0, 0, 0, 0];
    let text = [
        group(0xdf, 1, &[&[0, 0][..], &head, &line].concat()),
        b"In a box".to_vec(),
        end(2),
        group(0xdf, 1, &[&head[..], &line, &[0, 0]].concat()),
        b"Not".to_vec(),
    ]
    .concat();
    let document = whole(&text);
    let blocks = paragraphs(blocks(&document));
    let borders = blocks[0].props.borders.as_ref().expect("lines");
    let line = Border { kind: BorderKind::Single, width: Length::points(2), color: Color::Auto };
    for side in [borders.sides.top, borders.sides.left, borders.sides.bottom, borders.sides.right] {
        assert_eq!(side, Some(line));
    }
    assert_eq!(borders.room.top, Length::points(3));
    assert_eq!(blocks[1].props.borders, None);
}

#[test]
fn columns() {
    let halves = [&[0, 1, 2][..], &[0x80, 0], &longs(&[36]), &[0x80, 0]].concat();
    let text =
        [group(0xd2, 1, &halves), b"Left".to_vec(), end(8), b"right".to_vec(), end(2), b"more".to_vec()]
            .concat();
    let document = whole(&text);
    let section = document.sections.last().unwrap();
    assert_eq!((section.columns.count, section.columns.gap), (2, Length::points(36)));
    let shown: Vec<_> = texts(&section.blocks);
    assert_eq!(shown.concat().replace("<Column>", ""), "Leftrightmore");
}

/// A PICT of the second version that draws nothing, as wide and as high as so many points.
fn picture(size: [i16; 2]) -> Vec<u8> {
    let [wide, high] = size.map(i16::to_be_bytes);
    [&[0, 40, 0, 0, 0, 0][..], &high, &wide, &[0, 0x11, 2, 0xff, 0x0c, 0], &[0; 22], &[0, 0xff]].concat()
}

#[test]
fn boxes() {
    let picture = picture([72, 36]);
    let with_caption = a_box(0, 2, 9, [72, 36], b"Below it", b"");
    let words = [&[0, 5][..], b"Words"].concat();
    let text = [
        with_caption,
        b" after".to_vec(),
        end(2),
        // It stands beside the text, which a document cannot have so.
        a_box(2, 0, 0, [72, 36], b"", &words),
        b"Text".to_vec(),
        end(2),
        // It is not in the file.
        a_box(0, 2, 8, [72, 36], b"", b""),
        b"Nothing".to_vec(),
    ]
    .concat();
    let (document, losses) = read(&file_with(&[(b"PICT", 9, &picture)], &text));
    assert_eq!(texts(blocks(&document)), ["<picture 0> after", "Below it", "Text", "Words", "Nothing"]);
    assert_eq!(document.pictures.len(), 1);
    assert_eq!(document.pictures[0].kind, PictureKind::Pict);
    let losses: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    assert_eq!(losses, [(What::Picture, How::Dropped), (What::Object, How::Replaced)]);
    let InlineKind::Picture(placed) = &paragraphs(blocks(&document))[0].inlines[0].kind else { panic!() };
    assert_eq!([placed.width, placed.height], [points(72), points(36)]);
}

#[test]
fn fields() {
    let date = [&[0; 11][..], b"\x0aMay 5, 199", b"\x05\x03 \x01, \x04"].concat();
    let time = [&[0; 11][..], b"\x0510:15", b"\x03\x0a:\x0b"].concat();
    let text = [
        group(0xd8, 0, &date),
        b" ".to_vec(),
        group(0xd8, 0, &time),
        b" ".to_vec(),
        group(0xde, 1, b"\0\0\x04Name"),
    ]
    .concat();
    assert_eq!(
        texts(blocks(&whole(&text))),
        ["{Date May 5, 199} {Time 10:15} {Word(\"MERGEFIELD \\\"Name\\\"\") «Name»}"]
    );
}

/// What a file has that a document has not is told.
#[test]
fn what_is_lost() {
    let border = [&[0, 0, 0x80, 1][..], &[0; 59], &[1], &[0x0f, 1], &[0; 8]].concat();
    let cases = [
        (tab2(4, 0, 1), (What::CharacterFormat, How::Dropped)),
        (group(0xd7, 0, b""), (What::Bookmark, How::Dropped)),
        (group(0xdf, 3, &border), (What::Section, How::Dropped)),
        (group(0xe3, 0, b""), (What::Field, How::Replaced)),
        (b"\xd1".to_vec(), (What::Damage, How::Dropped)),
        (group(0xf1, 0, b""), (What::Unknown, How::Dropped)),
        (sign(0, 0xff, 0xff), (What::Character, How::Replaced)),
    ];
    for (code, expected) in cases {
        let (_, losses) = with_losses(&[&b"a"[..], &code, b"b"].concat());
        assert_eq!(losses, [expected], "{code:x?}");
    }
}
