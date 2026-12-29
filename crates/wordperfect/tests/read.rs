//! What the codes of a WordPerfect file become in a document.

mod build;

use build::{Font, *};
use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Rgb, Unit, What};
use docmeleon_text::*;
use docmeleon_wordperfect::{File, Packet, Version, open, version};

fn read_file(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).expect("a document")
}

/// Reads a text of WordPerfect 5.1, in a file with nothing before it.
fn read(text: Vec<u8>) -> (Document, Losses) {
    read_file(&file(Vec::new(), &[], text, Version::V51))
}

/// The paragraphs of a text of one section that has no losses.
fn read_text(text: Vec<u8>) -> Vec<Paragraph> {
    let (document, losses) = read(text);
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(document.sections.len(), 1);
    paragraphs(&document.sections[0].blocks)
}

fn paragraphs(blocks: &[Block]) -> Vec<Paragraph> {
    let paragraph = |block: &Block| match block {
        Block::Paragraph(p) => p.clone(),
        Block::Table(_) => panic!("no table"),
    };
    blocks.iter().map(paragraph).collect()
}

/// The text of a paragraph and of its label, with `^` for a tab, `*` for a picture, `[P]`, `[D]` and `[T]` for fields, `[0]` for a note and so on.
fn words_of(p: &Paragraph) -> String {
    let word = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "^".to_owned(),
        InlineKind::Picture(_) => "*".to_owned(),
        InlineKind::Field(field) => format!("[{}]", &format!("{:?}", field.kind)[..1]),
        InlineKind::Note(id) => format!("[{}]", id.0),
        InlineKind::NoteNumber => "[#]".to_owned(),
        InlineKind::Break(kind) => format!("[{kind:?}]"),
        other => panic!("{other:?}"),
    };
    p.typed_label().iter().chain(&p.inlines).map(word).collect()
}

/// The text of blocks, a table as its rows with `|` between the cells.
fn texts(blocks: &[Block]) -> Vec<String> {
    let mut all = Vec::new();
    for block in blocks {
        match block {
            Block::Paragraph(p) => all.push(words_of(p)),
            Block::Table(table) => all.extend(table.rows.iter().map(|row| {
                let cells: Vec<_> = row.cells.iter().map(|cell| texts(&cell.blocks).join("/")).collect();
                format!("|{}|", cells.join("|"))
            })),
        }
    }
    all
}

fn table(blocks: &[Block]) -> &Table {
    let mut tables = blocks.iter().filter_map(|block| match block {
        Block::Table(table) => Some(table),
        Block::Paragraph(_) => None,
    });
    let table = tables.next().expect("a table");
    assert!(tables.next().is_none());
    table
}

fn kinds(losses: &Losses) -> Vec<(What, How, u32)> {
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

/// The sections, each with how it starts and its text.
fn sections(document: &Document) -> Vec<(SectionStart, Vec<String>)> {
    document.sections.iter().map(|section| (section.start, texts(&section.blocks))).collect()
}

/// The text of what is above or below the pages: of those without their own, of the first one, and of even ones.
fn bands(bands: &Bands) -> [Option<String>; 3] {
    [&bands.other, &bands.first, &bands.even].map(|band| band.as_ref().map(|blocks| texts(blocks).join("/")))
}

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|&text| text.to_owned()).collect()
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

/// The left edge, the first line from there, and the right edge; what is not said is that of the page.
fn edges(p: &Paragraph) -> [Length; 3] {
    [p.props.left, p.props.first_line, p.props.right].map(Option::unwrap_or_default)
}

fn stops(p: &Paragraph) -> Vec<(Length, TabKind, TabLeader)> {
    p.props.tabs.iter().flatten().map(|tab| (tab.position, tab.kind, tab.leader)).collect()
}

fn chars(p: &Paragraph) -> Vec<&CharProps> {
    p.inlines.iter().map(|inline| &inline.props).collect()
}

fn points(n: i64) -> Option<Length> {
    Some(Length::points(n))
}

// The file.

#[test]
fn what_is_wordperfect() {
    for of in [Version::V50, Version::V51] {
        let bytes = file(Vec::new(), &[], text!["Hello", HRT], of);
        assert_eq!(version(&bytes), Some(of));
        assert_eq!(File::parse(&bytes).unwrap().to_bytes(), bytes);
        let with = |at: usize, byte: u8| {
            let mut bytes = bytes.clone();
            bytes[at] = byte;
            File::parse(&bytes).map(|file| file.version())
        };
        assert_eq!(with(12, 1), Err(Error::Protected));
        assert_eq!(with(10, 2), Err(Error::UnsupportedVersion));
        // Files of the program that are no documents: a macro, and a graphic.
        assert_eq!((with(9, 1), with(9, 22)), (Err(Error::NotThisFormat), Err(Error::NotThisFormat)));
    }
    for other in [&b""[..], b"\xffWPC", b"{\\rtf1 }", &[0; 100]] {
        assert_eq!((version(other), File::parse(other)), (None, Err(Error::NotThisFormat)));
    }
}

#[test]
fn parts_come_back() {
    // More packets than a block of the index has room for.
    let packets: Vec<Packet<'static>> = (20..31).map(|kind| packet(kind, vec![kind as u8; 5])).collect();
    let bytes = file(packets.clone(), &[b"one", b"", b"three"], text!["Text", HRT], Version::V51);
    let limits = Limits::default();
    let file = File::parse(&bytes).unwrap();
    let parts = file.parts(&limits).unwrap();
    assert_eq!((parts.damaged, &parts.packets, &parts.text[..]), (0, &packets, &b"Text\x0a"[..]));
    assert_eq!(parts.pictures, [&b"one"[..], b"", b"three"]);
    // The text starts behind the end.
    let mut damaged = bytes.clone();
    damaged[4..8].copy_from_slice(&(bytes.len() as u32 + 1).to_le_bytes());
    let (document, losses) = read_file(&damaged);
    assert_eq!(kinds(&losses), [(What::Damage, How::Dropped, 1)]);
    assert_eq!(sections(&document), [(SectionStart::Page, vec![String::new()])]);
}

#[test]
fn an_empty_text_is_a_paragraph() {
    assert_eq!(read_text(Vec::new()), [Paragraph::default()]);
    assert_eq!(read_text(text![HRT, HRT, "a"]).len(), 3);
}

#[test]
fn the_summary() {
    let of = |data: Vec<u8>, version| {
        let (document, losses) = read_file(&file(vec![packet(1, data)], &[], text!["a"], version));
        (document.info, kinds(&losses))
    };
    let old =
        text!["December 27, 2026         \0", "Name\0", "Subject\0", "Author\0", "Typist\0", "One\x0aTwo\0"];
    let expected = Info {
        title: some("Name"),
        subject: some("Subject"),
        author: some("Author"),
        keywords: None,
        comment: some("One\nTwo"),
    };
    let lost = [(What::Info, How::Dropped, 2)];
    assert_eq!(of(old.clone(), Version::V50), (expected.clone(), lost.to_vec()));
    // WordPerfect 5.1 keeps one of 5.0 as it is.
    assert_eq!(of(old, Version::V51), (expected.clone(), lost.to_vec()));
    // The name has no end of its own in WordPerfect 5.1: it is always 68 bytes, with spaces.
    let new = text![
        format!("{:25}\0{:68}{:20}\0", "December 27, 2026", "Name", "Letter"),
        text!["Subject\0", "Author\0", "Typist\0", "One\x0aTwo\0", "Account\0", "Keys\0"],
        [[0xff], [0; 1]].concat(),
        [0; 9],
        [0xff],
    ];
    let expected = Info { keywords: some("Keys"), ..expected };
    assert_eq!(of(new, Version::V51), (expected, vec![(What::Info, How::Dropped, 4)]));
}

#[test]
fn a_zero_in_a_character_ends_no_name() {
    // The first letter of a Greek or a Cyrillic name has the number zero in its set.
    let alpha = fixed(0xc0, &[0, 200]);
    let summary = text!["\0", "a", alpha, "b\0", "Subject\0", "\0\0\0"];
    let (document, losses) = read_file(&file(vec![packet(1, summary)], &[], text!["a"], Version::V50));
    let title = document.info.title.unwrap();
    assert!(title.starts_with('a') && title.ends_with('b'), "{title}");
    assert_eq!(document.info.subject, some("Subject"));
    assert_eq!(kinds(&losses), [(What::Character, How::Dropped, 1)]);

    let style = text![fixed(0xc0, &[0, 200]), " ", PAGE_NUMBER];
    let style = text![style, vec![0; 30 - style.len()]];
    let numbered = text![group(0xd3, 18, &text![[0; 30], style]), number_at(6), "a", HRT];
    let (document, _) = read(numbered);
    assert_eq!(bands(&document.sections[0].footers)[0], some("\u{fffd} [P]"));

    let reference = text![[0], "tag", fixed(0xc0, &[0, 200]), "x", [0], "12"];
    let (document, _) = read(text!["See ", group(0xd7, 7, &reference), "."]);
    assert_eq!(texts(&document.sections[0].blocks), ["See 12."]);
}

// Characters.

#[test]
fn letters_and_spaces() {
    // A hard space, hyphens that are always there, hyphens for the end of a line, and a place where a word may break.
    let all = read_text(text!["a", [0xa0], "b", [0xa9], "c", [0xac], "d", [0x93], "e", HRT]);
    assert_eq!(words_of(&all[0]), "a\u{a0}b-c\u{ad}d\u{200b}e");
    // A character that is in no set.
    let (document, losses) = read(text!["a", fixed(0xc0, &[1, 200]), "b"]);
    assert_eq!(texts(&document.sections[0].blocks), ["a\u{fffd}b"]);
    assert_eq!(kinds(&losses), [(What::Character, How::Replaced, 1)]);
}

