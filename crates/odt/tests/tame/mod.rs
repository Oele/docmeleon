//! Makes of a random document one that OpenDocument can say all of, in the way in which it is read again.

use docmeleon_core::{Color, Length, Unit};
use docmeleon_testing::look;
use docmeleon_text::*;

/// The same document without what the format has not, and with what it says in another way said so.
pub(crate) fn tame(was: &Document) -> Document {
    let mut document = was.clone();
    let chars = &mut document.default_chars;
    chars.font.get_or_insert_with(|| "Liberation Serif".into());
    chars.language.get_or_insert_with(|| "en-GB".into());
    let defaults = &mut document.default_paras;
    (defaults.page_break_before, defaults.outline_level) = (None, None);
    paras(defaults);
    document.styles.iter_mut().for_each(|style| paras(&mut style.paras));
    lists(&mut document);
    sections(&mut document);

    // The parts are taken out, so that the document can be asked for its styles while they are changed.
    let mut sections = std::mem::take(&mut document.sections);
    let mut notes = std::mem::take(&mut document.notes);
    for (i, section) in sections.iter_mut().enumerate() {
        for bands in [&mut section.headers, &mut section.footers] {
            for band in [&mut bands.other, &mut bands.first, &mut bands.even].into_iter().flatten() {
                Tamer::new(&document, false).blocks(band, 0);
            }
        }
        if i > 0 {
            // The section starts a page, and nothing in it does so once more.
            first_paragraph(&mut section.blocks).props.page_break_before = Some(false);
        }
    }
    let mut tamer = Tamer::new(&document, true);
    for section in &mut sections {
        tamer.is_section_start = true;
        tamer.blocks(&mut section.blocks, 0);
    }
    for note in &mut notes {
        if !matches!(note.blocks.first(), Some(Block::Paragraph(_))) {
            note.blocks.insert(0, Block::Paragraph(Paragraph::default()));
        }
        Tamer::new(&document, false).blocks(&mut note.blocks, 0);
        if let Some(Block::Paragraph(first)) = note.blocks.first_mut() {
            first.inlines.insert(0, Inline::new(InlineKind::NoteNumber));
        }
    }
    (document.sections, document.notes) = (sections, notes);
    // A file has these for LibreOffice, which raises the numbers of notes where nothing says how they look.
    let mut has_low = [false; 2];
    for section in &document.sections {
        low_notes(&document, &section.blocks, &mut has_low);
    }
    for (has_low, name) in has_low.into_iter().zip(["Footnote anchor", "Endnote anchor"]) {
        if has_low {
            let name = name.to_owned();
            document.styles.push(Style { name, kind: StyleKind::Character, ..Style::default() });
        }
    }
    bands(&mut document);
    only_used_lists(&mut document);
    document
}

/// What the format means where nothing is said.
pub(crate) fn plain() -> (CharProps, ParaProps) {
    let zero = Some(Length::ZERO);
    let chars = CharProps {
        size: Some(Length::points(12)),
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        outline: Some(false),
        shadow: Some(false),
        capitals: Some(Capitals::None),
        hidden: Some(false),
        color: Some(Color::Auto),
        background: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: zero,
        ..CharProps::default()
    };
    let paras = ParaProps {
        alignment: Some(Alignment::Left),
        left: zero,
        right: zero,
        first_line: zero,
        above: zero,
        below: zero,
        none_between_same: Some(false),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        keep_together: Some(false),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        widow_control: Some(false),
        outline_level: Some(0),
        right_to_left: Some(false),
        borders: Some(Borders::default()),
        background: Some(Color::Auto),
        hyphenation: Some(false),
    };
    (chars, paras)
}

/// Whether two parts of the text come to the same.
fn is_same(document: &Document, one: &Option<Vec<Block>>, other: &Option<Vec<Block>>) -> bool {
    let of = |blocks: &Option<Vec<Block>>| {
        let section = Section { blocks: blocks.clone().unwrap_or_default(), ..Section::default() };
        let (chars, paras) = plain();
        look(&Document { sections: vec![section], ..document.clone() }, &chars, &paras)
    };
    one.is_some() == other.is_some() && (one == other || of(one) == of(other))
}

fn paras(props: &mut ParaProps) {
    if let Some(tabs) = &mut props.tabs {
        for tab in tabs.iter_mut().filter(|tab| tab.kind == TabKind::Bar) {
            tab.kind = TabKind::Left;
        }
    }
    if let Some(borders) = &mut props.borders {
        borders.between = None;
        sides(&mut borders.sides);
    }
}

