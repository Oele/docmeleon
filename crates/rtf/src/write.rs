//! From a document to an RTF file.
//!
//! RTF repeats in the text what its styles say, for programs without styles. So the writer gives every run and every
//! paragraph all that it comes to.

mod list;
mod properties;
mod table;

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Rgb, What};
use docmeleon_packing::{charset, language};
use docmeleon_text::{
    Bands, Block, Bookmark, Border, Borders, Break, CharProps, Document, Field, FieldKind, FontFamily,
    Inline, InlineKind, NoteId, NoteKind, NoteNumbers, NumberKind, NumbersAgain, Own, ParaProps, Paragraph,
    PictureKind, PlacedPicture, Position, Section, SectionStart, Sides, Style, StyleId, StyleKind, Symbol,
    VerticalAlign,
};

use crate::file::Tokens;
use crate::kept::{self, Kept, List};
use crate::read::DESCRIPTION;
use crate::symbol::is_shown;
use crate::{File, NAME, numbers};
use list::Lists;

/// Writes a document as an RTF file, and says what of it is not in the file.
pub fn write(document: &Document, limits: &Limits) -> Result<(File<'static>, Losses), Error> {
    let mut writer = Writer {
        document,
        out: Tokens::default(),
        budget: Budget::new(limits),
        losses: Losses::new(),
        paragraph: 0,
        depth: 0,
        fonts: Vec::new(),
        font_numbers: HashMap::new(),
        colors: Vec::new(),
        color_numbers: HashMap::new(),
        full: Arc::from([]),
        used_notes: 0,
        lists: Lists::default(),
        options: Kept::default(),
        has_hyphens: false,
        east: None,
        in_fields: 0,
        paid: 0,
    };
    writer.options = writer.kept_with(&document.own, &kept::DOCUMENT)?.unwrap_or_else(Kept::plain);
    writer.east = document
        .own
        .iter()
        .find(|own| own.format == NAME && own.key == kept::EAST && own.data.len() < 100)
        .and_then(|own| std::str::from_utf8(&own.data).ok().map(Arc::from));
    // Other words than these about it are kept only where words are parted, be it that no paragraph is about it.
    writer.has_hyphens = writer.options.has_kind_of("hyph");
    writer.collect()?;
    writer.document()?;
    Ok((writer.out.file(), writer.losses))
}

/// How a block ends, or that it is in a cell and how.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EndWith {
    Paragraph,
    Section,
    Cell,
    /// By the end of its group: after a `\par` a note would have another paragraph.
    Note,
}

struct Writer<'a> {
    document: &'a Document,
    out: Tokens,
    budget: Budget,
    losses: Losses,
    /// The number of the paragraph being written.
    paragraph: u64,
    /// How deep notes, tables and fields are in each other.
    depth: usize,
    /// Fonts by name and whether it is for codes that only the font can show.
    fonts: Vec<(Arc<str>, bool)>,
    font_numbers: HashMap<(Arc<str>, bool), i32>,
    colors: Vec<Rgb>,
    color_numbers: HashMap<Rgb, i32>,
    /// What each style comes to, without the document's defaults.
    full: Arc<[(CharProps, ParaProps)]>,
    used_notes: usize,
    lists: Lists,
    /// Word's options for the layout.
    options: Kept,
    /// Words are parted somewhere.
    has_hyphens: bool,
    /// The font for letters of East Asia, if spaces are to have their width from it.
    east: Option<Arc<str>>,
    /// How many fields the text is in.
    in_fields: usize,
    /// How many tokens are paid for.
    paid: usize,
}

/// How deep fields are in each other at most. Each is three groups or four, and readers take only so many.
const MOST_FIELDS: usize = 30;

/// About how much memory a token takes.
const TOKEN: usize = 48;

/// Whether only its font can show a character: a code of a font of signs.
fn is_sign(c: char) -> bool {
    matches!(c, '\u{f020}'..='\u{f0ff}')
}

/// Twips, as a control word can have them.
fn twips(length: Length) -> i32 {
    length.in_units(docmeleon_core::Unit::TWIP).clamp(i64::from(-i32::MAX), i64::from(i32::MAX)) as i32
}

