//! What a document has of a file, from files made here part by part.

use docmeleon_core::{Color, Error, How, Length, Limit, Limits, Losses, Rgb, What};
use docmeleon_simpletext::{File, Kind, kind, open};
use docmeleon_testing::{mac_binary, resource_fork};
use docmeleon_text::{Alignment, Block, Document, Inline, InlineKind, Paragraph, PictureKind, Underline};

/// A look from a place on: the font, the face and the size.
fn look(start: u32, font: u16, face: u8, size: u16) -> Vec<u8> {
    let [a, b] = font.to_be_bytes();
    let [c, d] = size.to_be_bytes();
    [&start.to_be_bytes()[..], &[0, 16, 0, 12, a, b, face, 0, c, d], &[0; 6]].concat()
}

fn looks(looks: &[Vec<u8>]) -> Vec<u8> {
    [&(looks.len() as u16).to_be_bytes()[..], &looks.concat()].concat()
}

/// A picture that says no more than how high and how wide it is.
fn picture(height: u16, width: u16) -> Vec<u8> {
    let [a, b] = (10 + height).to_be_bytes();
    let [c, d] = (20 + width).to_be_bytes();
    vec![0, 12, 0, 10, 0, 20, a, b, c, d, 0x11, 1, 0xff]
}

fn read(text: &[u8], resources: &[(&[u8; 4], u16, &[u8])]) -> (Document, Losses) {
    let fork = if resources.is_empty() { Vec::new() } else { resource_fork(resources) };
    open(&mac_binary(b"ttrottxt", text, &fork), &Limits::default()).expect("a text")
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let mut all = Vec::new();
    for block in &document.sections[0].blocks {
        let Block::Paragraph(paragraph) = block else { panic!("a table") };
        all.push(paragraph);
    }
    all
}

