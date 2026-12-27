//! Pages: their paper, margins and columns, and their headers and footers.

use docmeleon_text::Bands;

use super::layout::{inches, round};
use super::*;
use crate::read::{plain_footer, width_of};

/// The lines that a header or a footer has at most.
const MOST_LINES: usize = 5;
const INCH: Length = Length::points(72);

/// The lines of the header or the footer: of all pages or of those with an odd number, and of those with an even one, if they are
/// others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Band {
    odd: Vec<Vec<u8>>,
    even: Option<Vec<Vec<u8>>>,
}

/// What the commands before a text say of its pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sheet {
    length: Length,
    top: Length,
    bottom: Length,
    /// Between the header and the text, and between the text and the footer.
    rooms: [Length; 2],
    offset: Length,
    is_wide: bool,
    columns: (u16, Length),
    bands: [Band; 2],
    has_numbers: bool,
}

/// A length for a command that counts lines, or in inches.
fn lines(length: Length) -> (Length, String) {
    let n = length.smallest() / HIGH.smallest();
    if HIGH.scaled(n, 1) == length { (length, n.to_string()) } else { (round(length), inches(length)) }
}

impl Sheet {
    pub(super) fn first() -> Sheet {
        Sheet {
            length: Length::points(792),
            top: HIGH.scaled(3, 1),
            bottom: HIGH.scaled(8, 1),
            rooms: [HIGH.scaled(2, 1); 2],
            offset: Length::new(80, HUNDREDTH),
            is_wide: false,
            columns: (1, Length::ZERO),
            bands: Default::default(),
            has_numbers: true,
        }
    }
}

impl<'a> Writer<'a> {
    /// Writes what is said of the pages of a section, and how it starts. Gives where its lines end.
    pub(super) fn section(
        &mut self,
        number: usize,
        section: &'a Section,
        out: &mut Out,
    ) -> Result<Length, Error> {
        if number > 0 {
            match section.start {
                SectionStart::Page => out.command(".pa"),
                SectionStart::EvenPage | SectionStart::OddPage => {
                    out.command(".pa");
                    self.lose(What::Section, How::Approximated);
                }
                SectionStart::Column => out.command(".cb"),
                SectionStart::Continuous => {}
            }
        }
        let page = &section.page;
        let most = INCH.scaled(100, 1);
        let (length, length_text) = lines(page.height.clamp(INCH, most));
        // The paper of this length that is about as wide.
        let far = |is_wide: bool| (width_of(length, is_wide) - page.width).smallest().abs();
        let is_wide = far(true) < far(false);
        let width = width_of(length, is_wide);
        let offset = round(page.margins.left + page.gutter).clamp(Length::ZERO, width - INCH);
        let count = section.columns.count.clamp(1, 8);
        let gap = round(section.columns.gap).clamp(Length::ZERO, INCH);
        let room = page.width - page.margins.left - page.gutter - page.margins.right;
        let edge = (room - gap.scaled(i64::from(count) - 1, 1)).scaled(1, count.into());
        let edge = round(edge).clamp(INCH.scaled(1, 2), INCH.scaled(30, 1));
        let is_about = |a: Length, b: Length| (a - b).smallest().abs() <= Length::PER_INCH / 100;
        let is_other = !is_about(page.width, width)
            || !is_about(page.height, length)
            || !is_about(offset, page.margins.left + page.gutter)
            || count != section.columns.count.max(1);
        if is_other || section.columns.line {
            self.lose_all(What::Section, How::Approximated);
        }
        if section.first_page_differs {
            self.lose_all(What::Header, How::Dropped);
        }
        let [(top, top_text), (bottom, bottom_text)] =
            [page.margins.top, page.margins.bottom].map(|margin| lines(margin.clamp(Length::ZERO, most)));

        // The header's lines go as far as this one.
        let right = self.band_right(section).unwrap_or(edge);
        if out.lay.right != right {
            out.command(&format!(".rm {}", inches(right)));
            out.lay.right = right;
        }
        let headers = self.bands(&section.headers, right, out)?;
        let is_plain = is_plain(section, self.document.even_pages_differ);
        let footers = if is_plain { Band::default() } else { self.bands(&section.footers, right, out)? };
        let rooms = [(top, page.header, &headers), (bottom, page.footer, &footers)];
        let rooms = rooms.map(|(margin, from_edge, band)| {
            let count = band.odd.len().max(1) as i64;
            let has_any = *band != Band::default();
            let room = (margin - from_edge - HIGH.scaled(count, 1)).max(Length::ZERO);
            has_any.then(|| lines(room))
        });

        let mut sheet = out.sheet.clone();
        let mut say = |name: &str, own: &mut Length, (length, text): (Length, String)| {
            if (*own - length).smallest().abs() > Length::PER_INCH / 200 {
                *own = length;
                out.command(&format!("{name} {text}"));
            }
        };
        say(".pl", &mut sheet.length, (length, length_text));
        say(".mt", &mut sheet.top, (top, top_text));
        say(".mb", &mut sheet.bottom, (bottom, bottom_text));
        for ((name, own), room) in [".hm", ".fm"].into_iter().zip(&mut sheet.rooms).zip(rooms) {
            if let Some(room) = room {
                say(name, own, room);
            }
        }
        say(".po", &mut sheet.offset, (offset, inches(offset)));
        if std::mem::replace(&mut sheet.is_wide, is_wide) != is_wide {
            out.command(if is_wide { ".pr or=l" } else { ".pr or=p" });
        }
        let columns = (count, if count > 1 { gap } else { Length::ZERO });
        if std::mem::replace(&mut sheet.columns, columns) != columns {
            out.command(&if count > 1 { format!(".co {count}, {}", inches(gap)) } else { ".co 1".into() });
        }
        for ((name, own), band) in (*b"hf").into_iter().zip(&mut sheet.bands).zip([headers, footers]) {
            if *own != band {
                put_band(name, own, &band, out);
                *own = band;
            }
        }
        if let Some(first) = section.first_page {
            let fits = first.min(9999);
            if fits != first {
                self.lose_all(What::Section, How::Approximated);
            }
            out.command(&format!(".pn {fits}"));
            sheet.has_numbers = true;
        }
        // Without a footer WordStar prints the number of the page there.
        let has_none = sheet.bands[1] == Band::default() && sheet.bottom > Length::ZERO;
        if has_none && sheet.has_numbers != is_plain {
            sheet.has_numbers = is_plain;
            out.command(if is_plain { ".pg" } else { ".op" });
        }
        out.sheet = sheet;
        Ok(edge)
    }

