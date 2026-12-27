//! What RTF says and the model has no place for, kept as it is.
//!
//! It goes along as what belongs to RTF: the control words with their numbers, and a space between them. Only words of the
//! lists here are read and written, so whatever stands in a document cannot do harm in a file.

use std::sync::Arc;

use docmeleon_core::{Color, Length, Rgb};
use docmeleon_text::{Border, BorderKind, Borders, Own, Sides};

use crate::NAME;

/// Control words of which one holds, the last. The first is what holds if none is there, or empty.
type Group = (&'static str, &'static [&'static str]);

/// Words that are kept for one thing in a document.
pub(crate) struct List {
    /// What they are called among what belongs to RTF.
    pub(crate) key: &'static str,
    /// Words that each stand by themselves.
    single: &'static [&'static str],
    groups: &'static [Group],
}

impl List {
    fn word(&self, name: &str) -> Option<&'static str> {
        let groups = self.groups.iter().flat_map(|(_, words)| *words);
        self.single.iter().chain(groups).find(|&&word| word == name).copied()
    }
}

/// The ways to number notes that begin so and that the model does not have.
macro_rules! numbers {
    ($notes:literal $(, $more:literal)*) => {
        &[
            $($more,)*
            concat!($notes, "chosung"),
            concat!($notes, "dbar"),
            concat!($notes, "dbnum"),
            concat!($notes, "dbnumd"),
            concat!($notes, "dbnumk"),
            concat!($notes, "dbnumt"),
            concat!($notes, "ganada"),
            concat!($notes, "gbnum"),
            concat!($notes, "gbnumd"),
            concat!($notes, "gbnumk"),
            concat!($notes, "gbnuml"),
            concat!($notes, "zodiac"),
            concat!($notes, "zodiacd"),
            concat!($notes, "zodiacl"),
        ]
    };
}

/// Word's options for laying out documents of other versions and programs, and what it says of all notes.
pub(crate) const DOCUMENT: List = List {
    key: "options",
    single: &[
        // Options.
        "ApplyBrkRules",
        "afelev",
        "alntblind",
        "asianbrkrule",
        "bdbfhdr",
        "bdrrlswsix",
        "brkfrm",
        "cachedcolbal",
        PLAIN,
        "expshrtn",
        "felnbrelev",
        "ftnlytwnine",
        "htmautsp",
        "hwelev",
        "indrlsweleven",
        "krnprsnet",
        "lnbrkrule",
        "lnongrid",
        "lytcalctblwd",
        "lytexcttp",
        "lytprtmet",
        "lyttblrtgr",
        "msmcap",
        "newtblstyruls",
        "noafcnsttbl",
        "nobrkwrptbl",
        "nocolbal",
        "nocompatoptions",
        "nocxsptable",
        "noextrasprl",
        "nogrowautofit",
        "noindnmbrts",
        "nojkernpunct",
        "nolead",
        "nolnhtadjtbl",
        "nospaceforul",
        "notabind",
        "notbrkcnstfrctbl",
        "notcvasp",
        "notvatxbx",
        "nouicompat",
        "noultrlspc",
        "noxlattoyen",
        "oldas",
        "oldlinewrap",
        "otblrul",
        "prcolbl",
        "snaptogridincell",
        "splytwnine",
        "spltpgpar",
        "sprsbsp",
        "sprslnsp",
        "sprsspbf",
        "sprstsp",
        "subfontbysize",
        "swpbdr",
        "toplinepunct",
        "transmf",
        "truncatefontheight",
        "truncex",
        "useltbaln",
        "utinl",
        "wpjst",
        "wpsp",
        "wptab",
        "wraptrsp",
        "wrppunct",
        // Lines and pages.
        "gutterprl",
        "hyphcaps",
        "hyphconsec",
        "hyphhotz",
        "rtlgutter",
    ],
    groups: &[
        ("ftnbj", &["ftntj", "enddoc", "endnotes"]),
        ("ftnnar", numbers!("ftnn")),
        ("aenddoc", &["aendnotes", "aftnbj", "aftntj"]),
        ("aftnnar", numbers!("aftnn")),
    ],
};

/// What is meant in a document that says nothing of options: letters of one byte and of two do not get widths that go
/// together. Without it LibreOffice 26.2 makes each space of two or more wider.
pub(crate) const PLAIN: &str = "dntblnsbdb";

