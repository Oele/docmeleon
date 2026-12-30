//! The document and its parts.

use std::sync::Arc;

use docmeleon_core::{Color, Length};

use crate::{Alignment, CharProps, Font, Label, List, NumberKind, ParaProps, Style, StyleId};

/// A text document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    /// Its title and the like.
    pub info: Info,
    /// How characters look where nothing else is said.
    pub default_chars: CharProps,
    /// How paragraphs stand where nothing else is said.
    pub default_paras: ParaProps,
    /// How far tab stops are apart after a paragraph's own ones. None is only for a document that was not read from a file: then it is
    /// as each program likes.
    pub default_tab: Option<Length>,
    /// What it says of fonts beyond what their names tell. Not every font that it names is here; see [`Document::known_fonts`].
    pub fonts: Vec<Font>,
    /// Its styles; a [`StyleId`] is a place in it.
    pub styles: Vec<Style>,
    /// Its lists; a [`ListId`](crate::ListId) is a place in it.
    pub lists: Vec<List>,
    /// Its text. A document has at least one section.
    pub sections: Vec<Section>,
    /// Its footnotes and endnotes; a [`NoteId`] is a place in it.
    pub notes: Vec<Note>,
    /// How its footnotes are numbered.
    pub footnotes: NoteNumbers,
    /// How its endnotes are.
    pub endnotes: NoteNumbers,
    /// Its pictures; a [`PictureId`] is a place in it.
    pub pictures: Vec<Picture>,
    /// Pages with an even number have headers and footers of their own.
    pub even_pages_differ: bool,
    /// On even pages the left and the right margin change places.
    pub mirrored_margins: bool,
    /// Between two paragraphs stands the larger of the room below the one and the room above the other. Without this there is both.
    pub shared_room: bool,
    /// What belongs to one format.
    pub own: Vec<Own>,
}

/// What a document says of itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    /// Title.
    pub title: Option<String>,
    /// Subject.
    pub subject: Option<String>,
    /// Author.
    pub author: Option<String>,
    /// Keywords.
    pub keywords: Option<String>,
    /// Remarks.
    pub comment: Option<String>,
}

/// Something that only one format has. That format's writer puts it back if it still fits what it hangs on; the others
/// leave it out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    /// The format's short name: "macwrite".
    pub format: &'static str,
    /// What it is, in that format's own terms.
    pub key: &'static str,
    /// The thing itself.
    pub data: Arc<[u8]>,
}

/// A stretch of the text with the same pages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Section {
    /// How it starts.
    pub start: SectionStart,
    /// The paper and its margins.
    pub page: Page,
    /// Its columns.
    pub columns: Columns,
    /// Where the text stands on a page that is not full.
    pub align: VerticalAlign,
    /// The number of its first page; it goes on from the section before if not said.
    pub first_page: Option<u32>,
    /// What the numbers of its pages look like.
    pub page_numbers: NumberKind,
    /// Its first page has a header and a footer of its own.
    pub first_page_differs: bool,
    /// Its headers.
    pub headers: Bands,
    /// Its footers.
    pub footers: Bands,
    /// Its text.
    pub blocks: Vec<Block>,
    /// What belongs to one format.
    pub own: Vec<Own>,
}

/// How a section starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SectionStart {
    /// On a new page.
    #[default]
    Page,
    /// Below the one before.
    Continuous,
    /// In a new column.
    Column,
    /// On a page with an even number.
    EvenPage,
    /// On a page with an odd number.
    OddPage,
}

/// Paper and margins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Page {
    /// How wide the paper is.
    pub width: Length,
    /// How high it is.
    pub height: Length,
    /// The margins around the text.
    pub margins: Sides<Length>,
    /// Extra margin where the pages are bound.
    pub gutter: Length,
    /// From the paper's top to the header.
    pub header: Length,
    /// From the paper's bottom to the footer.
    pub footer: Length,
}

impl Default for Page {
    /// Letter with an inch around the text.
    fn default() -> Page {
        let inch = Length::points(72);
        Page {
            width: Length::points(612),
            height: Length::points(792),
            margins: Sides { top: inch, right: inch, bottom: inch, left: inch },
            gutter: Length::ZERO,
            header: Length::points(36),
            footer: Length::points(36),
        }
    }
}

/// One thing for each side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sides<T> {
    /// Above.
    pub top: T,
    /// At the right.
    pub right: T,
    /// Below.
    pub bottom: T,
    /// At the left.
    pub left: T,
}

impl<T> Sides<T> {
    /// The same of what each side has.
    pub fn map<U>(self, mut of: impl FnMut(T) -> U) -> Sides<U> {
        Sides { top: of(self.top), right: of(self.right), bottom: of(self.bottom), left: of(self.left) }
    }
}

