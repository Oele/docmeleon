//! From columns to letters: what is above and below a line becomes superscript and subscript, or lines of their own.

use std::borrow::Cow;
use std::collections::BTreeMap;

use docmeleon_core::{Budget, Error, How, Losses, Place, What};
use docmeleon_text::{Break, CharProps, Field, FieldKind, Inline, InlineKind, NoteId, Position};

use crate::grid;
use crate::model::{Column, Item, Para, STEPS, Sign, pay};
use crate::signs::{self, Face, Glyph, Set, accent};

/// So far above or below the line nothing is a superscript or subscript any more, but something of its own.
const FAR: i16 = 2 * STEPS;

/// Lines that lie, which are no superscripts.
const BARS: [char; 4] = ['_', '─', '━', '═'];

/// What a sign becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Char(char),
    PageNumber,
    Note(u8),
}

/// What a paragraph has that others must not fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kept {
    Nothing,
    /// Lines that end by themselves.
    Lines,
    /// Lines of signs above each other.
    Drawing,
}

/// Whose notes are asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Where {
    Text,
    /// In a header or footer.
    Band,
    /// In the note with this mark.
    Note,
}

pub(crate) struct Flow<'b> {
    pub(crate) budget: &'b mut Budget,
    pub(crate) losses: Losses,
    pub(crate) fonts: Vec<Option<Face>>,
    pub(crate) set: Set,
    /// The notes of the older format that were not asked for yet, by their marks, and which numbers they get.
    pub(crate) marked: Vec<(u8, NoteId)>,
    /// The notes in the text of the newer one, in their order.
    pub(crate) notes: Vec<Vec<Para>>,
    pub(crate) here: Where,
}

/// A sign in a line that is drawn.
#[derive(Clone, Copy, Debug)]
struct Stacked {
    place: usize,
    level: i16,
    sign: Sign,
}

/// Letters that look the same, while they are put together.
#[derive(Default)]
struct Line {
    inlines: Vec<Inline>,
    text: String,
    props: CharProps,
    /// All letters have to be as wide.
    is_drawn: bool,
}

impl Line {
    fn end(&mut self) {
        if !self.text.is_empty() {
            let kind = InlineKind::Text(std::mem::take(&mut self.text));
            self.inlines.push(Inline { props: self.props.clone(), ..Inline::new(kind) });
        }
    }

    fn put(&mut self, c: char, props: &CharProps) {
        if self.props != *props {
            self.end();
            self.props.clone_from(props);
        }
        self.text.push(c);
    }

    /// A blank that looks as what is before it.
    fn blank(&mut self) {
        self.text.push(' ');
    }

    fn other(&mut self, kind: InlineKind, props: CharProps) {
        self.end();
        self.inlines.push(Inline { props, ..Inline::new(kind) });
    }
}