#[test]
fn a_letter_that_changes_where_a_word_breaks() {
    // Between these two letters stands the one for a line, and then the one for a word that breaks there.
    let all = read_text(text!["Zu", fixed(0xc7, &[0, b'c', 0, b'k', 0]), [0xac], "ker", HRT]);
    assert_eq!(words_of(&all[0]), "Zuc\u{ad}ker");
    let all = read_text(text!["a", fixed(0xc7, &[1, 0, 0, b'k', 0]), "b", HRT]);
    assert_eq!(words_of(&all[0]), "ab");
}

#[test]
fn attributes() {
    let of = |attribute: u8| {
        let all = read_text(text!["a", on(attribute), "b", off(attribute), "c", HRT]);
        assert_eq!(chars(&all[0]).len(), 3, "{attribute}");
        assert_eq!((chars(&all[0])[0], chars(&all[0])[2]), (&CharProps::default(), &CharProps::default()));
        chars(&all[0])[1].clone()
    };
    let none = CharProps::default;
    // Without other sizes in the list of fonts they are parts of the font's own: 12 points here.
    for (attribute, tenths) in [(0, 240), (1, 180), (2, 144), (3, 96), (4, 72)] {
        let size = Some(Length::new(tenths, Unit::per_inch(720)));
        assert_eq!(of(attribute), CharProps { size, ..none() });
    }
    assert_eq!(of(5), CharProps { position: Some(Position::Super), ..none() });
    assert_eq!(of(6), CharProps { position: Some(Position::Sub), ..none() });
    assert_eq!(of(7), CharProps { outline: Some(true), ..none() });
    assert_eq!(of(8), CharProps { italic: Some(true), ..none() });
    assert_eq!(of(9), CharProps { shadow: Some(true), ..none() });
    assert_eq!(of(11), CharProps { underline: Some(Underline::Double), ..none() });
    assert_eq!(of(12), CharProps { bold: Some(true), ..none() });
    assert_eq!(of(13), CharProps { strike: Some(Strike::Single), ..none() });
    assert_eq!(of(14), CharProps { underline: Some(Underline::Single), ..none() });
    assert_eq!(of(15), CharProps { capitals: Some(Capitals::Small), ..none() });
    // One that there is not.
    assert_eq!(read_text(text!["a", on(16), "b", on(200), "c", HRT])[0].inlines, [Inline::text("abc")]);
    let (document, losses) = read(text!["a", on(REDLINE), "b", off(REDLINE), "c"]);
    assert_eq!(texts(&document.sections[0].blocks), ["abc"]);
    assert_eq!(kinds(&losses), [(What::Revision, How::Dropped, 1)]);
}

#[test]
fn attributes_overlap_and_go_on() {
    let all = read_text(text![on(BOLD), "a", on(ITALIC), "b", HRT, off(BOLD), "c", off(ITALIC), "d", HRT]);
    let looks: Vec<_> = all.iter().flat_map(chars).map(|c| (c.bold, c.italic)).collect();
    let yes = Some(true);
    assert_eq!(looks, [(yes, None), (yes, yes), (None, yes), (None, None)]);
    // The end of the paragraph is as high as what holds there.
    assert_eq!((all[0].mark.bold, all[0].mark.italic), (yes, yes));
    assert_eq!(all[1].mark, CharProps::default());
}

#[test]
fn how_spaces_are_underlined() {
    // Bit 0 is for spaces and bit 1 for tabs.
    let mode = |mode| group(0xd3, 1, &[0, mode]);
    let all = read_text(text![mode(0), on(UNDERLINE), "a b", mode(1), "c d", mode(3), "e", mode(2), "f"]);
    let lines: Vec<_> = chars(&all[0]).iter().map(|c| c.underline).collect();
    assert_eq!(lines, [Underline::Words, Underline::Single, Underline::Words].map(Some));
}

#[test]
fn colours_and_languages() {
    let language = |name: &str| group(0xd3, 17, &text![[0, 0], name]);
    let all = read_text(text!["a", color([255, 0, 0]), "b", language("NL"), "c", color([0; 3]), "d"]);
    let red = Some(Color::Rgb(Rgb::from_bytes([255, 0, 0])));
    let dutch = Some("nl-NL".into());
    let expected = [
        &CharProps::default(),
        &CharProps { color: red, ..CharProps::default() },
        &CharProps { color: red, language: dutch.clone(), ..CharProps::default() },
        &CharProps { language: dutch, ..CharProps::default() },
    ];
    assert_eq!(chars(&all[0]), expected);
}

// Fonts.

fn with_fonts(fonts: &[Font], text: Vec<u8>, version: Version) -> Document {
    let (document, losses) = read_file(&file(font_packets(fonts, version), &[], text, version));
    assert!(losses.is_empty(), "{losses:?}");
    document
}

#[test]
fn fonts_of_the_list() {
    for version in [Version::V50, Version::V51] {
        let bold = Font { name: "Helvetica-Bold", size: 900, flags: 0x90, check: 5, family: 9, ..TIMES };
        let slanted = Font { name: "Univers Italic (Scalable)", size: 500, flags: 0x58, check: 6, ..TIMES };
        let code = |number, of| font(number, of, version);
        let text = text!["a", code(1, bold), "b", code(2, slanted), "c", code(0, TIMES), "d", HRT];
        let document = with_fonts(&[TIMES, bold, slanted], text, version);
        // A text starts with the first font of the list.
        let default = &document.default_chars;
        assert_eq!((default.font.as_deref(), default.size), (Some("Times"), points(12)));
        assert_eq!((default.bold, default.italic), (Some(false), Some(false)));
        let all = paragraphs(&document.sections[0].blocks);
        let helvetica = CharProps {
            font: Some("Helvetica".into()),
            size: points(18),
            bold: Some(true),
            ..CharProps::default()
        };
        let univers = CharProps {
            font: Some("Univers".into()),
            size: points(10),
            italic: Some(true),
            ..CharProps::default()
        };
        assert_eq!(chars(&all[0]), [&CharProps::default(), &helvetica, &univers, &CharProps::default()]);
    }
}

#[test]
fn a_font_that_the_list_does_not_have() {
    for version in [Version::V50, Version::V51] {
        // The number is that of another list, so the check differs. The family is known by another number, the size by the code.
        let other = Font { size: 1200, check: 0x77, flags: 0x98, ..TIMES };
        let helvetica = Font { name: "Helvetica", check: 5, family: 9, ..TIMES };
        let text =
            text!["a", font(0, other, version), "b", font(9, Font { family: 1, ..other }, version), "c", HRT];
        let document = with_fonts(&[helvetica, TIMES], text, version);
        let all = paragraphs(&document.sections[0].blocks);
        let looks: Vec<_> =
            chars(&all[0]).iter().map(|c| (c.font.as_deref(), c.size, c.bold, c.italic)).collect();
        let yes = Some(true);
        let expected =
            [(None, None, None, None), (Some("Times"), points(24), yes, yes), (None, points(24), yes, yes)];
        assert_eq!(looks, expected);
    }
}

#[test]
fn sizes_that_the_printer_has() {
    // Which font stands for an attribute; 0xff is for none, and 0xfe for one that is not there now.
    let mut times = TIMES;
    times.for_attributes[..5].copy_from_slice(&[1, 0xff, 0xfe, 2, 9]);
    let large = Font { size: 1500, check: 1, ..TIMES };
    let small = Font { size: 450, check: 2, ..TIMES };
    for version in [Version::V50, Version::V51] {
        let with = |attribute| text![on(attribute), "a", off(attribute)];
        let text = text![with(0), with(1), with(2), with(3), with(4), HRT];
        let document = with_fonts(&[times, large, small], text, version);
        let all = paragraphs(&document.sections[0].blocks);
        let sizes: Vec<_> =
            chars(&all[0]).iter().map(|c| c.size.unwrap().in_units(Unit::per_inch(720))).collect();
        assert_eq!(sizes, [300, 180, 144, 90, 72]);
    }
}

#[test]
fn the_size_of_a_font_with_letters_all_as_wide() {
    // Ten letters to an inch, whatever the printer calls its size: Courier of 12 points.
    let courier = Font { name: "Courier 10 pitch", size: 500, width: 120, flags: 0x40, ..TIMES };
    let document = with_fonts(&[courier], text!["a"], Version::V51);
    let default = &document.default_chars;
    assert_eq!((default.font.as_deref(), default.size), (Some("Courier"), points(12)));
}

#[test]
fn fonts_with_nonsense_in_the_list() {
    // A name that starts behind the end, and more fonts than a code can name.
    let mut packets = font_packets(&vec![TIMES; 400], Version::V51);
    packets[1].data.to_mut()[18..20].copy_from_slice(&[0xff, 0xff]);
    let text = text!["a", font(255, TIMES, Version::V51), "b"];
    let (document, losses) = read_file(&file(packets, &[], text, Version::V51));
    assert!(losses.is_empty(), "{losses:?}");
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(chars(&all[0]).last().unwrap().font.as_deref(), Some("Times"));
}

// Paragraphs.

#[test]
fn margins_are_edges_of_paragraphs() {
    // The page has the margins of most of the text. The right one counts from the right of the paper.
    let text = text![
        text![margins(1800, 1200), "Short", HRT],
        text![margins(1500, 900), "By far the most of the text has these margins.", HRT],
        text![margins(1200, 1500), "Again others"],
    ];
    let (document, losses) = read(text);
    assert!(losses.is_empty(), "{losses:?}");
    let page = document.sections[0].page;
    assert_eq!((page.margins.left, page.margins.right), (wpu(1500), wpu(900)));
    let all = paragraphs(&document.sections[0].blocks);
    let none = Length::ZERO;
    let expected = [[wpu(300), none, wpu(300)], [none; 3], [wpu(-300), none, wpu(600)]];
    assert_eq!(all.iter().map(edges).collect::<Vec<_>>(), expected);
}

