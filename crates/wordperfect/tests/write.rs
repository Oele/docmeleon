//! What a document becomes in a WordPerfect file.
//!
//! The codes are looked at as the file has them, by the places that the toolkit's description gives, and not only as our own reader
//! takes them: a fault that the reader has as well would not be seen.

mod build;

use build::{BOLD, ITALIC, UNDERLINE, fixed, text, wpu};
use docmeleon_core::{Color, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use docmeleon_wordperfect::{Code, File, Version, codes, read, version, write};

/// A file that was written.
struct Written {
    bytes: Vec<u8>,
    losses: Losses,
}

fn save(document: &Document) -> Written {
    let (file, losses) = write(document, &Limits::default()).expect("a file");
    Written { bytes: file.to_bytes(), losses }
}

/// Saves a document that has a place for all.
fn save_whole(document: &Document) -> Written {
    let written = save(document);
    assert!(written.losses.is_empty(), "{:?}", written.losses);
    written
}

impl Written {
    fn text(&self) -> Vec<u8> {
        let file = File::parse(&self.bytes).unwrap();
        let parts = file.parts(&Limits::default()).unwrap();
        assert_eq!(parts.damaged, 0);
        parts.text.to_vec()
    }

    fn packet(&self, kind: u16) -> Option<Vec<u8>> {
        let file = File::parse(&self.bytes).unwrap();
        file.parts(&Limits::default()).unwrap().packet(kind).map(<[u8]>::to_vec)
    }

    fn flow(&self) -> String {
        flow(&self.text())
    }

    /// The data of all codes of a group, one after another.
    fn data(&self, group: u8, which: u8) -> Vec<Vec<u8>> {
        data(&self.text(), group, which)
    }

    fn lost(&self) -> Vec<(What, How, u32)> {
        self.losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
    }
}

fn word(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn long(data: &[u8], at: usize) -> usize {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize
}

/// So many words from here on.
fn words(data: &[u8], at: usize, count: usize) -> Vec<u16> {
    (0..count).map(|i| word(data, at + 2 * i)).collect()
}

fn data(text: &[u8], group: u8, which: u8) -> Vec<Vec<u8>> {
    let of = |(_, code)| match code {
        Code::Group(g, w, data) if (g, w) == (group, which) => Some(data.to_vec()),
        _ => None,
    };
    codes(text).filter_map(of).collect()
}

/// What a text has one after another: its letters, `<0a>` for a code of one byte, `{c3 12}` for one of a fixed length with its bytes and
/// words, and `[d6.0]` for a group. What only says how text looks and stands from there on is left out: groups d0, d1, d3 and d9,
/// and whether single lines may stand alone.
fn flow(text: &[u8]) -> String {
    let mut all = String::new();
    for (_, code) in codes(text) {
        all += &match code {
            Code::Letters(letters) => String::from_utf8(letters.to_vec()).unwrap(),
            Code::Single(0x8a | 0x8b) | Code::Group(0xd0 | 0xd1 | 0xd3 | 0xd9, ..) => String::new(),
            Code::Single(byte) => format!("<{byte:02x}>"),
            Code::Fixed(code @ (0xc1 | 0xc2), data) => {
                let places: Vec<_> = data[1..].chunks(2).map(|pair| word(pair, 0).to_string()).collect();
                format!("{{{code:x} {:02x} {}}}", data[0], places.join(" "))
            }
            Code::Fixed(0xc6, data) => format!("{{c6 {} {}}}", word(data, 0), word(data, 2)),
            Code::Fixed(code, data) => {
                let bytes: Vec<_> = data.iter().map(u8::to_string).collect();
                format!("{{{code:x} {}}}", bytes.join(" "))
            }
            Code::Group(group, which, _) => format!("[{group:x}.{which}]"),
            Code::Stray(byte) => panic!("{byte:x} is no code"),
        };
    }
    all
}

/// What the document is made of: one section with these blocks.
fn document(blocks: Vec<Block>) -> Document {
    Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() }
}

fn paragraph(props: ParaProps, inlines: Vec<Inline>) -> Block {
    Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() })
}

fn plain(text: &str) -> Block {
    paragraph(ParaProps::default(), vec![Inline::text(text)])
}

fn looks(props: CharProps, text: &str) -> Inline {
    Inline { props, ..Inline::text(text) }
}

fn inline(kind: InlineKind) -> Inline {
    Inline::new(kind)
}

fn chars() -> CharProps {
    CharProps::default()
}

fn paras() -> ParaProps {
    ParaProps::default()
}

fn grey(byte: u8) -> Rgb {
    Rgb::from_bytes([byte; 3])
}

// The file.

/// The index as the file has it, place by place: of each packet the kind, the length and where it starts.
fn index(bytes: &[u8]) -> Vec<(u16, usize, usize)> {
    let (mut all, mut block) = (Vec::new(), 16);
    loop {
        // A block has five entries of ten bytes, of which the first is of the block itself.
        assert_eq!(words(bytes, block, 3), [0xfffb, 5, 50]);
        let entries = (1..5).map(|i| block + 10 * i);
        let entries = entries.map(|at| (word(bytes, at), long(bytes, at + 2), long(bytes, at + 6)));
        all.extend(entries.take_while(|entry| entry.0 != 0));
        match long(bytes, block + 6) {
            0 => return all,
            next => block = next,
        }
    }
}

#[test]
fn the_head_and_the_index() {
    let written = save_whole(&document(vec![plain("Hello")]));
    let bytes = &written.bytes;
    assert_eq!(version(bytes), Some(Version::V51));
    // A document of the program WordPerfect, of version 5.1, without a password.
    assert_eq!((&bytes[..4], &bytes[8..16]), (&b"\xffWPC"[..], &[1, 10, 0, 1, 0, 0, 0, 0][..]));
    let start = long(bytes, 4);
    assert_eq!(bytes[start..], written.text());

    let index = index(bytes);
    // Flags, the names of fonts, fonts, the printer, the first codes and pictures, which have to be the last.
    assert_eq!(index.iter().map(|entry| entry.0).collect::<Vec<_>>(), [6, 7, 15, 12, 3, 8]);
    // The data of a block stand between it and the next one, and the text after the last.
    let mut end = 16 + 50;
    for (i, &(kind, len, at)) in index.iter().enumerate() {
        end += if i == 4 { 50 } else { 0 };
        assert_eq!(at, end, "{kind}");
        end += len;
    }
    assert_eq!(end, start);
    // There are no pictures: only their number.
    assert_eq!((index[5].1, word(bytes, index[5].2)), (2, 0));
}

#[test]
fn an_empty_document() {
    let written = save_whole(&Document::default());
    assert_eq!(written.flow(), "");
    let written = save_whole(&document(vec![paragraph(paras(), Vec::new())]));
    assert_eq!(written.flow(), "");
}

#[test]
fn the_file_has_still_to_be_formatted() {
    let flags = save_whole(&document(vec![plain("a")])).packet(6).unwrap();
    assert_eq!(flags.len(), 16);
    // Bit 3 says so. Text and graphics are printed as well as can be, and `|` marks text that was changed.
    assert_eq!((flags[0], flags[1], word(&flags, 2)), (8, 0x33, u16::from(b'|')));
}

#[test]
fn what_the_document_says_of_itself() {
    let info = Info {
        title: Some("A title".into()),
        subject: Some("Subject".into()),
        author: Some("José".into()),
        keywords: Some("one, two".into()),
        comment: Some("First\nsecond".into()),
    };
    let written = save_whole(&Document { info: info.clone(), ..document(vec![plain("a")]) });
    assert_eq!(index(&written.bytes)[0].0, 1);
    let summary = written.packet(1).unwrap();
    // The date and the kind of document are not known. These and the name are as long as can be.
    let expected = text![
        format!("{:25}\0{:68}{:20}\0", "", "A title", ""),
        text!["Subject\0", "Jos", fixed(0xc0, &[41, 1]), "\0", "\0", "First\x0asecond\0", "\0", "one, two\0"],
        // The mark of version 5.1, when it was made, and the mark again.
        [0xff],
        [0; 10],
        [0xff],
    ];
    assert_eq!(summary, expected);

    let long = Info { title: Some("n".repeat(70)), subject: Some("日".into()), ..Info::default() };
    let written = save(&Document { info: long, ..document(vec![plain("a")]) });
    let summary = written.packet(1).unwrap();
    assert_eq!((&summary[26..94], summary[94]), (&[b'n'; 68][..], b' '));
    assert!(summary[115..].starts_with(b"?\0"));
    assert_eq!(written.lost(), [(What::Character, How::Replaced, 1), (What::Info, How::Approximated, 1)]);
}

// Characters.

#[test]
fn letters_and_other_characters() {
    let of = |text: &str| save_whole(&document(vec![plain(text)])).flow();
    let ascii: String = (' '..='~').filter(|&c| c != '-').collect();
    assert_eq!(of(&ascii), ascii);
    // The hyphen at which a line can end is a code, and the character is one where none ends. A hard space, a hyphen that is only
    // there at the end of a line, and a place where one can end.
    assert_eq!(of("a-b\u{2011}c\u{a0}d\u{ad}e\u{200b}f\u{2010}g"), "a<a9>b-c<a0>d<ac>e<93>f<a9>g");
    // By their number and their set: letters with accents, signs, and Greek.
    assert_eq!(of("é"), "{c0 41 1}");
    assert_eq!(of("“a” — •"), "{c0 32 4}a{c0 31 4} {c0 34 4} {c0 0 4}");
    assert_eq!(of("α"), "{c0 1 8}");
    // A loose accent is one with its letter.
    assert_eq!(of("caf e\u{301}!"), "caf {c0 41 1}!");
}

#[test]
fn characters_that_there_are_not() {
    // A space of another width is a space, and what is not seen is left out.
    let written = save(&document(vec![plain("a日b\u{1}c\u{2009}d\u{202f}e\u{200d}f")]));
    assert_eq!(written.flow(), "a?bc d<a0>ef");
    assert_eq!(written.lost(), [(What::Character, How::Dropped, 2), (What::Character, How::Replaced, 3)]);
}

