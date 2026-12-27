//! What RTF says and the model has no place for, kept as it is.
//!
//! It goes along as what belongs to RTF: the control words with their numbers, and a space between them. Only words of the
//! lists here are read and written, so whatever stands in a document cannot do harm in a file.

use std::sync::Arc;

use docmeleon_text::Own;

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
        "hyphauto",
        "rtlgutter",
        // Notes.
        "ftnstart",
        "aftnstart",
        "aftnrestart",
    ],
    groups: &[
        ("ftnbj", &["ftntj", "enddoc", "endnotes"]),
        ("ftnrstcont", &["ftnrestart", "ftnrstpg"]),
        ("ftnnar", &["ftnnalc", "ftnnauc", "ftnnrlc", "ftnnruc", "ftnnchi"]),
        ("aenddoc", &["aendnotes", "aftnbj", "aftntj"]),
        ("", &["aftnnar", "aftnnalc", "aftnnauc", "aftnnrlc", "aftnnruc", "aftnnchi"]),
    ],
};

/// What is meant in a document that says nothing of options: letters of one byte and of two do not get widths that go
/// together. Without it LibreOffice 26.2 makes each space of two or more wider.
pub(crate) const PLAIN: &str = "dntblnsbdb";

/// The default font is also that of letters of East Asia. LibreOffice takes the spaces that it makes wider from that font.
pub(crate) const EAST: &str = "stshfdbch";

/// How a section numbers its pages and lines, and where its text stands between the margins.
pub(crate) const SECTION: List = List {
    key: "section",
    single: &["linemod", "linex", "linestarts", "sectexpand", "sectlinegrid", "pgnhn"],
    groups: &[
        ("pgndec", &["pgnucrm", "pgnlcrm", "pgnucltr", "pgnlcltr", "pgndecd", "pgnid"]),
        ("", &["pgnhnsh", "pgnhnsp", "pgnhnsc", "pgnhnsm", "pgnhnsn"]),
        ("vertalt", &["vertal", "vertalb", "vertalc", "vertalj"]),
        ("linecont", &["linerestart", "lineppage"]),
        ("sectdefaultcl", &["sectspecifycl", "sectspecifyl", "sectspecifygen"]),
    ],
};

/// The columns of a section that are not all as wide.
pub(crate) const COLUMNS: List = List { key: "columns", single: &["colno", "colw", "colsr"], groups: &[] };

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
            let groups = list.groups.iter().flat_map(|(_, words)| *words);
            list.single.iter().chain(groups).chain(&[EAST]).find(|&&own| own == name).map(|&own| (own, n))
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
            ("pgnlcrm", None),
            ("linemod", Some(1)),
            ("vertalc", None),
            ("pgndec", None),
            ("linemod", Some(5)),
        ] {
            assert!(kept.keep(&SECTION, name, n));
        }
        assert!(!kept.keep(&SECTION, "par", None));
        let own = kept.own(&SECTION);
        assert_eq!(&own.data[..], b"vertalc linemod5");
        assert_eq!(Kept::of(&[own], &SECTION), Some(kept));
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
