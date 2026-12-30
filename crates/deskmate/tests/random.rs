//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_deskmate::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 14] = [
    b"word ",
    b"a longer piece of text that fills more than a line if there are some of them ",
    b"\r\n",
    b"\n",
    b"\t",
    b"\x10",
    b"\x11",
    b"\x12",
    b"\x13",
    b"\x03\x0a\x05\x05\x04",
    b"\x03\xff\xff\xff\x04",
    b"\x05\x09###\x06",
    b"\x05\x02date\x06",
    b"\x81\xe1\x7f",
];

fn some_file(random: &mut Random) -> Vec<u8> {
    let mut text = Vec::new();
    for _ in 0..random.below(40) {
        if random.one_in(12) {
            text.extend(made::drawing(&vec![1; random.below(300)]));
        } else {
            text.extend(random.of(&PIECES));
        }
    }
    let mut file = made::file(&text);
    file[16] = random.of(&[60, 60, 55, 1, 66, 255]);
    file
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = some_file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 5] = [&[0xff; 4], &[0; 4], b"\x01\0\0\0\0", b"\x03\x04", b"\x05\x09"];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
