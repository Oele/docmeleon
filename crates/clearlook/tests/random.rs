//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_clearlook::{File, open};
use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};

mod made;

use made::{Area, Cell, Clearlook, Mark, bitmap};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const KINDS: [u8; 30] = [
    0x00, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x20, 0x30, 0x31, 0x32, 0x34, 0x35, 0x35,
    0x36, 0x39, 0x3a, 0x40, 0x50, 0x51, 0x51, 0x52, 0x53, 0x54, 0x80, 0x81, 0x99,
];
const VALUES: [u32; 14] = [0, 1, 2, 3, 8, 15, 16, 0x57, 300, 1200, 5000, 0x3f_4e11, 0x1f_4e11, 0xff_ffff];
const SIDES: [i32; 9] = [0, 0, 60, 500, 3000, 9000, -300, i32::MIN, i32::MAX];

fn some_cell(random: &mut Random) -> Cell {
    let pieces: [&[u8]; 8] = [b"some words ", b"\xff", b"\r", b"\x07", b".", b"   ", b"\x81-", b"\xff\xff"];
    let mut letters = Vec::new();
    for _ in 0..random.below(9) {
        letters.extend(random.of(&pieces));
    }
    let mut marks: Vec<Mark> = Vec::new();
    for _ in 0..random.below(16) {
        let at = random.below(letters.len() + 3) as i32 - 1;
        marks.push((at, random.of(&KINDS), random.of(&VALUES)));
    }
    if !random.one_in(9) {
        marks.sort_by_key(|mark| mark.0);
    }
    let cell = Cell::new(&letters, &marks);
    let mut side = || if random.one_in(4) { random.of(&SIDES) } else { 60 };
    let room = [side(), side(), side(), side()];
    Cell {
        left: random.of(&SIDES),
        width: random.of(&SIDES),
        columns: random.of(&[1, 1, 1, 2, 3, 255]),
        gap: random.of(&SIDES),
        room,
        shade: random.of(&[0, 0, 1, 5, 11, 19, 200]),
        line: random.of(&[0, 0, 0, 20, 400, u16::MAX]),
        outside: random.below(16) as u8,
        ..cell
    }
}

fn some_area(random: &mut Random, depth: usize) -> Area {
    let mut rows = Vec::new();
    for _ in 0..random.below(4) {
        rows.push((0..random.of(&[0, 1, 1, 1, 2, 3])).map(|_| some_cell(random)).collect());
    }
    let count = if depth < 4 { random.below(4) } else { 0 };
    let mut side = || random.of(&SIDES);
    Area {
        place: [side(), side(), side(), side()],
        pages: random.of(&[
            (1, -1, -1),
            (1, 0, 9999),
            (2, 0, 9999),
            (2, 1, 9999),
            (1, 0, 0),
            (1, 1, 1),
            (0, 5, i32::MAX),
        ]),
        shade: random.of(&[0, 0, 1, 5, 11, 255]),
        border: random.of(&[(0, 0, 0), (60, 1, 60), (200, 3, 40), (-5, 255, u16::MAX)]),
        rows,
        areas: (0..count).map(|_| some_area(random, depth + 1)).collect(),
    }
}

fn some_file(random: &mut Random) -> Vec<u8> {
    let mut areas = Vec::new();
    for _ in 0..random.below(4) {
        areas.push(some_area(random, 0));
    }
    let mut file = Clearlook::new(&areas);
    for _ in 0..random.below(3) {
        let entry = |random: &mut Random| {
            (random.of(&[0, 4, 8, 12, 0x1c, 0x1e, 0x20, 0x22]), random.below(12) as u16)
        };
        let says = (0..random.below(5)).map(|_| entry(random)).collect();
        file.styles.push((random.of(&VALUES), random.of(&["", "Head", "Text"]), says));
    }
    for _ in 0..random.below(3) {
        file.pictures.push((random.of(&VALUES), bitmap(0)));
    }
    file.day = random.of(&[0, 728_169, -1, i32::MAX]);
    file.first_page = random.of(&[0, 1, 2, u16::MAX]);
    file.is_german = random.one_in(2);
    if random.one_in(4) { file.old_bytes() } else { file.bytes() }
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = some_file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] = [
            &[0xff; 4],
            &[0; 4],
            &[0x40, 0, 2, 1],
            &[0xbe, 0xbe, 0x80, 0],
            &[0xff, 0xff, 0xff, 0x7f],
            &[0x0d],
        ];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
