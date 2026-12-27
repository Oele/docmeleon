# WriteNow 1 to 4

What this library makes of the documents of WriteNow, T/Maker's word processor for the Macintosh of 1985 to 1996, and where it had to choose. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

The document is in the data fork; on a Macintosh its type is `nX^2`, or `nX^d` in version 2.2 and older, and its creator `nX^n`. There are two kinds:

- **WriteNow 3 and 4** begin with a signature, so `version` is sure of them. A file is a row of blocks, and lists of blocks that lead to them.
- **WriteNow 2.2 and older** begin with eight zeros, and then two copies of a head with places in the file. `version` looks whether those lead to lists of texts, so its yes is a
  "maybe".

`File::parse` keeps every byte, and `to_bytes` gives the same file. `File::parts` takes it apart, both kinds into the same parts: the texts of the document, the headers and footers, the
footnotes, fonts, colours, styles, pictures, the page and the print record. A text is a row of letters, looks, rulers and marks. `File::from_parts` makes a file of WriteNow 4,
as one that was saved once and closed.

## What is read

| In the file | In the document |
|---|---|
| Styles, with what they are based on | The same. What a style only repeats of the one below it is not said again |
| Files without styles (2.2 and older) | The size and the font of most of the text, as the document's defaults |
| A ruler, in points from the edges of the paper or the column | The properties of the paragraphs after it. The margins of the page at the left and the right are those that most of the text has |
| Tabs that are filled with a letter | A leader of the tab stop that the tab goes to, worked out by about how wide letters are |
| The room for headers and footers, and the Page Wrap Factor | The margins at the top and the bottom |
| "Keep on Same Page" | Paragraphs that are kept together and with the next |
| A table's cells, each with its place in points | Rows, with cells that are joined over several rows. A place without a cell becomes one without anything |
| A mark for a new header or footer | A section starts there. In WriteNow it holds for the whole page that the mark is on; if the mark is not at a page's start, that is told |
| Headers for odd and for even pages | The same. Of several at one place for the same pages the last holds; that the others are gone is told |
| Binding margins | The gutter; margins change places if WriteNow does so |
| The print record, the page as WriteNow has it, and the key that gives a style | Kept as WriteNow's own |
| Text in Symbol and Zapf Dingbats, and codes 0x11 to 0x14 in Chicago | As with [MacWrite](macwrite.md) |
| Other control characters | Nothing. That is told |
| Grey lines below text | Black ones. That is told |

Documents of the ImageWriter's days can have 80 dots to an inch from left to right. Lengths are read as they were on paper.

## What is written

WriteNow 4. What it has no place for is told as a loss, but its words stay:

- fields other than the page number, the date and the time are what they showed last;
- an endnote is a footnote;
- a table in a cell is lines with tabs where its cells begin;
- hidden text is shown;
- a paragraph with a new line, a page break or a column break in it is parted there;
- the text of cells that are joined comes together in the first of them.

Left out are the room between paragraphs, capitals, backgrounds, languages, and pictures that are not QuickDraw's. Superscript and subscript become raised and lowered text. Text can be one point wider or
tighter. One and a half lines become so many points. A character that Mac OS Roman has not becomes one that reads the same (ő becomes o, a minus an en dash), or else `?`; both are told.
Lengths are rounded to points, which is not counted as a loss.

Where WriteNow fails or loses text, the writer keeps away from it:

- Text that is kept on one page and is higher than that is printed beyond the paper, or stops WriteNow. It is not kept.
- WriteNow has a table on one page, with the paragraph after it, and lines below the page's end are gone. A table that is higher becomes several, one below the other.
- A row ends where the text of its cells does, and WriteNow does not make it higher when it opens the file. So rows are written with some room to spare.

WriteNow's header starts at the top of the paper and its footer at the top of its room. Empty lines bring them where the document has them.

If the page is still as it was read, WriteNow's own page and print record are written back.

## On what this rests

On 2026-12-27:

- 47,000 random documents written, read, and written and read again: what WriteNow has a place for stays the same. 7,000 damaged files read without harm. By themselves the tests take fewer;
  `DOCMELEON_SEEDS` and `DOCMELEON_FROM` set how many.
- 76 documents of versions 1 to 4 that others made, and 3,725 of WriteThen's experiments with WriteNow 4, most of them saved by it. Files made of their parts have the same parts.
- WriteThen's reader makes the same of 71 of the 76, and of 3,703 of the 3,725. The others have 80 dots to an inch, empty headers or several at one place, signs that WriteThen keeps in a way of its own, a
  footnote's number outside the footnote, or a table on a ruler that spreads lines from margin to margin.
- Written and read again, 3,689 of the 3,725 and 53 of the 76 are the same documents. The others have what is named above: label sheets with kept text higher than a page (22 of the 76), tables higher than a
  page, 80 dots to an inch, styles that are based on each other in a ring.
- 1,922 of 2,000 random documents are the same to WriteThen, which was measured against WriteNow 4 itself. The others differ in which paragraph after a table is kept with it and in how a table starts a column.
- 399 RTF documents and 247 of MacWrite saved as WriteNow: WriteThen opens all of them, and all words are there.

Not tested: WriteNow itself, and whether it opens what is written here.
