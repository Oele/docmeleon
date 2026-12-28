//! What the codes of a file become. The files are made here, by what the description of the format says.

use docmeleon_core::{Color, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use docmeleon_wordstar::{File, INHERITED, Parts, Style as Own, Version, is_wordstar, open, version};

/// A file of version 5.5 with this text.
fn file(text: &[u8]) -> Vec<u8> {
    with_styles(text, Vec::new())
}

fn with_styles(text: &[u8], styles: Vec<Own>) -> Vec<u8> {
    let parts = Parts {
        version: Version::V55,
        driver: b"DRAFT".into(),
        text: text.to_vec().into(),
        styles,
        damaged: 0,
    };
    File::from_parts(&parts).unwrap().to_bytes()
}

fn sequence(kind: u8, data: &[u8]) -> Vec<u8> {
    let count = (data.len() as u16 + 4).to_le_bytes();
    [&[0x1d], &count[..], &[kind], data, &count, &[0x1d]].concat()
}

/// A tab to a place in 1/1800 inch.
fn tab(to: u16, letter: u8) -> Vec<u8> {
    let to = to.to_le_bytes();
    sequence(9, &[to[0], to[1], to[0], to[1], letter, 0])
}

fn read(text: &[u8]) -> (Document, Losses) {
    open(&file(text), &Limits::default()).unwrap()
}

fn without_losses(text: &[u8]) -> Document {
    let (document, losses) = read(text);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.map(|block| if let Block::Paragraph(p) = block { p } else { unreachable!() }).collect()
}

/// The text of a paragraph, with a sign for what is no letter.
fn text(p: &Paragraph) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "\t".into(),
        InlineKind::LineBreak => "|".into(),
        InlineKind::Break(Break::Page) => "<page>".into(),
        InlineKind::Break(Break::Column) => "<column>".into(),
        InlineKind::Note(id) => format!("<note {}>", id.0),
        InlineKind::NoteNumber => "<number>".into(),
        InlineKind::Field(Field { kind: FieldKind::PageNumber, .. }) => "<#>".into(),
        other => format!("{other:?}"),
    };
    p.inlines.iter().map(one).collect()
}

fn texts(document: &Document) -> Vec<String> {
    paragraphs(document).into_iter().map(text).collect()
}

fn inches(hundredths: i64) -> Length {
    Length::points(72).scaled(hundredths, 100)
}

#[test]
fn lines_become_paragraphs() {
    let document = without_losses(
        b"One line that\x8d\ngoes on, well-\x8d\nknown \x8d\nand hy\x1f\x8d\nphen\x1eated.\r\n\r\nTwo\x0fwords\r\nLast\x1anot this",
    );
    let expected =
        ["One line that goes on, well-known and hy\u{ad}phen\u{ad}ated.", "", "Two\u{a0}words", "Last"];
    assert_eq!(texts(&document), expected);
    assert_eq!(document.default_chars.font.as_deref(), Some("Courier"));
}

