//! What stands in paragraphs.

use docmeleon_text::{Block, Inline, InlineKind, Note};

/// The last paragraph of a text, also if that is in a table.
pub fn last_inlines(blocks: &mut [Block]) -> Option<&mut Vec<Inline>> {
    match blocks.last_mut()? {
        Block::Paragraph(p) => Some(&mut p.inlines),
        Block::Table(table) => last_inlines(&mut table.rows.last_mut()?.cells.last_mut()?.blocks),
    }
}

/// The first of some inlines that looks like something: a place with a name does not.
pub fn first_of(inlines: &[Inline]) -> Option<&Inline> {
    inlines.iter().find(|inline| !matches!(inline.kind, InlineKind::Bookmark(_)))
}

/// Puts something behind these; text becomes one with text before it that looks the same. How much memory that takes.
pub fn put(inline: Inline, to: &mut Vec<Inline>) -> usize {
    if let InlineKind::Text(text) = &inline.kind
        && let Some(last) = to.last_mut()
        && (last.style, &last.props) == (inline.style, &inline.props)
        && let InlineKind::Text(before) = &mut last.kind
    {
        before.push_str(text);
        return text.len();
    }
    let text = if let InlineKind::Text(text) = &inline.kind { text.len() } else { 0 };
    to.push(inline);
    size_of::<Inline>() + text
}

/// Takes a mark that a note begins with for its number: Word has it there as any text.
pub fn begin_with_mark(note: &mut Note) {
    let (Some(mark), Some(Block::Paragraph(p))) = (&note.mark, note.blocks.first_mut()) else { return };
    let is_text = |inline: &Inline| !matches!(inline.kind, InlineKind::Bookmark(_));
    let Some(at) = p.inlines.iter().position(is_text) else { return };
    let InlineKind::Text(text) = &p.inlines[at].kind else { return };
    let Some(rest) = text.strip_prefix(&mark[..]).map(str::to_owned) else { return };
    let number = Inline { kind: InlineKind::NoteNumber, ..p.inlines[at].clone() };
    if rest.is_empty() {
        p.inlines[at] = number;
    } else {
        p.inlines[at].kind = InlineKind::Text(rest);
        p.inlines.insert(at, number);
    }
}
