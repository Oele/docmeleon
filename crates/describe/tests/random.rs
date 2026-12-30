//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_describe::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{Frame, INCH, Style, file, frame, numbers};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 10] =
    [b"word ", b"a", b"\n", b"\x0b", b"\x0c", b"\t", b"\0", b"\x93x\x94", b"\x82", b"12"];

fn some_style(random: &mut Random) -> Style {
    let mut style = Style::new(random.of(&["", "Heading", "Text"]));
    for _ in 0..random.below(8) {
        let place = 62 + random.below(340);
        let number = random.of(&[-1, 1, 3, 32, 1200, 3613, i32::MAX, i32::MIN]);
        style = style.number(random.below(48), place, number);
    }
    style
}

fn some_frame(random: &mut Random, number: i32) -> Frame {
    let mut runs = Vec::new();
    for _ in 0..random.below(10) {
        let stack = (0..random.below(4)).map(|_| random.below(7) as i32).collect();
        let text = (0..random.below(20)).flat_map(|_| random.of(&PIECES).to_vec()).collect();
        runs.push((stack, text));
    }
    let top = random.of(&[0, INCH / 2, INCH, 9 * INCH, 10 * INCH, -INCH]);
    let boxes = vec![[INCH, top, 7 * INCH, top + random.of(&[INCH, 8 * INCH])]; random.below(4)];
    let mut frame = Frame { runs, ..frame(number, &[], &boxes) };
    if random.below(2) == 0 {
        let is_new = random.below(2) == 0;
        let (rows, columns) = (random.below(5) as i32, random.below(5) as i32);
        let mut table = numbers(&[rows | columns << 16, 100, 100, 600, 200, 0, 0]);
        table.resize(60, 0);
        table.extend(numbers(&[INCH, 2 * INCH, 3 * INCH, INCH]));
        table[18..20].copy_from_slice(&(rows as u16).to_le_bytes());
        let cells = (0..rows * columns)
            .flat_map(|_| [random.below(6) as u8, 0, 0, 0, random.below(16) as u8, 0])
            .collect();
        let spans = numbers(&[random.below(9) as i32, 0, random.below(50) as i32, rows * columns, 5, 0]);
        let kinds = if is_new { [19, 20, 21] } else { [14, 15, 16] };
        let each = if is_new { 0 } else { table.len() as i32 };
        frame.more = vec![(kinds[0], each, table), (kinds[1], 8, spans), (kinds[2], 6, cells)];
    }
    frame
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let styles: Vec<Style> = (0..random.below(7)).map(|_| some_style(&mut random)).collect();
        let frames: Vec<Frame> = (0..random.below(5)).map(|n| some_frame(&mut random, n as i32)).collect();
        let pages: [&[i32]; 4] = [&[0, 1, 2], &[2, 0], &[], &[3, 9]];
        let file = file(&styles, &frames, &pages[..random.below(5)]);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 5] = [&[0xff; 4], &[0; 4], &[0, 0x80, 0x14], &[0xff, 0xff, 0xff, 0x7f], &[1, 0]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
