//! Random codes and damaged files of version 6. `DOCMELEON_SEEDS` says how many of each, `DOCMELEON_FROM` from which seed on.

mod any;
mod six;

use any::{bytes, seeds, weigh};
use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use docmeleon_wordperfect::six::{File, Packet, open};
use six::*;

fn open_any(data: &[u8], name: &dyn std::fmt::Display) {
    any::open_any(open, data, name);
}

/// The groups that the reader knows, with some that it does not.
const GROUPS: [(u8, u8); 72] = [
    (0xd0, 0x01),
    (0xd0, 0x04),
    (0xd0, 0x07),
    (0xd0, 0x09),
    (0xd0, 0x0a),
    (0xd0, 0x0b),
    (0xd0, 0x0f),
    (0xd0, 0x11),
    (0xd0, 0x14),
    (0xd0, 0x18),
    (0xd1, 0x00),
    (0xd1, 0x01),
    (0xd1, 0x02),
    (0xd1, 0x03),
    (0xd1, 0x05),
    (0xd1, 0x06),
    (0xd1, 0x0b),
    (0xd1, 0x0f),
    (0xd1, 0x11),
    (0xd1, 0x16),
    (0xd1, 0x1a),
    (0xd2, 0x00),
    (0xd2, 0x01),
    (0xd2, 0x02),
    (0xd2, 0x03),
    (0xd3, 0x00),
    (0xd3, 0x01),
    (0xd3, 0x04),
    (0xd3, 0x05),
    (0xd3, 0x07),
    (0xd3, 0x0a),
    (0xd3, 0x0b),
    (0xd3, 0x0c),
    (0xd3, 0x0f),
    (0xd3, 0x13),
    (0xd4, 0x18),
    (0xd4, 0x1a),
    (0xd4, 0x1b),
    (0xd4, 0x1c),
    (0xd4, 0x1f),
    (0xd4, 0x20),
    (0xd4, 0x21),
    (0xd4, 0x25),
    (0xd4, 0x26),
    (0xd4, 0x27),
    (0xd4, 0x29),
    (0xd4, 0x2a),
    (0xd4, 0x2b),
    (0xd4, 0x2c),
    (0xd4, 0x34),
    (0xd4, 0x35),
    (0xd4, 0x36),
    (0xd4, 0x37),
    (0xd4, 0x46),
    (0xd4, 0x56),
    (0xd5, 0x00),
    (0xd6, 0x00),
    (0xd6, 0x02),
    (0xd7, 0x00),
    (0xd7, 0x01),
    (0xd7, 0x02),
    (0xd8, 0x02),
    (0xd9, 0x07),
    (0xda, 0x04),
    (0xda, 0x05),
    (0xda, 0x0e),
    (0xdd, 0x02),
    (0xdd, 0x03),
    (0xdf, 0x00),
    (0xdf, 0x02),
    (0xe0, 0x30),
    (0xe5, 0x00),
];

/// Codes that are whole, with anything in them, that name packets up to this number.
fn random_text(random: &mut Random, packets: usize, most: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..random.below(most) {
        match random.below(15) {
            0..3 => out.extend(random.of(&[&b"one"[..], &[0x80], b"two\x84", b"three\x80four"])),
            12 | 13 => out.extend(random_number(random)),
            14 => {
                // A style, with what it puts before a paragraph.
                let before = if random.one_in(2) {
                    random_number(random)
                } else {
                    text![[0xf0, 3, 4, 0xf0], indent()]
                };
                let number = random.below(packets + 2) as u16;
                let whole = styled(number, &random.of(&[on(12), on(8), off(12)]), &before, b"five");
                let from = random.below(3 * whole.len());
                // Mostly all of it, or two pieces.
                out.extend(&whole[..from.min(whole.len())]);
                out.extend(&whole[(from + random.below(9)).min(whole.len())..]);
            }
            3 => out.extend(random.of(&[HRT, SRT, HPG, HCOL, [0xc6], [0xc5], [0xbf]])),
            4 => out.push(random.number() as u8),
            5 => {
                // A code of a fixed length.
                let code = random.below(15) as u8;
                let len = [4, 5, 3, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 8, 8][usize::from(code)] - 2;
                let mut data = bytes(random, len);
                if matches!(code, 2 | 3) {
                    data[0] = random.below(17) as u8;
                }
                out.push(0xf0 | code);
                out.extend(data);
                out.push(0xf0 | code);
            }
            6 => {
                let widths = [2000, 0, 60_000][..random.below(4).min(3)].to_vec();
                let place = random.below(6) as u8;
                out.extend(table_on(place, &[random.below(packets + 1) as u16], &widths));
                out.extend(end(0x0b, &[], &[]));
            }
            7 => out.extend(random.of(&[
                text![end(0x0a, &[1, 2], &[0x85, 3, 2, 0x85, 0x8b, 3, 0x8b]), b"a", [0xc6]],
                text![end(0x0b, &[], &[0x85, 2, 0x81, 0x85]), b"b", [0xc3]],
                group(0xd2, 2, &[0, 0, 0, 1, 0, 3, 1, 0xd0, 7, 1, 44, 1, 0, 0, 0x80, 1, 44, 1, 0, 0, 0x80]),
                group(0xd2, 2, &[0, 0, 0, 1, 0, 1]),
            ])),
            _ => {
                let (code, which) = random.of(&GROUPS);
                let which = if random.one_in(20) { random.number() as u8 } else { which };
                let len = random.of(&[0, 1, 2, 4, 6, 11, 31, 80, 200]);
                let (data, rest) = (bytes(random, len), random.of(&[0, 2, 4]));
                let rest = bytes(random, rest);
                let count = random.of(&[0, 1, 1, 2, 4]);
                let numbers: Vec<u16> = (0..count).map(|_| random.below(packets + 2) as u16).collect();
                out.extend(self::code(code, which, &numbers, &data, &rest));
            }
        }
    }
    out
}

