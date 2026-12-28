//! What a file says of characters: apart for the letters of three kinds of scripts.

use std::sync::Arc;

use docmeleon_core::Length;
use docmeleon_text::CharProps;

/// Which letters text is in, as Word sees it: each can have a font of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Script {
    /// Latin, Greek, Cyrillic, and all that is not one of the others.
    West,
    /// Chinese, Japanese and Korean.
    East,
    /// Arabic, Hebrew, the scripts of India: Word calls them complex.
    Complex,
}

impl Script {
    /// Which font a character is in; none for one that is in that of what is around it.
    pub fn of(c: char) -> Option<Script> {
        Some(match c {
            ' ' | '\u{a0}' | '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' | '\u{2060}' => return None,
            '\u{590}'..='\u{109f}'
            | '\u{1780}'..='\u{17ff}'
            | '\u{fb1d}'..='\u{fdff}'
            | '\u{fe70}'..='\u{fefc}' => Script::Complex,
            '\u{1100}'..='\u{11ff}'
            | '\u{2e80}'..='\u{a4cf}'
            | '\u{ac00}'..='\u{d7ff}'
            | '\u{f900}'..='\u{faff}'
            | '\u{fe30}'..='\u{fe4f}'
            | '\u{ff00}'..='\u{ffef}'
            | '\u{20000}'..='\u{3ffff}' => Script::East,
            _ => Script::West,
        })
    }
}

/// What is said of letters in one of the other two scripts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Other {
    /// The name of the font.
    pub font: Option<Arc<str>>,
    /// Its size.
    pub size: Option<Length>,
    /// Bold.
    pub bold: Option<bool>,
    /// Italic.
    pub italic: Option<bool>,
    /// The language, as "en-GB".
    pub language: Option<Arc<str>>,
}

impl Other {
    /// With all that it does not say as `base` has it.
    fn over(&self, base: &Other) -> Other {
        Other {
            font: self.font.clone().or_else(|| base.font.clone()),
            size: self.size.or(base.size),
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            language: self.language.clone().or_else(|| base.language.clone()),
        }
    }
}

/// What is said of characters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chars {
    /// What is said of western letters, and of all where no script makes a difference.
    pub props: CharProps,
    /// The number of the font, in a file that has them by numbers.
    pub font: Option<u16>,
    /// What is said of letters of East Asia. Only their font and language count.
    pub east: Other,
    /// What is said of complex ones.
    pub complex: Other,
    /// The text counts as that of a complex script, whatever its letters.
    pub is_complex: Option<bool>,
}

impl Chars {
    /// With all that it does not say as `base` has it.
    pub fn over(&self, base: &Chars) -> Chars {
        Chars {
            props: self.props.over(&base.props),
            font: self.font.or(base.font),
            east: self.east.over(&base.east),
            complex: self.complex.over(&base.complex),
            is_complex: self.is_complex.or(base.is_complex),
        }
    }

    /// What it says of text in a script.
    pub fn of(&self, script: Script) -> CharProps {
        let props = self.props.clone();
        match script {
            Script::West => props,
            // The size and the weight are those of all text.
            Script::East => {
                CharProps { font: self.east.font.clone(), language: self.east.language.clone(), ..props }
            }
            Script::Complex => {
                let Other { font, size, bold, italic, language } = self.complex.clone();
                CharProps { font, size, bold, italic, language, ..props }
            }
        }
    }
}