#[test]
fn attributes_by_their_numbers() {
    let none = chars;
    for (number, props) in [
        (5, CharProps { position: Some(Position::Super), ..none() }),
        (6, CharProps { position: Some(Position::Sub), ..none() }),
        (7, CharProps { outline: Some(true), ..none() }),
        (ITALIC, CharProps { italic: Some(true), ..none() }),
        (9, CharProps { shadow: Some(true), ..none() }),
        (11, CharProps { underline: Some(Underline::Double), ..none() }),
        (BOLD, CharProps { bold: Some(true), ..none() }),
        (13, CharProps { strike: Some(Strike::Single), ..none() }),
        (UNDERLINE, CharProps { underline: Some(Underline::Single), ..none() }),
        (15, CharProps { capitals: Some(Capitals::Small), ..none() }),
    ] {
        let text = vec![Inline::text("a"), looks(props, "b"), Inline::text("c")];
        let written = save_whole(&document(vec![paragraph(paras(), text)]));
        assert_eq!(written.flow(), format!("a{{c3 {number}}}b{{c4 {number}}}c"));
    }
}

#[test]
fn attributes_end_in_the_other_order() {
    let bold = CharProps { bold: Some(true), ..chars() };
    let both = CharProps { italic: Some(true), ..bold.clone() };
    let italic = CharProps { italic: Some(true), ..chars() };
    let text = vec![looks(bold.clone(), "a"), looks(both.clone(), "b"), looks(bold, "c"), looks(both, "d")];
    let written = save_whole(&document(vec![
        paragraph(paras(), [text, vec![looks(italic, "e")]].concat()),
        plain("f"),
    ]));
    // Bold is around italics, so it cannot end before them, and they start anew.
    let expected = "{c3 12}a{c3 8}b{c4 8}c{c3 8}d{c4 8}{c4 12}{c3 8}e{c4 8}<0a>f";
    assert_eq!(written.flow(), expected);
}

#[test]
fn looks_that_there_are_not() {
    let color = Some(Color::Rgb(grey(200)));
    let of = |props: CharProps| {
        let written = save(&document(vec![paragraph(paras(), vec![looks(props, "Text")])]));
        let lost: Vec<_> = written.losses.iter().map(|loss| (loss.what, loss.how)).collect();
        (written.flow(), lost)
    };
    let format = |how| vec![(What::CharacterFormat, how)];
    let points = Some(Length::points(2));
    for (props, flow, lost) in [
        (CharProps { hidden: Some(true), ..chars() }, "Text", format(How::Dropped)),
        (CharProps { background: color, ..chars() }, "Text", format(How::Dropped)),
        (CharProps { spacing: points, ..chars() }, "Text", format(How::Dropped)),
        (CharProps { capitals: Some(Capitals::All), ..chars() }, "TEXT", format(How::Replaced)),
        (
            CharProps { strike: Some(Strike::Double), ..chars() },
            "{c3 13}Text{c4 13}",
            format(How::Approximated),
        ),
        (
            CharProps { underline: Some(Underline::Wave), ..chars() },
            "{c3 14}Text{c4 14}",
            format(How::Approximated),
        ),
        (
            CharProps { position: Some(Position::Raised(Length::points(-3))), ..chars() },
            "{c3 6}Text{c4 6}",
            format(How::Approximated),
        ),
        (
            CharProps { language: Some("ja-JP".into()), ..chars() },
            "Text",
            vec![(What::Language, How::Dropped)],
        ),
        (
            CharProps { language: Some("de-AT".into()), ..chars() },
            "Text",
            vec![(What::Language, How::Approximated)],
        ),
        // What is as WordPerfect has it anyway is no loss.
        (CharProps { hidden: Some(false), background: Some(Color::Auto), ..chars() }, "Text", Vec::new()),
    ] {
        assert_eq!(of(props.clone()), (flow.to_owned(), lost), "{props:?}");
    }
}

/// The name of a font tells mostly what its letters are like. Where it does not, the file has what the document says of it.
#[test]
fn families_of_fonts() {
    use FontFamily::*;
    let families =
        [("Odd", Swiss), ("Even", Roman), ("Square", Modern), ("Curly", Script), ("Tall", Decorative)];
    let font = |(name, family): (&str, FontFamily)| Font {
        name: name.into(),
        family,
        is_fixed: Some(family == Modern),
        other: None,
    };
    let look = |name: &str| CharProps { font: Some(name.into()), ..chars() };
    let names = families.iter().map(|(name, _)| *name).chain(["Arial", "Nobody says"]);
    let text = names.map(|name| looks(look(name), name)).collect();
    let mut document = document(vec![paragraph(paras(), text)]);
    document.fonts = families.map(font).into();
    // The name knows better than this.
    document.fonts.push(font(("Arial", Script)));
    let written = save_whole(&document);
    let again = read(&File::parse(&written.bytes).unwrap(), &Limits::default()).unwrap().0;
    assert_eq!(again.fonts, families.map(font));
}

#[test]
fn fonts_and_their_list() {
    let times = CharProps { font: Some("Times New Roman".into()), size: Some(Length::points(10)), ..chars() };
    let large = CharProps { size: Some(Length::points(24)), ..times.clone() };
    let of = vec![Inline::text("a"), looks(times.clone(), "b"), looks(large, "c"), looks(times, "d")];
    let written = save_whole(&document(vec![paragraph(paras(), of)]));
    // Each name once, with a zero after it.
    assert_eq!(written.packet(7).unwrap(), b"Courier\0Times New Roman\0");
    let list = written.packet(15).unwrap();
    let fonts: Vec<_> = list.chunks(86).collect();
    // The place of the name, how high its letters are and the size in 3600ths of an inch, whether all are as wide, and its weight.
    let about: Vec<_> =
        fonts.iter().map(|font| (word(font, 18), word(font, 23), word(font, 47), font[49])).collect();
    assert_eq!(about, [(0, 600, 600, 0x40), (8, 500, 500, 0x50), (8, 1200, 1200, 0x50)]);
    // The letters of Courier are as wide as 12 points ask: a tenth of an inch in 1/1200 inch.
    assert_eq!(word(fonts[0], 25), 120);
    // None has another font for an attribute.
    assert!(fonts.iter().all(|font| font[50..].iter().all(|&byte| byte == 0xff)));

    // The first code is for the font that the text starts with. Each has what was before it, and what the list has.
    let codes = written.data(0xd1, 1);
    let numbers: Vec<_> = codes.iter().map(|data| (data[0], data[25])).collect();
    assert_eq!(numbers, [(0, 0), (0, 1), (1, 2), (2, 1), (1, 0)]);
    for data in &codes {
        let font = fonts[usize::from(data[25])];
        assert_eq!((data.len(), &data[1..25], &data[26..28]), (31, &font[23..47], &font[21..23]));
        assert_eq!(data[28..], font[47..50]);
    }
    // They are known by a number that is not nothing: that would be the font that a printer starts with.
    let checks: Vec<_> = fonts.iter().map(|font| word(font, 21)).collect();
    assert!(checks.iter().all(|&check| check != 0) && checks[0] != checks[1] && checks[1] != checks[2]);

    // The printer's packet has that of the start of the document too.
    let printer = written.packet(12).unwrap();
    assert_eq!((printer.len(), &printer[50..74]), (90, &fonts[0][23..47]));
    assert_eq!(printer[87..], fonts[0][47..50]);
}

#[test]
fn the_most_used_style_is_the_start() {
    let chars = CharProps { font: Some("Helvetica".into()), size: Some(Length::points(9)), ..chars() };
    let paras = ParaProps { alignment: Some(Alignment::Justify), ..paras() };
    let style = Style { name: "Body".into(), chars, paras, ..Style::default() };
    let of_style = |text: &str| match plain(text) {
        Block::Paragraph(p) => Block::Paragraph(Paragraph { style: Some(StyleId(0)), ..p }),
        other => other,
    };
    let blocks = vec![of_style("a"), of_style("b")];
    let written = save(&Document { styles: vec![style], ..document(blocks) });
    assert_eq!(written.packet(7).unwrap(), b"Helvetica\0");
    // The style itself is not in the file: its text looks as it says.
    assert_eq!(written.lost(), [(What::Style, How::Replaced, 1)]);
    let first = written.packet(3).unwrap();
    assert_eq!(data(&first, 0xd0, 6)[0][1], 1);
    assert_eq!((flow(&first), written.flow()), (String::new(), "a<0a>b".to_owned()));
    // What holds before the text is not said again for each paragraph.
    assert_eq!((written.data(0xd1, 1).len(), written.data(0xd0, 6).len()), (1, 0));
}

#[test]
fn more_fonts_than_a_code_can_count() {
    let of = |i: usize| CharProps { font: Some(format!("Font {i}").into()), ..chars() };
    let text = (0..300).map(|i| looks(of(i), "a")).collect();
    let written = save(&document(vec![paragraph(paras(), text)]));
    assert_eq!(written.packet(15).unwrap().len(), 256 * 86);
    // The first is Courier, and 45 have no place.
    assert_eq!(written.lost(), [(What::Font, How::Replaced, 45)]);
    assert!(written.data(0xd1, 1).iter().all(|data| data.len() == 31));

    let named = CharProps { font: Some("Kōzuka".into()), ..chars() };
    let written = save(&document(vec![paragraph(paras(), vec![looks(named, "a")])]));
    assert_eq!(written.packet(7).unwrap(), b"Courier\0K?zuka\0");
    assert_eq!(written.lost(), [(What::Font, How::Approximated, 1)]);
}

#[test]
fn colors_languages_and_what_is_underlined() {
    let color = CharProps { color: Some(Color::Rgb(Rgb::from_bytes([200, 100, 50]))), ..chars() };
    let dutch = CharProps { language: Some("nl-NL".into()), ..chars() };
    let words_only = CharProps { underline: Some(Underline::Words), ..chars() };
    let all = CharProps { underline: Some(Underline::Single), ..chars() };
    let text = vec![looks(color, "a"), looks(dutch, "b"), looks(words_only, "c d"), looks(all, "e f")];
    let written = save_whole(&document(vec![paragraph(paras(), text)]));
    // What was, and what is from here on.
    assert_eq!(written.data(0xd1, 0), [[0, 0, 0, 200, 100, 50], [200, 100, 50, 0, 0, 0]]);
    assert_eq!(written.data(0xd3, 17), [*b"USNL"]);
    // Bit 0 underlines spaces, and bit 1 tabs.
    let modes: Vec<_> = written.data(0xd3, 1).iter().map(|data| data[1]).collect();
    assert_eq!(modes, [3, 0, 3]);
    assert_eq!(written.flow(), "ab{c3 14}c de f{c4 14}");
}