#[test]
fn indents() {
    let none = Length::ZERO;
    let edges_of = |text: Vec<u8>| edges(&read_text(text![text, HRT, "x"])[0]);
    // All of the paragraph starts at the first tab stop, or at the second.
    assert_eq!(edges_of(text![indent(1800, None), "a", SRT, "b"]), [wpu(600), none, none]);
    assert_eq!(edges_of(text![indent(1800, None), indent(2400, None), "a"]), [wpu(1200), none, none]);
    // At both sides.
    assert_eq!(edges_of(text![indent(1800, Some(600)), "a"]), [wpu(600), none, wpu(600)]);
    let twice = text![indent(1800, Some(600)), indent(2400, Some(600)), "a"];
    assert_eq!(edges_of(twice), [wpu(1200), none, wpu(1200)]);
    // Without a place in the code it is the next tab stop, at half inches.
    assert_eq!(edges_of(text![indent(0, None), "a"]), [wpu(600), none, none]);
    assert_eq!(edges_of(text![indent(0, None), indent(0, None), "a"]), [wpu(1200), none, none]);
    let more = fixed(0xc2, &text![[1], words(&[0; 4])]);
    assert_eq!(edges_of(text![more, "a"]), [wpu(600), none, wpu(600)]);
    // The first line hangs out by a release of the margin; or it is the only one that does not start at the margin.
    assert_eq!(edges_of(text![indent(1800, None), margin_release(1200), "a"]), [wpu(600), wpu(-600), none]);
    assert_eq!(edges_of(text![indent(1800, None), margin_release(0), "a"]), [wpu(600), wpu(-600), none]);
    assert_eq!(edges_of(text![margin_release(600), "a"]), [none, wpu(-600), none]);
    // It holds up to the end of the paragraph.
    let all = read_text(text![indent(1800, Some(600)), "a", fixed(0xc6, &[0; 4]), HRT, "b", HRT]);
    assert_eq!(edges(&all[1]), [none; 3]);
}

#[test]
fn text_before_an_indent_hangs() {
    let all = read_text(text!["1.", indent(1800, None), "a", SRT, "b", HRT]);
    assert_eq!(
        (words_of(&all[0]), edges(&all[0])),
        ("1.^a b".to_owned(), [wpu(600), wpu(-600), Length::ZERO])
    );
    assert_eq!(stops(&all[0]), []);
    // At a place where no tab stop is of itself there is one, so that the text starts there.
    let all =
        read_text(text![ruler(&[(1500, 0)], Some(1200), Version::V51), "-", indent(1500, None), "a", HRT]);
    assert_eq!(edges(&all[0]), [wpu(300), wpu(-300), Length::ZERO]);
    assert_eq!(stops(&all[0]), [(wpu(300), TabKind::Left, TabLeader::None)]);
}

#[test]
fn an_indent_after_the_first_line_is_lost() {
    // It holds for the lines after it only, in whatever way the first line ends.
    for end in [0x0d, 0x0b, 0x90, 0x91, 0x94, 0x95, 0xaa, 0xab, 0xad, 0xae] {
        let (document, losses) = read(text!["a ", [end], "b", indent(1800, None), "c", HRT]);
        assert_eq!(edges(&paragraphs(&document.sections[0].blocks)[0]), [Length::ZERO; 3], "{end:x}");
        assert_eq!(kinds(&losses), [(What::ParagraphFormat, How::Dropped, 1)], "{end:x}");
        // There is no line yet before the end of a page that comes first.
        let all = read_text(text!["a", HRT, [0x91], "b", indent(1800, None), "c", HRT]);
        assert_eq!(edges(&all[1]), [wpu(600), wpu(-600), Length::ZERO]);
    }
}

fn left(place: i64) -> (Length, TabKind, TabLeader) {
    (wpu(place), TabKind::Left, TabLeader::None)
}

#[test]
fn rulers() {
    let of = |ruler: Vec<u8>, left, version| {
        let (document, _) =
            read_file(&file(Vec::new(), &[], text![ruler, margins(left, 1200), "a", tab(0)], version));
        stops(&paragraphs(&document.sections[0].blocks)[0])
    };
    let kinds: Vec<_> = (0..8).map(|kind| (1500 + 300 * u16::from(kind), kind)).collect();
    let all = of(ruler(&kinds, Some(1200), Version::V51), 1200, Version::V51);
    let of_kinds = [TabKind::Left, TabKind::Center, TabKind::Right, TabKind::Decimal];
    let expected: Vec<_> = (0..8)
        .map(|n| {
            let leader = if n < 4 { TabLeader::None } else { TabLeader::Dots };
            (wpu(300 + 300 * n as i64), of_kinds[n % 4], leader)
        })
        .collect();
    assert_eq!(all, expected);
    // Stops that go along with the margin, and stops that stay where they are on the paper.
    let some = [(1500, 0), (3000, 0)];
    assert_eq!(of(ruler(&some, Some(1200), Version::V51), 2000, Version::V51), [left(300), left(1800)]);
    assert_eq!(of(ruler(&some, None, Version::V51), 2000, Version::V51), [left(1000)]);
    assert_eq!(of(ruler(&some, None, Version::V50), 1000, Version::V50), [left(500), left(2000)]);
    // One at every half inch is as if nothing is said.
    let plain: Vec<_> = (0..30).map(|n| (600 * n, 0)).collect();
    assert_eq!(of(ruler(&plain, Some(1200), Version::V51), 1200, Version::V51), []);
    let (document, _) = read(text!["a"]);
    assert_eq!(document.default_tab, Some(wpu(600)));
}

#[test]
fn tabs() {
    let of = |text: Vec<u8>| {
        let p = &read_text(text![text, HRT, "x"])[0];
        (words_of(p), stops(p))
    };
    let stop = |place, kind, leader| (wpu(place), kind, leader);
    let (none, dots) = (TabLeader::None, TabLeader::Dots);
    assert_eq!(of(text!["a", tab(1800), "b"]), ("a^b".to_owned(), vec![]));
    // A code says itself what kind of tab it is, whatever the ruler says.
    assert_eq!(
        of(text![jump(0x40, 3000), "1.5"]),
        ("^1.5".to_owned(), vec![stop(1800, TabKind::Decimal, none)])
    );
    assert_eq!(of(text![jump(0x48, 3000), "a"]), ("^a".to_owned(), vec![stop(1800, TabKind::Right, none)]));
    assert_eq!(of(text![jump(0xc8, 3000), "a"]), ("^a".to_owned(), vec![stop(1800, TabKind::Center, none)]));
    assert_eq!(
        of(text!["a", jump(0x10, 3000), "b"]),
        ("a^b".to_owned(), vec![stop(1800, TabKind::Left, dots)])
    );
    // Bit 1 is for tabs that follow the ruler. They stand where they stand.
    assert_eq!(of(text![jump(0x4a, 3000), "a"]).1, [stop(1800, TabKind::Right, none)]);
    // Text at the left, in the middle and at the right of a line, with dots before the last.
    let line = text!["a", center(), "b", END_CENTER, jump(0x70, 0), "c", END_CENTER];
    let expected = [stop(3900, TabKind::Center, none), stop(7800, TabKind::Right, dots)];
    assert_eq!(of(line), ("a^b^c".to_owned(), expected.to_vec()));
    // Without places they go from stop to stop.
    let line = text!["a", jump(0x48, 0), "b", jump(0x48, 0), "c"];
    let expected = [stop(600, TabKind::Right, none), stop(1200, TabKind::Right, none)];
    assert_eq!(of(line), ("a^b^c".to_owned(), expected.to_vec()));
}

#[test]
fn lines_in_the_middle_or_right() {
    let all = read_text(text![
        text![center(), "Title", END_CENTER, HRT, flush_right(), "Date", END_CENTER, HRT, "Left", HRT],
        // With dots before it, it is no plain line.
        text![jump(0x70, 0), "Dots", END_CENTER],
    ]);
    let looks: Vec<_> = all.iter().map(|p| (words_of(p), p.props.alignment)).collect();
    let expected = [
        ("Title".to_owned(), Some(Alignment::Center)),
        ("Date".to_owned(), Some(Alignment::Right)),
        ("Left".to_owned(), None),
        ("^Dots".to_owned(), None),
    ];
    assert_eq!(looks, expected);
    assert!(all[..3].iter().all(|p| stops(p).is_empty()));
}

#[test]
fn a_page_that_ends_between_paragraphs_is_no_line() {
    // The end of a page stands after that of a paragraph, and the next one is a line in the middle.
    for end in [SPG, SRT] {
        let all = read_text(text!["a", HRT, end, center(), "Title", END_CENTER]);
        assert_eq!(all.iter().map(words_of).collect::<Vec<_>>(), ["a", "Title"]);
        assert_eq!(all[1].props.alignment, Some(Alignment::Center));
    }
}

#[test]
fn the_last_line() {
    // After the last hard return there is a line, in which nothing is yet.
    let all = |text: Vec<u8>| read_text(text).iter().map(words_of).collect::<Vec<_>>();
    assert_eq!(all(text!["a", HRT]), ["a", ""]);
    assert_eq!(all(text!["a"]), ["a"]);
    assert_eq!(all(Vec::new()), [""]);
    // The same in a cell and in a note.
    let of = Defined { columns: &[(2000, 0, 0)], ..Defined::default() };
    let (table, _) = read_table(of, text![row(0, &[0]), cell(0), "b", HRT]);
    assert_eq!(texts(&table.rows[0].cells[0].blocks), ["b", ""]);
    let (document, _) = read(text!["a", footnote(0, &text!["b", HRT])]);
    assert_eq!(texts(&document.notes[0].blocks), ["b", ""]);
}