    /// Where the lines of a header end: where its own tab stops say so.
    fn band_right(&self, section: &Section) -> Option<Length> {
        let all =
            [&section.headers, &section.footers].into_iter().flat_map(|bands| [&bands.other, &bands.even]);
        let paragraphs = all.flatten().flatten().filter_map(|block| match block {
            Block::Paragraph(p) if p.inlines.iter().any(|inline| matches!(inline.kind, InlineKind::Tab)) => {
                Some(p)
            }
            _ => None,
        });
        let stops: Vec<TabStop> = paragraphs.flat_map(|p| self.paras(p).tabs.unwrap_or_default()).collect();
        let of = |kind: TabKind| {
            stops.iter().filter(move |stop| stop.kind == kind).map(|stop| stop.position).max()
        };
        let right = of(TabKind::Right).or_else(|| of(TabKind::Center).map(|middle| middle.scaled(2, 1)));
        right.map(round).filter(|&right| right >= INCH && right <= INCH.scaled(30, 1))
    }

    fn bands(&mut self, bands: &'a Bands, right: Length, out: &Out) -> Result<Band, Error> {
        let odd = self.band(bands.other.as_deref().unwrap_or(&[]), right, out)?;
        let even = match self.document.even_pages_differ {
            true if bands.even != bands.other => {
                Some(self.band(bands.even.as_deref().unwrap_or(&[]), right, out)?)
            }
            _ => None,
        };
        Ok(Band { even: even.filter(|even| *even != odd), odd })
    }

