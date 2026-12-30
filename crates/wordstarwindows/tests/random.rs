//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use docmeleon_wordstarwindows::{File, open};

mod made;

use made::{
    FIRST_GROUP, FIRST_STYLE, Frame, INCH, METAFILE, Made, Style, cells, drawing, frame_style, grid, level,
    picture, sparse, text,
};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 24] = [
    b"word ",
    b"a",
    b"\x10",
    b"\x11",
    b"\x12",
    b"\x0e",
    b"\x0b",
    b"\x01\x01\x01",
    b"\x01\xff\x01",
    b"\x02\xc8\x00\x02",
    b"\x03\x02\x03",
    b"\x04\xbc\x02\x04",
    b"\x05\x00\x05",
    b"\x06\x02\x06",
    b"\x07\xff\x7f\x07",
    b"\x15\x01\x02\x03\x00\x15",
    b"\x17\x03\x17",
    b"\x19ww\x00\x19",
    b"\x19ww\x01\x19",
    b"\x1a\x01\x00\x03\x80\x1a",
    b"\x1a\x02\x00\xff\x00\x1a",
    b"\x1c\x01\x00\x1c",
    b"\x1c\x02\x00\x1c",
    b"\x1c\x03\x00\x1c",
];

fn some_text(random: &mut Random) -> Vec<u8> {
    (0..random.below(30)).flat_map(|_| random.of(&PIECES).to_vec()).collect()
}

fn some_style(random: &mut Random, id: u16) -> Style {
    let mut style = Style::new(random.below(3), id).of(random.of(&[id, 1, 2, 3, 900]));
    for _ in 0..random.below(12) {
        let place = 4 + random.below(227);
        style = match random.below(2) {
            0 => style.byte(place, random.below(256) as u8),
            _ => style.word(place, random.of(&[0, 1, 90, 360, 7000, 0x7fff, 0xffff])),
        };
    }
    style
}

/// A table whose columns and rows name each other in any way.
fn some_table(random: &mut Random, made: &mut Made) -> Frame {
    let mut number = || random.below(9) as u16;
    let places: Vec<_> = [14, 16, 18, 28, 33, 38, 43].map(|at| (at, number())).into();
    let mut all = vec![sparse(53, &[&[(1, 1)], &places[..]].concat())];
    for _ in 0..random.below(8) {
        let mut number = || random.below(9) as u16;
        let numbers = [2, 4, 9, 10, 14, 28].map(|at| (at, number()));
        let kind = random.of(&[2, 2, 3, 3, 4]);
        let mut item = sparse(30, &[&[(1, kind)], &numbers[..]].concat());
        item[10..12].copy_from_slice(&random.of(&[0u16, 300, INCH, 0xffff]).to_le_bytes());
        all.push(item);
        let own: Vec<_> = (0..10)
            .flat_map(|at| [(7 + 5 * at, random.below(2) as u16), (11 + 5 * at, random.below(5) as u16)])
            .collect();
        all.push(sparse(60, &own));
    }
    let own: Vec<Vec<u8>> = (0..random.below(5)).map(|_| some_text(random)).collect();
    let own: Vec<&[u8]> = own.iter().map(Vec::as_slice).collect();
    let (own, list) = cells(made.cells.len() as u16 + 1, &own);
    made.cells.push(list);
    let own = made.add(own);
    let grid = made.add(grid(all));
    Frame::new(2, 0, [0; 4], 3).with(33, 2).with(35, own).with(43, grid)
}

fn some_file(random: &mut Random) -> Made {
    let mut made = Made::new(&some_text(random));
    let count = random.below(5) as u16;
    made.styles = (0..count).map(|n| some_style(random, FIRST_STYLE + n)).collect();
    made.numbers = vec![
        [level(1, 0, "", "."), level(0, 4, "(", ")")].concat(),
        level(2, random.of(&[8, 1, 0]), "- ", " -"),
    ];
    made.frame_styles.push(frame_style([INCH / 2, 0, 3000, 0xffff], random.below(64) as u8, 200));
    let texts: Vec<u16> = (0..1 + random.below(4)).map(|_| made.add(text(&some_text(random)))).collect();
    let part = (random.of(&[Some(&METAFILE[..]), None]), [0, 0, 9, random.of(&[0, 9])]);
    let picture = made.add(picture(drawing(&vec![part; random.below(4)])));
    for number in 1..1 + random.below(5) as u16 {
        let own = random.of(&[FIRST_GROUP, FIRST_GROUP, texts[0]]);
        let mut page = vec![Frame::page(own, random.of(&[number, 0, 7]), random.below(80))];
        page[0].0[0] = random.below(2) as u16;
        for _ in 0..random.below(6) {
            let top = random.below(11 * usize::from(INCH)) as u16;
            let edges = [random.of(&[0, INCH]), top, random.of(&[0, 6000]), top.saturating_add(700)];
            let mut frame = match random.below(4) {
                0 => some_table(random, &mut made),
                1 => Frame::new(2, 0, edges, picture).with(33, 1),
                _ => Frame::new(random.below(10) as u16, 0, edges, random.of(&texts)),
            };
            for at in [16, 18] {
                frame = frame.with(at, random.of(&[0, number])).with(at + 1, random.below(6) as u16);
            }
            page.push(frame);
        }
        made.pages.push(page);
    }
    made.pages.remove(0);
    made
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = some_file(&mut random).file();
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] = [&[0xff; 4], &[0; 4], &[1, 0], &[0xff, 0x7f], &[0x1c, 1, 0, 0x1c], &[7]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