impl Sides<Length> {
    /// As much at the right as at the left, and nothing above and below.
    pub const fn beside(length: Length) -> Sides<Length> {
        Sides { top: Length::ZERO, right: length, bottom: Length::ZERO, left: length }
    }
}

/// Columns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Columns {
    /// How many, one or more.
    pub count: u16,
    /// The room between two.
    pub gap: Length,
    /// A line between them.
    pub line: bool,
    /// Each of them, if they are not all as wide: then there are `count`. A program that does not know these takes the others.
    pub uneven: Vec<Column>,
}

/// A column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Column {
    /// How wide it is.
    pub width: Length,
    /// The room between it and the next one; none after the last.
    pub gap: Length,
}

impl Default for Columns {
    fn default() -> Columns {
        Columns { count: 1, gap: Length::points(36), line: false, uneven: Vec::new() }
    }
}

/// The headers or the footers of a section. One that is not there is that of the section before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bands {
    /// On all pages that have none of their own.
    pub other: Option<Vec<Block>>,
    /// On the first page, if [`Section::first_page_differs`].
    pub first: Option<Vec<Block>>,
    /// On even pages, if [`Document::even_pages_differ`].
    pub even: Option<Vec<Block>>,
}

/// A part of the text from edge to edge.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::large_enum_variant, reason = "nearly all blocks are paragraphs")]
pub enum Block {
    /// A paragraph.
    Paragraph(Paragraph),
    /// A table.
    Table(Table),
}

/// A paragraph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    /// Its style.
    pub style: Option<StyleId>,
    /// What it says beyond that.
    pub props: ParaProps,
    /// The number or the sign before it, if it is an item of a list.
    pub label: Option<Label>,
    /// What is in it.
    pub inlines: Vec<Inline>,
    /// What the mark at its end says beyond the style: an empty line is as high as that.
    pub mark: CharProps,
    /// What belongs to one format.
    pub own: Vec<Own>,
}

impl Paragraph {
    /// Whether nothing is in it, and nothing stands before it.
    pub fn is_empty(&self) -> bool {
        self.inlines.is_empty() && self.typed_label().is_empty()
    }

    /// What stands before it as an item of a list, for a format that has it as text.
    pub fn typed_label(&self) -> &[Inline] {
        self.label.as_ref().map_or(&[], |label| &label.inlines)
    }
}

/// Something in a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inline {
    /// Its character style.
    pub style: Option<StyleId>,
    /// What it says beyond that and the paragraph's style.
    pub props: CharProps,
    /// What it is.
    pub kind: InlineKind,
    /// What belongs to one format.
    pub own: Vec<Own>,
}

impl Inline {
    /// Something that says nothing of how it looks.
    pub fn new(kind: InlineKind) -> Inline {
        Inline { style: None, props: CharProps::default(), kind, own: Vec::new() }
    }

    /// Text that says nothing of how it looks.
    pub fn text(text: impl Into<String>) -> Inline {
        Inline::new(InlineKind::Text(text.into()))
    }
}

/// What is in a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InlineKind {
    /// Letters: Unicode, without control characters. A code that only its font can show is at U+F000 and up.
    Text(String),
    /// To the next tab stop.
    Tab,
    /// A new line in the same paragraph.
    LineBreak,
    /// What follows is on a new page or in a new column.
    Break(Break),
    /// A footnote or endnote hangs here, and its number stands here.
    Note(NoteId),
    /// In a note: its own number.
    NoteNumber,
    /// A picture that stands in the line like a letter.
    Picture(PlacedPicture),
    /// Something that a program works out.
    Field(Field),
    /// A place with a name starts or ends here, for links and references. It shows nothing.
    Bookmark(Bookmark),
}

/// An end of a place with a name. What is between two of the same name is the place, also if it goes over paragraphs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Bookmark {
    /// The place with this name starts.
    Start(Arc<str>),
    /// It ends.
    End(Arc<str>),
}

/// Where text goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Break {
    /// On a new page.
    Page,
    /// In a new column.
    Column,
}

/// Something that a program works out, such as a page number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// What it shows.
    pub kind: FieldKind,
    /// What it showed last, if the file says so. Of a link it is the text to click on.
    pub result: Vec<Inline>,
}

/// What a field shows.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldKind {
    /// The number of the page.
    PageNumber,
    /// How many pages there are.
    PageCount,
    /// The number of the section.
    SectionNumber,
    /// Today's date, as the program writes it.
    Date,
    /// The time now, as the program writes it.
    Time,
    /// A link to this address.
    Link(String),
    /// Another field of Word's, by its instruction.
    Word(String),
}

/// The number of a note: its place in [`Document::notes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NoteId(pub u32);

