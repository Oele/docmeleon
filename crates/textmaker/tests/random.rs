//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use docmeleon_textmaker::{File, open};

mod made;

use made::{Cell, Drawing, Look, Made, Par, Row, Stand, Style, Thing, What, letters, made, metafile, png};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Mostly a small number, and at times any.
fn some(random: &mut Random, most: usize) -> u16 {
    if random.one_in(12) { random.of(&[0x7fff, 0x8000, 0xffff, 1000]) } else { random.below(most) as u16 }
}

fn some_text(random: &mut Random, made: &Made, objects: &mut usize) -> Vec<u16> {
    let mut text = Vec::new();
    for _ in 0..random.below(6) {
        match random.below(8) {
            0 => {
                let what = some(random, 38);
                text.extend(made.set(what, random.of(&[0, 1, 2, 7, 100, 0x8000, 0xffff])));
            }
            1 if *objects > 0 => {
                *objects -= 1;
                text.extend(made.object());
            }
            2 => {
                let kind = random.of(&[0, 1, 2, 6, 8, 11, 14, 18, 40]);
                let mut content = vec![kind];
                content.extend((0..random.of(&[0, 3, 12, 20, 500])).map(|_| random.below(90) as u16));
                text.extend(made.field(&content));
            }
            3 => text.push(random.of(&[4, 9, 10, 9, 5, 31])),
            4 if made.is_wide() => {
                text.extend(letters(random.of(&["漢字", "שלום", "\u{1d11e}x", "\u{f071}", "ё"])));
            }
            _ => text.extend(letters(random.of(&["a word ", "é", "x", "Some more words of a text. "]))),
        }
    }
    text
}

fn some_par(random: &mut Random, made: &Made, depth: usize) -> Par {
    let mut things = Vec::new();
    if depth < 3 && random.one_in(5) {
        things.extend((0..1 + random.below(2)).map(|_| some_thing(random, made, depth)));
    }
    let has_table = things.iter().any(|thing| matches!(thing.what, What::Table(_)));
    if has_table {
        things.retain(|thing| matches!(thing.what, What::Table(_)));
        things.truncate(1);
    }
    let mut left = things.len();
    let mut text = some_text(random, made, &mut left);
    text.extend((0..left).flat_map(|_| made.object()));
    Par { text, format: random.below(made.stands.len()) as u16, section: some(random, 3), things }
}

fn some_pars(random: &mut Random, made: &Made, most: usize, depth: usize) -> Vec<Par> {
    (0..random.below(most)).map(|_| some_par(random, made, depth)).collect()
}

fn some_thing(random: &mut Random, made: &Made, depth: usize) -> Thing {
    let text = |random: &mut Random| What::Text(some_pars(random, made, 4, depth + 1));
    let kind = match made.version {
        0 => random.below(5),
        1..=3 => random.below(8),
        _ => random.of(&[0, 1, 6, 8]),
    };
    let what = match kind {
        0 => text(random),
        1 => {
            let row = |random: &mut Random| Row {
                height: some(random, 500),
                cells: (0..random.below(4) as u16)
                    .map(|at| {
                        let look = some(random, 3);
                        let story = (!random.one_in(4)).then(|| some_pars(random, made, 3, depth + 1));
                        Cell { look, left: 1000 * at, width: 1000, story }
                    })
                    .collect(),
            };
            What::Table((0..random.below(4)).map(|_| row(random)).collect())
        }
        2 => What::Picture(random.of(&[png(), metafile(true), metafile(false), b"C:\\A.PCX".to_vec()])),
        3 => What::Line,
        4 => What::Box,
        5 => What::Group((0..random.below(3)).map(|_| some_thing(random, made, depth + 1)).collect()),
        6 => What::Rule,
        7 => What::Choices(random.of(&[vec![], vec!["one", "two"], vec![""]])),
        _ => What::Tick(random.of(&["", "yes"])),
    };
    let sides = std::array::from_fn(|_| some(random, 9000));
    Thing { sides, flags: random.of(&[0, 1, 2, 0x1040, 0x2040]), what }
}