    /// The lines of a header or a footer, as they stand after their commands.
    fn band(&mut self, blocks: &'a [Block], right: Length, out: &Out) -> Result<Vec<Vec<u8>>, Error> {
        self.enter()?;
        let mut all: Vec<Vec<u8>> = Vec::new();
        for block in blocks {
            self.budget.memory(size_of::<Out>())?;
            // The pieces of each line, and how its end looks if that is said.
            let mut lines: Vec<(Vec<Piece>, Lay, Option<Look>)> = Vec::new();
            match block {
                Block::Paragraph(p) => {
                    let props = self.paras(p);
                    self.count_paras(&props);
                    if props.page_break_before == Some(true) {
                        self.lose(What::ParagraphFormat, How::Dropped);
                    }
                    let is_moved = [props.left, props.right, props.first_line];
                    let is_moved = is_moved.into_iter().flatten().any(|length| round(length) != Length::ZERO);
                    if is_moved || props.line_spacing.is_some_and(|spacing| spacing != LineSpacing::default())
                    {
                        self.lose(What::ParagraphFormat, How::Approximated);
                    }
                    let mut pieces = Vec::new();
                    self.inlines(p.typed_label(), p.style, Kind::Band, &mut pieces)?;
                    self.inlines(&p.inlines, p.style, Kind::Band, &mut pieces)?;
                    let ParaProps { alignment, tabs, .. } = props;
                    let props = ParaProps { alignment, tabs, ..ParaProps::default() };
                    let lay = self.lay(&props, right, &pieces, Kind::Band);
                    let mut line = Vec::new();
                    for piece in pieces {
                        if matches!(piece, Piece::Line) {
                            lines.push((std::mem::take(&mut line), lay.clone(), None));
                        } else {
                            line.push(piece);
                        }
                    }
                    let mark = self.look(&p.mark, None, p.style, false);
                    lines.push((line, lay, Some(mark)));
                }
                Block::Table(table) => {
                    self.lose(What::Table, How::Approximated);
                    for row in &table.rows {
                        let mut pieces = Vec::new();
                        let ends = self.row(row, Kind::Band, &mut pieces)?;
                        let tabs = ends.iter().map(|&position| TabStop { position, ..TabStop::default() });
                        let props = ParaProps { tabs: Some(tabs.collect()), ..ParaProps::default() };
                        let lay = self.lay(&props, right, &pieces, Kind::Band);
                        lines.push((pieces, lay, None));
                    }
                }
            }
            for (pieces, lay, mark) in lines {
                if all.len() == MOST_LINES {
                    self.lose(What::Header, How::Dropped);
                    break;
                }
                let mut inside = Out::new(Kind::Band);
                inside.look = out.look.with(Look::first());
                inside.has_set = out.has_set;
                let last = pieces.iter().rev().find_map(Piece::look).unwrap_or(inside.look);
                let mark = mark.map_or(last, |mark| last.with(mark));
                self.pieces(pieces, lay, mark, &mut inside)?;
                all.push(inside.bytes);
            }
            self.paragraph += 1;
        }
        self.depth -= 1;
        Ok(all)
    }
}

/// Whether a section has the footer that WordStar prints by itself, and no other.
fn is_plain(section: &Section, even_pages_differ: bool) -> bool {
    let Bands { other, even, .. } = &section.footers;
    let plain = Some(plain_footer());
    *other == plain && (!even_pages_differ || *even == plain)
}

/// Writes the lines of a header or a footer, in the place of others.
fn put_band(name: u8, last: &Band, band: &Band, out: &mut Out) {
    let lines = |band: &Band| band.odd.len().max(band.even.as_ref().map_or(0, Vec::len));
    let has_even = band.even.is_some();
    for number in 0..lines(last).max(lines(band)) {
        let mut put = |pages: &str, line: Option<&Vec<u8>>| {
            out.bytes.extend([b'.', name, b'1' + number as u8]);
            out.bytes.extend(pages.bytes());
            if let Some(line) = line {
                // A line without letters has a space more: there is one after the command that does not count.
                out.bytes.extend(if line.is_empty() { &b"  "[..] } else { b" " });
                out.bytes.extend(line);
            }
            out.bytes.extend(b"\r\n");
        };
        if number < lines(last) {
            put("", None);
        }
        let odd = band.odd.get(number);
        if has_even {
            put("o", odd);
            put("e", band.even.as_ref().and_then(|even| even.get(number)));
        } else if odd.is_some() {
            put("", odd);
        }
    }
}
