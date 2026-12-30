//! Damaged pictures. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_core::{Error, Limits};
use docmeleon_pictures::{Form, Kind, convert};
use docmeleon_testing::{Random, damage};
use made::*;

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

fn numbers(random: &mut Random, count: usize) -> Vec<i32> {
    let mut one = || if random.one_in(12) { random.number() as i32 } else { random.below(300) as i32 };
    (0..count).map(|_| one()).collect()
}

/// A picture with something of everything.
fn picture(random: &mut Random) -> (Kind, Vec<u8>) {
    let count = 3 + random.below(12);
    match random.below(8) {
        5 => {
            let records: Vec<_> = (0..count).map(|_| gem_record(random)).collect();
            let corners = numbers(random, 4);
            let drawn = [corners[0], corners[1], corners[2] / 2 - 300, corners[3]];
            let page = random.of(&[[1016, 508], [0, 0], [100, 2000]]);
            let window = random.of(&[[0, 300, 300, 0], [-300, -300, 300, 300], [0; 4]]);
            (Kind::Gem, gem(random.of(&[drawn, [0; 4], [0, 0, 300, 300]]), page, window, &records))
        }
        6 => {
            let planes = random.of(&[1, 1, 2, 3, 4, 8, 16, 24]);
            let piece = 1 + random.below(8);
            let any: Vec<u8> = (0..800).map(|_| random.below(256) as u8).collect();
            let colors = [&b"XIMG\0\0"[..], &any[..if planes <= 4 { 6 << planes } else { 0 }]].concat();
            let more: &[u8] = random.of(&[&[][..], &[0, 1], &colors]);
            let mut rows = Vec::new();
            for _ in 0..count * planes {
                rows.extend(match random.below(5) {
                    0 => vec![random.below(256) as u8 | 1; 2],
                    1 => [&[0x80, 5][..], &any[..5]].concat(),
                    2 => [&[0, 1 + random.below(9) as u8][..], &any[..piece]].concat(),
                    3 => vec![0, 0, 0xff, random.below(20) as u8, 0x7f],
                    _ => vec![0x7f],
                });
            }
            let sides = [1 + random.below(99), 1 + random.below(9)].map(|side| side as i32);
            (Kind::GemImage, img(planes as i32, piece as i32, sides, more, &rows))
        }
        7 => {
            let sides = [0; 2].map(|_| 1 + random.below(40) as u16);
            let bits = random.of(&[1, 2, 5, 6, 6, 8, 24]);
            let mode = chunk(b"CAMG", &random.of(&[0_u32, 0x80, 0x800, 0x8004]).to_be_bytes());
            let colors = chunk(b"CMAP", &(0..3 * random.below(40)).map(|n| n as u8).collect::<Vec<_>>());
            let body: Vec<u8> = (0..20 * count).map(|_| random.below(256) as u8).collect();
            let kinds = [bits, random.below(4) as u8, random.below(2) as u8];
            (Kind::Ilbm, ilbm(sides, kinds, &[mode, colors], &body))
        }
        4 => {
            let row = |random: &mut Random| [0; 7].map(|_| [0; 3].map(|_| random.below(256) as u8));
            let rows: Vec<_> = (0..count).map(|_| row(random)).collect();
            (Kind::Dib, dib(&rows.iter().map(|row| &row[..]).collect::<Vec<_>>()))
        }
        0 => {
            let codes: Vec<Vec<u8>> = (0..count)
                .map(|_| {
                    let any = numbers(random, 4);
                    match random.below(9) {
                        0 => code(0x30 + 16 * random.below(3) as u8 + random.below(5) as u8, &big(&any)),
                        1 => code(0x60 + random.below(5) as u8, &big(&[&any[..], &[30, 200]].concat())),
                        2 => code(0x07, &big(&any[..2])),
                        3 => code(0x09, &big(&any)),
                        4 => code(0x90, &bits(16, &[0xaaaa, 0x1234, 0xffff], [0, 0, 9, 48], any[0] & 63)),
                        5 => code(0x71, &big(&[&[22, 0, 0, 90, 90, 9, 9][..], &any].concat())),
                        6 => code(0x28, &[&big(&any[..2])[..], &[4], b"text"].concat()),
                        7 => code(0x01, &big(&[10, any[0] & 255, 0, 200, 200])),
                        _ => code(0x08, &big(&[any[0] & 63])),
                    }
                })
                .collect();
            (Kind::Pict, pict1([0, 0, 200, 200], &codes))
        }
        1 => {
            let mut records = vec![window(300, 300)];
            records.extend((0..count).map(|_| {
                let any = numbers(random, 9);
                match random.below(10) {
                    0 => record(random.of(&[0x41b, 0x418, 0x61c, 0x416, 0x415]), &any[..6]),
                    1 => record(random.of(&[0x817, 0x81a, 0x830]), &any[..8]),
                    2 => record(random.of(&[0x324, 0x325]), &[&[4][..], &any[..8]].concat()),
                    3 => record(random.of(&[0x1e, 0x127, 0x12d, 0x1f0]), &[random.below(4) as i32 - 1]),
                    4 => record(0x2fa, &[random.below(7) as i32, any[0], 0, any[1], 3]),
                    5 => record(0x2fc, &[random.below(4) as i32, any[0], 0, random.below(6) as i32]),
                    6 => {
                        let raster = random.of(&[0x00cc_0020, 0x0088_00c6, 0x00ee_0086, 0x0066_0046, 0x42]);
                        stretch(
                            raster,
                            [any[0], any[1], 90, 90],
                            &[&[[1, 2, 3], [255; 3]], &[[0; 3], [9; 3]]],
                        )
                    }
                    7 => record_of(0x521, &[&little(&[4])[..], b"text", &little(&any[..2])].concat()),
                    8 => record(random.of(&[0x20b, 0x20c, 0x20d, 0x20e, 0x410, 0x412]), &any[..4]),
                    _ => record(random.of(&[0x103, 0x104, 0x106, 0x12e]), &[random.below(26) as i32]),
                }
            }));
            (Kind::Wmf, wmf(&records))
        }
        2 => {
            let mut records = vec![one(15, &[&[1, 0][..], &little(&[300, 300])].concat())];
            records.extend((0..count).map(|_| {
                let any = numbers(random, 8);
                match random.below(7) {
                    0 => one(1, &[random.below(70) as u8, random.below(256) as u8]),
                    1 => one(2, &[&[random.below(16) as u8, 3][..], &little(&any[..1])].concat()),
                    2 => one(random.of(&[5, 7]), &little(&any[..4])),
                    3 => one(random.of(&[6, 8]), &little(&[&[4][..], &any].concat())),
                    4 => one(9, &little(&any)),
                    5 => one(20, &little(&[&any[..5], &[16, 3, 4, 75, 75, 0x4484, 2, 0x8380]].concat())),
                    _ => one(12, &[&little(&[4, any[0], any[1]])[..], b"text"].concat()),
                }
            }));
            (Kind::Wpg, wpg(1, &records))
        }
        _ => {
            let mut records = vec![start(300, 300)];
            let flags = [0, 0x8000, 0x6000, 0xe000, 0xf000];
            for _ in 0..count {
                let any = numbers(random, 12);
                let flag = random.of(&flags);
                let shape = two(
                    random.of(&[21, 22, 24, 25]),
                    &[],
                    &little(&[&[flag, any[0]][..], &any[1..]].concat()),
                );
                let palette = two(12, &[], &[&little(&[0, 2])[..], &[1, 2, 3, 0, 5, 6, 7, 9]].concat());
                let packed =
                    [&little(&[9, 9])[..], &[4, 1, 0x88, 1, 0xfe, 2, 0x7e, 8, 1, 2, 3, 4, 5]].concat();
                records.push(match random.below(8) {
                    0 => two(49, &[], &[0, any[0] as u8, 9, 9, any[1] as u8]),
                    1 => two(49, &[], &[1, 2, 0, 1, 2, 3, 0, 4, 5, 6, 0, 9, 9]),
                    2 => two(53, &[], &little(&[random.below(33) as i32])),
                    3 => two(random.of(&[26, 32]), &[shape.clone(), shape], &little(&[flag])),
                    4 => two(27, &[palette, two(14, &[], &packed)], &little(&[0, 9, 9, 99, 99, 72, 72])),
                    5 => {
                        let text = [&b"some\x80text\xcc"[..], &[0xf0, 1, 4, 0xf0], b"more"].concat();
                        two(29, &[two(15, &[], &text)], &little(&[&[0][..], &any[..4]].concat()))
                    }
                    6 => two(43, &[], &little(&any[..2])),
                    _ => shape,
                });
            }
            records.push(two(2, &[], &[]));
            (Kind::Wpg, wpg(2, &records))
        }
    }
}

