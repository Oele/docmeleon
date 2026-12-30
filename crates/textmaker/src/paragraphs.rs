//! Paragraphs with their letters, and what stands in them.

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::{charset, signs};
use docmeleon_text::{
    Block, Break, CharProps, Field, Inline, InlineKind, Item, Label, LabelEnd, LabelPart, Level, List,
    ListId, NumberKind, ParaProps, Paragraph, StyleId, TabStop,
};

use crate::fields::{Shown, field};
use crate::formats::{AS_BEFORE, Formats, Kind, Look, Stand, part, plain_chars, plain_paras};
use crate::letters::{Script, Sign, Text};
use crate::read::Reader;
use crate::story::{Raw, What as Content};
use crate::styles::Said;

const TAB: u16 = 0x09;
const LINE_BREAK: u16 = 0x0a;
const SOFT_HYPHEN: u16 = 0x04;

/// Codes only their font can show are at these places of Unicode.
const SIGNS: u32 = 0xf000;
/// What stands in place of a sign that no font known here has.
const BULLET: &str = "•";
/// The font with signs of Windows.
const WINGDINGS: &str = "Wingdings";
/// How many codes there are.
const CODES: usize = 37;
/// More stops than this no line has.
const MOST_STOPS: i64 = 40;

/// Where a paragraph stands, as far as that matters for what is in it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Area {
    /// Where on the page the left edge of the text is, if that is known.
    pub(crate) edge: Option<Length>,
    pub(crate) has_columns: bool,
}

/// How the letters look at a place of a paragraph.
struct Run {
    /// How they look without any code, and with those that were read.
    base: Look,
    look: Look,
    said: [Option<u16>; CODES],
    style: Option<Said>,
    /// What the style of the paragraph comes to.
    below: Rc<(CharProps, ParaProps)>,
    script: Script,
    /// What was worked out last.
    known: Option<(Look, Script, CharProps)>,
    letters: Vec<u16>,
    inlines: Vec<Inline>,
}

impl Run {
    fn style(&self) -> Option<StyleId> {
        self.style.map(|style| style.id)
    }
}