/// The sides of a paragraph, in the order in which RTF has them.
fn sides<T: Copy>(sides: &Sides<T>) -> [(&'static str, T); 4] {
    [("brdrt", sides.top), ("brdrl", sides.left), ("brdrb", sides.bottom), ("brdrr", sides.right)]
}

impl Writer<'_> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    /// Goes into something that may have others like it in it. [`Writer::leave`] goes out.
    fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    // The fonts and colours, which have to be known before the text.

    fn collect(&mut self) -> Result<(), Error> {
        let document = self.document;
        self.collect_chars(&document.default_chars, false);
        self.collect_paras(&document.default_paras);
        if let Some(name) = self.east.clone() {
            self.collect_font(name, false);
        }
        self.full = document.styles_in_full(&mut self.budget)?.into();
        for style in &document.styles {
            self.budget.work(1)?;
            self.collect_chars(&style.chars, false);
            self.collect_paras(&style.paras);
            self.collect_own(&style.own)?;
        }
        for section in &document.sections {
            for bands in [&section.headers, &section.footers] {
                for blocks in [&bands.first, &bands.other, &bands.even].into_iter().flatten() {
                    self.collect_blocks(blocks)?;
                }
            }
            self.collect_blocks(&section.blocks)?;
        }
        document.notes.iter().try_for_each(|note| self.collect_blocks(&note.blocks))?;
        self.collect_lists()
    }

    fn collect_blocks(&mut self, blocks: &[Block]) -> Result<(), Error> {
        self.enter()?;
        for block in blocks {
            self.budget.work(1)?;
            match block {
                Block::Paragraph(p) => {
                    self.collect_chars(&p.mark, false);
                    self.collect_paras(&p.props);
                    self.collect_own(&p.own)?;
                    self.collect_inlines(p.typed_label(), p.style)?;
                    self.collect_inlines(&p.inlines, p.style)?;
                }
                Block::Table(table) => {
                    for cell in table.rows.iter().flat_map(|row| &row.cells) {
                        let sides =
                            [cell.borders.top, cell.borders.right, cell.borders.bottom, cell.borders.left];
                        sides.into_iter().flatten().for_each(|border| self.collect_color(border.color));
                        self.collect_color(cell.fill);
                        self.collect_blocks(&cell.blocks)?;
                    }
                }
            }
        }
        self.leave();
        Ok(())
    }

    fn collect_inlines(&mut self, inlines: &[Inline], style: Option<StyleId>) -> Result<(), Error> {
        self.enter()?;
        for inline in inlines {
            self.budget.work(1)?;
            self.collect_chars(&inline.props, false);
            match &inline.kind {
                InlineKind::Text(text) if text.contains(is_sign) => {
                    let chars = self.chars_at(&inline.props, inline.style, style);
                    self.collect_chars(&chars, true);
                }
                InlineKind::Note(id) if self.has_sign_as_mark(*id) => {
                    let chars = self.chars_at(&inline.props, inline.style, style);
                    self.collect_chars(&chars, true);
                }
                InlineKind::Field(field) => self.collect_inlines(&field.result, style)?,
                _ => {}
            }
        }
        self.leave();
        Ok(())
    }

    fn has_sign_as_mark(&self, id: NoteId) -> bool {
        let note = self.document.notes.get(id.0 as usize);
        note.and_then(|note| note.mark.as_deref()).is_some_and(|mark| mark.contains(is_sign))
    }

    fn collect_paras(&mut self, paras: &ParaProps) {
        if let Some(Borders { sides: Sides { top, right, bottom, left }, between, .. }) = &paras.borders {
            for border in [top, right, bottom, left, between].into_iter().flatten() {
                self.collect_color(border.color);
            }
        }
        paras.background.into_iter().for_each(|color| self.collect_color(color));
        self.has_hyphens |= paras.hyphenation == Some(true);
    }

    fn collect_chars(&mut self, chars: &CharProps, has_signs: bool) {
        if let Some(name) = &chars.font {
            self.collect_font(name.clone(), has_signs);
        }
        [chars.color, chars.background].into_iter().flatten().for_each(|color| self.collect_color(color));
    }

    fn collect_font(&mut self, name: Arc<str>, has_signs: bool) {
        let key = (name, has_signs);
        if !self.font_numbers.contains_key(&key) {
            self.font_numbers.insert(key.clone(), self.fonts.len() as i32);
            self.fonts.push(key);
        }
    }

    /// The colours of what is kept of a paragraph.
    fn collect_own(&mut self, own: &[Own]) -> Result<(), Error> {
        for list in [&kept::BORDERS, &kept::SHADING] {
            let kept = self.kept_with(own, list)?.unwrap_or_default();
            let colors = kept.iter().filter(|(word, _)| kept::is_color(word));
            colors.map(|(_, n)| kept::color_of(n)).for_each(|color| self.collect_color(color));
        }
        Ok(())
    }

    fn collect_color(&mut self, color: Color) {
        if let Color::Rgb(rgb) = color
            && !self.color_numbers.contains_key(&rgb)
        {
            self.colors.push(rgb);
            // The first entry of the table is the colour that a program takes by itself.
            self.color_numbers.insert(rgb, self.colors.len() as i32);
        }
    }

    fn color(&self, color: Color) -> i32 {
        match color {
            Color::Auto => 0,
            Color::Rgb(rgb) => self.color_numbers.get(&rgb).copied().unwrap_or(0),
        }
    }

    /// What characters come to in styles that are at hand.
    fn chars_at(&self, own: &CharProps, style: Option<StyleId>, paragraph: Option<StyleId>) -> CharProps {
        let of = |id: Option<StyleId>| Some(&self.full.get(id?.0 as usize)?.0);
        [of(style), of(paragraph), Some(&self.document.default_chars)]
            .into_iter()
            .flatten()
            .fold(own.clone(), |props, below| props.over(below))
    }

    /// What only the styles say of characters.
    fn chars_of_styles(&self, style: Option<StyleId>, paragraph: Option<StyleId>) -> CharProps {
        let of = |id: Option<StyleId>| Some(&self.full.get(id?.0 as usize)?.0);
        [of(style), of(paragraph)]
            .into_iter()
            .flatten()
            .fold(CharProps::default(), |props, below| props.over(below))
    }

    /// How a paragraph stands.
    fn paras_at(&self, own: &ParaProps, style: Option<StyleId>) -> ParaProps {
        let below = style.and_then(|id| self.full.get(id.0 as usize)).map(|full| own.over(&full.1));
        below.as_ref().unwrap_or(own).over(&self.document.default_paras)
    }

    // The start of the file.

    fn document(&mut self) -> Result<(), Error> {
        let document = self.document;
        self.out.open();
        self.out.number("rtf", 1);
        self.out.word("ansi");
        self.out.number("ansicpg", i32::from(charset::WINDOWS_WEST));
        let default_font = document.default_chars.font.clone();
        if let Some(number) = default_font.and_then(|name| self.font_numbers.get(&(name, false)).copied()) {
            self.out.number("deff", number);
        }
        if let Some(number) = self.east.take().and_then(|name| self.font_numbers.get(&(name, false)).copied())
        {
            self.out.number("stshfdbch", number);
        }
        let default_language = document.default_chars.language.as_deref().and_then(language::number);
        if let Some(number) = default_language {
            self.out.number("deflang", number.into());
        }
        self.out.number("uc", 1);
        self.out.line();
        self.fonts_and_colors();
        self.defaults()?;
        self.styles()?;
        self.list_tables()?;
        self.info();
        self.pages();
        for (i, section) in document.sections.iter().enumerate() {
            self.section(section, i + 1 == document.sections.len())?;
        }
        if document.sections.is_empty() {
            self.out.word("par");
        }
        self.out.close();
        self.out.line();
        if document.notes.len() > self.used_notes {
            self.lose(What::Note, How::Dropped);
        }
        for own in document.own.iter().chain(document.sections.iter().flat_map(|section| &section.own)) {
            if own.format != NAME {
                self.losses.add(What::Own, How::Dropped, Place::Document);
            }
        }
        Ok(())
    }

    fn fonts_and_colors(&mut self) {
        if !self.fonts.is_empty() {
            self.out.open();
            self.out.word("fonttbl");
            let known = self.document.known_fonts();
            for (i, (name, has_signs)) in std::mem::take(&mut self.fonts).into_iter().enumerate() {
                let font = known.get(&name);
                self.out.open();
                self.out.number("f", i as i32);
                self.out.word(match font.family {
                    FontFamily::Roman => "froman",
                    FontFamily::Swiss => "fswiss",
                    FontFamily::Modern => "fmodern",
                    FontFamily::Script => "fscript",
                    FontFamily::Decorative => "fdecor",
                    _ => "fnil",
                });
                self.out.number("fcharset", if has_signs { 2 } else { 0 });
                if let Some(is_fixed) = font.is_fixed {
                    self.out.number("fprq", if is_fixed { 1 } else { 2 });
                }
                if let Some(other) = &font.other {
                    self.out.open();
                    self.out.star();
                    self.out.word("falt");
                    self.plain_text(other);
                    self.out.close();
                }
                self.name(&name, What::Font);
                self.out.close();
            }
            self.out.close();
            self.out.line();
        }
        if !self.colors.is_empty() {
            self.out.open();
            self.out.word("colortbl");
            self.out.text(b";");
            for rgb in std::mem::take(&mut self.colors) {
                let bytes = rgb.to_bytes();
                if Rgb::from_bytes(bytes) != rgb {
                    self.lose(What::CharacterFormat, How::Approximated);
                }
                for (name, part) in ["red", "green", "blue"].into_iter().zip(bytes) {
                    self.out.number(name, part.into());
                }
                self.out.text(b";");
            }
            self.out.close();
            self.out.line();
        }
    }

    /// A name in a table, and the semicolon that ends it.
    fn name(&mut self, name: &str, what: What) {
        if name.contains(';') {
            self.losses.add(what, How::Approximated, Place::Document);
        }
        // A word before it would take its first letter.
        self.plain_text(&name.replace(';', ","));
        self.out.text(b";");
    }

    fn defaults(&mut self) -> Result<(), Error> {
        let document = self.document;
        // What is said here already is in `\deff` and `\deflang`.
        let chars = CharProps { font: None, language: None, ..document.default_chars.clone() };
        if !chars.is_empty() {
            self.out.open();
            self.out.star();
            self.out.word("defchp");
            self.chars(&chars, None);
            self.out.close();
        }
        if !document.default_paras.is_empty() {
            self.out.open();
            self.out.star();
            self.out.word("defpap");
            self.paras(&document.default_paras, None);
            self.lines_and_color(&[], &document.default_paras, &ParaProps::default())?;
            if self.has_hyphens && document.default_paras.hyphenation == Some(false) {
                self.out.number("hyphpar", 0);
            }
            self.out.close();
        }
        self.out.line();
        Ok(())
    }

    fn styles(&mut self) -> Result<(), Error> {
        let document = self.document;
        if document.styles.is_empty() {
            return Ok(());
        }
        self.out.open();
        self.out.word("stylesheet");
        for (i, style) in document.styles.iter().enumerate() {
            self.out.line();
            self.style(i, style)?;
        }
        self.out.close();
        self.out.line();
        Ok(())
    }

    /// The number of a style. 0 would be that of all paragraphs that name none.
    fn number_of(&self, id: StyleId) -> Option<i32> {
        i32::try_from(id.0).ok().filter(|&n| (n as usize) < self.document.styles.len()).map(|n| n + 1)
    }

    fn style(&mut self, i: usize, style: &Style) -> Result<(), Error> {
        let document = self.document;
        let number = i as i32 + 1;
        let same_kind = |id: &StyleId| document.style(*id).is_some_and(|other| other.kind == style.kind);
        let base = style.based_on.filter(same_kind);
        let full = self.full.clone();
        let nothing = Default::default();
        let (base_chars, base_paras) = base.and_then(|id| full.get(id.0 as usize)).unwrap_or(&nothing);
        self.out.open();
        match style.kind {
            StyleKind::Character => {
                self.out.star();
                self.out.number("cs", number);
                self.out.word("additive");
                let chars = self.full[i].0.clone();
                self.chars(&chars, None);
            }
            StyleKind::Paragraph => {
                self.out.number("s", number);
                let paras = self.paras_at(&ParaProps::default(), Some(StyleId(i as u32)));
                self.paras(&paras, Some(base_paras));
                self.rest_of_paragraph(&style.own, &paras, base_paras)?;
                style.item.into_iter().for_each(|item| self.item_of_style(item, base));
                let mut chars = self.chars_at(&CharProps::default(), None, Some(StyleId(i as u32)));
                // That a style has the default font is not said unless it was, just as Word does. If it is, LibreOffice takes
                // the font for letters of East Asia, and with it the width of double spaces, from elsewhere.
                let default = &document.default_chars.font;
                let is_named = style.own.iter().any(|own| own.format == NAME && own.key == kept::NAMED);
                let is_default = |font: &Option<Arc<str>>| font == default;
                if !is_named
                    && is_default(&chars.font)
                    && (base_chars.font.is_none() || is_default(&base_chars.font))
                {
                    chars.font = None;
                }
                self.chars(&chars, Some(base_chars));
            }
        }
        if let Some(base) = base.and_then(|id| self.number_of(id)) {
            self.out.number("sbasedon", base);
        }
        let next = style.next.filter(same_kind).and_then(|id| self.number_of(id));
        if style.kind == StyleKind::Paragraph {
            self.out.number("snext", next.unwrap_or(number));
        }
        self.name(&style.name, What::Style);
        self.out.close();
        Ok(())
    }

    fn info(&mut self) {
        let info = &self.document.info;
        let parts = [
            ("title", &info.title),
            ("subject", &info.subject),
            ("author", &info.author),
            ("keywords", &info.keywords),
            ("doccomm", &info.comment),
        ];
        if parts.iter().all(|(_, text)| text.is_none()) {
            return;
        }
        self.out.open();
        self.out.word("info");
        for (word, text) in parts {
            if let Some(text) = text {
                self.out.open();
                self.out.word(word);
                for (i, line) in text.split('\n').enumerate() {
                    if i > 0 {
                        self.out.hex(b'\r');
                        self.out.hex(b'\n');
                    }
                    self.plain_text(line);
                }
                self.out.close();
            }
        }
        self.out.close();
        self.out.line();
    }

    /// The pages of the document, which are those of the first section.
    fn pages(&mut self) {
        let document = self.document;
        if let Some(section) = document.sections.first() {
            let page = &section.page;
            for (word, length) in [
                ("paperw", page.width),
                ("paperh", page.height),
                ("margl", page.margins.left),
                ("margr", page.margins.right),
                ("margt", page.margins.top),
                ("margb", page.margins.bottom),
                ("gutter", page.gutter),
            ] {
                self.out.number(word, twips(length));
            }
            if page.width > page.height {
                self.out.word("landscape");
            }
        }
        if let Some(tab) = document.default_tab {
            self.out.number("deftab", twips(tab));
        }
        if document.even_pages_differ {
            self.out.word("facingp");
        }
        if document.mirrored_margins {
            self.out.word("margmirror");
        }
        if document.shared_room {
            self.out.word("htmautsp");
        }
        let mut options = std::mem::take(&mut self.options);
        if self.has_hyphens {
            self.out.number("hyphauto", 1);
        }
        let has_endnotes = document.notes.iter().any(|note| note.kind == NoteKind::Endnote);
        for (numbers, is_endnote, is_said) in
            [(&document.footnotes, false, false), (&document.endnotes, true, has_endnotes)]
        {
            self.note_numbers(numbers, is_endnote, is_said, &mut options);
        }
        // Notes stand where the model says, unless the file they come from said it otherwise.
        if !["ftntj", "enddoc", "endnotes"].iter().any(|word| options.has(word)) {
            self.out.word("ftnbj");
        }
        if !["aendnotes", "aftnbj", "aftntj"].iter().any(|word| options.has(word)) {
            self.out.word("aenddoc");
        }
        self.kept(&options);
        self.out.line();
    }

    /// How all notes of a kind are numbered. With `is_said` also if they have Arabic numbers.
    fn note_numbers(&mut self, numbers: &NoteNumbers, is_endnote: bool, is_said: bool, options: &mut Kept) {
        let start = if is_endnote { "aftn" } else { "ftn" };
        if numbers.start != 1 {
            self.out.number(&format!("{start}start"), i32::try_from(numbers.start).unwrap_or(i32::MAX));
        }
        match numbers.again {
            NumbersAgain::Never => {}
            NumbersAgain::Section => self.out.word(&format!("{start}restart")),
            NumbersAgain::Page if is_endnote => self.lose(What::Note, How::Approximated),
            NumbersAgain::Page => self.out.word("ftnrstpg"),
        }
        let kinds = format!("{start}n");
        if numbers.kind != NumberKind::Decimal {
            // It holds in place of what is kept.
            options.retain(|word| !word.starts_with(&kinds));
        } else if options.has_kind_of(&kinds) || !is_said {
            return;
        }
        match numbers::for_notes(numbers.kind) {
            Some(end) => self.out.word(&format!("{kinds}{end}")),
            None => self.lose(What::Note, How::Approximated),
        }
    }

    /// The words of a list that go along with something. They are written at once, so what is written pays for the memory.
    fn kept_with(&mut self, own: &[Own], list: &List) -> Result<Option<Kept>, Error> {
        self.budget.work(own.iter().filter(|own| own.key == list.key).map(|own| own.data.len()).sum())?;
        Ok(Kept::of(own, list))
    }

    /// Words of RTF that the document came with.
    fn kept(&mut self, kept: &Kept) {
        for (word, n) in kept.iter() {
            let number = if kept::is_color(word) { Some(self.color(kept::color_of(n))) } else { n };
            match number {
                Some(0) if kept::is_color(word) => {}
                Some(n) => self.out.number(word, n),
                None => self.out.word(word),
            }
        }
    }

    /// What else is said of a paragraph or a style, on top of a style that comes to what is `below`.
    fn rest_of_paragraph(&mut self, own: &[Own], paras: &ParaProps, below: &ParaProps) -> Result<(), Error> {
        let frame = self.kept_with(own, &kept::FRAME)?.unwrap_or_default();
        self.kept(&frame);
        self.lines_and_color(own, paras, below)?;
        if self.has_hyphens {
            let has_hyphens = |paras: &ParaProps| {
                paras.hyphenation.or(self.document.default_paras.hyphenation).unwrap_or(false)
            };
            match has_hyphens(paras) {
                false => self.out.number("hyphpar", 0),
                true if !has_hyphens(below) => self.out.number("hyphpar", 1),
                true => {}
            }
        }
        for (word, n) in self.kept_with(own, &kept::SPACING)?.unwrap_or_default().iter() {
            let length = if word == "sbauto" { paras.above } else { paras.below };
            if n == Some(twips(length.unwrap_or_default())) {
                self.out.number(word, 1);
            }
        }
        Ok(())
    }

    /// The lines around a paragraph and the colour behind it. What the file it came from said of them holds if it still says
    /// the same.
    fn lines_and_color(&mut self, own: &[Own], paras: &ParaProps, below: &ParaProps) -> Result<(), Error> {
        let borders = paras.borders.unwrap_or_default();
        let lines = self.kept_with(own, &kept::BORDERS)?.filter(|kept| kept.borders().0 == borders);
        if let Some(kept) = lines {
            self.kept(&kept);
        } else {
            let was = below.borders.unwrap_or_default();
            let all = sides(&borders.sides).into_iter().zip(sides(&was.sides)).zip(sides(&borders.room));
            for (((word, line), (_, was)), (_, room)) in all {
                self.line_of_paragraph(word, line, was, room);
            }
            self.line_of_paragraph("brdrbtw", borders.between, was.between, Length::ZERO);
        }
        let color = paras.background.unwrap_or_default();
        let shading = self.kept_with(own, &kept::SHADING)?.filter(|kept| kept.background().0 == color);
        if let Some(kept) = shading {
            self.kept(&kept);
        } else if color != Color::Auto || below.background.is_some_and(|below| below != color) {
            let number = self.color(color);
            self.out.number("cbpat", number);
        }
        Ok(())
    }

    /// A line of a paragraph, or that there is none where the style has one. By the specification that need not be said, but
    /// LibreOffice takes a box from the style.
    fn line_of_paragraph(&mut self, word: &str, line: Option<Border>, below: Option<Border>, room: Length) {
        match line {
            Some(line) => {
                self.border(word, line);
                if room != Length::ZERO {
                    self.out.number("brsp", twips(room));
                }
            }
            None if below.is_some() => {
                self.out.word(word);
                self.out.word("brdrnone");
            }
            None => {}
        }
    }

    // Sections.

    fn section(&mut self, section: &Section, is_last: bool) -> Result<(), Error> {
        self.out.word("sectd");
        self.out.word(match section.start {
            SectionStart::Page => "sbkpage",
            SectionStart::Continuous => "sbknone",
            SectionStart::Column => "sbkcol",
            SectionStart::EvenPage => "sbkeven",
            SectionStart::OddPage => "sbkodd",
        });
        let (page, first) = (&section.page, &self.document.sections[0].page);
        for (word, length, same) in [
            ("pgwsxn", page.width, first.width),
            ("pghsxn", page.height, first.height),
            ("marglsxn", page.margins.left, first.margins.left),
            ("margrsxn", page.margins.right, first.margins.right),
            ("margtsxn", page.margins.top, first.margins.top),
            ("margbsxn", page.margins.bottom, first.margins.bottom),
            ("guttersxn", page.gutter, first.gutter),
        ] {
            if length != same {
                self.out.number(word, twips(length));
            }
        }
        if page.width > page.height {
            self.out.word("lndscpsxn");
        }
        self.out.number("headery", twips(page.header));
        self.out.number("footery", twips(page.footer));
        self.out.number("cols", section.columns.count.max(1).into());
        self.out.number("colsx", twips(section.columns.gap));
        if section.columns.line {
            self.out.word("linebetcol");
        }
        if let Some(n) = section.first_page {
            self.out.word("pgnrestart");
            self.out.number("pgnstarts", i32::try_from(n).unwrap_or(i32::MAX));
        }
        if section.first_page_differs {
            self.out.word("titlepg");
        }
        let uneven = &section.columns.uneven;
        if uneven.len() == usize::from(section.columns.count) {
            for (n, column) in (1..).zip(uneven) {
                self.budget.memory(3 * TOKEN)?;
                self.out.number("colno", n);
                self.out.number("colw", twips(column.width));
                if column.gap != Length::ZERO || usize::from(section.columns.count) != n as usize {
                    self.out.number("colsr", twips(column.gap));
                }
            }
        } else if !uneven.is_empty() {
            self.lose(What::Section, How::Approximated);
        }
        let mut kept = self.kept_with(&section.own, &kept::SECTION)?.unwrap_or_default();
        // What the model has holds in place of what is kept.
        if section.page_numbers != NumberKind::Decimal {
            kept.keep(&kept::SECTION, "pgndec", None);
            match numbers::for_pages(section.page_numbers) {
                Some(word) => self.out.word(word),
                None => self.lose(What::Section, How::Approximated),
            }
        }
        if section.align != VerticalAlign::Top {
            kept.keep(&kept::SECTION, "vertalt", None);
            self.out.word(if section.align == VerticalAlign::Middle { "vertalc" } else { "vertalb" });
        }
        self.kept(&kept);
        self.out.line();
        self.bands(&section.headers, "header")?;
        self.bands(&section.footers, "footer")?;
        self.blocks(&section.blocks, if is_last { EndWith::Paragraph } else { EndWith::Section }, 0)
    }

    fn bands(&mut self, bands: &Bands, word: &str) -> Result<(), Error> {
        let other = if self.document.even_pages_differ { "r" } else { "" };
        for (blocks, pages) in [(&bands.first, "f"), (&bands.other, other), (&bands.even, "l")] {
            if let Some(blocks) = blocks {
                self.out.open();
                self.out.word(&format!("{word}{pages}"));
                self.blocks(blocks, EndWith::Paragraph, 0)?;
                self.out.close();
                self.out.line();
            }
        }
        Ok(())
    }

    /// Writes blocks that are in so many tables, of which the last ends so.
    fn blocks(&mut self, blocks: &[Block], end: EndWith, tables: usize) -> Result<(), Error> {
        self.enter()?;
        for (i, block) in blocks.iter().enumerate() {
            let is_last = i + 1 == blocks.len();
            match block {
                Block::Paragraph(p) => {
                    self.paragraph(p, if is_last { end } else { EndWith::Paragraph }, tables)?;
                }
                Block::Table(table) => {
                    if matches!(blocks.get(i + 1), Some(Block::Table(_))) {
                        // Without anything between them they are one.
                        self.lose(What::Table, How::Approximated);
                    }
                    self.table(table, tables + 1)?;
                }
            }
        }
        // Only a paragraph can end a cell or a section.
        let is_needed = matches!(end, EndWith::Cell | EndWith::Section);
        if is_needed && !matches!(blocks.last(), Some(Block::Paragraph(_))) {
            if !blocks.is_empty() {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            self.paragraph(&Paragraph::default(), end, tables)?;
        } else if blocks.is_empty() {
            self.paragraph(&Paragraph::default(), end, tables)?;
        }
        self.leave();
        Ok(())
    }

    // Paragraphs.

    fn paragraph(&mut self, p: &Paragraph, end: EndWith, tables: usize) -> Result<(), Error> {
        self.budget.work(1)?;
        self.budget.memory(64)?;
        self.out.word("pard");
        self.out.word("plain");
        if tables > 0 {
            self.out.word("intbl");
            self.out.number("itap", i32::try_from(tables).unwrap_or(i32::MAX));
        }
        if p.style.is_some_and(|id| self.document.style(id).is_none_or(|s| s.kind != StyleKind::Paragraph)) {
            self.lose(What::Style, How::Dropped);
        }
        let style =
            p.style.filter(|&id| self.document.style(id).is_some_and(|s| s.kind == StyleKind::Paragraph));
        if let Some(number) = style.and_then(|id| self.number_of(id)) {
            self.out.number("s", number);
        }
        let full = self.full.clone();
        let nothing = Default::default();
        let (chars, paras) = style.and_then(|id| full.get(id.0 as usize)).unwrap_or(&nothing);
        let props = self.paras_at(&p.props, style);
        self.paras(&props, Some(paras));
        self.rest_of_paragraph(&p.own, &props, paras)?;
        let is_item = self.item(p, style, &props);
        // If the mark is raised, that is said in a group around it, as Word does. Otherwise LibreOffice 26.2 forgets the
        // indents of the next paragraph, if that begins with a raised character.
        let mut mark = self.chars_at(&p.mark, None, style);
        let is_raised = mark.position == Some(Position::Super) && end != EndWith::Note;
        if is_raised {
            mark.position = Some(Position::Normal);
        }
        self.chars(&mark, Some(chars));
        if p.label.is_some() && !is_item {
            self.lose(What::List, How::Replaced);
        }
        // For programs that do not know lists.
        let has_label = is_item && !p.typed_label().is_empty();
        if has_label {
            self.out.open();
            self.out.word("listtext");
        }
        self.inlines(p.typed_label(), style)?;
        if has_label {
            self.out.close();
        }
        self.inlines(&p.inlines, style)?;
        if p.own.iter().any(|own| own.format != NAME) {
            self.lose(What::Own, How::Dropped);
        }
        if is_raised {
            self.out.open();
            self.out.word("super");
        }
        match (end, tables) {
            (EndWith::Paragraph, _) => self.out.word("par"),
            (EndWith::Section, _) => self.out.word("sect"),
            (EndWith::Cell, 1) => self.out.word("cell"),
            (EndWith::Cell, _) => self.out.word("nestcell"),
            (EndWith::Note, _) => return self.paid(),
        }
        if is_raised {
            self.out.close();
        }
        self.out.line();
        self.paid()
    }

    /// Counts a paragraph, and what was written since the one before.
    fn paid(&mut self) -> Result<(), Error> {
        let written = self.out.len() - std::mem::replace(&mut self.paid, self.out.len());
        self.budget.memory(written * TOKEN)?;
        self.paragraph += 1;
        Ok(())
    }

    fn inlines(&mut self, inlines: &[Inline], paragraph: Option<StyleId>) -> Result<(), Error> {
        self.enter()?;
        for inline in inlines {
            self.budget.work(1)?;
            if let InlineKind::Bookmark(bookmark) = &inline.kind {
                self.bookmark(bookmark)?;
                continue;
            }
            let is_char =
                |id: &StyleId| self.document.style(*id).is_some_and(|s| s.kind == StyleKind::Character);
            let style = inline.style.filter(is_char);
            if inline.style != style {
                self.lose(What::Style, How::Dropped);
            }
            if inline.own.iter().any(|own| own.format != NAME) {
                self.lose(What::Own, How::Dropped);
            }
            let chars = self.chars_at(&inline.props, style, paragraph);
            self.start_piece(&chars, style, paragraph);
            match &inline.kind {
                InlineKind::Text(text) => self.text(text, &chars)?,
                InlineKind::Tab => self.out.word("tab"),
                InlineKind::LineBreak => self.out.word("line"),
                InlineKind::Break(Break::Page) => self.out.word("page"),
                InlineKind::Break(Break::Column) => self.out.word("column"),
                InlineKind::NoteNumber => self.out.word("chftn"),
                InlineKind::Note(id) => self.note(*id, &chars)?,
                InlineKind::Picture(placed) => self.picture(placed)?,
                InlineKind::Field(field) => self.field(field, &chars, paragraph)?,
                _ => self.lose(What::Unknown, How::Dropped),
            }
            self.out.close();
        }
        self.leave();
        Ok(())
    }

    /// Opens a group for a piece of text that looks like this.
    fn start_piece(&mut self, chars: &CharProps, style: Option<StyleId>, paragraph: Option<StyleId>) {
        self.out.open();
        self.out.word("plain");
        if let Some(number) = style.and_then(|id| self.number_of(id)) {
            self.out.number("cs", number);
        }
        self.chars(chars, Some(&self.chars_of_styles(style, paragraph)));
    }

    /// A place with a name that starts or ends here.
    fn bookmark(&mut self, bookmark: &Bookmark) -> Result<(), Error> {
        let (word, name) = match bookmark {
            Bookmark::Start(name) => ("bkmkstart", name),
            Bookmark::End(name) => ("bkmkend", name),
        };
        self.budget.memory(name.len().saturating_mul(3))?;
        self.out.open();
        self.out.star();
        self.out.word(word);
        self.plain_text(name);
        self.out.close();
        Ok(())
    }

    /// A note, with the looks of what stands in the text for it. LibreOffice takes a mark for that only if the note is in the
    /// same group. Otherwise it adds a number.
    fn note(&mut self, id: NoteId, chars: &CharProps) -> Result<(), Error> {
        let Some(note) = self.document.notes.get(id.0 as usize) else {
            self.lose(What::Note, How::Dropped);
            return Ok(());
        };
        self.used_notes += 1;
        match &note.mark {
            Some(mark) => {
                let signs = chars.font.clone().and_then(|name| self.font_numbers.get(&(name, true)).copied());
                match signs {
                    // It has to be in the same group as the note.
                    Some(font) if mark.chars().all(is_sign) => {
                        self.budget.memory(mark.len().saturating_mul(3))?;
                        self.out.number("f", font);
                        self.plain_text(mark);
                    }
                    _ => {
                        if mark.contains(is_sign) {
                            self.lose(What::Note, How::Approximated);
                        }
                        self.text(mark, chars)?;
                    }
                }
            }
            None => self.out.word("chftn"),
        }
        self.out.open();
        self.out.word("footnote");
        if note.kind == NoteKind::Endnote {
            self.out.word("ftnalt");
        }
        self.blocks(&note.blocks, EndWith::Note, 0)?;
        self.out.close();
        Ok(())
    }

    /// A field. With `around` its instruction looks.
    fn field(&mut self, field: &Field, around: &CharProps, paragraph: Option<StyleId>) -> Result<(), Error> {
        let short = match &field.kind {
            FieldKind::PageNumber => Some("chpgn"),
            FieldKind::SectionNumber => Some("sectnum"),
            FieldKind::Date => Some("chdate"),
            FieldKind::Time => Some("chtime"),
            _ => None,
        };
        let instruction = field.kind.to_word();
        if let Some(word) = short.filter(|_| field.result.is_empty()) {
            self.out.word(word);
            return Ok(());
        }
        if self.in_fields >= MOST_FIELDS {
            self.lose(What::Field, How::Replaced);
            return self.inlines(&field.result, paragraph);
        }
        self.out.open();
        self.out.word("field");
        self.out.open();
        self.out.star();
        self.out.word("fldinst");
        self.plain_text(&instruction);
        self.out.close();
        self.out.open();
        self.out.word("fldrslt");
        // LibreOffice shows the character twice if it is in the result as well.
        let is_said = match &field.result[..] {
            [Inline { kind: InlineKind::Text(text), props, style, .. }] => {
                let looks = self.chars_at(props, *style, paragraph);
                let has_signs =
                    looks.font.clone().is_some_and(|name| self.font_numbers.contains_key(&(name, true)));
                Symbol::of(&instruction)
                    .is_some_and(|symbol| is_shown(&symbol, text, &looks, around, has_signs))
            }
            _ => false,
        };
        if !is_said {
            self.in_fields += 1;
            self.inlines(&field.result, paragraph)?;
            self.in_fields -= 1;
        }
        self.out.close();
        self.out.close();
        Ok(())
    }

    fn picture(&mut self, placed: &PlacedPicture) -> Result<(), Error> {
        let Some(picture) = self.document.pictures.get(placed.picture.0 as usize) else {
            self.lose(What::Picture, How::Dropped);
            return Ok(());
        };
        // Mapping mode 8: as wide and as high as is said.
        let (word, number) = match picture.kind {
            PictureKind::Png => ("pngblip", None),
            PictureKind::Jpeg => ("jpegblip", None),
            PictureKind::Pict => ("macpict", None),
            PictureKind::Wmf => ("wmetafile", Some(8)),
            PictureKind::Emf => ("emfblip", None),
            PictureKind::Dib => ("dibitmap", Some(0)),
            _ => {
                self.lose(What::Picture, How::Dropped);
                return Ok(());
            }
        };
        self.budget.memory(picture.data.len().saturating_mul(3))?;
        self.budget.work(picture.data.len())?;
        self.out.open();
        self.out.word("pict");
        if let Some(description) = &placed.description {
            self.budget.memory(description.len().saturating_mul(3))?;
            self.out.open();
            self.out.star();
            self.out.word("picprop");
            self.out.open();
            self.out.word("sp");
            for (word, text) in [("sn", DESCRIPTION), ("sv", description)] {
                self.out.open();
                self.out.word(word);
                self.plain_text(text);
                self.out.close();
            }
            self.out.close();
            self.out.close();
        }
        match number {
            Some(n) => self.out.number(word, n),
            None => self.out.word(word),
        }
        let crop = &placed.crop;
        // LibreOffice takes off what is cut only if there is a scale too: so twice as large, at half the size.
        let times = if *crop == Sides::default() { 1 } else { 2 };
        let whole = |shown: Length, ends: [Length; 2]| twips((shown + ends[0] + ends[1]).scaled(times, 1));
        if let Some(width) = placed.width {
            self.out.number("picwgoal", whole(width, [crop.left, crop.right]));
        }
        if let Some(height) = placed.height {
            self.out.number("pichgoal", whole(height, [crop.top, crop.bottom]));
        }
        if times == 2 {
            self.out.number("picscalex", 50);
            self.out.number("picscaley", 50);
        }
        for (word, length) in [
            ("piccropl", crop.left),
            ("piccropr", crop.right),
            ("piccropt", crop.top),
            ("piccropb", crop.bottom),
        ] {
            if length != Length::ZERO {
                self.out.number(word, twips(length.scaled(times, 1)));
            }
        }
        for line in picture.data.chunks(64) {
            self.out.line();
            let digit = |n: u8| char::from_digit(n.into(), 16).unwrap_or('0') as u8;
            let digits: Vec<u8> = line.iter().flat_map(|b| [digit(b >> 4), digit(b & 15)]).collect();
            self.out.text(&digits);
        }
        self.out.close();
        Ok(())
    }

    // Characters.

    /// Text in a font, with another number for the font where it has signs.
    fn text(&mut self, text: &str, chars: &CharProps) -> Result<(), Error> {
        self.budget.work(text.len())?;
        // A character takes up to twelve bytes, and a token of its own if it is not plain.
        self.budget.memory(text.len().saturating_mul(3))?;
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let end = rest.find(|c| is_sign(c) != is_sign(first)).unwrap_or(rest.len());
            let (part, after) = rest.split_at(end);
            let number = chars.font.clone().and_then(|name| self.font_numbers.get(&(name, true)).copied());
            match number.filter(|_| is_sign(first)) {
                Some(number) => {
                    self.out.open();
                    self.out.number("f", number);
                    self.plain_text(part);
                    self.out.close();
                }
                None => self.plain_text(part),
            }
            rest = after;
        }
        Ok(())
    }

    /// Characters as RTF has them: bytes of Windows in the West, or their numbers.
    fn plain_text(&mut self, text: &str) {
        let mut plain = Vec::new();
        for c in text.chars() {
            if matches!(c, ' '..='~') && !matches!(c, '\\' | '{' | '}') {
                plain.push(c as u8);
                continue;
            }
            self.out.text(&std::mem::take(&mut plain));
            match c {
                '\\' | '{' | '}' => self.out.symbol(c as u8),
                '\u{a0}' => self.out.symbol(b'~'),
                '\u{ad}' => self.out.symbol(b'-'),
                '\u{2011}' => self.out.symbol(b'_'),
                c if c.is_control() => self.lose(What::Character, How::Dropped),
                c if is_sign(c) => {
                    self.out.number("u", c as i32 - 0x1_0000);
                    self.out.hex((c as u32 & 0xff) as u8);
                }
                c => match charset::windows_west(c) {
                    Some(b) => self.out.hex(b),
                    None => {
                        for unit in c.encode_utf16(&mut [0; 2]) {
                            // As numbers of 16 bits with a sign, which all programs take.
                            self.out.number("u", (*unit as i16).into());
                            self.out.text(b"?");
                        }
                    }
                },
            }
        }
        self.out.text(&plain);
    }
}