fn sides(sides: &mut Sides<Option<Border>>) {
    for side in [&mut sides.top, &mut sides.right, &mut sides.bottom, &mut sides.left].into_iter().flatten() {
        side.width = side.width.max(Length::twips(1));
    }
}

/// Whether there are notes, of each kind, of which the number in the text is not raised.
fn low_notes(document: &Document, blocks: &[Block], has: &mut [bool; 2]) {
    fn inlines(document: &Document, style: Option<StyleId>, all: &[Inline], has: &mut [bool; 2]) {
        for inline in all {
            match &inline.kind {
                InlineKind::Field(field) => inlines(document, style, &field.result, has),
                InlineKind::Note(id) => {
                    let position = document.chars_at(&inline.props, inline.style, style).position;
                    let kind = document.notes[id.0 as usize].kind;
                    has[usize::from(kind == NoteKind::Endnote)] |=
                        position.unwrap_or_default() == Position::Normal;
                }
                _ => {}
            }
        }
    }
    for block in blocks {
        match block {
            Block::Paragraph(p) => inlines(document, p.style, &p.inlines, has),
            Block::Table(table) => {
                let cells = table.rows.iter().flat_map(|row| &row.cells);
                cells.for_each(|cell| low_notes(document, &cell.blocks, has));
            }
        }
    }
}

fn lists(document: &mut Document) {
    let mut looks: Vec<CharProps> = Vec::new();
    for level in document.lists.iter_mut().flat_map(|list| &mut list.levels) {
        level.has_plain_numbers = false;
        level.start = level.start.max(1);
        if !level.chars.is_empty() && !looks.contains(&level.chars) {
            looks.push(level.chars.clone());
        }
    }
    for list in &mut document.lists {
        let all = list.levels.clone();
        for (at, level) in list.levels.iter_mut().enumerate() {
            // A sign has no number, and nothing says which one the first would have.
            let is_shown = all.iter().any(|level| level.label.contains(&LabelPart::Number(at as u8)));
            if !is_shown
                && level
                    .label
                    .iter()
                    .all(|part| matches!(part, LabelPart::Text(text) if text.chars().count() == 1))
            {
                level.start = 1;
            }
        }
    }
    // How a label looks is a style in a file.
    for (i, chars) in looks.into_iter().enumerate() {
        let name = format!("Look of labels {i}");
        document.styles.push(Style { name, kind: StyleKind::Character, chars, ..Style::default() });
    }
}

fn sections(document: &mut Document) {
    let sections = &mut document.sections;
    let mut columns_before = 0;
    let mut now: Option<Section> = None;
    for (i, section) in sections.iter_mut().enumerate() {
        section.align = VerticalAlign::Top;
        let page = &mut section.page;
        page.margins.left = page.margins.left + page.gutter;
        page.gutter = Length::ZERO;
        page.header = page.header.min(page.margins.top);
        page.footer = page.footer.min(page.margins.bottom);
        if section.start == SectionStart::Column {
            section.start = SectionStart::Continuous;
        }
        if i > 0 && section.start == SectionStart::Continuous {
            let before = now.as_ref().unwrap();
            section.page = before.page;
            section.page_numbers = before.page_numbers;
            (section.first_page, section.first_page_differs) = (None, false);
            (section.headers, section.footers) = Default::default();
            if columns_before == 1 {
                section.columns.count = section.columns.count.max(2);
            }
        }
        let columns = &mut section.columns;
        if columns.count == 1 {
            *columns = Columns::default();
        }
        if columns.uneven.len() != usize::from(columns.count) {
            columns.uneven.clear();
        }
        if let Some((last, others)) = columns.uneven.split_last_mut() {
            let mut left = section.page.width - section.page.margins.left - section.page.margins.right;
            for column in others.iter_mut() {
                column.gap = Length::twips(column.gap.in_units(Unit::TWIP) / 2 * 2);
                left = left - column.width - column.gap;
            }
            last.width = left;
            let is_even = others.iter().all(|column| (column.width - left).smallest().abs() < 20_000);
            if left < Length::points(1) || is_even {
                columns.uneven.clear();
            }
        }
        columns_before = columns.count;
        now = Some(section.clone());
    }
}

