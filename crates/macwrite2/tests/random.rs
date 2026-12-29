//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_core::{Error, Limits};
use docmeleon_macwrite2::{File, open};
use docmeleon_testing::{Random, damage};
use made::{Frame, MAIN, Made, look, plain, points, ruler, story};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut text = Vec::new();
    for _ in 0..random.below(900) {
        let pieces: [&[u8]; 10] =
            [b"word ", b"a", b" ", b"\r", b"\t", b"\x07", b"\x05", b"\x02", b"\x0c", b"\x8e\x1f"];
        text.extend(random.of(&pieces));
    }
    let mut main = story(&text);
    for run in &mut main.rulers {
        run.0 = random.below(3) as u16;
    }
    let half = text.len() as u32 / 2;
    main.looks = vec![(0, half), (1, text.len() as u32 - half)];
    let mut picture = story(b"Head \x04\r\x02");
    picture.pictures = vec![([20, 30], vec![7; random.below(600) + 1])];
    let mut made = Made { in_rows: random.one_in(3), columns: random.below(4) as u16, ..Made::new(main) };
    made.styles = vec![("Named", look(20, 12, 1, 1))];
    made.looks.push(look(random.of(&[20, 21, 23, 5000]), 9, random.number() as u16, random.below(9) as u8));
    made.rulers =
        vec![plain(), ruler(&[(42, &[0, 0x20]), (44, &points(72.0))]), ruler(&[(2, &[0, 3, 1, 1])])];
    made.stories.extend([picture, story(b"\x03 note\r\x03 more")]);
    made.pages[0].push(Frame([10, 72, 72, 540], Some(1)));
    if random.one_in(2) {
        made.pages[1].push(Frame([720, 72, 740, 540], Some(1)));
    }
    made.pages[2].push(Frame([700, 72, 720, 540], Some(2)));
    made.pages.push(vec![Frame(MAIN, Some(99))]);
    made.bytes()
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] = [b"\0\x03", b"\xff\xff", b"\0\0\0\0", b"\x7f\xff\xff\xff", b"\x04\0", b"\r"];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
