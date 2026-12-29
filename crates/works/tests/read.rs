//! Files made by hand, byte by byte, after what is known of the format.

mod made;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use docmeleon_works::{Content, File, Kind, Thing, Version, is_works, kind, open};
use made::*;

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

fn blocks(document: &Document) -> Vec<&Paragraph> {
    paragraphs(&document.sections[0].blocks)
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let mut out = Vec::new();
    for block in blocks {
        let Block::Paragraph(paragraph) = block else { panic!("a table") };
        out.push(paragraph);
    }
    out
}

/// The text of a paragraph, with a sign for what is no text.
fn text(paragraph: &Paragraph) -> String {
    let sign = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "\t".into(),
        InlineKind::Break(Break::Page) => "^".into(),
        InlineKind::Picture(_) => "[picture]".into(),
        InlineKind::Field(field) => format!("[{:?}]", field.kind),
        other => format!("{other:?}"),
    };
    paragraph.inlines.iter().map(sign).collect()
}

fn texts(blocks: &[Block]) -> Vec<String> {
    paragraphs(blocks).into_iter().map(text).collect()
}

fn told(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn points(n: i64) -> Option<Length> {
    Some(Length::points(n))
}

/// A file of version 1, 2 or 3 with these records.
fn file(version: u32, records: &[Vec<u8>]) -> Vec<u8> {
    [head(version, 1, 0), records.concat()].concat()
}

#[test]
fn what_is_a_file_of_works() {
    let versions = [Version::One, Version::Two, Version::Three, Version::Four];
    for (data, version) in all().iter().zip(versions) {
        assert_eq!(kind(data), Some((version, Kind::Text)));
        let file = File::parse(data).unwrap();
        assert_eq!((file.version(), &file.to_bytes()), (version, data));
    }
    let kinds = [(2, Kind::Database), (3, Kind::Spreadsheet), (12, Kind::Drawing)];
    for (number, program) in kinds {
        let old = [head(8, number, 0), vec![0; 40]].concat();
        let new = ole(&[("MN0", [head(11, number, 0), vec![0; 40]].concat())]);
        for (data, version) in [(old, Version::Two), (new, Version::Four)] {
            assert_eq!(kind(&data), Some((version, program)));
            assert!(is_works(&data));
            assert_eq!(File::parse(&data), Err(Error::NoText));
        }
    }
    let others: [&[u8]; 4] = [b"", b"\0\0\0\x08", &head(7, 1, 0), &[head(8, 1, 0), vec![7]].concat()];
    for data in others {
        assert_eq!(kind(data), None);
        assert_eq!(File::parse(data), Err(Error::NotThisFormat));
    }
    assert_eq!(kind(&ole(&[("WordDocument", vec![1; 100])])), None);
}

#[test]
fn everything_together() {
    let texts_of = |data: &[u8]| {
        let (document, losses) = read(data);
        (texts(&document.sections[0].blocks), told(&losses))
    };
    let [one, two, three, four] = all();
    let shape = (What::Object, How::Dropped, 1);
    let picture = |count| (What::Picture, How::Approximated, count);
    assert_eq!(
        texts_of(&one),
        (vec!["A title".into(), "one\ttwo ^three".into(), "[picture]".into()], vec![picture(1)])
    );
    let (texts, losses) = texts_of(&two);
    assert_eq!(texts, ["A title", "one\ttwo ^three", "[picture]", "a", "b", "[picture]"]);
    assert_eq!(losses, [picture(2), shape, (What::Object, How::Approximated, 1)]);
    let (texts, losses) = texts_of(&three);
    assert_eq!(texts, ["from [Word(\"MERGEFIELD \\\"Town\\\"\")].", "box"]);
    let two_shapes = (What::Object, How::Dropped, 2);
    let field = (What::Field, How::Approximated, 1);
    assert_eq!(
        losses,
        [(What::Note, How::Dropped, 1), field, two_shapes, (What::Object, How::Approximated, 1)]
    );
    assert_eq!(
        texts_of(&four),
        (vec!["Title".into(), "box".into(), "text".into()], vec![(What::Object, How::Approximated, 1)])
    );
}

#[test]
fn lines_make_paragraphs() {
    let data = file(
        9,
        &[
            record(0, [5, 12], b"of two "),
            record(0x60, [4, 12], &[&b"li\x10nes, one \x11"[..], &[2, 0, 3, 12, 1, 1], b"bold"].concat()),
            // The user started a page before it, and another in it.
            record(0, [7, 12], b"next "),
            record(0x20, [7, 12], b"page\x01"),
            line(b""),
        ],
    );
    let (document, losses) = read(&data);
    let [first, second, last] = blocks(&document)[..] else { panic!() };
    assert_eq!([first, second, last].map(text), ["of two lines, one bold", "next ^page", ""]);
    assert_eq!(first.inlines[1].props.bold, Some(true));
    // Looks hold until others come.
    assert!(
        [&second.inlines[0].props, &second.mark, &last.mark].iter().all(|props| props.bold == Some(true))
    );
    assert_eq!([first, second, last].map(|p| p.props.page_break_before), [None, Some(true), None]);
    assert_eq!(told(&losses), [(What::Character, How::Dropped, 1)]);
    assert_eq!(document.default_tab, points(36));
}

#[test]
fn looks_of_characters() {
    let look = |style: u8| [&[2, 0, 20, 10, style, 1][..], b"x"].concat();
    let data = file(8, &[line(&(0..7).flat_map(|bit| look(1 << bit)).collect::<Vec<u8>>())]);
    let (document, losses) = read(&data);
    assert_eq!(document.default_chars.font.as_deref(), Some("Times"));
    assert_eq!(document.default_chars.size, points(10));
    let plain = CharProps::default;
    let props: Vec<CharProps> =
        blocks(&document)[0].inlines.iter().map(|inline| inline.props.clone()).collect();
    assert_eq!(
        props,
        [
            CharProps { bold: Some(true), ..plain() },
            CharProps { italic: Some(true), ..plain() },
            CharProps { underline: Some(Underline::Single), ..plain() },
            CharProps { outline: Some(true), ..plain() },
            CharProps { shadow: Some(true), ..plain() },
            CharProps { position: Some(Position::Super), ..plain() },
            CharProps { position: Some(Position::Sub), ..plain() },
        ]
    );
    assert!(losses.is_empty());

    // Version 1 has no colour. A font that is not known, and signs of Symbol, which is known.
    let data = file(4, &[line(b"\x01\x30\x39\x0c\0a\x01\0\x17\x0c\0b\x01\0\x03\x18\0\x8a")]);
    let (document, losses) = read(&data);
    assert_eq!(texts(&document.sections[0].blocks), ["a\u{f062}ä"]);
    assert_eq!(told(&losses), [(What::Font, How::Replaced, 1)]);
    assert_eq!(blocks(&document)[0].inlines[1].props.font.as_deref(), Some("Symbol"));
}

#[test]
fn rulers() {
    let tabs = [36, 0x4000 | 72, 0x8000 | 108, 0xc000 | 144, 36];
    let data = file(
        8,
        &[
            ruler(b'L', 1, [468, 0, 0], &tabs),
            line(b"a"),
            ruler(b'C', 2, [432, 36, 18], &[]),
            line(b"b"),
            ruler(b'R', 3, [468, 0, 36], &[]),
            line(b"c"),
            line(b"d"),
            record(0x80, [0; 2], b"F"),
            line(b"e"),
        ],
    );
    let (document, losses) = read(&data);
    let props: Vec<&ParaProps> = blocks(&document).iter().map(|p| &p.props).collect();
    let [a, b, c, d, e] = props[..] else { panic!() };
    let kinds = [(36, TabKind::Left), (72, TabKind::Decimal), (108, TabKind::Right), (144, TabKind::Center)];
    let tabs = kinds.map(|(at, kind)| TabStop { position: Length::points(at), kind, ..TabStop::default() });
    assert_eq!(a, &ParaProps { tabs: Some(tabs.to_vec()), ..ParaProps::default() });
    let spacing = |n| Some(LineSpacing::Multiple(Lines::new(n, 2)));
    let expected = ParaProps {
        alignment: Some(Alignment::Center),
        left: points(36),
        right: points(36),
        first_line: points(-18),
        line_spacing: spacing(3),
        ..ParaProps::default()
    };
    assert_eq!(b, &expected);
    let expected = ParaProps {
        alignment: Some(Alignment::Right),
        first_line: points(36),
        line_spacing: spacing(4),
        ..ParaProps::default()
    };
    assert_eq!((c, d), (&expected, &expected));
    assert_eq!(e, &ParaProps { alignment: Some(Alignment::Justify), ..ParaProps::default() });
    assert!(losses.is_empty());
}

#[test]
fn settings_and_codes_of_headers() {
    let read = |header: &[u8], footer: &[u8]| {
        let settings = settings([120, 90, 60, 30], header, footer, [20, 14, 1]);
        read(&file(4, &[settings, line(b"\x01\0\x03\x0c\0text"), line(b"")])).0
    };
    let document = read(b"&Cpage &p of &bR&&Q&B", b"&rone&x&");
    let section = &document.sections[0];
    let page = section.page;
    assert_eq!([page.width, page.height], [Length::points(612), Length::points(792)]);
    let margins = Sides { left: 72, top: 54, right: 36, bottom: 18 };
    assert_eq!(page.margins, margins.map(Length::points));
    let Some(header) = &section.headers.other else { panic!() };
    let Some(footer) = &section.footers.other else { panic!() };
    assert_eq!(texts(header), ["page [PageNumber] of R&&Q"]);
    assert_eq!(texts(footer), ["one&x&"]);
    let [header, footer] = [header, footer].map(|band| paragraphs(band)[0]);
    assert_eq!(header.props.alignment, Some(Alignment::Center));
    assert_eq!(footer.props.alignment, Some(Alignment::Right));
    // The look of the settings, without its bold between the two codes.
    assert_eq!(header.inlines[0].props.font.as_deref(), Some("Times"));
    assert_eq!(
        header.inlines.iter().map(|inline| inline.props.bold).collect::<Vec<_>>(),
        [Some(true), Some(true), Some(true), None]
    );
    // The text of a line ends five points above the text.
    assert_eq!(page.header, Length::points(54 - 5 - 17));

    let document = read(b"left&Rright&D", b"");
    let Some(header) = &document.sections[0].headers.other else { panic!() };
    assert_eq!(texts(header), ["left\t\tright[Date]"]);
    let tabs: Vec<_> =
        paragraphs(header)[0].props.tabs.iter().flatten().map(|tab| (tab.position, tab.kind)).collect();
    assert_eq!(tabs, [(Length::points(252), TabKind::Center), (Length::points(504), TabKind::Right)]);
    assert!(document.sections[0].footers.other.is_none());
}

#[test]
fn headers_of_version_3() {
    let [_, _, data, _] = all();
    let (document, _) = read(&data);
    let section = &document.sections[0];
    let bands = [&section.headers.other, &section.footers.other].map(|band| texts(band.as_ref().unwrap()));
    assert_eq!(bands, [["above [PageNumber]"], ["below [Date]"]]);
    assert_eq!(section.page.header, Length::points(72 - 5 - 12));
}

#[test]
fn fields() {
    let merge = [&b"to \x05"[..], &name(b"People", 32), b"\xc5", &name(b"Last \"name", 32), b"a!"].concat();
    let (document, losses) = read(&file(8, &[line(&merge)]));
    let first = blocks(&document)[0];
    assert_eq!(text(first), "to [Word(\"MERGEFIELD \\\"Last  name\\\"\")]!");
    let InlineKind::Field(field) = &first.inlines[1].kind else { panic!() };
    assert_eq!(field.result, [Inline::new(InlineKind::Text("«Last \"name»".into()))]);
    assert_eq!(told(&losses), [(What::Field, How::Approximated, 1)]);

    // In version 3 also the time and the name of the file. Before a letter the codes are signs of a font.
    let (document, losses) = read(&file(9, &[line(b"\x16\0\0 \x19 \x15\0\x01 \x17a")]));
    assert_eq!(text(blocks(&document)[0]), "[Time]   a");
    assert_eq!(told(&losses), [(What::Character, How::Dropped, 1), (What::Field, How::Dropped, 2)]);
}

#[test]
fn pictures_go_into_the_room_that_was_made_for_them() {
    let records = [
        ruler(b'C', 1, [468, 0, 0], &[]),
        line(b"text"),
        line(b""),
        // Beside the empty line, beside the text, and one so thin that it is a line.
        picture(2, [0, 50, 40, 110]),
        picture(1, [0, 0, 40, 60]),
        picture(1, [0, 0, 1, 400]),
    ];
    let (document, losses) = read(&file(4, &records));
    let all = blocks(&document);
    assert_eq!(all.iter().map(|p| text(p)).collect::<Vec<_>>(), ["text", "[picture]", "[picture]"]);
    assert_eq!([all[1].props.left, all[2].props.left], [None, points(50)]);
    assert_eq!(all[2].props.alignment, None);
    let InlineKind::Picture(placed) = &all[2].inlines[0].kind else { panic!() };
    assert_eq!([placed.width, placed.height], [points(60), points(40)]);
    assert_eq!((document.pictures[0].kind, &document.pictures[0].data[..]), (PictureKind::Pict, &pict()[..]));
    assert_eq!(told(&losses), [(What::Picture, How::Approximated, 2), (What::Object, How::Dropped, 1)]);
}

#[test]
fn boxes_with_text() {
    // Two styles: from the fourth letter on it is red, far apart and has another font.
    let text = boxed(true, -1, b"one\rtwo", &[[3, 1, 9], [20, 0x40, 12]], &[[0, 0], [4, 1]]);
    let thing = [drawn(true, 9, 0, [30, 10], [0, 0, 90, 40]), text].concat();
    // The list stands after its record in some files.
    let body = list(true, &[thing]);
    let after = [record(3, [0; 2], &[0; 0x14e]), body[0x14e..].to_vec()].concat();
    for list in [record(3, [0; 2], &body), after] {
        let data = file(8, &[line(b"a"), line(b"b"), line(b"c"), line(b"d"), list]);
        let (document, losses) = read(&data);
        assert_eq!(texts(&document.sections[0].blocks), ["a", "b", "c", "one", "two", "d"]);
        let [one, two] = [3, 4].map(|n| blocks(&document)[n]);
        assert_eq!([one, two].map(|p| p.props.alignment), [Some(Alignment::Right); 2]);
        assert_eq!((one.inlines[0].props.bold, one.inlines[0].props.size), (Some(true), points(9)));
        let red = Color::Rgb(Rgb { red: 0xffff, green: 0, blue: 0 });
        let props = &two.inlines[0].props;
        assert_eq!(
            (props.color, props.spacing, props.font.as_deref()),
            (Some(red), points(1), Some("Times"))
        );
        assert_eq!(told(&losses), [(What::Object, How::Approximated, 1)]);
    }
}

#[test]
fn version_4() {
    let [.., data] = all();
    let parts = File::parse(&data).unwrap().parts(&Limits::default()).unwrap();
    assert_eq!(parts.damaged, 0);
    assert_eq!(parts.main.placed.len(), 1);
    let Thing::Text(frame) = &parts.main.placed[0].thing else { panic!() };
    assert_eq!(frame[0].pieces[0].content, Content::Text(b"box".to_vec()));
    let (document, _) = read(&data);
    // What says no size has that of the settings.
    assert_eq!(
        (document.default_chars.font.as_deref(), document.default_chars.size),
        (Some("Geneva"), points(10))
    );
    let all = blocks(&document);
    let [title, text] = [all[0], all[2]];
    assert_eq!(title.props, ParaProps { alignment: Some(Alignment::Center), ..ParaProps::default() });
    let look = &title.inlines[0].props;
    assert_eq!((look.bold, look.font.as_deref(), look.size), (Some(true), Some("Times"), points(18)));
    assert_eq!(
        (text.props.first_line, &text.props.line_spacing),
        (points(9), &Some(LineSpacing::Multiple(Lines::new(3, 2))))
    );
    assert_eq!(text.props.tabs.as_ref().map(|tabs| tabs[0].position), points(72));
    let section = &document.sections[0];
    let bands = [&section.headers.other, &section.footers.other].map(|band| band.as_deref().map(texts));
    // The settings say that there is a header, and also a footer.
    assert_eq!(bands, [Some(vec!["[PageNumber]".to_owned()]), Some(vec!["foot".to_owned()])]);
    assert_eq!(section.page.header, Length::points(72 - 5 - 13));
}

#[test]
fn what_is_not_whole_is_told() {
    let damage = |data: &[u8]| {
        let (document, losses) = read(data);
        assert_eq!(losses.iter().filter(|loss| loss.what == What::Damage).count(), 1);
        texts(&document.sections[0].blocks)
    };
    // The file ends in a line, or in the head of a record.
    let data = file(8, &[line(b"one"), line(b"two")]);
    assert_eq!(damage(&data[..data.len() - 1]), ["one", "tw"]);
    assert_eq!(damage(&[&data[..], b"\x20"].concat()), ["one", "two"]);
    // A kind that is not known, a look that ends too soon, a list that does.
    assert_eq!(damage(&file(8, &[line(b"one"), record(4, [0; 2], b"two")])), ["one"]);
    assert_eq!(damage(&file(8, &[line(b"one\x02\0")])), ["one"]);
    assert_eq!(damage(&file(8, &[line(b"one"), record(3, [0; 2], &list(true, &[vec![0; 8]]))])), ["one"]);
    // Nothing at all still is a document.
    let main = chunks(b"", &[]);
    assert_eq!(read(&ole(&[("MN0", main)])).0.sections[0].blocks.len(), 1);
}

#[test]
fn limits_hold() {
    let data = file(9, &vec![line(b"some text"); 2000]);
    for limits in [Limits { memory: 1000, ..Limits::default() }, Limits { work: 1000, ..Limits::default() }] {
        assert!(matches!(open(&data, &limits), Err(Error::Limit(_))));
    }
    // Groups in groups.
    let group = [drawn(false, 8, 0, [0; 2], [0; 4]), vec![0; 28], words(&[1])].concat();
    let data = file(9, &[line(b""), list_record(&list(false, &[vec![group; 1000].concat()]))]);
    assert!(matches!(open(&data, &Limits::default()), Err(Error::Limit(_))));
}
