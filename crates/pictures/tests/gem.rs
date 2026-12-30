//! What the metafiles and bitmaps of GEM become.

mod made;

use docmeleon_core::{Error, How, Length, Limit, Limits, What};
use docmeleon_pictures::{Form, Kind, convert};
use made::*;

const PAPER: [u8; 4] = [255; 4];
const INK: [u8; 4] = [0, 0, 0, 255];

/// A page of 4 by 2 inches with a unit for each 100th of an inch, all of which is drawn on.
fn page(records: &[Vec<u8>]) -> Vec<u8> {
    gem([0; 4], [1016, 508], [0, 200, 400, 0], records)
}

fn drawn(records: &[Vec<u8>]) -> String {
    svg(Kind::Gem, &page(records))
}

/// How often something is lost.
fn lost(kind: Kind, file: &[u8]) -> Vec<(What, How, u32)> {
    let (_, losses) = convert(kind, file, &Limits::default()).unwrap();
    losses.iter().map(|loss| (loss.what, loss.how, loss.count)).collect()
}

fn has(svg: &str, parts: &[&str]) {
    for part in parts {
        assert!(svg.contains(part), "{part} in {svg}");
    }
}

/// How areas are filled: nothing, all, a pattern or lines, with which of them, and in what colour.
fn fill(inside: i32, style: i32, pen: i32) -> Vec<u8> {
    [call(23, 0, &[], &[inside]), call(24, 0, &[], &[style]), call(25, 0, &[], &[pen])].concat()
}

/// A way to draw: 1 with the white, 2 without.
fn mode(mode: i32) -> Vec<u8> {
    call(32, 0, &[], &[mode])
}

/// Whether areas have a line round them.
fn edge(numbers: &[i32]) -> Vec<u8> {
    call(104, 0, &[], numbers)
}

const BAR: [[i32; 2]; 2] = [[10, 20], [110, 70]];

#[test]
fn lines_and_areas() {
    let svg = drawn(&[
        call(16, 0, &[[4, 0]], &[]),
        call(17, 0, &[], &[2]),
        call(108, 0, &[], &[2, 2]),
        call(6, 0, &[[10, 20], [110, 20], [110, 70]], &[]),
        fill(1, 0, 4),
        edge(&[0]),
        call(9, 0, &[[0, 0], [50, 0], [0, 50]], &[]),
        edge(&[1]),
        call(11, 1, &BAR, &[]),
        edge(&[1, 1]),
        call(114, 0, &BAR, &[]),
        call(11, 5, &[[100, 100], [50, 20]], &[]),
    ]);
    has(
        &svg,
        &[
            "width=\"288pt\" height=\"144pt\" viewBox=\"0 0 400 200\"",
            "stroke=\"#ff0000\" stroke-width=\"4\" stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"M10 20L110 20 110 70\"",
            "fill=\"#0000ff\" fill-rule=\"evenodd\" d=\"M0 0L50 0 0 50Z\"",
            // The thinnest line, in the same colour.
            "stroke=\"#0000ff\" stroke-width=\"0.694\" d=\"M10 20L110 20 110 70 10 70Z\"",
            "fill=\"#0000ff\" fill-rule=\"evenodd\" d=\"M10 20L110 20 110 70 10 70Z\"/>",
            "stroke-width=\"4\" stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"M100 80C127.614 80 150",
        ],
    );
}

#[test]
fn the_frame_is_what_is_drawn_on() {
    let line = [call(6, 0, &[[-40, -20], [0, 0]], &[])];
    let window = [-200, 100, 200, -100];
    // A part of the page, which is as large as that part.
    let part = svg(Kind::Gem, &gem([-50, -50, 50, 50], [1016, 508], window, &line));
    has(&part, &["width=\"72pt\" height=\"72pt\" viewBox=\"0 0 100 100\"", "d=\"M10 30L50 50\""]);
    // Y goes up if the first corner of the window is below the second.
    let up = svg(Kind::Gem, &gem([-50, -50, 50, 50], [1016, 508], [-200, -100, 200, 100], &line));
    has(&up, &["d=\"M10 70L50 50\""]);
    // A window whose units are not square.
    let stretched = svg(Kind::Gem, &gem([0; 4], [1016, 1016], [0, 100, 400, 0], &line));
    has(&stretched, &["width=\"288pt\" height=\"288pt\" viewBox=\"0 0 400 400\"", "d=\"M-40 -80L0 0\""]);
    // What says to end in the middle and does not.
    let line = [call(6, 0, &[[-40, -20], [90, 40]], &[])];
    let wrong = svg(Kind::Gem, &gem([-100, -50, -3, -2], [1016, 508], window, &line));
    has(&wrong, &["viewBox=\"0 0 190.", "d=\"M60 30L190 90\""]);
    // Nothing is said of a size, and then what is drawn is what there is.
    let made = made(Kind::Gem, &gem([0; 4], [0; 2], [0; 4], &line));
    assert_eq!(made.size, None);
}