impl Flow<'_> {
    pub(crate) fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    /// The columns of a line, with blank ones for tabs.
    fn columns<'a>(&mut self, items: &'a [Item]) -> Result<Vec<Cow<'a, Column>>, Error> {
        let mut columns = Vec::new();
        pay::<Column>(self.budget, items.len())?;
        for item in items {
            match item {
                Item::Column(column) => columns.push(self.whole(column)),
                Item::Tab(width) => {
                    pay::<Column>(self.budget, *width)?;
                    columns.extend((0..*width).map(|_| Cow::Owned(Column::default())));
                }
                _ => {}
            }
        }
        Ok(columns)
    }

    /// Items as what stands in a paragraph, and in what way its lines have to stay as they are.
    pub(crate) fn inlines(&mut self, items: &[Item]) -> Result<(Vec<Inline>, Kept), Error> {
        pay::<Inline>(self.budget, items.len())?;
        let mut line = Line::default();
        let mut kept = Kept::Nothing;
        let mut at = 0;
        // Up to where it is known that a line is not drawn.
        let mut seen = 0;
        while let Some(item) = items.get(at) {
            // Up to the end of the line, if it has something above and below that has to stay there; else up to a tab.
            let is_column = |item: &&Item| matches!(item, Item::Column(_));
            let mut count = items[at..].iter().take_while(is_column).count();
            let mut is_drawn = false;
            if at >= seen {
                let whole =
                    items[at..].iter().take_while(|item| matches!(item, Item::Column(_) | Item::Tab(_)));
                let whole = whole.count();
                seen = at + whole;
                let columns = self.columns(&items[at..seen])?;
                let columns: Vec<&Column> = columns.iter().map(AsRef::as_ref).collect();
                if self.is_drawn(&columns) {
                    is_drawn = true;
                    count = whole;
                }
            }
            if count > 0 {
                let columns = self.columns(&items[at..at + count])?;
                let columns: Vec<&Column> = columns.iter().map(AsRef::as_ref).collect();
                at += count;
                if is_drawn {
                    let is_first = line.inlines.is_empty() && line.text.is_empty();
                    self.drawn(&columns, is_first, at < items.len(), &mut line)?;
                    kept = Kept::Drawing;
                } else {
                    self.written(&columns, &mut line)?;
                }
                continue;
            }
            at += 1;
            match item {
                Item::Column(_) | Item::SoftEnd => {}
                Item::Tab(_) => line.other(InlineKind::Tab, CharProps::default()),
                Item::LineEnd => {
                    kept = kept.max(Kept::Lines);
                    line.other(InlineKind::LineBreak, CharProps::default());
                }
                Item::PageEnd => line.other(InlineKind::Break(Break::Page), CharProps::default()),
                Item::Note(paras) => {
                    if self.here == Where::Text {
                        let id = NoteId((self.marked.len() + self.notes.len()) as u32);
                        self.notes.push(paras.clone());
                        let position = Some(Position::Super);
                        line.other(InlineKind::Note(id), CharProps { position, ..CharProps::default() });
                    } else {
                        let place = paras.first().map_or(0, |para| para.place);
                        self.lose(What::Note, How::Dropped, place);
                    }
                }
                Item::Grid(grid) => {
                    self.lose(What::Object, How::Approximated, grid.place);
                    let mut text = grid::formula(self, grid, 0)?;
                    if is_blank(items.get(at)) {
                        text.truncate(text.trim_end().len());
                    }
                    pay::<u8>(self.budget, text.len())?;
                    if is_number_beside(line.text.chars().next_back(), &text) {
                        line.blank();
                    }
                    for c in text.chars() {
                        line.put(c, &CharProps::default());
                    }
                }
            }
        }
        line.end();
        Ok((line.inlines, kept))
    }

    /// What a sign becomes, and how it looks. None if nothing is there.
    pub(crate) fn mark(&mut self, place: usize, sign: Sign) -> Option<(Mark, CharProps)> {
        let (key, font) = match sign {
            Sign::PageNumber => return Some((Mark::PageNumber, CharProps::default())),
            Sign::Note(mark) => return Some((Mark::Note(mark), CharProps::default())),
            Sign::Char(c) => return Some((Mark::Char(c), CharProps::default())),
            Sign::Key { key, font } => (key, font),
        };
        let Some(face) = self.fonts.get(usize::from(font)).and_then(Option::as_ref) else {
            if key == b' ' {
                return Some((Mark::Char(' '), CharProps::default()));
            }
            self.losses.add(What::Font, How::Dropped, Place::Byte(place as u64));
            return Some((Mark::Char(char::from(key)).filter_control(), CharProps::default()));
        };
        if key == b' ' {
            return Some((Mark::Char(' '), face.props.clone()));
        }
        if !face.is_known {
            self.losses.add(What::Font, How::Dropped, Place::Byte(place as u64));
        }
        match face.glyph(key, self.set) {
            Glyph::Char(c) => Some((Mark::Char(c), face.props.clone())),
            Glyph::Nothing => None,
            Glyph::Unknown => {
                self.losses.add(What::Character, How::Replaced, Place::Byte(place as u64));
                Some((Mark::Char(char::REPLACEMENT_CHARACTER), CharProps::default()))
            }
        }
    }

    /// What a sign above, below or on another does to it, if it is one that is meant for that.
    fn accent(&self, level: i16, sign: Sign) -> Option<char> {
        let Sign::Key { key, font } = sign else { return None };
        let face = self.fonts.get(usize::from(font))?.as_ref()?;
        if let Glyph::Char(c) = face.glyph(key, self.set) { accent(c, level) } else { None }
    }

    fn letter(&self, sign: Sign) -> Option<char> {
        let Sign::Key { key, font } = sign else { return None };
        match self.fonts.get(usize::from(font))?.as_ref()?.glyph(key, self.set) {
            Glyph::Char(c) => Some(c),
            _ => None,
        }
    }

    /// A column with the halves of signs in it put together.
    fn whole<'a>(&self, column: &'a Column) -> Cow<'a, Column> {
        const HALF: i16 = STEPS / 2;
        let whole = match (column.sign.filter(|sign| !sign.is_blank()), &column.over[..]) {
            // The lower half of a line that goes on in the half above it.
            (Some(Sign::Key { key, font }), over) => {
                let above =
                    over.iter().position(|(level, sign)| (*level, *sign) == (HALF, Sign::Key { key, font }));
                above.zip(self.letter(Sign::Key { key, font })).and_then(|(above, c)| {
                    let key = signs::upright(key, c)?;
                    let mut over = over.to_vec();
                    over.remove(above);
                    Some((Sign::Key { key, font }, over))
                })
            }
            (None, &[one, other]) => {
                let (above, below) = if one.0 > other.0 { (one, other) } else { (other, one) };
                let letters = self.letter(above.1).zip(self.letter(below.1));
                let is_beside = (1..FAR).contains(&above.0) && (1..FAR).contains(&-below.0);
                letters.filter(|_| is_beside).and_then(|(above, below)| {
                    let c = signs::joined(above, below)?;
                    Some((Sign::Char(c), Vec::new()))
                })
            }
            _ => None,
        };
        match whole {
            Some((sign, over)) => Cow::Owned(Column { place: column.place, sign: Some(sign), over }),
            None => Cow::Borrowed(column),
        }
    }

    /// Whether signs stand above each other in a way that one line cannot have.
    fn is_drawn(&self, columns: &[&Column]) -> bool {
        columns.iter().any(|column| {
            let over = || column.over.iter().filter(|(level, sign)| self.accent(*level, *sign).is_none());
            let [above, below] =
                [1, -1].map(|side| over().filter(|(level, _)| level.signum() == side).count());
            above > 1
                || below > 1
                || !column.is_blank() && above + below > 0
                || over().any(|(level, _)| level.abs() >= FAR)
        }) || columns.windows(2).any(|columns| {
            // The line of a fraction. One that is above a formula has no two blanks below it.
            columns.iter().all(|column| column.is_blank() && !column.over.is_empty())
                && columns
                    .iter()
                    .flat_map(|column| &column.over)
                    .any(|(_, sign)| self.letter(*sign).is_some_and(|c| BARS.contains(&c)))
        })
    }

    fn put(&mut self, place: usize, sign: Sign, position: Option<Position>, line: &mut Line) {
        let Some((mark, mut props)) = self.mark(place, sign) else { return };
        if position.is_some() || line.is_drawn {
            // The program has small letters for them, and others make them small by themselves. In a drawing all are as wide.
            props.size = None;
            props.position = position;
        }
        match mark {
            Mark::Char(c) => line.put(c, &props),
            Mark::PageNumber => {
                let field = Field { kind: FieldKind::PageNumber, result: Vec::new() };
                line.other(InlineKind::Field(field), props);
            }
            Mark::Note(mark) => {
                props.position = Some(Position::Super);
                match self.here {
                    Where::Note => line.other(InlineKind::NoteNumber, props),
                    Where::Text => match self.marked.iter().position(|(own, _)| *own == mark) {
                        // It is asked for once.
                        Some(at) => {
                            let (_, id) = self.marked[at];
                            self.marked[at].0 = 0;
                            line.other(InlineKind::Note(id), props);
                        }
                        None => self.lose(What::Note, How::Dropped, place),
                    },
                    Where::Band => self.lose(What::Note, How::Dropped, place),
                }
            }
        }
    }

    /// A line with superscripts and subscripts.
    fn written(&mut self, columns: &[&Column], line: &mut Line) -> Result<(), Error> {
        self.budget.work(columns.len())?;
        // The lines of a frame have to stand below each other.
        let is_upright =
            |column: &&Column| column.sign.and_then(|sign| self.letter(sign)).is_some_and(signs::is_upright);
        line.is_drawn = columns.iter().any(is_upright);
        let mut at = 0;
        while let Some(column) = columns.get(at) {
            let has_scripts = |column: &&&Column| {
                column.is_blank()
                    && column.over.iter().any(|(level, sign)| self.accent(*level, *sign).is_none())
            };
            let count = columns[at..].iter().take_while(has_scripts).count();
            if count > 0 {
                let run = &columns[at..at + count];
                at += count;
                for (side, position) in [(-1, Position::Sub), (1, Position::Super)] {
                    for column in run {
                        for &(level, sign) in &column.over {
                            if level.signum() == side || level == 0 && side == 1 {
                                self.put(column.place, sign, Some(position), line);
                            }
                        }
                    }
                }
                continue;
            }
            at += 1;
            let place = column.place;
            match column.sign.filter(|sign| !sign.is_blank()) {
                Some(sign) => {
                    self.put(place, sign, None, line);
                    for &(level, sign) in &column.over {
                        match self.accent(level, sign) {
                            Some(accent) => line.text.push(accent),
                            None => self.put(place, sign, None, line),
                        }
                    }
                }
                None => {
                    match column.sign {
                        Some(sign) if column.over.is_empty() => self.put(place, sign, None, line),
                        None if column.over.is_empty() => line.blank(),
                        _ => {}
                    }
                    for &(_, sign) in &column.over {
                        self.put(place, sign, None, line);
                    }
                }
            }
        }
        line.is_drawn = false;
        Ok(())
    }

    /// Lines of signs, each in its column, for what stands above each other.
    fn drawn(
        &mut self,
        columns: &[&Column],
        is_first: bool,
        goes_on: bool,
        line: &mut Line,
    ) -> Result<(), Error> {
        let place = columns.first().map_or(0, |column| column.place);
        self.lose(What::Object, How::Approximated, place);
        // By how far down they are, in halves of a line.
        let mut rows: BTreeMap<i16, BTreeMap<usize, Vec<Stacked>>> = BTreeMap::new();
        let half = STEPS / 2;
        for (number, column) in columns.iter().enumerate() {
            let own = column.sign.filter(|sign| !sign.is_blank()).map(|sign| (0, sign));
            // Accents stay with what they are on.
            let (accents, over): (Vec<_>, Vec<_>) = column
                .over
                .iter()
                .partition(|(level, sign)| own.is_some() && self.accent(*level, *sign).is_some());
            for (level, sign) in own.into_iter().chain(over) {
                pay::<(usize, Vec<Stacked>)>(self.budget, 2)?;
                let mut row = -level.div_euclid(half);
                // What does not fit there goes one down, unless it is there already.
                while let Some(there) = rows.get(&row).and_then(|row| row.get(&number)) {
                    if there.first().is_some_and(|own| own.sign == sign) {
                        break;
                    }
                    self.budget.work(1)?;
                    row += 1;
                }
                let signs = rows.entry(row).or_default().entry(number).or_default();
                if signs.is_empty() {
                    signs.push(Stacked { place: column.place, level, sign });
                    if own == Some((level, sign)) {
                        signs.extend(accents.iter().map(|&(level, sign)| Stacked {
                            place: column.place,
                            level,
                            sign,
                        }));
                    }
                }
            }
        }
        if !is_first && !matches!(line.inlines.last(), Some(Inline { kind: InlineKind::LineBreak, .. }))
            || !line.text.is_empty()
        {
            line.other(InlineKind::LineBreak, CharProps::default());
        }
        line.is_drawn = true;
        let count = rows.len();
        for (number, row) in rows.into_values().enumerate() {
            let mut at = 0;
            let last = row.keys().next_back().copied().unwrap_or(0);
            pay::<char>(self.budget, last)?;
            for (column, signs) in row {
                for _ in at..column {
                    line.blank();
                }
                at = column + 1;
                for (nth, Stacked { place, level, sign }) in signs.into_iter().enumerate() {
                    match self.accent(level, sign).filter(|_| nth > 0) {
                        Some(accent) => line.text.push(accent),
                        None => self.put(place, sign, None, line),
                    }
                }
            }
            if number + 1 < count || goes_on {
                line.other(InlineKind::LineBreak, CharProps::default());
            }
        }
        line.is_drawn = false;
        Ok(())
    }

    /// Items as text on one line, as in a formula: `x^(n-2)`.
    pub(crate) fn line(&mut self, items: &[Item], depth: usize) -> Result<String, Error> {
        let mut text = String::new();
        let mut at = 0;
        while let Some(item) = items.get(at) {
            let mut scripts = [String::new(), String::new()];
            while let Some(Item::Column(column)) = items.get(at) {
                if !column.is_blank() || column.over.is_empty() {
                    break;
                }
                at += 1;
                for &(level, sign) in &column.over {
                    if let Some((Mark::Char(c), _)) = self.mark(column.place, sign) {
                        scripts[usize::from(level > 0)].push(c);
                    }
                }
            }
            if scripts.iter().any(|script| !script.is_empty()) {
                for (sign, script) in ['_', '^'].into_iter().zip(&scripts) {
                    if !script.is_empty() {
                        text.push_str(&grid::script(sign, script));
                    }
                }
                continue;
            }
            at += 1;
            match item {
                Item::Column(column) => {
                    if let Some((Mark::Char(c), _)) =
                        column.sign.map_or(Some((Mark::Char(' '), CharProps::default())), |sign| {
                            self.mark(column.place, sign)
                        })
                    {
                        text.push(c);
                    }
                    for &(level, sign) in &column.over {
                        if let Some(accent) = self.accent(level, sign) {
                            text.push(accent);
                        } else if let Some((Mark::Char(c), _)) = self.mark(column.place, sign) {
                            text.push_str(&grid::script(if level < 0 { '_' } else { '^' }, &c.to_string()));
                        }
                    }
                }
                Item::Grid(grid) => {
                    let mut inner = grid::formula(self, grid, depth + 1)?;
                    if is_blank(items.get(at)) {
                        inner.truncate(inner.trim_end().len());
                    }
                    if is_number_beside(text.chars().next_back(), &inner) {
                        text.push(' ');
                    }
                    text.push_str(&inner);
                }
                Item::Note(paras) => {
                    let place = paras.first().map_or(0, |para| para.place);
                    self.lose(What::Note, How::Dropped, place);
                }
                Item::SoftEnd => {}
                Item::Tab(_) | Item::LineEnd | Item::PageEnd => text.push(' '),
            }
            pay::<u8>(self.budget, 8)?;
        }
        Ok(text)
    }
}

fn is_blank(item: Option<&Item>) -> bool {
    matches!(item, Some(Item::Column(column)) if column.is_blank() && column.over.is_empty())
}

/// Whether a number would be taken for more of the one before it: one and a half is `1 1/2`.
fn is_number_beside(last: Option<char>, text: &str) -> bool {
    last.is_some_and(|c| c.is_ascii_digit()) && text.starts_with(|c: char| c.is_ascii_digit())
}

impl Mark {
    /// Control characters are no letters.
    fn filter_control(self) -> Mark {
        match self {
            Mark::Char(c) if c.is_control() => Mark::Char(char::REPLACEMENT_CHARACTER),
            mark => mark,
        }
    }
}
