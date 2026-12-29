//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_core::{Error, Limits};
use docmeleon_packing::ole::Writer;
use docmeleon_starwriter::{File, open};
use docmeleon_testing::{Random, damage};
use made::{
    Made, above, all, at, band, behind, beside, borders, font, format, item, le16, le32, level, nodes, page,
    paragraph, range, record, rule, set, size, split, style, words,
};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// An attribute of characters or of a paragraph.
fn attribute(random: &mut Random) -> (u16, Vec<u8>) {
    let small = |random: &mut Random| random.below(3000) as i32 - 500;
    match random.below(14) {
        0 => (0x1000 + random.below(0x16) as u16, vec![random.below(20) as u8; 1 + random.below(6)]),
        1 => (0x1002, le16(&[random.below(20) as i32])),
        2 => (0x1006, font(random.of(&["Arial", "StarBats", ""]), random.below(80) as u8)),
        3 => (0x1007, le16(&[small(random), 100])),
        4 => (0x1014, behind(random.number() as u16, 0, 0)),
        5 => (0x4000 + random.below(13) as u16, vec![random.below(9) as u8; random.below(9)]),
        6 => (0x4005, [&[1][..], &le32(&[small(random)]), &[random.below(6) as u8, b',', b'.']].concat()),
        7 => (0x5003, beside(small(random), small(random), small(random))),
        8 => (0x5004, above(small(random), small(random))),
        9 => (0x5012, borders(small(random), &[(random.below(5) as u8, 20), (3, small(random))])),
        10 => (0x5005, [&[1][..], &le16(&[random.below(9) as i32, random.below(6) as i32])].concat()),
        11 => (0x5006, vec![random.below(7) as u8]),
        12 => (0x4009, words(random.of(&["Numbers", "", "Nobody"]))),
        _ => (0x5016, vec![1]),
    }
}

/// The nodes of a text.
fn text(random: &mut Random, version: u8, depth: usize) -> Vec<Vec<u8>> {
    let count = 1 + random.below(8 >> depth);
    (0..count).map(|_| node(random, version, depth)).collect()
}

fn node(random: &mut Random, version: u8, depth: usize) -> Vec<u8> {
    if depth < 3 && random.one_in(8) {
        let width = [all(0x5001, &size(random.below(3) as u8, random.below(5000) as i32, 300))];
        let line = |random: &mut Random| {
            let cells: Vec<u8> = (0..random.below(4))
                .flat_map(|at| {
                    let inside = nodes(version, &text(random, version, depth + 1));
                    let own = [format(b'f', &width), inside].concat();
                    split(b't', random.of(&[0, 0, 0x20, 0x40]), &le16(&[at as i32]), &own)
                })
                .collect();
            split(b'L', 0, &le16(&[9, 1]), &[format(b'f', &width), cells].concat())
        };
        let lines: Vec<u8> = (0..random.below(3)).flat_map(|_| line(random)).collect();
        return split(b'E', 0, &le16(&[1, 2]), &[format(b'f', &width), lines].concat());
    }
    if random.one_in(12) {
        let head = [words("Part"), words(""), vec![0, 0, 0]].concat();
        return record(b'I', &[head, nodes(version, &text(random, version, 3))].concat());
    }
    if random.one_in(12) {
        return split(b'G', 0x10, &[], &words(random.of(&["Pic1", "Pic2"])));
    }
    let words = random.of(&[&b"some words"[..], b"\xff\ta \xff\n", b"\xff", b"", b"\x01\x95 \xe4\xf6"]);
    let mut records = Vec::new();
    for _ in 0..random.below(4) {
        let (id, data) = attribute(random);
        let (from, to) = (random.below(9) as u16, random.below(12) as u16);
        records.push(random.of(&[set(&[all(id, &data)]), range(id, from, to, &data)]));
    }
    if random.one_in(3) {
        let data = match random.below(4) {
            0 if depth < 3 => [le16(&[1, 0]), nodes(version, &text(random, version, depth + 1))].concat(),
            1 if depth < 3 => frame(random, version, depth + 1),
            2 => [&le16(&[random.below(0x26) as i32])[..], &[random.below(4) as u8; 12]].concat(),
            _ => made::words("name"),
        };
        let id = random.of(&[0x3000, 0x3001, 0x3002, 0x3003, 0x3004, 0x2002, 0x2003]);
        records.push(at(id, random.below(5) as u16, &data));
    }
    if random.one_in(4) {
        let mark = |kind: u8, at: usize| record(b'K', &[kind, 0, 0, at as u8, 0]);
        records.extend([
            mark(0, random.below(5)),
            mark(1, random.below(9)),
            range(0x2000, 1, 4, &made::words("a")),
        ]);
    }
    if random.one_in(3) {
        let own = level(["", "."], "", (random.below(9) as u8, 0x95, random.below(4) as u8), [300, -300]);
        records.push(split(b'R', 0, &[2], &rule(&[own.clone(), own])[1..]));
        records.push(split(b'3', 0, &[random.below(4) as u8], &le16(&[1, 2, 3])));
        return item(0, random.of(&[0, 1, 2, 0x20]), "item", &records);
    }
    paragraph(random.below(6) as i32, words, &records)
}