#[test]
fn soft_returns() {
    let of = |text: Vec<u8>| {
        let all = read_text(text);
        assert_eq!(all.len(), 1);
        words_of(&all[0])
    };
    // Each stands where a space was.
    assert_eq!(of(text!["one", SRT, "two", SPG, "three"]), "one two three");
    // After the end of a sentence there were two.
    assert_eq!(of(text!["one. ", SRT, "two"]), "one.  two");
    assert_eq!(of(text!["one", on(BOLD), SRT, "two", off(BOLD)]), "one two");
    assert_eq!(of(text!["one", tab(1800), SRT, "two"]), "one^two");
    // Not after a hyphen in a word, but after a dash.
    assert_eq!(of(text!["well-", SRT, "known"]), "well-known");
    assert_eq!(of(text!["well", [0xa9], SRT, "known"]), "well-known");
    assert_eq!(of(text!["one -", SRT, "two"]), "one - two");
    // Hyphens at the end of a line or of a page are ends of the line themselves.
    assert_eq!(of(text!["well", [0xaa], "known, well", [0xab], "known"]), "well-known, well-known");
    assert_eq!(of(text!["un", [0xad], "der", [0xae], "stood"]), "un\u{ad}der\u{ad}stood");
    // A break without a hyphen or a space.
    assert_eq!(of(text!["and/", [0x94], "or, and/", [0x95], "or"]), "and/\u{200b}or, and/\u{200b}or");
    // These are only marks of the program.
    assert_eq!(of(text!["one ", [0x90], "two ", [0x91], "three"]), "one two three");
}

#[test]
fn what_is_between_lines() {
    let all = read_text(text![
        text!["a", HRT, spacing(0x180), "b", HRT, line_height(200), "c", HRT, spacing(0x100), "d", HRT],
        // Below lines that end by themselves, and below those with a hard return.
        text![line_height(0), group(0xd9, 5, &words(&[0, 0, 10, 40])), "e"],
    ]);
    let looks: Vec<_> = all.iter().map(|p| (p.props.line_spacing, p.props.below)).collect();
    let expected = [
        (None, None),
        (Some(LineSpacing::Multiple(Lines::new(3, 2))), None),
        (Some(LineSpacing::Exactly(wpu(300))), None),
        (Some(LineSpacing::Exactly(wpu(200))), None),
        (None, Some(wpu(40))),
    ];
    assert_eq!(looks, expected);
}

#[test]
fn text_that_is_further_down() {
    // The first number is where it was, the second how much further down it is.
    let down = |by: u16| group(0xd3, 6, &[&[0][..], &words(&[999, by])].concat());
    let (document, losses) =
        read(text![down(60), "a", HRT, down(100), "b", down(40), HRT, "c", down(10), "d"]);
    let room = |p: &Paragraph| [p.props.above, p.props.below].map(Option::unwrap_or_default);
    let room: Vec<_> = paragraphs(&document.sections[0].blocks).iter().map(room).collect();
    assert_eq!(room, [[60, 100], [0, 40], [0, 10]].map(|both| both.map(wpu)));
    assert_eq!(kinds(&losses), [(What::ParagraphFormat, How::Dropped, 1)]);
}

#[test]
fn justification() {
    // A text stands along both edges of itself.
    let (document, _) = read(text!["a"]);
    assert_eq!(document.default_paras.alignment, Some(Alignment::Justify));
    let all = read_text(text![
        text![justify(0), "a", HRT, justify(1), "b", HRT, justify(2), "c", HRT, justify(3), "d", HRT],
        text![[0x82], "e", HRT, [0x81], "f"],
    ]);
    let along: Vec<_> = all.iter().map(|p| p.props.alignment).collect();
    use Alignment::*;
    assert_eq!(along, [Some(Left), None, Some(Center), Some(Right), Some(Left), None]);
}

#[test]
fn what_stays_together() {
    let of = |text: Vec<u8>| {
        let all = read_text(text);
        let is = |p: &Paragraph| (p.props.keep_together == Some(true), p.props.keep_with_next == Some(true));
        all.iter().map(is).collect::<Vec<_>>()
    };
    let (no, last, kept) = ((false, false), (true, false), (true, true));
    let text = text!["a", HRT, block(true), "b", HRT, "c", HRT, "d", HRT, block(false), "e"];
    assert_eq!(of(text), [no, kept, kept, last, no]);
    let text = text![block(true), "a", HRT, "b", block(false), HRT, "c"];
    assert_eq!(of(text), [kept, last, no]);
    // A page may not end within the next lines.
    let next_lines = group(0xd9, 1, &[3]);
    assert_eq!(of(text![next_lines, "a", HRT, "b"]), [(false, true), no]);
    let text = text![block(true), next_lines, "a", HRT, "b", HRT, block(false), "c", HRT, "d"];
    assert_eq!(of(text), [kept, last, no, no]);
    let all = read_text(text!["a", HRT, [0x8a], "b", HRT, [0x8b], "c"]);
    let alone: Vec<_> = all.iter().map(|p| p.props.widow_control).collect();
    assert_eq!(alone, [None, Some(true), None]);
}

// Pages.

#[test]
fn pages() {
    let breaks = |text: Vec<u8>| {
        let all = read_text(text);
        all.iter().map(|p| (words_of(p), p.props.page_break_before == Some(true))).collect::<Vec<_>>()
    };
    let is = |text: &str, starts: bool| (text.to_owned(), starts);
    assert_eq!(breaks(text!["a", HPG, "b", HPG, "c"]), [is("a", false), is("b", true), is("c", true)]);
    // The line that a page ends in is there, also without anything in it.
    assert_eq!(breaks(text!["a", HRT, HPG, "b"]), [is("a", false), is("", false), is("b", true)]);
    // Pages with nothing on them.
    assert_eq!(
        breaks(text![HPG, "a", HPG, HPG, "b"]),
        [is("", false), is("a", true), is("", true), is("b", true)]
    );
    // Those that end by themselves are not in a document.
    let text = text!["a", HRT_SPG, "b", HRT, SPG, "c", SPG, "d"];
    assert_eq!(breaks(text), [is("a", false), is("b", false), is("c d", false)]);
}

#[test]
fn paper_and_margins() {
    let (document, losses) = read(text!["a"]);
    assert!(losses.is_empty(), "{losses:?}");
    let page = document.sections[0].page;
    let inch = wpu(1200);
    assert_eq!((page.width, page.height), (wpu(10_200), wpu(13_200)));
    assert_eq!(page.margins, Sides { top: inch, right: inch, bottom: inch, left: inch });

    let (document, losses) =
        read(text![paper(9_921, 14_031), top_bottom(600, 900), margins(1000, 1100), "a"]);
    assert!(losses.is_empty(), "{losses:?}");
    let page = document.sections[0].page;
    assert_eq!((page.width, page.height), (wpu(9_921), wpu(14_031)));
    assert_eq!(page.margins, Sides { top: wpu(600), right: wpu(1100), bottom: wpu(900), left: wpu(1000) });
    // The form of WordPerfect 5.0 is shorter.
    let old = text![[0; 95], [0; 47], words(&[10_200, 13_200]), [0; 47]];
    let (document, _) = read_file(&file(Vec::new(), &[], text![group(0xd0, 11, &old), "a"], Version::V50));
    assert_eq!(
        (document.sections[0].page.width, document.sections[0].page.height),
        (wpu(13_200), wpu(10_200))
    );
}

#[test]
fn each_section_has_the_margins_of_its_own_paper() {
    let text =
        text!["upright", HPG, paper(13_200, 10_200), "on its side", HPG, paper(10_200, 13_200), "again", HRT];
    let (document, losses) = read(text);
    assert!(losses.is_empty(), "{losses:?}");
    let pages: Vec<_> =
        document.sections.iter().map(|s| (s.page.width, s.page.margins.left, s.page.margins.right)).collect();
    let inch = wpu(1200);
    assert_eq!(pages, [10_200, 13_200, 10_200].map(|width| (wpu(width), inch, inch)));
    let all = document.sections.iter().flat_map(|section| paragraphs(&section.blocks));
    assert!(all.into_iter().all(|p| edges(&p) == [Length::ZERO; 3]));
}

#[test]
fn other_paper_waits_for_a_page_but_nothing_else_does() {
    let two = columns(0, &[[1200, 4800], [5400, 9000]]);
    let text = text![
        text!["a", HRT, paper(13_200, 10_200), "b", HRT, two, COLUMNS_ON, "c", HRT, COLUMNS_OFF],
        text!["d", HPG, "e", HRT],
    ];
    let (document, losses) = read(text);
    assert!(losses.is_empty(), "{losses:?}");
    let all: Vec<_> = document
        .sections
        .iter()
        .map(|s| (s.start, texts(&s.blocks).concat(), s.page.width, s.columns.count))
        .collect();
    let (page, on) = (SectionStart::Page, SectionStart::Continuous);
    let of = |start, text: &str, width, count| (start, text.to_owned(), wpu(width), count);
    let expected =
        [of(page, "ab", 10_200, 1), of(on, "c", 10_200, 2), of(on, "d", 10_200, 1), of(page, "e", 13_200, 1)];
    assert_eq!(all, expected);
}

#[test]
fn paper_that_waits() {
    // Until there is a page that starts, lines go by the paper that they are on.
    let text = text!["a", HRT, paper(13_200, 10_200), "b", flush_right(), "c", HRT];
    let (document, losses) = read(text);
    assert_eq!(stops(&paragraphs(&document.sections[0].blocks)[1])[0].0, wpu(7800));
    // And this one never comes to be used.
    assert_eq!(document.sections[0].page.width, wpu(10_200));
    assert_eq!(kinds(&losses), [(What::Section, How::Dropped, 1)]);
}