/// The name of the font for letters of East Asia. LibreOffice takes the spaces that it makes wider from that font.
pub(crate) const EAST: &str = "east";

/// That a style names its font, also if it is the document's default one. LibreOffice takes the spaces that it makes wider
/// from that font then, and else from one of its own.
pub(crate) const NAMED: &str = "font";

/// How a section numbers its pages, lines and notes, and where its text stands between the margins.
pub(crate) const SECTION: List = List {
    key: "section",
    single: &[
        "linemod",
        "linex",
        "linestarts",
        "sectexpand",
        "sectlinegrid",
        "pgnhn",
        "sftnstart",
        "saftnstart",
    ],
    groups: &[
        ("pgndec", PAGES),
        ("", &["pgnhnsh", "pgnhnsp", "pgnhnsc", "pgnhnsm", "pgnhnsn"]),
        ("vertalt", &["vertalj"]),
        ("linecont", &["linerestart", "lineppage"]),
        ("sectdefaultcl", &["sectspecifycl", "sectspecifyl", "sectspecifygen"]),
        // What holds for one that says nothing is what the document says.
        ("", &["sftnbj", "sftntj"]),
        ("", &["sftnrstcont", "sftnrestart", "sftnrstpg"]),
        (
            "",
            numbers!(
                "sftnn",
                "sftnnar",
                "sftnnalc",
                "sftnnauc",
                "sftnnrlc",
                "sftnnruc",
                "sftnnchi",
                "sftnncnum"
            ),
        ),
        ("", &["saftnrstcont", "saftnrestart"]),
        (
            "",
            numbers!(
                "saftnn",
                "saftnnar",
                "saftnnalc",
                "saftnnauc",
                "saftnnrlc",
                "saftnnruc",
                "saftnnchi",
                "saftnncnum"
            ),
        ),
    ],
};

/// Kinds of page numbers that the model does not have.
const PAGES: &[&str] = &[
    "pgnbidia",
    "pgnbidib",
    "pgnchosung",
    "pgndbnum",
    "pgndbnumd",
    "pgndbnumk",
    "pgndbnumt",
    "pgndecd",
    "pgnganada",
    "pgngbnum",
    "pgngbnumd",
    "pgngbnumk",
    "pgngbnuml",
    "pgnhindia",
    "pgnhindib",
    "pgnhindic",
    "pgnhindid",
    "pgnthaia",
    "pgnthaib",
    "pgnthaic",
    "pgnvieta",
    "pgnzodiac",
    "pgnzodiacd",
    "pgnzodiacl",
];

/// Where a paragraph stands that is not in the flow of the text.
pub(crate) const FRAME: List = List {
    key: "frame",
    single: &[
        "abslock",
        "absnoovrlp",
        "absw",
        "absh",
        "dfrmtxtx",
        "dfrmtxty",
        "dropcapli",
        "dropcapt",
        "dxfrtext",
        "nowrap",
        "overlay",
    ],
    groups: &[
        ("", &["phmrg", "phpg", "phcol"]),
        ("", &["posx", "posnegx", "posxc", "posxi", "posxo", "posxl", "posxr"]),
        ("", &["pvmrg", "pvpg", "pvpara"]),
        ("", &["posy", "posnegy", "posyt", "posyil", "posyb", "posyc", "posyin", "posyout"]),
        ("", &["wraparound", "wraptight", "wrapthrough"]),
        ("frmtxlrtb", &["frmtxtbrl", "frmtxbtlr", "frmtxlrtbv", "frmtxtbrlv"]),
    ],
};

/// The room above or below a paragraph is up to the program that shows it. The number is that of `\sb` or `\sa` beside it:
/// if the paragraph has another by now, this holds no longer.
pub(crate) const SPACING: List = List { key: "spacing", single: &["sbauto", "saauto"], groups: &[] };

/// The lines around a paragraph, if the model cannot say all of them: an edge, and after it what is said of its line. The order
/// matters here. If the paragraph has other lines by now, this holds no longer.
pub(crate) const BORDERS: List = List {
    key: "borders",
    single: &["brdrsh", "brdrw", "brdrcf", "brsp"],
    groups: &[("", EDGES), ("", LINES)],
};

