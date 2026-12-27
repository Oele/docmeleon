//! The vocabularies in a .docx, by the addresses that they have in its two forms: Transitional, which Word writes, and Strict.

use docmeleon_packing::xml::{self, Vocabulary};

/// A vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    /// None. The names of relationships and of the kinds of parts count as without one too.
    None,
    /// WordprocessingML.
    Word,
    /// Relationships, as an attribute names one.
    Relation,
    /// Drawings, where one stands in the text, and the shapes and groups in it.
    Drawing,
    Place,
    Shape,
    Group,
    Canvas,
    Picture,
    Chart,
    Diagram,
    /// The drawings of older files.
    Vml,
    Office,
    /// Formulas.
    Math,
    /// Forms of one thing for programs that know more and that know less.
    Compatibility,
    /// Word 2010's additions.
    Word2010,
    /// `xml:` itself.
    Xml,
    /// Titles and the like.
    Core,
    Dublin,
    Other,
}

impl Vocabulary for Of {
    const NONE: Of = Of::None;

    fn of(address: &str) -> Of {
        // Both forms end the same.
        let office = address
            .strip_prefix("http://schemas.openxmlformats.org/")
            .or_else(|| address.strip_prefix("http://purl.oclc.org/ooxml/"));
        let Some(rest) = office else {
            return match address {
                "" => Of::None,
                "urn:schemas-microsoft-com:vml" => Of::Vml,
                "urn:schemas-microsoft-com:office:office" => Of::Office,
                "http://schemas.microsoft.com/office/word/2010/wordml" => Of::Word2010,
                "http://schemas.microsoft.com/office/word/2010/wordprocessingShape" => Of::Shape,
                "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" => Of::Group,
                "http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas" => Of::Canvas,
                "http://purl.org/dc/elements/1.1/" => Of::Dublin,
                "http://www.w3.org/XML/1998/namespace" => Of::Xml,
                _ => Of::Other,
            };
        };
        match rest {
            "wordprocessingml/2006/main" | "wordprocessingml/main" => Of::Word,
            "officeDocument/2006/relationships" | "officeDocument/relationships" => Of::Relation,
            "drawingml/2006/main" | "drawingml/main" => Of::Drawing,
            "drawingml/2006/wordprocessingDrawing" | "drawingml/wordprocessingDrawing" => Of::Place,
            "drawingml/2006/picture" | "drawingml/picture" => Of::Picture,
            "drawingml/2006/chart" | "drawingml/chart" => Of::Chart,
            "drawingml/2006/diagram" | "drawingml/diagram" => Of::Diagram,
            "officeDocument/2006/math" | "officeDocument/math" => Of::Math,
            "markup-compatibility/2006" => Of::Compatibility,
            "package/2006/metadata/core-properties" => Of::Core,
            "package/2006/relationships" | "package/2006/content-types" => Of::None,
            _ => Of::Other,
        }
    }

    fn usual(prefix: &str) -> Of {
        match prefix {
            "w" => Of::Word,
            "r" => Of::Relation,
            "a" => Of::Drawing,
            "wp" => Of::Place,
            "wps" => Of::Shape,
            "wpg" => Of::Group,
            "wpc" => Of::Canvas,
            "pic" => Of::Picture,
            "c" => Of::Chart,
            "dgm" => Of::Diagram,
            "v" => Of::Vml,
            "o" => Of::Office,
            "m" => Of::Math,
            "mc" => Of::Compatibility,
            "w14" => Of::Word2010,
            "xml" => Of::Xml,
            "cp" => Of::Core,
            "dc" => Of::Dublin,
            _ => Of::Other,
        }
    }
}

pub(crate) type Xml<'a> = xml::Xml<'a, Of>;
pub(crate) type Element<'a> = xml::Element<'a, Of>;
pub(crate) type Node<'a> = xml::Node<'a, Of>;
pub(crate) type Event<'a> = xml::Event<'a, Of>;

/// The name of the empty style of a paragraph that has none. Word knows no paragraph without a style.
pub(crate) const NO_STYLE: &str = "NoStyle";

/// What most of Word's elements say in one attribute.
pub(crate) fn val<'e>(element: &'e Element<'_>) -> Option<&'e str> {
    element.get("val")
}

/// The same of a child.
pub(crate) fn val_of<'e>(node: &'e Node<'_>, child: &str) -> Option<&'e str> {
    node.child(child).and_then(|child| val(child))
}

/// Whether an element that is on or off is on.
pub(crate) fn is_on(element: &Element<'_>) -> bool {
    !matches!(val(element), Some("0" | "false" | "off" | "none"))
}

/// Whether an attribute that is on or off is on.
pub(crate) fn has(element: &Element<'_>, name: &str) -> bool {
    matches!(element.get(name), Some("1" | "true" | "on"))
}

/// The same of a child; none if it is not there.
pub(crate) fn switch(node: &Node<'_>, child: &str) -> Option<bool> {
    node.child(child).map(|child| is_on(child))
}
