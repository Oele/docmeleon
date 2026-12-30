//! What is read of files that are made here.

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_justwrite::{File, open};
use docmeleon_text::{
    Alignment, Block, Document, FieldKind, InlineKind, LineSpacing, Lines, NumberKind, Paragraph,
    PictureKind, RowHeight, SectionStart, TabKind, TabLeader, Underline,
};

mod made;

use made::{
    BOLD, COLOR, Doc, FIELD, FONT, FRAME, ITALIC, LETTER, LINE, PAGE, SECTION, SIZE, STAMP, UNDERLINE, USUAL,
    Words, block, file, fonts, format, frame, frames, names, of, outline, picture, section, table,
    usual_outline,
};

fn read(data: &[u8]) -> (Document, Losses) {
    open(data, &Limits::default()).unwrap()
}

/// The document of a file, of which nothing may be lost.
fn whole(data: &[u8]) -> Document {
    let (document, losses) = read(data);
    assert!(losses.is_empty(), "{losses:?}");
    document
}

fn told(losses: &Losses) -> Vec<(What, How)> {
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

fn paragraph(block: &Block) -> &Paragraph {
    match block {
        Block::Paragraph(paragraph) => paragraph,
        Block::Table(_) => panic!("a table"),
    }
}

/// The text of blocks, a line for each paragraph, with signs for what is no text.
fn text(blocks: &[Block]) -> Vec<String> {
    let one = |kind: &InlineKind| match kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "|".into(),
        InlineKind::LineBreak => "/".into(),
        InlineKind::Picture(_) => "[picture]".into(),
        InlineKind::Field(field) => match &field.kind {
            FieldKind::PageNumber => "#".into(),
            FieldKind::PageCount => "##".into(),
            FieldKind::Date => "date".into(),
            FieldKind::Word(code) => format!("{{{code}}}"),
            _ => "?".into(),
        },
        _ => "?".into(),
    };
    let line = |block: &Block| match block {
        Block::Paragraph(paragraph) => {
            let label = paragraph.label.iter().flat_map(|label| &label.inlines);
            label.chain(&paragraph.inlines).map(|inline| one(&inline.kind)).collect()
        }
        Block::Table(table) => format!("[table of {}]", table.rows.len()),
    };
    blocks.iter().map(line).collect()
}

fn twips(count: i64) -> Option<Length> {
    Some(Length::twips(count))
}

#[test]
fn paragraphs_and_looks() {
    let words = Words::new(1, 1)
        .say(b"Caf\xe9 ")
        .on(BOLD, 1)
        .on(ITALIC, 1)
        .say(b"black")
        .on(BOLD, 0)
        .on(UNDERLINE, 2)
        .on(FONT, 1)
        .on(SIZE, 105)
        .tab()
        .say(b"tea")
        .on(LINE, 0)
        .say(b"\r")
        .on(FONT, 2)
        .say(b"\xfc ")
        .on(FONT, 3)
        .say(b"\xe4\xe0")
        .end(2)
        .end(1)
        .say(b"The end");
    let mut doc = Doc::new(5, words);
    doc.formats.push((2, format(USUAL | 1, [720, -360, 144], [1, 2, 3], &[0x4922, 0x3dea, 0x0010])));
    let data = of(&[&doc], &[]);
    let document = whole(&data);
    assert_eq!(document.info.author.as_deref(), Some("Ann Example"));
    assert_eq!(document.default_chars.font.as_deref(), Some("Tms Rmn"));
    assert_eq!(document.default_chars.size, Some(Length::points(12)));
    let blocks = &document.sections[0].blocks;
    assert_eq!(text(blocks), ["Café black|tea/\u{f0fc} да", "", "The end"]);
    let looks: Vec<_> = paragraph(&blocks[0]).inlines.iter().map(|inline| &inline.props).collect();
    assert!(looks[0].is_empty());
    assert_eq!((looks[1].bold, looks[1].italic, looks[1].underline), (Some(true), Some(true), None));
    assert_eq!((looks[2].bold, looks[2].underline), (None, Some(Underline::Double)));
    assert_eq!((looks[3].font.as_deref(), looks[3].size), (Some("Helv"), twips(210)));
    let props = &paragraph(&blocks[1]).props;
    assert_eq!((props.alignment, props.left), (Some(Alignment::Center), twips(720)));
    assert_eq!((props.first_line, props.right), (twips(-360), twips(144)));
    assert_eq!((props.above, props.below), (Some(Length::points(6)), Some(Length::points(12))));
    assert_eq!(props.line_spacing, Some(LineSpacing::Multiple(Lines::new(3, 2))));
    let stops: Vec<_> = props.tabs.iter().flatten().map(|tab| (tab.position, tab.kind, tab.leader)).collect();
    let line = (Length::twips(7920), TabKind::Right, TabLeader::Line);
    let first = (Length::twips(8), TabKind::Left, TabLeader::None);
    assert_eq!(stops, [(Length::twips(9360), TabKind::Right, TabLeader::None), line, first]);
    assert!(paragraph(&blocks[2]).props.is_empty());
    let file = File::parse(&data).unwrap();
    assert_eq!((file.head().main, file.head().made.year), (5, 1991));
    assert_eq!(file.to_bytes(), data);
}

