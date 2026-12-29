//! Paragraphs and the looks of the text in them.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{Block, CharProps, Inline, InlineKind, Label, Paragraph, StyleId, TabStop};
use docmeleon_word::read::chars::{Chars, Script};
use docmeleon_word::read::paras::{Frame, without_list};
use docmeleon_word::read::signs::{by_code, sign};

use super::Reader;
use super::properties::read_paras;
use super::styles::ItemOf;
use crate::names::{Node, val_of};

/// A paragraph while it is read.
#[derive(Debug, Default)]
pub(super) struct Build<'p> {
    pub(super) paragraph: Paragraph,
    /// What is said of it has been read.
    pub(super) is_known: bool,
    /// Its mark was taken out, and the text goes on in the next one.
    joins: bool,
    /// It is one large letter for the text of the next one.
    is_initial: bool,
    /// The section that ends with it.
    section: Option<Node<'p>>,
}

/// What is said of the text that is being read.
#[derive(Debug, Default)]
pub(super) struct Run {
    pub(super) style: Option<StyleId>,
    own: Chars,
    /// What that comes to in the model, for each script.
    looks: [Option<CharProps>; 3],
    /// Whether its font has signs.
    has_signs: Option<bool>,
}

impl<'p> Reader<'p> {
    pub(super) fn begin_paragraph(&mut self) -> Result<(), Error> {
        // One within another is a damaged file's.
        self.end_paragraph()?;
        self.budget.memory(size_of::<Paragraph>() + size_of::<Block>())?;
        let style = self.sheet.normal;
        let story = self.story();
        let mut inlines = std::mem::take(&mut story.carried);
        inlines.append(&mut story.marks);
        let paragraph = Paragraph { style, inlines, ..Paragraph::default() };
        story.build = Some(Build { paragraph, ..Build::default() });
        self.at.run = Run::default();
        Ok(())
    }

