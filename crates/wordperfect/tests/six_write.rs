//! What a document becomes in a file of version 6.
//!
//! The codes are looked at as the file has them, by the places that the description gives, and not only as our own reader takes them: a
//! fault that the reader has as well would not be seen.

mod six;

use docmeleon_core::{Color, How, Length, Limits, Losses, Rgb, What};
use docmeleon_text::*;
use docmeleon_wordperfect::six::{Code, File, Group, Packet, Parts, codes, read, write};
use six::{kinds, wpu};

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
    fn parts(&self) -> Parts<'static> {
        let file = File::parse(&self.bytes).unwrap();
        let parts = file.parts(&Limits::default()).unwrap();
        assert_eq!(parts.damaged, 0);
        let own = |packet: &Packet<'_>| Packet { data: packet.data.to_vec().into(), ..*packet };
        Parts {
            packets: parts.packets.iter().map(own).collect(),
            text: parts.text.to_vec().into(),
            damaged: 0,
        }
    }

    /// A packet, by the number that a code has.
    fn packet(&self, number: u16) -> Packet<'static> {
        self.parts().packets.swap_remove(usize::from(number) - 1)
    }

    fn flow(&self) -> String {
        flow(&self.parts().text)
    }

    /// The packets and the data of all codes of a kind, one after another.
    fn all(&self, group: u8, which: u8) -> Vec<(Vec<u16>, Vec<u8>)> {
        all(&self.parts().text, group, which)
    }

    /// Their data.
    fn data(&self, group: u8, which: u8) -> Vec<Vec<u8>> {
        self.all(group, which).into_iter().map(|(_, data)| data).collect()
    }

    /// The numbers in them, for a code with one.
    fn numbers(&self, group: u8, which: u8) -> Vec<i16> {
        self.data(group, which).iter().map(|data| word(data, 0) as i16).collect()
    }

    fn lost(&self) -> Vec<(What, How, u32)> {
        kinds(&self.losses)
    }
}

