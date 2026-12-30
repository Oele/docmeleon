//! From a text with its codes to paragraphs.

use std::mem;
use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Block, Break, CharProps, Field, FieldKind, Inline, InlineKind, ParaProps, Paragraph, TabStop,
};

use crate::codes::{Code, Codes};
use crate::numbers::Counted;
use crate::read::Reader;
use crate::styles::{self, Letters, Look, Said, clean};

/// The first code that a font with signs has.
const SIGNS: u32 = 0xf000;

/// Where a text stands.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Room {
    /// It goes over the pages, and is not in a frame or a cell on one of them.
    pub(crate) is_of_pages: bool,
    /// How far the edges of its text are in from those of the page's text, left and right.
    pub(crate) inset: [Length; 2],
}

/// A paragraph of a text.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    /// Where in the text it begins.
    pub(crate) start: usize,
    /// It is the first one after a code for a new page.
    pub(crate) is_on_new_page: bool,
    pub(crate) paragraph: Paragraph,
}

/// A text as far as it is read.
struct Writer {
    room: Room,
    said: Said,
    /// What the text says of letters now, and how they look beyond the style of the paragraph.
    look: Arc<Look>,
    letters: Option<Letters>,
    props: CharProps,
    /// The style of the paragraph, and what it says of letters by its name.
    style: Arc<Look>,
    named: CharProps,
    /// The paragraph itself has said its style.
    has_own_style: bool,
    inlines: Vec<Inline>,
    /// The name of a field to merge, while it is read.
    merge: Option<String>,
    start: usize,
    is_on_new_page: bool,
    is_in_new_column: bool,
    pieces: Vec<Piece>,
}

impl Writer {
    fn push(&mut self, kind: InlineKind) {
        self.inlines.push(Inline { props: self.props.clone(), ..Inline::new(kind) });
    }
}

