//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_chiwriter::{File, open};
use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};

mod made;

use made::{band, grid, main, new, old};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

const OLD_PIECES: [&str; 24] = [
    "word ",
    "a",
    " ",
    "\\ ",
    "\\ \\ \\ ",
    "\\.\\.",
    "\\[",
    "\\].",
    "\\\\",
    "\\1",
    "\\8p-~",
    "\\0&7ij",
    "\\9d",
    "\\!",
    "\\^",
    "\\@",
    "\\Fa",
    "\\A",
    "-\\A",
    "\\B",
    "\\_",
    "\\,",
    "\\/",
    "\u{e9}",
];

fn old_line(random: &mut Random) -> String {
    let start = random.of(&["", "", "", "\\+", "\\-", "\\^", "\\ \\ \\["]);
    let text: String = (0..random.below(9)).map(|_| random.of(&OLD_PIECES)).collect();
    let end = random.of(&["", " ", "\\,", "\\,"]);
    format!("{start}{text}{end}")
}

fn old_file(random: &mut Random) -> Vec<u8> {
    let names = ["STANDARD", "SMALL", "ITALIC", "LINEDRAW", "MATHI", "MATHII", "RUSS", "SCRIPT", "OTHER", ""];
    let fonts: Vec<(char, &str)> = (0..random.below(6))
        .map(|_| (random.of(&['1', '2', '8', '9', '0', '!', 'a']), random.of(&names)))
        .collect();
    let numbers: Vec<(&str, u32)> = (0..random.below(5))
        .map(|_| {
            let name = random.of(&["PL", "LM", "RM", "TM", "BM", "PS", "XX"]);
            (name, random.of(&[0, 1, 5, 20, 66, 132, 999, 5000]))
        })
        .collect();
    let mut lines = Vec::new();
    for _ in 0..random.below(4) {
        lines.push(random.of(&["\\HD", "\\FE", "\\F1", "\\H3", "\\S", "\\Na", "\\Nb"]).to_owned());
        lines.extend((0..random.below(4)).map(|_| old_line(random)));
        lines.push("\\=".into());
    }
    lines.extend((0..random.below(20)).map(|_| old_line(random)));
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    old(&fonts, &numbers, &lines)
}

const NEW_PIECES: [&str; 20] = [
    "word ",
    "a",
    " ",
    "(F 0)h",
    "(F 0)x",
    "(F 3)",
    "(F 8)p-",
    "(F 9)d",
    "(F 10)&7",
    "(F 77)?",
    "(S 2)2",
    "(S -2)i",
    "(S 0)",
    "(S 9)x",
    "(E L)\r\n",
    "(E H)",
    "\\h",
    "\\H",
    "\\(\\)\\\\",
    "\\c",
];

fn new_text(random: &mut Random, deep: usize) -> String {
    let mut text = String::new();
    for _ in 0..random.below(8) {
        if deep < 4 && random.one_in(6) {
            text += &match random.below(4) {
                0 => format!("(N (BLOCK (NPARS 1)(PAR (T {}))))", new_text(random, deep + 1)),
                1 => format!("(I (BLOCK (NPARS 1)(PAR (T {}))))", new_text(random, deep + 1)),
                _ => new_grid(random, deep + 1),
            };
        } else {
            text += random.of(&NEW_PIECES);
        }
    }
    text
}

fn new_grid(random: &mut Random, deep: usize) -> String {
    let names =
        ["tab", "Table", "Fraction", "Root", "Sum", "Integral", "Binomial", "TopStack", "Matrix", "Over{"];
    let (rows, count) = (random.below(4) + 1, random.below(4) + 1);
    let columns: Vec<(u32, char)> =
        (0..count).map(|_| (random.of(&[0, 1, 8, 30, 9999]), random.of(&['L', 'C', 'R', '?']))).collect();
    let marks = ["HNormalF", "VDoubleF", "Leftparen", "Right}", "Vrootbar", "Sum", "Top{", "--\\>", "Other"];
    let places = ["H 0", "H 1", "V 0", "V 1", "V 2", "V 99", "X"];
    let bands: String = (0..random.below(4))
        .map(|_| band(random.of(&marks), random.of(&places), random.below(3), random.below(5)))
        .collect();
    let cells: Vec<String> = (0..rows * count)
        .map(|_| match random.below(5) {
            0 => "\\c".into(),
            1 => format!("(MCELL C {})b", random.below(5)),
            _ => new_text(random, deep + 1),
        })
        .collect();
    let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
    grid(random.of(&names), rows, &columns, &bands, &cells)
}

fn new_file(random: &mut Random) -> Vec<u8> {
    let props =
        ["(STYLE A)", "(LFT 0.50 in)", "(INDENT -5 col)", "(ALIGN C)", "(ALIGN T)", "(ALIGN D)", "(SPACE 7)"];
    let paragraphs: Vec<String> = (0..random.below(8))
        .map(|_| {
            let said: String = (0..random.below(4)).map(|_| random.of(&props)).collect();
            format!("(PAR {said}(T {}))", new_text(random, 0))
        })
        .collect();
    let paragraphs: Vec<&str> = paragraphs.iter().map(String::as_str).collect();
    let header =
        format!("(HEADER {} (BLOCK (PAR (T {}))))", random.of(&["D", "E", "1", "2"]), new_text(random, 2));
    new(&["(STYLESHEET (STYLE (NAME A)(LNAME First)(PAR (ALIGN R))))", &header, &main(&paragraphs)])
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = if random.one_in(2) { old_file(&mut random) } else { new_file(&mut random) };
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 8] = [b"(BOX ", b")", b"(T ", b"\\", b"99999", b"\\]", b"\r\n", &[0xff; 4]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
