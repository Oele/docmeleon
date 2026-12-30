//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_tempusword::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{END, LINE, Made, NEW_PAGE, PAGE, layout, long, page, short, stops, style, turn, words};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const TEXTS: [&[u8]; 17] = [
    b"",
    b"word",
    b"Some words that make up more than a line of the text, or so",
    b"   ",
    b"1.",
    b"1.2. ",
    b"XIV",
    b"var1=what stands for it",
    b"`var1 `var2 `## `#X `t `mo `jhr `",
    b"ek\x06\rkig wor\x06\rd-\x03\rs",
    b"\ta\x0ab\x0bc\x11d",
    b"a\x08^\x05\x07",
    b"\x0f\x0f\x0fa\x10\x10",
    b"\xc2\x84\x8e\x81\xc3 \x01\x02\x1f\xff",
    b"\x0c\x0f",
    b"\x1b",
    b"\r  \r  \r",
];

fn some_piece(random: &mut Random) -> Vec<u8> {
    let any = |random: &mut Random| random.of(&[0, 1, 2, 3, 5, 9, 40, 100, 0x4000, u16::MAX]);
    match random.below(9) {
        0..=2 => random.of(&TEXTS).to_vec(),
        3 => (0..random.below(4)).flat_map(|_| short(&[0x20 + random.below(0x60) as u8])).collect(),
        4 => {
            // What the program counts and fills in: a code, digits, what is shown, and the end.
            let code = random.of(&[0x72, 0x74, 0x78, 0x7a]);
            let digits: Vec<u8> =
                (0..random.of(&[0, 3, 6, 9])).map(|_| 0xe1 + random.below(3) as u8).collect();
            let end = random.of(&[1, 1, 1, 3]);
            [short(&[code]), short(&digits), random.of(&TEXTS).to_vec(), short(&[code + end])].concat()
        }
        5 => words(random.of(&[0x21, 0x26, 0x2a]), &[any(random), any(random), any(random), any(random)]),
        6 => long(random.of(&[0x20, 0x22, 0x24, 0x2b]), &[random.below(6) as u8, random.below(40) as u8]),
        7 => long(0xdd, &[random.below(0x44) as u8]),
        _ => long(random.of(&[0x25, 0x28, 0x29, 0x30]), &[1, 0, random.below(3) as u8]),
    }
}

fn some_text(random: &mut Random, count: usize) -> Vec<u8> {
    let mut text = Vec::new();
    for _ in 0..random.below(count) {
        for _ in 0..random.below(6) {
            text.extend(some_piece(random));
        }
        text.extend(random.of(&[END, END, LINE]));
    }
    text
}

fn some_made(random: &mut Random) -> Made {
    let mut text = Vec::new();
    for number in 0..random.below(4) as u16 {
        let kind = random.of(&[PAGE, NEW_PAGE]);
        let at = |random: &mut Random| random.of(&[0, 1, 1, 2, 9]);
        let number = random.of(&[number + 1, number + 1, 0, u16::MAX]);
        text.extend(page(number, at(random), at(random), at(random) as u8, at(random) as u8));
        text.extend(some_text(random, 12));
        text.extend(turn(kind));
    }
    let band = |random: &mut Random| {
        let one =
            |random: &mut Random| [some_text(random, 3), random.of(&[PAGE, NEW_PAGE]).to_vec()].concat();
        (0..random.below(4)).flat_map(|_| one(random)).collect::<Vec<_>>()
    };
    let places = [[50, 30, 450, 50], [0; 4], [460, 60, 490, 640], [0, 700, 500, 0], [u16::MAX; 4]];
    let columns = [[50, 60, 240, 640], [260, 60, 450, 640], [260, 60, 200, 640], [0; 4]];
    let layouts = (0..random.below(3))
        .flat_map(|_| {
            let columns: Vec<_> = (0..random.below(4)).map(|_| random.of(&columns)).collect();
            layout(random.of(&places), &columns, random.of(&places))
        })
        .collect();
    let styles = (0..random.below(4))
        .map(|_| {
            let on: Vec<usize> = (0..random.below(6)).map(|_| 56 + random.below(16)).collect();
            let bytes: Vec<_> = (0..random.below(9))
                .map(|_| (random.of(&[8, 10, 72, 75, 77, 79, 83, 85, 100, 105]), random.of(&[1, 2, 5, 20])))
                .collect();
            style(random.of(&[&b""[..], b"Text"]), &on, &bytes)
        })
        .collect();
    let kinds = [9, 10, 11, 17, 12];
    let tabs = (0..random.below(3))
        .flat_map(|_| {
            let set: Vec<_> = (0..random.below(6))
                .map(|_| (random.of(&kinds), random.of(&[0, 30, 60, 100, 300 | 0x4000, u16::MAX])))
                .collect();
            stops(&set)
        })
        .collect();
    let fonts: [&[u8]; 7] =
        [b"TIMES10.TWF", b"SWISS14B.TWF", b"", b"TW_GRAF1.TWF", b"GRAPH1.TWF", b"CENTURB.S11", b"\xff\x81"];
    Made {
        fonts: (0..random.below(6)).map(|_| random.of(&fonts)).collect(),
        styles,
        tabs,
        layouts,
        headers: band(random),
        footers: band(random),
        text,
    }
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = some_made(&mut random).file();
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] =
            [&[0xff; 4], &[0; 4], b"\x1b\x1b", b"\x1b\x01", b"\x0c\x0e", b"\x7f\xff\xff\xff"];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