/// A record of GEM's with something in it.
fn gem_record(random: &mut Random) -> Vec<u8> {
    let any: Vec<i32> = numbers(random, 24).iter().map(|&n| i32::from(n as i16)).collect();
    let points: Vec<[i32; 2]> = any[..16].as_chunks::<2>().0.to_vec();
    let some = &points[..1 + random.below(8)];
    let mut flags = || (0..8).map(|_| random.below(4) as u8).collect::<Vec<_>>();
    let flags = marks(&flags());
    match random.below(16) {
        0 => call(random.of(&[6, 9]), 13, some, &flags),
        1 => call(random.of(&[6, 7, 9, 114]), 0, some, &[]),
        2 => call(11, 1 + random.below(9) as i32, &points[..4], &[any[16] * 10, any[17] * 10]),
        3 => call(random.of(&[8, 241]), 0, some, &[84, 0x81, 0xffe1, 7, 0x20]),
        4 => call(11, 10, &points[..2], &[1, 1, 84, 101]),
        5 => call(14, 0, &[], &[random.below(20) as i32, any[16] * 4, any[17] * 4, 900]),
        6 => call(random.of(&[15, 18, 23, 32]), 0, &[], &[random.below(9) as i32]),
        7 => call(random.of(&[17, 20, 22, 24, 25]), 0, &[], &[random.below(30) as i32]),
        8 => call(random.of(&[12, 16, 19]), 0, &[[any[16] / 9, any[17] / 9]], &[]),
        9 => call(108, 0, &[], &[random.below(3) as i32, random.below(3) as i32]),
        10 => call(112, 0, &[], &any[..16]),
        11 => call(random.of(&[13, 21, 39, 104, 106, 107, 113, 246]), 0, &[], &any[20..22]),
        12 => call(129, 0, some, &[random.below(2) as i32]),
        13 => call(138, random.below(4) as i32, &[], &any[..3]),
        14 => match random.below(3) {
            0 => call(139, 0, some, &flags),
            1 => call(140, 0, &points[..2], &[-1, 0, 0]),
            _ => call(141, 0, &[], &[6, 1000, 0, 0, 0, 500, 0, 0]),
        },
        _ => call(5, random.of(&[23, 99, 18500, 18501]), some, &any[..5]),
    }
}

