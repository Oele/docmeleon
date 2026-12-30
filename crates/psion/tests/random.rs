//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod parts;
mod records;

use docmeleon_core::{Error, Limits};
use docmeleon_psion::{File, open};
use docmeleon_testing::{Random, damage};
use parts::{Look, code, counted, font, list, long, object, own, placed, sketch};
use records::{Stand, emphasis, style};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const LIMITS: Limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };

/// Reads a file whole and damaged. It is read as far as it goes.
fn check(random: &mut Random, seed: u64, file: &[u8], pieces: &[&[u8]]) {
    open(file, &LIMITS).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    let data = damage(random, file, pieces);
    let Ok(parsed) = File::parse(&data) else { return };
    assert_eq!(parsed.to_bytes(), data, "seed {seed}");
    match open(&data, &LIMITS) {
        Ok(_) | Err(Error::Limit(_) | Error::Protected | Error::UnsupportedVersion) => {}
        Err(e) => panic!("seed {seed}: {e}"),
    }
}

fn text(random: &mut Random, signs: &[&[u8]]) -> Vec<u8> {
    (0..random.below(60)).flat_map(|_| random.of(signs).to_vec()).collect()
}

/// Some codes of paragraphs, and some of letters.
fn codes(random: &mut Random) -> [Vec<u8>; 2] {
    let n = random.below(3000) as u32;
    let bullet = [&[0x15, 16][..], &long(n), &[0x95, 1, 0, 0, 0, 6], b"Swiss\0"].concat();
    let paras: [Vec<u8>; 9] = [
        code(0x02, n),
        code(0x04, n.wrapping_neg()),
        code(0x16, n),
        vec![0x05, 3],
        [code(0x17, n), vec![random.below(4) as u8]].concat(),
        bullet,
        [&[0x11, 2][..], &long(n), &[0, 9, 0, 1]].concat(),
        code(0x07, n),
        vec![0x08, 1],
    ];
    let chars =
        [vec![0x1e, 1], code(0x1c, n), font("Arial", 1), font("Odd", 2), vec![0x19, 1, 2, 3], vec![0x1f, 2]];
    [&paras[..], &chars[..]].map(|codes| {
        let codes: Vec<Vec<u8>> = (0..random.below(4)).map(|_| random.of(codes)).collect();
        list(&codes.iter().map(|code| &code[..]).collect::<Vec<_>>())
    })
}

fn five(random: &mut Random) -> Vec<u8> {
    const SIGNS: [&[u8]; 14] = [
        b"word",
        b" ",
        b"a longer one",
        b"\x06",
        b"\x06",
        b"\x07",
        b"\x08",
        b"\x09",
        b"\x0b",
        b"\x0c",
        b"\x0e",
        b"\x10",
        b"\xe9",
        b"\x01",
    ];
    let look = |random: &mut Random| {
        let [paras, chars] = codes(random);
        Look { paras, chars }
    };
    let normal = look(random);
    let others = [("Heading 1", 1, look(random)), ("Other", 0, look(random))];
    let styles = parts::styles_part(&normal, &others);
    let bits = [1, 2, 4, 8][random.below(4)];
    let rows: Vec<u8> = (0..random.below(80)).map(|_| random.number() as u8).collect();
    let size = [random.below(40) as u32 + 1, random.below(20) as u32 + 1, bits, random.below(2) as u32];
    let object = object(parts::HEAD, &sketch(size, &rows, 0));
    let text = text(random, &SIGNS);
    let mut layout = parts::Layout { kinds: vec![], paras: vec![], runs: vec![] };
    for line in text.split_inclusive(|&byte| byte == 6) {
        let mut left = line.len();
        let mut count = 0;
        while left > 0 {
            let len = random.below(left) + 1;
            layout.runs.push(if len == 1 && random.one_in(2) {
                placed(parts::HEAD, 900, 600)
            } else {
                parts::run(len as u32, &[&[0x1d, 1]])
            });
            (left, count) = (left - len, count + 1);
        }
        let mut para = own(line.len() as u32, &[], [0, 255, 254, 3][random.below(4)], count);
        para.stand_as(codes(random)[0].clone());
        layout.paras.push(para);
    }
    let parts = [
        (parts::STYLES, styles),
        (parts::PAGES, parts::pages()),
        (parts::LAYOUT, layout.bytes()),
        (parts::TEXT, counted(&text)),
    ];
    parts::file(&object, &parts)
}

fn three(random: &mut Random) -> Vec<u8> {
    const SIGNS: [&[u8]; 9] = [b"word", b" ", b"\0", b"\0", b"\x07", b"\x09", b"\x0a", b"\x0e", b"\x81\xe1"];
    let text = text(random, &SIGNS);
    let mut runs = Vec::new();
    let mut left = text.len() + 1;
    while left > 0 {
        let len = random.below(left.min(30)) + 1;
        let style = random.of(&[b"BT", b"HA", b"QQ"]);
        runs.push(records::run(len as u16, style, random.of(&[b"NN", b"BB", b"XX"])));
        left -= len;
    }
    let mut records = records::plain(&text, &runs);
    records[4] = records::record(5, [&b"%P of %M\0"[..], b"%", b"%F\x09%D", b"\0"][random.below(4)]);
    let stand = Stand { edges: [500, -3, -200], tabs: &[[100, 1], [900, 0]], ..Stand::default() };
    records.insert(6, style(b"HA", "Heading A", 0, (random.below(70) as u16, 3, 200, 4), stand));
    records.insert(7, emphasis(b"XX", "", 0, (random.below(70) as u16, 9, 0, 0)));
    records::file(&records)
}

#[test]
fn damaged_files() {
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = five(&mut random);
        let pieces: [&[u8]; 9] = [
            &[0xff; 4],
            &[0; 4],
            &[1, 0, 0, 0],
            &[0xff, 0xff, 0, 0],
            &[6],
            &[0x0e],
            &[0x43, 1, 0, 0x10],
            &[0xfe, 0xff, 0xff, 0x7f],
            &[0x17, 0, 1, 0, 0, 1],
        ];
        check(&mut random, seed, &file, &pieces);
        let file = three(&mut random);
        let pieces: [&[u8]; 6] = [&[0; 2], &[0xff; 2], b"BT", b"%", &[8, 0, 9, 0], &[9, 0, 6, 0]];
        check(&mut random, seed, &file, &pieces);
    }
}

/// Small files that ask for much.
#[test]
fn what_a_small_file_may_cost() {
    // The same picture again and again is there once; and one of many dots that are not there has to be paid.
    let dots = object(parts::HEAD, &sketch([0x4000, 0x4000, 8, 1], &[0x7f, 0], 0));
    let count = 20_000;
    let runs = (0..count).map(|_| placed(parts::HEAD, 9, 9)).collect();
    let layout = parts::Layout { kinds: vec![], paras: vec![own(count, &[], 0, count)], runs };
    let text = vec![0x0e; count as usize];
    let made = |before: &[u8]| {
        let parts = [
            (parts::STYLES, parts::no_styles()),
            (parts::PAGES, parts::pages()),
            (parts::LAYOUT, layout.bytes()),
            (parts::TEXT, counted(&text)),
        ];
        parts::file(before, &parts)
    };
    assert!(matches!(open(&made(&dots), &LIMITS), Err(Error::Limit(_))));
    let small = object(parts::HEAD, &sketch([100, 100, 8, 1], &[0x7f, 0], 0));
    let (document, _) = open(&made(&small), &LIMITS).expect("a file");
    assert_eq!(document.pictures.len(), 1);
}
