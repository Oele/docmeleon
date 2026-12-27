//! Random documents, and files that are damaged at random. `DOCMELEON_SEEDS` sets how many, from which seed on
//! `DOCMELEON_FROM` does.

use std::panic::{AssertUnwindSafe, catch_unwind};

use docmeleon_core::{Color, Error, Length, Limits};
use docmeleon_rtf::{File, open, save};
use docmeleon_testing::{Has, Random, damage, document, look};
use docmeleon_text::*;

const HAS: Has = Has { nested_tables: true, notes: true, today: false };

/// Things that mean something, where they do not belong.
const PIECES: &[&[u8]] = &[
    b"{",
    b"}",
    b"}}",
    b"\\par ",
    b"\\cell ",
    b"\\row ",
    b"\\trowd",
    b"\\cellx100 ",
    b"\\intbl",
    b"\\itap3 ",
    b"\\nestcell ",
    b"\\nestrow ",
    b"\\sect ",
    b"\\sectd",
    b"\\pard",
    b"\\plain",
    b"\\bin20 ",
    b"\\u8364?",
    b"\\u-10179?",
    b"\\uc3 ",
    b"\\'8",
    b"\\'e9",
    b"\\*",
    b"{\\field",
    b"{\\fldrslt ",
    b"{\\*\\fldinst PAGE}",
    b"{\\footnote ",
    b"\\chftn ",
    b"{\\header ",
    b"{\\pict\\pngblip 00ff}",
    b"{\\stylesheet{\\s1\\sbasedon1 x;}}",
    b"\\s1 ",
    b"\\cs2 ",
    b"\\f9 ",
    b"\\deleted ",
    b"\\clmrg",
    b"\\li-2147483648 ",
    b"\\fs99999999999 ",
    b"\\cf77 ",
    b"{\\shp{\\*\\shpinst{\\shptxt a\\par}}}",
    b"{\\upr{a}{\\*\\ud b}}",
    b"\\sl0",
    b"\\sl-7\\slmult1 ",
    b"\\trrh-5 ",
    b"\\tx700 ",
    b"\\paperw1 ",
    b"\\up0 ",
    b"{\\object{\\result a}}",
    b"\\htmautsp ",
    b"\\posx-7 ",
    b"\\absw2147483647 ",
    b"\\sbauto1 ",
    b"\\colno1 ",
    b"\\cols2\\colno1\\colw300\\colno2\\colw200 ",
    b"\\cols2 ",
    b"\\pgnlcrm ",
    b"\\ftnrstpg ",
    b"\\sftnrestart\\sftnnruc ",
    b"\\sftnnar\\sftnstart1 ",
    b"\\saftnnar\\saftnstart5 ",
    b"\\brdrt ",
    b"{\\*\\moMath ",
    b"{\\plain \\*\\cs1 ",
    b"{\\*\\cs1 ",
    b"\\tposx100 ",
    b"{\\field{\\*\\fldinst SYMBOL 176 \\\\f \"Symbol\" \\\\s 10}{\\fldrslt}}",
    b"{\\*\\moMathPara ",
    b"{\\mf{\\mnum a}{\\mden ",
    b"{\\mr b}",
    b"{\\mr\\v b}",
    b"{\\mr{\\pict\\pngblip 00ff}",
    b"\\hyphauto1 ",
    b"\\hyphcaps0\\hyphconsec2 ",
    b"\\hyphpar0 ",
    b"{\\mm{\\mmr{\\me ",
    b"{\\*\\generator LibreOffice;}",
    b"{\\stylesheet{\\s1\\box\\brdrs\\sbauto1\\hyphpar0 a;}{\\s2\\sbasedon1 b;}{\\s3\\sbasedon2\\brdrt\\hyphpar1 c;}}",
    b"\\pard\\s2 ",
    b"\\pard\\s3 ",
    b"{\\super 1, 1{\\footnote {\\super 1} ",
    b"{\\super *{\\footnote ",
    b"\\box ",
    b"\\brdrs ",
    b"\\brdrcf1 ",
    b"\\cbpat1 ",
    b"\\loch\\af1\\dbch\\f0 ",
];

fn plain() -> (CharProps, ParaProps) {
    let zero = Some(Length::ZERO);
    let chars = CharProps {
        size: Some(Length::points(12)),
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        outline: Some(false),
        shadow: Some(false),
        capitals: Some(Capitals::None),
        hidden: Some(false),
        color: Some(Color::Auto),
        background: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: zero,
        ..CharProps::default()
    };
    let paras = ParaProps {
        alignment: Some(Alignment::Left),
        left: zero,
        right: zero,
        first_line: zero,
        above: zero,
        below: zero,
        none_between_same: Some(false),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        keep_together: Some(false),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        widow_control: Some(false),
        outline_level: Some(0),
        right_to_left: Some(false),
        borders: Some(Borders::default()),
        background: Some(Color::Auto),
        hyphenation: Some(false),
    };
    (chars, paras)
}

