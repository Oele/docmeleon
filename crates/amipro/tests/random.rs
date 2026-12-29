//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_amipro::{File, open};
use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};
use made::{
    FREE, IN_TEXT, Made, Sheet, Style, frame, layout, picture, section, sheet, snapshot, style, table,
};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Pieces that mean something in a text.
const PIECES: [&str; 44] = [
    "word ",
    "a",
    "\t",
    "\n",
    "\n\n",
    "\n\n",
    "@Other@",
    "@Nobody@",
    "@@",
    "<<",
    ">>",
    "<;>",
    "<[>",
    "</R>",
    "<\\i>",
    "<*0>",
    "<*:>",
    "<+!>",
    "<-!>",
    "<+)>",
    "<+->",
    "<+A>",
    "<+B>",
    "<:f480,2Symbol,255,0,0>",
    "<:f>",
    "<:S+-2>",
    "<:I100,200,50,30>",
    "<:R1,1,1,5000,>",
    "<:p<* >>",
    "<:p<\\ >Two>",
    "<:c>",
    "<:t0>",
    "<:A0>",
    "<:A1>",
    "<:P12,1,p. >",
    "<:Zspot>",
    "<:Z~spot>",
    "<:X3,0;NumPages>",
    "<:X~3,0;NumPages>",
    "<:X8,0;Index \"a\"#\"\" #>",
    "<:MNAME>",
    "<:M>",
    "<:Dc>",
    "<:O+x>",
];

fn text(random: &mut Random, depth: usize) -> String {
    let mut text = String::new();
    for _ in 0..random.below(60 >> depth) {
        text += random.of(&PIECES);
        if depth < 3 && random.one_in(25) {
            // A text within this one.
            text += random.of(&["<:F\n", "<:H<*#>\n", "<:h<*,>\n", "<:N\n"]);
            text += &self::text(random, depth + 1);
            text += "\n\n>\n";
        }
    }
    text
}

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut made = Made::new(&text(random, 0));
    made.line_end = random.of(&["\r\n", "\r\n", "\n", "\r"]);
    made.head.push(section(
        0,
        "charset",
        &["82", random.of(&["ANSI (Windows)", "SHIFTJIS (Windows)", "CP 1250"])],
    ));
    made.head.push(section(0, "lang", &[random.below(30)]));
    made.head.push(section(0, "desc", &["About it", "a", "", "", "", "800000000"]));
    made.head.push(section(0, "fopts", &[random.below(8), random.below(5)]));
    let words = random.of(&["<*:>.", "<*0>", "", "<*:>.<*=>)"]);
    let small = |random: &mut Random| random.below(1500) as i32 - 100;
    made.styles.push(Style {
        looks: random.number() as u32,
        color: random.number() as u32,
        alignment: [random.below(600) as i32, 1, small(random), small(random), small(random)],
        spacing: [random.below(16) as i32, small(random), 1, small(random), small(random), 1, 100],
        breaks: random.below(512) as u32,
        lines: [
            random.below(32) as i32,
            0,
            1,
            0,
            1,
            random.below(14) as i32,
            random.below(14) as i32,
            20,
            20,
            1,
        ],
        leading: (
            random.below(19) as i32,
            random.below(11) as i32,
            words,
            [360, 1, 0, 0, random.below(32) as i32],
        ),
        next: random.of(&["Body Text", "Nobody", "Other"]),
        tabs: vec![(random.below(6) as u32, 2000), (0x8002, 1000)],
        ..style("Other")
    });
    let columns = vec![([1440, 5760], vec![(1, 2880)]), ([6480, 10800], Vec::new())];
    let two = Sheet { options: random.below(8) as i32, columns, ..sheet() };
    let bands = ["Head\t<:Pi2,1,>\n\n", "\n\n", "<:P13,7,a>\n\n"]
        .map(|text| [("hrght", text), ("flft", text)].to_vec());
    let bands = random.of(&bands);
    let left = random.one_in(2).then(sheet);
    made.layouts.push(layout("Two", 0x200 << random.below(5), &two, left.as_ref(), &bands));
    let name = |random: &mut Random| random.of(&["Standard", "Two", "Nobody"]);
    made.pages = (1..=random.below(4)).map(|page| (page * 5, name(random))).collect();

    let cells = [
        ("0 0 384 1 2 0 0 1 1 0 0 0", "Both", ""),
        ("0 2 576 0 0 11 4371 1 1 255 0 0", "<:F\nin a cell\n\n>\n", "6+6"),
        ("1 0 384 9 9 0 0 1 1 0 0 0", "@Other@a\n\nb", ""),
        ("1 2 0 0 0 0 0 0 0 0 1 0", "", ""),
    ];
    let edges = [1440, random.below(15000) as i32, 9000, 9000];
    let own = text(random, 1);
    made.frames = vec![
        frame(1, FREE, edges, 3, &[picture(3, [1000, 1000])]),
        frame(
            1,
            IN_TEXT,
            edges,
            2,
            &[table("2 3 300 20 2000 100 1", &["1 500 20"], &["2 3000 100"], &cells)],
        ),
        frame(random.below(4) as u32, FREE | 0x100, edges, 1, &[made::text(&(own + "\n\n"))]),
        frame(1, random.of(&[IN_TEXT, FREE]), edges, 4, &[picture(4, [20000, 1000])]),
    ];
    made.objects = vec![
        (3, ".sdw", b"SM\x02\x01 a drawing".to_vec(), snapshot(32, 16)),
        (4, ".bmp", b"BM not much of a picture".to_vec(), Vec::new()),
    ];
    made.bytes()
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 14] = [
            b"\r\n",
            b"\r\n\r\n",
            b"\t",
            b"[txt]\r\n",
            b"\t[tbl]\r\n",
            b">\r\n",
            b"<:",
            b"<",
            b">",
            b"@",
            b"99999999999",
            b"-1",
            b"65535",
            b"<:F\r\n",
        ];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_) | Error::NoText) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