fn some_file(random: &mut Random) -> Made {
    let mut made = made(random.below(7));
    for _ in 0..random.below(4) {
        made.looks.push(Look {
            font: some(random, 3),
            size: random.of(&[0, 100, -400, i16::MIN, i16::MAX]),
            bits: random.number() as u16,
            color: random.of(&[0, 5, 16, 0x200, 0x201, 0xffff]),
            raise: random.number() as i8,
            scale: random.number() as u8,
            capitals: random.of(&[0, 0, 75]),
            style: some(random, 3),
            language: random.of(&[0, 9, 1031, 1024, 0xffff]),
            others: [[some(random, 3), 200]; 2],
            other_bits: random.below(16) as u16,
        });
        made.stands.push(Stand {
            flags: random.number() as u16,
            level: some(random, 11),
            left: some(random, 900) as i16,
            right: some(random, 900) as i16,
            first: some(random, 900) as i16,
            above: some(random, 900),
            below: some(random, 900),
            lines: random.of(&[0, 100, 150, 0x8021, 0xffff]),
            style: some(random, 5),
            look: some(random, 5),
            tabs: some(random, 3),
            list: some(random, 4),
            borders: some(random, 3),
        });
        let style = |random: &mut Random| Style {
            name: random.of(&["", "One", "Heading 1", "Normal"]),
            based_on: some(random, 5),
            next: some(random, 5),
            bits: random.of(&[0, 0x2000]),
            format: some(random, 5),
            parts: random.number() as u32,
        };
        let styles = [style(random), style(random)];
        made.styles.push(styles[0]);
        made.letter_styles.push(styles[1]);
        let words = |random: &mut Random, count: usize| -> Vec<u16> {
            (0..count).map(|_| random.of(&[0, 1, 2, 5, 10, 0x100, 0x1ff, 0xffff])).collect()
        };
        made.tabs.push((some(random, 900), (0..random.below(4)).map(|_| [some(random, 5), 1000]).collect()));
        made.lists.push(words(random, 7));
        made.borders.push(words(random, 27));
        made.cells.push(words(random, 19));
        made.sections.push(words(random, 11));
        made.colors.push([random.below(3) as u8, 10, 200, 255]);
    }
    let text = some_pars(random, &made, 12, 0);
    made.text = text;
    let page = |random: &mut Random, made: &Made| {
        let things = (0..random.below(3)).map(|_| some_thing(random, made, 1)).collect();
        (some(random, 12), things)
    };
    made.pages = (0..random.below(4)).map(|_| page(random, &made)).collect();
    made.first_is_bare = random.one_in(2);
    made.masters = (0..random.below(3)).map(|_| page(random, &made).1).collect();
    if made.is_wide() {
        made.is_packed = random.one_in(2);
        made.pictures = vec![png(); random.below(3)];
        made.drawings = (0..random.below(4))
            .map(|_| Drawing {
                text: random.maybe(2, |random| some_pars(random, &made, 4, 1)),
                picture: random.below(4) as u32,
                words: random.of(&["", "WORDS\nin two"]),
                paragraph: random.maybe(2, |random| random.of(&[0, 1, 4, -1, i32::MAX])),
                page: random.of(&[0, 1, 2, -1, i32::MAX]),
                sides: std::array::from_fn(|_| random.of(&[0, 900, 5000, 15_000, i32::MIN, i32::MAX])),
            })
            .collect();
        made.on_masters = random.of(&[vec![], vec![0], vec![1, 700]]);
    }
    made
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = some_file(&mut random).file();
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 5] =
            [&[0xff; 4], &[0; 4], &[0, 0x80], &[0xff, 0xff, 0xff, 0x7f], &[1, 0, 2, 0, 3, 0]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