/// Says headers and footers only where they are others than those before, and where a page shows them.
fn bands(document: &mut Document) {
    let nothing = || vec![Block::Paragraph(Paragraph::default())];
    let mut said: [[Option<Vec<Block>>; 3]; 2] = Default::default();
    let mut read: [[Option<Vec<Block>>; 3]; 2] = Default::default();
    let has_even = document.even_pages_differ;
    let mut has_some = false;
    let mut before: Option<(Page, bool)> = None;
    let mut sections = std::mem::take(&mut document.sections);
    for (i, section) in sections.iter_mut().enumerate() {
        let mut has = [false; 2];
        let mut now: [[Option<Vec<Block>>; 3]; 2] = Default::default();
        for (at, bands) in [&section.headers, &section.footers].into_iter().enumerate() {
            for (said, band) in said[at].iter_mut().zip([&bands.other, &bands.first, &bands.even]) {
                *said = band.clone().or(said.take());
            }
            now[at] = said[at].clone();
            now[at][1] = now[at][1].take().filter(|_| section.first_page_differs);
            now[at][2] = now[at][2].take().filter(|_| has_even);
            has[at] = now[at].iter().any(Option::is_some);
            if has[at] {
                let [other, first, even] = &mut now[at];
                other.get_or_insert_with(nothing);
                if section.first_page_differs {
                    first.get_or_insert_with(nothing);
                }
                if has_even {
                    even.get_or_insert_with(nothing);
                }
            }
        }
        let is_first = i == 0 || section.start != SectionStart::Continuous;
        section.first_page_differs &= has[0] || has[1];
        if matches!(section.start, SectionStart::EvenPage | SectionStart::OddPage) && i > 0 {
            // Its first page is of another kind anyway, and no other one if the same stands on it.
            let usual = if section.start == SectionStart::EvenPage && has_even { 2 } else { 0 };
            section.first_page_differs &= now.iter().any(|now| !is_same(document, &now[1], &now[usual]));
        }
        has_some |= has[0] || has[1];
        if is_first {
            let page = &mut section.page;
            page.header = if has[0] { page.header } else { Page::default().header };
            page.footer = if has[1] { page.footer } else { Page::default().footer };
            before = Some((*page, section.first_page_differs));
        } else {
            section.page = before.unwrap().0;
        }
        for (at, bands) in [&mut section.headers, &mut section.footers].into_iter().enumerate() {
            for (k, band) in [&mut bands.other, &mut bands.first, &mut bands.even].into_iter().enumerate() {
                *band = None;
                if (k == 1 && !section.first_page_differs) || !is_first {
                    continue;
                }
                if !is_same(document, &read[at][k], &now[at][k]) {
                    *band = Some(now[at][k].clone().unwrap_or_default());
                    read[at][k] = now[at][k].clone();
                }
            }
        }
    }
    document.sections = sections;
    document.even_pages_differ = has_even && has_some;
}

struct Tamer<'a> {
    document: &'a Document,
    counter: Counter,
    /// It can have pages of its own.
    is_text: bool,
    is_section_start: bool,
}