#[test]
fn a_long_text_in_pieces() {
    let line = b"All work and no play makes a dull boy. ";
    let words = Words::new(1, 1).say(&line.repeat(20)).end(1).say(b"\xee\xee\xeeaaaaaaaa");
    let mut doc = Doc::new(1, words);
    doc.piece = 50;
    let document = whole(&of(&[&doc], &[]));
    let line = String::from_utf8(line.repeat(20)).unwrap();
    assert_eq!(text(&document.sections[0].blocks), [&line[..], "îîîaaaaaaaa"]);
}

#[test]
fn pages_and_sections() {
    let words = Words::new(1, 1)
        .say(b"One")
        .end(1)
        .on(PAGE, 0)
        .say(b"\rTwo")
        .on(PAGE, 0)
        .say(b"\r")
        .say(b"Three")
        .end(1)
        .on(SECTION, 3)
        .say(b"\rFour");
    let mut doc = Doc::new(1, words);
    doc.paper = [11_952, 16_904, 700, 710, 1800, 1440, 1000, 1296];
    doc.objects[0].1 = section(0x1f8, 0, 9, 1, 2, [7, 8]);
    doc.objects.push((3, section(0x21, 360, 4, 3, 2, [7, 0])));
    let mut header = Doc::new(7, Words::new(1, 1).say(b"Page ").thing(STAMP, 2).say(b" of ").thing(STAMP, 3));
    (header.kind, header.paper) = (2, [11_952, 1440, 720, 720, 1800, 576, 1000, 90]);
    let mut footer = Doc::new(8, Words::new(1, 1));
    footer.kind = 3;
    let document = whole(&of(&[&doc, &header, &footer], &[]));
    let [one, two] = &document.sections[..] else { panic!("{}", document.sections.len()) };
    assert_eq!(text(&one.blocks), ["One", "Two", "Three"]);
    let breaks: Vec<_> = one.blocks.iter().map(|block| paragraph(block).props.page_break_before).collect();
    assert_eq!(breaks, [None, Some(true), Some(true)]);
    assert_eq!((one.page.width, one.page.height), (Length::twips(11_952), Length::twips(16_904)));
    assert_eq!((one.page.margins.left, one.page.margins.right), (Length::twips(1800), Length::twips(1000)));
    // The header says itself where it is; an empty footer is none.
    assert_eq!((one.page.header, one.page.footer), (Length::twips(576), Length::twips(710)));
    assert_eq!(text(one.headers.other.as_ref().unwrap()), ["Page # of ##"]);
    assert_eq!(one.footers.other, None);
    assert_eq!((one.first_page, one.columns.count, one.page_numbers), (None, 1, NumberKind::Decimal));
    assert_eq!((two.start, two.first_page), (SectionStart::Continuous, Some(3)));
    assert_eq!((two.columns.count, two.columns.gap), (2, Length::twips(360)));
    assert_eq!(text(two.headers.other.as_ref().unwrap()), ["Page (#) of ##"]);
    assert_eq!(text(&two.blocks), ["Four"]);
}

