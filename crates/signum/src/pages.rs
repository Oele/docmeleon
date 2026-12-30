//! The lines of the pages.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Losses, Place, What};

use crate::file::{File, Line, Page, Placed, Row};
use crate::letters::sign;
use crate::lines::{Cell, TextLine, join_between};
use crate::widths::Widths;

/// The bit of a letter that is tall. If it is wide too, it is just large.
pub(crate) const TALL: u8 = 0x02;

/// What stands on a page, without the lines that have nothing.
#[derive(Clone, Debug, Default)]
pub(crate) struct PageText {
    pub page: Page,
    pub header: Vec<TextLine>,
    pub body: Vec<TextLine>,
    /// How low the last line of the text is, also if it is empty.
    pub end: i32,
    pub footer: Vec<TextLine>,
    /// From the top to the bottom.
    pub pictures: Vec<Picture>,
}

/// A picture on a page. Heights are in 1/54 inch, as those of lines.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Picture {
    pub placed: Placed,
    pub top: i32,
    pub bottom: i32,
    /// Text or another picture stands beside it or on it, or it is not between the header and the footer.
    pub is_among: bool,
}

impl Picture {
    fn new(placed: Placed) -> Picture {
        let [y, above, height] = [placed.y, placed.above, placed.height].map(i32::from);
        Picture { placed, top: y - above / 2, bottom: y + (height - above) / 2, is_among: false }
    }
}

/// Reads the lines of all pages.
pub(crate) fn pages(
    file: &File<'_>,
    widths: &Widths,
    pitch: i32,
    budget: &mut Budget,
    losses: &mut Losses,
) -> Result<Vec<PageText>, Error> {
    let mut known: Vec<Page> = Vec::new();
    for page in file.pages() {
        budget.memory(size_of::<Page>())?;
        known.push(page);
    }
    known.sort_by_key(|page| page.index);
    let mut pages: Vec<PageText> = Vec::new();
    let mut y: i32 = 0;
    for row in file.rows() {
        budget.work(1)?;
        let line = match row {
            Row::Line(line) => line,
            Row::Broken(place) => {
                losses.add(What::Damage, How::Dropped, Place::Byte(place as u64));
                continue;
            }
        };
        if line.begins_page() || pages.is_empty() {
            budget.memory(size_of::<PageText>())?;
            let index = line.more.filter(|_| line.is_edge()).unwrap_or_default();
            let page = known.binary_search_by_key(&index, |page| page.index).map(|at| known[at]);
            pages.push(PageText { page: page.unwrap_or_default(), ..PageText::default() });
            y = 0;
        }
        if line.is_edge() {
            continue;
        }
        y = y.saturating_add(i32::from(line.skip) + 1);
        let text = text_line(&line, y, widths, budget, losses)?;
        let Some(page) = pages.last_mut() else { continue };
        let [height, header, footer] = [page.page.height, page.page.header, page.page.footer].map(i32::from);
        if text.cells.is_empty() {
            if text.is_main && y <= height - footer {
                page.end = y;
            }
            continue;
        }
        if y <= header {
            page.header.push(text);
        } else if y > height - footer && y <= height {
            page.footer.push(text);
        } else {
            page.end = y;
            page.body.push(text);
        }
    }
    for page in &mut pages {
        for part in [&mut page.header, &mut page.body, &mut page.footer] {
            // In headers and footers no line is said to be one of the text.
            if part.iter().any(|line| line.is_main) {
                *part = join_between(std::mem::take(part), pitch, budget)?;
            }
        }
    }
    let mut pictures: HashMap<u16, Vec<Picture>> = HashMap::new();
    for placed in file.placed() {
        budget.work(1)?;
        budget.memory(size_of::<Picture>())?;
        pictures.entry(placed.page).or_default().push(Picture::new(placed));
    }
    for page in &mut pages {
        page.pictures = pictures.remove(&page.page.order).unwrap_or_default();
        page.pictures.sort_by_key(|picture| (picture.top, picture.placed.x));
        let [height, header, footer] = [page.page.height, page.page.header, page.page.footer].map(i32::from);
        let mut last: Option<Picture> = None;
        for picture in &mut page.pictures {
            budget.work(page.body.len() + 1)?;
            // A line has its room above it.
            let is_beside =
                |line: &TextLine| line.y > picture.top + pitch / 2 && line.y - pitch / 2 < picture.bottom;
            let is_out = picture.top < header - pitch / 2 || picture.bottom > height - footer + pitch / 2;
            let is_over = last.is_some_and(|last| {
                let end = i32::from(last.placed.x) + i32::from(last.placed.width);
                picture.top < last.bottom - pitch / 2 && i32::from(picture.placed.x) < end - pitch
            });
            picture.is_among = is_out || is_over || page.body.iter().any(is_beside);
            last = Some(*picture);
        }
    }
    // Those on pages without any text, that are not there.
    let mut places: Vec<usize> =
        pictures.into_values().flatten().map(|picture| picture.placed.place).collect();
    places.sort_unstable();
    for place in places {
        losses.add(What::Picture, How::Dropped, Place::Byte(place as u64));
    }
    Ok(pages)
}

fn text_line(
    line: &Line<'_>,
    y: i32,
    widths: &Widths,
    budget: &mut Budget,
    losses: &mut Losses,
) -> Result<TextLine, Error> {
    let mut lose = |what, how| losses.add(what, how, Place::Byte(line.place as u64));
    if line.more.is_some_and(|more| more != 0) {
        lose(What::Unknown, How::Dropped);
    }
    budget.work(line.data.len())?;
    budget.memory(size_of::<TextLine>() + line.data.len() / 2 * size_of::<Cell>())?;
    let mut cells = Vec::new();
    let mut x: i32 = 0;
    let mut look = 0;
    for letter in line.letters() {
        let Some(letter) = letter else {
            lose(What::Damage, How::Dropped);
            break;
        };
        x = x.saturating_add(letter.distance.into());
        if letter.more != 0 {
            lose(What::Unknown, How::Dropped);
        }
        let known = widths.fonts[usize::from(letter.font)].letter(letter.code);
        if known.is_none() {
            lose(What::Character, How::Replaced);
        }
        // Letters that are only tall or only wide become a little larger.
        let odd = letter.look & (TALL | Cell::WIDE);
        if odd != look && (odd == TALL || odd == Cell::WIDE) {
            lose(What::CharacterFormat, How::Approximated);
        }
        look = odd;
        cells.push(Cell {
            x,
            end: x.saturating_add(widths.width(&letter)),
            letter: known.unwrap_or_else(|| sign(letter.code)),
            font: letter.font,
            look: letter.look,
            is_underlined: letter.is_underlined,
            ..Cell::default()
        });
    }
    Ok(TextLine {
        y,
        is_main: line.flags & Line::IS_MAIN != 0,
        is_first: line.flags & Line::IS_FIRST != 0,
        cells,
    })
}