#[test]
fn curves_and_jumps() {
    let points = [[0, 0], [0, 40], [40, 40], [40, 0], [60, 0], [100, 100], [120, 100], [120, 120]];
    let flags = marks(&[1, 0, 0, 0, 0, 2, 0, 0]);
    let svg = drawn(&[
        call(11, 13, &[[0, 0]], &[]),
        call(6, 13, &points, &flags),
        fill(1, 1, 1),
        edge(&[0]),
        call(9, 13, &points, &flags),
    ]);
    has(
        &svg,
        &[
            "d=\"M0 0C0 40 40 40 40 0L60 0M100 100L120 100 120 120\"",
            "d=\"M0 0C0 40 40 40 40 0L60 0ZM100 100L120 100 120 120Z\"",
        ],
    );
    // A curve that is cut off is lines, and a line back to its beginning is closed.
    let svg =
        drawn(&[call(6, 13, &points[..3], &marks(&[1])), call(6, 0, &[[0, 0], [9, 0], [9, 9], [0, 0]], &[])]);
    has(&svg, &["d=\"M0 0L0 40 40 40\"", "d=\"M0 0L9 0 9 9 0 0Z\""]);
}

#[test]
fn parts_of_ovals_go_against_the_clock() {
    let svg = drawn(&[
        // From three o'clock to twelve.
        call(11, 2, &[[100, 100], [0, 0], [0, 0], [50, 0]], &[0, 900]),
        call(11, 6, &[[100, 100], [50, 25]], &[900, 0]),
        fill(1, 1, 1),
        call(11, 7, &[[100, 100], [50, 25]], &[1800, 2700]),
        call(11, 4, &[[100, 100], [0, 0], [20, 0]], &[]),
    ]);
    has(
        &svg,
        &[
            "d=\"M150 100C150 72.386 127.614 50 100 50\"",
            "d=\"M100 75C72.386 75 50 86.193 50 100 50 113.807 72.386 125 100 125 127.614 125 150 113.807 150 100\"",
            "d=\"M100 100L50 100C50 113.807 72.386 125 100 125Z\"",
            "M100 80C111.046 80 120",
        ],
    );
}

#[test]
fn patterns_have_white_or_not() {
    let svg = drawn(&[
        mode(1),
        edge(&[0]),
        fill(3, 5, 1),
        call(11, 1, &BAR, &[]),
        mode(2),
        call(11, 1, &BAR, &[]),
        // Nothing within, first white and then not even that.
        fill(0, 1, 1),
        call(11, 1, &BAR, &[]),
        mode(1),
        call(11, 1, &BAR, &[]),
        // The white alone is drawn, in the colour that is chosen.
        mode(4),
        call(11, 1, &BAR, &[]),
    ]);
    let line = "<path d=\"M0 0L8 0 8 1 0 1Z\"/></pattern>";
    has(
        &svg,
        &[
            &format!("height=\"8\"><path fill=\"#ffffff\" d=\"M0 0L8 0 8 8 0 8Z\"/>{line}"),
            &format!("height=\"8\">{line}"),
        ],
    );
    let bars: Vec<&str> = svg.matches("d=\"M10 20").collect();
    assert_eq!(bars.len(), 4);
    assert!(svg.contains("<path fill=\"#ffffff\" fill-rule"), "{svg}");
    assert!(svg.contains("<path fill-rule=\"evenodd\" d=\"M10 20"), "{svg}");
}

#[test]
fn a_program_tells_its_own_patterns_lines_and_colours() {
    let mut own = [0; 16];
    own[0] = 0xf000;
    let svg = drawn(&[
        mode(2),
        edge(&[0]),
        call(14, 0, &[], &[5, 1000, 500, 0]),
        call(112, 0, &[], &own),
        fill(4, 0, 5),
        call(11, 1, &BAR, &[]),
        // Grey that is told in thousandths in place of dots.
        fill(2, 4, 1),
        call(133, 0, &[], &[200]),
        call(11, 1, &BAR, &[]),
        call(138, 2, &[], &[0, 1000, 0]),
        call(113, 0, &[], &[0xf0f0]),
        call(15, 0, &[], &[7]),
        call(6, 0, &[[0, 0], [9, 9]], &[]),
        call(5, 18500, &[], &[17, 0, 0, 1000, 0]),
        call(15, 0, &[], &[6]),
        call(6, 0, &[[0, 0], [9, 9]], &[]),
    ]);
    has(
        &svg,
        &[
            "width=\"16\" height=\"16\"><path fill=\"#ff7f00\" d=\"M0 0L4 0 4 1 0 1Z\"/>",
            "fill=\"#cccccc\"",
            "stroke=\"#00ff00\" stroke-width=\"1\" stroke-dasharray=\"4 4 4 4\"",
            "stroke=\"#0000ff\" stroke-width=\"1\" stroke-dasharray=\"4 3 2 2 2 3\"",
        ],
    );
}

