//! What text comes to that has the styles of a file.
//!
//! Word puts together what it says of a text otherwise than the model does. A property such as bold is off again where both the
//! paragraph's and the character style have it; the style of a table lies below that of a paragraph; and letters of East Asia, of
//! Hebrew and the like have fonts and sizes of their own. What the model would come to otherwise is said at the text itself.

use docmeleon_text::{CharProps, ParaProps, StyleId};

use super::chars::{Chars, Script};
use super::paras::Paras;
use crate::toggle;

/// How far styles that are based on others are followed.
const DEEPEST: usize = 100;

/// The places of the styles in an order in which each comes after the one that it is based on, which `bases` says.
pub fn in_order(bases: &[Option<StyleId>]) -> Vec<usize> {
    let mut order = Vec::with_capacity(bases.len());
    let mut is_seen = vec![false; bases.len()];
    for start in 0..bases.len() {
        // Down to a style that is done or is based on none, and back.
        let from = order.len();
        let mut next = Some(start);
        while let Some(at) = next.filter(|&at| !is_seen[at] && order.len() - from < DEEPEST) {
            is_seen[at] = true;
            order.push(at);
            next = bases[at].map(|id| id.0 as usize);
        }
        order[from..].reverse();
    }
    order
}

/// Lets no style be based on itself, not by way of others either. How many circles there were.
pub fn break_circles(based_on: &mut [Option<StyleId>]) -> usize {
    let mut circles = 0;
    // By which start each was seen first, counted from 1.
    let mut seen = vec![0; based_on.len()];
    for start in 0..based_on.len() {
        let mut at = start;
        while seen[at] == 0 {
            seen[at] = start + 1;
            let Some(next) = based_on[at] else { break };
            if seen[next.0 as usize] == start + 1 {
                based_on[at] = None;
                circles += 1;
                break;
            }
            at = next.0 as usize;
        }
    }
    circles
}

/// What a table says of the text in a cell.
#[derive(Debug, Default)]
pub struct Look {
    /// Looks that are the same have the same number; 0 is none.
    pub number: usize,
    /// What it says of characters.
    pub chars: Chars,
    /// What it says of paragraphs.
    pub paras: Paras,
}

/// What text of a script has to say with a character style and a paragraph style to come to what Word shows, where it says nothing
/// itself. `under` is what the file has below the character style, where that is not what the paragraph's style says. `all` is what is
/// said of all text.
pub fn unsaid(
    character: &Chars,
    paragraph: &Chars,
    under: &Chars,
    look: &Look,
    all: &Chars,
    script: Script,
) -> CharProps {
    let have = character.props.over(&paragraph.props).over(&all.props);
    let defaults = all.of(script);
    let mut under = under.of(script);
    if look.number > 0 {
        // What the paragraph's style has as all text has it gives way to the table's.
        under = under.without(&defaults).over(&look.chars.of(script)).over(&under);
    }
    let character = character.of(script);
    let mut wanted = character.over(&under);
    toggle(&mut wanted, &character, &under, &defaults);
    wanted.over(&defaults).without(&have)
}

/// The same of a paragraph with a style that says `under`, for what a table says.
pub fn unsaid_paras(under: &Paras, look: &Look, all: &Paras) -> ParaProps {
    if look.number == 0 {
        return ParaProps::default();
    }
    let (under, all) = (&under.props, &all.props);
    let wanted = under.without(all).over(&look.paras.props).over(under).over(all);
    wanted.without(&under.over(all))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_style_is_based_on_comes_first() {
        let of =
            |bases: &[Option<u32>]| in_order(&bases.iter().map(|base| base.map(StyleId)).collect::<Vec<_>>());
        assert_eq!(of(&[Some(2), None, Some(1)]), [1, 2, 0]);
        assert_eq!(of(&[Some(1), Some(0), Some(2)]), [1, 0, 2]);
    }

    #[test]
    fn circles_are_broken() {
        let ids = |all: &[i32]| -> Vec<Option<StyleId>> {
            all.iter().map(|&n| u32::try_from(n).ok().map(StyleId)).collect()
        };
        let mut styles = ids(&[1, 2, 0, 0, 4, -1, 5]);
        assert_eq!(break_circles(&mut styles), 2);
        assert_eq!(styles, ids(&[1, 2, -1, 0, -1, -1, 5]));
        assert_eq!(break_circles(&mut styles), 0);
    }
}