impl<'a> Tamer<'a> {
    fn new(document: &'a Document, is_text: bool) -> Tamer<'a> {
        Tamer { document, counter: Counter::new(), is_text, is_section_start: false }
    }

    fn blocks(&mut self, blocks: &mut [Block], depth: usize) {
        for block in blocks {
            match block {
                Block::Paragraph(p) => self.paragraph(p, depth),
                Block::Table(table) => {
                    self.is_section_start = false;
                    self.table(table, depth);
                }
            }
        }
    }

    fn paragraph(&mut self, p: &mut Paragraph, depth: usize) {
        paras(&mut p.props);
        let can_break = self.is_text
            && !self.is_section_start
            && depth == 0
            && p.label.is_none()
            && self.document.paras_at(&p.props, p.style).page_break_before != Some(true);
        self.is_section_start = false;
        let mut at = 0;
        p.inlines.retain(|inline| {
            at += 1;
            match inline.kind {
                InlineKind::Break(to) => to == Break::Column && at == 1 && can_break,
                InlineKind::NoteNumber => false,
                _ => true,
            }
        });
        if let Some(Inline { kind: InlineKind::Break(_), style, props, .. }) = p.inlines.first_mut() {
            (*style, *props) = (None, p.mark.clone());
        }
        if let Some(label) = &mut p.label {
            let item = label.item.as_mut().unwrap();
            let list = &self.document.lists[item.list.0 as usize];
            let next = self.counter.next(list, item.list, item.level);
            let is_shown =
                list.levels.iter().any(|level| level.label.contains(&LabelPart::Number(item.level)));
            item.start = item.start.filter(|start| *start != next && is_shown);
            self.counter.count(list, *item);
            let text = self.counter.label(list, item.list, item.level, None);
            let level = &list.levels[usize::from(item.level)];
            for inline in &mut label.inlines {
                inline.props = level.chars.over(&p.mark);
                if let InlineKind::Text(shown) = &mut inline.kind
                    && shown != " "
                {
                    shown.clone_from(&text);
                }
            }
        }
        p.inlines.iter_mut().for_each(|inline| self.inline(inline, false));
    }

    fn inline(&mut self, inline: &mut Inline, is_in_link: bool) {
        match &mut inline.kind {
            InlineKind::Picture(placed) => {
                // Bytes at random have a size of their own now and then.
                placed.crop = Sides::default();
                placed.width.get_or_insert(Length::points(100));
                placed.height.get_or_insert(Length::points(50));
            }
            InlineKind::Field(field) => {
                field.result.retain(|one| !matches!(one.kind, InlineKind::Break(_) | InlineKind::NoteNumber));
                let is_link = matches!(field.kind, FieldKind::Link(_));
                if is_link && !is_in_link {
                    field.result.iter_mut().for_each(|one| self.inline(one, true));
                    if let Some(first) =
                        field.result.iter().find(|one| !matches!(one.kind, InlineKind::Bookmark(_)))
                    {
                        (inline.style, inline.props) = (first.style, first.props.clone());
                    }
                    return;
                }
                field.kind = match std::mem::replace(&mut field.kind, FieldKind::PageCount) {
                    FieldKind::Link(_) => FieldKind::Word("PAGEREF \"a place\" \\h".to_owned()),
                    FieldKind::SectionNumber => FieldKind::Word("TITLE".to_owned()),
                    FieldKind::Word(_) => FieldKind::Word("PAGE \\* roman".to_owned()),
                    kind => kind,
                };
                let mut text = String::new();
                letters(&field.result, &mut text);
                field.result.clear();
                if !text.is_empty() {
                    let kind = InlineKind::Text(text);
                    field.result.push(Inline {
                        kind,
                        props: inline.props.clone(),
                        ..Inline::new(InlineKind::Tab)
                    });
                    field.result[0].style = inline.style;
                }
            }
            _ => {}
        }
    }

    fn table(&mut self, table: &mut Table, depth: usize) {
        for r in 0..table.rows.len() {
            let (before, rest) = table.rows.split_at_mut(r);
            let row = &mut rest[0];
            for cell in &mut row.cells {
                sides(&mut cell.borders);
            }
            let is_joined = row.cells.iter().any(|cell| cell.join == CellJoin::WithAbove);
            match before.last() {
                Some(above) if is_joined && above.cells.len() == row.cells.len() => {
                    (row.left, row.alignment, row.heading) = (above.left, above.alignment, above.heading);
                    let is_free = |(cell, above): (&Cell, &Cell)| {
                        cell.join != CellJoin::WithAbove || above.join == CellJoin::None
                    };
                    if !row.cells.iter().zip(&above.cells).any(is_free) {
                        row.padding = above.padding;
                    }
                    for (cell, above) in row.cells.iter_mut().zip(&above.cells) {
                        cell.width = above.width;
                        if cell.join == CellJoin::WithAbove && above.join == CellJoin::None {
                            cell.join = CellJoin::None;
                        }
                        if cell.join == CellJoin::WithAbove {
                            let blocks = std::mem::take(&mut cell.blocks);
                            *cell = Cell { join: cell.join, blocks, ..above.clone() };
                        }
                    }
                }
                _ => {
                    for cell in row.cells.iter_mut().filter(|cell| cell.join == CellJoin::WithAbove) {
                        cell.join = CellJoin::None;
                    }
                }
            }
        }
        for r in 0..table.rows.len() {
            for c in 0..table.rows[r].cells.len() {
                if table.rows[r].cells[c].join != CellJoin::First {
                    continue;
                }
                let below = table.rows[r + 1..]
                    .iter_mut()
                    .map_while(|row| row.cells.get_mut(c).filter(|cell| cell.join == CellJoin::WithAbove));
                let mut more = Vec::new();
                let mut count = 0;
                for cell in below {
                    count += 1;
                    let blocks = vec![Block::Paragraph(Paragraph::default())];
                    let blocks = std::mem::replace(&mut cell.blocks, blocks);
                    let is_there = blocks.iter().any(|block| match block {
                        Block::Paragraph(p) => !p.is_empty(),
                        Block::Table(_) => true,
                    });
                    more.extend(blocks.into_iter().filter(|_| is_there));
                }
                let cell = &mut table.rows[r].cells[c];
                cell.blocks.extend(more);
                if count == 0 {
                    cell.join = CellJoin::None;
                }
            }
        }
        let width = |row: &Row| row.cells.iter().fold(Length::ZERO, |sum, cell| sum + cell.width);
        for r in (0..table.rows.len()).rev() {
            let (row, below) = (&table.rows[r], table.rows.get(r + 1));
            let is_lost = below.is_some_and(|below| {
                // Rows with a cell that is one with the one above are of one table, heading or not.
                let is_joined = below.cells.iter().any(|cell| cell.join == CellJoin::WithAbove);
                (is_joined && !below.heading)
                    || (row.left, row.alignment) == (below.left, below.alignment)
                        && width(row) != width(below)
            });
            table.rows[r].heading &= !is_lost;
        }
        for r in 1..table.rows.len() {
            if table.rows[r].cells.iter().any(|cell| cell.join == CellJoin::WithAbove) {
                table.rows[r].heading = table.rows[r - 1].heading;
            }
        }
        for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
            self.blocks(&mut cell.blocks, depth + 1);
        }
    }
}

