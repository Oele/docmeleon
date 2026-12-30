//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_appleworksgs::{File, open};
use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};

use made::{Text, file, first, ruler};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

fn byte(random: &mut Random) -> u8 {
    random.below(256) as u8
}

fn paragraph(random: &mut Random) -> Vec<u8> {
    let font = random.of(&[3, 20, 21, 0xfffe, 0x4001, 0x7000, 99]);
    let mut data = first(font, byte(random), byte(random), byte(random) & 15);
    for _ in 0..random.below(9) {
        match random.below(6) {
            0 => data.extend([1, byte(random), random.of(&[0, 0xff, 0x40])]),
            1 => data.extend([random.of(&[2, 3, 4]), byte(random)]),
            2 => data.push(random.of(&[5, 6, 7, 9, 9, 9, 8, 0])),
            _ => data.extend(random.of(&[&b"one"[..], b" ", b"\x8e\xff", b"two three"])),
        }
    }
    data.push(b'\r');
    data
}

fn text(random: &mut Random) -> Text {
    let count = 1 + random.below(4);
    let side = |random: &mut Random| random.of(&[0, 40, 40, 60, 560, 600, -1, i16::MIN, i16::MAX]);
    let rulers = (0..count).map(|_| {
        let sides = [side(random), side(random), side(random)];
        let tabs: Vec<(i16, i16)> =
            (0..random.below(11)).map(|_| (side(random), random.of(&[0, 1, -1]))).collect();
        ruler(u16::from(byte(random)), sides, &tabs)
    });
    let rulers = rulers.collect();
    let mut paragraphs: Vec<_> = (0..random.below(8))
        .map(|_| (!random.one_in(6)).then(|| (random.below(count) as u16, paragraph(random))))
        .collect();
    paragraphs.push(Some((count as u16 - 1, paragraph(random))));
    Text { rulers, paragraphs, in_block: 1 + random.below(4) }
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let [body, header, footer] = [0; 3].map(|_: u8| text(&mut random));
        let bands = [header, footer].map(|text| random.one_in(2).then_some(text));
        let whole = file(&body, bands[0].as_ref(), bands[1].as_ref());
        open(&whole, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 4] = [b"\xff\xff", b"\0\0\0", b"\x01", b"\r"];
        let data = damage(&mut random, &whole, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