#[test]
fn outlines() {
    let words = Words::new(1, 1)
        .say(b"Plan")
        .on(0x51, 1)
        .say(b"\rRoot")
        .on(0x52, 1)
        .say(b"\rTwig")
        .on(0x52, 2)
        .say(b"\rLeaf")
        .on(0x41, 1)
        .say(b"\rText")
        .on(0x51, 1)
        .say(b"\rNext")
        .end(1)
        .on(SECTION, 3)
        .say(b"\r")
        .on(0x51, 1)
        .say(b"\rOther");
    let mut doc = Doc::new(1, words);
    let mut levels = [(0x1064, 1, 180, 0, 2, 2, 0); 7];
    levels[1] = (120, 2, 360, 0, 13, 1, 0xfc);
    doc.objects.extend([(3, section(0x40, 0, 9, 1, 4, [0, 0])), (4, outline(&levels))]);
    doc.formats.push((2, format(USUAL, [360, -160, 0], [0, 0, 2], &[])));
    let (document, losses) = read(&of(&[&doc], &[]));
    assert_eq!(told(&losses), [(What::List, How::Approximated)]);
    assert_eq!(losses.count(What::List), 2);
    let one = &document.sections[0].blocks;
    assert_eq!(text(one), ["Plan", "I.|Root", "A.|Twig", "B.|Leaf", "Text", "II.|Next"]);
    assert_eq!(text(&document.sections[1].blocks), ["", "1.|Other"]);
    let edges = |block| (paragraph(block).props.left, paragraph(block).props.first_line);
    assert_eq!(edges(&one[1]), (twips(600), twips(-600)));
    assert_eq!(edges(&one[2]), (twips(720 + 360), twips(-360)));
    // One that hangs out already has its number there.
    assert_eq!(edges(&one[3]), (twips(720 + 360 - 160 + 360), twips(-360)));
    assert_eq!(edges(&one[4]), (twips(600), None));
    assert_eq!(document.lists.len(), 2);
    let level = &document.lists[1].levels[0];
    assert_eq!(
        (level.kind, level.chars.bold, level.chars.font.as_deref()),
        (NumberKind::Decimal, Some(true), Some("Helv"))
    );
    let sign = &document.lists[1].levels[1];
    assert_eq!(
        (sign.kind, &sign.label[..]),
        (NumberKind::None, &[docmeleon_text::LabelPart::Text("\u{f0fc}".into())][..])
    );
}

#[test]
fn frames_in_the_line_and_on_the_page() {
    let words = Words::new(1, 1)
        .say(b"See ")
        .thing(FRAME, 5)
        .say(b" here")
        .end(1)
        .say(b"Then")
        .end(1)
        .on(FRAME, 9)
        .say(b"Last");
    let mut doc = Doc::new(1, words);
    doc.objects.extend([
        (5, frame(10, 3, [0, 0])),
        (6, frame(1, 4, [5000, 900])),
        (7, frame(9, 2, [0, 300])),
        (8, frames(&[5, 6, 7])),
        (9, frame(1, 6, [0, 0])),
    ]);
    doc.pages = vec![[1, 2, 0, 0], [2, 0, 12, 8], [3, 0, 0, 8]];
    let mut side = Doc::new(4, Words::new(1, 1).say(b"Aside"));
    side.kind = 8;
    let mut bar = Doc::new(6, Words::new(1, 1));
    bar.kind = 8;
    let metafile = [&[1, 0, 9, 0][..], &[7; 9000]].concat();
    let mut others = picture(3, [2000, 1000], [180, 100, 20, 0], &metafile);
    let head: &[(u8, &[u8])] = &[(4, b"Place"), (2, b"Days")];
    let row: &[(u8, &[u8])] = &[(2, b"Alaska"), (8, b"7")];
    others.extend(table(2, &[288, 1288, 2000], &[(700, head), (1200, row)]));
    let (document, losses) = read(&of(&[&doc, &side, &bar], &others));
    let about = How::Approximated;
    let told_all = told(&losses);
    assert_eq!(told_all, [(What::Table, about), (What::Object, about), (What::Own, How::Dropped)]);
    let blocks = &document.sections[0].blocks;
    assert_eq!(text(blocks), ["See [picture] here", "[table of 2]", "Aside", "Then", "Last"]);
    assert_eq!((document.pictures[0].kind, document.pictures[0].data.len()), (PictureKind::Wmf, 9004));
    let InlineKind::Picture(placed) = &paragraph(&blocks[0]).inlines[1].kind else { panic!() };
    assert_eq!((placed.width, placed.height), (twips(1800), twips(900)));
    let Block::Table(table) = &blocks[1] else { panic!() };
    let widths: Vec<_> = table.rows[0].cells.iter().map(|cell| cell.width).collect();
    assert_eq!(widths, [Length::twips(1000), Length::twips(712)]);
    assert_eq!(table.rows[0].height, RowHeight::AtLeast(Length::twips(300)));
    let cell = &table.rows[1].cells[1];
    assert_eq!(
        (text(&cell.blocks), paragraph(&cell.blocks[0]).props.alignment),
        (vec!["7".into()], Some(Alignment::Right))
    );
    assert_eq!(paragraph(&cell.blocks[0]).inlines[0].props.bold, Some(true));
    assert!(cell.borders.top.is_some());
}

