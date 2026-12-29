//! Pictures, objects and drawings of Word 6 and 95, in files made by hand.

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_doc::{File, open};
use docmeleon_testing::{Random, damage};
use docmeleon_text::*;

/// Where the text starts in the stream, and what the text names. The pages with looks come behind these.
const TEXT: usize = 0x300;
const BEHIND: usize = 0x400;

const METAFILE: [u8; 18] = [1, 0, 9, 0, 0, 3, 12, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0];

fn words(all: impl IntoIterator<Item = u16>) -> Vec<u8> {
    all.into_iter().flat_map(u16::to_le_bytes).collect()
}

fn longs(all: impl IntoIterator<Item = u32>) -> Vec<u8> {
    all.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// A file with its text in stretches, what is said of the characters of each, what the text names, how many characters the parts of
/// the text have, and tables by their numbers.
#[derive(Default)]
struct Made {
    text: Vec<(&'static str, Vec<u8>)>,
    behind: Vec<u8>,
    lengths: [u32; 8],
    tables: Vec<(usize, Vec<u8>)>,
}

impl Made {
    fn stream(&self) -> Vec<u8> {
        let mut main = vec![0; TEXT];
        let mut ends = vec![TEXT as u32];
        let mut page = [0; 512];
        let (count, mut free) = (self.text.len(), 511);
        for (k, (text, said)) in self.text.iter().enumerate() {
            main.extend(text.bytes());
            ends.push(main.len() as u32);
            free = (free - said.len() - 1) & !1;
            page[free] = said.len() as u8;
            page[free + 1..][..said.len()].copy_from_slice(said);
            page[4 * (count + 1) + k] = (free / 2) as u8;
        }
        page[511] = count as u8;
        let head = longs(ends.iter().copied());
        page[..head.len()].copy_from_slice(&head);
        let end = main.len() as u32;
        assert!(main.len() <= BEHIND);
        main.resize(BEHIND, 0);
        main.extend(&self.behind);
        main.resize(main.len().next_multiple_of(512), 0);
        let first = (main.len() / 512) as u16;
        main.extend(page);
        // Nothing is said of the paragraphs.
        let mut page = [0; 512];
        page[..8].copy_from_slice(&longs([TEXT as u32, end]));
        page[511] = 1;
        main.extend(page);

        let pages = |number| [longs([TEXT as u32, end]), words([number])].concat();
        let own = [(12, pages(first)), (13, pages(first + 1))];
        for (k, table) in own.iter().chain(&self.tables) {
            let place = if *k < 38 { 0x58 + 8 * k } else { 0x192 + 8 * (k - 38) };
            let pair = longs([main.len() as u32, table.len() as u32]);
            main[place..place + 8].copy_from_slice(&pair);
            main.extend(table);
        }
        main[..4].copy_from_slice(&words([0xa5dc, 101]));
        main[0x18..0x20].copy_from_slice(&longs([TEXT as u32, end]));
        let mut lengths = self.lengths;
        if lengths == [0; 8] {
            lengths[0] = end - TEXT as u32;
        }
        main[0x34..0x54].copy_from_slice(&longs(lengths));
        main
    }

    fn open(&self) -> (Document, Losses) {
        read(&File::from_streams([("WordDocument", self.stream())]).unwrap().to_bytes())
    }
}

fn read(bytes: &[u8]) -> (Document, Losses) {
    open(bytes, &Limits::default()).unwrap()
}

/// Says that a character is a picture at this place, or with one more change that it is an object.
fn named(place: u32, is_object: bool) -> Vec<u8> {
    let object: &[u8] = if is_object { &[0x4b, 1] } else { &[] };
    [&[0x75, 1, 0x44, 4], &place.to_le_bytes()[..], object].concat()
}

const SPECIAL: [u8; 2] = [0x75, 1];

/// A picture of 1440 by 720 twips with its head: `scale` in thousandths, and what is cut off at the left and at the bottom.
fn picture(kind: u16, bitmap: [u16; 7], scale: [u16; 2], cut: [u16; 2], own: &[u8]) -> Vec<u8> {
    let mut out = longs([58 + own.len() as u32]);
    out.extend(words([58, kind, 2540, 1270, 0]));
    out.extend(words(bitmap));
    out.extend(words([1440, 720, scale[0], scale[1], cut[0], 0, 0, cut[1]]));
    out.resize(58, 0);
    out.extend(own);
    out
}

/// A paragraph with one character that names what is behind the text.
fn with_picture(behind: Vec<u8>) -> Made {
    let text = vec![("a", vec![]), ("\u{1}", named(BEHIND as u32, false)), ("b\r", vec![])];
    Made { text, behind, ..Made::default() }
}

fn pictures(document: &Document) -> Vec<&PlacedPicture> {
    let mut found = Vec::new();
    for block in &document.sections[0].blocks {
        let Block::Paragraph(paragraph) = block else { continue };
        found.extend(paragraph.inlines.iter().filter_map(|inline| match &inline.kind {
            InlineKind::Picture(picture) => Some(picture),
            _ => None,
        }));
    }
    found
}

/// The text of each paragraph.
fn lines(document: &Document) -> Vec<String> {
    let text = |block: &Block| {
        let Block::Paragraph(paragraph) = block else { return String::new() };
        let own = paragraph.inlines.iter().map(|inline| match &inline.kind {
            InlineKind::Text(text) => &text[..],
            _ => "",
        });
        own.collect()
    };
    document.sections[0].blocks.iter().map(text).collect()
}

fn count(losses: &Losses, what: What, how: How) -> u32 {
    losses.iter().find(|loss| (loss.what, loss.how) == (what, how)).map_or(0, |loss| loss.count)
}

fn points(n: i64) -> Option<Length> {
    Some(Length::points(n))
}

#[test]
fn a_metafile_with_its_size() {
    let (document, losses) = with_picture(picture(8, [0; 7], [500, 0], [0; 2], &METAFILE)).open();
    assert_eq!(document.pictures, [Picture { kind: PictureKind::Wmf, data: METAFILE.to_vec().into() }]);
    let shown = pictures(&document);
    assert_eq!((shown[0].width, shown[0].height), (points(36), points(36)));
    assert_eq!(shown[0].crop, Sides::default());
    assert_eq!(count(&losses, What::Picture, How::Dropped), 0);

    // What is cut off is no part of the size: 720 and 360 twips are left.
    let (document, _) = with_picture(picture(8, [0; 7], [500, 1000], [720, 360], &METAFILE)).open();
    let shown = pictures(&document);
    assert_eq!((shown[0].width, shown[0].height), (points(18), points(18)));
    let crop = Sides { left: Length::points(18), bottom: Length::points(18), ..Sides::default() };
    assert_eq!(shown[0].crop, crop);
}

#[test]
fn a_bitmap_and_one_that_is_not_all_there() {
    // Three dots by two, of which each row has two bytes.
    let bitmap = |height| [0, 3, height, 2, 0x0101, 0, 0];
    let (document, _) = with_picture(picture(99, bitmap(2), [1000; 2], [0; 2], &[0xa0, 0, 0x40, 0])).open();
    assert_eq!(document.pictures[0].kind, PictureKind::Dib);
    let data = &document.pictures[0].data;
    assert_eq!((data.len(), data[48], data[52]), (40 + 8 + 8, 0x40, 0xa0));

    let (document, losses) =
        with_picture(picture(99, bitmap(60_000), [1000; 2], [0; 2], &[0xa0, 0, 0x40, 0])).open();
    assert!(document.pictures.is_empty());
    assert_eq!(count(&losses, What::Picture, How::Dropped), 1);
}

#[test]
fn a_picture_of_a_macintosh_behind_the_cross_that_stands_for_it() {
    let mut cross = METAFILE.to_vec();
    cross.resize(58, 0);
    cross.extend(b"\x0e\0\0\0\x26\x06\x0f\0\x12\0Word\xff\xff\x08\0\0\0");
    let of = |len| [&cross[..], &longs([90, len]), &[0; 4]].concat();
    let own = [0, 12, 0, 0, 0, 0, 0, 72, 0, 72, 0x11, 1, 0xff, 0];
    let open = |own: &[u8]| with_picture(picture(8, [0; 7], [1000; 2], [0; 2], own)).open().0;
    let document = open(&[of(14), own.to_vec()].concat());
    assert_eq!(document.pictures, [Picture { kind: PictureKind::Pict, data: own.to_vec().into() }]);
    // Without one there is only the cross.
    assert_eq!(open(&of(0)).pictures[0].kind, PictureKind::Wmf);
}

#[test]
fn what_is_no_picture() {
    // The name of a file, a place that is not there, and what a program put there for a field.
    let (document, losses) = with_picture(picture(98, [0; 7], [1000; 2], [0; 2], b"\x05A.TIF")).open();
    assert!(document.pictures.is_empty());
    assert_eq!(count(&losses, What::Picture, How::Dropped), 1);
    let text = vec![("\u{1}", named(0x7fff_ffff, false)), ("b\r", vec![])];
    assert!(Made { text, ..Made::default() }.open().0.pictures.is_empty());
    let mut made = with_picture(picture(8, [0; 7], [1000; 2], [0; 2], &METAFILE));
    made.text[1].1.extend([0x47, 1]);
    assert!(made.open().0.pictures.is_empty());
}

#[test]
fn boxes_to_check() {
    // What the box is, what is said of it, and what it was made as, behind a name.
    for (state, usual, sign) in [(0, 1, "☐"), (1, 0, "☒"), (25, 0, "☐"), (25, 1, "☒")] {
        let own = [&[1 | state << 2, 0x80, 0, 0, 0, 0, 0, 0, 2][..], b"Ab\0", &[usual, 0]].concat();
        let mut data = vec![("\u{1}", named(BEHIND as u32, false))];
        data[0].1.extend([0x47, 1]);
        let mark = |mark| (mark, SPECIAL.to_vec());
        let text =
            [vec![mark("\u{13}"), (" FORMCHECKBOX ", vec![])], data, vec![mark("\u{15}"), ("\r", vec![])]];
        let fields = [longs([0, 16, 17]), vec![0x13, 71, 0x15, 0]].concat();
        let made = Made {
            text: text.concat(),
            behind: picture(8, [0; 7], [1000; 2], [0; 2], &own),
            tables: vec![(16, fields)],
            ..Made::default()
        };
        let document = made.open().0;
        let Block::Paragraph(paragraph) = &document.sections[0].blocks[0] else { panic!("a paragraph") };
        let InlineKind::Field(field) = &paragraph.inlines[0].kind else { panic!("a field") };
        let shown = field.result.iter().map(|inline| &inline.kind).collect::<Vec<_>>();
        assert_eq!(shown, [&InlineKind::Text(sign.into())], "{state} {usual}");
    }
}

/// Makes storages of streams: `of` says in which one each is, and what is no stream any more.
fn with_storages(file: &[u8], of: &[(&str, &str)]) -> Vec<u8> {
    let mut file = file.to_vec();
    let find = |file: &[u8], name: &str| {
        let units: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let found = |at: &usize| file[*at..].starts_with(&units) && file[*at + 64] == units.len() as u8;
        (512..file.len()).step_by(128).find(found).unwrap()
    };
    let root = find(&file, "Root Entry");
    let set = |file: &mut Vec<u8>, at: usize, n: u32| file[at..at + 4].copy_from_slice(&n.to_le_bytes());
    let mut names: Vec<&str> = of.iter().map(|(name, _)| *name).collect();
    names.push("WordDocument");
    for name in &names {
        let at = find(&file, name);
        [68, 72, 76].iter().for_each(|link| set(&mut file, at + link, u32::MAX));
    }
    let first = find(&file, "WordDocument");
    set(&mut file, root + 76, ((first - root) / 128) as u32);
    for (name, storage) in of {
        let own = find(&file, name);
        if storage.is_empty() {
            file[own + 66] = 1;
            set(&mut file, first + 72, ((own - root) / 128) as u32);
            continue;
        }
        let around = find(&file, storage);
        file[around + 66] = 1;
        // Those of one storage hang below each other.
        let before = file[around + 76..around + 80].to_vec();
        file[own + 72..own + 76].copy_from_slice(&before);
        set(&mut file, around + 76, ((own - root) / 128) as u32);
    }
    file
}

/// A file with an object of number 77, and with a field that shows the one of this number.
fn with_object(number: u32) -> Vec<u8> {
    let text = vec![
        ("a\u{13} EMBED Some.Program \u{14}", SPECIAL.to_vec()),
        ("\u{1}", named(number, true)),
        ("\u{15}", SPECIAL.to_vec()),
        ("b\r", vec![]),
    ];
    let mut head = longs([76, 0, 8 << 16, 2540, 1270, 1440, 720]);
    head.resize(44, 0);
    head.extend(longs([500, 1000, 0, 0, 360, 0]));
    head.resize(76, 0);
    let own = [&words([8, 2540, 1270, 0])[..], &METAFILE].concat();
    let streams = [
        ("WordDocument", Made { text, ..Made::default() }.stream()),
        ("ObjectPool", vec![]),
        ("_77", vec![]),
        ("\u{3}PIC", head),
        ("\u{3}META", own),
    ];
    let file = File::from_streams(streams).unwrap().to_bytes();
    let of = [("ObjectPool", ""), ("_77", "ObjectPool"), ("\u{3}PIC", "_77"), ("\u{3}META", "_77")];
    with_storages(&file, &of)
}

#[test]
fn the_picture_of_an_object() {
    let (document, losses) = read(&with_object(77));
    assert_eq!(document.pictures, [Picture { kind: PictureKind::Wmf, data: METAFILE.to_vec().into() }]);
    let shown = pictures(&document);
    assert_eq!((shown[0].width, shown[0].height), (points(27), points(36)));
    assert_eq!(shown[0].crop, Sides { right: Length::points(9), ..Sides::default() });
    assert_eq!(count(&losses, What::Object, How::Approximated), 1);
    assert_eq!(lines(&document), ["ab"]);

    let (document, losses) = read(&with_object(78));
    assert!(document.pictures.is_empty());
    assert_eq!(count(&losses, What::Object, How::Dropped), 1);
}

/// Three drawings: the first has nothing but lines, the second two boxes and the third one.
fn with_drawings() -> Made {
    let drawing = || ("\u{8}", SPECIAL.to_vec());
    let text = vec![
        ("a", vec![]),
        drawing(),
        ("\r", vec![]),
        drawing(),
        ("b\r", vec![]),
        drawing(),
        ("c\r", vec![]),
        ("one\rtwo\rthree\r\r", vec![]),
    ];
    let item = |boxes| [longs([BEHIND as u32]), words([boxes])].concat();
    let drawings = [longs([1, 3, 6, 9]), item(0), item(2), item(1)].concat();
    Made {
        text,
        lengths: [9, 0, 0, 0, 0, 0, 15, 0],
        tables: vec![(38, drawings), (56, longs([0, 4, 8, 14, 17]))],
        ..Made::default()
    }
}

#[test]
fn texts_of_boxes_stand_behind_the_paragraph_of_their_drawing() {
    let (document, losses) = with_drawings().open();
    assert_eq!(lines(&document), ["a", "b", "one", "two", "c", "three"]);
    assert_eq!(count(&losses, What::Object, How::Dropped), 1);
    assert_eq!(count(&losses, What::Object, How::Approximated), 2);
}

#[test]
fn damaged_files_do_no_harm() {
    let limits = Limits { memory: 64 << 20, work: 50_000_000, depth: 100 };
    let of = |made: Made| File::from_streams([("WordDocument", made.stream())]).unwrap().to_bytes();
    let bitmap = picture(99, [0, 3, 2, 2, 0x0101, 0, 0], [1000; 2], [0; 2], &[0xa0, 0, 0x40, 0]);
    let whole = [of(with_picture(bitmap)), of(with_drawings()), with_object(77)];
    let pieces: [&[u8]; 6] =
        [&[0xff; 4], &[0; 4], &[0xff, 0x7f], &[0, 0x80], &[0x44, 4, 0, 4, 0, 0], &[99, 0]];
    for seed in 0..3000 {
        let bytes = damage(&mut Random::new(seed), &whole[seed as usize % whole.len()], &pieces);
        match open(&bytes, &limits) {
            Ok(_)
            | Err(Error::NotThisFormat | Error::Protected | Error::UnsupportedVersion | Error::Limit(_)) => {}
            Err(error) => panic!("seed {seed}: {error}"),
        }
    }
}
