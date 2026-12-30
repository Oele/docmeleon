//! Word of the Series 5: a file of parts, with the text in one piece and how it looks in another.

mod looks;
mod objects;
mod parts;
mod story;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Bands, CharProps, Document, Font, FontFamily, Page, ParaProps, Section, Style, StyleId,
};

use parts::{LAYOUT, Layout, PASSWORD, Pages, Parts, STYLES, Styles, TEXT, Taker};
use story::Story;

/// How high letters are where nothing says it.
const USUAL_SIZE: Length = Length::points(10);

/// Reads the document in the bytes of a file.
pub(crate) fn read(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let mut losses = Losses::new();
    let Some(parts) = Parts::read(data) else {
        losses.add(What::Damage, How::Dropped, Place::Document);
        return Ok((Document { sections: vec![Section::default()], ..Document::default() }, losses));
    };
    if parts.get(PASSWORD).is_some() {
        return Err(Error::Protected);
    }
    let mut taker = Taker { budget: &mut budget, fonts: Vec::new(), unknown: None };
    let mut is_whole = true;
    let mut note = |is_all: bool| is_whole &= is_all;

    let styles = parts.get(STYLES).map(|from| Styles::read(from, &mut taker)).transpose()?;
    note(styles.as_ref().is_some_and(|(_, is_all)| *is_all));
    let styles = styles.map(|(styles, _)| styles).unwrap_or_default();
    let layout = parts.get(LAYOUT).map(|from| Layout::read(from, &mut taker)).transpose()?;
    // A text without any is as the first style has it.
    note(layout.as_ref().is_none_or(|(_, is_all)| *is_all));
    let layout = layout.map(|(layout, _)| layout).unwrap_or_default();
    let pages = Pages::read(&parts, &mut taker)?;
    note(pages.as_ref().is_some_and(|(_, is_all)| *is_all));
    let pages = pages.map(|(pages, _)| pages);
    let (text, place) = match parts.get(TEXT).and_then(|mut from| Some((from.count()?, from))) {
        Some((len, from)) => {
            let rest = from.rest();
            note(len <= rest.len());
            (&rest[..len.min(rest.len())], from.place())
        }
        None => {
            note(false);
            (&data[..0], 0)
        }
    };
    if !is_whole {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    let (fonts, unknown) = (taker.fonts, taker.unknown);
    if let Some(place) = unknown {
        losses.add(What::Unknown, How::Dropped, Place::Byte(place as u64));
    }

    let mut document = Document {
        default_chars: CharProps { size: Some(USUAL_SIZE), ..CharProps::default() },
        default_paras: ParaProps { widow_control: Some(true), ..ParaProps::default() },
        default_tab: Some(story::usual_tabs(text, &layout, &styles, &mut budget)?),
        fonts: fonts.iter().map(|(name, screen)| font(name, *screen)).filter(Font::says_more).collect(),
        ..Document::default()
    };
    for (name, level, stands, chars) in std::iter::once(("Normal", 0, &styles.normal.0, &styles.normal.1))
        .chain(styles.others.iter().map(|style| (&style.name[..], style.level, &style.stands, &style.chars)))
    {
        budget.memory(size_of::<Style>() + name.len() + stands.len())?;
        let is_first = document.styles.is_empty();
        let full = if is_first { stands.clone() } else { stands.over(&styles.normal.0) };
        let mut paras = stands.props(&full);
        // Heading 1 has level 1.
        paras.outline_level = u8::try_from(level).ok().filter(|level| (1..=9).contains(level));
        document.styles.push(Style {
            name: name.to_owned(),
            based_on: (!is_first).then_some(StyleId(0)),
            chars: chars.clone(),
            paras,
            ..Style::default()
        });
    }

    let page = pages.as_ref().map(page).unwrap_or_default();
    let width = page.width - page.margins.left - page.margins.right;
    let mut story = Story::new(&parts, &styles, document, budget, losses, width);
    let blocks = story.text(text, place, &layout, &[], None)?;
    let mut section = Section { page, blocks, ..Section::default() };
    if let Some(pages) = &pages {
        section.first_page = Some(pages.first).filter(|&first| first != 1);
        let mut bands = [Bands::default(), Bands::default()];
        for (band, out) in pages.bands.iter().zip(&mut bands) {
            let Some(band) = band else { continue };
            out.other = story.band(band)?;
            section.first_page_differs |= out.other.is_some() && !band.is_on_first;
        }
        if section.first_page_differs {
            for (band, out) in pages.bands.iter().zip(&mut bands) {
                if band.as_ref().is_some_and(|band| band.is_on_first) {
                    out.first.clone_from(&out.other);
                }
            }
        }
        [section.headers, section.footers] = bands;
    }
    let (mut document, losses) = story.finish();
    document.sections.push(section);
    Ok((document, losses))
}

/// What the number of the font on the screen says of one: 1 is without serifs, 2 is that of a typewriter and 3 has serifs.
fn font(name: &str, screen: u8) -> Font {
    let family = match screen {
        1 => FontFamily::Swiss,
        2 => FontFamily::Modern,
        3 => FontFamily::Roman,
        _ => return Font::by_name(name),
    };
    let known = Font::by_name(name);
    // A program that wrote the file elsewhere had to choose; what the name says is better.
    if known.is_known() { known } else { Font { family, is_fixed: Some(screen == 2), ..known } }
}

/// No paper is smaller or larger.
const PAPER: [Length; 2] = [Length::twips(1440), Length::twips(22 * 1440)];

fn page(pages: &Pages<'_>) -> Page {
    let mut page = Page::default();
    if let Some([width, height]) = pages.paper {
        [page.width, page.height] = [width, height].map(|side| side.clamp(PAPER[0], PAPER[1]));
    }
    let [header, footer, left, right, top, bottom] = pages.edges;
    // What leaves no room for text is not what was meant.
    let fits = |one: Length, other: Length, all: Length| one + other + Length::points(18) <= all;
    if fits(left, right, page.width) {
        [page.margins.left, page.margins.right] = [left, right];
    }
    if fits(top, bottom, page.height) {
        [page.margins.top, page.margins.bottom] = [top, bottom];
    }
    if header <= page.height {
        page.header = header;
    }
    if footer <= page.height {
        page.footer = footer;
    }
    page
}
