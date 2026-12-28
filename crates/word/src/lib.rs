//! What .doc and .docx have in common, the formats of Microsoft Word since 1997. Only for these two packages, and for RTF what it shares with them.

pub mod layout;
pub mod read;
pub mod write;

use docmeleon_core::{How, What};
use docmeleon_text::{Alignment, Block, Capitals, CharProps, Strike};

/// The name of what belongs to both formats, for what is their own in a document.
pub const NAME: &str = "word";

/// How many levels Word's lists have.
pub const LEVELS: usize = 9;

/// What is lost of what was read or written last, and has not been told yet.
pub type Lost = Vec<(What, How)>;

/// Whether a block shows anything.
pub fn shows(block: &Block) -> bool {
    match block {
        Block::Paragraph(p) => !p.is_empty(),
        Block::Table(_) => true,
    }
}

/// The same alignment for who counts from the other side.
pub fn mirrored(alignment: Alignment) -> Alignment {
    match alignment {
        Alignment::Left => Alignment::Right,
        Alignment::Right => Alignment::Left,
        other => other,
    }
}

/// Properties that are on in both of two styles are off again, unless they are on in all of the text (ECMA-376 part 1, 17.7.3).
pub fn toggle(wanted: &mut CharProps, character: &CharProps, under: &CharProps, all: &CharProps) {
    let both = |of: fn(&CharProps) -> Option<bool>| -> Option<bool> {
        let (above, below) = (of(character)?, of(under).or(of(all)).unwrap_or(false));
        Some(of(all) == Some(true) || above != below)
    };
    wanted.bold = both(|chars| chars.bold).or(wanted.bold);
    wanted.italic = both(|chars| chars.italic).or(wanted.italic);
    wanted.outline = both(|chars| chars.outline).or(wanted.outline);
    wanted.shadow = both(|chars| chars.shadow).or(wanted.shadow);
    wanted.hidden = both(|chars| chars.hidden).or(wanted.hidden);
    let below = under.capitals.or(all.capitals).unwrap_or_default();
    wanted.capitals = match (character.capitals, below) {
        (Some(Capitals::None), below) => Some(below),
        (Some(above), below) if above == below => Some(all.capitals.unwrap_or_default()),
        (Some(_), Capitals::All) => Some(Capitals::All),
        (above, _) => above.or(wanted.capitals),
    };
    let below = under.strike.or(all.strike).unwrap_or_default();
    wanted.strike = match (character.strike, below) {
        (Some(Strike::None), below) => Some(below),
        (Some(above), below) if above == below => Some(all.strike.unwrap_or_default()),
        (Some(_), Strike::Double) => Some(Strike::Double),
        (above, _) => above.or(wanted.strike),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_in_both_is_off() {
        let bold = |on| CharProps { bold: Some(on), ..CharProps::default() };
        let of = |above: &CharProps, below: &CharProps, all: &CharProps| {
            let mut wanted = above.over(below);
            toggle(&mut wanted, above, below, all);
            wanted.bold
        };
        let nothing = CharProps::default();
        assert_eq!(of(&bold(true), &bold(true), &nothing), Some(false));
        assert_eq!(of(&bold(false), &bold(true), &nothing), Some(true));
        assert_eq!(of(&bold(true), &nothing, &nothing), Some(true));
        assert_eq!(of(&bold(true), &bold(true), &bold(true)), Some(true));
        assert_eq!(of(&nothing, &bold(true), &nothing), Some(true));
    }
}