    /// Takes what is said of the paragraph; nothing if it has no `w:pPr`.
    pub(super) fn paragraph_props(&mut self, node: Option<&Node<'p>>) -> Result<(), Error> {
        let style = self.sheet.paragraph(node.and_then(|n| val_of(n, "pStyle")));
        let look = self.story().look.clone();
        let mut own = node.map(|n| read_paras(n, &mut self.lost)).unwrap_or_default();
        if self.at.stories.len() > 1 {
            // It is all of the table that is in the frame.
            own.frame = Frame::NONE;
        }
        let marks = node.and_then(|n| n.child("rPr"));
        let joins = marks.is_some_and(|m| m.child("del").is_some() || m.child("moveFrom").is_some());
        let changes = ["pPrChange", "rPrChange", "ins", "del", "moveFrom", "moveTo"];
        let is_changed = |n: &Node| changes.iter().any(|name| n.child(name).is_some());
        if node.is_some_and(is_changed) || marks.is_some_and(is_changed) {
            self.lost.push((What::Revision, How::Dropped));
        }

        let nothing = super::styles::Full::default();
        let full = self.sheet.full(style).unwrap_or(&nothing);
        let own_item = node.and_then(|n| n.child("numPr")).map(ItemOf::read).unwrap_or_default();
        let mut item = full.item.clone();
        let mut said = own;
        if own_item != ItemOf::default() {
            let is_other = own_item.list.is_some() && own_item.list != item.list;
            item = ItemOf {
                level: own_item.level.or(item.level.filter(|_| !is_other)),
                list: own_item.list.or(item.list),
            };
            match item.list() {
                Some(list) => {
                    if let Some(level) = self.lists.level(list, item.level.unwrap_or(0)) {
                        said = said.over(&level.known.paras);
                    }
                }
                None => {
                    let bare = without_list(&full.bare, &full.paras, &self.sheet.paras);
                    said.props = said.props.over(&bare);
                }
            }
        }
        said.props = said.props.over(&self.sheet.unsaid_paras(style, &look));
        let tabs = said.tab_count() + full.paras.tab_count();
        self.budget.memory(3 * tabs * size_of::<TabStop>())?;
        let below = full.paras.over(&self.sheet.paras);
        let all = said.over(&below);
        let props = said.beyond(&below, &all);
        let mut own = Vec::new();
        all.mark_room(&mut own);

        let of_mark = marks.map(|m| self.names.chars(m, &mut self.lost)).unwrap_or_default();
        let mark_style = marks.and_then(|m| val_of(m, "rStyle")).and_then(|id| self.sheet.character(id));
        let unsaid = self.sheet.unsaid((style, mark_style), &look, Script::West, &mut self.budget)?;
        let mark = of_mark.props.over(&unsaid).over(&self.sheet.beside_style(mark_style));

        let mut label = None;
        if let Some(list) = item.list().filter(|_| !joins) {
            let language = self.sheet.chars.props.language.clone();
            let level = item.level.unwrap_or(0);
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
                let inlines = self.lists.level(list, level).map(|of| of.known.show(text, &mark));
                label = Some(Label { inlines: inlines.unwrap_or_default(), item: Some(item) });
            }
        }
        let is_initial = node.and_then(|n| n.child("framePr")?.get("dropCap"));
        let is_initial = is_initial.is_some_and(|kind| matches!(kind, "drop" | "margin"));
        let section = node.and_then(|n| n.child("sectPr")).cloned();
        self.tell();
        if let Some(build) = &mut self.story().build {
            let paragraph = &mut build.paragraph;
            (paragraph.style, paragraph.props, paragraph.mark) = (style, props, mark);
            (paragraph.label, paragraph.own) = (label, own);
            (build.is_known, build.joins, build.is_initial) = (true, joins, is_initial);
            build.section = section;
        }
        Ok(())
    }

    pub(super) fn end_paragraph(&mut self) -> Result<(), Error> {
        let Some(build) = &self.story().build else { return Ok(()) };
        if !build.is_known {
            self.paragraph_props(None)?;
        }
        self.break_fields();
        let is_in_text = self.at.is_main && self.at.stories.len() == 1;
        let story = self.story();
        let Some(mut build) = story.build.take() else { return Ok(()) };
        let section = build.section.take().filter(|_| is_in_text);
        if (build.joins || build.is_initial) && section.is_none() {
            story.carried = build.paragraph.inlines;
            if build.is_initial {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            return Ok(());
        }
        story.blocks.push(Block::Paragraph(build.paragraph));
        story.blocks.append(&mut story.boxes);
        self.count += 1;
        if let Some(node) = section {
            let blocks = std::mem::take(&mut self.story().blocks);
            let mut section = self.section(Some(&node))?;
            section.blocks = blocks;
            self.budget.memory(size_of_val(&section))?;
            self.document.sections.push(section);
            self.story().width = self.width_of_section(self.document.sections.len());
        }
        Ok(())
    }

    // Text.

    /// Takes a `w:rPr` of the text that comes.
    pub(super) fn run_props(&mut self, node: &Node) {
        let own = self.names.chars(node, &mut self.lost);
        let style = val_of(node, "rStyle").and_then(|id| self.sheet.character(id));
        if ["rPrChange", "ins", "del"].iter().any(|name| node.child(name).is_some()) {
            self.lost.push((What::Revision, How::Dropped));
        }
        self.tell();
        self.at.run = Run { style, own, ..Run::default() };
    }

    /// What text of a script says in the model.
    pub(super) fn looks(&mut self, script: Script) -> Result<CharProps, Error> {
        if let Some(looks) = &self.at.run.looks[script as usize] {
            return Ok(looks.clone());
        }
        let story = self.story();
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
        let story = self.story();
        let paragraph = story.build.as_ref().and_then(|build| build.paragraph.style);
        let look = story.look.clone();
        let run = &self.at.run;
        let own = run.own.props.font.as_deref();
        let font = own.or_else(|| self.sheet.font(paragraph, run.style, &look));
        let has_signs = font.is_some_and(|font| self.names.has_signs(font));
        self.at.run.has_signs = Some(has_signs);
        has_signs
    }

    /// Puts text in the paragraph, each script with its own looks.
    pub(super) fn put_text(&mut self, text: &str) -> Result<(), Error> {
        if text.is_empty() || self.put_in_mark(text)? {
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
            let c = match c {
                '\t' => {
                    self.put_piece(&mut piece, script)?;
                    self.put(InlineKind::Tab)?;
                    continue;
                }
                '\n' | '\r' => ' ',
                c if c.is_control() => continue,
                c if has_signs => sign(c),
                c => c,
            };
            let own = if is_complex { Some(Script::Complex) } else { Script::of(c) };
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
        font: Option<&str>,
        size: Option<Length>,
    ) -> Result<(), Error> {
        let mut props = self.looks(Script::West)?;
        let is_own = font.is_none_or(|font| self.names.has_signs(font)) || (0xf020..=0xf0ff).contains(&code);
        if let Some(font) = font {
            props.font = Some(self.names.known(font));
        }
        props.size = size.or(props.size);
        match by_code(code, is_own) {
            Some(c) => self.put_with(props, InlineKind::Text(c.to_string())),
            None => {
                self.lose(What::Character, How::Dropped);
                Ok(())
            }
        }
    }
}