/// A footnote or an endnote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// Which of the two.
    pub kind: NoteKind,
    /// What stands in the text for it, if that is not its number. It is not counted then.
    pub mark: Option<Arc<str>>,
    /// Its text.
    pub blocks: Vec<Block>,
}

/// Where a note stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NoteKind {
    /// At the bottom of the page.
    #[default]
    Footnote,
    /// At the end.
    Endnote,
}

/// How notes are numbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NoteNumbers {
    /// What the numbers look like.
    pub kind: NumberKind,
    /// The first.
    pub start: u32,
    /// Where they begin again.
    pub again: NumbersAgain,
}

impl Default for NoteNumbers {
    fn default() -> NoteNumbers {
        NoteNumbers { kind: NumberKind::Decimal, start: 1, again: NumbersAgain::Never }
    }
}

/// Where numbers of notes begin again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NumbersAgain {
    /// Nowhere.
    #[default]
    Never,
    /// In each section.
    Section,
    /// On each page.
    Page,
}

/// The number of a picture: its place in [`Document::pictures`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PictureId(pub u32);

/// A picture's file, as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// What kind of file.
    pub kind: PictureKind,
    /// Its bytes.
    pub data: Arc<[u8]>,
}

/// Kinds of pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PictureKind {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// QuickDraw's PICT, without the 512 bytes that a file has before it.
    Pict,
    /// A Windows metafile, without the header that a file may have before it.
    Wmf,
    /// An enhanced metafile.
    Emf,
    /// A bitmap of Windows, without the header that a file has before it.
    Dib,
    /// WordPerfect's graphics.
    Wpg,
    /// A metafile of GEM.
    Gem,
    /// A bitmap of GEM.
    GemImage,
    /// A picture of the Amiga: a form `ILBM` of IFF.
    Ilbm,
    /// GIF.
    Gif,
    /// TIFF.
    Tiff,
    /// SVG.
    Svg,
}

/// A picture where it stands.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlacedPicture {
    /// Which.
    pub picture: PictureId,
    /// How wide it is there; none if the file does not say.
    pub width: Option<Length>,
    /// How high.
    pub height: Option<Length>,
    /// What is cut off at each side, in the size it has there; negative for room around it.
    pub crop: Sides<Length>,
    /// What it shows, in words, for who cannot see it.
    pub description: Option<Arc<str>>,
}

/// A table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// Its rows, from the top.
    pub rows: Vec<Row>,
}

/// A row of a table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// Its cells, from the left.
    pub cells: Vec<Cell>,
    /// Where it stands: only left, in the middle or right.
    pub alignment: Alignment,
    /// Its left edge, from that of the text.
    pub left: Length,
    /// How high it is.
    pub height: RowHeight,
    /// The room between the edges of its cells and their text.
    pub padding: Sides<Length>,
    /// It is shown again on each page that the table goes on.
    pub heading: bool,
    /// All of it on one page.
    pub keep_together: bool,
}

/// How high a row is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RowHeight {
    /// As high as its text.
    #[default]
    Auto,
    /// The same, but not less than this.
    AtLeast(Length),
    /// Exactly this.
    Exactly(Length),
}

/// A cell of a table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// How wide it is, from edge to edge.
    pub width: Length,
    /// Whether it is one with cells below or above it.
    pub join: CellJoin,
    /// The lines around it.
    pub borders: Sides<Option<Border>>,
    /// The colour behind its text.
    pub fill: Color,
    /// Where its text stands.
    pub align: VerticalAlign,
    /// What is in it.
    pub blocks: Vec<Block>,
}

/// Cells above each other that are one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CellJoin {
    /// A cell by itself.
    #[default]
    None,
    /// The first of those that are one.
    First,
    /// One with the cell above it. Text that it has comes after that of the cell above.
    WithAbove,
}

/// Where text stands in a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VerticalAlign {
    /// At the top.
    #[default]
    Top,
    /// In the middle.
    Middle,
    /// At the bottom.
    Bottom,
}

/// A line around something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Border {
    /// What it looks like.
    pub kind: BorderKind,
    /// How thick it is.
    pub width: Length,
    /// Its colour.
    pub color: Color,
}

impl PlacedPicture {
    /// All of a picture, of a size that the document does not say.
    pub fn new(picture: PictureId) -> PlacedPicture {
        PlacedPicture { picture, width: None, height: None, crop: Sides::default(), description: None }
    }
}

/// The lines around a paragraph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Borders {
    /// Those around it. Paragraphs below each other with the same ones are in them together.
    pub sides: Sides<Option<Border>>,
    /// The one between two of those.
    pub between: Option<Border>,
    /// The room between the lines and the text.
    pub room: Sides<Length>,
}

/// What a line looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BorderKind {
    /// One line.
    #[default]
    Single,
    /// Two lines.
    Double,
    /// Dots.
    Dotted,
    /// Dashes.
    Dashed,
}