#[test]
fn headers_and_footers() {
    let text = text![
        text![band(0, 1, 240, b"Top"), band(1, 4, 200, b"Even"), band(2, 2, 180, b"Odd"), "a", HPG, "b", HPG],
        text![no_band(1), "c", HRT],
    ];
    let (document, losses) = read(text);
    assert!(losses.is_empty(), "{losses:?}");
    assert!(document.even_pages_differ);
    assert_eq!(sections(&document).len(), 2);
    let [first, second] = &document.sections[..] else { panic!("two sections") };
    assert_eq!(bands(&first.headers), [some("Top"), None, some("Top/Even")]);
    assert_eq!(bands(&first.footers), [some("Odd"), None, None]);
    assert!(!first.first_page_differs);
    // What is not there is as in the section before.
    assert_eq!(bands(&second.headers), [None, None, some("Top")]);
    assert_eq!(bands(&second.footers), [None, None, None]);
    // They stand within the margins of the paper, and the text a sixth of an inch from them.
    let Page { header, footer, margins, .. } = first.page;
    assert_eq!((header, footer), (wpu(1200), wpu(1200)));
    assert_eq!((margins.top, margins.bottom), (wpu(1200 + 240 + 200), wpu(1200 + 180 + 200)));
}

#[test]
fn page_numbers() {
    let place = |place| {
        let (document, losses) = read(text![number_at(place), "a", HRT]);
        assert!(losses.is_empty(), "{losses:?}");
        let section = &document.sections[0];
        let along = |blocks: &Option<Vec<Block>>| {
            blocks.as_ref().map(|blocks| {
                assert_eq!(texts(blocks), ["[P]"]);
                paragraphs(blocks)[0].props.alignment
            })
        };
        [&section.headers.other, &section.headers.even, &section.footers.other, &section.footers.even]
            .map(along)
    };
    let [left, center, right] =
        [Alignment::Left, Alignment::Center, Alignment::Right].map(|along| Some(Some(along)));
    assert_eq!(place(0), [None; 4]);
    assert_eq!(place(1), [left, None, None, None]);
    assert_eq!(place(2), [center, None, None, None]);
    assert_eq!(place(3), [right, None, None, None]);
    assert_eq!(place(4), [right, left, None, None]);
    assert_eq!(place(5), [None, None, left, None]);
    assert_eq!(place(6), [None, None, center, None]);
    assert_eq!(place(7), [None, None, right, None]);
    assert_eq!(place(8), [None, None, right, left]);

    // With text around it, and in a text.
    let style = text![text!["8-", PAGE_NUMBER], [0; 27]];
    let text = text![group(0xd3, 18, &text![[0; 30], style]), number_at(6), "Page ", PAGE_NUMBER, " of 2"];
    let (document, losses) = read(text);
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(texts(&document.sections[0].blocks), ["Page [P] of 2"]);
    assert_eq!(bands(&document.sections[0].footers)[0], some("8-[P]"));
}

#[test]
fn a_page_without_its_header() {
    let start =
        text![band(0, 1, 200, b"Head"), band(1, 1, 200, b"B"), band(2, 1, 200, b"Foot"), number_at(2)];
    let of = |what: u8| {
        let (document, losses) = read(text![start, suppress(what), "a", HPG, "b", HRT]);
        assert!(losses.is_empty(), "{losses:?}");
        let [section] = &document.sections[..] else { panic!("one section") };
        assert!(section.first_page_differs);
        assert_eq!(bands(&section.headers)[0], some("[P]/Head/B"));
        let first = |all: &Bands| bands(all)[1].clone().unwrap_or_default();
        (first(&section.headers), first(&section.footers))
    };
    let is = |header: &str, footer: &str| (header.to_owned(), footer.to_owned());
    assert_eq!(of(1), is("Head/B", "Foot"));
    assert_eq!(of(2), is("Head/B", "Foot/[P]"));
    assert_eq!(of(4), is("[P]/B", "Foot"));
    assert_eq!(of(8), is("[P]/Head", "Foot"));
    assert_eq!(of(16), is("[P]/Head/B", ""));
    assert_eq!(of(4 | 8 | 1), is("", "Foot"));
    // A mark says that it is not at the top of its page. Then it does nothing.
    for text in [text![start, suppress(0x84), "a", HRT], text![start, "a", HRT, suppress(4), "b", HRT]] {
        let (document, _) = read(text);
        assert!(!document.sections[0].first_page_differs);
        assert_eq!(document.sections.len(), 1);
    }
    // A page number that goes to the middle of the bottom may be there already.
    let (document, _) = read(text![number_at(6), suppress(2), "a", HRT]);
    assert!(!document.sections[0].first_page_differs);
    // One in the middle of the document starts a section.
    let (document, _) = read(text![start, "a", HPG, suppress(4), "b", HPG, "c", HRT]);
    let differ: Vec<_> =
        document.sections.iter().map(|s| (texts(&s.blocks).concat(), s.first_page_differs)).collect();
    assert_eq!(differ, [("a".to_owned(), false), ("bc".to_owned(), true)]);
    assert_eq!(bands(&document.sections[1].headers), [None, some("[P]/B"), None]);
}

#[test]
fn a_header_in_the_middle_of_a_page() {
    // It holds from the next page on.
    let (document, losses) = read(text!["a", HRT, band(0, 1, 200, b"Late"), "b", HPG, "c", HRT]);
    assert!(losses.is_empty(), "{losses:?}");
    let [section] = &document.sections[..] else { panic!("one section") };
    assert!(section.first_page_differs);
    assert_eq!(bands(&section.headers), [some("Late"), None, None]);
    // After the last text there is no page for it.
    let (_, losses) = read(text!["a", band(0, 1, 200, b"Late")]);
    assert_eq!(kinds(&losses), [(What::Header, How::Dropped, 1)]);
}

#[test]
fn a_header_on_a_later_page() {
    // A page ends in whatever way it does; the header is on none of those before.
    let ends = [&SPG[..], &HRT_SPG, &[0x91], &[0x92], &[0x95], &[0xab], &[0xae]];
    for end in ends {
        let (document, _) = read(text!["a", end, "b", HRT, band(0, 1, 200, b"Late"), "c", HRT]);
        let all: Vec<_> = document.sections.iter().map(|s| (s.start, bands(&s.headers)[0].clone())).collect();
        assert_eq!(all, [(SectionStart::Page, None), (SectionStart::Continuous, some("Late"))], "{end:x?}");
    }
    // Rows of a table and its end can be ends of a page too.
    let table = Defined { columns: &[(3000, 0, 0)], ..Defined::default() };
    let next_row = group(0xdd, 1, &row_data(0, &[0]));
    let end = group(0xdd, 2, &text![[3], words(&[250]), [0x80], [0; 9]]);
    for (next_row, end) in [(next_row, table_off()), (row(0, &[0]), end)] {
        let text = text![define_table(table), row(0, &[0]), cell(0), "a", next_row, cell(0), "b", end];
        let (document, _) = read(text![text, "c", HRT, band(0, 1, 200, b"Late"), "d", HRT]);
        let all: Vec<_> = document.sections.iter().map(|s| (s.start, bands(&s.headers)[0].clone())).collect();
        assert_eq!(all, [(SectionStart::Page, None), (SectionStart::Continuous, some("Late"))]);
    }
}

#[test]
fn numbers_of_pages() {
    let of = |text: Vec<u8>| {
        let (document, losses) = read(text);
        let all = document.sections.iter();
        let all: Vec<_> = all.map(|s| (s.start, s.first_page, texts(&s.blocks).concat())).collect();
        (all, kinds(&losses))
    };
    let is = |start, number, text: &str| (start, number, text.to_owned());
    let page = SectionStart::Page;
    let expected = [is(page, Some(3), "a"), is(page, Some(7), "b")];
    assert_eq!(of(text![page_number(3), "a", HPG, page_number(7), "b", HRT]), (expected.to_vec(), vec![]));
    // It is the page that the code is on that gets the number, not one after it.
    let expected = [is(page, Some(3), "abc")];
    assert_eq!(of(text!["a", HRT, page_number(3), "b", HPG, "c", HRT]), (expected.to_vec(), vec![]));
    let expected = [is(page, None, "ab"), is(SectionStart::Continuous, Some(1), "cd")];
    assert_eq!(
        of(text!["a", HPG, "b", HRT, page_number(1), "c", HPG, "d", HRT]),
        (expected.to_vec(), vec![])
    );
    // Roman numbers, as WordPerfect 5.0 and 5.1 say them.
    for roman in [group(0xd3, 4, &words(&[0, 0x8003])), group(0xd3, 4, &text![words(&[0, 3]), [0, 1]])] {
        let lost = vec![(What::Section, How::Approximated, 1)];
        assert_eq!(of(text![roman, "a", HRT]), (vec![is(page, Some(3), "a")], lost));
    }
}

#[test]
fn odd_and_even_pages() {
    let (document, losses) = read(text!["a", HPG, odd_page(true), "b", HPG, odd_page(false), "c", HRT]);
    assert!(losses.is_empty(), "{losses:?}");
    let starts: Vec<_> = document.sections.iter().map(|section| section.start).collect();
    assert_eq!(starts, [SectionStart::Page, SectionStart::OddPage, SectionStart::EvenPage]);
    let (document, _) = read(text![odd_page(false), "a", HRT]);
    assert_eq!(document.sections[0].start, SectionStart::EvenPage);
}

#[test]
fn codes_before_the_text() {
    let first =
        text![margins(1500, 1000), justify(0), on(BOLD), spacing(0x200), band(0, 1, 200, b"Head"), "gone"];
    let (document, losses) =
        read_file(&file(vec![packet(3, first)], &[], text!["a", footnote(0, b"b")], Version::V51));
    assert!(losses.is_empty(), "{losses:?}");
    // They hold for all of the document, its notes too.
    let two = Some(LineSpacing::Multiple(Lines::new(2, 1)));
    let ParaProps { alignment, line_spacing, .. } = document.default_paras;
    assert_eq!((alignment, line_spacing), (Some(Alignment::Left), two));
    assert_eq!(document.default_chars.bold, Some(true));
    let section = &document.sections[0];
    assert_eq!((section.page.margins.left, section.page.margins.right), (wpu(1500), wpu(1000)));
    assert_eq!(
        (texts(&section.blocks), bands(&section.headers)[0].clone()),
        (vec!["a[0]".to_owned()], some("Head"))
    );
    assert!(paragraphs(&section.blocks)[0].props.is_empty());
    assert!(paragraphs(&document.notes[0].blocks)[0].props.is_empty());
}