fn indent() -> Vec<u8> {
    code(0xe0, 0x30, &[], &[], &words(&[1800]))
}

/// The number of an item, mostly as WordPerfect would have it.
fn random_number(random: &mut Random) -> Vec<u8> {
    let level = random.below(4) as u8;
    let shown: Vec<(Option<u8>, &str)> = match random.below(6) {
        0 => vec![(None, random.of(&["-", "o", ""]))],
        1 => vec![(Some(0), "1"), (None, "."), (Some(level), random.of(&["1", "2", "b"]))],
        2 => vec![(Some(level), random.of(&["1", "iv", "aa", "B"])), (None, ")")],
        _ => vec![(Some(level), random.of(&["1", "2", "3", "a", "I"])), (None, ".")],
    };
    let start = random.of(&[
        Vec::new(),
        Vec::new(),
        group(0xe0, 0x11, &[]),
        text![b"Part\x80"],
        text![HRT],
        group(0xe0, 0x40, &[]),
    ]);
    let look = random.of(&[Vec::new(), Vec::new(), text![on(12)], text![off(12)]]);
    let end = random.of(&[Vec::new(), indent(), indent(), text![off(12)], text![HRT]]);
    let mut number = number(random.below(3) as u16, level, &shown);
    if random.one_in(10) {
        number.truncate(random.below(number.len()));
    }
    text![start, look, number, end]
}

/// Packets of all kinds, that name each other in rings too.
fn random_packets(random: &mut Random) -> Vec<Packet<'static>> {
    const KINDS: [u8; 23] = [
        0x31, 0x31, 0x30, 0x07, 0x08, 0x08, 0x08, 0x09, 0x12, 0x17, 0x25, 0x30, 0x30, 0x40, 0x41, 0x42, 0x43,
        0x44, 0x55, 0x61, 0x62, 0x65, 0x6f,
    ];
    let count = random.below(12);
    let one = |_| {
        let kind = random.of(&KINDS);
        if kind == 0x08 {
            return Packet::of_text(&random_text(random, count, 10));
        }
        let len = random.below(120);
        let data = bytes(random, len);
        let children: Vec<u16> = (0..random.below(6)).map(|_| random.below(count + 2) as u16).collect();
        if kind == 0x31 && !random.one_in(4) {
            let kinds = std::array::from_fn(|_| random.of(&[0, 0, 1, 2, 3, 4, 5, 6, 9]));
            let labels: [&[u16]; 8] =
                random.of(&[[&[0x31, 0x2e]; 8], [&[]; 8], [&[0x28, 0x61, 0x29]; 8], [&[0x0403]; 8]]);
            return outline(random.below(3) as u16, kinds, labels);
        }
        if kind == 0x30 && random.one_in(2) {
            let (paragraph, before) = (random_text(random, count, 6), random_text(random, count, 6));
            let name = random.of(&[&[0xb4][..], &[0xc4], &[0x41], &[0x41, 0x62], &[]]);
            return style(random.of(&[2, 3]), random.of(&[0, 2]), name, [&paragraph, &before]);
        }
        if kind == 0x30 {
            // A style with texts, of which the last is what holds from there on.
            let texts = [random_text(random, count, 6), random_text(random, count, 6)];
            let mut data = words(&[texts.len() as u16, 14, 0]);
            texts.iter().for_each(|text| data.extend((text.len() as u32).to_le_bytes()));
            data.extend(texts.concat());
            return Packet { flags: 3, ..parent(kind, &children, &data) };
        }
        if random.one_in(2) { parent(kind, &children, &data) } else { packet(kind, data) }
    };
    (0..count).map(one).collect()
}

fn random_file(random: &mut Random) -> Vec<u8> {
    let packets = random_packets(random);
    let text = random_text(random, packets.len(), 60);
    file(packets, text)
}

#[test]
fn random_bytes() {
    for seed in seeds(2000) {
        let mut random = Random::new(seed);
        let len = random.below(1500);
        let text = bytes(&mut random, len);
        open_any(&file(Vec::new(), text), &format!("seed {seed}"));
    }
}

#[test]
fn random_codes() {
    for seed in seeds(3000) {
        let data = random_file(&mut Random::new(seed));
        open_any(&data, &format!("seed {seed}"));
    }
}

