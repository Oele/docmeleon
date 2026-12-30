//! Headers and footers.

use docmeleon_core::Error;
use docmeleon_text::{
    Alignment, Block, Field, FieldKind, Inline, InlineKind, ParaProps, Paragraph, TabKind, TabStop,
};

use super::Reader;
use crate::file;

/// The words in headers that stand for something are not longer, with what is around them.
const LONGEST: usize = 12;

impl<'a> Reader<'a> {
    /// A header or a footer.
    pub(super) fn band(&mut self, parts: [Option<file::Block<'a>>; 3]) -> Result<Option<Vec<Block>>, Error> {
        if parts.iter().all(Option::is_none) {
            return Ok(None);
        }
        let mut all: [Vec<Vec<Inline>>; 3] = Default::default();
        for (part, lines) in parts.iter().zip(&mut all) {
            let Some(part) = part else { continue };
            for paragraph in self.paragraphs(part, self.frames.text(part), None)? {
                lines.push(Vec::new());
                for inline in paragraph.inlines {
                    self.with_fields(inline, lines)?;
                }
            }
        }
        let line = self.sizes.line();
        let stops = [(line.scaled(1, 2), TabKind::Center), (line, TabKind::Right)];
        let stops = stops.map(|(position, kind)| TabStop { position, kind, ..TabStop::default() });
        let count = all.iter().map(Vec::len).max().unwrap_or(0);
        let mut blocks = Vec::new();
        for at in 0..count {
            self.budget.memory(size_of::<Block>() + 2 * size_of::<TabStop>() + 2 * size_of::<Inline>())?;
            let mut own =
                all.each_mut().map(|lines| lines.get_mut(at).map(std::mem::take).unwrap_or_default());
            let mut props = ParaProps::default();
            let inlines = match own.each_ref().map(|line| !line.is_empty()) {
                [_, false, false] => std::mem::take(&mut own[0]),
                [false, true, false] => {
                    props.alignment = Some(Alignment::Center);
                    std::mem::take(&mut own[1])
                }
                [false, false, true] => {
                    props.alignment = Some(Alignment::Right);
                    std::mem::take(&mut own[2])
                }
                [_, _, has_right] => {
                    props.tabs = Some(stops.to_vec());
                    let [mut line, middle, right] = own;
                    line.push(Inline::new(InlineKind::Tab));
                    line.extend(middle);
                    if has_right {
                        line.push(Inline::new(InlineKind::Tab));
                        line.extend(right);
                    }
                    line
                }
            };
            blocks.push(Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() }));
        }
        Ok(Some(blocks))
    }

    /// Puts something in the last line, with fields for the words between `<` and `>` that stand for them.
    fn with_fields(&mut self, inline: Inline, lines: &mut Vec<Vec<Inline>>) -> Result<(), Error> {
        let mut put = |kind: InlineKind, lines: &mut Vec<Vec<Inline>>| {
            self.budget.memory(size_of::<Inline>())?;
            if let Some(line) = lines.last_mut() {
                line.push(Inline { props: inline.props.clone(), ..Inline::new(kind) });
            }
            Ok(())
        };
        let InlineKind::Text(text) = &inline.kind else { return put(inline.kind.clone(), lines) };
        let mut rest = text.as_str();
        let mut from = 0;
        while let Some(at) = rest[from..].find('<').map(|at| at + from) {
            let end = rest.bytes().skip(at).take(LONGEST).position(|byte| byte == b'>');
            let word = end.map(|end| &rest[at + 1..at + end]);
            let Some((word, meaning)) = word.and_then(|word| Some((word, Word::of(word)?))) else {
                from = at + 1;
                continue;
            };
            if at > 0 {
                put(InlineKind::Text(rest[..at].into()), lines)?;
            }
            match meaning {
                Word::Field(kind) => put(InlineKind::Field(Field { kind, result: Vec::new() }), lines)?,
                Word::NewLine => lines.push(Vec::new()),
            }
            (rest, from) = (&rest[at + word.len() + 2..], 0);
        }
        if !rest.is_empty() {
            put(InlineKind::Text(rest.into()), lines)?;
        }
        Ok(())
    }
}

/// What a word between `<` and `>` in a header stands for.
enum Word {
    Field(FieldKind),
    NewLine,
}

impl Word {
    /// Versions of the program in other languages have words of their own.
    fn of(word: &str) -> Option<Word> {
        let word = word.trim_end_matches(|c: char| c.is_ascii_digit()).to_lowercase();
        match word.as_str() {
            "page" | "pagina" | "página" | "pàgina" | "seite" => Some(Word::Field(FieldKind::PageNumber)),
            "date" => Some(Word::Field(FieldKind::Date)),
            "time" => Some(Word::Field(FieldKind::Time)),
            "return" => Some(Word::NewLine),
            _ => None,
        }
    }
}