// Columns and tables.

#[test]
fn columns_of_a_newspaper() {
    let two = columns(0, &[[1200, 4800], [5400, 9000]]);
    let text = text!["a", HRT, two, COLUMNS_ON, "b", HPG, "c", tab(6000), "d", HRT, COLUMNS_OFF, "e"];
    let (document, losses) = read(text);
    assert!(losses.is_empty(), "{losses:?}");
    let (page, on) = (SectionStart::Page, SectionStart::Continuous);
    let expected = [(page, strings(&["a"])), (on, strings(&["b", "[Column]c^d"])), (on, strings(&["e"]))];
    assert_eq!(sections(&document), expected);
    let counts: Vec<_> = document.sections.iter().map(|s| (s.columns.count, s.columns.gap)).collect();
    assert_eq!(counts[1], (2, wpu(600)));
    assert_eq!((counts[0].0, counts[2].0), (1, 1));
    // A place in the second column is as far from its edge as it is in the first.
    let in_second = &paragraphs(&document.sections[1].blocks)[1];
    assert_eq!((edges(in_second), stops(in_second)), ([Length::ZERO; 3], vec![]));
    // Text of the page's width stands between the margins, and columns with other edges have their own.
    let wide = columns(0, &[[600, 3000], [3300, 5700], [6000, 8400]]);
    let (document, _) = read(text![wide, COLUMNS_ON, "a", HRT]);
    let Section { page, columns, .. } = &document.sections[0];
    assert_eq!((page.margins.left, page.margins.right), (wpu(600), wpu(10_200 - 8400)));
    assert_eq!((columns.count, columns.gap), (3, wpu(300)));
}

#[test]
fn headers_above_columns() {
    // The columns are further in than the text, and the header is not.
    let two = columns(0, &[[2000, 4800], [5400, 8000]]);
    let (document, _) = read(text![band(0, 1, 200, b"Head"), "a", HPG, two, COLUMNS_ON, "b"]);
    let [first, second] = &document.sections[..] else { panic!("two sections") };
    let edges_of = |section: &Section| edges(&paragraphs(section.headers.other.as_ref().unwrap())[0]);
    assert_eq!((first.page.margins.left, edges_of(first)), (wpu(1200), [Length::ZERO; 3]));
    assert_eq!((second.page.margins.left, second.page.margins.right), (wpu(2000), wpu(2200)));
    assert_eq!(edges_of(second), [wpu(-800), Length::ZERO, wpu(-1000)]);
}

#[test]
fn a_table_in_a_new_column() {
    // The column starts before the table, not in it.
    let two = columns(0, &[[1200, 4800], [5400, 9000]]);
    let table = Defined { columns: &[(2000, 0, 0)], ..Defined::default() };
    let text = text![two, COLUMNS_ON, "a", HPG, define_table(table), row(0, &[0]), cell(0), "b", table_off()];
    let (document, _) = read(text);
    // Below it there is a line, though it has nothing.
    assert_eq!(texts(&document.sections[0].blocks), ["a", "[Column]", "|b|", ""]);
}

#[test]
fn columns_next_to_each_other() {
    let two = |kind| columns(kind, &[[1200, 3600], [4200, 9000]]);
    let text = text![
        text!["x", HRT, two(0x40), COLUMNS_ON, "a", HRT, "b", HPG, "c", COLUMNS_OFF],
        text![COLUMNS_ON, "d", COLUMNS_OFF, "y"],
    ];
    let (document, losses) = read(text);
    assert!(losses.is_empty(), "{losses:?}");
    let blocks = &document.sections[0].blocks;
    // Each stretch is a row; what comes right after another goes on with its table.
    assert_eq!(texts(blocks), ["x", "|a/b|c|", "|d||", "y"]);
    let rows = &table(blocks).rows;
    let widths: Vec<_> = rows[0].cells.iter().map(|cell| cell.width).collect();
    // A cell goes on to the start of the next column.
    assert_eq!((rows[0].left, widths), (Length::ZERO, vec![wpu(3000), wpu(4800)]));
    let inside = rows.iter().flat_map(|row| &row.cells).flat_map(|cell| paragraphs(&cell.blocks));
    assert!(inside.into_iter().all(|p| edges(&p) == [Length::ZERO; 3]));
    assert!(rows.iter().all(|row| !row.keep_together));
    // With the upper bit all of a row is on one page.
    let (document, _) = read(text![two(0x80), COLUMNS_ON, "a", HPG, "b", COLUMNS_OFF, HRT]);
    assert!(table(&document.sections[0].blocks).rows[0].keep_together);
}

fn read_table(definition: Defined<'_>, text: Vec<u8>) -> (Table, Losses) {
    let (document, losses) = read(text![define_table(definition), text, table_off(), HRT]);
    (table(&document.sections[0].blocks).clone(), losses)
}

#[test]
fn tables() {
    let of = Defined {
        headings: 1,
        padding: [100, 90, 120, 10],
        columns: &[(2000, 0, 0), (2500, 0, 0), (3000, 0, 0)],
        ..Defined::default()
    };
    let (table, losses) = read_table(
        of,
        text![
            text![row(0, &[0x8003, 0]), cell(0), "a", HRT, "b", cell(1), "c", cell(2), "d"],
            // A cell of two columns, and one that goes on below.
            text![row(480, &[0; 3]), cell_of(0, 0, 2, 1, 0, 0), "e", cell_of(0, 2, 1, 2, 0, 0), "f"],
            text![row(0, &[0; 3]), cell(0), cell(1), "g", cell_of(0, 2, 0x81, 1, 0, 0)],
        ],
    );
    assert!(losses.is_empty(), "{losses:?}");
    let blocks = [Block::Table(table.clone())];
    assert_eq!(texts(&blocks), ["|a/b|c|d|", "|e|f|", "||g||"]);
    let of_rows = |row: &Row| (row.height, row.heading, row.alignment, row.left, row.padding);
    let left = Alignment::Left;
    let room = Sides { top: wpu(120), right: wpu(90), bottom: wpu(10), left: wpu(100) };
    let row = |height, heading| (height, heading, left, Length::ZERO, room);
    let expected =
        [row(RowHeight::Auto, true), row(RowHeight::Exactly(wpu(480)), false), row(RowHeight::Auto, false)];
    assert_eq!(table.rows.iter().map(of_rows).collect::<Vec<_>>(), expected);
    let cells: Vec<Vec<_>> =
        table.rows.iter().map(|row| row.cells.iter().map(|cell| (cell.width, cell.join)).collect()).collect();
    use CellJoin::{First, None as Alone, WithAbove};
    let expected = [
        vec![(wpu(2000), Alone), (wpu(2500), Alone), (wpu(3000), Alone)],
        vec![(wpu(4500), Alone), (wpu(3000), First)],
        vec![(wpu(2000), Alone), (wpu(2500), Alone), (wpu(3000), WithAbove)],
    ];
    assert_eq!(cells, expected);
}

#[test]
fn where_a_table_stands() {
    let of = |place, left| {
        let (table, _) = read_table(
            Defined { place, left, columns: &[(2000, 0, 0)], ..Defined::default() },
            text![row(0, &[0]), cell(0), "a"],
        );
        (table.rows[0].alignment, table.rows[0].left)
    };
    assert_eq!(of(0, 1200), (Alignment::Left, Length::ZERO));
    assert_eq!(of(1, 7000), (Alignment::Right, Length::ZERO));
    assert_eq!(of(2, 4100), (Alignment::Center, Length::ZERO));
    assert_eq!(of(3, 1200), (Alignment::Left, Length::ZERO));
    assert_eq!(of(4, 1500), (Alignment::Left, wpu(300)));
}

#[test]
fn lines_around_cells() {
    let of = Defined { shade: 20, columns: &[(2000, 0, 0); 3], ..Defined::default() };
    // Three bits for each side: above, left, and from bit 8 on below and right.
    let sides = |top: u16, left: u16, bottom: u16, right: u16| top | left << 3 | bottom << 8 | right << 11;
    let borders = [sides(1, 2, 3, 4), 0x4000 | sides(5, 6, 0, 0), sides(0, 0, 0, 1)];
    let next = text![cell(0), "a", cell_of(0, 1, 2, 1, 0, 0), "b"];
    let (table, _) =
        read_table(of, text![row(0, &borders), next, row(0, &[0x8002, sides(1, 1, 1, 1), 0]), next]);
    let line = |kind, width| Some(Border { kind, width: wpu(width), color: Color::Auto });
    let single = line(BorderKind::Single, 16);
    let first = &table.rows[0].cells;
    let expected = Sides {
        top: single,
        left: line(BorderKind::Double, 16),
        bottom: line(BorderKind::Dashed, 16),
        right: line(BorderKind::Dotted, 16),
    };
    assert_eq!((first[0].borders, first[0].fill), (expected, Color::Auto));
    // The right line of a cell of more columns is that of its last one.
    let (thick, thicker) = (line(BorderKind::Single, 60), line(BorderKind::Single, 120));
    let expected = Sides { top: thick, left: thicker, bottom: None, right: single };
    let grey = Color::Rgb(Rgb::from_bytes([204; 3]));
    assert_eq!((first[1].borders, first[1].fill), (expected, grey));
    // A number of columns and then their lines.
    let second = &table.rows[1].cells;
    let all = Sides { top: single, left: single, bottom: single, right: single };
    assert_eq!((second[0].borders, second[1].borders), (all, Sides { right: None, ..all }));

    // Before WordPerfect 5.1 was ready a cell had a byte: above, left, a shade, and a number of columns.
    let old = text![[3], words(&[0]), [0], [3], words(&[0]), [3], [0x82, 0o11, 0o21 | 0x40], [0, 0]];
    let (table, _) = read_table(of, text![group(0xdc, 1, &old), cell(0), "a", cell(1), "b", cell(2), "c"]);
    let looks: Vec<_> = table.rows[0].cells.iter().map(|cell| (cell.borders, cell.fill)).collect();
    let plain = (Sides { top: single, left: single, ..Sides::default() }, Color::Auto);
    let last = (Sides { top: single, left: line(BorderKind::Double, 16), ..Sides::default() }, grey);
    assert_eq!(looks, [plain, plain, last]);
}