const EDGES: &[&str] = &["brdrt", "brdrb", "brdrl", "brdrr", "brdrbtw", "brdrbar", "box"];

/// The first three are no line.
const LINES: &[&str] = &[
    "brdrnone",
    "brdrnil",
    "brdrtbl",
    "brdrs",
    "brdrth",
    "brdrdb",
    "brdrdot",
    "brdrdash",
    "brdrhair",
    "brdrdashsm",
    "brdrdashd",
    "brdrdashdd",
    "brdrdashdot",
    "brdrdashdotdot",
    "brdrinset",
    "brdroutset",
    "brdrtriple",
    "brdrtnthsg",
    "brdrthtnsg",
    "brdrtnthtnsg",
    "brdrtnthmg",
    "brdrthtnmg",
    "brdrtnthtnmg",
    "brdrtnthlg",
    "brdrthtnlg",
    "brdrtnthtnlg",
    "brdrwavy",
    "brdrwavydb",
    "brdrdashdotstr",
    "brdremboss",
    "brdrengrave",
    "brdrframe",
];

/// The pattern behind a paragraph. If the paragraph has another colour by now, this holds no longer.
pub(crate) const SHADING: List = List {
    key: "shading",
    single: &["cbpat", "cfpat", "shading"],
    groups: &[(
        "",
        &[
            "bghoriz",
            "bgvert",
            "bgfdiag",
            "bgbdiag",
            "bgcross",
            "bgdcross",
            "bgdkhoriz",
            "bgdkvert",
            "bgdkfdiag",
            "bgdkbdiag",
            "bgdkcross",
            "bgdkdcross",
        ],
    )],
};

/// What a line is wide if that is not said: 0.75 point.
const USUAL_WIDTH: Length = Length::twips(15);

/// The colour in the number of a word that is kept.
pub(crate) fn color_of(n: Option<i32>) -> Color {
    let Some(n) = n else { return Color::Auto };
    let [_, red, green, blue] = n.to_be_bytes();
    Color::Rgb(Rgb::from_bytes([red, green, blue]))
}

/// Whether the number of a control word is that of a colour. In what is kept it is the colour itself, `0xRRGGBB`.
pub(crate) fn is_color(word: &str) -> bool {
    matches!(word, "brdrcf" | "cbpat" | "cfpat")
}

/// Control words with their numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Kept(Vec<(&'static str, Option<i32>)>);

impl Kept {
    /// What is meant in a document that came without any.
    pub(crate) fn plain() -> Kept {
        Kept(vec![(PLAIN, None)])
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.0.iter().any(|&(word, _)| word == name)
    }

    /// Whether it says a kind of numbers of notes that the model does not have. The words for them start so.
    pub(crate) fn has_kind_of(&self, notes: &str) -> bool {
        self.0.iter().any(|(word, _)| word.starts_with(notes))
    }

    /// Whether it says a kind of page numbers that the model does not have.
    pub(crate) fn has_page_numbers(&self) -> bool {
        self.0.iter().any(|(word, _)| PAGES.contains(word))
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&'static str, Option<i32>)> {
        self.0.iter().copied()
    }

    /// Adds a word, whatever is there already.
    pub(crate) fn push(&mut self, word: &'static str, n: Option<i32>) {
        self.0.push((word, n));
    }

    pub(crate) fn retain(&mut self, mut is_kept: impl FnMut(&str) -> bool) {
        self.0.retain(|(word, _)| is_kept(word));
    }

    /// Of what a section says of its notes, drops all that is of notes that are not there, and what goes without saying
    /// in a document that says nothing of its `foot` or `end` notes.
    pub(crate) fn retain_notes(&mut self, [foot, end]: [bool; 2], [has_footnotes, has_endnotes]: [bool; 2]) {
        self.0.retain(|&(word, n)| {
            let is_usual = |word| matches!((word, n), ("bj" | "rstcont", _) | ("start", Some(1)));
            match (word.strip_prefix("sftn"), word.strip_prefix("saftn")) {
                (Some(word), _) => has_footnotes && (foot || !(is_usual(word) || word == "nar")),
                (_, Some(word)) => has_endnotes && (end || !is_usual(word)),
                _ => true,
            }
        });
    }

