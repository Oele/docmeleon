//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_ibmworks::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{BODY, FOOTER, HEADER, bitmap, file, font, fonts, object, paragraph, sized, stops, table};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const PIECES: [&[u8]; 14] = [
    b"word ",
    b"a",
    b"\t",
    b"\r",
    b"\n",
    b"\x06\x03\x06",
    b"\x06\x06",
    b"\x05\x05\x05",
    b"\x08\x02\x08",
    b"\x0babcd\x0b",
    b"\x0e",
    b"\x10",
    b"p\xfdi\x82",
    b"\x01",
];

fn some_text(random: &mut Random) -> Vec<u8> {
    (0..random.below(8)).flat_map(|_| random.of(&PIECES).to_vec()).collect()
}

fn some_record(random: &mut Random) -> Vec<u8> {
    const SOME: [i16; 9] = [-1, 0, 1, 2, 3, 720, -720, i16::MAX, i16::MIN];
    let edges = std::array::from_fn(|_| random.of(&[0, 60, -60, 9360, 13_000, i32::MAX, i32::MIN]));
    let page = random.of(&[0, 1, 2, u16::MAX]);
    match random.below(8) {
        0..5 => {
            let mut head = std::array::from_fn(|_| random.of(&SOME));
            let has_stops = random.one_in(3);
            head[4] = has_stops.into();
            let text = some_text(random);
            let mut data = paragraph(random.of(&[BODY, BODY, BODY, HEADER, FOOTER]), head, &text);
            if has_stops {
                let count = random.of(&[0, 1, 5, 20]);
                data.extend(stops(
                    &(0..count).map(|_| (random.of(&[0, 1, 2, 3, 9]), random.of(&SOME))).collect::<Vec<_>>(),
                ));
            }
            data
        }
        5 => object(12, random.one_in(2), page, edges, &sized(&bitmap())),
        6 => {
            let kind = random.of(&[1, 2, 13, 14]);
            let text = some_text(random);
            let more = match kind {
                13 => sized(&text),
                14 => [font(7, "Courier", 12, 0), sized(&text)].concat(),
                _ => Vec::new(),
            };
            object(kind, false, page, edges, &more)
        }
        _ => {
            let texts: Vec<Vec<u8>> = (0..6).map(|_| some_text(random)).collect();
            let cells: Vec<&[u8]> = texts.iter().map(Vec::as_slice).collect();
            let columns = random.of(&[1, 2, 3]);
            let rows: Vec<(i32, &[&[u8]])> = cells.chunks_exact(columns).map(|row| (edges[1], row)).collect();
            table(page, edges, &edges[..columns], &rows, random.of(&[1, 3, 99]))
        }
    }
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let records: Vec<_> = (0..random.below(9)).map(|_| some_record(&mut random)).collect();
        let file = file(&records, &fonts(), random.of(&[0, 1, 3, u16::MAX]));
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 5] = [&[0xff; 4], &[0; 4], &[0xfd, 0xff], &[0xff, 0xff, 0xff, 0x7f], &[1, 0]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