// Paragraphs.

/// The last of the codes of a group that say something else than what held, from its new part on.
fn changes(written: &Written, group: u8, which: u8, from: usize, count: usize) -> Vec<Vec<u16>> {
    written.data(group, which).iter().map(|data| words(data, from, count)).collect()
}

/// A paragraph with these properties, and then one without any.
fn with_plain(props: ParaProps) -> Written {
    save(&document(vec![paragraph(props, vec![Inline::text("Text")]), plain("next"), plain("last")]))
}

const INDENTED: &str = "Text{c6 9000 1800}<0a>next<0a>last";

#[test]
fn along_the_edges() {
    for (alignment, number) in
        [(Alignment::Justify, 1), (Alignment::Center, 2), (Alignment::Right, 3), (Alignment::Left, 0)]
    {
        let written = with_plain(ParaProps { alignment: Some(alignment), ..paras() });
        assert_eq!((written.lost(), written.flow()), (Vec::new(), "Text<0a>next<0a>last".to_owned()));
        let codes: Vec<_> = written.data(0xd0, 6).iter().map(|data| data[1]).collect();
        // The usual one is said once at the start, since a user may have set another.
        let expected = if number == 0 { vec![0] } else { vec![number, 0] };
        assert_eq!(codes, expected, "{alignment:?}");
    }
}

#[test]
fn indents_go_from_stop_to_stop() {
    let left = |points: i64| ParaProps { left: Some(Length::points(points)), ..paras() };
    // By how much the text goes in, where it starts, and where the indent is: all in 1/1200 inch, from the edge of the paper.
    // Before the return stands between what the text stood.
    let written = with_plain(left(36));
    assert_eq!(
        (written.lost(), written.flow()),
        (Vec::new(), format!("{{c2 00 600 1800 1800 0}}{INDENTED}"))
    );
    let written = with_plain(left(72));
    let expected = "{c2 00 600 1800 1800 0}{c2 00 600 2400 2400 0}Text{c6 9000 2400}<0a>next<0a>last";
    assert_eq!((written.lost(), written.flow()), (Vec::new(), expected.to_owned()));
    // As much at both sides.
    let written = with_plain(ParaProps { right: Some(Length::points(36)), ..left(36) });
    let expected = "{c2 01 600 1800 1800 0}Text{c6 8400 1800}<0a>next<0a>last";
    assert_eq!((written.lost(), written.flow()), (Vec::new(), expected.to_owned()));
    // The margins of the pages stay as they are, and so do the stops.
    assert_eq!((written.data(0xd0, 1).len(), written.data(0xd0, 4).len()), (0, 0));
}

#[test]
fn indents_that_only_margins_can_give() {
    let left = |points: i64| ParaProps { left: Some(Length::points(points)), ..paras() };
    let right = |points: i64| ParaProps { right: Some(Length::points(points)), ..paras() };
    for (props, margins) in [
        // At the right only, where no stop is, out of the text, and so far that it takes too many codes.
        (right(36), [1200, 1800]),
        (left(45), [1950, 1200]),
        (left(-36), [600, 1200]),
        (right(-36), [1200, 600]),
        (left(360), [7200, 1200]),
    ] {
        let written = with_plain(props.clone());
        assert_eq!((written.lost(), written.flow()), (Vec::new(), "Text<0a>next<0a>last".to_owned()));
        // First as at the start of the file, then this, and back.
        let codes = changes(&written, 0xd0, 1, 0, 4);
        let [l, r] = margins;
        assert_eq!(codes[codes.len() - 2..], [[1200, 1200, l, r], [l, r, 1200, 1200]], "{props:?}");
    }
    // It does not go off the paper, and leaves room for text.
    for (props, margins) in [(left(-100), [0, 1200]), (left(600), [8700, 1200])] {
        let written = with_plain(props);
        assert_eq!(written.lost(), [(What::ParagraphFormat, How::Approximated, 1)]);
        assert!(changes(&written, 0xd0, 1, 4, 2).contains(&margins.to_vec()));
    }
}

#[test]
fn first_lines() {
    let hanging =
        ParaProps { left: Some(Length::points(36)), first_line: Some(Length::points(-36)), ..paras() };
    let of = vec![Inline::text("1."), inline(InlineKind::Tab), Inline::text("Text")];
    let written = save_whole(&document(vec![paragraph(hanging, of), plain("next"), plain("last")]));
    // An indent, back over it, and a tab to where the other lines start.
    let expected = format!("{{c2 00 600 1800 1800 0}}{{c1 80 1200 1200 0}}1.{{c1 02 1800 1800 0}}{INDENTED}");
    assert_eq!(written.flow(), expected);

    // Out of the text, with no indent to go back over.
    let written = with_plain(ParaProps { first_line: Some(Length::points(-36)), ..paras() });
    assert_eq!(written.lost(), []);
    assert_eq!(written.flow(), "{c1 80 600 600 0}Text<0a>next<0a>last");

    // Further in it starts only by a tab.
    let written = with_plain(ParaProps { first_line: Some(Length::points(36)), ..paras() });
    assert_eq!(written.lost(), [(What::ParagraphFormat, How::Approximated, 1)]);
    assert_eq!(written.flow(), "{c1 02 1800 1800 0}Text<0a>next<0a>last");
}

fn stop(points: i64, kind: TabKind, leader: TabLeader) -> TabStop {
    TabStop { position: Length::points(points), kind, leader }
}

#[test]
fn tab_stops() {
    use TabKind::{Center, Decimal, Left, Right};
    let tabs = vec![
        stop(45, Left, TabLeader::None),
        stop(90, Center, TabLeader::None),
        stop(150, Right, TabLeader::Dots),
        stop(300, Decimal, TabLeader::None),
    ];
    let written = with_plain(ParaProps { tabs: Some(tabs), ..paras() });
    assert_eq!(written.lost(), []);
    let codes = written.data(0xd0, 4);
    assert_eq!((codes.len(), codes[0].len()), (2, 204));
    // Forty places as they were with a nibble for the kind of each, forty as they are, and the margins that they go along with.
    let was = words(&codes[0], 0, 40);
    assert_eq!((was[0], was[28], was[29]), (0, 28 * 600, 0xffff));
    let places = words(&codes[0], 100, 40);
    let used: Vec<_> = places.iter().copied().take_while(|&place| place != 0xffff).collect();
    // The left edge and its own, and then those at each half inch after them.
    let expected = [1200, 1950, 2700, 3700, 6200, 6600, 7200, 7800, 8400, 9000];
    assert_eq!(used, expected);
    assert!(places[used.len()..].iter().all(|&place| place == 0xffff));
    // The first of two is the upper nibble: 1 in the middle, 2 right, 3 decimal, and 4 more with dots.
    assert_eq!(codes[0][180..184], [0x00, 0x16, 0x30, 0]);
    // The usual ones go along with the margin, and these stay in their places.
    assert_eq!(words(&codes[0], 200, 2), [1200, 0xffff]);
    // The next paragraph has one at each half inch again.
    assert_eq!(words(&codes[1], 0, 40), places);
    assert_eq!(words(&codes[1], 100, 15), [&was[2..16], &[0xffff]].concat());
}

#[test]
fn tab_stops_that_there_are_not() {
    let of = |tab: TabStop| with_plain(ParaProps { tabs: Some(vec![tab]), ..paras() }).lost();
    let lost = |how| vec![(What::ParagraphFormat, how, 1)];
    assert_eq!(of(stop(45, TabKind::Bar, TabLeader::None)), lost(How::Dropped));
    assert_eq!(of(stop(45, TabKind::Left, TabLeader::Hyphens)), lost(How::Approximated));
    // Only forty have a place.
    let tabs: Vec<_> = (1..=60).map(|n| stop(7 * n, TabKind::Left, TabLeader::None)).collect();
    let written = with_plain(ParaProps { tabs: Some(tabs), ..paras() });
    let places = words(&written.data(0xd0, 4)[0], 100, 40);
    assert!(places.is_sorted() && places[39] < 0xffff, "{places:?}");
    assert_eq!(written.lost(), lost(How::Approximated));
    // None at all.
    let none = Document { default_tab: Some(Length::ZERO), ..document(vec![plain("a")]) };
    let codes = save_whole(&none).data(0xd0, 4);
    assert_eq!(words(&codes[0], 100, 40)[1..], [0xffff; 39]);
}

#[test]
fn tabs_by_the_kind_of_their_stop() {
    use TabKind::{Center, Decimal, Left, Right};
    let of = |kind, leader, text: &str| {
        let props = ParaProps { tabs: Some(vec![stop(180, kind, leader)]), ..paras() };
        let tab = || inline(InlineKind::Tab);
        // The letters of Courier in 12 points are 120 wide each.
        let of = vec![tab(), Inline::text(text), tab(), Inline::text("z")];
        let flow = save_whole(&document(vec![paragraph(props, of)])).flow();
        flow.strip_suffix("{c1 02 4800 4800 0}z").expect(&flow).to_owned()
    };
    // The stop is at 1200 + 3000. Bit 1 says that the tab changes with it. Text starts where the tab goes to.
    assert_eq!(of(Left, TabLeader::None, "ab"), "{c1 02 4200 4200 0}ab");
    assert_eq!(of(Left, TabLeader::Dots, "ab"), "{c1 12 4200 4200 0}ab");
    // Around the stop and before it; such text has a code at its end.
    assert_eq!(of(Center, TabLeader::None, "ab"), "{c1 ca 4080 4200 0}ab<83>");
    assert_eq!(of(Right, TabLeader::None, "ab"), "{c1 4a 3960 4200 0}ab<83>");
    assert_eq!(of(Right, TabLeader::Dots, "ab"), "{c1 5a 3960 4200 0}ab<83>");
    // Here it ends at the decimal point.
    assert_eq!(of(Decimal, TabLeader::None, "12.5"), "{c1 42 3960 4200 0}12<83>.5");
    assert_eq!(of(Decimal, TabLeader::None, "12"), "{c1 42 3960 4200 0}12<83>");
    // At the end of the paragraph too, and where nothing comes after the tab.
    let props = ParaProps { tabs: Some(vec![stop(180, Right, TabLeader::None)]), ..paras() };
    let written = save_whole(&document(vec![paragraph(props, vec![inline(InlineKind::Tab)]), plain("next")]));
    assert_eq!(written.flow(), "{c1 4a 4200 4200 0}<83><0a>next");
}