#[test]
fn text_of_a_metafile() {
    let letters = |text: &[u8]| -> Vec<i32> { text.iter().map(|&byte| byte.into()).collect() };
    let justified = [vec![0, 1], letters(b"wide")].concat();
    let svg = drawn(&[
        mode(2),
        call(21, 0, &[], &[14]),
        call(107, 0, &[], &[18]),
        call(8, 0, &[[10, 50]], &letters(b"Gr\x81\x9ee & <")),
        call(21, 0, &[], &[9]),
        call(106, 0, &[], &[8]),
        call(39, 0, &[], &[1, 5]),
        call(11, 10, &[[200, 50], [90, 0]], &justified),
        call(13, 0, &[], &[900]),
        call(39, 0, &[], &[2, 0]),
        call(22, 0, &[], &[2]),
        call(230, 0, &[], &letters(b"\xffNews Gothic")),
        call(246, 0, &[], &[14, 0x6666]),
        call(8, 0, &[[300, 100]], &letters(b"up")),
    ]);
    has(
        &svg,
        &[
            "<text x=\"10\" y=\"50\" font-family=\"'Dutch 801', serif\" font-size=\"25\" xml:space=\"preserve\">Grüße &amp; &lt;</text>",
            "<text x=\"200\" y=\"72.5\" text-anchor=\"middle\" textLength=\"90\"",
            "'Swiss 721', sans-serif\" font-size=\"25\" font-weight=\"bold\" font-style=\"italic\" text-decoration=\"underline\"",
            "<text x=\"300\" y=\"100\" transform=\"matrix(0 -1 1 0 200 400)\" text-anchor=\"end\" font-family=\"'News Gothic'",
            "font-size=\"20\" text-decoration=\"underline\" fill=\"#ff0000\"",
        ],
    );
}

#[test]
fn marks_arrows_and_clips() {
    let svg = drawn(&[
        call(129, 0, &[[0, 0], [100, 100]], &[1]),
        call(18, 0, &[], &[2]),
        call(19, 0, &[[0, 20]], &[]),
        call(7, 0, &[[50, 50], [90, 50]], &[]),
        call(129, 0, &[[0, 0], [100, 100]], &[0]),
        call(108, 0, &[], &[0, 1]),
        call(6, 0, &[[200, 50], [300, 50], [300, 50]], &[]),
        call(11, 8, &BAR, &[]),
    ]);
    has(
        &svg,
        &[
            "<clipPath id=\"m1\"><path clip-rule=\"evenodd\" d=\"M0 0L100 0 100 100 0 100Z\"/></clipPath>",
            "<g clip-path=\"url(#m1)\">",
            "d=\"M40 50L60 50M50 40L50 60\"",
            "d=\"M80 50L100 50M90 40L90 60\"",
            // The arrow has its point at the end.
            "</g><path d=\"M300 50L291",
            "d=\"M97.5 20C",
        ],
    );
}

#[test]
fn colours_that_go_over_into_each_other() {
    let outline = call(139, 0, &[[0, 0], [100, 0], [100, 100]], &[2, 0]);
    let file = page(&[
        outline.clone(),
        call(140, 0, &[[10, 0], [80, 0]], &[-1, 0, 0]),
        call(141, 0, &[], &[6, 1000, 0, 0, 0, 0, 1000, 0]),
        call(9, 0, &[[0, 0], [400, 0], [400, 400], [0, 400]], &[]),
        call(139, 0, &[], &[]),
    ]);
    // Nothing describes this. It was seen in files.
    assert_eq!(lost(Kind::Gem, &file), [(What::Picture, How::Approximated, 1)]);
    let (made, _) = convert(Kind::Gem, &file, &Limits::default()).unwrap();
    let svg = String::from_utf8(made.data).unwrap();
    has(
        &svg,
        &[
            "x1=\"10\" y1=\"0\" x2=\"90\" y2=\"0\"",
            "fill=\"url(#m1)\" fill-rule=\"evenodd\" d=\"M0 0L100 0 100 100Z\"",
        ],
    );
    // Without colours the outline is where may be drawn.
    let svg = drawn(&[outline, fill(1, 0, 1), call(9, 0, &[[0, 0], [9, 0], [9, 9]], &[])]);
    has(&svg, &["<clipPath id=\"m1\"><path clip-rule=\"evenodd\" d=\"M0 0L100 0 100 100Z\"/>"]);
}