/// The text of inlines: `»` is a tab, `*` a picture.
fn text(inlines: &[Inline]) -> String {
    let of = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "»".into(),
        InlineKind::Picture(_) => "*".into(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(of).collect()
}

fn texts(document: &Document) -> Vec<String> {
    paragraphs(document).iter().map(|paragraph| text(&paragraph.inlines)).collect()
}

fn font(document: &Document) -> Option<&str> {
    document.default_chars.font.as_deref()
}

#[test]
fn lines_are_paragraphs() {
    let (document, losses) = read(b"A l\x8ene\tof text\r\rand\r\nanother\nlast", &[]);
    assert_eq!(texts(&document), ["A léne»of text", "", "and", "another", "last"]);
    assert!(losses.is_empty());
    assert_eq!(font(&document), Some("Geneva"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    assert_eq!(texts(&read(b"one\r", &[]).0), ["one"]);
    assert_eq!(texts(&read(b"one\r\r", &[]).0), ["one", ""]);
    assert_eq!(texts(&read(b"", &[]).0), [""]);
    let (document, losses) = read(b"a sign that is none\x01, in enough text", &[]);
    assert_eq!(texts(&document), ["a sign that is none, in enough text"]);
    assert_eq!(losses.count(What::Character), 1);
}

#[test]
fn looks_of_letters() {
    let mut red = look(33, 20, 0, 12);
    red[14..20].copy_from_slice(&[0xff, 0xff, 0, 0, 0x80, 0]);
    let looks = looks(&[
        look(0, 20, 0, 12),
        look(6, 20, 1, 12),
        look(7, 20, 2 | 4, 0),
        look(8, 20, 8 | 16 | 32, 14),
        look(9, 3, 64, 12),
        look(10, 20, 32 | 64, 12),
        look(11, 20, 0, 12),
        red,
    ]);
    let (document, losses) = read(b"plain biogc, and more plain text red", &[(b"styl", 128, &looks)]);
    assert!(losses.is_empty());
    assert_eq!(font(&document), Some("Times"));
    let inlines = &paragraphs(&document)[0].inlines;
    let pieces: Vec<String> = inlines.iter().map(|inline| text(std::slice::from_ref(inline))).collect();
    assert_eq!(pieces, ["plain ", "b", "i", "o", "g", "c, and more plain text ", "red"]);
    let props = |at: usize| &inlines[at].props;
    assert!(props(0).is_empty() && props(5).is_empty());
    assert_eq!(props(1).bold, Some(true));
    assert_eq!((props(2).italic, props(2).underline), (Some(true), Some(Underline::Single)));
    assert_eq!((props(3).outline, props(3).shadow), (Some(true), Some(true)));
    assert_eq!((props(3).spacing, props(3).size), (Some(Length::points(-1)), Some(Length::points(14))));
    assert_eq!((props(4).font.as_deref(), props(4).spacing), (Some("Geneva"), Some(Length::points(1))));
    assert_eq!(props(6).color, Some(Color::Rgb(Rgb { red: 0xffff, green: 0, blue: 0x8000 })));
}

#[test]
fn looks_that_are_not_right() {
    // More than there are, in another order, and past the end.
    let mut wrong = looks(&[look(4, 20, 1, 12), look(0, 20, 0, 12), look(99, 3, 0, 9)]);
    wrong[1] = 7;
    let (document, losses) = read(b"one two", &[(b"styl", 128, &wrong)]);
    assert_eq!(texts(&document), ["one two"]);
    assert_eq!(paragraphs(&document)[0].inlines[1].props.bold, Some(true));
    assert_eq!(losses.count(What::Damage), 1);
    assert_eq!(texts(&read(b"one", &[(b"styl", 128, &[])]).0), ["one"]);
    // The looks have another number.
    let (document, losses) = read(b"one", &[(b"styl", 129, &looks(&[look(0, 20, 1, 12)]))]);
    assert!(losses.is_empty() && paragraphs(&document)[0].inlines[0].props.is_empty());
}

#[test]
fn fonts_and_signs() {
    // The first letters are of Chicago, which has signs for the menus; no font has the number 9999 everywhere.
    let chosen = looks(&[look(0, 0, 0, 12), look(6, 9999, 0, 12)]);
    let (document, losses) = read(b"Key: \x11 here", &[(b"styl", 128, &chosen)]);
    assert_eq!(texts(&document), ["Key: \u{2318} here"]);
    assert_eq!(font(&document), Some("Chicago"));
    assert_eq!(paragraphs(&document)[0].inlines[1].props.font.as_deref(), Some("Geneva"));
    assert_eq!((losses.count(What::Font), losses.count(What::Character)), (1, 0));
    // A font of signs.
    let (document, _) = read(b"a b", &[(b"styl", 128, &looks(&[look(0, 23, 0, 12)]))]);
    assert_eq!(texts(&document), ["\u{f061} \u{f062}"]);
}

#[test]
fn text_of_japan() {
    let text = b"\x82\xb1\x82\xcc\x82\xbd\x82\xd1\x82\xcd, Macintosh";
    let with = |font: u16| read(text, &[(b"styl", 128, &looks(&[look(0, font, 0, 12)]))]).0;
    // A font of Japan, one that is another there, and none.
    for document in [with(0x4000), with(1), read(text, &[]).0] {
        assert_eq!(texts(&document), ["このたびは, Macintosh"]);
        assert_eq!(font(&document), Some("Osaka"));
    }
    assert_eq!(texts(&with(20)), ["Ç±ÇÃÇΩÇ—ÇÕ, Macintosh"]);
    // Letters of the Macintosh that are none of Japan.
    let french = b"\x82a \x82a \x82a \x82a d\x8ej\x88 \x8et\x8e";
    assert_eq!(texts(&read(french, &[]).0), ["Ça Ça Ça Ça déjà été"]);
    assert_eq!(texts(&read(b"\x8e\x8e\x8e\x8e\x8e\x8e\x8e\x8e", &[]).0), ["éééééééé"]);
}

#[test]
fn pictures_in_their_room() {
    let (first, second) = (picture(40, 100), picture(16, 30));
    let pictures: [(&[u8; 4], u16, &[u8]); 3] =
        [(b"PICT", 1000, &first), (b"PICT", 1001, &second), (b"PICT", 1003, &first)];
    // Lines are 16 high, so the first picture needs two more than its own. There is a third place, but no picture for it.
    let (document, losses) = read(b"Title\r\xca\r\r \r\r\xcaBeside\r\rEnd\xca.", &pictures);
    assert!(losses.is_empty());
    assert_eq!(texts(&document), ["Title", "*", "", "Beside", "*", "", "End\u{a0}."]);
    let all = paragraphs(&document);
    assert_eq!(all[1].props.alignment, Some(Alignment::Center));
    assert_eq!(all[3].props.alignment, None);
    let InlineKind::Picture(placed) = &all[1].inlines[0].kind else { panic!("no picture") };
    assert_eq!((placed.height, placed.width), (Some(Length::points(40)), Some(Length::points(100))));
    assert_eq!(document.pictures.len(), 2);
    assert_eq!((document.pictures[0].kind, &document.pictures[0].data[..]), (PictureKind::Pict, &first[..]));
    // Text in the room ends it, and a picture without a size is none.
    let (document, _) = read(b"\xca\rText\r\r\rEnd", &pictures[..1]);
    assert_eq!(texts(&document), ["*", "Text", "", "", "End"]);
    let (document, losses) = read(b"\xcaText", &[(b"PICT", 1000, &picture(0, 9))]);
    assert_eq!(texts(&document), ["Text"]);
    assert_eq!(losses.count(What::Picture), 1);
}

#[test]
fn what_is_left_out() {
    let (_, losses) = read(b"text", &[(b"snd ", 10_000, b"sound"), (b"vers", 1, b"")]);
    assert_eq!(
        losses.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::Object, How::Dropped)]
    );
}

#[test]
fn what_a_file_is() {
    let limits = Limits::default();
    let file = |types: &[u8; 8], text: &[u8]| mac_binary(types, text, &[]);
    assert_eq!(kind(&file(b"ttrottxt", b"text")), Some(Kind::ReadOnly));
    assert_eq!(kind(&file(b"TEXTR*ch", b"text")), Some(Kind::Text));
    for other in [&file(b"APPLttxt", b"text")[..], b"text", b""] {
        assert_eq!(kind(other), None);
        assert_eq!(open(other, &limits), Err(Error::NotThisFormat));
    }
    // It says that it is a text.
    let data = file(b"TEXTttxt", b"\0\x01\x02\x03 and more");
    assert_eq!(open(&data, &limits), Err(Error::NotThisFormat));
    assert_eq!(File::parse(&data).map(|file| file.to_bytes()), Ok(data));
    let cut = &file(b"TEXTttxt", b"some text")[..132];
    let (document, losses) = open(cut, &limits).unwrap();
    assert_eq!((texts(&document), losses.count(What::Damage)), (vec!["some".into()], 1));
    let low = Limits { memory: 1000, ..limits };
    assert_eq!(open(&file(b"TEXTttxt", &[b'\r'; 500]), &low), Err(Error::Limit(Limit::Memory)));
}
