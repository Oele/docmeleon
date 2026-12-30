//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_atariworks::{File, open};
use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};

mod made;

use made::{Made, Paragraph, band, look, note, object};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 8] = [b"word ", b"a", b"\t", b"\x01", b"\x02", b"\0\0", b"\x81\xbd", b"\n"];
const NUMBERS: [i16; 9] = [0, 1, 46, 288, 594, -1, -30, i16::MAX, i16::MIN];

fn some_look(random: &mut Random) -> [u16; 3] {
    [
        random.of(&[0x288, 4, 9, 77]),
        random.of(&[0, 9, 12, u16::MAX]),
        random.of(&[0, 1, 0x4c, 0x80, u16::MAX]),
    ]
}

fn some_paragraph(random: &mut Random) -> Paragraph {
    let mut text = Vec::new();
    for _ in 0..random.below(8) {
        if random.one_in(3) {
            text.extend(look(some_look(random)));
        } else {
            text.extend(random.of(&PIECES));
        }
    }
    Paragraph {
        edges: std::array::from_fn(|_| random.of(&NUMBERS)),
        format: random.of(&[0x11, 0x12, 0x14, 0x18, 0x21, 0, 0xff]),
        leading: random.of(&[0, 0, 3, -2, i16::MIN]),
        look: some_look(random),
        stops: (0..random.below(5)).map(|_| random.of(&NUMBERS) as u16).collect(),
        fields: (0..random.below(3)).map(|_| (random.below(9) as u32, "A \"name\"")).collect(),
        text,
        lines: (0..random.below(4))
            .map(|_| [random.below(8) as u16, random.of(&[0, 19, u16::MAX])])
            .collect(),
    }
}

fn some_file(random: &mut Random) -> Made {
    let numbers = [0.0, 2.0, 4.0, 34.0, 44.0, -1.0, 1e30, f32::MIN_POSITIVE];
    let bands = [&b"#LOne#CTwo#R#P"[..], b"plain # #", b"#R#P#L", b""];
    let edges = |random: &mut Random| std::array::from_fn(|_| random.of(&NUMBERS).into());
    Made {
        page: std::array::from_fn(|at| {
            if random.one_in(4) { random.of(&numbers) } else { [34.0, 44.0, 4.0, 4.0, 4.0, 4.0][at] }
        }),
        bands: std::array::from_fn(|_| {
            band(random.of(&bands), b"Dutch", some_look(random), random.of(&numbers))
        }),
        first_page: random.of(&[0, 1, 9, u16::MAX]),
        paragraphs: (0..random.below(6)).map(|_| some_paragraph(random)).collect(),
        objects: (0..random.below(4))
            .map(|_| match random.of(&[1, 3, 5, 6, 9]) {
                kind @ 5..=6 => object(kind, edges(random), Some(&[0xff, 0xff, 0x18, 0])),
                kind => object(kind, edges(random), None),
            })
            .collect(),
        notes: (0..random.below(2)).map(|_| note(b"a note")).collect(),
        ..Made::default()
    }
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = some_file(&mut random).bytes();
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 5] = [&[0xff; 4], &[0; 4], &[0x7f, 0xff, 0xff, 0xff], &[0, 1], &[0, 0, 0, 0x20]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