fn compare(one: &Document, other: &Document, about: &str) {
    if one == other {
        return;
    }
    let (chars, paras) = plain();
    let (one, other) = (look(one, &chars, &paras), look(other, &chars, &paras));
    if let Some(i) = (0..one.len().max(other.len())).find(|&i| one.get(i) != other.get(i)) {
        let line = |all: &[String]| all.get(i).cloned().unwrap_or_default();
        let (one, other) = (line(&one), line(&other));
        let at = one.bytes().zip(other.bytes()).take_while(|(a, b)| a == b).count().saturating_sub(120);
        let part = |s: &str| s.bytes().skip(at).take(360).map(char::from).collect::<String>();
        panic!("{about}, line {i}:\n  was: …{}\n  now: …{}", part(&one), part(&other));
    }
}

/// What only RTF has of the document, its styles, its sections and the paragraphs that are in no table.
fn own(document: &Document) -> Vec<Vec<&Own>> {
    let mut all = vec![&document.own];
    all.extend(document.styles.iter().map(|style| &style.own));
    for section in &document.sections {
        all.push(&section.own);
        all.extend(section.blocks.iter().filter_map(|block| match block {
            Block::Paragraph(p) => Some(&p.own),
            Block::Table(_) => None,
        }));
    }
    // No options are something if the text has double spaces, and those may have been in what is lost.
    all.into_iter().map(|own| own.iter().filter(|own| !own.data.is_empty()).collect()).collect()
}

/// Tries seeds on some threads, and tells which one failed first.
fn seeds(count: u64, test: impl Fn(u64) + Sync) {
    let set = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let (from, count) = (set("DOCMELEON_FROM").unwrap_or(0), set("DOCMELEON_SEEDS").unwrap_or(count));
    let test = &test;
    let failed = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..3)
            .map(|k| {
                scope.spawn(move || {
                    (from..from + count)
                        .filter(|seed| seed % 3 == k)
                        .find(|&seed| catch_unwind(AssertUnwindSafe(|| test(seed))).is_err())
                })
            })
            .collect();
        threads.into_iter().filter_map(|thread| thread.join().unwrap()).min()
    });
    assert_eq!(failed, None, "the seed that failed first");
}

#[test]
fn random_documents_come_back() {
    seeds(1000, |seed| {
        let was = document(&mut Random::new(seed), HAS);
        let (bytes, lost) = save(&was, &Limits::default()).unwrap();
        assert!(lost.is_empty(), "seed {seed} written: {lost:?}");
        let file = File::parse(&bytes, &Limits::default()).unwrap();
        assert_eq!(file.to_bytes(), bytes, "seed {seed}");
        let (written, _) = docmeleon_rtf::write(&was, &Limits::default()).unwrap();
        assert!(file == written, "seed {seed}: the tokens are others when they are read");
        let (now, lost) = open(&bytes, &Limits::default()).unwrap();
        assert!(lost.is_empty(), "seed {seed} read: {lost:?}");
        compare(&was, &now, &format!("seed {seed}"));
        // And what is read does not change any more.
        let (again, _) = open(&save(&now, &Limits::default()).unwrap().0, &Limits::default()).unwrap();
        assert!(now == again, "seed {seed}: changes when it is saved again");
    });
}

#[test]
fn damaged_files_do_no_harm() {
    let limits = Limits { memory: 64 << 20, work: 50_000_000, depth: 100 };
    let whole: Vec<Vec<u8>> = (0..300)
        .map(|seed| save(&document(&mut Random::new(seed), HAS), &Limits::default()).unwrap().0)
        .collect();
    seeds(4000, |seed| {
        let mut random = Random::new(seed ^ 0xdead_beef);
        let bytes = damage(&mut random, &whole[seed as usize % whole.len()], PIECES);
        let file = match File::parse(&bytes, &limits) {
            Ok(file) => file,
            Err(Error::NotThisFormat) => return,
            Err(error) => panic!("seed {seed}: {error}"),
        };
        assert_eq!(file.to_bytes(), bytes, "seed {seed}");
        let was = match docmeleon_rtf::read(&file, &limits) {
            Ok((document, _)) => document,
            Err(Error::Limit(_)) => return,
            Err(error) => panic!("seed {seed}: {error}"),
        };
        // Whatever came out of it can be written, and is then the same if nothing was lost.
        let (bytes, lost) = save(&was, &Limits::default()).unwrap();
        let (now, _) = open(&bytes, &Limits::default()).unwrap();
        if lost.is_empty() {
            compare(&was, &now, &format!("seed {seed}"));
            assert_eq!(own(&was), own(&now), "seed {seed}");
        }
        // From then on nothing changes, and that goes for what only RTF has too.
        let (again, _) = open(&save(&now, &Limits::default()).unwrap().0, &Limits::default()).unwrap();
        assert!(now == again, "seed {seed}: changes when it is saved again");
    });
}