#[test]
fn what_a_metafile_loses() {
    // The marks of programs are no loss. A bitmap in another file is, and so is what nobody knows and what breaks off.
    let file = page(&[
        call(5, 99, &[], &[80]),
        call(6, 0, &[[0, 0], [9, 9]], &[]),
        call(5, 23, &[[0, 0], [9, 9]], &[0, 0, 0, 0, 0, 65]),
        call(200, 0, &[], &[1]),
    ]);
    assert_eq!(lost(Kind::Gem, &file), [(What::Picture, How::Dropped, 2)]);
    // What a program put above a letter is not known. The letter is.
    let file = page(&[call(8, 0, &[[0, 0]], &[84, 0x7e73])]);
    assert_eq!(lost(Kind::Gem, &file), [(What::Picture, How::Approximated, 1)]);
    let (made, _) = convert(Kind::Gem, &file, &Limits::default()).unwrap();
    has(&String::from_utf8(made.data).unwrap(), &["Ts</text>"]);
    let file = page(&[call(6, 0, &[[0, 0], [9, 9]], &[]), call(6, 0, &[[0, 0], [9, 9]], &[])]);
    assert_eq!(lost(Kind::Gem, &file[..file.len() - 4]), [(What::Damage, How::Dropped, 1)]);
    assert_eq!(lost(Kind::Gem, &page(&[call(11, 1, &[[0, 0]], &[])])), [(What::Damage, How::Dropped, 1)]);
}

#[test]
fn rows_of_a_bitmap() {
    let rows = [
        // White, black and bytes as they are.
        &[0x01, 0x81, 0x80, 1, 0xf0][..],
        // The same row twice.
        &[0, 0, 0xff, 2, 0x83],
        // A piece that is there again, and more of it than there is room for.
        &[0, 2, 0xaa, 0x55],
    ]
    .concat();
    let made = made(Kind::GemImage, &img(1, 2, [20, 4], &[], &rows));
    assert_eq!(made.form, Form::Png);
    let side = |dots: i64| Length::from_smallest(dots * 9144);
    assert_eq!(made.size, Some((side(20), side(4))));
    let expected = |bits: u32| (0..20).map(|x| if bits >> (19 - x) & 1 == 1 { INK } else { PAPER }).collect();
    let expected: [Vec<_>; 4] = [0x00fff, 0xfffff, 0xfffff, 0xaa55a].map(expected);
    assert_eq!(dots(&made.data), expected);
    // One that ends early is white from there on.
    let file = img(1, 2, [20, 4], &[], &rows[..5]);
    assert_eq!(lost(Kind::GemImage, &file), [(What::Damage, How::Dropped, 1)]);
}

#[test]
fn planes_of_a_bitmap_make_colours() {
    let row = |planes: &[u8]| planes.iter().flat_map(|&plane| [0x80, 1, plane]).collect::<Vec<_>>();
    let four = row(&[0b0101_1000, 0b0011_1000, 0b0000_1000, 0b0000_1100]);
    let of = |more: &[u8], planes: i32, rows: &[u8]| {
        dots(&made(Kind::GemImage, &img(planes, 1, [6, 1], more, rows)).data).remove(0)
    };
    let known = [PAPER, [255, 0, 0, 255], [0, 255, 0, 255], [255, 255, 0, 255], INK, [127, 127, 127, 255]];
    assert_eq!(of(&[], 4, &four), known);
    // Kinds of grey, where the first plane tells most.
    let greys = of(&[0, 1], 4, &four).iter().map(|dot| dot[0]).collect::<Vec<_>>();
    assert_eq!(greys, [255, 119, 187, 51, 0, 238]);
    // Its own colours, in thousandths.
    let colors = [&b"XIMG\0\0"[..], &big(&[0, 0, 0, 1000, 0, 0, 0, 500, 0, 1000, 1000, 1000])].concat();
    let own = of(&colors, 2, &row(&[0b0101_0000, 0b0011_0000]));
    assert_eq!(own[..4], [INK, [255, 0, 0, 255], [0, 127, 0, 255], PAPER]);
    // Red, green and blue themselves.
    let mut planes = [0; 24];
    planes[7] = 0x80;
    planes[8] = 0x40;
    assert_eq!(of(&[], 24, &row(&planes))[..3], [[128, 0, 0, 255], [0, 1, 0, 255], INK]);
}

#[test]
fn a_small_bitmap_cannot_ask_for_much() {
    let file = img(8, 1, [60000, 60000], &[], &[0x7f; 40]);
    assert_eq!(convert(Kind::GemImage, &file, &Limits::default()).unwrap_err(), Error::Limit(Limit::Memory));
}