fn word(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn long(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn all(text: &[u8], group: u8, which: u8) -> Vec<(Vec<u16>, Vec<u8>)> {
    let of = |(_, code)| match code {
        Code::Group(g) if (g.group, g.which) == (group, which) => {
            Some((g.packets.chunks(2).map(|pair| word(pair, 0)).collect(), g.data.to_vec()))
        }
        _ => None,
    };
    codes(text).filter_map(of).collect()
}

/// What a text has one after another: its letters, `<cc>` for a code of one byte, `{f2 12}` for one of a fixed length with its bytes,
/// and `[d6.0]` for a group. What only says how text looks and stands from there on is left out: groups d1, d2, d3 and dd, fonts and
/// their colours.
fn flow(text: &[u8]) -> String {
    let mut all = String::new();
    for (_, code) in codes(text) {
        all += &match code {
            Code::Letters(letters) => String::from_utf8(letters.to_vec()).unwrap(),
            Code::Single(0x80) => " ".to_owned(),
            Code::Single(byte) => format!("<{byte:02x}>"),
            Code::Fixed(code, data) => {
                let bytes: Vec<_> = data.iter().map(u8::to_string).collect();
                format!("{{{code:x} {}}}", bytes.join(" "))
            }
            Code::Group(g) => match (g.group, g.which) {
                (0xd1..=0xd3 | 0xdd, _) | (0xd4, 0x02 | 0x03 | 0x18 | 0x1a..=0x1c) => String::new(),
                (group, which) => format!("[{group:x}.{which:x}]"),
            },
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

fn chars() -> CharProps {
    CharProps::default()
}

fn paras() -> ParaProps {
    ParaProps::default()
}

fn inline(kind: InlineKind) -> Inline {
    Inline::new(kind)
}

fn grey(byte: u8) -> Rgb {
    Rgb::from_bytes([byte; 3])
}

/// The word from which a packet has the name of a font, or of whatever has its length before it.
fn name_in(data: &[u8], at: usize) -> String {
    data[at..].chunks(2).map(|pair| word(pair, 0)).take_while(|&c| c != 0).map(|c| c as u8 as char).collect()
}

// The file.

#[test]
fn the_head_and_the_index() {
    let written = save_whole(&document(vec![plain("Hello")]));
    let bytes = &written.bytes;
    // A document of the program WordPerfect, of version 6, without a password, with its index at 0x200.
    assert_eq!((&bytes[..4], &bytes[8..14]), (&b"\xffWPC"[..], &[1, 10, 2, 1, 0, 0][..]));
    assert_eq!((word(bytes, 14), long(bytes, 20) as usize), (0x200, bytes.len()));
    let parts = written.parts();
    assert_eq!(bytes[long(bytes, 4) as usize..], parts.text[..]);
    // The font, which font the text has from the start, the style of the text as a whole, and when that was made.
    assert_eq!(parts.packets.iter().map(|packet| packet.kind).collect::<Vec<_>>(), [0x55, 0x25, 0x30, 0x5e]);
    assert_eq!((word(bytes, 0x200), word(bytes, 0x202)), (2, 5));
}

#[test]
fn every_packet_says_how_often_it_is_named() {
    let bold = CharProps { font: Some("Arial".into()), ..chars() };
    let note = |id| inline(InlineKind::Note(NoteId(id)));
    let mut whole = document(vec![
        paragraph(paras(), vec![Inline::text("a"), looks(bold.clone(), "b"), note(0)]),
        paragraph(paras(), vec![looks(bold, "c"), note(1)]),
    ]);
    whole.notes = vec![Note { kind: NoteKind::Footnote, mark: None, blocks: vec![plain("below")] }; 2];
    let parts = save_whole(&whole).parts();
    let mut named = vec![0; parts.packets.len()];
    let mut count = |text: &[u8]| {
        for (_, code) in codes(text) {
            if let Code::Group(group) = code {
                group.packets.chunks(2).map(|pair| word(pair, 0)).filter(|&n| n > 0).for_each(|n| {
                    named[usize::from(n) - 1] += 1;
                });
            }
        }
    };
    count(&parts.text);
    parts.packets.iter().flat_map(Packet::texts).for_each(&mut count);
    for packet in &parts.packets {
        packet.children().filter(|&n| n > 0).for_each(|n| named[usize::from(n) - 1] += 1);
    }
    for (packet, named) in parts.packets.iter().zip(named) {
        // One that no other has is there once.
        assert_eq!(u32::from(packet.uses[0]), named.max(1), "{packet:?}");
    }
}

#[test]
fn an_empty_document() {
    assert_eq!(save_whole(&Document::default()).flow(), "");
    assert_eq!(save_whole(&document(vec![paragraph(paras(), Vec::new())])).flow(), "");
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
    let written = save_whole(&Document { info, ..document(vec![plain("a")]) });
    let parts = written.parts();
    let summary = parts.packets.iter().find(|packet| packet.kind == 0x12).expect("a summary");
    // It is in use, though no code names it.
    assert_eq!((summary.flags, summary.uses), (8, [1, 0]));
    // Each field has its length, its number, its kind (1 is text), a name and what it says.
    let (mut at, mut fields) = (0, Vec::new());
    while at < summary.data.len() {
        let field = &summary.data[at..at + usize::from(word(&summary.data, at))];
        let name = name_in(field, 6);
        let says: Vec<u16> = field[6 + 2 * name.len() + 2..].chunks(2).map(|pair| word(pair, 0)).collect();
        assert_eq!(says.last(), Some(&0));
        fields.push((word(field, 2), word(field, 4), says[..says.len() - 1].to_vec()));
        at += field.len();
    }
    let letters = |text: &str| text.bytes().map(u16::from).collect::<Vec<_>>();
    // An é is number 41 of set 1, and a new line a hard return.
    let jose = [letters("Jos"), vec![0x129]].concat();
    let lines = [letters("First"), vec![0xcc], letters("second")].concat();
    fields.sort();
    let expected = [
        (5, jose),
        (13, lines),
        (17, letters("A title")),
        (26, letters("one, two")),
        (46, letters("Subject")),
    ];
    assert_eq!(fields, expected.map(|(number, text)| (number, 1, text)));
}

// Characters.

#[test]
fn letters_and_other_characters() {
    let of = |text: &str| save_whole(&document(vec![plain(text)])).flow();
    let ascii: String = (' '..='~').filter(|&c| c != '-').collect();
    assert_eq!(of(&ascii), ascii);
    // The hyphen at which a line can end is a code, and the character is one where none ends. A hard space, a hyphen that is only
    // there at the end of a line, and a place where one can end.
    assert_eq!(of("a-b\u{2011}c\u{a0}d\u{ad}e\u{200b}f\u{2010}g"), "a<84>b-c<81>d<82>e<86>f<84>g");
    // The letters with accents of the most used languages have one byte. Others go by their number and their set.
    assert_eq!(of("éü"), "<0f><1c>");
    assert_eq!(of("“a” — •"), "{f0 32 4}a{f0 31 4} {f0 34 4} {f0 0 4}");
    assert_eq!(of("α"), "{f0 1 8}");
    // A loose accent is one with its letter.
    assert_eq!(of("caf e\u{301}!"), "caf <0f>!");
}

#[test]
fn characters_that_there_are_not() {
    // A space of another width is a space, and what is not seen is left out.
    let written = save(&document(vec![plain("a日b\u{1}c\u{2009}d\u{202f}e\u{200d}f")]));
    assert_eq!(written.flow(), "a?bc d<81>ef");
    assert_eq!(written.lost(), [(What::Character, How::Dropped, 2), (What::Character, How::Replaced, 3)]);
}

#[test]
fn attributes_by_their_numbers() {
    let none = chars;
    for (number, props) in [
        (5, CharProps { position: Some(Position::Super), ..none() }),
        (6, CharProps { position: Some(Position::Sub), ..none() }),
        (7, CharProps { outline: Some(true), ..none() }),
        (8, CharProps { italic: Some(true), ..none() }),
        (9, CharProps { shadow: Some(true), ..none() }),
        (11, CharProps { underline: Some(Underline::Double), ..none() }),
        (12, CharProps { bold: Some(true), ..none() }),
        (13, CharProps { strike: Some(Strike::Single), ..none() }),
        (14, CharProps { underline: Some(Underline::Single), ..none() }),
        (15, CharProps { capitals: Some(Capitals::Small), ..none() }),
    ] {
        let text = vec![Inline::text("a"), looks(props, "b"), Inline::text("c")];
        let written = save_whole(&document(vec![paragraph(paras(), text)]));
        assert_eq!(written.flow(), format!("a{{f2 {number}}}b{{f3 {number}}}c"));
    }
}

#[test]
fn looks_that_there_are_not() {
    let of = |props: CharProps| {
        let written = save(&document(vec![paragraph(paras(), vec![looks(props, "Text")])]));
        (written.flow(), written.lost())
    };
    let format = |how| vec![(What::CharacterFormat, how, 1)];
    let points = Some(Length::points(2));
    for (props, flow, lost) in [
        (CharProps { spacing: points, ..chars() }, "Text", format(How::Dropped)),
        (CharProps { capitals: Some(Capitals::All), ..chars() }, "TEXT", format(How::Replaced)),
        (
            CharProps { strike: Some(Strike::Double), ..chars() },
            "{f2 13}Text{f3 13}",
            format(How::Approximated),
        ),
        (
            CharProps { underline: Some(Underline::Wave), ..chars() },
            "{f2 14}Text{f3 14}",
            format(How::Approximated),
        ),
        (
            CharProps { language: Some("xx-YY".into()), ..chars() },
            "Text",
            vec![(What::Language, How::Dropped, 1)],
        ),
        // What is as WordPerfect has it anyway is no loss.
        (CharProps { hidden: Some(false), background: Some(Color::Auto), ..chars() }, "Text", Vec::new()),
    ] {
        assert_eq!(of(props.clone()), (flow.to_owned(), lost), "{props:?}");
    }
}

#[test]
fn hidden_text_and_what_is_behind_letters() {
    let hidden = CharProps { hidden: Some(true), ..chars() };
    let behind = CharProps { background: Some(Color::Rgb(grey(200))), ..chars() };
    let text = vec![Inline::text("a"), looks(hidden, "none"), looks(behind, "b"), Inline::text("c")];
    let written = save_whole(&document(vec![paragraph(paras(), text)]));
    // The colour has red, green and blue, and how much of it there is.
    assert_eq!(written.flow(), "a[d4.46]{fb 200 200 200 100}b{fc 200 200 200 100}c");
    let [(packets, _)] = &written.all(0xd4, 0x46)[..] else { panic!("other codes") };
    assert_eq!(written.packet(packets[0]).texts().collect::<Vec<_>>(), [b"none"]);
}

#[test]
fn fonts_sizes_and_colors() {
    let arial = CharProps { font: Some("Arial".into()), size: Some(Length::points(18)), ..chars() };
    let red = CharProps { color: Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))), ..chars() };
    let text = vec![Inline::text("a"), looks(arial, "b"), looks(red, "c")];
    let written = save_whole(&document(vec![paragraph(paras(), text)]));
    // A code for a font has the packet, the old size, where it is among other fonts, and the new size, all in 1/3600 inch.
    let fonts = written.all(0xd4, 0x1a);
    let [(first, there), (second, back)] = &fonts[..] else { panic!("{fonts:?}") };
    assert_eq!([there, back].map(|data| [word(data, 0), word(data, 6)]), [[600, 900], [900, 600]]);
    assert_eq!(
        [first, second].map(|packets| name_in(&written.packet(packets[0]).data, 24)),
        ["Arial", "Times New Roman"].map(|name| format!("{name} Regular"))
    );
    // The end of the paragraph is black again.
    assert_eq!(written.data(0xd4, 0x18), [[255, 0, 0], [0; 3]]);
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
fn languages() {
    let dutch = CharProps { language: Some("nl-NL".into()), ..chars() };
    let austrian = CharProps { language: Some("de-AT".into()), ..chars() };
    let written = save(&document(vec![paragraph(paras(), vec![looks(dutch, "a"), looks(austrian, "b")])]));
    assert_eq!(written.data(0xd4, 0x1c), [b"NL", b"DE"]);
    assert_eq!(written.lost(), [(What::Language, How::Approximated, 1)]);
}

// Paragraphs.

/// A paragraph with these properties between two plain ones.
fn between(props: ParaProps) -> Written {
    save_whole(&document(vec![plain("a"), paragraph(props, vec![Inline::text("b")]), plain("c")]))
}

#[test]
fn indents_and_first_lines() {
    let props =
        ParaProps { left: Some(wpu(600)), right: Some(wpu(300)), first_line: Some(wpu(-450)), ..paras() };
    let written = between(props);
    // How much further in it is than the margins, and how much further than that its first line starts, there and back.
    assert_eq!(written.numbers(0xd3, 0x0c), [600, 0]);
    assert_eq!(written.numbers(0xd3, 0x0d), [300, 0]);
    assert_eq!(written.numbers(0xd3, 0x0b), [-450, 0]);
}

/// The tab stops of a code: from where they go, and of each its kind and its place. A stop that repeats has bit 7.
fn stops(data: &[u8]) -> (u16, Vec<(u8, u16)>) {
    assert_eq!((data[0], data.len()), (1, 4 + 3 * usize::from(data[3])));
    (word(data, 1), data[4..].chunks(3).map(|stop| (stop[0], word(stop, 1))).collect())
}

#[test]
fn tab_stops() {
    let stop = |at: i64, kind, leader| TabStop { position: wpu(at), kind, leader };
    let tabs = vec![
        stop(600, TabKind::Center, TabLeader::None),
        stop(1000, TabKind::Right, TabLeader::Dots),
        stop(1500, TabKind::Decimal, TabLeader::Hyphens),
        stop(9000, TabKind::Bar, TabLeader::None),
    ];
    let written = between(ParaProps { tabs: Some(tabs), left: Some(wpu(500)), ..paras() });
    let rulers = written.data(0xd3, 0x04);
    // They are from the paper's edge, and go along with the margin of the paragraph, which is said with them.
    let (from, first) = stops(&rulers[1]);
    assert_eq!(from, 1200 + 500);
    // One is at the margin of the page. Bit 4 is for dots, and bits 5 and 6 say which leader it is since version 9.
    let own = [(0, 1200), (1, 1800), (0x32, 2200), (0x53, 2700), (4, 10200)];
    assert_eq!(first[..5], own);
    // Without any of its own it has one at every half inch.
    let (from, last) = stops(&rulers[2]);
    assert_eq!((from, &last[..3]), (1200, &[(0, 1200), (0, 1800), (0, 2400)][..]));
}

#[test]
fn tabs_say_where_they_go_to() {
    let stop = |at: i64, kind, leader| TabStop { position: wpu(at), kind, leader };
    let tabs = vec![stop(600, TabKind::Left, TabLeader::None), stop(3000, TabKind::Right, TabLeader::Dots)];
    let tab = || inline(InlineKind::Tab);
    let text = vec![tab(), Inline::text("a"), tab(), Inline::text("b")];
    let written = save_whole(&document(vec![paragraph(ParaProps { tabs: Some(tabs), ..paras() }, text)]));
    // A tab, and one to a stop at the right with dots, whose text has an end.
    let text = written.parts().text;
    let tabs: Vec<_> = codes(&text)
        .filter_map(|(_, code)| match code {
            Code::Group(g) if g.group == 0xe0 => Some((g.which, word(g.rest, g.rest.len() - 2))),
            _ => None,
        })
        .collect();
    assert_eq!(tabs, [(0x11, 1800), (0x93, 4200)]);
}

#[test]
fn alignment_and_lines() {
    for (alignment, number) in [(Alignment::Justify, 1), (Alignment::Center, 2), (Alignment::Right, 3)] {
        let written = between(ParaProps { alignment: Some(alignment), ..paras() });
        assert_eq!(written.data(0xd3, 0x05), [[number], [0]], "{alignment:?}");
    }
    // One and a half lines, in 65536ths, and back.
    let half = LineSpacing::Multiple(Lines::new(3, 2));
    let written = between(ParaProps { line_spacing: Some(half), ..paras() });
    assert_eq!(written.data(0xd3, 0x01), [[0, 0x80, 1, 0], [0, 0, 1, 0]]);
    // As high as it says, and at least so high, for which version 9 has a second word.
    let written = between(ParaProps { line_spacing: Some(LineSpacing::Exactly(wpu(240))), ..paras() });
    assert_eq!(written.data(0xd3, 0x00), [[240, 0], [0, 0]]);
    let written = between(ParaProps { line_spacing: Some(LineSpacing::AtLeast(wpu(240))), ..paras() });
    assert_eq!(written.data(0xd3, 0x00), [vec![0, 0, 240, 0], vec![0, 0]]);
}

#[test]
fn room_between_paragraphs() {
    // Both count. A hard return has it, as lines of its letters, of which the first is its own.
    let first = ParaProps { below: Some(wpu(100)), ..paras() };
    let second = ParaProps { above: Some(wpu(233)), ..paras() };
    let of = |props| paragraph(props, vec![Inline::text("a")]);
    let written = save(&document(vec![of(first), of(second), plain("b")]));
    assert_eq!(written.losses.iter().count(), 0);
    let below: Vec<f64> =
        written.data(0xd3, 0x0a).iter().map(|data| f64::from(long(data, 0)) / 65536.0).collect();
    assert_eq!(below.len(), 2);
    assert!((below[0] - 2.43).abs() < 0.01 && (below[1] - 1.0).abs() < 0.01, "{below:?}");

    // Below a line of 1 unit it is a number of its own, as later versions have it.
    let low =
        ParaProps { below: Some(wpu(103)), line_spacing: Some(LineSpacing::Exactly(wpu(1))), ..paras() };
    let written = save_whole(&document(vec![paragraph(low, vec![Inline::text("a")]), plain("b")]));
    assert_eq!(written.data(0xd3, 0x0a), [[0, 0, 1, 0, 103, 0], [0, 0, 1, 0, 0, 0]]);

    // What comes after no paragraph is itself further down.
    let above = ParaProps { above: Some(wpu(120)), ..paras() };
    let on_new_page = ParaProps { page_break_before: Some(true), ..above.clone() };
    let of = |props| paragraph(props, vec![Inline::text("a")]);
    let written = save_whole(&document(vec![of(above), of(on_new_page)]));
    assert_eq!(written.data(0xd4, 5), [[0, 120, 0]; 2]);
}

// Pages.

fn section(start: SectionStart, text: &str) -> Section {
    Section { start, blocks: vec![plain(text)], ..Section::default() }
}

fn sections(sections: Vec<Section>) -> Document {
    Document { sections, ..Document::default() }
}

#[test]
fn how_sections_start() {
    use SectionStart::*;
    let written = save_whole(&sections(
        [Page, Continuous, Page, OddPage, EvenPage].map(|start| section(start, "a")).to_vec(),
    ));
    // A hard return ends the line on the same page, and a hard page the others.
    assert_eq!(written.flow(), "a<cc>a<c7>a<c7>a<c7>a");
    // Whether the page has to have an odd number.
    assert_eq!(written.data(0xd3, 0x13), [[1], [0]]);
}

#[test]
fn a_paragraph_on_a_new_page_and_breaks() {
    let new = ParaProps { page_break_before: Some(true), ..paras() };
    let breaks = |kind| {
        paragraph(paras(), vec![Inline::text("c"), inline(InlineKind::Break(kind)), Inline::text("d")])
    };
    let written = save(&document(vec![
        plain("a"),
        paragraph(new, vec![Inline::text("b")]),
        breaks(Break::Page),
        breaks(Break::Column),
    ]));
    assert_eq!(written.flow(), "a<c7>b<cc>c<c7>d<cc>c<c7>d");
    // Such a code ends the paragraph too, and without columns the next one is on the next page.
    assert_eq!(written.lost(), [(What::ParagraphFormat, How::Approximated, 2)]);
}

#[test]
fn paper_and_margins() {
    let page = Page {
        width: wpu(14_000),
        height: wpu(9000),
        margins: Sides { top: wpu(700), right: wpu(800), bottom: wpu(900), left: wpu(1000) },
        ..Page::default()
    };
    let written = save_whole(&sections(vec![Section { page, ..section(SectionStart::Page, "a") }]));
    // The number of the form in the program's list, how high and how wide it is, its kind, and that it lies on its side.
    let [paper] = &written.data(0xd1, 0x11)[..] else { panic!("other paper") };
    assert_eq!((word(paper, 3), word(paper, 5), paper[8]), (9000, 14_000, 1));
    assert_eq!([written.numbers(0xd1, 0), written.numbers(0xd1, 1)], [[700], [900]]);
    let sides = [0, 1].map(|which| {
        let first = written.parts();
        all(&first.text, 0xd2, which).last().map(|(_, data)| word(data, 0))
    });
    assert_eq!(sides, [Some(1000), Some(800)]);
}

fn one(text: &str) -> Option<Vec<Block>> {
    Some(vec![plain(text)])
}

/// The headers and footers that codes name: which, on which pages, and the text; nothing for one that ends.
fn bands(written: &Written) -> Vec<(u8, u8, String)> {
    let text = written.parts().text;
    let of = |(_, code)| match code {
        Code::Group(g) if g.group == 0xd6 => {
            let packet = word(g.packets, 0);
            let text = (packet > 0).then(|| flow(written.packet(packet).texts().next().unwrap()));
            Some((g.which, g.data[0], text.unwrap_or_default()))
        }
        _ => None,
    };
    codes(&text).filter_map(of).collect()
}

#[test]
fn headers_and_footers() {
    let page = Page {
        margins: Sides { top: wpu(1200), right: wpu(1200), bottom: wpu(1200), left: wpu(1200) },
        header: wpu(600),
        footer: wpu(500),
        ..Page::default()
    };
    let first = Section {
        page,
        headers: Bands { other: one("head"), ..Default::default() },
        footers: Bands { other: one("foot"), ..Default::default() },
        ..section(SectionStart::Page, "a")
    };
    let second = Section {
        page,
        footers: Bands { other: Some(Vec::new()), ..Default::default() },
        ..section(SectionStart::Page, "b")
    };
    let written = save_whole(&sections(vec![first, second]));
    // Header A and footer A are on all pages, until the footer ends.
    let expected = [(0, 3, "head"), (2, 3, "foot"), (2, 0, "")];
    assert_eq!(bands(&written), expected.map(|(which, pages, text)| (which, pages, text.to_owned())));
    // The margin is that of the header, whose line is 233 high, and the rest is the room between it and the text.
    assert_eq!(written.numbers(0xd1, 0), [600]);
    assert_eq!(written.numbers(0xd1, 0x1a), [600 - 233]);
    // Without a footer the margin is that of the text again, and the room as it always is.
    assert_eq!(written.numbers(0xd1, 1), [500, 1200]);
    assert_eq!(written.numbers(0xd1, 0x1b), [700 - 233, 200]);
}

#[test]
fn headers_of_odd_and_even_and_first_pages() {
    let headers = Bands { other: one("odd"), even: one("even"), first: one("first") };
    let both = Section { headers, first_page_differs: true, ..section(SectionStart::Page, "a") };
    let blocks = vec![plain("a"), plain("b")];
    let written =
        save_whole(&Document { even_pages_differ: true, ..sections(vec![Section { blocks, ..both }]) });
    // The one of the first page is there on all, until the others come in the text of that page: those are from the next page on.
    let expected = [(0, 3, "first"), (0, 1, "odd"), (1, 2, "even")];
    assert_eq!(bands(&written), expected.map(|(which, pages, text)| (which, pages, text.to_owned())));

    // What only is not on the first page is kept from it: bits 2 and 3 are for the headers.
    let headers = Bands { other: one("head"), first: Some(Vec::new()), ..Default::default() };
    let none = Section { headers, first_page_differs: true, ..section(SectionStart::Page, "a") };
    let written = save_whole(&sections(vec![none]));
    assert_eq!(bands(&written), [(0, 3, "head".to_owned())]);
    assert_eq!(written.data(0xd1, 0x02), [[0b1100]]);
}

#[test]
fn numbers_of_pages() {
    let number = Section {
        first_page: Some(7),
        page_numbers: NumberKind::LowerRoman,
        align: VerticalAlign::Middle,
        ..section(SectionStart::Page, "a")
    };
    let text = vec![inline(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }))];
    let written = save_whole(&sections(vec![Section { blocks: vec![paragraph(paras(), text)], ..number }]));
    // That the number is new, 7; and that it is a small Roman one.
    assert_eq!(written.data(0xd8, 0x02).iter().map(|data| word(data, 2)).collect::<Vec<_>>(), [7]);
    assert_eq!(written.data(0xd9, 0x02).iter().map(|data| data[1]).collect::<Vec<_>>(), [3]);
    // The text stands in the middle of the page.
    assert_eq!(written.data(0xd1, 0x05), [[1]]);
    // What a code shows stands between it and its end. The program works out itself what it is.
    assert_eq!(written.flow(), "[d9.2][d8.2][da.4]1[da.5]");
}

#[test]
fn columns() {
    let even = Columns { count: 3, gap: wpu(300), ..Columns::default() };
    let uneven = vec![Column { width: wpu(2000), gap: wpu(400) }, Column { width: wpu(5400), gap: wpu(0) }];
    let uneven = Columns { count: 2, uneven, ..Columns::default() };
    let with = |columns| Section { columns, ..section(SectionStart::Continuous, "a") };
    let written = save_whole(&sections(vec![with(even), with(uneven), with(Columns::default())]));
    // Byte 5 has how many there are. Then come a width and a gap in turn, each after a byte that says that it is in 1/1200 inch.
    let columns: Vec<_> = written
        .data(0xd2, 0x02)
        .iter()
        .map(|data| (data[5], data[6..].chunks(3).map(|part| (part[0], word(part, 1))).collect::<Vec<_>>()))
        .collect();
    let fixed = |all: &[u16]| all.iter().map(|&width| (1, width)).collect::<Vec<_>>();
    let expected = [
        (3, fixed(&[2400, 300, 2400, 300, 2400])),
        (1, Vec::new()),
        (2, fixed(&[2000, 400, 5400])),
        (1, Vec::new()),
    ];
    assert_eq!(columns, expected);
}

#[test]
fn what_pages_have_no_place_for() {
    let page = Page { gutter: wpu(100), ..Page::default() };
    let columns = Columns { count: 2, line: true, ..Columns::default() };
    let lost = |section: Section| save(&sections(vec![section])).lost();
    let plain = || section(SectionStart::Page, "a");
    assert_eq!(lost(Section { page, ..plain() }), [(What::Section, How::Approximated, 1)]);
    assert_eq!(lost(Section { columns, ..plain() }), [(What::Section, How::Dropped, 1)]);
    let align = VerticalAlign::Bottom;
    assert_eq!(lost(Section { align, ..plain() }), [(What::Section, How::Dropped, 1)]);
}

// Notes, marks and fields.

#[test]
fn notes_have_a_packet_with_their_text() {
    let note = |id| inline(InlineKind::Note(NoteId(id)));
    let text = vec![Inline::text("a"), note(0), Inline::text("b"), note(1)];
    let number = Inline::new(InlineKind::NoteNumber);
    let below = vec![paragraph(paras(), vec![number, Inline::text(" below")])];
    let mut whole = document(vec![paragraph(paras(), text)]);
    let of = |kind| Note { kind, mark: None, blocks: below.clone() };
    whole.notes = vec![of(NoteKind::Footnote), of(NoteKind::Endnote)];
    let written = save_whole(&whole);
    // What a code shows is between it and its end: the number, that is raised.
    let shown = |code: &str| format!("{{f2 5}}[da.{code}{{f3 5}}");
    let expected = format!("a[d7.0]{}[d7.1]b[d7.2]{}[d7.3]", shown("e]1[da.f]"), shown("10]1[da.11]"));
    assert_eq!(written.flow(), expected);
    for (which, number) in [(0, "[da.e]1[da.f]"), (2, "[da.10]1[da.11]")] {
        let [(packets, _)] = &written.all(0xd7, which)[..] else { panic!("other notes") };
        let packet = written.packet(packets[0]);
        assert_eq!(packet.texts().map(flow).collect::<Vec<_>>(), [format!("{number} below")]);
    }
}

#[test]
fn links_bookmarks_and_dates() {
    let link = |target: &str| {
        let kind = FieldKind::Link(target.into());
        inline(InlineKind::Field(Field { kind, result: vec![Inline::text("go")] }))
    };
    let mark = |mark| inline(InlineKind::Bookmark(mark));
    let date = Field { kind: FieldKind::Date, result: vec![Inline::text("today")] };
    let text = vec![
        mark(Bookmark::Start("here".into())),
        link("#here"),
        mark(Bookmark::End("here".into())),
        link("https://example.org/a"),
        inline(InlineKind::Field(date)),
    ];
    let written = save_whole(&document(vec![paragraph(paras(), text)]));
    let name = |packet: u16, at: usize| name_in(&written.packet(packet).data, at);
    // The first packet is the file, and the second the place in it; 0 is for none. The byte says that it goes to a place.
    let links = written.all(0xd4, 0x34);
    let of = |(packets, data): &(Vec<u16>, Vec<u8>)| {
        let names = packets.iter().filter(|&&n| n > 0).map(|&n| (written.packet(n).kind, name(n, 0)));
        (packets.iter().position(|&n| n > 0), names.collect::<Vec<_>>(), data.clone())
    };
    let expected = [
        (Some(1), vec![(0x17, "here".to_owned())], vec![1]),
        (Some(0), vec![(0x07, "https://example.org/a".to_owned())], vec![1]),
    ];
    assert_eq!(links.iter().map(of).collect::<Vec<_>>(), expected);
    let marks = written.all(0xd4, 0x25);
    assert_eq!(name(marks[0].0[0], 4), "here");
}

// Tables and pictures.

fn cell_of(width: i64, text: &str) -> Cell {
    Cell { width: wpu(width), blocks: vec![plain(text)], ..Cell::default() }
}

fn row_of(cells: Vec<Cell>) -> Row {
    Row { cells, ..Row::default() }
}

fn table(rows: Vec<Row>) -> Written {
    save(&document(vec![Block::Table(Table { rows })]))
}

/// The cells one after another: the code before each, the packets with its lines (above, left, below and right) and its shade, and what
/// else that code says: parts that start and end with their number.
fn cells(written: &Written) -> Vec<(u8, Vec<u16>, Vec<Vec<u8>>)> {
    let text = written.parts().text;
    let of = |(_, code)| {
        let Code::Group(Group { group: 0xd0, which: which @ (0x0a | 0x0b), packets, data, .. }) = code else {
            return None;
        };
        // First how long what the program worked out itself is.
        let (mut rest, mut parts) = (&data[2 + usize::from(word(data, 0))..], Vec::new());
        while let Some(&number) = rest.first() {
            // What an 0x80 has is longer if the row has a height.
            let len = match number {
                0x80 => 3 + if rest[1] & 2 == 0 { 0 } else { 2 },
                0x84 => 9,
                0x85 => 4,
                0x8b => 3,
                _ => panic!("{number:x} in {data:02x?}"),
            };
            assert_eq!(rest[len - 1], number);
            parts.push(rest[..len - 1].to_vec());
            rest = &rest[len..];
        }
        Some((which, packets.chunks(2).map(|pair| word(pair, 0)).collect(), parts))
    };
    codes(&text).filter_map(of).collect()
}

fn border(kind: BorderKind, width: i64) -> Option<Border> {
    Some(Border { kind, width: wpu(width), color: Color::Auto })
}

#[test]
fn a_table() {
    let mut first = row_of(vec![cell_of(2000, "a"), cell_of(3000, "b")]);
    (first.heading, first.height) = (true, RowHeight::Exactly(wpu(400)));
    let second = row_of(vec![cell_of(5000, "wide")]);
    let whole = document(vec![Block::Table(Table { rows: vec![first, second] }), plain("c")]);
    let written = save_whole(&whole);
    // Its start, its columns, and then a code before each row and before each other cell.
    assert_eq!(written.flow(), "[d4.2a][d4.2c][d4.2c][d4.2b][d0.b]a[d0.a]b[d0.b]wide[d0.11]c");
    let columns = written.data(0xd4, 0x2c);
    assert_eq!(columns.iter().map(|data| word(data, 1)).collect::<Vec<_>>(), [2000, 3000]);
    // A row: 4 for a heading and 2 for a height of its own. A cell: how many columns and rows it is.
    let cells = cells(&written);
    assert!(cells[0].2.contains(&vec![0x80, 6, 0x90, 1]), "{cells:?}");
    assert!(cells[2].2.contains(&vec![0x85, 2, 1]), "{cells:?}");
}

#[test]
fn cells_that_are_joined() {
    let with = |join, cells: Vec<Cell>| {
        row_of(
            cells
                .into_iter()
                .enumerate()
                .map(|(i, cell)| if i == 0 { Cell { join, ..cell } } else { cell })
                .collect(),
        )
    };
    let rows = vec![
        with(CellJoin::First, vec![cell_of(3000, "a"), cell_of(1000, "b")]),
        with(CellJoin::WithAbove, vec![cell_of(3000, ""), cell_of(1000, "c")]),
        row_of(vec![cell_of(1000, "d"), cell_of(2000, "e"), cell_of(1000, "f")]),
    ];
    let written = table(rows);
    assert_eq!(written.lost(), []);
    let spans: Vec<_> = cells(&written)
        .iter()
        .map(|(which, _, parts)| {
            (*which, parts.iter().find(|part| part[0] == 0x85).map(|part| [part[1], part[2]]))
        })
        .collect();
    // Bit 7 says of a cell that it is under another one: in the number of columns, as files have it. The description has it otherwise.
    let expected = [
        (0x0b, Some([2, 2])),
        (0x0a, None),
        (0x0b, Some([0x82, 1])),
        (0x0a, None),
        (0x0b, None),
        (0x0a, None),
        (0x0a, None),
    ];
    assert_eq!(spans, expected);
}

#[test]
fn lines_and_shades_of_cells() {
    let mut row = row_of(vec![cell_of(2000, "a"), cell_of(3000, "b")]);
    let double = border(BorderKind::Double, 16);
    row.cells[0].borders = Sides { top: double, left: double, ..Sides::default() };
    row.cells[1].fill = Color::Rgb(grey(200));
    row.cells[1].align = VerticalAlign::Bottom;
    let written = table(vec![row]);
    assert_eq!(written.lost(), []);
    let cells = cells(&written);
    let [(_, first, _), (_, second, of_second)] = &cells[..] else { panic!("{cells:?}") };
    let kind = |packet: u16| if packet == 0 { 0 } else { written.packet(packet).kind };
    // The lines above and to the left have a packet, and the shade too.
    assert_eq!(first.iter().map(|&n| kind(n)).collect::<Vec<_>>(), [0x42, 0x42]);
    assert_eq!(first[0], first[1]);
    assert_eq!(second.iter().map(|&n| kind(n)).collect::<Vec<_>>(), [0, 0, 0, 0, 0x43]);
    // Bit 1 says that it has an alignment of its own: 2 is below.
    assert!(of_second.iter().any(|part| part[0] == 0x84 && part[3] == 2), "{of_second:?}");
}

#[test]
fn where_tables_stand() {
    let of = |alignment, left| {
        let mut row = row_of(vec![cell_of(2000, "a")]);
        (row.alignment, row.left) = (alignment, wpu(left));
        let written = table(vec![row]);
        assert_eq!(written.lost(), []);
        let data = &written.data(0xd4, 0x2a)[0];
        (data[1] & 7, word(data, 2))
    };
    // At the left margin, at the right one, between them, and at a place from the edge of the paper.
    assert_eq!(of(Alignment::Left, 0).0, 0);
    assert_eq!(of(Alignment::Right, 0).0, 1);
    assert_eq!(of(Alignment::Center, 0).0, 2);
    assert_eq!(of(Alignment::Left, 500), (4, 1700));
}

#[test]
fn a_table_in_a_cell() {
    let inner = Table { rows: vec![row_of(vec![cell_of(500, "b"), cell_of(500, "c")])] };
    let mut outer = cell_of(2000, "a");
    outer.blocks.push(Block::Table(inner));
    let written = table(vec![row_of(vec![outer])]);
    // It is in a box that stands like a letter, in a line of its own.
    assert_eq!(written.flow(), "[d4.2a][d4.2c][d4.2b][d0.b]a<cc>[df.0][d0.11]");
    assert_eq!(written.lost(), []);
    let (packets, _) = &written.all(0xdf, 0)[0];
    let [style, text, 0] = packets[..] else { panic!("{packets:?}") };
    assert_eq!((written.packet(style).kind, written.packet(text).kind), (0x41, 8));
    let text = written.packet(text);
    assert_eq!(flow(text.texts().next().unwrap()), "[d4.2a][d4.2c][d4.2c][d4.2b][d0.b]b[d0.a]c[d0.11]");
    // It says its font by itself.
    assert_eq!(all(text.texts().next().unwrap(), 0xd4, 0x1a).len(), 1);
    let (again, losses) = read(&File::parse(&written.bytes).unwrap(), &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    let Block::Table(outer) = &again.sections[0].blocks[0] else { panic!("{again:?}") };
    let [Block::Paragraph(_), Block::Table(inner)] = &outer.rows[0].cells[0].blocks[..] else {
        panic!("{outer:?}")
    };
    assert_eq!(inner.rows[0].cells.iter().map(|cell| cell.width).collect::<Vec<_>>(), [wpu(500); 2]);
}

#[test]
fn a_table_with_a_note_in_a_cell_becomes_text() {
    let noted = paragraph(paras(), vec![Inline::text("b"), inline(InlineKind::Note(NoteId(0)))]);
    let noted = Cell { blocks: vec![noted], ..cell_of(500, "") };
    let inner = Table { rows: vec![row_of(vec![noted, cell_of(500, "c")])] };
    let outer = Cell { blocks: vec![plain("a"), Block::Table(inner)], ..cell_of(2000, "") };
    let mut whole = document(vec![Block::Table(Table { rows: vec![row_of(vec![outer])] })]);
    whole.notes = vec![Note { kind: NoteKind::Footnote, mark: None, blocks: vec![plain("d")] }];
    let written = save(&whole);
    assert_eq!(written.lost(), [(What::Table, How::Replaced, 1)]);
    assert_eq!(
        written.flow(),
        "[d4.2a][d4.2c][d4.2b][d0.b]a<cc>b[d7.0]{f2 5}[da.e]1[da.f]{f3 5}[d7.1]<cc>c[d0.11]"
    );
}

#[test]
fn pictures() {
    let picture = |kind, data: &[u8]| Picture { kind, data: data.to_vec().into() };
    let placed = |id, side: Option<i64>| {
        let (width, height) = (side.map(wpu), side.map(|side| wpu(2 * side)));
        inline(InlineKind::Picture(PlacedPicture { width, height, ..PlacedPicture::new(PictureId(id)) }))
    };
    let mut whole =
        document(vec![paragraph(paras(), vec![placed(0, Some(600)), placed(0, None), placed(1, None)])]);
    let graphic = b"\xffWPC\x10\0\0\0\x01\x16\x02\0\0\0\0\0rest";
    whole.pictures = vec![picture(PictureKind::Wpg, graphic), picture(PictureKind::Png, b"\x89PNG")];
    let written = save(&whole);
    // The program shows only pictures of its own kind.
    assert_eq!(written.lost(), [(What::Picture, How::Dropped, 1)]);
    assert_eq!(written.flow(), "[df.0][df.0]");
    let boxes = written.all(0xdf, 0);
    let contents = [&boxes[0], &boxes[1]].map(|(packets, _)| {
        assert_eq!(written.packet(packets[0]).kind, 0x41);
        packets[1]
    });
    // Both have the same packet, that names the one with the bytes of the picture.
    assert_eq!(contents[0], contents[1]);
    let content = written.packet(contents[0]);
    assert_eq!((content.kind, content.flags), (0x40, 1));
    let of_graphic = written.packet(content.children().next().unwrap());
    assert_eq!((of_graphic.kind, &of_graphic.data[..]), (0x6f, &graphic[..]));
    // After fourteen bytes, two lengths and flags comes where the box stands: flags, and then its width and height, each after a byte
    // that is 1 if the box is as large as what is in it.
    let sizes = [&boxes[0], &boxes[1]].map(|(_, data)| {
        assert_eq!(word(data, 22), 0x5c00);
        (data[29], word(data, 30), data[32], word(data, 33))
    });
    assert_eq!(sizes, [(0, 600, 0, 1200), (1, 0, 1, 0)]);
}

#[test]
fn a_part_of_a_picture() {
    let sides = |[top, right, bottom, left]: [i64; 4]| Sides { top, right, bottom, left }.map(wpu);
    let graphic = b"\xffWPC\x10\0\0\0\x01\x16\x02\0\0\0\0\0rest";
    for crop in [[0; 4], [10, 20, 30, 45], [-7, 0, 100, -33]].map(sides) {
        let placed = PlacedPicture {
            width: Some(wpu(601)),
            height: Some(wpu(333)),
            crop,
            ..PlacedPicture::new(PictureId(0))
        };
        let mut whole = document(vec![paragraph(paras(), vec![inline(InlineKind::Picture(placed.clone()))])]);
        whole.pictures = vec![Picture { kind: PictureKind::Wpg, data: graphic[..].into() }];
        let written = save(&whole);
        assert_eq!(written.lost(), []);
        let (again, losses) = docmeleon_wordperfect::six::open(&written.bytes, &Limits::default()).unwrap();
        assert!(losses.is_empty(), "{losses:?}");
        let Block::Paragraph(p) = &again.sections[0].blocks[0] else { panic!() };
        assert_eq!(p.inlines[0].kind, InlineKind::Picture(placed));
    }
}

#[test]
fn headers_that_have_no_place() {
    // A code in the only paragraph of the section would be on its first page.
    let headers = Bands { other: one("other"), first: one("first"), ..Default::default() };
    let first = Section { headers, first_page_differs: true, ..section(SectionStart::Page, "a") };
    let last = [first.clone()].to_vec();
    let followed = [first, section(SectionStart::Page, "b")].to_vec();
    for sections in [last, followed].map(sections) {
        assert_eq!(save(&sections).lost(), [(What::Header, How::Dropped, 1)]);
    }
}

#[test]
fn a_header_with_only_a_line() {
    let borders = Borders {
        sides: Sides { bottom: border(BorderKind::Single, 16), ..Sides::default() },
        ..Borders::default()
    };
    let line = paragraph(ParaProps { borders: Some(borders), ..paras() }, Vec::new());
    let headers = Bands { other: Some(vec![line]), ..Default::default() };
    let written = save_whole(&sections(vec![Section { headers, ..section(SectionStart::Page, "a") }]));
    assert_eq!(bands(&written).len(), 1);
}

#[test]
fn signs_of_fonts() {
    let of = |font: &str, text: &str| looks(CharProps { font: Some(font.into()), ..chars() }, text);
    // A bullet and a letter of Symbol, and an arrow of Wingdings.
    let all = vec![of("Symbol", "\u{f0b7}\u{f061}"), of("Wingdings", "\u{f0d8}")];
    let written = save_whole(&document(vec![paragraph(paras(), all)]));
    assert_eq!(written.flow(), "{f0 0 4}{f0 1 8}{f0 226 5}");

    // One that is not known is a question mark, but before the item of a list it is a bullet.
    let unknown = of("Webdings", "\u{f061}");
    let label = Label { inlines: vec![unknown.clone()], ..Label::default() };
    let item = Paragraph { label: Some(label), inlines: vec![unknown], ..Paragraph::default() };
    let written = save(&document(vec![Block::Paragraph(item)]));
    assert_eq!(written.flow(), "{f0 0 4}?");
    assert_eq!(written.lost(), [(What::Character, How::Replaced, 2)]);
}

#[test]
fn room_in_cells() {
    let cell = Cell { width: wpu(3000), blocks: vec![plain("a")], ..Cell::default() };
    let row = |padding| Row { cells: vec![cell.clone()], padding, ..Row::default() };
    let of = |rows| document(vec![Block::Table(Table { rows }), plain("b")]);
    let beside = Sides { left: wpu(100), right: wpu(50), ..Sides::default() };
    let written = save_whole(&of(vec![row(beside)]));
    assert_eq!(written.data(0xd4, 0x2c)[0][..7], [0, 0xb8, 0x0b, 100, 0, 50, 0]);
    // There is none above and below the text.
    let written = save(&of(vec![row(beside), row(Sides { top: wpu(20), ..beside })]));
    assert_eq!(written.lost(), [(What::Table, How::Approximated, 1)]);
}
