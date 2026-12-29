//! The numbers in files of Word 6 and 95, made by hand.

use docmeleon_core::{Color, How, Length, Limits, Losses, Rgb, What};
use docmeleon_doc::{File, open};
use docmeleon_text::*;

/// Text with its mark at the end, its style and what is said of it as a paragraph.
type Para = (&'static str, u16, Vec<u8>);

fn words(all: impl IntoIterator<Item = u16>) -> Vec<u8> {
    all.into_iter().flat_map(u16::to_le_bytes).collect()
}

fn longs(all: impl IntoIterator<Item = u32>) -> Vec<u8> {
    all.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// What a number looks like.
#[derive(Clone, Copy)]
struct Number {
    kind: u8,
    before: &'static [u8],
    after: &'static [u8],
    start: u16,
    /// Three bytes with what is so of it or not, and how its letters look.
    says: [u8; 3],
    font: u16,
    size: u16,
    /// How far the text is from its start, and from its end.
    room: [u16; 2],
    more: [u8; 4],
}

const DIGITS: Number = Number {
    kind: 0,
    before: b"",
    after: b".",
    start: 1,
    says: [8, 0, 0],
    font: 0x8001,
    size: 0,
    room: [360, 0],
    more: [0; 4],
};
const SIGN: Number = Number { kind: 255, before: b"\xb7", after: b"", font: 1, ..DIGITS };
/// With the numbers of the levels around it.
const WITH_THOSE: u8 = 4;

impl Number {
    fn bytes(&self) -> Vec<u8> {
        let [before, after] = [self.before, self.after].map(|text| text.len() as u8);
        let mut out = vec![self.kind, before, after];
        out.extend(self.says);
        out.extend(words([self.font, self.size, self.start, self.room[0], self.room[1]]));
        out.extend(self.more);
        out.extend([self.before, self.after].concat());
        out.resize(52, 0);
        out
    }

    /// Of a paragraph on this level.
    fn at(&self, level: u8) -> Vec<u8> {
        [&[0x0d, level, 0x0c, 52][..], &self.bytes()].concat()
    }
}

/// A style of paragraphs with what it says.
fn style(name: &str, known: u16, base: u16, paras: &[u8]) -> Vec<u8> {
    let mut out = words([known, 1 | base << 4, 2, 0]);
    out.push(name.len() as u8);
    out.extend(name.bytes().chain([0]));
    out.resize(out.len().next_multiple_of(2), 0);
    out.extend(words([paras.len() as u16 + 2, 0]));
    out.extend(paras);
    out.resize(out.len().next_multiple_of(2), 0);
    out.extend([0, 0]);
    out
}

/// A file with these paragraphs, styles beside the usual one, and sections: the paragraph that each starts with and what it says.
fn made(paras: &[Para], styles: &[Vec<u8>], sections: &[(usize, Vec<u8>)]) -> (Document, Losses) {
    const START: usize = 0x300;
    let mut main = vec![0; START];
    let mut places = vec![START as u32];
    for (text, ..) in paras {
        main.extend(text.bytes());
        places.push(main.len() as u32);
    }
    let end = main.len();
    main.resize(end.next_multiple_of(512), 0);
    let first = (main.len() / 512) as u16;
    // One page says that nothing is said of letters; then each paragraph has its own.
    main.extend(longs([START as u32, end as u32]));
    main.resize(main.len().next_multiple_of(512), 0);
    let last = main.len() - 1;
    main[last] = 1;
    for (k, (_, style, says)) in paras.iter().enumerate() {
        let mut said = [words([*style]), says.clone()].concat();
        said.resize(said.len().next_multiple_of(2), 0);
        let mut page = longs([places[k], places[k + 1]]);
        page.extend([20, 0, 0, 0, 0, 0, 0]);
        page.resize(40, 0);
        page.push((said.len() / 2) as u8);
        page.extend(said);
        page.resize(511, 0);
        page.push(1);
        main.extend(page);
    }
    let mut sheet = words([14, styles.len() as u16 + 1, 8, 1, 75, 15, 0, 0]);
    for style in [&style("Normal", 0, 0xfff, &[])].into_iter().chain(styles) {
        sheet.extend(words([style.len() as u16]));
        sheet.extend(style);
    }
    let mut fonts = Vec::new();
    for (charset, name) in [(0, "Times New Roman"), (2, "Symbol"), (177, "David")] {
        fonts.extend([name.len() as u8 + 6, 0x12, 0x90, 1, charset, 0]);
        fonts.extend(name.bytes().chain([0]));
    }
    fonts.splice(0..0, words([fonts.len() as u16 + 2]));
    let (mut starts, mut of_sections) = (Vec::new(), Vec::new());
    for (para, says) in sections {
        starts.push(places[*para] - START as u32);
        of_sections.extend([words([0]), longs([main.len() as u32]), vec![0; 6]].concat());
        main.extend([words([says.len() as u16]), says.clone()].concat());
    }
    let total = (end - START) as u32;
    starts.push(total);
    let count = paras.len() as u16;
    for (which, own) in [
        (1, sheet),
        (6, [longs(starts), of_sections].concat()),
        (12, [longs([places[0], end as u32]), words([first])].concat()),
        (13, [longs(places.iter().copied()), words(first + 1..first + 1 + count)].concat()),
        (15, fonts),
    ] {
        let place = 0x58 + 8 * which;
        let pair = longs([main.len() as u32, own.len() as u32]);
        main[place..place + 8].copy_from_slice(&pair);
        main.extend(own);
    }
    let mut put = |at: usize, bytes: Vec<u8>| main[at..at + bytes.len()].copy_from_slice(&bytes);
    put(0, words([0xa5dc, 104, 0, 0x409, 0, 0]));
    put(0x18, longs([START as u32, end as u32]));
    put(0x34, longs([total]));
    put(0x18a, words([first, first + 1, 1, count]));
    let file = File::from_streams([("WordDocument", main)]).unwrap();
    open(&file.to_bytes(), &Limits::default()).unwrap()
}

fn label(paragraph: &Paragraph) -> String {
    let one = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.to_string(),
        InlineKind::Tab => "\t".into(),
        _ => "?".into(),
    };
    paragraph.label.iter().flat_map(|label| &label.inlines).map(one).collect()
}

fn paragraphs(blocks: &[Block]) -> Vec<&Paragraph> {
    let mut all = Vec::new();
    for block in blocks {
        match block {
            Block::Paragraph(own) => all.push(own),
            Block::Table(table) => {
                let cells = table.rows.iter().flat_map(|row| &row.cells);
                all.extend(cells.flat_map(|cell| paragraphs(&cell.blocks)));
            }
        }
    }
    all
}

/// What stands before each paragraph, without the tab after it.
fn labels(document: &Document) -> Vec<String> {
    let all = document.sections.iter().flat_map(|section| paragraphs(&section.blocks));
    all.map(|paragraph| label(paragraph).trim_end().to_owned()).collect()
}

fn labels_of(numbers: &[Vec<u8>]) -> Vec<String> {
    let paras: Vec<Para> = numbers.iter().map(|says| ("a\r", 0, says.clone())).collect();
    labels(&made(&paras, &[], &[(0, vec![])]).0)
}

#[test]
fn when_a_count_goes_on() {
    let own = DIGITS.at(10);
    let from = |start: u16| Number { start, ..DIGITS }.at(10);
    let none = Vec::new;
    // A paragraph without a number ends it; the first number that it has holds only there.
    assert_eq!(
        labels_of(&[own.clone(), from(5), none(), from(5), own.clone(), none(), own.clone()]),
        ["1.", "2.", "", "5.", "6.", "", "1."]
    );
    // One that is skipped and one with a sign do not end it, whatever they look like.
    let skipped = [Number { start: 9, ..SIGN }.at(12), vec![0x0d, 12]];
    let [first, second] = skipped;
    assert_eq!(
        labels_of(&[own.clone(), first, SIGN.at(11), SIGN.at(10), second, own.clone()]),
        ["1.", "", "\u{f0b7}", "\u{f0b7}", "", "2."]
    );
    // Neither do numbers in other letters, but those that show something else start anew.
    let bold = Number { says: [0x18, 8, 0], ..DIGITS }.at(10);
    let letters = Number { kind: 4, after: b")", ..DIGITS }.at(10);
    let paren = Number { after: b")", start: 2, ..DIGITS }.at(10);
    assert_eq!(
        labels_of(&[own, bold, letters.clone(), letters.clone(), paren, letters]),
        ["1.", "2.", "a)", "b)", "2)", "a)"]
    );
}

#[test]
fn headings_are_counted_through() {
    let level = |before, after, says| Number { before, after, says: [says, 0, 0], room: [0, 144], ..DIGITS };
    let first = level(b"", b".", 0);
    let second = level(b"", b"", WITH_THOSE);
    let third = level(b".", b"", WITH_THOSE);
    let styles = [
        style("heading 1", 1, 0, &first.at(1)),
        style("heading 2", 2, 0, &second.at(2)),
        style("heading 3", 3, 0, &third.at(3)),
        style("Unnumbered", 0xffe, 1, &[0x0d, 0]),
        style("Appendix", 0xffe, 1, &[]),
    ];
    let of = |style: u16| ("a\r", style, Vec::new());
    let list = Number { says: [WITH_THOSE | 8, 0, 0], ..DIGITS };
    let own = |level: u8| ("a\r", 0, list.at(level));
    let paras =
        [of(1), of(3), of(0), of(2), own(1), own(2), of(4), of(3), of(5), of(0), own(2), own(1), of(2)];
    let expected = ["1.", "1.1.1", "", "1.2", "1.", "1.1.", "", "1.2.1", "2.", "", "1.1.", "2.", "2.1"];
    let (document, losses) = made(&paras, &styles, &[(0, vec![])]);
    assert_eq!(labels(&document), expected);
    assert!(losses.is_empty(), "{losses:?}");
    // A new heading gets its number by its style.
    let item = |style: usize| document.styles[style].item.map(|item| (item.list, item.level));
    let list = item(1).unwrap().0;
    assert_eq!([item(2), item(3), item(4)], [Some((list, 1)), Some((list, 2)), None]);
    assert_eq!(document.lists[list.0 as usize].levels.len(), 3);

    // They go on in the next section, if that does not say that they start again.
    let paras = [of(1), of(2), of(2), of(1), of(2)];
    let restarts = |at: usize| {
        let mut says = [&[0x85, 212][..], &[0; 212]].concat();
        says[2 + at] = 1;
        says
    };
    for (section, expected) in [(restarts(145), ["1.2", "2.", "2.1"]), (restarts(144), ["1.1", "2.", "2.1"])]
    {
        let (document, _) = made(&paras, &styles, &[(0, vec![]), (2, section)]);
        assert_eq!(labels(&document)[2..], expected);
    }
}

#[test]
fn levels_that_the_section_gave() {
    // Word 6 puts the text four bytes too early in these.
    let mut early = Number { says: [WITH_THOSE | 8, 0, 0], after: b"", ..DIGITS }.at(1);
    early[4 + 2] = 1;
    early[4 + 16] = b'.';
    let second = [&[0x0d, 2][..], &early[2..]].concat();
    let sign = SIGN.at(1);
    let number = DIGITS.at(10);
    assert_eq!(
        labels_of(&[early.clone(), second.clone(), second, early, vec![], sign, number]),
        ["1.", "1.1.", "1.2.", "2.", "", "\u{f0b7}", "1."]
    );
}

#[test]
fn what_a_number_looks_like() {
    let looks = Number {
        kind: 1,
        before: b"\xf4\xf8\xf7 ",
        // Bold, not italic, with a space before it; red.
        says: [0x38, 0x0c, 6 << 3],
        font: 2,
        size: 28,
        room: [0, 144],
        ..DIGITS
    };
    let sided = Number { says: [2, 0, 0], room: [0, 0], ..DIGITS };
    let empty = Number { before: b"", ..SIGN };
    let paras =
        [("a\r", 0, looks.at(10)), ("b\r", 0, vec![]), ("c\r", 0, sided.at(10)), ("d\r", 0, empty.at(11))];
    let (document, losses) = made(&paras, &[], &[(0, vec![])]);
    let all = paragraphs(&document.sections[0].blocks);
    assert_eq!([0, 2, 3].map(|at: usize| label(all[at])), [" פרק I. ", "1.", ""]);
    let props = &all[0].label.as_ref().unwrap().inlines[0].props;
    assert_eq!((props.bold, props.italic), (Some(true), Some(false)));
    assert_eq!((props.font.as_deref(), props.size), (Some("David"), Some(Length::points(14))));
    assert_eq!(props.color, Some(Color::Rgb(Rgb::from_bytes([255, 0, 0]))));
    // That a number ends where its room does is told.
    let told: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    assert_eq!(told, [(What::List, How::Approximated)]);
}

#[test]
fn numbers_go_down_a_column() {
    let cell = |text, says: Vec<u8>| (text, 0, [&[0x18, 1][..], &says].concat());
    // Two cells of an inch.
    let mut table = vec![0x18, 1, 0x19, 1, 0xbe];
    table.extend(words([1 + 1 + 6 + 20]));
    table.extend([&[2][..], &words([0, 1440, 2880]), &[0; 20]].concat());
    let row = ("\x07", 0, table);
    let number = DIGITS.at(10);
    let one = || cell("1\x07", number.clone());
    let plain = || cell("a\x07", vec![]);
    let (document, losses) = made(
        &[one(), plain(), row.clone(), one(), plain(), row.clone(), one(), one(), row, ("b\r", 0, vec![])],
        &[],
        &[(0, vec![])],
    );
    assert_eq!(labels(&document), ["1.", "", "2.", "", "3.", "1.", ""]);
    // Word goes on from one column into the next.
    let told: Vec<_> = losses.iter().map(|loss| (loss.what, loss.how)).collect();
    assert_eq!(told, [(What::List, How::Approximated)]);
}