#[test]
fn letters_of_old_files() {
    // The last letter of a word has a bit more, and spaces fill the line.
    let old = b".lm 5\r\n\xa0\xa0\xa0\xa0Thi\xf3 \xa0i\xf3 a\xee \xa0ol\xe4 text\xae \x8d\n\xa0\xa0\xa0\xa0\x02bold\x02\xa0text \
        caf\x1b\x82\x1c\r\n";
    assert_eq!((is_wordstar(old), version(old)), (true, Some(Version::Old)));
    let (document, losses) = open(old, &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(texts(&document), ["This is an old text. bold text café"]);
    let p = paragraphs(&document)[0];
    assert_eq!((p.props.left, p.props.first_line), (Some(inches(40)), None));
    assert_eq!(p.props.alignment, Some(Alignment::Justify));
}

#[test]
fn print_controls() {
    let document = without_losses(
        b".ul on\r\n\x02b\x02\x13u\x13\x19i\x19\x14up\x14\x16down\x16\x18gone\x18\r\n.ul off\r\n\x13u\x13 e\x08' a\x08a _\x08b\r\n",
    );
    let [first, second] = paragraphs(&document)[..] else { panic!() };
    let props = |p: &Paragraph, at: usize| p.inlines[at].props.clone();
    assert_eq!(props(first, 0).bold, Some(true));
    assert_eq!(props(first, 1).underline, Some(Underline::Single));
    assert_eq!(props(first, 2).italic, Some(true));
    assert_eq!(
        [props(first, 3), props(first, 4)].map(|p| p.position),
        [Some(Position::Super), Some(Position::Sub)]
    );
    assert_eq!(props(first, 5).strike, Some(Strike::Single));
    assert_eq!(props(second, 0).underline, Some(Underline::Words));
    assert_eq!(text(second), "u é a b");
    let bold: Vec<_> = second.inlines.iter().filter(|inline| inline.props.bold == Some(true)).collect();
    assert_eq!(bold.len(), 1);
    assert_eq!(second.inlines.last().unwrap().props.underline, Some(Underline::Words));
}

#[test]
fn what_is_told() {
    let count = |text: &[u8], what: What, how: How| {
        let (_, losses) = read(text);
        let found: u64 = losses
            .iter()
            .filter(|loss| (loss.what, loss.how) == (what, how))
            .map(|loss| loss.count as u64)
            .sum();
        assert_eq!(losses.iter().count(), 1, "{losses:?}");
        found
    };
    use How::*;
    assert_eq!(count(b"\x04double\x04\r\n", What::CharacterFormat, Approximated), 1);
    assert_eq!(count(b"\x01narrow\x0e\x05\r\n", What::CharacterFormat, Dropped), 2);
    assert_eq!(count(b"\x0bword\x0b\r\n", What::Field, Dropped), 2);
    assert_eq!(count(b".zz what is this\r\n", What::Unknown, Approximated), 1);
    assert_eq!(count(b"...and so on\r\n", What::Unknown, Approximated), 1);
    assert_eq!(count(b"over\rthis\r\n", What::ParagraphFormat, Approximated), 1);
    assert_eq!(count(b"a\x08b\r\n", What::Character, Approximated), 1);
    assert_eq!(count(&[&b"a"[..], &sequence(0x10, b"A.PIX")].concat(), What::Picture, Dropped), 1);
    assert_eq!(count(&[&b"a"[..], &sequence(6, &[1, 0, 0, 0, 0, b'c'])].concat(), What::Comment, Dropped), 1);
    assert_eq!(count(&[&b"a"[..], &sequence(0x77, b"x")].concat(), What::Unknown, Dropped), 1);
    assert_eq!(count(b"a\x1dbcd", What::Damage, Dropped), 1);
}

#[test]
fn commands_for_lines() {
    let document = without_losses(
        b".lm 11\r\n.rm 60\r\n.pm 6\r\n.oj off\r\n.ls 2\r\nx\r\n.lm 1\"\r\n.pm\r\n.rm 6\"\r\n.oj on\r\n.ls 1\r\n.lh 9\r\n\
          .tb 1.5\" #3\"\r\ny\r\n.oc on\r\nz\r\n",
    );
    let [x, y, z] = paragraphs(&document)[..] else { panic!() };
    assert_eq!((x.props.left, x.props.first_line), (Some(inches(100)), Some(inches(-50))));
    assert_eq!(x.props.line_spacing, Some(LineSpacing::Multiple(Lines::new(2, 1))));
    assert_eq!((y.props.left, y.props.first_line), (Some(inches(100)), None));
    assert_eq!(y.props.alignment, Some(Alignment::Justify));
    assert_eq!(y.props.line_spacing, Some(LineSpacing::Exactly(Length::twips(270))));
    let stop = |hundredths, kind| TabStop { position: inches(hundredths), kind, leader: TabLeader::None };
    assert_eq!(y.props.tabs, Some(vec![stop(150, TabKind::Left), stop(300, TabKind::Decimal)]));
    assert_eq!(z.props.alignment, Some(Alignment::Center));
    // The lines end where most do.
    let page = document.sections[0].page;
    assert_eq!((page.margins.left, page.margins.right), (inches(80), inches(850 - 80 - 600)));
}

#[test]
fn rulers() {
    let document = without_losses(b".RRL--P-!----#----R\r\nx\r\n.rr0\r\ny\r\n");
    let [x, y] = paragraphs(&document)[..] else { panic!() };
    assert_eq!((x.props.left, x.props.first_line), (Some(inches(30)), Some(inches(30))));
    let stop = |hundredths, kind| TabStop { position: inches(hundredths), kind, leader: TabLeader::None };
    assert_eq!(x.props.tabs, Some(vec![stop(80, TabKind::Left), stop(130, TabKind::Decimal)]));
    assert_eq!((y.props.left, y.props.first_line, &y.props.tabs), (None, None, &None));
}

#[test]
fn tabs_with_places() {
    let line = [
        &b"a"[..],
        &tab(900, b' '),
        b"b",
        &tab(2160, b' '),
        b"c",
        &tab(7200, b'.'),
        b"d\r\n",
        &tab(5000, b'!'),
        b"middle\r\n",
        &tab(11000, b']'),
        b"right\r\n",
        b"left",
        &tab(5500, b'!'),
        b"middle",
        &tab(11000, b']'),
        b"right\r\n",
        &tab(1620, b'#'),
        b"12.5\r\n",
    ]
    .concat();
    let document = without_losses(&line);
    let [first, middle, right, all, number] = paragraphs(&document)[..] else { panic!() };
    assert_eq!(text(first), "a\tb\tc\td");
    let tabs = first.props.tabs.as_ref().unwrap();
    assert!(tabs.contains(&TabStop { position: inches(120), ..TabStop::default() }));
    assert!(tabs.contains(&TabStop { position: inches(400), leader: TabLeader::Dots, kind: TabKind::Left }));
    assert_eq!((text(middle), middle.props.alignment), ("middle".into(), Some(Alignment::Center)));
    assert_eq!((text(right), right.props.alignment), ("right".into(), Some(Alignment::Right)));
    assert_eq!(text(all), "left\tmiddle\tright");
    let kinds: Vec<_> = all
        .props
        .tabs
        .iter()
        .flatten()
        .filter(|stop| stop.kind != TabKind::Left)
        .map(|s| (s.position, s.kind))
        .collect();
    assert_eq!(kinds, [(inches(325), TabKind::Center), (inches(650), TabKind::Right)]);
    // Two letters of a tenth of an inch are before the point.
    let stop = TabStop { position: inches(110), kind: TabKind::Decimal, leader: TabLeader::None };
    assert!(number.props.tabs.as_ref().unwrap().contains(&stop));
}

#[test]
fn margins_from_the_lines() {
    let soft = tab(900, 0xa0);
    let text =
        [&b"1.  A first line that\x8d\n"[..], &soft, b"hangs out\r\n", &soft, b"one line\r\n"].concat();
    let document = without_losses(&text);
    let [first, second] = paragraphs(&document)[..] else { panic!() };
    assert_eq!((first.props.left, first.props.first_line), (Some(inches(50)), Some(inches(-50))));
    assert_eq!((second.props.left, second.props.first_line), (Some(inches(50)), None));
}

#[test]
fn double_lines() {
    let document = without_losses(b"One \x8d\n\x8d\ntwo\x8d\n\r\n\x8d\n\r\nthree\r\n");
    assert_eq!(texts(&document), ["One two", "", "three"]);
    let spacing: Vec<_> = paragraphs(&document).into_iter().map(|p| p.props.line_spacing).collect();
    let double = Some(LineSpacing::Multiple(Lines::new(2, 1)));
    assert_eq!(spacing, [double, double, None]);
}

#[test]
fn pages() {
    let document = without_losses(
        b".pl 11.69\"\r\n.mt 1\"\r\n.mb 6\r\n.po 1\"\r\n.he Title # of \\#\r\n.op\r\nOne\r\n.pa\r\nTwo\x8d\n.pa\r\nmore\r\n\
          .pa\r\n.pn 7\r\n.co 2, .5\"\r\n.foe even\r\n.foo odd\r\nThree\r\n.cb\r\nFour\r\n",
    );
    assert_eq!(texts(&document), ["One", "Two<page>more", "Three", "<column>Four"]);
    let [first, second] = &document.sections[..] else { panic!("{:?}", document.sections.len()) };
    let page = first.page;
    assert_eq!(
        (page.width, page.height),
        (Length::from_smallest(7_560_000), Length::from_smallest(10_692_000))
    );
    assert_eq!(
        (page.margins.top, page.margins.bottom, page.margins.left),
        (inches(100), inches(100), inches(100))
    );
    // Two lines are free between the header and the text.
    assert_eq!(page.header, inches(50));
    let band = |blocks: &Option<Vec<Block>>| -> Vec<String> {
        let one = |block: &Block| if let Block::Paragraph(p) = block { text(p) } else { unreachable!() };
        blocks.iter().flatten().map(one).collect()
    };
    assert_eq!(band(&first.headers.other), ["Title <#> of #"]);
    assert_eq!(first.footers.other, None);
    assert!(document.even_pages_differ);
    assert_eq!(band(&second.headers.even), ["Title <#> of #"]);
    assert_eq!(
        (band(&second.footers.other), band(&second.footers.even)),
        (vec!["odd".into()], vec!["even".into()])
    );
    assert_eq!((second.start, second.first_page), (SectionStart::Page, Some(7)));
    assert_eq!((second.columns.count, second.columns.gap), (2, inches(50)));
    assert_eq!(paragraphs(&document)[1].props.page_break_before, Some(true));
}

#[test]
fn a_page_has_its_number_below() {
    let document = without_losses(b"One\r\n");
    let Some([Block::Paragraph(p)]) = document.sections[0].footers.other.as_deref() else { panic!() };
    assert_eq!((text(p).as_str(), p.props.alignment), ("<#>", Some(Alignment::Center)));
    assert_eq!(document.sections[0].page.margins.right, inches(850 - 80 - 650));
}

#[test]
fn commands_that_are_kept() {
    let document = without_losses(b".cp 5\r\n.. a word aside\r\nText\r\n.av name\r\n");
    assert!(paragraphs(&without_losses(b".pf on\r\nx\r\n"))[0].own.is_empty());
    let kept = |p: &Paragraph| -> Vec<Vec<u8>> { p.own.iter().map(|own| own.data.to_vec()).collect() };
    let all = paragraphs(&document);
    assert_eq!(kept(all[0]), [&b".cp 5"[..], b".. a word aside"]);
    assert_eq!(
        (texts(&document), kept(all[1])),
        (vec!["Text".into(), String::new()], vec![b".av name".to_vec()])
    );
}

#[test]
fn fonts_and_colours() {
    let font = |height: u16, typestyle: u16| {
        let word = |n: u16| n.to_le_bytes();
        sequence(2, &[word(138), word(height), word(typestyle), [0; 2], [0; 2], [0; 2]].concat())
    };
    let line = [
        &font(200, 0xc404)[..],
        b"a",
        &sequence(1, &[4, 0]),
        b"b",
        &sequence(1, &[15, 4]),
        &font(280, 0xd405),
        b"\x1b\xc7\x1c",
        &sequence(1, &[0, 15]),
        &font(240, 0xf452),
        b"!\x1b\xe9\x1c\r\n",
    ]
    .concat();
    let document = without_losses(&line);
    let p = paragraphs(&document)[0];
    assert_eq!(text(p), "abÃ\u{f021}\u{f0e9}");
    let props = |at: usize| &p.inlines[at].props;
    assert_eq!((props(0).font.as_deref(), props(0).size), (Some("Helvetica"), Some(Length::points(10))));
    assert_eq!(props(1).color, Some(Color::Rgb(Rgb::from_bytes([170, 0, 0]))));
    assert_eq!(
        (props(2).color, props(2).background),
        (Some(Color::Rgb(Rgb::WHITE)), Some(Color::Rgb(Rgb::BLACK)))
    );
    assert_eq!((props(2).font.as_deref(), props(2).size), (Some("Times Roman"), Some(Length::points(14))));
}

#[test]
fn styles() {
    let title = Own {
        name: b"Title".to_vec(),
        left: Some(900),
        first: Some(INHERITED),
        alignment: -2,
        attributes: [1 << 6, 0],
        ..Own::default()
    };
    let hidden = Own { alignment: 0, attributes: [0, 1 << 6], ..Own::default() };
    let text = [&sequence(0x11, &[0; 8])[..], b"T\r\n", &sequence(0x11, &[1, 0, 0, 0, 0, 0, 0, 0]), b"x\r\n"]
        .concat();
    let (document, losses) = open(&with_styles(&text, vec![title, hidden]), &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    let [style] = &document.styles[..] else { panic!() };
    assert_eq!((style.name.as_str(), style.chars.bold), ("Title", Some(true)));
    assert_eq!((style.paras.left, style.paras.alignment), (Some(inches(50)), Some(Alignment::Center)));
    let [first, second] = paragraphs(&document)[..] else { panic!() };
    assert_eq!((first.style, &first.props), (Some(StyleId(0)), &ParaProps::default()));
    assert_eq!(first.inlines[0].props, CharProps::default());
    assert_eq!((second.style, second.props.left, second.props.alignment), (None, Some(inches(50)), None));
}

#[test]
fn notes() {
    // The number is in a sequence of its own in the note.
    let inner = sequence(3, &[1, 0, 1, 0, 0]);
    let note = [&[1, 0, 0, 0x80, 0][..], &inner, b" At the foot"].concat();
    let own = sequence(5, &[1, 0, 0, 0, b'*', 0]);
    let marked = [&[1, 0, 0, 0x80, 0][..], &own, b" By hand"].concat();
    let end = [&[1, 0, 1, 0, 0][..], b"At the end\r\nand more"].concat();
    let text_ =
        [&b"a"[..], &sequence(3, &note), b"b", &sequence(5, &marked), &sequence(4, &end), b"c\r\n"].concat();
    let document = without_losses(&text_);
    assert_eq!(texts(&document), ["a<note 0>b<note 1><note 2>c"]);
    let note = |at: usize| {
        let note = &document.notes[at];
        let one = |block: &Block| if let Block::Paragraph(p) = block { text(p) } else { unreachable!() };
        (note.kind, note.mark.as_deref(), note.blocks.iter().map(one).collect::<Vec<_>>())
    };
    assert_eq!(note(0), (NoteKind::Footnote, None, vec!["<number> At the foot".into()]));
    assert_eq!(note(1), (NoteKind::Footnote, Some("*"), vec!["<number> By hand".into()]));
    assert_eq!(note(2), (NoteKind::Endnote, None, vec!["At the end".into(), "and more".into()]));
}

#[test]
fn numbers_of_paragraphs() {
    let mut data = vec![0, 0, 2];
    data.extend([0u16, 3, 0, 0, 0, 0, 0, 0].into_iter().flat_map(u16::to_le_bytes));
    data.extend(b"I.a)1.1.1.1.1.1");
    let (document, losses) = read(&[&sequence(0x0d, &data)[..], b" text\r\n"].concat());
    assert_eq!(texts(&document), ["d) text"]);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::List]);
}

