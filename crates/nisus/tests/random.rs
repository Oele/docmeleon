//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_nisus::{File, open};
use docmeleon_testing::{Random, damage, mac_binary, resource_fork};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Pieces that mean something in a text. The signs that the program works out are among them.
const PIECES: [&[u8]; 18] = [
    b"word ",
    b"a",
    b"\r",
    b"\r",
    b"\t",
    b"\xca",
    b"\x0b",
    b"\x0c",
    b"\x0c\r",
    b"\n",
    b"\x01",
    b"\x0f",
    b"\x10",
    b"\x11",
    b"\x12",
    b"\x1c",
    b"\x1d",
    b"\x82\xb1",
];

/// Numbers in a row, each of two bytes.
fn words(numbers: &[u16]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_be_bytes()).collect()
}

/// A text, and a place in it for each of the runs of its looks.
fn story(random: &mut Random, pieces: usize) -> (Vec<u8>, Vec<u8>, u16) {
    let (mut text, mut runs) = (Vec::new(), Vec::new());
    let (mut paragraph, mut word, mut letter) = (0, 0, 0);
    for _ in 0..random.below(pieces) {
        let piece = random.of(&PIECES);
        if random.one_in(3) || piece[0] < 0x20 {
            runs.extend(words(&[0, paragraph, word, letter, random.below(9) as u16]));
        }
        for &byte in piece {
            match byte {
                b'\r' => (paragraph, word, letter) = (paragraph + 1, 0, 0),
                b' ' | b'\t' => (word, letter) = (word + 1, 0),
                _ => letter += 1,
            }
        }
        text.extend(piece);
    }
    (text, runs, paragraph + 1)
}

/// The table of looks. The last ones are for the signs.
fn looks(random: &mut Random) -> Vec<u8> {
    let mut looks = Vec::new();
    for at in 0..9_u16 {
        let mut look = vec![0; 98];
        let font = random.of(&[0, 3, 20, 23, 0x4000, 0x4600, 0x4800, 0x5658, 0xff00, 0xff01, 0xfeff]);
        let colour = random.of(&[0, 1, 5, 7, 0xffff]);
        let more = random.below(0x8000) as u16;
        look[..16].copy_from_slice(&words(&[3000, font, 12, random.below(128) as u16, more, 0, 0, colour]));
        look[26..34].copy_from_slice(&words(&[random.below(2) as u16, 0, random.below(2) as u16, 1]));
        look[70..74].copy_from_slice(&random.of(&[[0xff; 4], [0, 0, 0, at as u8]]));
        look[90..98].copy_from_slice(&words(&[0, 0, random.below(90) as u16, random.below(90) as u16]));
        looks.extend(look);
    }
    looks
}

fn rulers(random: &mut Random, paragraphs: u16) -> Vec<u8> {
    let mut rulers = Vec::new();
    for paragraph in 0..paragraphs {
        if !random.one_in(3) {
            continue;
        }
        let tabs = random.below(3) as u16;
        let mut ruler = words(&[0, paragraph, 0, 68 + 8 * tabs]);
        for _ in 0..12 {
            ruler.extend(words(&[random.of(&[0, 0, 1, 2, 72, 500, 0xffff])]));
        }
        ruler.extend([random.below(3) as u8, 0]);
        ruler.resize(62, 0);
        ruler.extend(words(&[tabs]));
        for _ in 0..tabs {
            ruler.extend(words(&[random.below(600) as u16, 0, random.below(0x500) as u16, 0]));
        }
        ruler.extend(b"\x01R\0\0");
        rulers.extend(ruler);
    }
    rulers
}

/// The list of what is worked out.
fn variables(random: &mut Random) -> Vec<u8> {
    let mut list = words(&[1, 16, 0, 0, 0x7fff, 0xfedf, 0, 16]);
    for _ in 0..random.below(9) {
        list.extend(words(&[2, 16, 0, 0, 0, random.of(&[1, 2, 5, 6]), 0, 1]));
        for (number, value) in [(9, random.below(17) as u8), (5, random.below(6) as u8)] {
            list.extend(words(&[3, 12, 0, 2, 0, number]));
            list.extend([0, value, 0, 0]);
        }
        if random.one_in(2) {
            list.extend(words(&[3, 12, 0, 4, 0, 10]));
            list.extend([3, random.below(18) as u8, b'.', random.below(18) as u8, 0, 0]);
        }
    }
    list
}