#[test]
fn text_in_cells() {
    let bold = 0x1000;
    let of = Defined { columns: &[(2000, 0, 0), (2000, bold, 2)], ..Defined::default() };
    let text = text![
        text![row(0, &[0; 2]), cell(0), "a", cell(1), "b"],
        // Bit 0 for a place of its own, bit 1 for attributes, bits 2 and 3 for above, below and in the middle.
        text![row(0, &[0; 2]), cell_of(4 | 2, 0, 1, 1, 0x100, 0), "c", cell_of(8 | 1, 1, 1, 1, 0, 3), "d"],
        text![row(0, &[0; 2]), cell_of(2, 1, 1, 1, 0, 0), "e"],
    ];
    let (document, losses) = read(text![define_table(of), text, table_off(), "after"]);
    assert!(losses.is_empty(), "{losses:?}");
    let looks: Vec<_> = table(&document.sections[0].blocks)
        .rows
        .iter()
        .flat_map(|row| &row.cells)
        .map(|cell| {
            let p = &paragraphs(&cell.blocks)[0];
            (cell.align, p.props.alignment, p.inlines[0].props.bold, p.inlines[0].props.italic)
        })
        .collect();
    use Alignment::{Center, Left, Right};
    let (top, yes) = (VerticalAlign::Top, Some(true));
    let expected = [
        (top, Some(Left), None, None),
        (top, Some(Center), yes, None),
        (VerticalAlign::Bottom, Some(Left), None, yes),
        (VerticalAlign::Middle, Some(Right), yes, None),
        (top, Some(Center), None, None),
    ];
    assert_eq!(looks, expected);
    // After it all is as it was before.
    let Some(Block::Paragraph(after)) = document.sections[0].blocks.last() else { panic!("a paragraph") };
    assert_eq!((words_of(after), &after.props), ("after".to_owned(), &ParaProps::default()));
    assert_eq!(after.inlines[0].props, CharProps::default());
}

#[test]
fn edges_in_a_cell() {
    let of = Defined { columns: &[(2000, 0, 0), (3000, 0, 0)], ..Defined::default() };
    // The text of the second cell is from 3300 to 6100.
    let text = text![
        row(0, &[0; 2]),
        cell(0),
        "a",
        cell(1),
        indent(3700, None),
        "b",
        HRT,
        center(),
        "c",
        END_CENTER
    ];
    let (table, _) = read_table(of, text);
    let all = paragraphs(&table.rows[0].cells[1].blocks);
    assert_eq!(edges(&all[0]), [wpu(400), Length::ZERO, Length::ZERO]);
    assert_eq!((words_of(&all[1]), all[1].props.alignment), ("c".to_owned(), Some(Alignment::Center)));
}

#[test]
fn a_row_on_a_new_page() {
    let of = Defined { columns: &[(2000, 0, 0)], ..Defined::default() };
    let next = group(0xdd, 3, &row_data(0, &[0]));
    let (table, losses) = read_table(of, text![row(0, &[0]), cell(0), "a", next, cell(0), "b", HRT, "c"]);
    assert!(losses.is_empty(), "{losses:?}");
    let starts = |row: &Row| {
        paragraphs(&row.cells[0].blocks).iter().map(|p| p.props.page_break_before).collect::<Vec<_>>()
    };
    assert_eq!(table.rows.iter().map(starts).collect::<Vec<_>>(), [vec![None], vec![Some(true), None]]);
}

#[test]
fn a_table_without_a_definition_is_text() {
    let (document, losses) = read(text!["a", row(0, &[0]), cell(0), "b", cell(1), "c", table_off()]);
    assert_eq!(texts(&document.sections[0].blocks), ["a", "b", "c"]);
    assert_eq!(losses.iter().map(|loss| loss.what).collect::<Vec<_>>(), [What::Table]);
}

// Notes, boxes and fields.

#[test]
fn notes() {
    // A footnote has a number for each page that it is on.
    let text = text![
        text![
            on(BOLD),
            "a",
            footnote(0, &text![on(5), NOTE_NUMBER, off(5), " one", HRT, "two"]),
            off(BOLD),
            "b"
        ],
        text![footnote(3, b"three"), endnote(&text![NOTE_NUMBER, ". four"])],
    ];
    let (document, losses) = read(text);
    assert!(losses.is_empty(), "{losses:?}");
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all.iter().map(words_of).collect::<Vec<_>>(), ["a[0]b[1][2]"]);
    assert_eq!(all[0].inlines[1].props.position, Some(Position::Super));
    let notes: Vec<_> =
        document.notes.iter().map(|note| (note.kind, texts(&note.blocks).join("/"))).collect();
    let expected = [
        (NoteKind::Footnote, "[#] one/two"),
        (NoteKind::Footnote, "three"),
        (NoteKind::Endnote, "[#]. four"),
    ];
    assert_eq!(notes, expected.map(|(kind, text)| (kind, text.to_owned())));
    // Its number stands high, and its text is not bold for that of the text around it.
    let inside = paragraphs(&document.notes[0].blocks);
    assert_eq!(chars(&inside[0])[0].position, Some(Position::Super));
    assert_eq!(chars(&inside[0])[1], &CharProps::default());
    // A note in a note there cannot be.
    let (document, losses) = read(text!["a", footnote(0, &text!["b", endnote(b"c")]), HRT]);
    assert_eq!((document.notes.len(), kinds(&losses)), (1, vec![(What::Note, How::Dropped, 1)]));
}

#[test]
fn pictures() {
    let picture =
        |number, place| Boxed { kind: 128, place, picture: number, size: [1200, 600], ..Boxed::default() };
    let text = text![
        text!["a", a_box(0, picture(1, 2)), "b", HRT, a_box(1, picture(0, 0)), a_box(0, picture(1, 2)), HRT],
        text!["c", a_box(0, picture(7, 2))],
    ];
    let (document, losses) = read_file(&file(Vec::new(), &[b"first", b"second"], text, Version::V51));
    assert_eq!(texts(&document.sections[0].blocks), ["a*b", "**", "c"]);
    // One that stands beside the text comes into it, and one that is not in the file is gone.
    let expected = [(What::Picture, How::Dropped, 1), (What::Picture, How::Approximated, 1)];
    assert_eq!(kinds(&losses), expected);
    // Each is there once, with the start of a file of its own.
    let data: Vec<_> = document
        .pictures
        .iter()
        .map(|picture| (picture.kind, &picture.data[..4], &picture.data[16..]))
        .collect();
    let head = &b"\xffWPC"[..];
    assert_eq!(data, [(PictureKind::Wpg, head, &b"second"[..]), (PictureKind::Wpg, head, &b"first"[..])]);
    let all = paragraphs(&document.sections[0].blocks);
    let expected =
        PlacedPicture { width: Some(wpu(1200)), height: Some(wpu(600)), ..PlacedPicture::new(PictureId(0)) };
    assert_eq!(all[0].inlines[1].kind, InlineKind::Picture(expected));
}

#[test]
fn a_picture_lies_in_its_box() {
    let boxed = Boxed { kind: 128, place: 2, size: [1300, 700], ..Boxed::default() };
    let of = |numbers: &[(usize, u16)]| {
        let mut code = a_box(0, boxed);
        for (at, number) in numbers {
            // After the code and its length.
            code[4 + at..][..2].copy_from_slice(&number.to_le_bytes());
        }
        let (document, losses) = read_file(&file(Vec::new(), &[b"picture"], code, Version::V51));
        let InlineKind::Picture(placed) = &paragraphs(&document.sections[0].blocks)[0].inlines[0].kind else {
            panic!()
        };
        assert_eq!([placed.width, placed.height], [Some(wpu(1300)), Some(wpu(700))]);
        let Sides { left, right, top, bottom } = placed.crop;
        ([left, right, top, bottom], kinds(&losses))
    };
    let cut = |sides: [i64; 4]| (sides.map(wpu), Vec::new());
    // A square in a box that is wider, with some room at its left.
    let own = [(20, 100), (34, 500), (36, 500)];
    assert_eq!(of(&own), cut([-350, -250, 0, 0]));
    // Twice as wide, and ten lower.
    let more = [(40, 200), (42, 100), (46, 65526)];
    assert_eq!(of(&[&own[..], &more].concat()), cut([0, 100, -10, 10]));
    let turned = of(&[&own[..], &[(38, 90)]].concat());
    assert_eq!(turned.1, [(What::Picture, How::Approximated, 1)]);
}