#[test]
fn from_line_to_line() {
    let with = |spacing| with_plain(ParaProps { line_spacing: Some(spacing), ..paras() });
    // One line and a half: the upper byte has the lines, the lower one 256ths.
    let written = with(LineSpacing::Multiple(Lines::new(3, 2)));
    assert_eq!(written.lost(), []);
    assert_eq!(written.data(0xd0, 2), [[0, 1, 0x80, 1], [0x80, 1, 0, 1]]);
    // A height of its own, of 14 points; 0 is as high as the letters are.
    let written = with(LineSpacing::Exactly(Length::points(14)));
    assert_eq!(written.lost(), []);
    let heights = changes(&written, 0xd0, 0, 0, 2);
    assert_eq!(heights, [[0, 233], [233, 0]]);
    // The letters are higher than this, and lower than that.
    let written = with(LineSpacing::AtLeast(Length::points(10)));
    assert_eq!((written.lost(), written.data(0xd0, 0).len()), (Vec::new(), 0));
    let written = with(LineSpacing::AtLeast(Length::points(14)));
    assert_eq!(written.lost(), [(What::ParagraphFormat, How::Approximated, 1)]);
    assert_eq!(changes(&written, 0xd0, 0, 0, 2), heights);
}

#[test]
fn room_between_paragraphs() {
    let of = |above: i64, below: i64, text: &str| {
        let props =
            ParaProps { above: Some(Length::points(above)), below: Some(Length::points(below)), ..paras() };
        paragraph(props, vec![Inline::text(text)])
    };
    let written = save_whole(&document(vec![of(0, 6, "a"), of(12, 0, "b"), of(0, 0, "c")]));
    // What a soft and a hard return add to their line, as it was and as it is. A hard one has all that is between two paragraphs.
    assert_eq!(changes(&written, 0xd9, 5, 0, 4), [[0, 0, 0, 300], [0, 300, 0, 0]]);
    assert_eq!(written.flow(), "a<0a>b<0a>c");

    // Above the first line of a document is nothing that could have it: that line itself is further down.
    let written = save_whole(&document(vec![of(12, 0, "a"), of(0, 0, "b")]));
    assert_eq!(written.data(0xd3, 6), [[0, 0, 0, 200, 0]]);

    // None between two of the same style, if both say so.
    let list = |text: &str| {
        let Block::Paragraph(mut p) = of(6, 6, text) else { unreachable!() };
        (p.props.above, p.props.none_between_same) = (None, Some(true));
        Block::Paragraph(p)
    };
    let written = save_whole(&document(vec![list("a"), list("b"), plain("c")]));
    assert_eq!(changes(&written, 0xd9, 5, 0, 4), [[0, 0, 0, 100], [0, 100, 0, 0]]);
}

#[test]
fn lines_that_stay_together() {
    let with_next = ParaProps { keep_with_next: Some(true), ..paras() };
    let together = ParaProps { keep_together: Some(true), ..paras() };
    let of = |props: &ParaProps, text: &str| paragraph(props.clone(), vec![Inline::text(text)]);
    // On is 0 and off is 1; what is kept ends after its hard return.
    let blocks = vec![plain("a"), of(&with_next, "b"), of(&with_next, "c"), plain("d"), plain("e")];
    let written = save_whole(&document(blocks));
    assert_eq!(written.flow(), "a<0a>{c5 0 0 0}b<0a>c<0a>d<0a>{c5 1 0 0}e");
    let written = save_whole(&document(vec![plain("a"), of(&together, "b"), plain("c")]));
    assert_eq!(written.flow(), "a<0a>{c5 0 0 0}b<0a>{c5 1 0 0}c");
    // Not with what is on another page anyway, or not there.
    let new_page = ParaProps { page_break_before: Some(true), ..paras() };
    let written = save_whole(&document(vec![of(&with_next, "a"), of(&new_page, "b"), of(&with_next, "c")]));
    assert_eq!(written.flow(), "a<0c>b<0a>c");

    // In columns the code for the end has another number.
    let section = Section {
        columns: Columns { count: 2, ..Columns::default() },
        blocks: vec![of(&together, "a"), plain("b")],
        ..Section::default()
    };
    let written = save_whole(&Document { sections: vec![section], ..Document::default() });
    assert_eq!(written.flow(), "[d2.1]<87>{c5 0 0 0}a<0a>{c5 3 0 0}b");
}

#[test]
fn single_lines() {
    let count = |written: &Written, byte: u8| {
        codes(&written.text()).filter(|(_, code)| *code == Code::Single(byte)).count()
    };
    let written = with_plain(ParaProps { widow_control: Some(true), ..paras() });
    // The text starts with what most paragraphs have.
    assert_eq!((count(&written, 0x8a), count(&written, 0x8b)), (1, 1));
    assert_eq!(written.lost(), []);
}

#[test]
fn what_a_paragraph_has_no_place_for() {
    let level = with_plain(ParaProps { outline_level: Some(1), ..paras() });
    assert_eq!(level.lost(), [(What::ParagraphFormat, How::Dropped, 1)]);
    let right_to_left = with_plain(ParaProps { right_to_left: Some(true), ..paras() });
    assert_eq!(right_to_left.lost(), [(What::ParagraphFormat, How::Dropped, 1)]);
    let own = Own { format: "other", key: "k", data: b"x"[..].into() };
    let of = Paragraph { own: vec![own.clone()], ..Paragraph::default() };
    let document = Document { own: vec![own], ..document(vec![Block::Paragraph(of)]) };
    assert_eq!(save(&document).lost(), [(What::Own, How::Dropped, 2)]);
}

#[test]
fn a_line_that_ends_in_a_paragraph() {
    let props = ParaProps {
        left: Some(Length::points(36)),
        first_line: Some(Length::points(-36)),
        below: Some(Length::points(12)),
        ..paras()
    };
    let of = vec![Inline::text("a"), inline(InlineKind::LineBreak), Inline::text("b")];
    let written = save(&document(vec![paragraph(props, of), plain("c")]));
    assert_eq!(written.lost(), [(What::ParagraphFormat, How::Approximated, 1)]);
    // There is only one hard return. What comes after it stands as the rest of the paragraph does, and only the end has room below.
    let indent = "{c2 00 600 1800 1800 0}";
    let expected =
        format!("{indent}{{c1 80 1200 1200 0}}a{{c6 9000 1800}}<0a>{indent}b{{c6 9000 1800}}<0a>c");
    assert_eq!(written.flow(), expected);
    assert_eq!(changes(&written, 0xd9, 5, 0, 4), [[0, 0, 0, 200], [0, 200, 0, 0]]);
}

// Pages.

#[test]
fn new_pages() {
    let new_page = ParaProps { page_break_before: Some(true), ..paras() };
    let of = |text: &str| paragraph(new_page.clone(), vec![Inline::text(text)]);
    // The code is there instead of a hard return, and the first page needs none.
    assert_eq!(save_whole(&document(vec![of("a"), plain("b"), of("c")])).flow(), "a<0a>b<0c>c");
    let inside = vec![Inline::text("a"), inline(InlineKind::Break(Break::Page)), Inline::text("b")];
    let written = save(&document(vec![paragraph(paras(), inside)]));
    assert_eq!(written.flow(), "a<0c>b");
    assert_eq!(written.lost(), [(What::ParagraphFormat, How::Approximated, 1)]);
    // At the start of a paragraph it parts nothing, and at the end its last line is on the new page.
    let start = vec![inline(InlineKind::Break(Break::Page)), Inline::text("b")];
    let end = vec![Inline::text("b"), inline(InlineKind::Break(Break::Page))];
    assert_eq!(save_whole(&document(vec![plain("a"), paragraph(paras(), start)])).flow(), "a<0c>b");
    assert_eq!(save_whole(&document(vec![paragraph(paras(), end), plain("c")])).flow(), "b<0c><0a>c");
}

fn section(start: SectionStart, text: &str) -> Section {
    Section { start, blocks: vec![plain(text)], ..Section::default() }
}

fn sections(sections: Vec<Section>) -> Document {
    Document { sections, ..Document::default() }
}

#[test]
fn how_sections_start() {
    use SectionStart::{Continuous, EvenPage, OddPage, Page};
    let written = save_whole(&sections(
        [Page, Page, Continuous, OddPage, EvenPage].map(|start| section(start, "a")).into(),
    ));
    assert_eq!(written.flow(), "a<0c>a<0a>a<0c>a<0c>a");
    // 1 for an odd page and 0 for an even one, after the number of the page before.
    let sides: Vec<_> = written.data(0xd3, 7).iter().map(|data| (data.len(), data[2])).collect();
    assert_eq!(sides, [(3, 1), (3, 0)]);

    let numbered = Section { first_page: Some(300), ..section(Page, "a") };
    let codes = save_whole(&sections(vec![numbered])).data(0xd3, 4);
    // The old number, the new one, and what kind of number each is: Arabic.
    assert_eq!((codes.len(), codes[0].len(), word(&codes[0], 2), &codes[0][4..]), (1, 6, 300, &[0, 0][..]));
}

