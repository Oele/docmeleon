//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod make;

use docmeleon_core::{Error, Limits};
use docmeleon_geowrite::open;
use docmeleon_testing::{Random, damage};

use make::commodore::{self as disc, Disc};
use make::old::{self, BAND, Object, Old, TEXT};
use make::{
    Beside, Made, Master, Runs, Short, char_look, para_look, picture, rows, section, style, variable,
};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 16] = [
    b"word",
    b" ",
    b" ",
    b"a longer piece of text, ",
    b"\r",
    b"\r",
    b"\t",
    b"\x0c",
    b"\x0b",
    b"\x1a",
    b"\x1f",
    b"\x1e",
    b"\x9f",
    b"\xf0",
    b"\x01",
    b"15,3",
];

fn text(random: &mut Random, most: usize) -> Vec<u8> {
    (0..random.below(most)).flat_map(|_| random.of(&PIECES)).copied().collect()
}

/// Runs over a text of this length, with elements up to one more than there are.
fn runs(random: &mut Random, len: usize, elements: usize) -> Runs {
    let mut starts: Vec<u32> = (0..random.below(6)).map(|_| random.below(len + 1) as u32).collect();
    starts.push(0);
    starts.sort_unstable();
    starts.into_iter().map(|start| (start, random.below(elements + 1) as u16)).collect()
}

fn short(random: &mut Random) -> Short {
    let text = text(random, 12);
    let len = text.len();
    let graphics = pictures(random, &text);
    Short { text, chars: runs(random, len, 6), paras: runs(random, len, 5), graphics }
}

/// A bitmap in one or two parts, sometimes packed, with colors of its own or a mask.
fn bitmap(random: &mut Random) -> Vec<Vec<u8>> {
    let [width, height] = [0; 2].map(|_| 1 + random.below(20) as u16);
    let depth = random.below(5) as u8;
    let kind = [random.below(3) as u8, depth | random.of(&[8, 0x18, 0x48])];
    let first = random.below(usize::from(height) + 1) as u16;
    let (place, own) = random.of(&[(20, 0), (28, 20)]);
    let colors: &[u8] = if own == 0 { &[] } else { &[2, 0, 1, 2, 3, 4, 5, 6] };
    let mut part = |is_first, start, count| {
        let data: Vec<u8> = (0..random.below(400)).map(|_| random.below(256) as u8).collect();
        rows(is_first, [width, height, start, count, 0, place, own, 72, 72], kind, colors, &data)
    };
    let mut all = vec![part(true, 0, first)];
    if first < height {
        all.push(part(false, first, height - first));
    }
    all
}

/// Runs for the places where the text has something else than letters.
fn pictures(random: &mut Random, text: &[u8]) -> Runs {
    let places = text.iter().enumerate().filter(|(_, byte)| **byte == 0x1a);
    places.map(|(at, _)| (at as u32, random.below(14) as u16)).collect()
}

fn beside(random: &mut Random, depth: usize) -> Vec<Beside> {
    let mut all = Vec::new();
    for _ in 0..random.below(4) {
        let middle = [random.below(700) as i32 - 50, random.below(3000) as i32 - 100];
        let size = [random.below(500) as u16, random.below(500) as u16];
        all.push(match random.below(4) {
            0 if depth < 3 => Beside::Group(middle, beside(random, depth + 1)),
            1 => Beside::Other(random.below(30) as u16, middle, size),
            _ => Beside::Text(short(random), middle, size),
        });
    }
    all
}

fn master(random: &mut Random) -> Master {
    Master { bands: [0; 2].map(|_| random.maybe(2, short)), beside: beside(random, 2) }
}

/// A file from before version 2 with some of everything.
fn old_file(random: &mut Random) -> Vec<u8> {
    let mut made = Old::new(b"");
    made.paper = [0; 2].map(|_| random.below(1000) as u16);
    made.margins = [0; 4].map(|_| random.below(200) as u16);
    made.columns = random.below(4) as u8;
    made.has_title = random.one_in(3);
    let mut look = |mut look: Vec<u8>, from: usize| {
        for (at, byte) in look.iter_mut().enumerate().skip(from) {
            // How many tab stops there are is not changed: it says how long the element is.
            if at != 31 && random.one_in(4) {
                *byte = random.below(256) as u8;
            }
        }
        look
    };
    made.char_looks = (0..5).map(|n| look(old::char_look(12, n, [n; 4]), 4)).collect();
    made.para_looks =
        (0..5).map(|n| look(old::para_look(n, &[], &[[n; 4]; 3][..usize::from(n) % 4]), 6)).collect();
    made.graphic_looks = (0..4).map(|n| old::graphic_look(n, 0x4007)).collect();
    made.pages = (0..1 + random.below(4))
        .map(|_| {
            (0..random.below(5))
                .map(|_| {
                    let text = text(random, 20);
                    let mut runs = |first: u16, step: u16| {
                        let mut at = 0;
                        let run = |_| {
                            at += random.below(9) as u16;
                            (at, first + step * random.below(6) as u16)
                        };
                        (0..5).map(run).collect::<Vec<_>>()
                    };
                    Object {
                        class: 0,
                        edges: [0; 4],
                        chars: runs(6, 18),
                        paras: runs(0, 1),
                        graphics: runs(6, 58),
                        text,
                    }
                })
                .collect()
        })
        .collect();
    for object in made.pages.iter_mut().flatten() {
        object.class = random.of(&[TEXT, TEXT, BAND, BAND, 3]);
        object.edges = [0; 4].map(|_| random.below(900) as u16);
    }
    made.file()
}