fn frame(random: &mut Random, version: u8, depth: usize) -> Vec<u8> {
    let own = [
        all(0x5001, &size(1, 2000, random.below(3000) as i32)),
        all(0x5010, &[random.below(4) as u8, random.below(3) as u8, 0]),
        all(0x5007, &nodes(version, &text(random, version, depth))),
    ];
    format(random.of(b"llo"), &own)
}

/// A file with some of everything.
fn file(random: &mut Random) -> Made {
    let version = random.of(&[3, 4, 5]);
    let mut made = Made::new(version, text(random, version, 0));
    made.set = random.of(&[1, 1, 4, 10, 34, 0]);
    for name in ["Heading", "Strong", "Other"] {
        let own = |random: &mut Random| {
            let (id, data) = attribute(random);
            (id, random.below(3) as u16, data)
        };
        let mut style =
            style(name, random.of(&["Standard", "Other", "Heading"]), vec![own(random), own(random)]);
        style.family = if name == "Strong" { 1 } else { 2 };
        style.level = random.one_in(2).then_some(0);
        made.styles.push(style);
    }
    made.defaults = vec![(0x1006, 0, font("Arial", 1)), (0x4005, 0, vec![1, 0xe8, 3, 0, 0, 4, b',', b' '])];
    let head = band(version, (random.below(3) as u8, 500), [0, 200], &text(random, version, 2));
    let columns = [&[0; 13][..], &le16(&[2, 4000, 0, 0, 300, 0, 4000, 300, 0, 0, 0])].concat();
    let mut first = page("First", &[all(0x5008, &head), all(0x5015, &columns)]);
    (first.next, first.uses) = ("Standard", random.of(&[3, 1, 2, 0xc3]));
    made.pages.push(first);
    let own = level(["", "."], "", (4, 0, 2), [300, -300]);
    made.numberings = vec![("Numbers", vec![own.clone(), own.clone()])];
    made.headings = vec![own];
    made.before = vec![
        record(b'Y', &[&[1, 9, 0][..], &words("mine")].concat()),
        record(b'a', &record(b'B', &[&[0, 0][..], &words("mark")].concat())),
        record(b'F', &[vec![0], frame(random, version, 1)].concat()),
    ];
    made.info = Some(["Title", "Somebody", "", "", ""]);
    let picture = [&[0; 44][..], b"GIF89a"].concat();
    made.streams = vec![("EmbeddedPictures/Pic1", picture)];
    made
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let made = file(&mut random);
        let whole = made.bytes();
        open(&whole, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 8] = [
            b"\xff\xff",
            b"\0\0\0\0",
            b"T\x04\0\0",
            b"N\xff\xff\xff",
            b"\xff\xff\xff\x7f",
            b"S",
            b"A",
            b"\x01",
        ];
        // The streams one by one, or the file as a whole.
        let data = if random.one_in(4) {
            damage(&mut random, &whole, &pieces)
        } else {
            let mut ole = Writer::new([0; 16]);
            for (name, stream) in made.all() {
                let head = stream.len().min(54);
                let mut data = stream[..head].to_vec();
                data.extend(damage(&mut random, &stream[head..], &pieces));
                ole.add(name, if random.one_in(2) { data } else { stream });
            }
            ole.finish().unwrap()
        };
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_) | Error::NoText | Error::Protected | Error::NotThisFormat) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
