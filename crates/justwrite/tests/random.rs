//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_justwrite::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{
    Doc, FIELD, FRAME, LINE, PAGE, SECTION, STAMP, USUAL, Words, format, frame, frames, names, of, outline,
    picture, section, table,
};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

fn some_words(random: &mut Random) -> Words {
    let some = |random: &mut Random| random.of(&[0, 1, 1, 2, 3, 5, 6, 7, 8, 9, 4000, u16::MAX]);
    let mut words = Words::new(random.of(&[1, 1, 1, 3, 9]), random.of(&[1, 2, 7]));
    for _ in 0..random.below(12) {
        let texts: [&[u8]; 6] = [b"word ", b"\xee\xe5\xf2 ", b"a", b"\x05", b"\t\x01", &[b'x'; 300]];
        words = match random.below(9) {
            0..=2 => words.say(random.of(&texts)),
            3 => words.end(some(random)),
            4 => words.on(random.of(&[LINE, PAGE, SECTION]), some(random)).say(b"\r"),
            5 => words.on(0x40 + random.below(32) as u8, some(random)).say(b"\r"),
            6 => words.thing(random.of(&[FRAME, FIELD, STAMP]), some(random)),
            7 => words.on(random.below(128) as u8, some(random)),
            _ => words.on(0x22 + random.below(8) as u8, some(random)),
        };
    }
    words
}

fn some_doc(random: &mut Random, id: u16) -> Doc {
    let mut doc = Doc::new(id, some_words(random));
    let any = |random: &mut Random| random.of(&[0, 1, 2, 3, 4, 13, 720, u16::MAX]);
    doc.kind = random.of(&[1, 2, 3, 5, 8]);
    for number in 3..9 {
        let object = match random.below(6) {
            0 => section(any(random), any(random), any(random), any(random), 2, [any(random), any(random)]),
            1 => outline(&[(any(random), 1, any(random), any(random), any(random), 2, any(random) as u8); 7]),
            2 => names(&[b"First", b"", b"Last"]),
            3 => frames(&[any(random), 5, 6, any(random)]),
            _ => frame(random.of(&[1, 9, 10, 11]), any(random), [any(random), any(random)]),
        };
        doc.objects.push((number, object));
    }
    let indents = [0; 3].map(|_: i16| random.of(&[0, 0, 360, -180, i16::MIN, i16::MAX]));
    let bits = random.of(&[USUAL, USUAL | 1, USUAL | 3, 0, 0xff]);
    doc.formats.push((2, format(bits, indents, [1, 255, 3], &[any(random), 0x3c76, any(random)])));
    doc.pages = (0..random.below(4) as u16)
        .map(|at| [at + 1, any(random), any(random), random.of(&[3, 4, 5, 6])])
        .collect();
    doc.piece = random.of(&[4080, 7]);
    doc
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let docs: Vec<Doc> = (1..=1 + random.below(4) as u16).map(|id| some_doc(&mut random, id)).collect();
        let mut others = picture(2, [2000, 900], [180, 0, 0, 9], &[40; 90]);
        let cells: &[(u8, &[u8])] = &[(4, b"Place"), (2, b"")];
        others.extend(table(3, &[288, 1288, random.of(&[2000, 0])], &[(700, cells), (0, cells)]));
        let file = of(&docs.iter().collect::<Vec<_>>(), &others);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 5] =
            [&[0xff; 4], &[0; 4], &[0xee, 0xff, 0xff, 0x7f], &[0x5a, 0xfe, 0xf0, 0x0d], &[6, 1, 5, 0]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            // Without any document there is nothing to read.
            Ok(_) | Err(Error::Limit(_) | Error::NoText) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
