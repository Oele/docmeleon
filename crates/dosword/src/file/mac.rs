//! Files of Word 1 for the Macintosh and of Microsoft Write for the Atari ST.
//!
//! They have the pages and the tables of Word for DOS. In a byte with several things the first bit is the highest one, where it is the
//! lowest one in DOS; a number of more than one bit is not turned round.

use super::*;

/// Up to its tab stops, which are as many as there are bytes for.
const RULER: usize = STOPS;

/// The parts of a file.
pub(super) fn parts(data: &[u8], mut budget: Budget) -> Result<Parts<'_>, Error> {
    let order = Order::Highest;
    let end = order.long(data, 14).unwrap_or(0).max(PAGE);
    let mut damaged = u32::from(end > data.len());
    let text = &data[PAGE..end.min(data.len())];
    // In pages: the paragraphs, the footnotes, how the divisions look, the divisions, and the printed pages.
    let [rulers, notes, sections, divisions, after] =
        [18, 20, 22, 24, 26].map(|at| usize::from(order.word(data, at).unwrap_or(0)));
    let mut said = |from: usize, to: usize| pages::read(data, from..to, order, &mut damaged, &mut budget);
    let looks = said(end.div_ceil(PAGE), rulers)?.into_iter();
    let looks = looks.map(|(end, said)| (end, look(said))).collect();
    let rulers = said(rulers, notes)?.into_iter();
    let rulers = rulers.map(|(end, said)| (end, ruler(said))).collect();
    let mut tables = Tables { data, order, text: text.len(), damaged, budget };
    let notes = if notes != sections { tables.notes(notes * PAGE)? } else { Vec::new() };
    let divisions =
        if divisions != after { tables.divisions(divisions * PAGE, division)? } else { Vec::new() };
    Ok(Parts {
        system: system(text),
        text: Cow::Borrowed(text),
        looks,
        rulers,
        notes,
        divisions,
        damaged: tables.damaged,
        ..Parts::default()
    })
}

/// What a file was written on. Only on the Atari there is a line feed after each paragraph.
fn system(text: &[u8]) -> System {
    let returns = text.iter().filter(|&&b| b == b'\r').count();
    let feeds = text.windows(2).filter(|two| two == b"\r\n").count();
    if 2 * feeds > returns { System::AtariSt } else { System::Macintosh }
}

/// How characters look. The first byte says of nearly all files' text that it is all in the style, whatever comes after it.
pub(crate) fn look(said: &[u8]) -> Look {
    let [_, first, size, second, third, raised] = lengthen(said, [0, 2, 24, 0, 0, 0]);
    Look {
        is_styled: false,
        style: 0,
        bold: first & 0x80 != 0,
        italic: first & 0x40 != 0,
        font: u16::from(third >> 5) << 6 | u16::from(first & 0x3f),
        size,
        underline: second & 0x80 != 0,
        strike: second & 0x40 != 0,
        double_underline: second & 0x20 != 0,
        is_new: false,
        capitals: match second >> 2 & 3 {
            0 => Capitals::None,
            1 => Capitals::All,
            _ => Capitals::Small,
        },
        is_special: second & 2 != 0,
        hidden: second & 1 != 0,
        outline: third & 0x10 != 0,
        shadow: third & 8 != 0,
        raised: raised as i8,
        color: 0,
    }
}

/// How a paragraph stands.
pub(crate) fn ruler(said: &[u8]) -> Ruler {
    let stops = said.get(STOPS..).unwrap_or_default().as_chunks::<4>().0.iter();
    let stops =
        stops.map(|b| Stop { at: u16::from_be_bytes([b[0], b[1]]), kind: b[2] >> 5, leader: b[2] >> 2 & 7 });
    let stops = stops.take_while(|stop| stop.at != 0).take(Ruler::MOST_STOPS).collect();
    let said = lengthen(said, [0; RULER]);
    let twips = |at: usize| i16::from_be_bytes([said[at], said[at + 1]]);
    let band = said[16];
    Ruler {
        is_styled: false,
        style: 0,
        char_style: 0,
        alignment: match said[1] >> 6 {
            0 => Alignment::Left,
            1 => Alignment::Center,
            2 => Alignment::Right,
            _ => Alignment::Justify,
        },
        keep_together: said[1] & 0x20 != 0,
        keep_with_next: said[1] & 0x10 != 0,
        right: twips(4),
        left: twips(6),
        first: twips(8),
        spacing: twips(10),
        above: twips(12),
        below: twips(14),
        // Four bits that are one number, as in DOS.
        band: (band & 0xe0 != 0).then_some(Band {
            is_footer: band & 0x10 != 0,
            on_odd: band & 0x20 != 0,
            on_even: band & 0x40 != 0,
            on_first: band & 0x80 != 0,
        }),
        is_picture: band & 8 != 0,
        stops,
        ..Ruler::default()
    }
}

/// The paper of a division: Letter, with an inch above and below the text and one and a quarter beside it, where it says nothing. That
/// lines have numbers is not known to be anywhere.
pub(crate) fn division(said: &[u8]) -> Division {
    let usual = Division::default();
    let word = |at: usize, usual: u16| Order::Highest.word(said, at).unwrap_or(usual);
    let byte = |at: usize, usual: u8| said.get(at).copied().unwrap_or(usual);
    let (kind, flags) = (byte(1, 0x40), byte(16, 0));
    Division {
        is_styled: false,
        style: 0,
        start: kind >> 5,
        numbers: kind >> 2 & 7,
        lines_again: 0,
        height: word(2, usual.height),
        width: word(4, usual.width),
        first_page: Some(word(6, u16::MAX)).filter(|&number| number != u16::MAX),
        top: word(8, usual.top),
        text_height: word(10, usual.text_height),
        left: word(12, usual.left),
        text_width: word(14, usual.text_width),
        has_line_numbers: false,
        has_page_numbers: flags & 2 != 0,
        notes_at_end: flags & 1 != 0,
        columns: byte(17, 1),
        // Three quarters of an inch from the edges.
        header: word(18, 1080),
        footer: word(20, 14_760),
        gap: word(22, usual.gap),
        gutter: word(24, usual.gutter),
        number_top: word(26, 1080),
        number_left: word(28, usual.number_left),
        ..usual
    }
}