    /// Keeps a word instead of the one that it takes the place of. Whether it is of this list.
    pub(crate) fn keep(&mut self, list: &List, name: &str, n: Option<i32>) -> bool {
        if let Some(&word) = list.single.iter().find(|&&word| word == name) {
            self.0.retain(|&(other, _)| other != word);
            self.0.push((word, n));
            return true;
        }
        for (plain, words) in list.groups {
            let word = words.iter().find(|&&word| word == name);
            if word.is_some() || *plain == name {
                self.0.retain(|(other, _)| !words.contains(other));
                self.0.extend(word.map(|&word| (word, n)));
                return true;
            }
        }
        false
    }

    /// Keeps a word about the lines around a paragraph. Whether it is one.
    pub(crate) fn keep_line(&mut self, name: &str, n: Option<i32>) -> bool {
        let is_edge = |&(word, _): &(&str, _)| EDGES.contains(&word);
        if let Some(edge) = EDGES.iter().find(|&&edge| edge == name) {
            if let Some(from) = self.0.iter().position(|(word, _)| word == edge) {
                let to = self.0[from + 1..].iter().position(is_edge).map_or(self.0.len(), |n| from + 1 + n);
                self.0.drain(from..to);
            }
            self.0.push((edge, None));
            return true;
        }
        let Some(from) = self.0.iter().rposition(is_edge) else { return BORDERS.word(name).is_some() };
        let mut line = Kept(self.0.split_off(from + 1));
        let is_known = line.keep(&BORDERS, name, n);
        self.0.append(&mut line.0);
        is_known
    }

    /// The edges that have a line.
    pub(crate) fn lines(&self) -> Kept {
        let edges = self.0.chunk_by(|_, (word, _)| !EDGES.contains(word));
        let has_line = |edge: &&[(&str, _)]| edge.iter().any(|(word, _)| LINES[3..].contains(word));
        Kept(edges.filter(has_line).flatten().copied().collect())
    }

    /// The lines as the model has them, and whether that is all that is said here.
    pub(crate) fn borders(&self) -> (Borders, bool) {
        let mut borders = Borders::default();
        let mut is_all = true;
        let lines = self.lines();
        for edge in lines.0.chunk_by(|_, (word, _)| !EDGES.contains(word)) {
            let mut line = Border { width: USUAL_WIDTH, ..Border::default() };
            let (mut room, mut is_thick) = (Length::ZERO, false);
            for &(word, n) in &edge[1..] {
                let length = Length::twips(n.unwrap_or(0).into());
                match word {
                    "brdrw" if length > Length::ZERO => line.width = length,
                    "brdrw" => {}
                    "brdrcf" => line.color = color_of(n),
                    "brsp" => room = length,
                    "brdrs" => line.kind = BorderKind::Single,
                    "brdrdb" => line.kind = BorderKind::Double,
                    "brdrdot" => line.kind = BorderKind::Dotted,
                    "brdrdash" => line.kind = BorderKind::Dashed,
                    "brdrdashsm" => (line.kind, is_all) = (BorderKind::Dashed, false),
                    // A thick line is twice as wide as is said.
                    "brdrth" => (is_thick, is_all) = (true, false),
                    _ => is_all = false,
                }
            }
            if is_thick {
                line.width = line.width + line.width;
            }
            let sides = &mut borders.sides;
            let all_room = &mut borders.room;
            match edge[0].0 {
                "brdrt" => (sides.top, all_room.top) = (Some(line), room),
                "brdrr" => (sides.right, all_room.right) = (Some(line), room),
                "brdrb" => (sides.bottom, all_room.bottom) = (Some(line), room),
                "brdrl" => (sides.left, all_room.left) = (Some(line), room),
                "box" => {
                    *sides =
                        Sides { top: Some(line), right: Some(line), bottom: Some(line), left: Some(line) };
                    *all_room = Sides { top: room, right: room, bottom: room, left: room };
                }
                "brdrbtw" => {
                    borders.between = Some(line);
                    is_all &= room == Length::ZERO;
                }
                _ => is_all = false,
            }
        }
        (borders, is_all)
    }