fn first_paragraph(blocks: &mut [Block]) -> &mut Paragraph {
    match blocks.first_mut().unwrap() {
        Block::Paragraph(p) => p,
        Block::Table(table) => first_paragraph(&mut table.rows[0].cells[0].blocks),
    }
}

/// All letters, in their order.
pub(crate) fn letters(inlines: &[Inline], out: &mut String) {
    for inline in inlines {
        match &inline.kind {
            InlineKind::Text(text) => out.push_str(text),
            InlineKind::Tab | InlineKind::LineBreak => out.push(' '),
            InlineKind::Field(field) => letters(&field.result, out),
            _ => {}
        }
    }
}

/// Takes out lists that nothing is an item of, and puts the others in the order in which a reader meets them.
fn only_used_lists(document: &mut Document) {
    let mut used: Vec<ListId> = Vec::new();
    fn find(item: &mut Item, used: &mut Vec<ListId>) {
        let at = used.iter().position(|id| *id == item.list).unwrap_or_else(|| {
            used.push(item.list);
            used.len() - 1
        });
        item.list = ListId(at as u32);
    }
    for style in &mut document.styles {
        style.item.iter_mut().for_each(|item| find(item, &mut used));
    }
    let mut notes = std::mem::take(&mut document.notes);
    for (i, section) in document.sections.iter_mut().enumerate() {
        if i > 0 && matches!(section.start, SectionStart::EvenPage | SectionStart::OddPage) {
            // The kind of the first page stands before that of the others.
            for bands in [&mut section.headers, &mut section.footers] {
                let is_left = section.start == SectionStart::EvenPage && document.even_pages_differ;
                let usual = if is_left { &mut bands.even } else { &mut bands.other };
                let first = if section.first_page_differs { &mut bands.first } else { usual };
                if let Some(band) = first {
                    items(&mut band.clone(), &mut Vec::new(), &mut |item| find(item, &mut used));
                }
            }
        }
        for bands in [&mut section.headers, &mut section.footers] {
            for band in [&mut bands.other, &mut bands.even, &mut bands.first].into_iter().flatten() {
                items(band, &mut notes, &mut |item| find(item, &mut used));
            }
        }
    }
    for section in &mut document.sections {
        items(&mut section.blocks, &mut notes, &mut |item| find(item, &mut used));
    }
    document.notes = notes;
    let all = std::mem::take(&mut document.lists);
    document.lists = used.into_iter().map(|id| all[id.0 as usize].clone()).collect();
}

fn items(blocks: &mut [Block], notes: &mut Vec<Note>, find: &mut impl FnMut(&mut Item)) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => {
                p.label.iter_mut().flat_map(|label| &mut label.item).for_each(&mut *find);
                for inline in &p.inlines {
                    if let InlineKind::Note(id) = inline.kind {
                        let mut blocks = std::mem::take(&mut notes[id.0 as usize].blocks);
                        items(&mut blocks, notes, find);
                        notes[id.0 as usize].blocks = blocks;
                    }
                }
            }
            Block::Table(table) => {
                for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                    items(&mut cell.blocks, notes, find);
                }
            }
        }
    }
}
