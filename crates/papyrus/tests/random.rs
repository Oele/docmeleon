//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_core::{Error, Limits};
use docmeleon_papyrus::{File, open};
use docmeleon_testing::{Random, damage};

use made::{Item, Maker, bytes, code, letters, set};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Codes that have bytes behind them.
const CODES: [u8; 20] = [
    0x60, 0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa8,
    0xa9, 0xaa, 0xb0,
];
/// Those with a number.
const NUMBERS: [u8; 12] = [0x20, 0x21, 0x24, 0x40, 0x41, 0x42, 0x43, 0x45, 0x46, 0x56, 0x10, 0x5f];

/// Something that may be in a line.
fn token(maker: &Maker, random: &mut Random) -> Vec<u8> {
    match random.below(8) {
        0 => {
            let most = if random.one_in(4) { 1 << 24 } else { 12 };
            let to = random.below(most) as u32;
            code(random.of(&NUMBERS), to)
        }
        1 => {
            let most = if random.one_in(4) { 1 << 16 } else { 12 };
            let to = random.below(most) as u32;
            set(1 + random.below(26) as u8, to)
        }
        2 => {
            let len = random.below(24);
            // An id, or something small, or a name.
            let mut data = maker.long(random.below(12) as u32).to_vec();
            data.extend((0..len).map(|_| random.of(&[0, 0, 1, 1, 2, 7, b'a', b'"', 0x1e, 0xff])));
            data.truncate(random.below(28));
            bytes(random.of(&CODES), &data)
        }
        3 => vec![0x1c],
        _ => letters(random.of(&["one", " ", "zwei ", "\u{a0}", "ß", "•", "\t"])),
    }
}

fn lines(maker: &Maker, random: &mut Random) -> Vec<Vec<u8>> {
    let count = random.below(7);
    let line = |_| {
        let bits = random.of(&[0x80, 0x80, 0x80, 0x81, 1, 2, 0, 0x84, 4, 7, 0x87, 6, 0x1a0, 0x2a0]);
        let tokens: Vec<Vec<u8>> = (0..random.below(9)).map(|_| token(maker, random)).collect();
        if random.one_in(12) {
            let cells: Vec<Option<u32>> =
                (0..random.below(5)).map(|_| Some(random.below(16) as u32).filter(|id| *id > 2)).collect();
            maker.row(random.below(3) as u16, &cells)
        } else {
            maker.line(bits, &tokens)
        }
    };
    (0..count).map(line).collect()
}

fn item(maker: &Maker, random: &mut Random, is_master: bool) -> Item {
    let id = random.below(16) as u32;
    let side = |random: &mut Random| {
        if random.one_in(9) { random.below(1 << 16) as u16 } else { random.below(400) as u16 }
    };
    let place = [side(random), side(random), side(random), side(random)];
    match random.below(10) {
        0 => maker.drawing(id),
        1 if maker.version >= 4000 => {
            let part = [0; 4].map(|_: u32| random.below(9) as u32);
            maker.picture(id, place, random.below(4) as u16, part)
        }
        2 | 3 => {
            let more = [random.below(3) as u16, random.below(3) as u16];
            let borders = [0; 4].map(|_: u16| random.below(3) as u16 * 160);
            let fill = random.of(&[1, 0, 0x01ff_ff00, 7]);
            maker.cell(id, place, more, fill, borders, &lines(maker, random))
        }
        _ => {
            let kind = match random.below(9) {
                0 => made::NOTES,
                1 | 2 => made::HEADER,
                3 => made::FOOTER,
                4 => made::FREE,
                _ if is_master => made::TEMPLATE,
                _ => made::BODY,
            };
            maker.frame(kind, id, place, random.one_in(2), &lines(maker, random))
        }
    }
}

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let maker = Maker { version: random.of(&[8027, 8027, 4080, 3550, 2001]), is_big: random.one_in(2) };
    let maker = Maker { is_big: maker.is_big || maker.version < 4000, ..maker };
    let items = |random: &mut Random, is_master: bool| -> Vec<Item> {
        (0..random.below(6)).map(|_| item(&maker, random, is_master)).collect()
    };
    let masters: Vec<Vec<Item>> = (0..1 + random.below(3)).map(|_| items(random, true)).collect();
    let uses = |random: &mut Random| [0; 2].map(|_: u32| random.below(4) as u32);
    let pages: Vec<([u32; 2], Vec<Item>)> =
        (0..random.below(5)).map(|_| (uses(random), items(random, false))).collect();
    let mut more = vec![maker.paper(random.one_in(3))];
    if maker.version >= 4000 {
        let styles = [
            maker.style(true, random.below(20) as u32, "Body", &[token(&maker, random), code(0x24, 1)]),
            vec![0],
            maker.style(false, 0, "Strong", &[set(3, 1), token(&maker, random)]),
        ];
        more.push(maker.styles(&styles));
        more.push(maker.fonts(&[(0, "Arial"), (9, "Times New RomanRegular")]));
        let image =
            [&[0, 1, 0, 8, 0, 1, 0, 1, 1, 0, 1, 0, 0, 9, 0, 3][..], &[0x82, 0, 0, 0xff, 2, 0x80, 2, 1, 2]]
                .concat();
        more.push(maker.pictures(&[
            (&image, [9, 3], "A.IMG"),
            (b"", [5, 5], "B.GIF"),
            (b"\x89PNG", [5, 5], ""),
        ]));
    }
    maker.file(random.below(9) as i32 - 2, &masters, &pages, &more)
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] = [b"\0\x83\x14", b"PAGS", b"\0\xa9\x08", b"OBJC", b"\xff\xff", b"\0\0\0"];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