#[test]
fn columns() {
    use Break::{Column, Page};
    let kinds = |of: &[Option<Break>]| {
        let inlines = of.iter().map(|kind| match kind {
            Some(kind) => inline(InlineKind::Break(*kind)),
            None => Inline::text("a"),
        });
        paragraph(paras(), inlines.collect())
    };
    let columns = Columns { count: 3, ..Columns::default() };
    let first =
        Section { columns, blocks: vec![plain("a"), kinds(&[Some(Column), None])], ..Section::default() };
    let second = section(SectionStart::Continuous, "b");
    let written = save_whole(&sections(vec![first.clone(), second]));
    // Off comes after the return of the last line.
    assert_eq!(written.flow(), "[d2.1]<87>a<0c>a<0a><88>b");
    let codes = written.data(0xd2, 1);
    assert_eq!((codes.len(), codes[0].len()), (1, 194));
    // How many, with no bit for those that are next to each other, and the edges of each from the edge of the paper.
    assert_eq!(codes[0][97], 3);
    assert_eq!(words(&codes[0], 98, 8), [1200, 3400, 4000, 6200, 6800, 9000, 0, 0]);

    // A new page in columns has the code for a new column if they do not end before it.
    let first = Section { blocks: vec![plain("a"), kinds(&[Some(Page), None])], ..first };
    assert_eq!(save_whole(&sections(vec![first])).flow(), "[d2.1]<87>a<88><0c><87>a");

    // A break of columns is one of pages where there are none.
    let written = save_whole(&document(vec![plain("a"), kinds(&[Some(Column), None])]));
    assert_eq!(written.flow(), "a<0c>a");
}

#[test]
fn what_pages_have_no_place_for() {
    let two = Columns { count: 2, line: true, ..Columns::default() };
    let written = save(&sections(vec![Section { columns: two, ..section(SectionStart::Page, "a") }]));
    assert_eq!(written.lost(), [(What::Section, How::Dropped, 1)]);
    let many = Columns { count: 30, gap: Length::points(6), ..Columns::default() };
    let written = save(&sections(vec![Section { columns: many, ..section(SectionStart::Page, "a") }]));
    assert_eq!(written.lost(), [(What::Section, How::Approximated, 1)]);
    assert_eq!(written.data(0xd2, 1)[0][97], 24);
    // The gutter is part of the margin.
    let page = Page { gutter: Length::points(18), ..Page::default() };
    let written = save(&sections(vec![Section { page, ..section(SectionStart::Page, "a") }]));
    assert_eq!(written.lost(), [(What::Section, How::Approximated, 1)]);
    assert_eq!(words(&written.data(0xd0, 1)[0], 4, 2), [1500, 1200]);
    let written = save(&Document { mirrored_margins: true, ..document(vec![plain("a")]) });
    assert_eq!(written.lost(), [(What::Section, How::Dropped, 1)]);
}

#[test]
fn paper_and_margins() {
    let points = Length::points;
    let page = |width, height, top| Page {
        width: points(width),
        height: points(height),
        margins: Sides { top: points(top), right: points(54), bottom: points(90), left: points(108) },
        ..Page::default()
    };
    let first = Section { page: page(612, 792, 72), ..section(SectionStart::Page, "a") };
    let wide = Section { page: page(842, 595, 36), ..section(SectionStart::Continuous, "b") };
    let written = save_whole(&sections(vec![first, wide]));
    // Other paper starts a page, whatever the section says.
    assert_eq!(written.flow(), "a<0c>b");
    let codes = written.data(0xd0, 11);
    assert_eq!(codes.len(), 2);
    for (data, [height, width], is_wide) in [(&codes[0], [13_200, 10_200], 0), (&codes[1], [9917, 14_033], 1)]
    {
        // As it was asked for and as it is, each with its kind and an empty name, and whether it lies on its side. Before these, all
        // as it was, and after them nothing about labels.
        assert_eq!(data.len(), 243);
        assert_eq!((words(data, 95, 2), data[99], data[100]), (vec![height, width], 1, 0));
        assert_eq!((words(data, 142, 2), data[146], data[147]), (vec![height, width], 1, 0));
        assert_eq!(data[189], is_wide);
        assert!(data[190..].iter().all(|&byte| byte == 0));
    }
    assert_eq!(words(&codes[1], 0, 2), [13_200, 10_200]);
    // The top and the bottom; at the left and the right only once, since they stay the same.
    assert_eq!(changes(&written, 0xd0, 5, 4, 2), [[1200, 1500], [600, 1500]]);
    assert_eq!(changes(&written, 0xd0, 1, 4, 2), [[1800, 900]]);
}

/// Pages with room for a line above and below their text: 200 for the line and 200 between it and the text.
fn banded() -> Page {
    Page { header: Length::points(48), footer: Length::points(48), ..Page::default() }
}

fn one(text: &str) -> Option<Vec<Block>> {
    Some(vec![plain(text)])
}

/// Of each header and footer which it is, on what pages it is, how high it is and its text, in the order of the codes.
fn bands(written: &Written) -> Vec<(u8, u8, u16, String)> {
    let text = written.text();
    let of = |(_, code)| match code {
        Code::Group(0xd5, which, data) => {
            // What was before has seven bytes, and one that ends has no more than its pages and its height.
            let text = data.get(18..).map(flow).unwrap_or_default();
            assert!(data.len() == 14 || data[14..18] == [0; 4]);
            Some((which, data[7], word(data, 8), text))
        }
        _ => None,
    };
    codes(&text).filter_map(of).collect()
}

#[test]
fn headers_and_footers() {
    let number = Inline::new(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }));
    let footer = vec![paragraph(paras(), vec![Inline::text("Page "), number])];
    let first = Section {
        page: banded(),
        headers: Bands { other: one("Head"), ..Bands::default() },
        footers: Bands { other: Some(footer), ..Bands::default() },
        ..section(SectionStart::Page, "a")
    };
    let same = Section { page: banded(), ..section(SectionStart::Page, "b") };
    let other = Section {
        headers: Bands { other: one("New"), ..Bands::default() },
        footers: Bands { other: Some(Vec::new()), ..Bands::default() },
        ..Section { page: banded(), ..section(SectionStart::Page, "c") }
    };
    let written = save_whole(&sections(vec![first, same, other]));
    // Header A is 0 and footer A is 2; 1 is for all pages, and 0 for one that ends. A section without its own has those before it.
    let expected = [
        (0, 1, 200, "Head".to_owned()),
        (2, 1, 200, "Page <02>".to_owned()),
        (0, 1, 200, "New".to_owned()),
        (2, 0, 0, String::new()),
    ];
    assert_eq!(bands(&written), expected);
    assert_eq!(written.flow(), "[d5.0][d5.2]a<0c>b<0c>[d5.0][d5.2]c");
    // The margins of the pages are where headers start and footers end.
    assert_eq!(changes(&written, 0xd0, 5, 4, 2), [[800, 800], [800, 1200]]);
}

#[test]
fn headers_of_odd_and_even_and_first_pages() {
    let headers = Bands { other: one("Odd"), even: one("Even"), first: None };
    let of = Section { page: banded(), headers, ..section(SectionStart::Page, "a") };
    let written = save_whole(&Document { even_pages_differ: true, ..sections(vec![of]) });
    // Header A on odd pages and header B on even ones.
    assert_eq!(bands(&written), [(0, 2, 200, "Odd".to_owned()), (1, 4, 200, "Even".to_owned())]);

    // The header of the first page is there first, and that of the others after the first of the text.
    let of = Section {
        page: banded(),
        first_page_differs: true,
        headers: Bands { other: one("Others"), even: None, first: one("First") },
        blocks: vec![plain("a"), plain("b")],
        ..Section::default()
    };
    let written = save_whole(&sections(vec![of.clone()]));
    assert_eq!(bands(&written), [(0, 1, 200, "First".to_owned()), (0, 1, 200, "Others".to_owned())]);
    assert_eq!(written.flow(), "[d5.0]a<0a>[d5.0]b");
    // With one paragraph there is no place for it.
    let written = save(&sections(vec![Section { blocks: vec![plain("a")], ..of }]));
    assert_eq!(written.lost(), [(What::Header, How::Dropped, 1)]);
}

#[test]
fn room_for_headers() {
    let of = |header: i64, lines: usize| {
        let lines = (0..lines).map(|_| plain("Line")).collect();
        let page = Page { header: Length::points(header), ..Page::default() };
        let headers = Bands { other: Some(lines), ..Bands::default() };
        save(&sections(vec![Section { page, headers, ..section(SectionStart::Page, "a") }]))
    };
    // There is more room than it takes: the text stays where it is, and the header is lower.
    let written = of(36, 1);
    assert_eq!(written.lost(), [(What::Header, How::Approximated, 1)]);
    assert_eq!((bands(&written)[0].2, changes(&written, 0xd0, 5, 4, 2)), (200, vec![vec![800, 1200]]));
    // It is higher than its room: it stays where it is, and the text starts below it.
    let written = of(36, 6);
    assert_eq!(written.lost(), []);
    assert_eq!((bands(&written)[0].2, changes(&written, 0xd0, 5, 4, 2)), (1200, vec![vec![600, 1200]]));
}

// Notes.

fn noted(kind: NoteKind, text: &str) -> Note {
    let of = vec![inline(InlineKind::NoteNumber), Inline::text(text)];
    Note { kind, blocks: vec![paragraph(paras(), of)], ..Note::default() }
}

fn note(id: u32) -> Inline {
    inline(InlineKind::Note(NoteId(id)))
}

#[test]
fn footnotes_and_endnotes() {
    let raised = CharProps { position: Some(Position::Super), ..chars() };
    let of = vec![
        Inline::text("a"),
        Inline { props: raised, ..note(0) },
        Inline::text("b"),
        note(1),
        note(2),
        Inline::text("c"),
    ];
    let notes = vec![
        noted(NoteKind::Footnote, " One"),
        noted(NoteKind::Endnote, " Two"),
        noted(NoteKind::Footnote, " Three"),
    ];
    let written = save_whole(&Document { notes, ..document(vec![paragraph(paras(), of)]) });
    // WordPerfect raises the number of a note itself.
    assert_eq!(written.flow(), "a[d6.0]b[d6.1][d6.0]c");
    let footnotes = written.data(0xd6, 0);
    for (data, (number, text)) in footnotes.iter().zip([(1, "<8d> One"), (2, "<8d> Three")]) {
        // Numbers and not signs, the number, and that it is on one page; then ten bytes that WordPerfect works out.
        assert_eq!((data[0], word(data, 1), data[3], &data[4..15]), (0, number, 0, &[0; 11][..]));
        assert_eq!(flow(&data[15..]), text);
    }
    let endnotes = written.data(0xd6, 1);
    assert_eq!((footnotes.len(), endnotes.len()), (2, 1));
    // They have numbers of their own.
    assert_eq!(
        (&endnotes[0][..7], flow(&endnotes[0][7..])),
        (&[0, 1, 0, 0, 0, 0, 0][..], "<8d> Two".to_owned())
    );
}

