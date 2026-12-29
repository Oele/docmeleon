//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_core::{Error, Limits};
use docmeleon_macwritepro::{File, open};
use docmeleon_testing::{Random, damage};
use made::{Frame, Kind, Made, frame, in_line, later, look, plain, points, ruler, section, signs, style};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut text = Vec::new();
    for _ in 0..random.below(700) {
        let pieces: [&[u8]; 9] = [b"word ", b"a", b" ", b"\r", b"\t", b"\x0a", b"\0", b"\x0c", b"\x8e\x1f"];
        text.extend(random.of(&pieces));
    }
    let zeros = text.iter().filter(|&&byte| byte == 0).count();
    let kinds: Vec<(u8, u32)> =
        (0..zeros).map(|_| (random.below(12) as u8, 5 + random.below(9) as u32)).collect();
    let cut = random.below(text.len() + 1);
    if cut > 0 {
        text[cut - 1] = if text[cut - 1] == 0 { 0 } else { 0x0e };
    }
    let mut main = signs(&text, &kinds);
    for run in &mut main.rulers {
        run.0 = random.below(4) as u16;
    }
    let half = text.len() as u32 / 2;
    main.looks = vec![(0, half), (1, text.len() as u32 - half)];
    let bands = [0, 0, 0, 20, 0, 0, 0, 21, 0, 0, 0, 20, 0, 0, 0, random.below(30) as u8];
    let columns = [0, random.below(4) as u8];
    let sections = vec![
        section(cut as u32, &[(0x12, &[0]), (0x14, &columns), (0xc8, &bands)]),
        section((text.len() - cut) as u32, &[(8, &[0, random.below(5) as u8]), (0xc8, &bands)]),
    ];
    let mut made = Made { in_rows: random.one_in(3), facing: random.one_in(2), sections, ..Made::new(main) };
    let named = random.of(&[0, 1, 0xffff]);
    made.styles.push(style("Other", 0, named, &look(21, 14, 1, 1), &ruler(&[(2, &points(9.0))])));
    made.looks.push(look(random.of(&[20, 21, 23, 5000]), 9, random.number() as u32, random.below(99) as u8));
    made.rulers = vec![
        plain(),
        ruler(&[(30, &[0, 0x20]), (32, &points(72.0)), (190, &[0, 1])]),
        ruler(&[(18, &points(1.0)), (27, &[0xff, 0, 0xc3]), (190, &[0xff, 0xff])]),
    ];
    made.stories.extend([
        signs(b"Head \0\r\0", &[(1, 0), (4, 9)]),
        signs(b"\0 note", &[(3, 0)]),
        signs(b"in \0 a frame\r\0", &[(4, 7), (2, 8)]),
    ]);
    let edges = [100.0, 100.0, 200.0, 300.0];
    let cell = |place, story| Frame { depth: 3, ..in_line(Kind::Cell(place, None), 0, edges, story) };
    let data = vec![7; random.below(600) + 1];
    made.bands = vec![frame(Kind::Band, 20, edges, Some(1)), frame(Kind::Band, 21, edges, Some(1))];
    made.pages[0].extend([
        in_line(Kind::Table(2, 2), 5, edges, None),
        cell([1, 2, 1, 1], Some(3)),
        cell([1, 1, 2, 2], Some(1)),
        cell([2, 2, 2, 2], None),
        in_line(Kind::Text, 6, edges, Some(3)),
        in_line(Kind::Picture([-5.0, 0.0, 100.0, 220.0], data), 7, edges, None),
        in_line(Kind::Note, 8, edges, Some(2)),
        frame(Kind::Text, 9, edges, Some(3)),
    ]);
    made.pages.push(vec![later(cut as u32), frame(Kind::Text, 10, edges, Some(3))]);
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
        let pieces: [&[u8]; 7] =
            [b"\0\0\0\x03", b"\xff\xff", b"\0\0\0\0", b"\x7f\xff\xff\xff", b"\x04\0", b"\r", b"\x27\x74"];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
