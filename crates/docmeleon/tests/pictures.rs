//! Pictures of old kinds in a document.

#![cfg(feature = "pictures")]

use docmeleon::core::{Length, Limits, Unit};
use docmeleon::text::*;
use docmeleon::{Format, convert_pictures};

/// QuickDraw's: a black square in a frame of 40 by 20 points.
fn pict() -> Picture {
    let data = [0, 23, 0, 0, 0, 0, 0, 20, 0, 40, 0x11, 1, 0x31, 0, 2, 0, 2, 0, 9, 0, 9, 0xff, 0];
    Picture { kind: PictureKind::Pict, data: data.as_slice().into() }
}

/// Of Windows: two dots beside each other.
fn dib() -> Picture {
    let head = [40, 2, 1, 1 | 24 << 16, 0, 0, 0, 0, 0, 0].map(u32::to_le_bytes).concat();
    let data = [&head[..], &[0, 0, 255, 255, 0, 0, 0, 0]].concat();
    Picture { kind: PictureKind::Dib, data: data.into() }
}

fn placed(picture: u32, width: Option<i64>, height: Option<i64>) -> Inline {
    let [width, height] = [width, height].map(|side| side.map(Length::points));
    let placed = PlacedPicture { width, height, ..PlacedPicture::new(PictureId(picture)) };
    Inline::new(InlineKind::Picture(placed))
}

fn document(pictures: Vec<Picture>, inlines: Vec<Inline>) -> Document {
    let field = Field { kind: FieldKind::Link("a".into()), result: inlines };
    let p = Paragraph { inlines: vec![Inline::new(InlineKind::Field(field))], ..Paragraph::default() };
    let cell = Cell { blocks: vec![Block::Paragraph(p)], ..Cell::default() };
    let table = Table { rows: vec![Row { cells: vec![cell], ..Row::default() }] };
    let headers = Bands { other: Some(vec![Block::Table(table)]), ..Bands::default() };
    Document { sections: vec![Section { headers, ..Section::default() }], pictures, ..Document::default() }
}

fn kinds(document: &Document) -> Vec<PictureKind> {
    document.pictures.iter().map(|picture| picture.kind).collect()
}

/// How wide and high pictures are where they stand.
fn sizes(document: &Document) -> Vec<[Option<i64>; 2]> {
    let Some([Block::Table(table)]) = document.sections[0].headers.other.as_deref() else { panic!() };
    let [Block::Paragraph(p)] = &table.rows[0].cells[0].blocks[..] else { panic!() };
    let InlineKind::Field(field) = &p.inlines[0].kind else { panic!() };
    let size = |inline: &Inline| match &inline.kind {
        InlineKind::Picture(placed) => {
            [placed.width, placed.height].map(|side| side.map(|side| side.in_units(Unit::POINT)))
        }
        _ => panic!(),
    };
    field.result.iter().map(size).collect()
}

#[test]
fn what_is_not_shown_becomes_another_kind() {
    use PictureKind::*;
    let other = Picture { kind: Wpg, data: b"no picture".as_slice().into() };
    let inlines = || {
        vec![
            placed(0, None, None),
            placed(0, Some(20), None),
            placed(0, None, Some(30)),
            placed(0, Some(7), Some(7)),
            placed(2, None, None),
            placed(9, None, None),
        ]
    };
    let old = document(vec![pict(), dib(), other], inlines());
    let converted = |shown: &[PictureKind]| {
        let mut document = old.clone();
        let losses = convert_pictures(&mut document, shown, &Limits::default()).unwrap();
        assert!(losses.is_empty(), "{losses:?}");
        document
    };

    let new = converted(&[Png, Svg]);
    // The last one cannot be read, and stays what it is.
    assert_eq!(kinds(&new), [Svg, Png, Wpg]);
    assert!(new.pictures[0].data.starts_with(b"<svg "));
    assert_eq!(new.pictures[2], old.pictures[2]);
    // It is as large as the old one was.
    let both = |width, height| [Some(width), Some(height)];
    let expected = [both(40, 20), both(20, 10), both(60, 30), both(7, 7), [None; 2], [None; 2]];
    assert_eq!(sizes(&new), expected);

    // What only an SVG can say stays where that is not shown, and what is shown is not touched.
    assert_eq!(kinds(&converted(&[Png])), [Pict, Png, Wpg]);
    assert_eq!(converted(&[Dib, Png]), old);
    assert_eq!(converted(&[]), old);
}

#[test]
fn metafiles_and_bitmaps_of_gem() {
    use PictureKind::*;
    // A line from corner to corner of a page of 1 by 2 inches, and a bitmap of eight dots.
    let words = [-1, 15, 101, 2, 0, 0, 100, 200, 254, 508, 0, 200, 100, 0, 0, 6, 2, 0, 0, 0, 0, 100, 200, -1];
    let gem = Picture { kind: Gem, data: words.map(i16::to_le_bytes).concat().into() };
    let image = [&[1, 8, 1, 1, 254, 254, 8, 1].map(u16::to_be_bytes).concat()[..], &[0x80, 1, 0x55]].concat();
    let image = Picture { kind: GemImage, data: image.into() };
    let old = document(vec![gem, image], vec![placed(0, None, None), placed(1, None, Some(9))]);
    let mut new = old.clone();
    let losses = convert_pictures(&mut new, &[Png, Svg], &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(kinds(&new), [Svg, Png]);
    assert_eq!(sizes(&new), [[Some(72), Some(144)], [Some(72), Some(9)]]);
    let kept = document(vec![old.pictures[0].clone()], vec![]);
    let mut shown = kept.clone();
    convert_pictures(&mut shown, &[Gem], &Limits::default()).unwrap();
    assert_eq!(shown, kept);
}

#[test]
fn one_that_costs_too_much_stays() {
    use PictureKind::*;
    let mut large = dib().data.to_vec();
    large[4..12].copy_from_slice(&[0, 0, 1, 0, 0, 0, 1, 0]);
    let mut all = document(vec![Picture { kind: Dib, data: large.into() }, dib()], vec![]);
    convert_pictures(&mut all, &[Png], &Limits::default()).unwrap();
    assert_eq!(kinds(&all), [Dib, Png]);

    let mut deep = document(vec![dib()], vec![]);
    let old = deep.clone();
    assert!(convert_pictures(&mut deep, &[Png], &Limits { depth: 2, ..Limits::default() }).is_err());
    assert_eq!(deep, old);
}

/// A format shows the kinds that it says, and no others are saved in it.
#[test]
fn shown_pictures_can_be_saved() {
    for &format in Format::ALL {
        let shown = format.shown_pictures();
        assert!(format.can_save() || shown.is_empty(), "{format:?}");
        for picture in [pict(), dib()].iter().filter(|picture| shown.contains(&picture.kind)) {
            let blocks = vec![Block::Paragraph(Paragraph {
                inlines: vec![placed(0, Some(40), Some(20))],
                ..Paragraph::default()
            })];
            let sections = vec![Section { blocks, ..Section::default() }];
            let document = Document { sections, pictures: vec![picture.clone()], ..Document::default() };
            let saved = docmeleon::save(&document, format, &Limits::default()).unwrap();
            let again = docmeleon::open_as(&saved.data, format, &Limits::default()).unwrap();
            assert_eq!(kinds(&again.document), [picture.kind], "{format:?}");
        }
    }
}