fn table_of(cells: Vec<Cell>) -> Table {
    Table { rows: vec![Row { cells, ..Row::default() }] }
}

fn cell_of(width: i64, blocks: Vec<Block>) -> Cell {
    Cell { width: wpu(width), blocks, ..Cell::default() }
}

#[test]
fn notes_in_other_places() {
    let with_note = |id: u32| paragraph(paras(), vec![Inline::text("a"), note(id)]);
    let notes = || vec![noted(NoteKind::Footnote, "One"), noted(NoteKind::Footnote, "Two")];
    // A cell of the text itself has notes too.
    let table =
        Block::Table(table_of(vec![cell_of(2000, vec![with_note(0)]), cell_of(2000, vec![with_note(1)])]));
    let written = save_whole(&Document { notes: notes(), ..document(vec![table.clone(), plain("b")]) });
    assert_eq!(written.flow(), "[d2.11][dc.1][dc.0]a[d6.0][dc.0]a[d6.0][dc.2]b");
    assert_eq!(written.data(0xd6, 0).iter().map(|data| word(data, 1)).collect::<Vec<_>>(), [1, 2]);

    // A box has none, nor has a header: a sign stands for each, and its text comes below.
    let two = Columns { count: 2, ..Columns::default() };
    let of = Section { columns: two, blocks: vec![table, plain("b")], ..Section::default() };
    let written = save(&Document { notes: notes(), ..sections(vec![of]) });
    assert_eq!(written.lost(), [(What::Note, How::Approximated, 2)]);
    assert_eq!(written.flow(), "[d2.1]<87>[da.3]<0a>*One<0a>*Two<0a>b");
    assert_eq!(flow(&written.data(0xda, 3)[0][117..]), "[d2.11][dc.1][dc.0]a*[dc.0]a*[dc.2]");
    let headers = Bands { other: Some(vec![with_note(0)]), ..Bands::default() };
    let of = Section { headers, page: banded(), ..section(SectionStart::Page, "b") };
    let written = save(&Document { notes: notes()[..1].to_vec(), ..sections(vec![of]) });
    assert_eq!(bands(&written)[0].3, "a*<0a>*One");
    assert_eq!(written.lost(), [(What::Note, How::Approximated, 1)]);

    // One that is there twice is written once, and one that there is not or that nothing names is told.
    let twice = paragraph(paras(), vec![note(0), note(0), note(9)]);
    let written = save(&Document { notes: notes(), ..document(vec![twice]) });
    assert_eq!((written.flow(), written.lost()), ("[d6.0]".to_owned(), vec![(What::Note, How::Dropped, 3)]));
}

// Tables.

/// The new part of the code for a table: its first bytes and words, how wide the columns are, and what is after that.
fn definition(written: &Written) -> (Vec<u8>, Vec<u16>, Vec<u16>) {
    let codes = written.data(0xd2, 11);
    assert_eq!(codes.len(), 1);
    let data = &codes[0];
    // Before it stands a table with as many columns: 24 bytes, and five for each column.
    let start = 24 + 5 * usize::from(word(data, 2));
    let new = &data[start..];
    let count = usize::from(word(new, 2));
    // Of each column the width, the attributes and where text stands, and two bytes more.
    assert_eq!(new.len(), 24 + 5 * count + 2);
    assert!(new[24 + 2 * count..].iter().all(|&byte| byte == 0));
    (new[..2].to_vec(), words(new, 2, 11), words(new, 24, count))
}

/// The lines of a row as a code has them from a place on: for each column a word, and where that part of the code ends.
fn lines_of(data: &[u8], at: usize) -> (Vec<u16>, usize) {
    // The upper bit says that they are words.
    assert_eq!(data[at] & 0x80, 0x80);
    let count = usize::from(data[at] & 0x7f) / 2;
    let mut all = Vec::new();
    let mut words = words(data, at + 1, count).into_iter();
    while let Some(word) = words.next() {
        match word & 0x8000 {
            0 => all.push(word),
            _ => all.extend(vec![words.next().unwrap(); usize::from(word & 0x7fff)]),
        }
    }
    (all, at + 1 + 2 * count)
}

/// Of each row its flags, its height and the lines of its cells.
fn rows_of(written: &Written) -> Vec<(u8, u16, Vec<u16>)> {
    let mut before = None;
    let mut rows = Vec::new();
    for data in written.data(0xdc, 1) {
        let (old, at) = lines_of(&data, 3);
        let was = (data[0], word(&data, 1), old);
        assert!(before.is_none_or(|before| before == was));
        let (new, end) = lines_of(&data, at + 3);
        assert_eq!(data[end..], [0, 0]);
        let now = (data[at], word(&data, at + 1), new);
        rows.push(now.clone());
        before = Some(now);
    }
    // The end of the table has the last row as well, its number from 0, two words and the number of columns.
    let ends = written.data(0xdc, 2);
    let (last, at) = lines_of(&ends[0], 3);
    assert_eq!(before, Some((ends[0][0], word(&ends[0], 1), last)));
    assert_eq!(
        (ends.len(), ends[0].len(), words(&ends[0], at, 3)),
        (1, at + 7, vec![rows.len() as u16 - 1, 0, 0])
    );
    assert_eq!(usize::from(ends[0][at + 6]), rows[0].2.len());
    rows
}

/// Of each cell the flags, the column, how many columns and rows it has, and how its text stands.
fn cells(written: &Written) -> Vec<[u8; 5]> {
    let of = |data: Vec<u8>| {
        assert_eq!((data.len(), &data[4..10]), (11, &[0; 6][..]));
        [data[0], data[1], data[2], data[3], data[10]]
    };
    written.data(0xdc, 0).into_iter().map(of).collect()
}

fn border(kind: BorderKind, width: i64) -> Option<Border> {
    Some(Border { kind, width: wpu(width), color: Color::Auto })
}

fn all_around(border: Option<Border>) -> Sides<Option<Border>> {
    Sides { top: border, right: border, bottom: border, left: border }
}

#[test]
fn a_table() {
    let cell = |width: i64, text: &str| Cell {
        borders: all_around(border(BorderKind::Single, 16)),
        ..cell_of(width, vec![plain(text)])
    };
    let row = |cells| Row { cells, padding: Sides::beside(wpu(100)), ..Row::default() };
    let heading = Row { heading: true, ..row(vec![cell(2000, "a"), cell(3000, "b")]) };
    let table = Table { rows: vec![heading, row(vec![cell(2000, "c"), cell(3000, "d")])] };
    let blocks = vec![plain("before"), Block::Table(table), plain("after")];
    let written = save_whole(&document(blocks));
    // Each row starts with a code, and each cell in it. Nothing ends them, and after the table a new line starts.
    let expected = "before<0a>[d2.11][dc.1][dc.0]a[dc.0]b[dc.1][dc.0]c[dc.0]d[dc.2]after";
    assert_eq!(written.flow(), expected);
    let (place, about, widths) = definition(&written);
    // At the left edge, and cells with a shade would have 10 percent.
    assert_eq!((place, widths), (vec![0, 10], vec![2000, 3000]));
    // The columns, the number of the table as that of a box is written, the left edge, room at both sides of the text and above and
    // below it, and how many rows are headings.
    assert_eq!(about[..8], [2, 1 << 5 | 1, 1200, 100, 100, 0, 0, 1]);
    assert_eq!(cells(&written), [[1, 0, 1, 1, 0], [1, 1, 1, 1, 0], [1, 0, 1, 1, 0], [1, 1, 1, 1, 0]]);
    // Rows have more than one line and are as high as their text. A line between two cells is above or left of the second.
    let (top, left, bottom, right) = (1, 1 << 3, 1 << 8, 1 << 11);
    let expected = [
        (3, 0, vec![top | left, top | left | right]),
        (3, 0, vec![top | left | bottom, top | left | bottom | right]),
    ];
    assert_eq!(rows_of(&written), expected);
}

#[test]
fn lines_and_shades() {
    use BorderKind::{Dashed, Dotted, Double, Single};
    let of = |border| {
        save_whole(&document(vec![Block::Table(table_of(vec![Cell {
            borders: Sides { top: border, ..Sides::default() },
            ..cell_of(2000, vec![plain("a")])
        }]))]))
    };
    for (line, number) in [
        (None, 0),
        (border(Single, 16), 1),
        (border(Double, 16), 2),
        (border(Dashed, 16), 3),
        (border(Dotted, 16), 4),
        (border(Single, 60), 5),
        (border(Single, 120), 6),
    ] {
        assert_eq!(rows_of(&of(line)), [(3, 0, vec![number])], "{line:?}");
    }
    let shaded =
        |fill: [u8; 3]| Cell { fill: Color::Rgb(Rgb::from_bytes(fill)), ..cell_of(2000, vec![plain("a")]) };
    let written =
        save_whole(&document(vec![Block::Table(table_of(vec![shaded([204; 3]), shaded([255; 3])]))]));
    // A fifth of black; white is no shade.
    assert_eq!((definition(&written).0[1], rows_of(&written)[0].2.clone()), (20, vec![1 << 14, 0]));
    // A table has only one shade, and no colours.
    let written = save(&document(vec![Block::Table(table_of(vec![shaded([204; 3]), shaded([255, 0, 0])]))]));
    assert_eq!(written.lost(), [(What::Table, How::Approximated, 1)]);
}