/// Files that are none of WordStar's, or do not say enough.
#[test]
fn other_files() {
    let not: [&[u8]; 12] = [
        b"",
        b"Plain text.\r\nTwo lines.\r\n",
        b".pa\r\nA text that starts with a dot.\r\n",
        b"\x02a\x02\r\n",
        b"PK\x03\x04\x14\x00\x00\x00",
        b"{\\rtf1 text}",
        "Een één-regel tekst in UTF-8.\r\n".as_bytes(),
        // Another set of characters, with a letter of that code before the end of a line.
        b"cos\x8d\nlune\x64\x8d\nperch\x82 no\r\nsi\r\n",
        b"\x1d\x7d\x00\x01\x50 no header",
        b"\x1d\x7d\x00",
        b"MZ\x90\x00\x03\x00",
        b"\x89\xa2\xa2\x8d\n\xe3\xa3\xae\xa2\xae\xe0\xa8\xab\r\n",
    ];
    for data in not {
        assert!(!is_wordstar(data), "{data:?}");
        assert!(File::parse(data).is_err());
    }
    assert_eq!(version(&file(b"")), Some(Version::V55));
}

#[test]
fn a_file_is_its_parts() {
    let styles = (0..20).map(|n| Own { name: vec![b'a' + n], left: Some(n.into()), ..Own::default() });
    let data = with_styles(b"text\r\n", styles.collect());
    let file = File::parse(&data).unwrap();
    assert_eq!(file.to_bytes(), data);
    let parts = file.parts(&Limits::default()).unwrap();
    assert_eq!((parts.damaged, parts.styles.iter().filter(|style| !style.name.is_empty()).count()), (0, 20));
    assert_eq!(File::from_parts(&parts).unwrap().to_bytes().len(), data.len());
    // Its end may be where a list would be, and then there is none.
    let mut whole = self::file(b"text\r\n");
    let end = whole.len() as u32;
    whole[16..20].copy_from_slice(&end.to_le_bytes());
    assert_eq!(File::parse(&whole).unwrap().parts(&Limits::default()).unwrap().damaged, 0);
    // A list that is cut off.
    let cut = &data[..data.len() - 1024];
    assert!(File::parse(cut).unwrap().parts(&Limits::default()).unwrap().damaged > 0);
}
