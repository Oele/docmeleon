//! Docmeleon's model of a text document: what it says, not what it looks like on a page.
//!
//! A [`Document`] has [`Section`]s with [`Block`]s: paragraphs and tables. A [`Paragraph`] has [`Inline`]s: text, tabs,
//! notes, pictures and fields. Styles and what a place says beyond its style stay apart: every property is an `Option`,
//! and `None` means "not said here". [`Document::chars_at`] and [`Document::paras_at`] put them together.

mod absent;
mod document;
mod font;
mod formula;
mod list;
mod picture;
mod properties;
mod style;
mod word_field;

pub use absent::{Feature, tell_absent};
pub use document::{
    Bands, Block, Bookmark, Border, BorderKind, Borders, Break, Cell, CellJoin, Column, Columns, Document,
    Field, FieldKind, Info, Inline, InlineKind, Note, NoteId, NoteKind, NoteNumbers, NumbersAgain, Own, Page,
    Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Row, RowHeight, Section, SectionStart, Sides,
    Table, VerticalAlign,
};
pub use font::{Font, FontFamily, KnownFonts};
pub use formula::Formula;
pub use list::{Counter, Item, Label, LabelEnd, LabelPart, Level, List, ListId, NumberKind};
pub use properties::{
    Alignment, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position, Strike, TabKind, TabLeader,
    TabStop, Underline,
};
pub use style::{Style, StyleId, StyleKind};
pub use word_field::Symbol;
