//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_signum::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{
    FIRST, MAIN, PITCH, begin, end, file, letter_at, line, looking, picture, pictures, placed, sheet,
};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const TEXTS: [&str; 10] = [
    "",
    "word",
    "Some words that make up more than a line of the text on a page, or so ~",
    "- item",
    "- 1 -",
    "2",
    "_________",
    "1    a table    12,5    30",
    "@[]\x7f}{+^",
    "\x01\x13\x1f",
];

fn some_line(random: &mut Random) -> Vec<u8> {
    let start = random.of(&[0, 0, 0, 20, 200, 450]);
    let text = random.of(&TEXTS);
    let font = random.of(&[0, 0, 0, 1, 5]);
    let look = random.of(&[0, 0, 0, 1, 2, 8, 16, 31, 32]);
    let mut letters = looking(start, font, look, text);
    if random.one_in(5) {
        letters.extend(letter_at(random.below(128) as u8, 7, 31, random.of(&[0, 1, 40, 0x7ff])));
    }
    let lower = random.of(&[PITCH, PITCH, PITCH, 1, 4, 7, 2 * PITCH, 200, 0, u16::MAX]);
    let flags = random.of(&[MAIN, MAIN, MAIN | FIRST, MAIN | FIRST, 0, 0x1000, MAIN | 1]);
    line(lower, flags, &letters)
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let count = random.below(5) as u16;
        let mut text = Vec::new();
        for page in 0..count {
            text.push(begin(page));
            text.extend((0..random.below(12)).map(|_| some_line(&mut random)));
            text.push(end(page));
        }
        let number = random.of(&[0, 1, 7, u16::MAX - 2]);
        let sheets: Vec<_> = (0..count)
            .map(|page| {
                let mut sheet = sheet(page, number.wrapping_add(page));
                if random.one_in(6) {
                    sheet[random.below(8)] = random.of(&[0, 1, 500, u16::MAX]);
                }
                sheet
            })
            .collect();
        let fonts: [&[u8]; 6] = [b"GROTMED", b"GRAPH1", b"", b"R_MIKRO", b"A", b"MATHEM"];
        let packed = [
            picture([0, 0], "1 1 00 1000  1 01 1100  0   0", &[0x80, 0xff, 0x80, 0xff, 0x80, 0xff]),
            picture([0xaa, 0x55], "1 1 11  1 10 0001  0   0", &[7; 41]),
        ];
        let stand: Vec<_> = (0..random.of(&[0, 0, 1, 4]))
            .map(|_| {
                let place = [random.of(&[0, 90, 300, u16::MAX]), random.below(600) as u16];
                let size = [random.of(&[0, 60, 300]), random.of(&[60, 200, u16::MAX])];
                let above = random.of(&[0, 0, 30, u16::MAX]);
                let part = random.of(&[[0, 0, 40, 30], [8, 9, 10, 11], [0; 4], [u16::MAX; 4]]);
                placed(random.below(5) as u16, place, size, above, part, random.of(&[0, 0, 1, 2]))
            })
            .collect();
        let file = file(&fonts, &sheets, &text, &pictures(&stand, &packed));
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 5] = [&[0xff; 4], &[0; 4], &[0xc0, 0x80], &[0x7f, 0xff, 0xff, 0xff], b"tebu"];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