impl Reader<'_> {
    /// The paragraphs of a text.
    pub(crate) fn story(&mut self, text: &[u8], room: Room) -> Result<Vec<Piece>, Error> {
        let look: Arc<Look> = Arc::default();
        let mut to = Writer {
            room,
            said: Said::default(),
            look: look.clone(),
            letters: None,
            props: CharProps::default(),
            style: look,
            named: CharProps::default(),
            has_own_style: false,
            inlines: Vec::new(),
            merge: None,
            start: 0,
            is_on_new_page: false,
            is_in_new_column: false,
            pieces: Vec::new(),
        };
        self.budget.work(text.len())?;
        for (at, code) in Codes::new(text) {
            let end = match code {
                Code::End => at + 1,
                Code::NewPage | Code::NewColumn => at + 1,
                _ => {
                    self.code(code, &mut to)?;
                    continue;
                }
            };
            // What only stood between the end of a paragraph and the new page is no line of its own.
            let is_nothing = code != Code::End
                && to.inlines.is_empty()
                && !(to.is_on_new_page || to.is_in_new_column || to.pieces.is_empty());
            if !is_nothing {
                self.paragraph(&mut to)?;
            }
            (to.start, to.has_own_style) = (end, false);
            to.is_on_new_page = code == Code::NewPage;
            to.is_in_new_column = code == Code::NewColumn;
        }
        // Behind the last end stands nothing, unless it says how it looks.
        if to.has_own_style || !to.inlines.is_empty() || to.merge.is_some() || to.pieces.is_empty() {
            self.paragraph(&mut to)?;
        }
        Ok(to.pieces)
    }

    fn code(&mut self, code: Code<'_>, to: &mut Writer) -> Result<(), Error> {
        let said = to.said;
        match code {
            Code::Letters(bytes) => return self.letters(bytes, to),
            Code::Font(font) => to.said.font = font,
            Code::Size(size) => to.said.size = size,
            Code::Italic(italic) => to.said.italic = italic,
            Code::Weight(weight) => to.said.weight = weight,
            Code::Underline(kind) => to.said.underline = kind,
            Code::Tracking(tracking) => to.said.tracking = tracking,
            Code::Strike(strike) => to.said.strike = strike,
            Code::Color(color) => to.said.color = color,
            Code::Raised(raised) => {
                let step = |up| if up { 1 } else { -1 };
                to.said.raised = raised.map_or(0, |up| to.said.raised.saturating_add(step(up)));
            }
            // It holds for the whole paragraph.
            Code::Alignment(alignment) => to.said.alignment = alignment,
            Code::Style(id) => return self.style(id, to),
            Code::Merge(true) => to.merge = Some(to.merge.take().unwrap_or_default()),
            Code::Merge(false) => {
                if let Some(name) = to.merge.take().map(|name| clean(&name)).filter(|name| !name.is_empty()) {
                    self.budget.memory(2 * size_of::<Inline>() + 2 * name.len())?;
                    let kind = FieldKind::Word(format!("MERGEFIELD \"{}\"", name.replace(['"', '\\'], "")));
                    let result = vec![Inline { props: to.props.clone(), ..Inline::text(name) }];
                    to.push(InlineKind::Field(Field { kind, result }));
                }
            }
            Code::Number(id, value, bits) => match self.counted(id, value, bits)? {
                Counted::Nothing => {}
                Counted::Page(before, after) => {
                    self.put(before, to)?;
                    self.budget.memory(size_of::<Inline>())?;
                    to.push(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }));
                    self.put(after, to)?;
                }
                Counted::Text(text) => self.put(text, to)?,
            },
            Code::HardHyphen => self.put("\u{2011}".to_owned(), to)?,
            Code::SoftHyphen => {
                if to.merge.is_none() {
                    self.put("\u{ad}".to_owned(), to)?;
                }
            }
            Code::Tab => {
                self.budget.memory(size_of::<Inline>())?;
                to.push(InlineKind::Tab);
            }
            Code::Kerning(kerning) => {
                if kerning != 0 {
                    self.lose(What::CharacterFormat, How::Dropped);
                }
            }
            Code::Unknown => self.lose(What::Unknown, How::Dropped),
            Code::End | Code::NewPage | Code::NewColumn => {}
        }
        if said != to.said {
            self.refresh(said.font != to.said.font, to)?;
        }
        Ok(())
    }

    /// Works out anew how letters look.
    fn refresh(&mut self, has_new_font: bool, to: &mut Writer) -> Result<(), Error> {
        if has_new_font {
            to.letters = match to.said.font {
                Some(font) => self.font(font)?,
                None if to.look.id.is_some() => self.font(to.look.font)?,
                None => None,
            };
        }
        to.props = to.said.over(&to.look, to.letters.as_ref()).without(&to.named);
        Ok(())
    }

    /// The text says which paragraph style it has.
    fn style(&mut self, id: u16, to: &mut Writer) -> Result<(), Error> {
        let look = self.look(id)?;
        if to.inlines.is_empty() && to.merge.is_none() {
            to.style = look.clone();
            to.named = self.document.chars_of_style(look.id);
            to.has_own_style = true;
        } else if look.paras != to.style.paras || look.mark != to.style.mark {
            // Within a paragraph only its letters can take another one.
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        to.look = look;
        self.refresh(true, to)
    }

    fn letters(&mut self, bytes: &[u8], to: &mut Writer) -> Result<(), Error> {
        let (set, has_signs) = to
            .letters
            .as_ref()
            .map_or((charset::WINDOWS_WEST, false), |letters| (letters.set, letters.has_signs));
        let mut text = if has_signs {
            let sign = |&byte: &u8| match byte {
                b' ' | 0xa0 => ' ',
                _ => char::from_u32(SIGNS + u32::from(byte)).unwrap_or(charset::UNKNOWN),
            };
            bytes.iter().map(sign).collect()
        } else {
            charset::decode(set, bytes).into_owned()
        };
        if text.contains(|c: char| c.is_control() || c == charset::UNKNOWN) {
            text = text.replace(char::is_control, "\u{fffd}");
            self.lose(What::Character, How::Replaced);
        }
        match &mut to.merge {
            Some(name) => {
                self.budget.memory(text.len())?;
                name.push_str(&text);
                Ok(())
            }
            None => self.put(text, to),
        }
    }

    /// Puts text at the end of the paragraph.
    fn put(&mut self, text: String, to: &mut Writer) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        self.budget.memory(text.len())?;
        if let Some(Inline { kind: InlineKind::Text(last), props, .. }) = to.inlines.last_mut()
            && *props == to.props
        {
            last.push_str(&text);
            return Ok(());
        }
        self.budget.memory(size_of::<Inline>())?;
        to.push(InlineKind::Text(text));
        Ok(())
    }

    /// Ends the paragraph.
    fn paragraph(&mut self, to: &mut Writer) -> Result<(), Error> {
        if let Some(name) = to.merge.take() {
            // A field whose end is not there.
            self.lose(What::Field, How::Dropped);
            self.put(name, to)?;
        }
        let style = to.style.clone();
        let mut inlines = mem::take(&mut to.inlines);
        let has_text = !inlines.is_empty();
        if style.has_drop_cap && has_text {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        if style.has_other_line {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        // The sign or number comes only where the paragraph itself says its style.
        let label = match style.mark.filter(|_| to.has_own_style) {
            Some(mark) => self.label(mark, &to.props)?,
            None => None,
        };
        let is_in_new_column = to.is_in_new_column || style.starts_column && !to.pieces.is_empty();
        if is_in_new_column && to.room.is_of_pages {
            inlines.insert(0, Inline::new(InlineKind::Break(Break::Column)));
        }
        let tabs = style.paras.tabs.as_ref().map_or(0, Vec::len);
        self.budget.memory(size_of::<Piece>() + size_of::<Inline>() + tabs * size_of::<TabStop>())?;
        let paragraph = Paragraph {
            style: style.id,
            props: self.paragraph_props(&style, to),
            label,
            inlines,
            mark: to.props.clone(),
            ..Paragraph::default()
        };
        to.pieces.push(Piece { start: to.start, is_on_new_page: to.is_on_new_page, paragraph });
        // The end of a line brings the letters back to it.
        if mem::take(&mut to.said.raised) != 0 {
            self.refresh(false, to)?;
        }
        Ok(())
    }

    /// How a paragraph stands, beyond its style by name.
    fn paragraph_props(&self, style: &Look, to: &Writer) -> ParaProps {
        let mut props = style.paras.clone();
        if let Some(kind) = to.said.alignment {
            props.alignment = Some(styles::alignment(kind));
        }
        if !to.room.is_of_pages && props.page_break_before.is_some() {
            props.page_break_before = Some(false);
        }
        let [left, right] = to.room.inset;
        if to.room.inset != [Length::ZERO; 2] {
            props.left = Some(props.left.unwrap_or_default() + left);
            props.right = Some(props.right.unwrap_or_default() + right);
            for tab in props.tabs.iter_mut().flatten() {
                tab.position = tab.position + left;
            }
        }
        props.without(&self.document.paras_of_style(style.id))
    }
}

/// Whether nothing of a text is seen.
pub(crate) fn is_empty(blocks: &[Block]) -> bool {
    blocks.iter().all(|block| matches!(block, Block::Paragraph(own) if own.is_empty()))
}
