//! Damaged files. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

mod made;

use docmeleon_applix::{File, open};
use docmeleon_core::{Error, Limits};
use docmeleon_testing::{Random, damage};

use made::Made;

fn seeds(count: u64) -> std::ops::Range<u64> {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let from = number("DOCMELEON_FROM").unwrap_or(0);
    from..from + number("DOCMELEON_SEEDS").unwrap_or(count)
}

/// What paragraphs, texts and cells can say, right and odd.
const SAID: [&str; 40] = [
    "bold",
    "no-bold",
    "italic",
    "double-underline",
    "caps",
    "hidden",
    "size:18",
    "size:0",
    "size:1e999",
    "face:\"Symbol\"",
    "face:\"\"",
    "color:\"Red\"",
    "color:\"none such\"",
    "position:-4",
    "position:99999999999",
    "leftIndent:2000",
    "leftIndent:-2147483648",
    "firstIndent:2147483647",
    "level:3",
    "indentToLevel",
    "lineSpacing:80",
    "lineSpacing:-999999",
    "preParaSpacing:70",
    "justifyFull",
    "localTabs",
    "lT:500",
    "dT:900:\".\":\"_\"",
    "rT:-1:\"\"",
    "lB:27:1:\"Red\"",
    "tB:9999999:0:\"\"",
    "shading:3:\"Red\":\"\"",
    "horizontalMargin:50",
    "xpos:100",
    "width:1500",
    "width:0",
    "last",
    "heading",
    "justifyCenter",
    "Changes:Added",
    "none such:1:2:<3 4>",
];

const METHODS: [&str; 16] = [
    "page_number",
    "page_count -readEval",
    "date 4 -readEval",
    "date -format \\\"dd Mm yyyy\\\" 4 -printEval",
    "footnote",
    "footnote -text \\\"*\\\"",
    "footnote_body",
    "index \\\"one:two\\\"",
    "hyper_target \\\"here\\\"",
    "macro wp_hyperlink@ -pass \\\"here\\\" -text \\\"a\\\"",
    "macro wp_hyperlink@ -pass \\\"\\\" -pass \\\"http://example.org/\\\"",
    "glossary \\\"bullet\\\"",
    "series \\\"heading\\\"",
    "-",
    "printer_code -text \\\"a\\\"",
    "\\\"",
];

fn said(random: &mut Random) -> String {
    (0..random.below(4)).map(|_| format!(" {}", random.of(&SAID))).collect()
}

/// Something in the text; in a field, a cell or a note there can be more of it.
fn part(random: &mut Random, depth: usize) -> String {
    let inner = |random: &mut Random| {
        let count = if depth < 4 { random.below(4) } else { 0 };
        (0..count).map(|_| part(random, depth + 1)).collect::<String>()
    };
    match random.below(12) {
        0 | 1 => format!("<P \"{}\"{}>\n", random.of(&["Normal", "A", "B", "none"]), said(random)),
        2 => {
            let note = random.of(&["", " botPage footnote \"1\"", " endDoc footnote \"2\"", " outDated"]);
            let old =
                if random.one_in(4) { "\n<start_eval_value>\n<T \"a\">\n<end_eval_value>\n" } else { "" };
            let nested = if random.one_in(6) { inner(random) } else { String::new() };
            let method = random.of(&METHODS);
            format!("<S_F{note}{old}>\n<T \"{method}\">\n{nested}<FV>\n{}<E_F>\n", inner(random))
        }
        3 => format!("<RS{}>\n{}<CE{} last>\n", said(random), inner(random), said(random)),
        4 => format!("<CE{}>\n", said(random)),
        5 => random
            .of(&["<page_break>\n", "<column_break>\n", "<marker \"here\">\n", "<picture \"object1\">\n"])
            .into(),
        6 if depth == 0 => format!(
            "<section {} pageWidth:{} columns:{} oddHeader:{} firstFooter:{} pageNumCtl:1 pageNumVal:{}>\n",
            random.of(&["next_page", "odd_page", ""]),
            random.of(&[8500, 0, 1_000_000]),
            random.of(&[1, 2, 0, 500]),
            random.of(&["None", "Normal \"_AX_HF_1\"", "UseGlossary \"bullet\"", "Inherit"]),
            random.of(&["None", "Normal \"_AX_HF_1\"", "Normal \"none\""]),
            random.of(&[1, -4, 70_000])
        ),
        _ => format!(
            "<T \"{}\"{}>\n",
            random.of(&["one ", "two^aj", "^lh^oe\\n", "^))0^2#", "a b c", ""]),
            said(random)
        ),
    }
}

fn any(random: &mut Random) -> Made {
    let parts = |random: &mut Random| (0..random.below(9)).map(|_| part(random, 0)).collect::<String>();
    let parent = |random: &mut Random| random.of(&["Normal", "A", "B", "none"]);
    let styles = format!(
        "<style \"A\" parent \"{}\"{}>\n<style \"B\" nextStyle \"A\" parent \"{}\"{}>\n<S_G \"bullet\">\n{}<E_G>\n\
         <color \"Red\":0:255:255:0>\n<series \"Footnote$\" 1>",
        parent(random),
        said(random),
        parent(random),
        said(random),
        part(random, 1)
    );
    let rest = format!(
        "<start_footnote \"1\">\n{}<end_footnote>\n<start_footnote \"2\">\n{}<end_footnote>\n<start_hdrftr \"_AX_HF_1\">\n\
         {}<end_hdrftr>\n<object \"object1\" docType:201 appType:2>\n<start_data Applix>\n*BEGIN GRAPHICS\n<end_data>",
        part(random, 1),
        part(random, 1),
        part(random, 1)
    );
    Made { styles, flow: parts(random), rest, ..Made::default() }
}

/// A damaged file is read as far as it goes.
#[test]
fn damaged_files() {
    let limits = Limits { memory: 64 << 20, work: 1 << 28, depth: 60 };
    for seed in seeds(4000) {
        let mut random = Random::new(seed);
        let whole = any(&mut random).file();
        open(&whole, &limits).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let pieces: [&[u8]; 8] =
            [b"<", b">", b"\"", b"\\\n ", b"<E_F>\n", b"<S_F>\n", b"<start_data>\n", b"<start_flow>\n"];
        let data = damage(&mut random, &whole, &pieces);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        match open(&data, &limits) {
            Ok(_) | Err(Error::Limit(_)) => {}
            Err(e) => panic!("seed {seed}: {e}"),
        }
    }
}
