//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_hangul::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{five, gif, longs, three, with, words};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const TEXTS: [&str; 6] = ["", "a", "한글 ", "word (1) ", "x\u{1}", "...."];
const NUMBERS: [i32; 9] = [-1, 0, 1, 2, 3, 100, 5000, i32::MAX, i32::MIN];

fn number(random: &mut Random) -> [u8; 4] {
    if random.one_in(3) {
        random.of(&NUMBERS).to_le_bytes()
    } else {
        (random.below(9000) as i32).to_le_bytes()
    }
}

/// Some bytes of a record of so many, most of them zero.
fn some(random: &mut Random, length: usize) -> Vec<u8> {
    let mut data = vec![0; length];
    for _ in 0..random.below(6) {
        let at = random.below(length.max(4) - 3);
        if let Some(place) = data.get_mut(at..at + 4) {
            place.copy_from_slice(&number(random));
        }
    }
    data
}

fn some_old_paras(random: &mut Random, depth: usize) -> Vec<three::Para> {
    (0..random.below(5)).map(|_| some_old_para(random, depth)).collect()
}

fn some_old_para(random: &mut Random, depth: usize) -> three::Para {
    let mut para = three::para(random.of(&TEXTS));
    if random.one_in(3) {
        let at = random.of(&[0, 2, 4, 6, 11, 14, 18, 172, 174, 180]);
        para = para.standing(&[(at, &number(random))]);
    }
    para.flags = random.of(&[0, 0, 0, 1, 2, 4, 64]);
    para.style = random.below(3) as u8;
    for _ in 0..random.below(5) {
        para = match random.below(14) {
            0 => para.look(200, 1, &[(random.of(&[2, 9, 16, 23]), &number(random))]),
            1 => para.tab(),
            2 => para.short(random.of(&[18, 19, 20, 21]), 4, &some(random, 4)),
            3 => para.short(28, 32, &some(random, 60)),
            4 => para.short(random.of(&[7, 8, 22, 23, 24, 25, 26, 30, 31]), 200, &[]).text("x"),
            5 => para.long(random.of(&[5, 6, 29]), &some(random, 60), &[]),
            6 | 7 if depth > 0 => {
                let head = some(random, 84);
                let cells: Vec<three::Cell> = (0..random.below(5) as u16)
                    .map(|n| {
                        let place = [n % 2 * 500, n / 2 * 300, 500 + n % 3 * 7, 300];
                        three::Cell { text: some_old_paras(random, depth - 1), ..three::cell(place, "") }
                    })
                    .collect();
                para.table(&[(0, &head[..80])], &cells)
            }
            8 | 9 => {
                let kind = random.below(5) as u8;
                let text = if depth > 0 { some_old_paras(random, depth - 1) } else { Vec::new() };
                let text = three::list(&text);
                let details = [longs(&[0, text.len() as i32]), text].concat();
                let object = with(vec![0; 124], &[(0, &longs(&[120])), (4, &[random.below(8) as u8])]);
                let drawing = [longs(&[24, 0, 1, 0, 0, 0, 0]), object, details].concat();
                let name = three::name("a.gif", 20);
                para.picture(&[(74, &[kind]), (83, &name), (42, &number(random))], &drawing, &[])
            }
            10 | 11 if depth > 0 => {
                let list = [some_old_paras(random, depth - 1)];
                match random.below(3) {
                    0 => para.long(16, &some(random, 10), &list),
                    1 => para.long(17, &some(random, 14), &list),
                    _ => para.long(15, &[0; 8], &list),
                }
            }
            12 => para.codes(&[random.number() as u16, random.number() as u16]),
            _ => para.text(random.of(&TEXTS)),
        };
    }
    para
}

fn some_old_file(random: &mut Random) -> Vec<u8> {
    let mut made = three::made(some_old_paras(random, 3));
    made.styles.push(("Other", three::look(300, 1, &[]), three::paras(&[(4, &number(random))])));
    made.tail.push((1, [three::name("a.gif", 32), gif(3, 3)].concat()));
    made.tail.push((3, vec![b'a'; 617 * random.below(3)]));
    made.is_packed = random.one_in(4);
    made.file()
}

fn some_list(random: &mut Random, head: Vec<u8>, depth: usize) -> Vec<five::Record> {
    let paras: Vec<five::Para> = (0..random.below(4)).map(|_| some_para(random, depth)).collect();
    five::list(head, &paras)
}

fn some_shape(random: &mut Random, is_outer: bool, depth: usize) -> five::Record {
    let size = [random.below(3000) as i32, random.below(3000) as i32];
    let (kind, inner) = match random.below(5) {
        0 | 1 => {
            let edges = [0, 0, random.below(900) as i32, random.below(900) as i32];
            ("$pic", vec![five::picture(edges, random.below(4) as u16)])
        }
        2 if depth > 0 => ("$con", vec![some_shape(random, false, depth - 1); random.below(3)]),
        3 if depth > 0 => ("$rec", some_list(random, vec![0; 16], depth - 1)),
        _ => (random.of(&["$lin", "$ole", "$ell"]), Vec::new()),
    };
    let tail = some(random, 60);
    five::shape(kind, is_outer, size, &tail, inner)
}

