//! Styles of paragraphs and of characters.

use docmeleon_core::{Color, Length};
use docmeleon_text::{
    Alignment, Borders, Capitals, CharProps, LineSpacing, ParaProps, Position, Strike, StyleId, Underline,
};

use crate::letters::Look;
use crate::objects::{Id, Objects, Reading, tag};
use crate::props::Stand;

/// What letters look like where nothing is said of them.
pub(crate) fn plain_chars() -> CharProps {
    CharProps {
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        capitals: Some(Capitals::None),
        hidden: Some(false),
        color: Some(Color::Auto),
        background: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: Some(Length::ZERO),
        ..CharProps::default()
    }
}

/// How a paragraph stands where nothing is said of it.
pub(crate) fn plain_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        above: Some(Length::ZERO),
        below: Some(Length::ZERO),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        keep_together: Some(false),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        outline_level: Some(0),
        borders: Some(Borders::default()),
        background: Some(Color::Auto),
        ..ParaProps::default()
    }
}

/// A style that the document has.
#[derive(Clone, Debug)]
pub(crate) struct Styled<'a> {
    pub(crate) id: StyleId,
    /// All that it and those that it is based on say.
    pub(crate) stand: Stand<'a>,
    pub(crate) chars: CharProps,
    /// Its letters do not look quite the same in a document.
    pub(crate) is_near: bool,
    pub(crate) paras: ParaProps,
}

/// A style of paragraphs as the file has it.
pub(crate) struct Own<'a> {
    pub(crate) name: &'a [u8],
    pub(crate) look: Look,
    pub(crate) base: Option<Id>,
    pub(crate) stand: Stand<'a>,
}

/// What a style, or the first object in it, says after its name: two looks, of which the second has all that those that it is based
/// on say too.
fn look(numbers: &mut Reading<'_>) -> Option<Look> {
    numbers.skip(match numbers.form {
        crate::objects::Form::New => 3,
        crate::objects::Form::Old => 4,
        crate::objects::Form::Early => 6,
    })?;
    numbers.skip(4)?;
    let look = (numbers.u16()?, numbers.u16()?);
    // A key for it, and a remark.
    numbers.skip(2 + 4)?;
    numbers.words()?;
    Some(look)
}

/// The look of a style for characters, and its name.
pub(crate) fn of_characters<'a>(objects: &'a Objects<'_>, id: Id) -> Option<(&'a [u8], Look)> {
    let mut numbers = objects.get(Some(id), tag::CHARACTER_STYLE)?;
    let node = numbers.node()?;
    Some((node.name, look(&mut numbers)?))
}

/// A property that is not read, with so many bytes in it.
fn other(numbers: &mut Reading<'_>, len: usize) -> Option<()> {
    if numbers.said()?.is_some() {
        numbers.skip(len)?;
    }
    numbers.additions()
}

/// Reads the style with this number.
pub(crate) fn of_paragraphs<'a>(objects: &'a Objects<'_>, id: Id) -> Option<Own<'a>> {
    let mut numbers = objects.get(Some(id), tag::STYLE)?;
    let node = numbers.node()?;
    let look = look(&mut numbers)?;
    let mut own = Own { name: node.name, look, base: None, stand: Stand::default() };
    // What cannot be read of the rest is as if it were not said.
    let _ = if numbers.is_new() { own.newer(objects, &mut numbers) } else { own.older(&mut numbers) };
    Some(own)
}

impl<'a> Own<'a> {
    fn newer(&mut self, objects: &'a Objects<'_>, numbers: &mut Reading<'a>) -> Option<()> {
        other(numbers, 2)?;
        other(numbers, 6)?;
        numbers.id()?;
        let background = numbers.id()?;
        numbers.u16()?;
        self.base = numbers.id()?;
        numbers.additions()?;
        let stand = &mut self.stand;
        // Each of these is an object of its own, which begins with two references.
        let mut read = |id: Option<Id>, read: fn(&mut Stand<'a>, &mut Reading<'a>) -> Option<()>| {
            let Some((_, mut own)) = objects.any(id) else { return Some(()) };
            own.id()?;
            own.id()?;
            read(stand, &mut own)
        };
        read(background, Stand::background)?;
        read(numbers.id()?, Stand::alignment)?;
        read(numbers.id()?, Stand::spacing)?;
        read(numbers.id()?, Stand::indents)?;
        read(numbers.id()?, Stand::borders)?;
        read(numbers.id()?, Stand::breaks)?;
        read(numbers.id()?, Stand::levels)?;
        read(numbers.id()?, Stand::tabs)?;
        other(numbers, 2)?;
        self.stand.bullet(numbers)
    }

    fn older(&mut self, numbers: &mut Reading<'a>) -> Option<()> {
        other(numbers, 2)?;
        other(numbers, 2)?;
        let stand = &mut self.stand;
        other(numbers, 36)?;
        stand.background_of_style(numbers)?;
        if numbers.is_early() {
            numbers.skip(12 + 2)?;
        } else {
            numbers.u16()?;
            self.base = numbers.id()?;
            numbers.additions()?;
        }
        stand.alignment(numbers)?;
        stand.spacing(numbers)?;
        stand.indents(numbers)?;
        stand.borders(numbers)?;
        stand.breaks(numbers)?;
        stand.levels(numbers)?;
        stand.tabs(numbers)?;
        other(numbers, 2)?;
        stand.bullet(numbers)
    }
}