#[test]
fn boxes() {
    let of = |what: Boxed<'_>| {
        let (document, losses) = read(text!["a", a_box(2, what), "b", HRT, "c"]);
        (texts(&document.sections[0].blocks), kinds(&losses))
    };
    // Its text comes after the paragraph that it stands in, and its caption after that.
    let boxed =
        Boxed { kind: 16, size: [3000, 600], text: b"one\x0atwo", caption: b"three", ..Boxed::default() };
    let replaced = vec![(What::Object, How::Replaced, 1)];
    assert_eq!(of(boxed), (strings(&["ab", "one", "two", "three", "c"]), replaced.clone()));
    // A line with nothing but one that stands in it like a letter is its text.
    let (document, losses) =
        read(text!["a", HRT, a_box(3, Boxed { place: 2, caption: b"", ..boxed }), HRT, "b"]);
    assert_eq!(texts(&document.sections[0].blocks), ["a", "one", "two", "b"]);
    assert!(losses.is_empty(), "{losses:?}");
    // An empty one leaves no empty line.
    let gone = vec![(What::Object, How::Dropped, 1)];
    assert_eq!(of(Boxed { text: b"", caption: b"", ..boxed }), (strings(&["ab", "c"]), gone.clone()));
    assert_eq!(of(Boxed::default()), (strings(&["ab", "c"]), gone));
    // A formula is as it was typed: flags, a size, a place and a length come before it.
    let formula = group(0xdf, 0, &text![words(&[0, 0, 0, 5]), "x over y"]);
    let formula = Boxed { kind: 8, text: &formula, ..Boxed::default() };
    assert_eq!(of(formula), (strings(&["ax oveb", "c"]), replaced));
}

#[test]
fn fields() {
    let of = |text: Vec<u8>| {
        let (document, losses) = read(text![text, HRT]);
        (texts(&document.sections[0].blocks).concat(), kinds(&losses))
    };
    // A date has a day, a month or a year, and a time only hours and minutes.
    assert_eq!(of(group(0xd8, 0, b"3 1, 4")), ("[D]".to_owned(), vec![]));
    assert_eq!(of(group(0xd8, 0, b"%2/%1/5 8:90")), ("[D]".to_owned(), vec![]));
    assert_eq!(of(group(0xd8, 0, b"8:90")), ("[T]".to_owned(), vec![]));
    // What a reference shows, after the kind and the name of what it is to.
    let reference = text!["page ", group(0xd7, 7, b"\0target\x0012"), "."];
    assert_eq!(of(reference), ("page 12.".to_owned(), vec![(What::Field, How::Replaced, 1)]));
    // The number of a paragraph, after its level and eight numbers.
    let number = text![group(0xd8, 1, &text![[0; 17], "II."]), indent(1800, None), "text"];
    assert_eq!(of(number), ("II.^text".to_owned(), vec![]));
    // Characters on top of each other.
    let both = text!["a", group(0xd8, 2, &text![[8, 0], "o/"]), "b"];
    assert_eq!(of(both), ("ao/b".to_owned(), vec![(What::Character, How::Approximated, 1)]));
    // The number of the page with what stands around it.
    assert_eq!(of(group(0xd8, 3, &text!["8-", PAGE_NUMBER])), ("8-[P]".to_owned(), vec![]));
}

#[test]
fn styles_have_their_codes_in_the_text() {
    let text = text![
        text![style_on("Heading", &text![on(BOLD), group(0xd8, 1, &text![[0; 17], "I."])]), " Title"],
        text![style_off("Heading", &text![off(BOLD), HRT]), "Text", HRT],
        text![
            group(0xdb, 2, &text![[2, 0, 0], "Letter", [0]]),
            margins(1800, 1200),
            group(0xdb, 3, &[0]),
            "Next"
        ],
    ];
    let (document, losses) = read(text);
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!(all.iter().map(words_of).collect::<Vec<_>>(), ["I. Title", "Text", "Next"]);
    assert_eq!((chars(&all[0])[0].bold, all[0].inlines[0].style), (Some(true), Some(StyleId(0))));
    assert_eq!(chars(&all[1])[0], &CharProps::default());
    assert_eq!(edges(&all[2])[0], wpu(600));
    // That the second was a style is lost: it holds from there on, and not for a part of the text.
    assert_eq!(kinds(&losses), [(What::Style, How::Replaced, 1)]);
    assert_eq!(document.styles.len(), 1);
}

#[test]
fn what_has_no_place_is_told() {
    let line = [0; 117];
    let box_number = Boxed { kind: 0, caption: &[0x8e], ..Boxed::default() };
    let all = [
        (vec![0xff], What::Damage, How::Dropped),
        (vec![0xd0], What::Damage, How::Dropped),
        // Codes for merging, a sum, and those of WordPerfect 5.1 for merging.
        (vec![0x12], What::Field, How::Dropped),
        (vec![0xa3], What::Field, How::Dropped),
        (group(0xde, 0x31, &[]), What::Field, How::Dropped),
        // In the middle of the page from top to bottom, lines with numbers.
        (vec![0x86], What::Section, How::Dropped),
        (group(0xd3, 5, &[0; 10]), What::Section, How::Dropped),
        (columns(0, &[]), What::Section, How::Dropped),
        // Numbers of notes and how notes look.
        (group(0xd3, 2, &words(&[0, 5])), What::Note, How::Approximated),
        (group(0xd2, 3, &[0; 156]), What::Note, How::Approximated),
        // Text at a place of its own.
        (group(0xd3, 6, &[1, 0, 0, 0, 0]), What::ParagraphFormat, How::Dropped),
        // Numbers on another sign than a point, wider letters, pairs of letters, text from right to left, a printer's code.
        (group(0xd3, 0, b".,:,"), What::ParagraphFormat, How::Approximated),
        (group(0xd3, 10, &words(&[100, 100, 95, 100])), What::CharacterFormat, How::Dropped),
        (group(0xd3, 10, &words(&[100, 100, 0, 80])), What::CharacterFormat, How::Dropped),
        (group(0xd9, 3, &[0, 1]), What::CharacterFormat, How::Dropped),
        (group(0xd9, 6, &words(&[5])), What::CharacterFormat, How::Dropped),
        (group(0xd3, 19, &[1, 2]), What::ParagraphFormat, How::Dropped),
        (group(0xd9, 0, b"\0<27>E"), What::Own, How::Dropped),
        // Marks for a table of contents, a place that is referred to, words for an index, a table of contents itself.
        (text![group(0xd7, 0, &[0]), group(0xd7, 1, &[0])], What::Bookmark, How::Dropped),
        (group(0xd7, 8, b"tag\0"), What::Bookmark, How::Dropped),
        (group(0xd7, 3, b"word\0"), What::Field, How::Dropped),
        (group(0xd7, 2, &[0; 6]), What::Field, How::Dropped),
        (group(0xd9, 2, b"\0\0\x01Comment"), What::Comment, How::Dropped),
        // Lines, and a box of which the end is missing.
        (group(0xda, 5, &line), What::Object, How::Dropped),
        (group(0xda, 0, &line[1..]), What::Damage, How::Dropped),
        // Text that WordPerfect does not show, as it does not fit in its cell.
        (group(0xd4, 4, b"\0\0hidden"), What::Character, How::Dropped),
        (group(0xe1, 0, &[0; 5]), What::Unknown, How::Dropped),
        (group(0xfe, 0xfe, &[0; 5]), What::Unknown, How::Dropped),
    ];
    for (code, what, how) in all {
        let is_column = code[0] == 0xd2 && code[1] == 1;
        let code = if is_column { text![code, COLUMNS_ON] } else { code };
        let (document, losses) = read(text!["a", code, "b", HRT]);
        assert_eq!(kinds(&losses), [(what, how, 1)], "{:x?}", &code[..2]);
        assert_eq!(texts(&document.sections[0].blocks).concat(), "ab", "{:x?}", &code[..2]);
    }
    let (document, losses) = read(text!["a", a_box(0, box_number)]);
    assert_eq!(texts(&document.sections[0].blocks), ["a", ""]);
    assert_eq!(kinds(&losses), [(What::Field, How::Dropped, 1), (What::Object, How::Dropped, 1)]);
}

#[test]
fn what_only_the_program_needs_is_not_told() {
    let marks = [
        vec![0x96, 0x97, 0x9a, 0x9e, 0x9f, 0xbd, 0xbe],
        // Ends of pages and starts of lines, hyphenation, and text that was deleted.
        [0, 1, 2, 3, 5, 6, 7].into_iter().flat_map(|which| group(0xd4, which, &[0; 26])).collect(),
        group(0xd4, 8, b"\0\0\0\0\0\0\0\0deleted"),
        group(0xd0, 3, &[0; 4]),
        // Back to what is usual.
        group(0xd9, 3, &[1, 0]),
        group(0xd3, 0, b":.,."),
        group(0xd3, 10, &words(&[95, 80, 100, 0])),
        group(0xd3, 19, &[2, 1]),
        fixed(0xc6, &[0; 4]),
        fixed(0xc8, &[0; 2]),
    ];
    for mark in marks {
        assert_eq!(read_text(text!["a", mark, "b", HRT])[0].inlines, [Inline::text("ab")], "{mark:x?}");
    }
}

#[test]
fn a_file_with_all_of_it() {
    for version in [Version::V50, Version::V51] {
        let (document, losses) = read_file(&everything(version));
        let (page, on) = (SectionStart::Page, SectionStart::Continuous);
        let expected = [
            (
                page,
                strings(&["Title", "Bold and fine words.[0]", "a^b^1.5", "1.^Hanging text", "Together", ""]),
            ),
            (page, strings(&["Other page[1]", "|Head|2|", "|Wide|", "", "|left|right|"])),
            (on, strings(&["one", "[Column]two"])),
            (on, strings(&["*style", "Caption", "Boxed", "[D] 1."])),
            (page, strings(&["Landscape"])),
        ];
        assert_eq!(sections(&document), expected);
        assert_eq!((document.notes.len(), document.pictures.len()), (2, 1));
        let expected = [
            (What::Info, How::Dropped, 2),
            (What::List, How::Replaced, 1),
            (What::Picture, How::Approximated, 1),
            (What::Object, How::Replaced, 1),
        ];
        assert_eq!(kinds(&losses), expected);
    }
}
