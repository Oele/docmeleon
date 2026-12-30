//! What pictures become.

mod made;

use docmeleon_core::{Budget, Error, How, Length, Limit, Limits, What};
use docmeleon_pictures::{Form, Kind, convert, convert_within};
use made::*;

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const BLACK: [u8; 3] = [0; 3];
const WHITE: [u8; 3] = [255; 3];
/// Of a raster operation: the source as it is, with what is there (and), and over it (or).
const COPY: u32 = 0x00cc_0020;
const AND: u32 = 0x0088_00c6;
const PAINT: u32 = 0x00ee_0086;

fn full([r, g, b]: [u8; 3]) -> [u8; 4] {
    [r, g, b, 255]
}

fn points(width: i64, height: i64) -> Option<(Length, Length)> {
    Some((Length::from_smallest(width * 12700), Length::from_smallest(height * 12700)))
}

/// Losses, in short.
fn lost(kind: Kind, data: &[u8]) -> Vec<(What, How, u32)> {
    let (_, losses) = convert(kind, data, &Limits::default()).unwrap();
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

#[test]
fn quickdraw_draws_with_a_pen_below_and_right_of_its_place() {
    let file = pict1(
        [10, 20, 110, 220],
        &[
            code(0x30, &big(&[20, 30, 60, 130])),
            code(0x31, &big(&[70, 30, 90, 130])),
            code(0x20, &big(&[15, 25, 15, 75])),
        ],
    );
    let svg = svg(Kind::Pict, &file);
    assert!(svg.contains("width=\"200pt\" height=\"100pt\" viewBox=\"20 10 200 100\""), "{svg}");
    // The frame lies inside its place, the filled one is as large as it says.
    assert!(svg.contains("stroke-width=\"1\" d=\"M30.5 20.5L129.5 20.5 129.5 59.5 30.5 59.5Z\""), "{svg}");
    assert!(svg.contains("d=\"M30 70L130 70 130 90 30 90Z\""), "{svg}");
    // A line from a dot to a dot, each as large as the pen.
    assert!(svg.contains("M25 15L76 15 76 16 25 16Z"), "{svg}");
    assert_eq!(made(Kind::Pict, &file).size, points(200, 100));
    // A file has 512 bytes before it.
    assert_eq!(made(Kind::Pict, &[vec![0; 512], file.clone()].concat()), made(Kind::Pict, &file));
}

#[test]
fn quickdraw_text_stays_text() {
    let text = |at: [i32; 2], text: &[u8]| [big(&at), vec![text.len() as u8], text.to_vec()].concat();
    let file = pict2(
        [0, 0, 50, 100],
        &[
            wide(0x2c, &[big(&[9]), vec![0, 20, 6], b"Pal<at".to_vec()].concat()),
            wide(0x03, &big(&[20])),
            wide(0x04, &[1]),
            wide(0x0d, &big(&[14])),
            wide(0x28, &text([20, 10], b"Caf\x8e & co")),
        ],
    );
    let svg = svg(Kind::Pict, &file);
    for part in ["Café &amp; co</text>", "Pal&lt;at", "x=\"10\" y=\"20\"", "font-size=\"14\"", "bold"] {
        assert!(svg.contains(part), "{part} in {svg}");
    }
}

#[test]
fn a_picture_that_is_one_bitmap_is_a_png() {
    let rows = [0xf000, 0x8000, 0x9000];
    let file = pict1([0, 0, 3, 4], &[code(0x90, &bits(4, &rows, [0, 0, 3, 4], 0))]);
    let made = made(Kind::Pict, &file);
    assert_eq!((made.form, made.size), (Form::Png, points(4, 3)));
    let [ink, paper] = [BLACK, WHITE].map(full);
    assert_eq!(dots(&made.data), [[ink; 4], [ink, paper, paper, paper], [ink, paper, paper, ink]]);
}

#[test]
fn bands_of_a_bitmap_are_put_together() {
    let band = |top: i32, rows: &[u16]| code(0x90, &bits(8, rows, [top, 0, top + rows.len() as i32, 8], 0));
    let file = pict1([0, 0, 5, 8], &[band(0, &[0xff00, 0]), band(2, &[0x0f00, 0xf000, 0xff00])]);
    let made = made(Kind::Pict, &file);
    assert_eq!(made.form, Form::Png);
    let dots = dots(&made.data);
    assert_eq!((dots.len(), dots[0].len()), (5, 8));
    assert_eq!([dots[2][0], dots[2][7], dots[3][0], dots[3][7]], [WHITE, BLACK, BLACK, WHITE].map(full));
}

#[test]
fn a_photograph_stays_what_it_is() {
    // Only its beginning counts: how large it is.
    let jpeg = [
        &[0xff, 0xd8, 0xff, 0xc0, 0, 17, 8, 0, 30, 0, 40, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1][..],
        &[0xff, 0xda, 0, 2, 1, 2, 3, 0xff, 0xd9],
    ]
    .concat();
    let mut image = 86_u32.to_be_bytes().to_vec();
    image.extend(b"jpeg");
    image.extend([0; 24]);
    image.extend(big(&[40, 30]));
    image.resize(86, 0);
    let identity = [0x10000_u32, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];
    let mut data = vec![0, 0];
    data.extend(identity.iter().flat_map(|n| n.to_be_bytes()));
    // No matte; how it is put down, its place, how exact, and no mask.
    data.extend([0; 12]);
    data.extend(big(&[0, 0, 0, 30, 40]));
    data.extend([0; 8]);
    data.extend(&image);
    data.extend(&jpeg);
    let code = wide(0x8200, &[&(data.len() as u32).to_be_bytes()[..], &data].concat());
    let made = made(Kind::Pict, &pict2([0, 0, 30, 40], &[code]));
    assert_eq!((made.form, made.size), (Form::Jpeg, points(40, 30)));
    assert_eq!(made.data, jpeg);
}

#[test]
fn metafile_shapes_and_text() {
    let font = [little(&[-20, 0, 0, 0, 700]), vec![1, 0, 0, 0, 0, 0, 0, 0], b"Arial\0".to_vec()].concat();
    let file = wmf(&[
        window(400, 200),
        record(0x2fa, &[0, 4, 0, 0x00ff, 0]),
        record(0x2fc, &[0, 0x0000, 0x00ff, 0]),
        record(0x12d, &[0]),
        record(0x12d, &[1]),
        record(0x41b, &[100, 200, 10, 20]),
        record(0x324, &[3, 0, 0, 50, 0, 50, 50]),
        record_of(0x2fb, &font),
        record(0x12d, &[2]),
        record(0x209, &[0xff00, 0]),
        record_of(0x521, &[little(&[5]), b"R&D 1\0".to_vec(), little(&[150, 30])].concat()),
    ]);
    // Its size is told only by the header of a file.
    assert_eq!(made(Kind::Wmf, &file).size, None);
    let file = placed([0, 0, 400, 200], 100, file);
    assert_eq!(made(Kind::Wmf, &file).size, points(288, 144));
    let svg = svg(Kind::Wmf, &file);
    for part in [
        "width=\"288pt\" height=\"144pt\" viewBox=\"0 0 400 200\"",
        "stroke=\"#ff0000\"",
        "stroke-width=\"4\"",
        "fill=\"#0000ff\"",
        "R&amp;D 1</text>",
        "font-size=\"20\"",
        "fill=\"#00ff00\"",
        "Arial",
        "italic",
    ] {
        assert!(svg.contains(part), "{part} in {svg}");
    }
}

#[test]
fn a_mask_and_a_picture_become_one_with_holes() {
    let to = [0, 0, 2, 2];
    let mask = stretch(AND, to, &[&[BLACK, WHITE], &[WHITE, BLACK]]);
    let paint = stretch(PAINT, to, &[&[RED, BLACK], &[BLACK, BLUE]]);
    let made = made(Kind::Wmf, &wmf(&[window(2, 2), mask, paint]));
    assert_eq!(made.form, Form::Png);
    let dots = dots(&made.data);
    assert_eq!([dots[0][0], dots[1][1]], [RED, BLUE].map(full));
    assert_eq!([dots[0][1][3], dots[1][0][3]], [0, 0]);
}

#[test]
fn a_metafile_with_only_a_bitmap_is_a_png() {
    let rows: [&[[u8; 3]]; 2] = [&[RED, BLUE, WHITE], &[BLACK, BLACK, RED]];
    let made = made(Kind::Wmf, &wmf(&[window(300, 200), stretch(COPY, [0, 0, 300, 200], &rows)]));
    assert_eq!(made.form, Form::Png);
    assert_eq!(dots(&made.data), rows.map(|row| row.iter().copied().map(full).collect::<Vec<_>>()));
}

#[test]
fn a_bitmap_of_windows_is_a_png() {
    let rows: [&[[u8; 3]]; 2] = [&[RED, BLUE, WHITE], &[BLACK, BLACK, RED]];
    let mut file = dib(&rows);
    let png = made(Kind::Dib, &file);
    assert_eq!(png.form, Form::Png);
    assert_eq!(dots(&png.data), rows.map(|row| row.iter().copied().map(full).collect::<Vec<_>>()));
    // It does not say how large it is: so many dots of a screen.
    assert_eq!(png.size, Some((Length::from_smallest(3 * 9525), Length::from_smallest(2 * 9525))));
    // As a file of its own.
    let head = [&b"BM"[..], &[0; 8], &54_u32.to_le_bytes()].concat();
    assert_eq!(made(Kind::Dib, &[head, file.clone()].concat()), png);
    // A hundred dots to a centimetre, across only.
    file[24..28].copy_from_slice(&10_000_u32.to_le_bytes());
    let (width, height) = made(Kind::Dib, &file).size.unwrap();
    assert_eq!((width, height), (Length::from_smallest(3 * 3600), Length::from_smallest(2 * 9525)));
    // The last row is not all there.
    assert_eq!(lost(Kind::Dib, &file[..file.len() - 4]), [(What::Damage, How::Dropped, 1)]);
}

#[test]
fn many_pictures_share_a_budget() {
    let file = dib(&[&[RED, BLUE, WHITE], &[BLACK, BLACK, RED]]);
    let limits = Limits { memory: 2000, work: 1000, depth: 10 };
    let mut budget = Budget::new(&limits);
    let all = std::iter::from_fn(|| convert_within(Kind::Dib, &file, &mut budget).ok());
    let count = all.take(1000).count();
    // What one needs on the way is free for the next, and what comes out is not.
    let len = made(Kind::Dib, &file).data.len();
    assert!(count > 3 && count <= 2000 / len, "{count} of {len} bytes");
}

#[test]
fn wordperfects_first_graphics() {
    let file = wpg(
        1,
        &[
            one(15, &[&[1, 0][..], &little(&[2400, 1200])].concat()),
            one(14, &[little(&[4, 1]), vec![200, 100, 50]].concat()),
            one(1, &[1, 4]),
            one(2, &[&[1, 0][..], &little(&[24])].concat()),
            one(7, &little(&[0, 0, 600, 300])),
            one(13, &[&little(&[100, 200])[..], &[0; 10], &little(&[0x1950]), &[0, 0, 0, 0, 0, 0]].concat()),
            one(12, &[little(&[4, 1200, 600]), b"t\x82xt".to_vec()].concat()),
            one(16, &[]),
        ],
    );
    let svg = svg(Kind::Wpg, &file);
    // Y goes up: what is at 0 is at the bottom.
    for part in [
        "width=\"144pt\" height=\"72pt\" viewBox=\"0 0 2400 1200\"",
        "#c86432",
        "stroke-width=\"24\"",
        "M0 1200",
        "x=\"1200\" y=\"600\"",
        "téxt</text>",
        "Times",
    ] {
        assert!(svg.contains(part), "{part} in {svg}");
    }
}

#[test]
fn packed_rows_of_wordperfects_first_graphics() {
    // A row as it is, the same twice more, eight times the same byte, and one of 255.
    let packed = [&[2, 0x1b, 0x1b, 0, 2, 0x82, 0xe4][..], &[0x80, 2]].concat();
    let bitmap = |width: i32| [little(&[width, 5, 2, 75, 75]), packed.clone()].concat();
    let file =
        wpg(1, &[one(15, &[&[1, 0][..], &little(&[128, 80])].concat()), one(11, &bitmap(8)), one(16, &[])]);
    let made = made(Kind::Wpg, &file);
    assert_eq!(made.form, Form::Png);
    let dots = dots(&made.data);
    assert_eq!((dots.len(), dots[0].len()), (5, 8));
    assert_eq!(dots[0], dots[2]);
    let mut turned = dots[0].clone();
    turned.reverse();
    assert_eq!(dots[3], turned);
    assert_eq!(dots[4], [dots[0][3]; 8]);
}

#[test]
fn wordperfects_second_graphics() {
    const FILLED: i32 = 0x2000 | 0x4000;
    let group = [two(21, &[], &little(&[0x8000, 2, 0, 0, 100, 100]))];
    let moved = [little(&[0x000a]), fixed(2.0), fixed(-1.0), little(&[0, 100, 0, 0, 500, 0])].concat();
    let file = wpg(
        2,
        &[
            start(2400, 1200),
            two(49, &[], &[0, 10, 20, 30, 0]),
            two(24, &[], &little(&[FILLED, 0, 0, 1200, 600, 0, 0])),
            two(43, &[], &little(&[12, 12])),
            two(32, &group, &moved),
            two(2, &[], &[]),
        ],
    );
    let svg = svg(Kind::Wpg, &file);
    for part in ["viewBox=\"0 0 2400 1200\"", "fill=\"#0a141e\"", "M0 1200", "M100 700L300 800"] {
        assert!(svg.contains(part), "{part} in {svg}");
    }
}

#[test]
fn a_bitmap_of_wordperfects_second_graphics() {
    let colors = two(12, &[], &[&little(&[0, 2])[..], &[255, 0, 0, 0, 0, 0, 255, 0]].concat());
    // Packed: a byte of a row, the same as the row before, that one changed by what follows, and two rows of nothing.
    let packed = [0x00, 0b1100_0000, 0xfe, 0, 0x7e, 0x00, 0b0100_0000, 0x7f, 1];
    let data = two(14, &[], &[&little(&[2, 5])[..], &[1, 1], &packed].concat());
    let picture = |from: [i32; 2], to: [i32; 2]| {
        let place = little(&[0, from[0], from[1], to[0], to[1], 72, 72]);
        wpg(2, &[start(200, 500), two(27, &[colors.clone(), data.clone()], &place), two(2, &[], &[])])
    };
    let [a, b] = [RED, BLUE].map(full);
    let rows = [[b, b], [b, b], [b, a], [a, a], [a, a]];
    let png = made(Kind::Wpg, &picture([0, 0], [200, 500]));
    assert_eq!((png.form, png.size), (Form::Png, points(12, 30)));
    assert_eq!(dots(&png.data), rows);
    // Its first row is at its second corner.
    let mut turned = rows;
    turned.reverse();
    assert_eq!(dots(&made(Kind::Wpg, &picture([0, 500], [200, 0])).data), turned);
}

#[test]
fn text_of_wordperfects_second_graphics() {
    let size = [&[0xd4, 0x1b, 14, 0, 0, 0, 0][..], &little(&[600, 600]), &[14, 0, 0xd4]].concat();
    let text = [&size[..], b"one\x80", &[0xf2, 12, 0xf2], b"two", &[0xf3, 12, 0xf3]].concat();
    let place = [little(&[0, 0, 100, 200]), vec![1, 3], fixed(0.0)].concat();
    let file = wpg(2, &[start(2400, 1200), two(28, &[two(15, &[], &text)], &place), two(2, &[], &[])]);
    let svg = svg(Kind::Wpg, &file);
    for part in ["x=\"100\" y=\"1000\"", "middle", "one ", "bold", "two", "font-size=\"200\""] {
        assert!(svg.contains(part), "{part} in {svg}");
    }
}

#[test]
fn what_is_not_understood_is_told() {
    // Lines that turn what is below them round, over something: a program for SVG may not know that.
    let file = wmf(&[
        window(100, 100),
        record(0x2fc, &[0, 0x00ff, 0, 0]),
        record(0x12d, &[0]),
        record(0x41b, &[90, 90, 10, 10]),
        record(0x104, &[6]),
        record(0x41b, &[50, 50, 20, 20]),
    ]);
    assert!(!lost(Kind::Wmf, &file).is_empty());
    // A picture that breaks off is shown as far as it goes.
    let file = pict1([0, 0, 100, 200], &[code(0x31, &big(&[20, 30, 60, 130])), code(0x31, &[0])]);
    assert_eq!(lost(Kind::Pict, &file[..file.len() - 1])[0].0, What::Damage);
    let (made, _) = convert(Kind::Pict, &file[..file.len() - 1], &Limits::default()).unwrap();
    assert!(String::from_utf8(made.data).unwrap().contains("M30 20L130 20 130 60 30 60Z"));
}

#[test]
fn what_is_no_picture() {
    let limits = Limits::default();
    let error = |kind: Kind, data: &[u8]| convert(kind, data, &limits).unwrap_err();
    for kind in [Kind::Dib, Kind::Pict, Kind::Wmf, Kind::Wpg, Kind::Gem, Kind::GemImage] {
        assert_eq!(error(kind, b""), Error::NotThisFormat);
        assert_eq!(error(kind, &[0x20; 600]), Error::NotThisFormat);
    }
    let mut file = wpg(2, &[start(10, 10)]);
    file[10] = 3;
    assert_eq!(error(Kind::Wpg, &file), Error::UnsupportedVersion);
    file[12] = 1;
    assert_eq!(error(Kind::Wpg, &file), Error::Protected);
}

#[test]
fn a_small_file_cannot_ask_for_much() {
    // Sixty thousand by sixty thousand dots, in a few bytes.
    let data = two(14, &[], &[&little(&[60000, 60000])[..], &[8, 1, 0x7f, 1]].concat());
    let bitmap = two(27, &[data], &little(&[0, 0, 0, 200, 500, 72, 72]));
    let file = wpg(2, &[start(200, 500), bitmap, two(2, &[], &[])]);
    assert_eq!(convert(Kind::Wpg, &file, &Limits::default()).unwrap_err(), Error::Limit(Limit::Memory));
    // Groups in groups.
    let mut group = two(32, &[], &little(&[0]));
    for _ in 0..300 {
        group = [&[4, 32, 1, 2, 0, 0][..], &group].concat();
    }
    let file = wpg(2, &[start(200, 500), group]);
    assert_eq!(convert(Kind::Wpg, &file, &Limits::default()).unwrap_err(), Error::Limit(Limit::Depth));
}

#[test]
fn a_picture_for_more_dots_to_an_inch_has_a_frame_of_its_own() {
    // An inch wide and high, drawn for 300 dots to an inch.
    let mut file = pict2([0, 0, 72, 72], &[wide(0x31, &big(&[0, 0, 150, 300]))]);
    file[16..40].copy_from_slice(&big(&[-2, 0, 300, 0, 300, 0, 0, 0, 300, 300, 0, 0]));
    let svg = svg(Kind::Pict, &file);
    assert!(svg.contains("width=\"72pt\" height=\"72pt\" viewBox=\"0 0 300 300\""), "{svg}");
}

/// The colours of a picture of the Amiga.
fn colors(colors: &[[u8; 3]]) -> Vec<u8> {
    chunk(b"CMAP", &colors.concat())
}

fn amiga(data: &[u8]) -> Vec<Vec<[u8; 4]>> {
    let made = made(Kind::Ilbm, data);
    assert_eq!(made.form, Form::Png);
    dots(&made.data)
}

#[test]
fn pictures_of_the_amiga() {
    const CLEAR: [u8; 4] = [0; 4];
    let map = colors(&[[0; 3], [0xf0; 3], [0xf0, 0, 0], [0, 0, 0x50]]);
    // Two rows of three dots, first the lower bits of each.
    let body = [0b0100_0000, 0, 0b0010_0000, 0, 0b1110_0000, 0, 0b1000_0000, 0];
    let file = ilbm([3, 2], [2, 0, 0], std::slice::from_ref(&map), &body);
    let all = [[full(BLACK), full(WHITE), full(RED)], [[0, 0, 0x55, 255], full(WHITE), full(WHITE)]];
    assert_eq!(amiga(&file), all);
    // Dots of 640 on 8 inches, and higher than wide.
    let (width, height) = made(Kind::Ilbm, &file).size.unwrap();
    assert!((Length::points(2)..Length::points(3)).contains(&width));
    assert!((Length::points(3)..Length::points(4)).contains(&height));
    // Packed: two bytes as they are, one byte twice, nothing, and four as they are.
    let packed = [1, 0b0100_0000, 0, 0xff, 0b0010_0000, 0x80, 3, 0b1110_0000, 0, 0b1000_0000, 0];
    assert_eq!(amiga(&ilbm([3, 2], [2, 0, 1], std::slice::from_ref(&map), &packed)), all);
    // Holes where the number is 1, and holes that a bitmap has.
    let holes = amiga(&ilbm([3, 2], [2, 2, 0], std::slice::from_ref(&map), &body));
    assert_eq!(holes[0], [full(BLACK), CLEAR, full(RED)]);
    let body = [0b0100_0000, 0, 0b0010_0000, 0, 0b0110_0000, 0];
    let holes = amiga(&ilbm([3, 1], [2, 1, 0], &[map], &body));
    assert_eq!(holes[0], [CLEAR, full(WHITE), full(RED)]);
}

#[test]
fn colors_of_the_amiga() {
    let mode = |mode: u32| chunk(b"CAMG", &mode.to_be_bytes());
    let row = |numbers: &[u32], planes: u32| -> Vec<u8> {
        let plane = |plane: u32| {
            let bits = numbers.iter().enumerate();
            let bits =
                bits.fold(0_u16, |bits, (x, number)| bits | ((number >> plane & 1) as u16) << (15 - x));
            bits.to_be_bytes()
        };
        (0..planes).flat_map(plane).collect()
    };
    let map = colors(&[[0x20; 3], [0x80, 0x40, 0xff]]);
    // Those from 32 on are half as light.
    let half = ilbm([3, 1], [6, 0, 0], &[map.clone(), mode(0x80)], &row(&[1, 33, 2], 6));
    assert_eq!(amiga(&half)[0], [[0x80, 0x40, 0xff, 255], [0x40, 0x20, 0x7f, 255], full(BLACK)]);
    // A dot changes blue, red or green of the one before it.
    let numbers = [0x1f, 1, 0x2a, 0x30];
    let held =
        [[0x20, 0x20, 0xff, 255], [0x80, 0x40, 0xff, 255], [0xaa, 0x40, 0xff, 255], [0xaa, 0, 0xff, 255]];
    for more in [vec![map.clone(), mode(0x804)], vec![map.clone()]] {
        assert_eq!(amiga(&ilbm([4, 1], [6, 0, 0], &more, &row(&numbers, 6)))[0], held);
    }
    let numbers = [0x7f, 1, 0x80];
    let held = [[0x20, 0x20, 0xfc, 255], [0x80, 0x40, 0xff, 255], [0, 0x40, 0xff, 255]];
    assert_eq!(amiga(&ilbm([3, 1], [8, 0, 0], &[map, mode(0x800)], &row(&numbers, 8)))[0], held);
    // Dots that are colours themselves, and grays if there are no colours.
    let deep = ilbm([2, 1], [24, 0, 0], &[], &row(&[0x03_0201, 0xff_0000], 24));
    assert_eq!(amiga(&deep)[0], [[1, 2, 3, 255], full(BLUE)]);
    assert_eq!(amiga(&ilbm([2, 1], [1, 0, 0], &[], &[0x40, 0]))[0], [full(BLACK), full(WHITE)]);
}

#[test]
fn broken_pictures_of_the_amiga() {
    let file = ilbm([3, 2], [1, 0, 0], &[], &[0xe0, 0]);
    assert_eq!(lost(Kind::Ilbm, &file), [(What::Damage, How::Dropped, 1)]);
    let (made, _) = convert(Kind::Ilbm, &file, &Limits::default()).unwrap();
    assert_eq!(dots(&made.data), [[full(WHITE); 3], [full(BLACK); 3]]);
    let huge = ilbm([0xffff, 0xffff], [24, 1, 1], &[], &[]);
    let limits = Limits { memory: 1 << 24, ..Limits::default() };
    assert_eq!(convert(Kind::Ilbm, &huge, &limits).err(), Some(Error::Limit(Limit::Memory)));
    for bad in [
        &b""[..],
        b"FORM\0\0\0\x04ILBM",
        &ilbm([0, 1], [1, 0, 0], &[], &[]),
        &ilbm([1, 1], [9, 0, 0], &[], &[]),
    ] {
        assert_eq!(convert(Kind::Ilbm, bad, &Limits::default()).err(), Some(Error::NotThisFormat));
    }
}