fn some_para(random: &mut Random, depth: usize) -> five::Para {
    let mut para = five::para(random.of(&TEXTS)).standing(random.below(8) as u16);
    para.breaks = random.of(&[0, 0, 0, 1, 2, 4, 8]);
    para.style = random.below(3) as u8;
    if random.one_in(6) {
        let kind = random.of(&[2u32, 0x10, 0x11, 0x12, 0x30]) << 24;
        para.marks =
            vec![[random.below(9) as u32, random.below(40) as u32, kind | 0xff]; 1 + random.below(2)];
    }
    for _ in 0..random.below(6) {
        para = match random.below(14) {
            0 => para.look(random.below(4) as u32),
            1 => para.code(random.of(&[4, 8, 9, 19, 22]), &[]),
            2 => {
                let (data, inner) = five::pages(random.below(64) as i32, random.below(3) as u16, &five::A4);
                para.control(2, "secd", &data, inner)
            }
            3 => {
                let name =
                    random.of(&["cold", "pgnp", "nwno", "atno", "pghd", "pgct", "tcps", "tdut", "zzzz"]);
                let data =
                    [words(&[random.below(9) as u16, random.number() as u16]), some(random, 20)].concat();
                para.control(21, name, &data, Vec::new())
            }
            4 | 5 if depth > 0 => {
                let (rows, columns) = (random.below(4) as u16, random.below(4) as u16);
                let mut cells = Vec::new();
                for at in 0..rows * columns {
                    let spans = random.of(&[1, 1, 1, 2]);
                    let head = five::cell([at % columns, at / columns, spans, 1], [900, 500], 0, 1);
                    cells.push(some_list(random, head, depth - 1));
                }
                let mut inner = five::table(random.below(8) as i32, rows, columns, cells);
                if random.one_in(4) {
                    let head = vec![random.below(4) as u8; 18];
                    let caption = some_list(random, head, depth - 1);
                    inner.splice(0..0, caption);
                }
                para.control(11, "tbl ", &five::object(random.number() as i32, 5, [900, 900], ""), inner)
            }
            6 | 7 => {
                let shape = some_shape(random, true, depth);
                para.control(
                    11,
                    "gso ",
                    &five::object(random.number() as i32, 5, [900, 700], "it"),
                    vec![shape],
                )
            }
            8 | 9 if depth > 0 => {
                let list = some_list(random, vec![0; 8], depth - 1);
                let (code, name) =
                    random.of(&[(16, "head"), (16, "foot"), (17, "fn  "), (17, "en  "), (15, "tcmt")]);
                para.control(code, name, &some(random, 12), list)
            }
            10 => {
                let command = [&[0; 5][..], &five::text("http\\://a.b;1;")].concat();
                para.control(3, random.of(&["%hlk", "%bmk", "%fmu", "%%me"]), &command, Vec::new())
            }
            11 => {
                let script = [longs(&[0]), five::text("a over b")].concat();
                let inner = vec![five::record(72, script, Vec::new())];
                para.control(11, "eqed", &five::object(1, 0, [9, 9], ""), inner)
            }
            _ => para.text(random.of(&TEXTS)),
        };
    }
    para
}

fn some_new_file(random: &mut Random) -> Vec<u8> {
    let mut paras = vec![five::first("start")];
    paras.extend((0..random.below(6)).map(|_| some_para(random, 3)));
    let mut made = five::made(&paras);
    for _ in 0..3 {
        let at = random.of(&[0, 14, 21, 28, 42, 46, 52, 60, 68]);
        made = made.with(5, five::look(1000, 1, &[(at, &number(random))]));
    }
    for head in [0, 1, 2, 2, 3, 3] {
        let bits = longs(&[head << 23 | (random.below(8) as i32) << 25 | (random.below(6) as i32) << 2]);
        let at = random.of(&[4, 12, 16, 28, 46, 50]);
        let list = words(&[random.below(3) as u16]);
        made = made.with(9, five::paras(&[(0, &bits), (at, &number(random)), (30, &list)]));
    }
    let levels: Vec<(u32, &str)> = (0..7)
        .map(|_| (random.below(16) as u32, random.of(&["^1.", "(^2)", "^n", "^3^", "", "x"])))
        .collect();
    let numbers = five::numbers(&levels, 1, &[random.of(&NUMBERS); 7]);
    let gradient =
        [&longs(&[4])[..], &[1], &longs(&[0, 0, 0, 0, random.of(&[0, 2, 3, i32::MAX]), 5, 6, 7])].concat();
    made = made
        .with(7, numbers)
        .with(8, [&[0; 12][..], &words(&[0x25e6]), &[0; 4]].concat())
        .with(4, five::fill([(1, 3, 0), (3, 90, 5), (0, 0, 0), (8, 1, -1)], &gradient))
        .with(2, [words(&[1, 1]), five::text("gif")].concat())
        .with(2, [words(&[0, 7]), five::text("gif")].concat())
        .with(10, [five::text("A"), five::text("B"), vec![0, 1], words(&[0, 1, 1])].concat());
    made.is_packed = random.one_in(4);
    let picture = gif(4, 4);
    made.streams.push(("BinData/BIN0001.gif", if made.is_packed { made::pack(&picture) } else { picture }));
    made.file()
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let is_old = random.one_in(2);
        let file = if is_old { some_old_file(&mut random) } else { some_new_file(&mut random) };
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 5] = [&[0xff; 4], &[0; 4], &[0, 0x80, 0x14], &[0xff, 0xff, 0xff, 0x7f], &[1, 0]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data, &limits) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
