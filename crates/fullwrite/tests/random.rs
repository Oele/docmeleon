//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod maker;

use docmeleon_core::{Error, Limits};
use docmeleon_fullwrite::{File, open};
use docmeleon_testing::{Random, damage};
use maker::{Maker, columns, fixed, line, ruler, with, words};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// The things that the texts of a file can name.
#[derive(Default)]
struct Things(Vec<(u8, u16)>);

/// The lines of a text, with every sign that there is.
fn story(random: &mut Random, things: &Things, count: usize) -> Vec<u8> {
    let mut all = Vec::new();
    for _ in 0..random.below(count) {
        let mut text = Vec::new();
        for _ in 0..random.below(12) {
            match random.below(8) {
                0 => text.push(random.of(&[0xa8, 0xa9, 0xaa, 0xab, 0xac])),
                1 => text.push(0x80 + random.below(0x33) as u8),
                2 => text.extend([0xb3, random.below(256) as u8]),
                3 => text.extend([0xc1, 0, random.of(&[0, 3, 20, 23, 99])]),
                4 => text.extend([0xe8, random.of(&[0, 0xff]), random.below(20) as u8, 0, 0]),
                5 if !things.0.is_empty() => {
                    let (sign, number) = random.of(&things.0);
                    text.push(sign);
                    text.extend(number.to_be_bytes());
                }
                _ => text.extend(random.of(&[&b"word\0"[..], b"a", b"1. ", b"\x11", b"B\0\0"])),
            }
        }
        let state = random.one_in(4).then(|| random.below(1 << 29) as u32);
        let look = random.one_in(4).then(|| (random.below(30) as u16, random.below(40) as u16, 0x1_8000));
        all.extend(line(state, look, &text));
    }
    all.extend(b"\0\0\xff\0\x01\0");
    all
}

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut maker = Maker::default();
    let mut things = Things::default();
    for _ in 0..random.below(16) {
        let sign = random.of(&[
            0xc6, 0xc7, 0xca, 0xd0, 0xd1, 0xd2, 0xd3, 0xd4, 0xd5, 0xd9, 0xda, 0xdc, 0xe1, 0xe2, 0xe4, 0xe5,
        ]);
        let mut with_text = |kind: u8, len: usize| {
            let text = [vec![0; 98], story(random, &things, 6)].concat();
            let data = with(vec![0; len], 44, &[random.below(3) as u8, random.below(2) as u8]);
            maker.with_piece(kind, data, text)
        };
        let number = match sign {
            0xd0 | 0xd1 => with_text(sign - 0xd0 + 0x11, 73),
            0xd2 => with_text(0x0b, 76),
            0xd3 => with_text(0x0c, 73),
            0xd5 => maker.text(0x0c, &[b"\xab\xa71.\x8dNote\xa8"]),
            0xd4 => with_text(0x0f, 73),
            0xd9 | 0xda => with_text(sign - 0xd9 + 0x13, 219),
            0xc6 => {
                let edges = [random.below(90) as i32, 400, random.below(90) as i32];
                maker.item(1, &ruler(468, edges, &[(random.below(500) as i32, b'.', random.below(5) as u8)]))
            }
            0xc7 => maker.item(2, &[1; 25]),
            0xca => maker.item(3, &words(&[4, 0, 0])),
            0xdc => maker.picture(random.below(200) as u16, random.below(200) as u16),
            0xe1 => maker.item(0x19, &words(&[10, 7, 6, 3, 0, 0, 0, 0, 0, 0, 0])),
            0xe2 => maker.item(0x1a, &words(&[random.below(16) as u16, 7, 2, random.of(&[0, 1, 2]), 0, 0])),
            0xe4 => maker.variable(random.below(9) as u8),
            _ => maker.item(6, &[0, 1]),
        };
        things.0.push((sign, number));
    }
    // How long such a thing is can only be found if what comes after it is known.
    if random.one_in(3) {
        maker.item(0x77, &vec![7; random.below(40)]);
    }
    let edges = random.of(&[&[[0, 468]][..], &[[0, 200], [220, 468]], &[[0, 100], [110, 300]], &[]]);
    let columns = maker.item(0, &columns(edges));
    for chapter in 0..1 + random.below(3) as u16 {
        let lines = story(random, &things, 30);
        maker.chapter(columns, [chapter, 1 + chapter, random.below(3) as u16], &lines);
    }
    if random.one_in(9) {
        maker.about = with(maker.about, 0x112, &fixed(&[random.below(900) as i32]));
    }
    maker.file()
}

/// A file with frames and notes that are in themselves, or in each other.
#[test]
fn things_in_themselves() {
    let mut maker = Maker::default();
    let text = |number: u16| {
        let number = number.to_be_bytes();
        let signs = [&b"\xaba\xda"[..], &number, b"b\xd3", &number, b"\xda", &number, b"\xa8"].concat();
        [line(None, None, &signs), b"\0\0\xff\0\x01\0".to_vec()].concat()
    };
    for _ in 0..3 {
        let next = maker.items.len() as u16 % 3 + 1;
        maker.with_piece(0x14, vec![0; 219], [vec![0; 98], text(next)].concat());
    }
    maker.chapter(0, [1, 1, 1], &text(1));
    let (document, losses) = open(&maker.file(), &Limits::default()).unwrap();
    assert_eq!(document.sections.len(), 1);
    assert!(!losses.is_empty());
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    let mut read = 0;
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 9] = [
            b"\xa8",
            b"\xaa",
            b"\xda\0\x01",
            b"\xd3\0\x02",
            b"\0\0\xff",
            &[1, 0x0a],
            &[0, 1],
            &[0, 0x80],
            &[0xff; 4],
        ];
        // The tables at the end stay as they are in most files, or little more than them would be tried.
        let whole = random.one_in(5);
        let place = |at: usize| {
            let bytes = &file[file.len() - 38 + at..][..4];
            bytes.iter().fold(0, |number, &byte| number << 8 | usize::from(byte))
        };
        let front = if whole { file.len() } else { place(8) };
        let mut data = damage(&mut random, &file[..front], &pieces);
        if !whole {
            data.resize(front, 0);
            data.extend(&file[front..]);
        }
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) => read += 1,
            Err(Error::Limit(_) | Error::NotThisFormat | Error::UnsupportedVersion) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
    assert!(read > 0, "no damaged file was read");
}