impl<'a> Reader<'a> {
    /// What a paragraph comes to: itself, and behind it what stands in it and is not text.
    pub(crate) fn paragraph(
        &mut self,
        raw: &Raw<'a>,
        area: Area,
        depth: usize,
        blocks: &mut Vec<Block>,
    ) -> Result<(), Error> {
        self.place = raw.place;
        let stand = self.formats.stand(raw.format);
        if stand.is_none() {
            self.lose(What::Damage, How::Dropped);
        }
        let stand = stand.unwrap_or_default();
        let style = self.style(stand.style)?;
        if style.is_none() {
            self.lose(What::Style, How::Dropped);
        }
        let (id, below) = style.map(|style| (style.id, style.full)).unzip();
        let below = below.unwrap_or_default();
        let (mut paras, is_whole) = self.formats.paras(&stand);
        if !is_whole {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        if stand.begins_column() && !area.has_columns {
            paras.page_break_before = Some(true);
        }
        if raw.text.units.contains(&TAB) {
            self.add_stops(&stand, &mut paras)?;
        }
        let base = self.formats.look(stand.look);
        let mut run = Run {
            base,
            look: base,
            said: [None; CODES],
            style: None,
            below: Rc::clone(&below),
            script: Script::Latin,
            known: None,
            letters: Vec::new(),
            inlines: Vec::new(),
        };
        if base.style > 0 {
            run.style = self.style_of_letters(base.style)?;
        }
        if stand.begins_column() && area.has_columns {
            run.inlines.push(Inline::new(InlineKind::Break(Break::Column)));
        }
        let mark = self.formats.chars(&base, Script::Latin).0.beyond(&below.0, &plain_chars());
        self.budget.memory(size_of::<Paragraph>() + 2 * size_of::<CharProps>())?;
        let label = self.label(&stand, &paras, &mark, &base)?;

        let mut behind = Vec::new();
        self.signs(raw, &mut run, area, depth, &mut behind)?;
        let is_table = matches!(raw.frames.first(), Some(frame) if matches!(frame.what, Content::Table(_)));
        let mut props = paras.beyond(&below.1, &plain_paras());
        if props.page_break_before == Some(true) && is_table && run.inlines.is_empty() {
            // The first paragraph of the table says it instead.
            if let Some(Block::Table(table)) = behind.first_mut()
                && let Some(cell) = table.rows.first_mut().and_then(|row| row.cells.first_mut())
                && let Some(Block::Paragraph(first)) = cell.blocks.first_mut()
            {
                first.props.page_break_before = Some(true);
            }
            props.page_break_before = None;
        }
        if !(is_table && run.inlines.is_empty()) {
            let paragraph =
                Paragraph { style: id, props, label, inlines: run.inlines, mark, ..Paragraph::default() };
            blocks.push(Block::Paragraph(paragraph));
        }
        behind.into_iter().for_each(|block| Reader::add(blocks, block));
        Ok(())
    }

    /// Tab stops for a paragraph whose usual ones are not those of the document.
    fn add_stops(&mut self, stand: &Stand, paras: &mut ParaProps) -> Result<(), Error> {
        let usual = self.formats.usual_tab(stand);
        if Some(usual) == self.document.default_tab || usual <= Length::points(4) {
            return Ok(());
        }
        let stops = paras.tabs.get_or_insert_default();
        let last = stops.iter().map(|stop| stop.position).max().unwrap_or(Length::ZERO);
        let width = self.text_width();
        self.budget.memory(MOST_STOPS as usize * size_of::<TabStop>())?;
        let more = (1..=MOST_STOPS).map(|n| usual.scaled(n, 1));
        let more = more.take_while(|&at| at <= width).filter(|&at| at > last);
        stops.extend(more.map(|position| TabStop { position, ..TabStop::default() }));
        Ok(())
    }

    /// What stands before a paragraph of a list.
    fn label(
        &mut self,
        stand: &Stand,
        paras: &ParaProps,
        mark: &CharProps,
        base: &Look,
    ) -> Result<Option<Label>, Error> {
        let number = usize::from(stand.list);
        let Some(before) = self.formats.lists.get(number).filter(|before| before.kind != Kind::Nothing)
        else {
            return Ok(None);
        };
        let id = match self.lists.get(&stand.list) {
            Some(&id) => id,
            None => {
                self.budget.memory(size_of::<List>() + size_of::<Level>() + size_of::<(u16, ListId)>())?;
                let mut level = Level {
                    after: if before.width > Length::ZERO { LabelEnd::Tab } else { LabelEnd::Space },
                    paras: ParaProps {
                        left: paras.left,
                        first_line: paras.first_line,
                        ..ParaProps::default()
                    },
                    ..Level::default()
                };
                let look = before.look.map(|look| self.formats.look(look));
                if before.kind == Kind::Number {
                    level.label = vec![LabelPart::Number(0), LabelPart::Text(".".into())];
                } else {
                    let look = look.unwrap_or(*base);
                    let font = self.formats.font(&look, Script::Latin);
                    let name = if before.kind == Kind::Sign { Some(WINGDINGS) } else { font.name.as_deref() };
                    let has_signs = before.kind == Kind::Sign || font.has_signs;
                    let sign = sign(name, u32::from(before.sign & 0xff)).filter(|_| has_signs);
                    if sign.is_some() {
                        level.chars = self.formats.chars(&look, Script::Latin).0;
                        level.chars.font = name.map(Arc::from);
                    }
                    level.kind = NumberKind::None;
                    level.label = vec![LabelPart::Text(sign.map_or(BULLET.into(), String::from))];
                }
                if before.kind == Kind::Number || before.is_near {
                    self.lose(What::List, How::Approximated);
                }
                let id = ListId(self.document.lists.len() as u32);
                self.document.lists.push(List { levels: vec![level], ..List::default() });
                self.lists.insert(stand.list, id);
                id
            }
        };
        let item = Item { list: id, level: 0, start: None };
        let list = &self.document.lists[id.0 as usize];
        self.budget.memory(size_of::<Label>() + 2 * size_of::<Inline>())?;
        self.counter.count(list, item);
        let inlines = self.counter.show(list, item, mark, mark.language.as_deref());
        Ok(Some(Label { inlines, item: Some(item) }))
    }

    /// Reads the letters and codes of a paragraph.
    fn signs(
        &mut self,
        raw: &Raw<'a>,
        run: &mut Run,
        area: Area,
        depth: usize,
        behind: &mut Vec<Block>,
    ) -> Result<(), Error> {
        self.budget.work(raw.text.units.len())?;
        if raw.text.is_damaged {
            self.lose(What::Damage, How::Dropped);
        }
        let is_wide = raw.text.is_wide;
        let mut frames = raw.frames.iter();
        // Codes of a table that has come already.
        let mut is_after_table = false;
        for (_, sign) in raw.text.signs() {
            if let Sign::Letter(letter) = sign
                && letter >= 0x20
            {
                run.letters.push(letter);
                continue;
            }
            self.flush(run, is_wide)?;
            match sign {
                Sign::Letter(TAB) => self.push(run, InlineKind::Tab)?,
                Sign::Letter(LINE_BREAK) => self.push(run, InlineKind::LineBreak)?,
                Sign::Letter(SOFT_HYPHEN) => self.push(run, InlineKind::Text("\u{ad}".into()))?,
                Sign::Letter(_) => self.lose(What::Character, How::Dropped),
                Sign::Set { what, value } => self.set(run, what, value)?,
                Sign::Broken => self.lose(What::Damage, How::Dropped),
                Sign::Field(content) => self.field(run, content, is_wide)?,
                Sign::Object if is_after_table => {}
                Sign::Object => match frames.next() {
                    Some(frame) => {
                        is_after_table = matches!(frame.what, Content::Table(_));
                        if frame.what.is_in_line() {
                            if let Some(kind) = self.in_line(frame)? {
                                self.push(run, kind)?;
                            }
                            continue;
                        }
                        let inside = self.frame(frame, area, depth + 1)?;
                        if !is_after_table && !inside.is_empty() {
                            self.lose(What::Object, How::Approximated);
                        }
                        behind.extend(inside);
                    }
                    None => self.lose(What::Object, How::Dropped),
                },
            }
        }
        self.flush(run, is_wide)
    }

    /// What a code changes.
    fn set(&mut self, run: &mut Run, what: u16, value: u16) -> Result<(), Error> {
        self.budget.work(CODES)?;
        let Some(said) = run.said.get_mut(usize::from(what)) else {
            self.lose(What::CharacterFormat, How::Dropped);
            return Ok(());
        };
        *said = Some(value).filter(|&value| value != AS_BEFORE);
        run.look = run.base;
        if let Some(number) = run.said[usize::from(part::STYLE)] {
            run.style = self.style_of_letters(number)?;
            if run.style.is_none() && number > 0 && what == part::STYLE {
                self.lose(What::Style, How::Dropped);
            }
            run.look.style = number;
            if let Some(style) = run.style {
                Formats::parts(style.parts).for_each(|part| _ = run.look.copy(part, &style.look));
            }
        } else {
            run.style = self.style_of_letters(run.base.style)?;
        }
        let mut is_known = true;
        for (part, value) in run.said.iter().enumerate() {
            if let Some(value) = value {
                is_known &= run.look.set(part as u16, *value) || part != usize::from(what);
            }
        }
        if !is_known {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        Ok(())
    }

    /// What the letters say beyond the styles that they have.
    fn props(&mut self, run: &mut Run) -> Result<CharProps, Error> {
        if let Some((look, script, props)) = &run.known
            && (*look, *script) == (run.look, run.script)
        {
            return Ok(props.clone());
        }
        self.budget.work(size_of::<CharProps>())?;
        let (chars, is_whole) = self.formats.chars(&run.look, run.script);
        if !is_whole {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        let props = match run.style {
            Some(style) => {
                let own = &self.document.styles[style.id.0 as usize].chars;
                chars.beyond(&own.over(&run.below.0), &plain_chars())
            }
            None => chars.beyond(&run.below.0, &plain_chars()),
        };
        run.known = Some((run.look, run.script, props.clone()));
        Ok(props)
    }

    fn push(&mut self, run: &mut Run, kind: InlineKind) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        let (style, props) = (run.style(), self.props(run)?);
        run.inlines.push(Inline { style, props, ..Inline::new(kind) });
        Ok(())
    }

    /// Puts the letters that were read into the paragraph.
    fn flush(&mut self, run: &mut Run, is_wide: bool) -> Result<(), Error> {
        if run.letters.is_empty() {
            return Ok(());
        }
        let letters = std::mem::take(&mut run.letters);
        self.budget.memory(2 * letters.len())?;
        for (text, script) in self.text(&run.look, run.script, &letters, is_wide) {
            run.script = script;
            self.push(run, InlineKind::Text(text))?;
        }
        Ok(())
    }

    /// The text of these letters, in pieces that each have one script. Before them was one of the script that is given.
    fn text(&self, look: &Look, script: Script, letters: &[u16], is_wide: bool) -> Vec<(String, Script)> {
        let of = |code: u16, name: Option<&str>| {
            sign(name, u32::from(code) & 0xff).unwrap_or(char::REPLACEMENT_CHARACTER)
        };
        if !is_wide {
            let font = self.formats.font(look, Script::Latin);
            let text = if font.has_signs {
                letters.iter().map(|&letter| of(letter, font.name.as_deref())).collect()
            } else {
                let bytes: Vec<u8> = letters.iter().map(|&letter| letter as u8).collect();
                charset::decode(font.set, &bytes).into_owned()
            };
            return vec![(text, Script::Latin)];
        }
        let mut pieces: Vec<(String, Script)> = Vec::new();
        let mut script = script;
        for c in char::decode_utf16(letters.iter().copied()) {
            let mut c = c.unwrap_or(char::REPLACEMENT_CHARACTER);
            script = Script::of(c).unwrap_or(script);
            let font = self.formats.font(look, script);
            let is_sign = matches!(u32::from(c), 0xf021..0xf100) || font.has_signs && u32::from(c) < 0x100;
            if is_sign {
                c = of(u32::from(c) as u16, font.name.as_deref());
            }
            match pieces.last_mut() {
                Some((text, last)) if *last == script => text.push(c),
                _ => pieces.push((c.into(), script)),
            }
        }
        pieces
    }

    fn field(&mut self, run: &mut Run, content: &[u16], is_wide: bool) -> Result<(), Error> {
        self.budget.memory(4 * content.len())?;
        let look = run.look;
        let letters = |units: &[u16]| {
            self.text(&look, Script::Latin, units, is_wide).into_iter().map(|(text, _)| text).collect()
        };
        match field(content, is_wide, letters) {
            Shown::Field(kind, text) => {
                let (style, props) = (run.style(), self.props(run)?);
                self.budget.memory(2 * size_of::<Inline>())?;
                let mut result = Vec::new();
                if !text.is_empty() {
                    result.push(Inline { style, props: props.clone(), ..Inline::text(text) });
                }
                let field = InlineKind::Field(Field { kind, result });
                run.inlines.push(Inline { style, props, ..Inline::new(field) });
            }
            Shown::Text(text) => {
                self.lose(What::Field, How::Replaced);
                self.push(run, InlineKind::Text(text))?;
            }
            Shown::Nothing => {}
            Shown::Place => self.lose(What::Bookmark, How::Dropped),
            Shown::Unknown => self.lose(What::Field, How::Dropped),
        }
        Ok(())
    }

    /// The words of something that is not text and has only a few of them.
    pub(crate) fn plain_text(&self, units: &[u16], is_wide: bool) -> String {
        let is_letter = |unit: &&u16| **unit >= 0x20;
        let units: Vec<u16> = units.iter().filter(is_letter).copied().collect();
        self.text(&Look::default(), Script::Latin, &units, is_wide)
            .into_iter()
            .map(|(text, _)| text)
            .collect()
    }
}

/// What a byte is in a font with signs.
fn sign(font: Option<&str>, code: u32) -> Option<char> {
    let own = char::from_u32(SIGNS + code)?;
    match code {
        0x20 | 0xa0 => Some(' '),
        ..0x20 => None,
        _ => Some(signs::sign(font.unwrap_or_default(), own).unwrap_or(own)),
    }
}

/// Text for a paragraph by itself.
pub(crate) fn alone(kind: InlineKind) -> Block {
    Block::Paragraph(Paragraph { inlines: vec![Inline::new(kind)], ..Paragraph::default() })
}

/// Whether a text has a tab in it.
pub(crate) fn has_tab(text: &Text) -> bool {
    text.units.contains(&TAB)
}
