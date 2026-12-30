//! The vocabularies of OpenDocument.

use docmeleon_packing::xml::Vocabulary;

/// A vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Of {
    /// Names without one.
    Plain,
    Config,
    Dc,
    Draw,
    Fo,
    Manifest,
    Math,
    Meta,
    Office,
    Style,
    Svg,
    Table,
    Text,
    Xlink,
    Xml,
    /// What LibreOffice adds of its own.
    LibreOffice,
    /// One that is not known here.
    Other,
}

/// Their usual prefixes and their addresses, in the order in which a file that is written names them.
pub(crate) const ADDRESSES: [(Of, &str, &str); 14] = [
    (Of::Office, "office", "urn:oasis:names:tc:opendocument:xmlns:office:1.0"),
    (Of::Style, "style", "urn:oasis:names:tc:opendocument:xmlns:style:1.0"),
    (Of::Text, "text", "urn:oasis:names:tc:opendocument:xmlns:text:1.0"),
    (Of::Table, "table", "urn:oasis:names:tc:opendocument:xmlns:table:1.0"),
    (Of::Draw, "draw", "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"),
    (Of::Fo, "fo", "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"),
    (Of::Svg, "svg", "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"),
    (Of::Xlink, "xlink", "http://www.w3.org/1999/xlink"),
    (Of::Dc, "dc", "http://purl.org/dc/elements/1.1/"),
    (Of::Meta, "meta", "urn:oasis:names:tc:opendocument:xmlns:meta:1.0"),
    (Of::Config, "config", "urn:oasis:names:tc:opendocument:xmlns:config:1.0"),
    (Of::Manifest, "manifest", "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"),
    (Of::Math, "math", "http://www.w3.org/1998/Math/MathML"),
    (Of::LibreOffice, "loext", "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0"),
];

/// Addresses that some older files have for two of them: those of the standards that they were taken from. The others are those of
/// OpenOffice 1.
const FIRST_ADDRESSES: [(Of, &str); 10] = [
    (Of::Fo, "http://www.w3.org/1999/XSL/Format"),
    (Of::Svg, "http://www.w3.org/2000/svg"),
    (Of::Office, "http://openoffice.org/2000/office"),
    (Of::Style, "http://openoffice.org/2000/style"),
    (Of::Text, "http://openoffice.org/2000/text"),
    (Of::Table, "http://openoffice.org/2000/table"),
    (Of::Draw, "http://openoffice.org/2000/drawing"),
    (Of::Meta, "http://openoffice.org/2000/meta"),
    (Of::Config, "http://openoffice.org/2001/config"),
    (Of::Manifest, "http://openoffice.org/2001/manifest"),
];

impl Vocabulary for Of {
    const NONE: Of = Of::Plain;

    fn of(address: &str) -> Of {
        if address.is_empty() {
            return Of::Plain;
        }
        let mut all = ADDRESSES.iter().map(|&(of, _, known)| (of, known)).chain(FIRST_ADDRESSES);
        all.find(|(_, known)| *known == address).map_or(Of::Other, |(of, _)| of)
    }

    fn usual(prefix: &str) -> Of {
        match prefix {
            "" => Of::Plain,
            "xml" => Of::Xml,
            _ => ADDRESSES.iter().find(|(_, known, _)| *known == prefix).map_or(Of::Other, |(of, _, _)| *of),
        }
    }
}
