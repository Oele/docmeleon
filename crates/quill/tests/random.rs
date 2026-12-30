//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod tables;

use docmeleon_core::{Error, Limits};
use docmeleon_quill::{File, open};
use docmeleon_testing::{Random, damage};
use tables::Made;

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const LINES: [&[u8]; 14] = [
    b"",
    b"a line of text",
    b"\x0c",
    b"  \x0c \x09",
    b"with\x09two\x09tabs",
    b"\x0fbold \x10and\x0f more",
    b"\x11down\x11\x12up",
    b"\x80\x9c`\x7f\xc7",
    b"page nnn",
    b"RRRR aaa NNN",
    b"\x1e",
    b"a\x0cb",
    b"\x01",
    b"   ",
];

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut byte = |most: usize| random.below(most) as u8;
    let mut made = Made::with(&[]);
    made.is_ql = byte(3) > 0;
    made.lines = [byte(9), byte(9), byte(3), byte(90), byte(9)];
    made.places = [[byte(4), byte(9), byte(2)], [byte(4), byte(9), byte(2)]];
    let count = usize::from(byte(20));
    made.shapes = (0..count).map(|_| [byte(40), byte(40), byte(160), byte(8), byte(4)]).collect();
    made.tabs = (1..byte(5).max(1))
        .map(|number| (number, (0..byte(8)).map(|_| [byte(99), byte(5)]).collect()))
        .collect();
    made.bands = [random.of(&LINES), random.of(&LINES)];
    made.text = (0..count).map(|_| random.of(&LINES)).collect();
    made.bytes()
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(8000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 8] =
            [&[0; 2], &[0xff; 2], &[0xff; 4], &[0; 14], &[9], &[0x0c, 0], b"nnn", &[0, 14, 0, 8, 0xff, 0xff]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}

/// Every paragraph of a small file may have a long row of tab stops: that has to be paid.
#[test]
fn what_a_small_file_may_cost() {
    let mut made = Made::with(&[]);
    made.tabs = vec![(1, vec![[20, 0]]), (2, (10..=130).map(|column| [column, 0]).collect())];
    // The most have none, so that those that have them say it.
    made.text = [vec![&b"\x09"[..]; 2000], vec![b"a"; 2001]].concat();
    made.shapes = [vec![[9, 9, 70, 0, 2]; 2002], vec![[9, 9, 70, 0, 1]; 2001]].concat();
    let data = made.bytes();
    let limits = |memory: u64| Limits { memory: memory << 20, ..Limits::default() };
    let (document, _) = open(&data, &limits(40)).expect("a file");
    assert_eq!(document.sections[0].blocks.len(), 4001);
    assert!(matches!(open(&data, &limits(4)), Err(Error::Limit(_))));
}
