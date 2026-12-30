//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_kindwords::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{PLAIN, chunk, file, form, page, picture, ruler, text, version};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 12] = [
    b"word ",
    b"a",
    b"\t",
    b"\n",
    b"\x0c",
    b"\x9b@",
    b"\x9b\x5f",
    b"\x9b\x10",
    b"\x9b\x12",
    b"\x9b\x181xz",
    b"\x9b\x15t",
    b"\x9b\xff",
];

fn some_text(random: &mut Random) -> Vec<u8> {
    let letters: Vec<u8> = (0..random.below(12)).flat_map(|_| random.of(&PIECES).to_vec()).collect();
    if random.one_in(2) {
        return text(PLAIN, &letters);
    }
    let start = std::array::from_fn(|at| {
        if at == 0 { random.of(&[0, 1, 2, 3, 0xff]) } else { random.of(&[0, 5, 8, 75, 130, 255]) }
    });
    let stops: Vec<u8> = (0..random.below(12)).map(|_| random.of(&[0, 5, 8, 40, 255])).collect();
    text(ruler(start, &stops, random.of(&[0, 1, 2, 9])), &letters)
}

fn some_file(random: &mut Random) -> Vec<u8> {
    let sizes = random.of(&[[66, 3, 3], [72, 0, 0], [7, 3, 3], [u16::MAX; 3]]);
    let mut forms = vec![form(&[page(sizes), version(), some_text(random)])];
    for _ in 0..random.below(5) {
        forms.push(match random.below(5) {
            0 => picture(),
            1 => form(&[chunk(b"TCHF", &[]), page([0; 3]), some_text(random)]),
            2 => form(&[chunk(b"TCFF", &[]), some_text(random)]),
            _ => form(&[some_text(random), some_text(random)]),
        });
    }
    file(&forms)
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = some_file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 5] = [&[0xff; 4], &[0; 4], b"FORM", b"TCPH", &[0, 0, 0, 0x20]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