#[test]
fn damaged_pictures_do_no_harm() {
    let limits = Limits { memory: 8 << 20, work: 20_000_000, depth: 40 };
    let mut made = 0;
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let (kind, whole) = picture(&mut random);
        let (picture, _) = convert(kind, &whole, &limits).unwrap_or_else(|error| panic!("{seed}: {error}"));
        assert!(!picture.data.is_empty());
        let file = damage(&mut random, &whole, &[&[0xff], &[0xff, 0xff], &[0, 0x80], &[0xff, 0x7f], &[0; 8]]);
        match convert(kind, &file, &limits) {
            Ok((picture, _)) => {
                made += 1;
                if picture.form == Form::Svg {
                    let svg = std::str::from_utf8(&picture.data).unwrap();
                    // Without the pictures in it, whose letters may say anything.
                    let parts = svg.split("base64,").enumerate();
                    let svg: String = parts
                        .map(|(n, part)| if n == 0 { part } else { &part[part.find('"').unwrap()..] })
                        .collect();
                    assert!(!svg.contains("NaN") && !svg.contains("inf"), "{seed}: {svg}");
                    assert_eq!(svg.matches('<').count(), svg.matches('>').count(), "{seed}");
                }
            }
            Err(Error::NotThisFormat | Error::Limit(_) | Error::UnsupportedVersion | Error::Protected) => {}
            Err(error) => panic!("{seed}: {error}"),
        }
    }
    assert!(made > 0);
}
