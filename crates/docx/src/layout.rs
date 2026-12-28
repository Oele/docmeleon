//! The element that says how Word lays a file out (`w:compat`, ECMA-376 part 1, 17.15.3, and [MS-DOCX] 2.3.5).

use docmeleon_word::layout::Layout;

use crate::names::{Node, Of, is_on, val};

/// The way of a file which does not say it: Word 2007's.
const UNSAID: u32 = 12;

/// What a file says; `node` is its `w:compat`, if it has one.
pub(crate) fn layout_of(node: Option<&Node>) -> Layout {
    let children = node.map_or(&[][..], |node| &node.children);
    let version = children
        .iter()
        .find(|child| child.get("name") == Some("compatibilityMode"))
        .and_then(|child| val(child)?.trim().parse().ok());
    let is_asked = |name: &str| children.iter().any(|child| child.is(Of::Word, name) && is_on(child));
    Layout::new(version.unwrap_or(UNSAID), is_asked)
}

/// The element for it.
pub(crate) fn write_layout(layout: &Layout, out: &mut String) {
    out.push_str("<w:compat>");
    for way in layout.ways() {
        out.push_str("<w:");
        out.push_str(way);
        out.push_str("/>");
    }
    out.push_str("<w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"");
    out.push_str(&layout.version().to_string());
    out.push_str("\"/></w:compat>");
}