/// A file of the Commodore with some of everything.
fn disc_file(random: &mut Random) -> Vec<u8> {
    let version = random.of(&[&b"Write Image V1.1"[..], b"Write Image V2.0", b"Write Image V2.1"]);
    let mut made = Disc { class: version.to_vec(), ..Disc::new(&[]) };
    made.facts = [0; 5].map(|_| random.below(900) as u16);
    for number in [0, 1, 2, 5, 60, 61, 62, 63] {
        let mut page = Vec::new();
        for _ in 0..random.below(8) {
            match random.below(6) {
                0 => {
                    let mut place = || random.below(700) as u16;
                    let [left, right, first] = [place(), place(), place()];
                    let tabs: Vec<u16> = (0..4).map(|_| place()).collect();
                    page.extend(disc::ruler(left, right, first, random.below(256) as u8, &tabs));
                }
                1 => {
                    let [font, size] = [40, 64].map(|most| random.below(most) as u16);
                    page.extend(disc::look(font, size, random.below(256) as u8));
                }
                2 => page.extend([16, 2, 8, 0, 64 + random.below(5) as u8]),
                3 => page.extend(random.of(&[&b"PAGE"[..], b"}ber", b"\r", b"\x0c", b"\t\0"])),
                _ => page.extend(text(random, 20)),
            }
        }
        made.records.push((number, page));
    }
    for number in 64..68 {
        let len = random.below(40);
        let packed = (0..len).map(|_| random.below(256) as u8);
        made.records.push((number, [2, 8, 0].into_iter().chain(packed).collect()));
    }
    made.file()
}

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    if random.one_in(4) {
        return disc_file(random);
    }
    if random.one_in(4) {
        return old_file(random);
    }
    let mut made = Made::new(&text(random, 120));
    let len = made.text.len();
    made.char_looks = (0..6)
        .map(|_| {
            let mut look = char_look(
                random.below(5) as u16,
                random.of(&[0x1000, 0x1200, 0x1a00, 0x1604, 0x1802, 0xd050]),
                random.below(40) as u8,
                random.below(128) as u8,
            );
            for at in [7, 11, 15, 16, 17, 18, 19, 20, 21, 24, 28] {
                if random.one_in(6) {
                    look[at] = random.below(256) as u8;
                }
            }
            look
        })
        .collect();
    made.para_looks = (0..5)
        .map(|_| {
            let tabs: Vec<[u8; 8]> =
                (0..random.below(4)).map(|_| [0; 8].map(|_| random.below(40) as u8)).collect();
            let mut look = para_look(random.below(5) as u16, random.number() as u16, &tabs);
            for at in (5..11).chain(13..31).chain(32..47) {
                if random.one_in(8) {
                    look[at] = random.below(256) as u8;
                }
            }
            look
        })
        .collect();
    made.graphic_looks = (0..13)
        .map(|kind| if kind > 10 { picture(30, 20) } else { variable(kind, random.below(22) as u16) })
        .collect();
    made.drawn = vec![(11, bitmap(random)), (12, bitmap(random))];
    made.styles = (0..4)
        .map(|n| {
            let base = if n == 0 { 0xffff } else { random.below(5) as u16 };
            let private = random.of(&[0, 0, 0x8000]);
            style(base, private, random.below(6) as u16, random.below(5) as u16, b"A style")
        })
        .collect();
    made.chars = runs(random, len, 6);
    made.paras = runs(random, len, 5);
    made.links = runs(random, len, 1);
    made.graphics = pictures(random, &made.text);
    made.sections = (0..1 + random.below(3))
        .map(|_| {
            let flags = random.of(&[0, 0x8000]);
            let own = section(flags, random.below(20) as u16, 1 + random.below(3) as u16);
            (own, (0..1 + random.below(2)).map(|_| master(random)).collect())
        })
        .collect();
    let mut left = len as u32 + 1;
    let mut page = 0;
    while left > 0 {
        let letters = left.min(1 + random.below(60) as u32);
        made.parts.push((letters, random.below(4) as u16, 18 + 792 * page));
        if random.one_in(2) {
            made.columns.push([0; 2].map(|_| random.below(500) as u16));
        }
        left -= letters;
        page += random.below(2) as i32;
    }
    made.beside = beside(random, 0);
    made.in_each = 1 + random.below(50);
    made.file()
}

/// A damaged file is read as far as it goes, or refused.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 9] = [
            b"\xff\xff",
            b"\0\0",
            b"\x42\0\0\x40",
            b"\x20\0",
            b"\x2c\0",
            b"\x1a",
            b"\x0b",
            b"\x38\0\x01\x70",
            b"\x22\0\x04\x70",
        ];
        for _ in 0..4 {
            let damaged = damage(&mut random, &file, &pieces);
            match open(&damaged, &limits) {
                Ok(_)
                | Err(
                    Error::NotThisFormat
                    | Error::UnsupportedVersion
                    | Error::Protected
                    | Error::NoText
                    | Error::Limit(_),
                ) => {}
                Err(e) => panic!("seed {seed}: {e}"),
            }
        }
    }
}

/// Little is enough for a small file, and with less there is an error and not a document that is shorter.
#[test]
fn limits() {
    let mut random = Random::new(7);
    for _ in 0..40 {
        let file = file(&mut random);
        let whole = open(&file, &Limits::default()).unwrap().0;
        for memory in [100, 1000, 10_000, 100_000, 1_000_000] {
            match open(&file, &Limits { memory, ..Limits::default() }) {
                Ok((document, _)) => assert_eq!(document, whole),
                Err(error) => assert!(matches!(error, Error::Limit(_)), "{error}"),
            }
        }
    }
}