    /// The colour behind a paragraph as the model has it, and whether that is all that is said here. A pattern is the mix of its
    /// colours.
    pub(crate) fn background(&self) -> (Color, bool) {
        let of = |name: &str| self.iter().find(|&(word, _)| word == name).map(|(_, n)| n);
        let color = of("cbpat").map_or(Color::Auto, color_of);
        let Some(part) = of("shading").flatten().map(|n| n.clamp(0, 10_000)).filter(|&n| n > 0) else {
            return (color, self.iter().all(|(word, _)| word == "cbpat"));
        };
        let bytes = |color: Color, auto: u8| match color {
            Color::Auto => [auto; 3],
            Color::Rgb(rgb) => rgb.to_bytes(),
        };
        let (front, back) = (bytes(color_of(of("cfpat").flatten()), 0), bytes(color, 255));
        let mix = |i: usize| {
            ((i32::from(front[i]) * part + i32::from(back[i]) * (10_000 - part) + 5_000) / 10_000) as u8
        };
        (Color::Rgb(Rgb::from_bytes([mix(0), mix(1), mix(2)])), false)
    }

    /// Without colours that the program takes by itself.
    pub(crate) fn colored(&self) -> Kept {
        Kept(self.iter().filter(|(word, n)| n.is_some() || !is_color(word)).collect())
    }

    /// As it goes along in a document.
    pub(crate) fn own(&self, list: &List) -> Own {
        let words: Vec<String> =
            self.iter().map(|(word, n)| n.map_or(word.to_owned(), |n| format!("{word}{n}"))).collect();
        Own { format: NAME, key: list.key, data: Arc::from(words.join(" ").as_bytes()) }
    }

    /// What of this list goes along with something in a document.
    pub(crate) fn of(own: &[Own], list: &List) -> Option<Kept> {
        let own = own.iter().find(|own| own.format == NAME && own.key == list.key)?;
        let words = std::str::from_utf8(&own.data).unwrap_or_default().split(' ').filter_map(|word| {
            let end = word.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(word.len());
            let (name, n) = word.split_at(end);
            let n = if n.is_empty() { None } else { Some(n.parse().ok()?) };
            list.word(name).map(|own| (own, n))
        });
        Some(Kept(words.collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_of_a_group_holds() {
        let mut kept = Kept::default();
        for (name, n) in [
            ("pgndecd", None),
            ("linemod", Some(1)),
            ("vertalj", None),
            ("pgndec", None),
            ("linemod", Some(5)),
        ] {
            assert!(kept.keep(&SECTION, name, n));
        }
        assert!(!kept.keep(&SECTION, "par", None));
        let own = kept.own(&SECTION);
        assert_eq!(&own.data[..], b"vertalj linemod5");
        assert_eq!(Kept::of(&[own], &SECTION), Some(kept));
    }

    #[test]
    fn lines_belong_to_an_edge() {
        let mut kept = Kept::default();
        assert!(kept.keep_line("brdrs", None) && kept.is_empty());
        for (name, n) in [
            ("brdrt", None),
            ("brdrs", None),
            ("brdrw", Some(10)),
            ("brdrb", None),
            ("brdrdb", None),
            ("brdrw", Some(20)),
            ("brdrs", None),
            ("brdrl", None),
            ("brdrnone", None),
            ("brdrt", None),
            ("brdrs", None),
            ("brdrnil", None),
            ("brsp", Some(5)),
            ("brdrth", None),
        ] {
            assert!(kept.keep_line(name, n));
        }
        assert!(!kept.keep_line("par", None));
        assert_eq!(&kept.lines().own(&BORDERS).data[..], b"brdrb brdrw20 brdrs brdrt brsp5 brdrth");
    }

    #[test]
    fn only_known_words_come_out() {
        let own = |data: &[u8]| [Own { format: NAME, key: "frame", data: Arc::from(data) }];
        let of = |data| Kept::of(&own(data), &FRAME).map(|kept| kept.0);
        assert_eq!(of(b"posx-5 par}{\\b absw99999999999 posxc x \xff"), Some(vec![]));
        assert_eq!(
            of(b"posx-5 par}{\\b absw99999999999 posxc  posy1x"),
            Some(vec![("posx", Some(-5)), ("posxc", None)])
        );
        assert_eq!(Kept::of(&own(b"posxc"), &SECTION), None);
    }
}
