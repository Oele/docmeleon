//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_clarisworks::{File, open};
use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use made::{Ruler, Section, Set, frame, picture, room, text, words};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// A file with something of everything.
fn file(version: u8, random: &mut Random) -> Vec<u8> {
    let count = random.below(6) as u32;
    let mut main = text(&b"some \x03 words\x02 and \x06\r".repeat(count as usize + 1));
    for k in 0..=count {
        let at = 20 * k;
        main.runs.push((at, random.below(3) as u16, (random.below(3) << 8 | random.below(13) << 3) as u16));
        main.looks.push((at + 3, random.below(3) as u16, random.number() as u16, random.below(40) as u8, 7));
        main.columns.push((at, 468, 684, 300));
        main.tokens.extend([(at + 5, 1, 5), (at + 12, 0, 7), (at + 18, 2, (random.below(4) as u32) << 16)]);
    }
    main.sections = vec![
        Section { start: 1, first_page: 1, bands: [9, 9, 9, 9], ..Section::default() },
        Section { from: 20, columns: vec![(200, 20), (240, 0)], bands: [9, 0, 0, 9], ..Section::default() },
    ];
    let mut file = made::File::new(version, main);
    file.rulers =
        vec![Ruler::plain(), Ruler { flags: 0x4000, tabs: vec![[0, 9, 0x41, 0]; 3], ..Ruler::plain() }];
    let mut extra = room(vec![], 72);
    extra[12..14].copy_from_slice(&words(&[8]));
    extra[68..72].copy_from_slice(&words(&[2, 2]));
    let frames = vec![
        frame(version, 1, 0x0800, [0, 0], [684, 468], 0),
        frame(version, 8, 0, [10, 0], [40, 50], 0),
        frame(version, 1, 0, [80, 0], [40, 50], 6),
        frame(version, 1, 0x0400, [80, 0], [40, 50], 9),
        frame(version, 1, 0x0100, [90, 0], [40, 50], 1),
        frame(version, 1, 0, [80, 0], [40, 50], 11),
    ];
    let cells = [[0u32, 0, 20, 100], [0, 100, 20, 200], [20, 0, 40, 200]];
    let cells = cells
        .map(|place| room([made::longs(&place.map(|n| n * 256)), words(&[0, 0, 0, 0, 0, 7])].concat(), 32));
    let list = |items: &[Vec<u8>]| made::list(&[], 32, items)[4..].to_vec();
    file.sets.extend([
        (5, Set::Frames(vec![frame(version, 1, 0, [0, 0], [40, 50], 10)], vec![])),
        (2, Set::Frames(frames, vec![picture()])),
        (7, Set::Text(text(b"\x07 a note"))),
        (9, Set::Text(text(b"a header\r"))),
        (6, Set::Text(text(b"a frame\r\x03"))),
        (10, Set::Other(4, extra, vec![room(vec![], 40), vec![0; 64]])),
        (11, Set::Other(6, vec![], vec![list(&[]), list(&cells)])),
    ]);
    file.bytes()
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let version = random.of(&[1, 2, 4, 5, 6]);
        let whole = file(version, &mut random);
        open(&whole, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let data = damage(
            &mut random,
            &whole,
            &[b"DSET", b"ETBL", b"\0\0\0\0", b"\xff\xff\xff\xff", b"\x7f\xff", b"\0\x05", b"\0\x01"],
        );
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_) | Error::NoText | Error::NotThisFormat) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
