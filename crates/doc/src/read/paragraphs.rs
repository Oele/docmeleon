//! Paragraphs and the looks of the text in them.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Block, Bookmark, CharProps, Inline, InlineKind, Label, ParaProps, Paragraph, StyleId, TabStop,
};

use super::properties::{Chars, ItemOf, Marks, Paras, Place, Script, read_chars, read_paras, with_long_ones};
use super::text::{ParaAt, Stretch};
use super::{Reader, sign, styles};
use crate::prl::prls;
use crate::records::Records;

/// A paragraph while it is read.
#[derive(Debug, Default)]
pub(super) struct Build {
    pub(super) paragraph: Paragraph,
    /// Its mark was taken out, and the text goes on in the next one.
    joins: bool,
    /// It is one large letter for the text of the next one.
    is_initial: bool,
}

/// What is said of the text that is being read.
#[derive(Debug, Default)]
pub(super) struct Run {
    /// Where that was read; another one may have the same.
    from: Option<Stretch>,
    pub(super) style: Option<StyleId>,
    own: Chars,
    pub(super) marks: Marks,
    /// What that comes to in the model, for each script.
    looks: [Option<CharProps>; 3],
    /// Whether its font has signs.
    has_signs: Option<bool>,
}

/// Which font a character is in; none for one that is in that of what is around it.
fn script_of(c: char) -> Option<Script> {
    Some(match c {
        ' ' | '\u{a0}' | '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' | '\u{2060}' => return None,
        '\u{590}'..='\u{109f}'
        | '\u{1780}'..='\u{17ff}'
        | '\u{fb1d}'..='\u{fdff}'
        | '\u{fe70}'..='\u{fefc}' => Script::Complex,
        '\u{1100}'..='\u{11ff}'
        | '\u{2e80}'..='\u{a4cf}'
        | '\u{ac00}'..='\u{d7ff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{fe30}'..='\u{fe4f}'
        | '\u{ff00}'..='\u{ffef}'
        | '\u{20000}'..='\u{3ffff}' => Script::East,
        _ => Script::West,
    })
}

/// How deep in tables a paragraph is, and whether it ends a cell or a row.
pub(super) fn nesting(records: &Records, para: &ParaAt) -> (u32, bool, bool) {
    let (mut is_in_table, mut depth, mut change) = (false, 0, 0);
    let (mut ends_cell, mut ends_row) = (false, false);
    let mut all = with_long_ones(records, para.said(records));
    all.push(para.of_piece(records).long);
    for prl in all.into_iter().flat_map(prls) {
        let on = prl.byte() != 0;
        match prl.code {
            0x2416 => is_in_table = on,
            0x2417 => ends_row = on,
            0x6649 => depth = prl.long(),
            0x664a => change = prl.long() as i32,
            0x244b => ends_cell = on,
            0x244c => ends_row |= on,
            _ => {}
        }
    }
    (depth.max(u32::from(is_in_table)).saturating_add_signed(change), ends_cell, ends_row)
}