#[test]
fn what_the_program_fills_in() {
    let words = Words::new(1, 1)
        .thing(STAMP, 7)
        .thing(STAMP, 0)
        .thing(STAMP, 11)
        .thing(FIELD, 2)
        .thing(FIELD, 3)
        .thing(STAMP, 99)
        .say(b"\x05\x01.");
    let mut doc = Doc::new(1, words);
    doc.objects.push((4, names(&[b"First", b"Zip Code"])));
    let (document, losses) = read(&of(&[&doc], &[]));
    let line = "date{FILENAME}{AUTHOR}{MERGEFIELD \"Zip Code\"}.";
    assert_eq!(text(&document.sections[0].blocks), [line]);
    assert_eq!(told(&losses), [(What::Character, How::Dropped), (What::Field, How::Dropped)]);
    let InlineKind::Field(field) = &paragraph(&document.sections[0].blocks[0]).inlines[3].kind else {
        panic!()
    };
    assert_eq!(field.result[0].kind, InlineKind::Text("«Zip Code»".into()));
}

#[test]
fn russian_in_fonts_that_do_not_say_so() {
    let words = Words::new(1, 1).say(
        "Но это всего лишь Word."
            .chars()
            .map(|c| match c {
                'А'..='я' => (c as u32 - 'А' as u32 + 0xc0) as u8,
                _ => c as u8,
            })
            .collect::<Vec<_>>()
            .as_slice(),
    );
    let (document, losses) = read(&of(&[&Doc::new(1, words)], &[]));
    assert_eq!(text(&document.sections[0].blocks), ["Но это всего лишь Word."]);
    assert_eq!(told(&losses), [(What::Font, How::Approximated)]);
}

#[test]
fn what_is_lost_is_told() {
    let words = Words::new(1, 1)
        .on(COLOR, 4)
        .say(b"red")
        .on(COLOR, 0)
        .on(0x2b, 7)
        .say(b" mark")
        .on(0x77, 7)
        .say(b" what")
        .end(9);
    let mut doc = Doc::new(1, words);
    doc.formats.push((3, format(4, [0; 3], [0, 0, 2], &[])));
    let mut envelope = Doc::new(2, Words::new(1, 1).say(b"To you"));
    envelope.kind = 5;
    let other = block([9, 9], 1, 1, b"?".to_vec());
    let (document, losses) = read(&of(&[&doc, &envelope], &[other]));
    assert_eq!(text(&document.sections[0].blocks), ["red mark what", ""]);
    let dropped = |what| (what, How::Dropped);
    let mut all = told(&losses);
    all.sort_by_key(|(what, _)| format!("{what:?}"));
    let expected = [What::CharacterFormat, What::Own, What::ParagraphFormat, What::Unknown];
    assert_eq!(all, expected.map(dropped));
}

#[test]
fn files_that_are_none_or_damaged() {
    let limits = Limits::default();
    assert_eq!(open(b"FFFFIIII\x08\0", &limits).unwrap_err(), Error::NoText);
    assert_eq!(open(b"FFFFIIII\x09\0", &limits).unwrap_err(), Error::UnsupportedVersion);
    assert_eq!(open(b"FFFF", &limits).unwrap_err(), Error::NotThisFormat);
    // The head names a document that is not there; a header and a text that are in each other.
    let mut doc = Doc::new(1, Words::new(1, 1).say(b"In").thing(FRAME, 5));
    doc.objects.push((5, frame(1, 1, [0, 0])));
    let blocks = [vec![fonts(&[(0, b"Helv")])], doc.blocks()].concat();
    let (document, losses) = read(&file(6, &blocks));
    assert_eq!(text(&document.sections[0].blocks), ["In"]);
    assert!(told(&losses).contains(&(What::Damage, How::Replaced)));
    // A text that is cut off.
    let data = of(&[&Doc::new(1, Words::new(1, 1).say(b"Some words and more of them"))], &[]);
    let at = data.windows(10).position(|ten| ten == b"Some words").unwrap();
    let (document, losses) = read(&data[..at + 10]);
    assert_eq!(text(&document.sections[0].blocks), ["Some words"]);
    assert!(told(&losses).contains(&(What::Damage, How::Dropped)));
    // Paper on which nothing fits.
    let mut doc = Doc::new(1, Words::new(1, 1).say(b"In"));
    (doc.paper, doc.objects[1].1) = ([3000, 3000, 0, 0, 1440, 0, 1440, 0], usual_outline());
    let (document, losses) = read(&of(&[&doc], &[]));
    assert_eq!(document.sections[0].page.width, Length::twips(LETTER[0].into()));
    assert_eq!(told(&losses), [(What::Section, How::Replaced)]);
}