#[test]
fn where_tables_and_their_text_stand() {
    let table = |alignment, left: i64| {
        let row = Row {
            cells: vec![cell_of(2000, vec![plain("a")])],
            alignment,
            left: wpu(left),
            ..Row::default()
        };
        let written = save_whole(&document(vec![Block::Table(Table { rows: vec![row] })]));
        let (place, about, _) = definition(&written);
        // The left edge from that of the paper, twice.
        assert_eq!(about[2], about[10]);
        (place[0], about[2])
    };
    // At the left edge, at the right one, in the middle, and at a place of its own.
    assert_eq!(table(Alignment::Left, 0), (0, 1200));
    assert_eq!(table(Alignment::Right, 0), (1, 9000 - 2000));
    assert_eq!(table(Alignment::Center, 0), (2, 1200 + (7800 - 2000) / 2));
    assert_eq!(table(Alignment::Left, 300), (4, 1500));

    let cell = |align, alignment| {
        let props = ParaProps { alignment: Some(alignment), ..paras() };
        Cell { align, ..cell_of(2000, vec![paragraph(props, vec![Inline::text("a")])]) }
    };
    let cells_ = vec![
        cell(VerticalAlign::Top, Alignment::Justify),
        cell(VerticalAlign::Middle, Alignment::Center),
        cell(VerticalAlign::Bottom, Alignment::Right),
    ];
    let written = save_whole(&document(vec![Block::Table(table_of(cells_))]));
    // Bit 0 says that the cell has its own place for text, and bits 2 and 3 where it is: 1 at the bottom, 2 in the middle.
    assert_eq!(cells(&written), [[1, 0, 1, 1, 1], [1 | 2 << 2, 1, 1, 1, 2], [1 | 1 << 2, 2, 1, 1, 3]]);
    // So no code in it says that.
    assert!(written.data(0xd0, 6).is_empty());
}

#[test]
fn cells_that_are_joined() {
    let cell = |width: i64, join, text: &str| {
        let blocks = if text.is_empty() { Vec::new() } else { vec![plain(text)] };
        Cell { join, ..cell_of(width, blocks) }
    };
    let row = |cells| Row { cells, ..Row::default() };
    let rows = vec![
        row(vec![cell(1000, CellJoin::First, "a"), cell(2000, CellJoin::None, "b")]),
        row(vec![
            cell(1000, CellJoin::WithAbove, ""),
            cell(1000, CellJoin::None, "c"),
            cell(1000, CellJoin::None, "d"),
        ]),
        // A row that ends before the others has a place without a cell there.
        row(vec![cell(1000, CellJoin::None, "e")]),
    ];
    let written = save_whole(&document(vec![Block::Table(Table { rows })]));
    assert_eq!(definition(&written).2, [1000, 1000, 1000]);
    // Bit 7 of the columns says that a cell goes on from the row above it. Only its first row says how many rows it has.
    let expected = [[1, 0, 1, 2, 0], [1, 1, 2, 1, 0], [1, 0, 0x81, 1, 0], [1, 1, 1, 1, 0], [1, 2, 1, 1, 0]];
    assert_eq!(cells(&written)[..5], expected);
    assert_eq!(cells(&written)[5..], [[1, 0, 1, 1, 0], [1, 1, 2, 1, 0]]);
    let expected = "[d2.11][dc.1][dc.0]a[dc.0]b[dc.1][dc.0][dc.0]c[dc.0]d[dc.1][dc.0]e[dc.0][dc.2]";
    assert_eq!(written.flow(), expected);
}

#[test]
fn heights_of_rows() {
    let of = |height| {
        let row = Row { height, ..table_of(vec![cell_of(2000, vec![plain("a")])]).rows.remove(0) };
        save(&document(vec![Block::Table(Table { rows: vec![row] })]))
    };
    // Bit 1 says that the row is as high as its text.
    let written = of(RowHeight::Exactly(wpu(500)));
    assert_eq!((rows_of(&written), written.lost()), (vec![(1, 500, vec![0])], Vec::new()));
    let written = of(RowHeight::AtLeast(wpu(500)));
    assert_eq!(rows_of(&written), [(3, 0, vec![0])]);
    assert_eq!(written.lost(), [(What::Table, How::Approximated, 1)]);
}

#[test]
fn what_stands_in_cells() {
    // An indent and a tab go from the edges of the cell: its left one is at 1200, and there are 100 on each side of the text.
    let indented = ParaProps { left: Some(Length::points(36)), ..paras() };
    let bold = CharProps { bold: Some(true), ..chars() };
    let of = vec![looks(bold, "a"), inline(InlineKind::Tab), Inline::text("b")];
    let cell = cell_of(3000, vec![paragraph(indented, of), plain("c")]);
    let row = Row { cells: vec![cell], padding: Sides::beside(wpu(100)), ..Row::default() };
    let written = save_whole(&document(vec![Block::Table(Table { rows: vec![row] })]));
    // Bit 2 is for a tab in a cell.
    let expected = "[d2.11][dc.1][dc.0]{c3 12}{c2 00 600 1900 1900 0}a{c4 12}{c1 06 2500 2500 0}b{c6 4100 1900}<0a>c[dc.2]";
    assert_eq!(written.flow(), expected);

    // Of a table in a cell only the text is left, and room below the last line of a cell has no place.
    let inner =
        Block::Table(table_of(vec![cell_of(500, vec![plain("in")]), cell_of(500, vec![plain("ner")])]));
    let last = paragraph(ParaProps { below: Some(Length::points(6)), ..paras() }, vec![Inline::text("z")]);
    let written = save(&document(vec![Block::Table(table_of(vec![cell_of(3000, vec![inner, last])]))]));
    assert_eq!(written.flow(), "[d2.11][dc.1][dc.0]in<0a>ner<0a>z[dc.2]");
    let lost = [(What::ParagraphFormat, How::Dropped, 1), (What::Table, How::Replaced, 1)];
    assert_eq!(written.lost(), lost);
}

#[test]
fn more_columns_than_a_table_has() {
    let cells = (0..40).map(|i| cell_of(200, vec![plain(&format!("{i} "))])).collect();
    let written = save(&document(vec![Block::Table(table_of(cells))]));
    assert!(definition(&written).2.len() <= 32);
    // All text is there.
    let flow = written.flow();
    assert!((0..40).all(|i| flow.contains(&format!("{i} "))), "{flow}");
    assert!(written.lost().iter().all(|(what, how, _)| (*what, *how) == (What::Table, How::Approximated)));
    assert!(!written.losses.is_empty());
}

// Boxes.

/// The words of a box, by their places in the toolkit's description, which counts the four bytes before the data as well.
fn box_words(data: &[u8], at: &[usize]) -> Vec<u16> {
    at.iter().map(|at| word(data, at - 4)).collect()
}

#[test]
fn a_table_that_only_a_box_can_have() {
    let table = || Block::Table(table_of(vec![cell_of(2000, vec![plain("a")])]));
    let two = Columns { count: 2, ..Columns::default() };
    let of = Section { columns: two, blocks: vec![table(), plain("b")], ..Section::default() };
    let written = save_whole(&sections(vec![of]));
    assert_eq!(written.flow(), "[d2.1]<87>[da.3]<0a>b");
    let data = &written.data(0xda, 3)[0];
    // The first box, like a letter in its line, with the height of its text and a width of its own: that of the column.
    assert_eq!(box_words(data, &[4]), [1 << 5 | 1]);
    assert_eq!((data[2], data[3]), (2, 0x20));
    let width = (7800 - 600) / 2;
    let height = 200;
    assert_eq!(box_words(data, &[8, 10, 40, 107, 109]), [width, height, height, width, height]);
    // Text as WordPerfect has it, after a caption that is not there.
    assert_eq!((data[52 - 4], box_words(data, &[119])), (16, vec![0]));
    assert_eq!(flow(&data[117..]), "[d2.11][dc.1][dc.0]a[dc.2]");

    // In a header too.
    let headers = Bands { other: Some(vec![table()]), ..Bands::default() };
    let written =
        save_whole(&sections(vec![Section { headers, page: banded(), ..section(SectionStart::Page, "b") }]));
    assert_eq!(bands(&written)[0].3, "[da.3]");
}

const WPG: &[u8] = b"\xffWPC\x10\0\0\0\x01\x16\x01\0\0\0\0\0\x0f\x04picture";

#[test]
fn pictures() {
    let picture = |kind, data: &[u8]| Picture { kind, data: data.into() };
    let placed = |id: u32, width: Option<i64>, height: Option<i64>| {
        inline(InlineKind::Picture(PlacedPicture {
            width: width.map(wpu),
            height: height.map(wpu),
            ..PlacedPicture::new(PictureId(id))
        }))
    };
    let other = [&WPG[..16], b"other"].concat();
    // One of version 2, and one that is no more than the start of a head.
    let later = [&WPG[..10], &[2, 0, 0, 0, 0, 0], b"other"].concat();
    let pictures = vec![
        picture(PictureKind::Wpg, WPG),
        picture(PictureKind::Png, b"\x89PNG"),
        picture(PictureKind::Wpg, &other),
        picture(PictureKind::Wpg, &later),
        picture(PictureKind::Wpg, &WPG[..12]),
    ];
    let of = vec![
        Inline::text("a"),
        placed(2, Some(1200), Some(600)),
        placed(0, None, None),
        placed(2, Some(300), None),
        Inline::text("b"),
    ];
    let written = save(&Document { pictures: pictures.clone(), ..document(vec![paragraph(paras(), of)]) });
    assert_eq!((written.flow(), written.lost()), ("a[da.3][da.3][da.3]b".to_owned(), Vec::new()));
    let boxes = written.data(0xda, 3);
    let about = |data: &Vec<u8>| {
        // A picture of WordPerfect's own kind, as large as its box, on its side as it is, with no caption.
        assert_eq!((data.len(), data[2], data[52 - 4]), (117, 2, 128));
        assert_eq!(box_words(data, &[42, 44, 46, 119]), [0, 100, 100, 0]);
        assert_eq!(box_words(data, &[107, 109]), box_words(data, &[8, 10]));
        (box_words(data, &[4, 8, 10, 113]), data[3])
    };
    // Its number, its width and height, and which of the pictures it is; bits 5 and 4 for a width and a height of its own.
    let expected = [
        (vec![1 << 5 | 1, 1200, 600, 0], 0x30),
        (vec![2 << 5 | 1, 0, 0, 1], 0),
        (vec![3 << 5 | 1, 300, 0, 0], 0x20),
    ];
    assert_eq!(boxes.iter().map(about).collect::<Vec<_>>(), expected);
    // Each is in the file once, without its own head.
    let file = File::parse(&written.bytes).unwrap();
    let parts = file.parts(&Limits::default()).unwrap();
    assert_eq!(parts.pictures, [&b"other"[..], b"\x0f\x04picture"]);
    let (_, len, at) = *index(&written.bytes).last().unwrap();
    assert_eq!((len, word(&written.bytes, at), long(&written.bytes, at + 2)), (2, 2, 5));

    // Of other kinds there is none, and a part that is cut off comes back.
    for id in [1, 3, 4] {
        let blocks = vec![paragraph(paras(), vec![placed(id, None, None)])];
        let written = save(&Document { pictures: pictures.clone(), ..document(blocks) });
        assert_eq!((written.flow(), written.lost()), (String::new(), vec![(What::Picture, How::Dropped, 1)]));
    }
    // Without a size nothing can be cut off.
    let cut = |size: Option<i64>| {
        let mut cut = placed(2, size, size);
        let InlineKind::Picture(of) = &mut cut.kind else { unreachable!() };
        of.crop = Sides { top: wpu(300), left: wpu(-150), ..Sides::default() };
        let written =
            save(&Document { pictures: pictures.clone(), ..document(vec![paragraph(paras(), vec![cut])]) });
        (box_words(&written.data(0xda, 3)[0], &[44, 46, 48, 50]), written.lost())
    };
    assert_eq!(cut(Some(1200)), (vec![88, 125, 75, 150], vec![]));
    assert_eq!(cut(None), (vec![100, 100, 0, 0], vec![(What::Picture, How::Approximated, 1)]));
}