impl Reader<'_> {
    /// Begins a paragraph with all that is said of it.
    pub(super) fn begin_paragraph(&mut self, para: Option<&ParaAt>) -> Result<(), Error> {
        self.budget.memory(size_of::<Paragraph>() + size_of::<Block>())?;
        let number = para.map_or(0, |para| para.style(self.records));
        let style = self.sheet.paragraph(number);
        let story = self.current();
        let mut inlines = std::mem::take(&mut story.carried);
        inlines.append(&mut story.marks);
        let paragraph = Paragraph { style, inlines, ..Paragraph::default() };
        story.build = Some(Build { paragraph, ..Build::default() });
        self.at.run = Run::default();
        match para {
            Some(para) => self.paragraph_props(para, number, style),
            None => Ok(()),
        }
    }

    fn paragraph_props(&mut self, para: &ParaAt, number: u16, style: Option<StyleId>) -> Result<(), Error> {
        let records = self.records;
        let look = self.current().look.clone();
        let nothing = styles::Full::default();
        let full = self.sheet.full(style).unwrap_or(&nothing);
        let below = full.paras.over(&self.sheet.paras);
        let (mut own, mut place) = (Paras::default(), Place::default());
        let without_style = self.sheet.said_without_style(number);
        let all_below = without_style.over(&below);
        // Another style with the piece takes the place of all that was said before it.
        let of_piece = para.of_piece(records).prls();
        let said_before = of_piece.clone().zip(1..).filter(|(prl, _)| prl.code == 0x4600).last();
        let said_before = said_before.map_or(0, |(_, count)| count);
        let said = if said_before == 0 { para.said(records) } else { &[] };
        for said in with_long_ones(records, said) {
            self.budget.work(1 + said.len())?;
            let (more, of) = read_paras(prls(said), &all_below, &mut self.lost);
            own = more.over(&own);
            place = merged(place, of);
        }
        let (more, of) = read_paras(of_piece.skip(said_before), &all_below, &mut self.lost);
        own = more.over(&own);
        place = merged(place, of);
        if matches!(number, 1..=9) {
            own.props.outline_level = None;
        }
        if place.is_changed {
            self.lost.push((What::Revision, How::Dropped));
        }
        if place.is_framed && !place.is_initial {
            self.lost.push((What::ParagraphFormat, How::Dropped));
        }

        let mut item = full.item.clone();
        let mut said = own;
        if place.item != ItemOf::default() {
            let is_other = place.item.list.is_some() && place.item.list != item.list;
            item = ItemOf {
                level: place.item.level.or(item.level.filter(|_| !is_other)),
                list: place.item.list.or(item.list),
            };
            match item.list() {
                Some(list) => {
                    if let Some(level) = self.lists.level(list, usize::from(item.level.unwrap_or(0))) {
                        said = said.over(&level.paras);
                    }
                }
                None => {
                    // It stands as if the style had no list.
                    let all = &self.sheet.paras;
                    let [bare, with] = [&full.bare, &full.paras].map(|paras| paras.over(all).props);
                    let of = |paras: ParaProps| ParaProps {
                        left: Some(paras.left.unwrap_or_default()),
                        right: Some(paras.right.unwrap_or_default()),
                        first_line: Some(paras.first_line.unwrap_or_default()),
                        ..ParaProps::default()
                    };
                    said.props = said.props.over(&of(bare).without(&of(with)));
                }
            }
        }
        said = said.over(&without_style);
        said.props = said.props.over(&self.sheet.unsaid_paras(style, &look));
        let tabs = said.tab_count() + full.paras.tab_count();
        self.budget.memory(3 * tabs * size_of::<TabStop>())?;
        let props = said.beyond(&below, &said.over(&below));

        // What the mark at its end looks like.
        let (mut mark, mut joins) = (CharProps::default(), false);
        if para.mark != 0 {
            let at = self.text.stretch_at(para.chars.end);
            if let Some(stretch) =
                self.text.stretch(at).filter(|s| s.chars.contains(&para.chars.end)).cloned()
            {
                let run = self.run_of(&stretch, style)?;
                if run.marks.is_changed || run.marks.is_gone {
                    self.lost.push((What::Revision, How::Dropped));
                }
                // The end of a cell cannot go.
                joins = run.marks.is_gone && para.mark == super::text::PARAGRAPH && !place.ends_cell;
                let unsaid = self.sheet.unsaid((style, run.style), &look, Script::West, &mut self.budget)?;
                mark = run.own.props.over(&unsaid).over(&self.sheet.beside_style(run.style));
            }
        }
        let mut label = None;
        if let Some(list) = item.list().filter(|_| !joins) {
            let language = self.document.default_chars.language.clone();
            let level = usize::from(item.level.unwrap_or(0));
            let counted = self.lists.count(
                &mut self.at.counts,
                list,
                level,
                &mut self.document.lists,
                language.as_deref(),
                &mut self.budget,
            )?;
            if let Some((item, text)) = counted {
                self.budget.memory(2 * size_of::<Inline>())?;
                let inlines = self.lists.level(list, level).map(|of| of.show(text, &mark));
                label = Some(Label { inlines: inlines.unwrap_or_default(), item: Some(item) });
            }
        }
        self.tell();
        if let Some(build) = &mut self.current().build {
            let paragraph = &mut build.paragraph;
            (paragraph.props, paragraph.mark, paragraph.label) = (props, mark, label);
            (build.joins, build.is_initial) = (joins, place.is_initial);
        }
        Ok(())
    }

    pub(super) fn end_paragraph(&mut self) {
        self.break_fields();
        let story = self.current();
        let Some(build) = story.build.take() else { return };
        if build.joins || build.is_initial {
            story.carried = build.paragraph.inlines;
            if build.is_initial {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            return;
        }
        story.blocks.push(Block::Paragraph(build.paragraph));
        story.blocks.append(&mut story.boxes);
        self.count += 1;
    }

    // Text.

    /// Takes what is said of the text in a stretch.
    fn run_of(&mut self, stretch: &Stretch, paragraph: Option<StyleId>) -> Result<Run, Error> {
        self.budget.work(1 + stretch.said_len())?;
        let all = stretch.prls(self.records);
        let style = all.clone().filter(|prl| prl.code == 0x4a30).last();
        let style = style.and_then(|prl| self.sheet.character(prl.word()));
        // Only what is on where its style is off, and off where that is on, asks for more than what is said here.
        let is_reversed = all.clone().any(|prl| prl.operand == [0x81]);
        let below = if is_reversed {
            let look = self.current().look.clone();
            self.sheet.below((paragraph, style), &look, &mut self.budget)?
        } else {
            Chars::default()
        };
        let (own, marks) = read_chars(all, &below, &self.fonts, &mut self.lost);
        Ok(Run { from: Some(stretch.clone()), style, own, marks, ..Run::default() })
    }

    /// Takes what is said of the text that comes, in the paragraph that is open.
    pub(super) fn set_run(&mut self, stretch: &Stretch) -> Result<(), Error> {
        if self.at.run.from.as_ref().is_some_and(|from| from.is_like(stretch)) {
            return Ok(());
        }
        let paragraph = self.current().build.as_ref().and_then(|build| build.paragraph.style);
        let run = self.run_of(stretch, paragraph)?;
        if run.marks.is_gone || run.marks.is_changed {
            self.lost.push((What::Revision, How::Dropped));
        }
        self.tell();
        self.at.run = run;
        Ok(())
    }

    /// What text of a script says in the model.
    pub(super) fn looks(&mut self, script: Script) -> Result<CharProps, Error> {
        if let Some(looks) = &self.at.run.looks[script as usize] {
            return Ok(looks.clone());
        }
        let story = self.current();
        let paragraph = story.build.as_ref().and_then(|build| build.paragraph.style);
        let look = story.look.clone();
        let of = (paragraph, self.at.run.style);
        let unsaid = self.sheet.unsaid(of, &look, script, &mut self.budget)?;
        let looks = self.at.run.own.of(script).over(&unsaid);
        self.at.run.looks[script as usize] = Some(looks.clone());
        Ok(looks)
    }

    fn has_signs(&mut self) -> bool {
        if let Some(known) = self.at.run.has_signs {
            return known;
        }
        let story = self.current();
        let paragraph = story.build.as_ref().and_then(|build| build.paragraph.style);
        let look = story.look.clone();
        let run = &self.at.run;
        let font = run.own.font.or_else(|| self.sheet.font(paragraph, run.style, &look));
        let has_signs = font.is_some_and(|font| self.fonts.has_signs(font));
        self.at.run.has_signs = Some(has_signs);
        has_signs
    }

    /// Puts text without control characters in the paragraph, each script with its own looks.
    pub(super) fn put_text(&mut self, text: &str) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        let has_signs = self.has_signs();
        let is_complex = {
            let run = &self.at.run;
            let of_style = self.sheet.full(run.style).and_then(|full| full.chars.is_complex);
            run.own.is_complex.or(of_style) == Some(true)
        };
        let mut script = Script::West;
        let mut piece = String::new();
        for c in text.chars() {
            let c = if has_signs { sign(c) } else { c };
            let own = if is_complex { Some(Script::Complex) } else { script_of(c) };
            if let Some(own) = own.filter(|own| *own != script) {
                self.put_piece(&mut piece, script)?;
                script = own;
            }
            piece.push(c);
        }
        self.put_piece(&mut piece, script)
    }

    fn put_piece(&mut self, piece: &mut String, script: Script) -> Result<(), Error> {
        if piece.is_empty() {
            return Ok(());
        }
        let props = self.looks(script)?;
        self.put_with(props, InlineKind::Text(std::mem::take(piece)))
    }

    /// Puts something in the paragraph that looks as the text around it.
    pub(super) fn put(&mut self, kind: InlineKind) -> Result<(), Error> {
        let props = self.looks(Script::West)?;
        self.put_with(props, kind)
    }

    pub(super) fn put_with(&mut self, props: CharProps, kind: InlineKind) -> Result<(), Error> {
        let style = self.at.run.style;
        self.put_inline(Inline { style, props, ..Inline::new(kind) })
    }

    /// A sign by its code in a font.
    pub(super) fn put_sign(
        &mut self,
        code: u32,
        font: Option<(Option<std::sync::Arc<str>>, bool)>,
        size: Option<Length>,
    ) -> Result<(), Error> {
        let mut props = self.looks(Script::West)?;
        let has_signs = font.as_ref().is_none_or(|(_, has_signs)| *has_signs);
        let is_own = has_signs || (0xf020..=0xf0ff).contains(&code);
        if let Some((Some(name), _)) = font {
            props.font = Some(name);
        }
        props.size = size.or(props.size);
        let c = char::from_u32(code).filter(|c| !c.is_control() || is_own && *c >= '\u{80}');
        match c {
            Some(c @ '\u{80}'..='\u{9f}') => {
                let c = char::from_u32(0xf000 + u32::from(c)).unwrap_or(c);
                self.put_with(props, InlineKind::Text(c.to_string()))
            }
            Some(c) => self.put_with(props, InlineKind::Text((if is_own { sign(c) } else { c }).to_string())),
            None => {
                self.lose(What::Character, How::Dropped);
                Ok(())
            }
        }
    }

    /// Puts an end of a place with a name where the text is, or before the next paragraph.
    pub(super) fn mark(&mut self, mark: Bookmark) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        let inline = Inline::new(InlineKind::Bookmark(mark));
        let story = self.current();
        let field = story.fields.iter_mut().rev().find(|field| field.shows);
        match (&mut story.build, field) {
            (Some(_), Some(field)) => field.result.push(inline),
            (Some(build), None) => build.paragraph.inlines.push(inline),
            (None, _) => story.marks.push(inline),
        }
        Ok(())
    }
}

/// What two rows of changes say of where a paragraph is, the second after the first.
fn merged(first: Place, second: Place) -> Place {
    Place {
        item: ItemOf {
            list: second.item.list.or(first.item.list),
            level: second.item.level.or(first.item.level),
        },
        depth: first.depth.max(second.depth),
        ends_cell: first.ends_cell || second.ends_cell,
        ends_row: first.ends_row || second.ends_row,
        is_initial: first.is_initial || second.is_initial,
        is_framed: first.is_framed || second.is_framed,
        is_changed: first.is_changed || second.is_changed,
    }
}
