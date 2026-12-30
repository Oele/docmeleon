//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

use docmeleon_core::{Error, Limits};
use docmeleon_dagesh::{File, open};
use docmeleon_testing::{Random, damage};

mod made;

use made::{HEAD, START, STYLES, bitmap, bytes, metafile, packed, picture};

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// Whole pieces of a text, and tags that open and close something, in an order that need not make sense.
const PIECES: [&str; 74] = [
    "<P>",
    "<P>",
    "<RP>",
    "<LP>",
    "<NP>",
    "</P>",
    "</P>",
    "</P>",
    "some words \r\nof text ",
    "one\r\ntwo\\~\\-\\_\\<\\\\",
    "\t",
    "שלום )א( 12",
    "<NL>",
    "<PB>",
    "<CB>",
    "<B>",
    "</B>",
    "<B X /B>",
    "<I X I>",
    "<U>",
    "<S>",
    "<H>",
    "<FT 2>",
    "<FT 3>",
    "<FT NONE 1>",
    "<FT 99>",
    "<SZ 10.5>",
    "<SZ -1>",
    "<COLORF RED>",
    "<COLORB LTGRAY>",
    "<POS 3>",
    "<EXPAND 2>",
    "<LANG 0x4f1b4a00>",
    "<LANG 0x0 0xae160304>",
    "<L>",
    "<R>",
    "<DIRN DIRA>",
    "<AC>",
    "<AJ>",
    "<AN AS>",
    "<IL 1>",
    "<IR 99999999>",
    "<IFL -0.5>",
    "<DPL 10>",
    "<BORD 15 1 1 RED>",
    "<BORD 15 1>",
    "<TB0><TBL 1><TBR 3><TBB 2>",
    "<TBX>",
    "<M NormalPar>",
    "<M H1>",
    "<M _NOP>",
    "<M _NOC>",
    "<M Own>",
    "<HYPERLINK URL http://example.org/>",
    "</HYPERLINK>",
    "<FLD PGNO 1>",
    "<FLD DATE 14>",
    "<FLD DATA NAME>",
    "<FLD HR SIZE 5>",
    "<FLD ANCHOR \"here\">",
    "<FLD EDITBOX NAME \"x\">",
    "<PNM dots><PNLEVEL 1>",
    "<PNM numbers>",
    "<PNLAST>",
    "<T><ROW><ROWHGHT 20 20><CLMARG 1 1 0.1 0.1><CLCOLOR RED 80><CLBRDR 15 1 1 BLACK><CELLW 2><CELLW 1>",
    "<RT><ROW><CELLW 1>",
    "<CELL>",
    "</CELL>",
    "</ROW>",
    "</T>",
    "</SECT><SECT><SXCOLS 2><SXCOLW 1 3><SXCOLW 2 2><SXBCONT>",
    "<HDR A>",
    "<FTR F>",
    "</HDR A>",
];

fn some_file(random: &mut Random) -> Vec<u8> {
    let start = if random.one_in(9) { START.replace("Accent", "Dagesh") } else { START.to_owned() };
    let mut file = bytes(&format!("{start}<FILEFORMAT 0 4>\r\n{HEAD}{STYLES}"));
    if random.one_in(2) {
        file.extend(
            b"<DMP Own><RP><M Other><AS><TB0><TBL 1><TBR 2></DM><DMP Other><P><M Own><SZ 20></DM>\r\n",
        );
        file.extend(b"<DMPN dots><PNLEVELDEF 1><PNBLT><PNF 3><PNFS 18><PNTXTB l><PNSP 0.13></DM>");
        file.extend(b"<DMPN numbers><PNUCRM><PNTXTA .><PNSP 0.4><PNMINSPACE 0.1></DM>");
    }
    file.extend(b"<SECT>");
    for _ in 0..random.below(60) {
        match random.below(40) {
            0 => file.extend(picture(&metafile())),
            1 => file.extend(bitmap()),
            _ => file.extend(bytes(random.of(&PIECES))),
        }
    }
    if random.one_in(3) { packed(&file) } else { file }
}

#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let file = some_file(&mut random);
        open(&file, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 6] = [b"<", b">", b"\"", b"<P>", b"<T><ROW><CELLW 1><CELL>", &[0xff; 4]];
        let data = damage(&mut random, &file, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_) | Error::NoText | Error::UnsupportedVersion) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