// Fields.

#[test]
fn numbers_of_pages_and_dates() {
    let field = |kind, result: &str, language: Option<&str>| {
        let props = CharProps { language: language.map(Into::into), ..chars() };
        let result = if result.is_empty() { Vec::new() } else { vec![Inline::text(result)] };
        Inline { props, ..inline(InlineKind::Field(Field { kind, result })) }
    };
    let of = |of: Inline| save(&document(vec![paragraph(paras(), vec![of])]));
    assert_eq!(of(field(FieldKind::PageNumber, "7", None)).flow(), "<02>");
    for (kind, language, format) in [
        // The month as a word, the day and the year with four digits; the hour of twelve, the minute and the half of the day.
        (FieldKind::Date, None, "3 1, 4"),
        (FieldKind::Date, Some("nl-NL"), "1 3 4"),
        (FieldKind::Time, Some("en-US"), "8:90"),
        (FieldKind::Time, Some("de-DE"), "7:9"),
    ] {
        let written = of(field(kind, "now", language));
        assert_eq!((written.flow(), written.lost()), ("[d8.0]".to_owned(), Vec::new()));
        // WordPerfect always has room for thirty.
        let mut expected = format.as_bytes().to_vec();
        expected.resize(30, 0);
        assert_eq!(written.data(0xd8, 0), [expected]);
    }
    // Others are what they showed last.
    let written = of(field(FieldKind::PageCount, "12", None));
    assert_eq!((written.flow(), written.lost()), ("12".to_owned(), vec![(What::Field, How::Replaced, 1)]));
    let written = of(field(FieldKind::Word("X".into()), "", None));
    assert_eq!((written.flow(), written.lost()), (String::new(), vec![(What::Field, How::Dropped, 1)]));
}

#[test]
fn an_indent_is_not_underlined() {
    let props = ParaProps { left: Some(Length::points(36)), ..paras() };
    let line = CharProps { underline: Some(Underline::Single), ..chars() };
    let of = || {
        Block::Paragraph(Paragraph {
            props: props.clone(),
            inlines: vec![looks(line.clone(), "a")],
            mark: line.clone(),
            ..Paragraph::default()
        })
    };
    let written = save_whole(&document(vec![of(), of()]));
    let one = "{c2 00 600 1800 1800 0}{c3 14}a{c6 9000 1800}";
    // What is on ends with the text at the latest.
    assert_eq!(written.flow(), format!("{one}<0a>{{c4 14}}{one}{{c4 14}}"));
}

#[test]
fn what_is_too_long_for_a_code() {
    let long = || plain(&"word ".repeat(14_000));
    // A note goes below the paragraph.
    let of = paragraph(paras(), vec![Inline::text("a"), note(0)]);
    let notes = vec![Note { blocks: vec![long()], ..Note::default() }];
    let written = save(&Document { notes, ..document(vec![of, plain("b")]) });
    assert_eq!(written.lost(), [(What::Note, How::Approximated, 1)]);
    let flow = written.flow();
    assert!(flow.starts_with("a*<0a>word word ") && flow.ends_with("word <0a>b"));
    // A header has no such place.
    let headers = Bands { other: Some(vec![long()]), ..Bands::default() };
    let written = save(&sections(vec![Section { headers, ..section(SectionStart::Page, "a") }]));
    assert_eq!((written.flow(), written.lost()), ("a".to_owned(), vec![(What::Header, How::Dropped, 1)]));
    // A table that would be in a box is its text.
    let table = Block::Table(table_of(vec![cell_of(2000, vec![long()]), cell_of(1000, vec![plain("b")])]));
    let two = Columns { count: 2, ..Columns::default() };
    let written = save(&sections(vec![Section { columns: two, blocks: vec![table], ..Section::default() }]));
    assert_eq!(written.lost(), [(What::Table, How::Replaced, 1)]);
    let flow = written.flow();
    assert!(flow.starts_with("[d2.1]<87>word ") && flow.ends_with("word <0a>b"));
}

#[test]
fn room_above_what_comes_after_no_paragraph() {
    let above = ParaProps { above: Some(wpu(120)), ..paras() };
    let cell = Cell { width: wpu(3000), blocks: vec![plain("a")], ..Cell::default() };
    let table = Table { rows: vec![Row { cells: vec![cell], ..Row::default() }] };
    // First in the text, and below a table.
    for before in [vec![], vec![Block::Table(table)]] {
        let blocks = before.into_iter().chain([paragraph(above.clone(), vec![Inline::text("b")])]).collect();
        let written = save(&document(blocks));
        assert_eq!(written.losses.iter().count(), 0);
        assert_eq!(written.data(0xd3, 6), [[0, 0, 0, 120, 0]]);
    }
    // At the top of a page, which a paragraph or a section starts.
    let on_new_page = ParaProps { page_break_before: Some(true), ..above.clone() };
    let next = Section { blocks: vec![paragraph(above, vec![Inline::text("c")])], ..Section::default() };
    let blocks = vec![plain("a"), paragraph(on_new_page, vec![Inline::text("b")])];
    let written = save(&sections(vec![Section { blocks, ..Section::default() }, next]));
    assert_eq!((written.losses.iter().count(), written.data(0xd3, 6).len()), (0, 2));
}

#[test]
fn headers_that_have_no_place() {
    // A code in the only paragraph of the section would be on its first page.
    let headers = Bands { other: one("other"), first: one("first"), ..Default::default() };
    let first = Section { headers, first_page_differs: true, ..section(SectionStart::Page, "a") };
    let last = [first.clone()].to_vec();
    let followed = [first, section(SectionStart::Page, "b")].to_vec();
    for sections in [last, followed].map(sections) {
        assert!(save(&sections).lost().contains(&(What::Header, How::Dropped, 1)));
    }
}

#[test]
fn a_line_below_a_paragraph_without_text_is_drawn() {
    let with = |left: i64, line: Border, text: &str| {
        let sides = Sides { bottom: Some(line), ..Sides::default() };
        let borders = Some(Borders { sides, ..Borders::default() });
        paragraph(ParaProps { borders, left: Some(wpu(left)), ..paras() }, vec![Inline::text(text)])
    };
    let empty = |left: i64, line: Border| match with(left, line, "") {
        Block::Paragraph(p) => Block::Paragraph(Paragraph { inlines: Vec::new(), ..p }),
        table => table,
    };
    let black = Border { kind: BorderKind::Single, width: wpu(24), color: Color::Auto };
    let red = Border { color: Color::Rgb(Rgb::from_bytes([255, 0, 0])), ..black };
    let written =
        save(&document(vec![empty(0, black), empty(600, black), empty(0, red), with(0, black, "a")]));
    // The colour of the third one, and the line below text.
    let expected = [(What::ParagraphFormat, How::Dropped, 1), (What::ParagraphFormat, How::Approximated, 1)];
    assert_eq!(
        written.lost().iter().filter(|lost| expected.contains(lost)).count(),
        2,
        "{:?}",
        written.lost()
    );
    let (again, losses) = docmeleon_wordperfect::open(&written.bytes, &Limits::default()).unwrap();
    assert_eq!(losses.iter().map(|loss| (loss.what, loss.count)).collect::<Vec<_>>(), [(What::Object, 3)]);
    let grey = Border { color: Color::Rgb(Rgb::from_bytes([76; 3])), ..black };
    let read: Vec<_> = again.sections[0]
        .blocks
        .iter()
        .map(|block| {
            let Block::Paragraph(p) = block else { panic!("a table") };
            let props = p.props.over(&again.default_paras);
            (props.left, props.borders.and_then(|borders| borders.sides.bottom))
        })
        .collect();
    assert_eq!(
        read,
        [(0, Some(black)), (600, Some(black)), (0, Some(grey)), (0, None)]
            .map(|(left, line)| (Some(wpu(left)), line))
    );
}

#[test]
fn signs_of_fonts() {
    let of = |font: &str, text: &str| looks(CharProps { font: Some(font.into()), ..chars() }, text);
    // A bullet and a letter of Symbol, and a check mark of Wingdings.
    let all = vec![of("Symbol", "\u{f0b7}\u{f061}"), of("Wingdings", "\u{f0fc}")];
    let written = save_whole(&document(vec![paragraph(paras(), all)]));
    assert_eq!(written.flow(), "{c0 0 4}{c0 1 8}{c0 23 5}");

    // One that is not known is a question mark, but before the item of a list it is a bullet.
    let unknown = of("Webdings", "\u{f061}");
    let label = Label { inlines: vec![unknown.clone()], ..Label::default() };
    let item = Paragraph { label: Some(label), inlines: vec![unknown], ..Paragraph::default() };
    let written = save(&document(vec![Block::Paragraph(item)]));
    assert_eq!(written.flow(), "{c0 0 4}?");
    assert_eq!(written.lost(), [(What::Character, How::Replaced, 2)]);
}