#[test]
fn damaged_files() {
    let pieces: [&[u8]; 8] = [
        &[0xff; 4],
        &[0; 8],
        &HPG,
        &[0xc6],
        &[0xbf],
        &[0xf1, 0, 1, 0, 0xf1],
        &[0xd4, 0x2b, 10, 0, 0, 0, 0, 10, 0, 0xd4],
        &[0xd2, 2, 16, 0, 0, 6, 0, 0, 0, 0, 1, 0, 2, 16, 0, 0xd2],
    ];
    for seed in seeds(6000) {
        let mut random = Random::new(seed);
        let whole = random_file(&mut random);
        let data = damage(&mut random, &whole, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        open_any(&data, &format!("seed {seed}"));
    }
}

#[test]
fn small_limits() {
    let files: Vec<_> = (0..40).map(|seed| random_file(&mut Random::new(seed))).collect();
    any::small_limits(open, &files);
}

/// Small files that would take very much, if not all of it were paid for.
#[test]
fn files_that_ask_for_much() {
    let limits = Limits { memory: 4 << 20, work: 1 << 26, depth: 60 };
    let is_too_much = |name: &str, packets: Vec<Packet<'static>>, text: Vec<u8>| {
        let data = file(packets, text);
        let result = open(&data, &limits).map(|(document, _)| weigh(&document));
        assert!(matches!(result, Err(Error::Limit(_))), "{name}: {result:?}");
    };
    // A long header that every second page has not.
    let header = [Packet::of_text(&[b'x'; 40_000])];
    let kept_away = |bits: u8| group(0xd1, 2, &[bits]);
    let pages = text![kept_away(4), "a", HPG, kept_away(0), "a", HPG].repeat(200);
    is_too_much("header", header.to_vec(), text![code(0xd6, 0, &[1], &[3], &[]), pages]);
    // One long text that many codes name.
    let note = text![code(0xd7, 0, &[1], &[], &[]), group(0xd7, 1, &[])];
    is_too_much("notes", header.to_vec(), note.repeat(500));
    // Texts that name each other.

    let boxed = |other: u16| {
        let data = [&[0; 14][..], &words(&[7, 5, 0x2000, 3, 0x4000]), &[1]].concat();
        Packet::of_text(&code(0xdf, 0, &[0, other], &data, &[]).repeat(2))
    };
    is_too_much("ring", vec![boxed(2), boxed(1)], boxed(1).texts().next().unwrap().to_vec());
    // Columns without any text.
    let mut columns = vec![0, 0, 0, 1, 0, 24];
    columns.extend([1, 100, 0].repeat(47));
    let (on, off) = (group(0xd2, 2, &columns), group(0xd2, 2, &[0, 0, 0, 1, 0, 1]));
    is_too_much("columns", vec![], text![on, "a", off, "a"].repeat(5000));
    // Tab stops of each paragraph.
    let mut stops = vec![1, 0, 0, 40];
    (0..40).for_each(|n| stops.extend([&[1][..], &words(&[1300 + 100 * n])].concat()));
    is_too_much("tabs", vec![], text![group(0xd3, 4, &stops), HRT.repeat(6000)]);
    // Wide tables.
    let row = text![end(0x0b, &[], &[]), [0xc6; 63]];
    is_too_much("table", vec![], text![table_on(0, &[], &[100; 64]), row.repeat(2000), [0xbf]]);
}

/// The names of fonts are looked at once for each packet, and not for each code.
#[test]
fn many_codes_with_one_long_name() {
    let name = "x".repeat(30_000);
    let text = code(0xd4, 0x1a, &[1], &words(&[600, 0, 0, 600]), &[]).repeat(20_000);
    open_any(&file(vec![font(&name)], text), &"fonts");
}

/// Each piece of a text is looked at once with its style, however long its names are and however deep it is in others.
#[test]
fn many_pieces_with_styles() {
    let dress = |packet| code(0xd4, 0x1a, &[packet], &words(&[600, 0, 0, 600]), &[]);
    let packets =
        vec![font(&"x".repeat(30_000)), style(2, 0, &[0x41], [&dress(1), b""]), outline(7, [0; 8], [&[]; 8])];
    let start = |packet| text![code(0xdd, 0, &[packet], &[0, 0], &[]), group(0xdd, 1, &[])];
    // The text has no font, though its style has one.
    let text = text![start(2), dress(9), text![on(12), "a", off(12), "a"].repeat(100_000)];
    open_any(&file(packets.clone(), text), &"pieces");
    // None of these styles is there.
    open_any(&file(packets.clone(), text![start(9), "a"].repeat(60_000)), &"deep");
    // The numbers all look otherwise.
    let numbers = (0..30_000u32).map(|n| {
        text![
            [0xfb],
            &n.to_le_bytes()[..3],
            [100, 0xfb],
            number(7, 0, &[(Some(0), &(n + 1).to_string())]),
            HRT
        ]
    });
    open_any(&file(packets, numbers.flatten().collect()), &"numbers");
}
