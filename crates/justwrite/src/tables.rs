//! Tables. A record says how many columns and rows there are; others have the columns, the rows, and of each row how its cells look
//! and what is in them. The first column and the first row are the headings that only the program shows.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Alignment, Block, Border, Cell, Inline, InlineKind, ParaProps, Paragraph, Row, RowHeight, Sides, Table,
};

use crate::file::word;
use crate::looks::Look;
use crate::objects::twips;
use crate::parts::TABLE;
use crate::read::Reader;

/// How long the record of a column, that of a row and that of how a cell looks are.
const COLUMN: usize = 8;
const ROW: usize = 16;
const LOOK: usize = 25;

impl Reader<'_> {
    /// A table, if it has rows.
    pub(crate) fn table(&mut self, id: u16) -> Result<Option<Table>, Error> {
        let part =
            |reader: &mut Self, number| Ok::<_, Error>(reader.data((TABLE, id, number))?.unwrap_or_default());
        let head = part(self, 1)?;
        if let Some(place) = self.parts.place((TABLE, id, 1)) {
            self.place = place;
        }
        let count = |at: usize| usize::from(word(&head, at));
        let columns = part(self, word(&head, 20))?;
        let rows = part(self, word(&head, 22))?;
        let columns: Vec<&[u8; COLUMN]> = columns.as_chunks().0.iter().take(count(4)).collect();
        let rows: Vec<&[u8; ROW]> = rows.as_chunks().0.iter().take(count(6)).collect();
        if columns.len() < 2 || rows.len() < 2 || columns.len() < count(4) || rows.len() < count(6) {
            self.lose(What::Table, How::Dropped);
            return Ok(None);
        }
        let mut table = Table::default();
        // How thick the lines are, and what the colours are, is not known.
        self.lose(What::Table, How::Approximated);
        for pair in rows.windows(2) {
            let row = pair[1];
            let looks = part(self, word(row, 12))?;
            let texts = part(self, word(row, 14))?;
            // How many there are, how long each is, and then the texts, each with a 0 behind it.
            let count = usize::from(word(&texts, 0));
            let first = usize::from(word(row, 6));
            let mut at = 2 + 2 * count;
            let mut places = Vec::new();
            self.budget.memory(columns.len() * size_of::<Cell>())?;
            for number in 0..count.min(columns.len()) {
                let len = usize::from(word(&texts, 2 + 2 * number));
                let text = texts.get(at..).unwrap_or_default();
                places.push(&text[..len.min(text.len())]);
                at += len;
            }
            let mut cells = Vec::new();
            for (number, sides) in columns.windows(2).enumerate() {
                let number = number + 1;
                let edge = |at: usize| twips(word(sides[at], 0));
                let look = looks.get(LOOK * number..).unwrap_or_default();
                let text =
                    number.checked_sub(first).and_then(|at| places.get(at)).copied().unwrap_or_default();
                cells.push(self.cell((edge(1) - edge(0)).max(Length::ZERO), look, text)?);
            }
            let height = twips(word(row, 0)) - twips(word(pair[0], 0));
            let side = |at: usize| twips(word(columns[1], at));
            table.rows.push(Row {
                cells,
                height: if height > Length::ZERO { RowHeight::AtLeast(height) } else { RowHeight::Auto },
                padding: Sides { left: side(2), right: side(4), ..Sides::default() },
                ..Row::default()
            });
        }
        Ok(Some(table))
    }

    fn cell(&mut self, width: Length, look: &[u8], text: &[u8]) -> Result<Cell, Error> {
        let byte = |at: usize| look.get(at).copied().unwrap_or_default();
        let letters = Look::of(word(look, 12), byte(14));
        let props = if look.is_empty() { Default::default() } else { self.chars(&letters) };
        self.budget.memory(text.len() * 3 + size_of::<Block>() + size_of::<Inline>())?;
        // Colours have numbers, and what these stand for is not known.
        if byte(15) >> 4 != 0 || byte(23) != 0 {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        let text = text.strip_suffix(b"\0").unwrap_or(text);
        let text = self.letters(text, &letters).replace(char::is_control, " ");
        let alignment = match byte(16) & 0x0f {
            4 => Some(Alignment::Center),
            8 => Some(Alignment::Right),
            _ => None,
        };
        let inlines = match text.is_empty() {
            true => Vec::new(),
            false => vec![Inline { props: props.clone(), ..Inline::new(InlineKind::Text(text)) }],
        };
        let border = (byte(17) != 0).then(|| Border { width: Length::points(1), ..Border::default() });
        Ok(Cell {
            width,
            borders: Sides { top: border, right: border, bottom: border, left: border },
            blocks: vec![Block::Paragraph(Paragraph {
                props: ParaProps { alignment, ..ParaProps::default() },
                inlines,
                mark: props,
                ..Paragraph::default()
            })],
            ..Cell::default()
        })
    }
}