/// Headers, footers and notes, of which each has the next paragraphs of its text.
fn entries(random: &mut Random, len: usize, paragraphs: u16, ends: u16) -> Vec<u8> {
    let mut all = Vec::new();
    for end in 1..=ends {
        if random.one_in(2) {
            let mut entry = words(&[0, random.below(paragraphs.into()) as u16, 0, end]);
            entry.extend(words(&[random.below(16) as u16, 12]));
            entry.resize(len, 0);
            all.extend(entry);
        }
    }
    all
}

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let (body, runs, paragraphs) = story(random, 90);
    let text = [&b"A text that starts well. ".repeat(4)[..], b"\r", &body].concat();
    let (bands, band_runs, band_count) = story(random, 20);
    let (notes, note_runs, note_count) = story(random, 20);
    let mut layout = vec![0; 162];
    layout[14..22].copy_from_slice(&words(&[72, 72, 700, 500]));
    layout[22..30].copy_from_slice(&words(&[72, 72, 700, random.of(&[0, 300, 500])]));
    layout[36..40].copy_from_slice(&words(&[random.of(&[0, 1, 2, 0xffff]), 12]));
    layout[88..96].copy_from_slice(&words(&[0, 0, 792, 612]));
    let picture = words(&[13, 0, 0, random.below(200) as u16, random.below(200) as u16, 0x1101, 0xff00]);
    let mut marks = Vec::new();
    for end in [0, 0xffff] {
        marks.extend(words(&[0, random.below(paragraphs.into()) as u16, 0, random.below(9) as u16, end]));
        marks.extend(b"\x01M");
    }
    let mut placed = words(&[0, random.below(paragraphs.into()) as u16, 0, 0, 50, 60]);
    placed.extend(words(&[3000]));
    let mut named = vec![0; 2 * 58];
    named[..14].copy_from_slice(&words(&[20, 12, 1, 0, 0, 0, random.below(3) as u16]));
    named[58 + 12..58 + 14].copy_from_slice(&words(&[random.below(3) as u16]));
    let mut old_rulers = words(&[0, 0, 0x0c, 1]);
    old_rulers.extend(words(&[0, 0, 0x4000, 36, 0, 0, 0x0100, 90]));
    let resources: Vec<(&[u8; 4], u16, Vec<u8>)> = vec![
        (b"FRMT", 1003, runs),
        (b"FTAB", 1003, looks(random)),
        (b"FTA2", 1003, vec![0x55; 9 * 12]),
        (b"FLST", 1003, b"\0\x14\x05Times\x46\x00\x01G".to_vec()),
        (b"VARI", 1003, variables(random)),
        (b"RULE", 1003, rulers(random, paragraphs)),
        (b"RULE", 1004, rulers(random, 3)),
        (b"RLRS", 1003, old_rulers),
        (b"HFTX", 1003, bands),
        (b"HFRM", 1003, band_runs),
        (b"HVAR", 1003, variables(random)),
        (b"HF  ", 1003, entries(random, 32, paragraphs, band_count)),
        (b"FNTX", 1003, notes),
        (b"FFRM", 1003, note_runs),
        (b"FOOT", 1003, entries(random, 36, paragraphs, note_count)),
        (b"DSPL", 1003, variables(random)),
        (b"CNTR", 1003, words(&[0, 1, 0, 14, 0, random.below(paragraphs.into()) as u16, 0, 0])),
        (b"VRS ", 1003, variables(random)),
        (b"MARK", 1003, marks),
        (b"STYL", 1003, named),
        (b"STNM", 1003, b"\0\x02\x01S\0\x02\x01T".to_vec()),
        (b"PICD", 1003, placed),
        (b"PICT", 3000, picture.clone()),
        (b"PICT", 20_001, picture),
        (b"PGLY", 128, layout),
        (b"odLN", 128, (text.len() as u32).to_be_bytes().to_vec()),
    ];
    let kept: Vec<_> = resources.iter().filter(|_| !random.one_in(8)).collect();
    let kept: Vec<_> = kept.iter().map(|(kind, number, data)| (*kind, *number, &data[..])).collect();
    mac_binary(&random.of(&[*b"TEXTNISI", *b"STATNISI"]), &text, &resource_fork(&kept))
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 9] =
            [b"\r", b"\x1c", b"\x0c", b"FRMT", b"RULE", b"HF  ", &[0, 1], &[0, 0x80], &[0xff; 4]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_) | Error::NotThisFormat) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
