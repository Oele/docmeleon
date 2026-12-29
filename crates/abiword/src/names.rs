//! The vocabularies in a file.

use docmeleon_packing::xml::{Attribute, Element, Vocabulary};

/// Where a name is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    /// AbiWord's own, which many files do not say.
    Abi,
    Xlink,
    Xml,
    Other,
}

impl Vocabulary for Of {
    const NONE: Of = Of::Abi;

    fn of(address: &str) -> Of {
        match address {
            "" => Of::Abi,
            "http://www.w3.org/1999/xlink" => Of::Xlink,
            _ if address.contains("abisource.com/awml") => Of::Abi,
            _ => Of::Other,
        }
    }

    fn usual(prefix: &str) -> Of {
        match prefix {
            "" | "awml" => Of::Abi,
            "xlink" => Of::Xlink,
            "xml" => Of::Xml,
            _ => Of::Other,
        }
    }
}

/// The elements that are read.
const ELEMENTS: [&str; 23] = [
    "a", "abiword", "awml", "bookmark", "br", "c", "cbr", "cell", "d", "endnote", "field", "foot", "frame",
    "image", "l", "m", "p", "pagesize", "pbr", "s", "section", "table", "toc",
];

/// What the elements in a text say, as far as it is known. Some of it is for the program itself only.
const ATTRIBUTES: [&str; 18] = [
    "alt",
    "dataid",
    "endnote-id",
    "footnote-id",
    "href",
    "id",
    "level",
    "listid",
    "name",
    "param",
    "parentid",
    "props",
    "space",
    "strux-image-dataid",
    "style",
    "title",
    "type",
    "xid",
];

/// The names in an element of AbiWord's own. The first version wrote some in capitals.
pub(crate) trait Names {
    /// Which one it is; nothing if it is of another vocabulary, or is not known here.
    fn known(&self) -> &'static str;

    /// One of its attributes.
    fn attr(&self, name: &str) -> Option<&str>;

    /// The first one that is not known here.
    fn unknown(&self) -> Option<&str>;
}

impl Names for Element<'_, Of> {
    fn known(&self) -> &'static str {
        let is_it = |known: &&&str| self.of == Of::Abi && known.eq_ignore_ascii_case(self.name);
        ELEMENTS.iter().find(is_it).copied().unwrap_or_default()
    }

    fn attr(&self, name: &str) -> Option<&str> {
        let is_it = |a: &&Attribute<Of>| a.of == Of::Abi && a.name.eq_ignore_ascii_case(name);
        self.attributes.iter().find(is_it).map(|a| &*a.value)
    }

    fn unknown(&self) -> Option<&str> {
        let is_known = |name: &str| ATTRIBUTES.iter().any(|known| known.eq_ignore_ascii_case(name));
        self.attributes.iter().filter(|a| a.of == Of::Abi).map(|a| a.name).find(|name| !is_known(name))
    }
}
