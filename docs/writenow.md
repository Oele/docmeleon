# WriteNow 1 to 4

What this library makes of the documents of WriteNow, T/Maker's word processor for the Macintosh of 1985 to 1996, and where it had to choose. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

The document is in the data fork; on a Macintosh its type is `nX^2`, or `nX^d` in version 2.2 and older, and its creator `nX^n`. There are two kinds:

- **WriteNow 3 and 4** begin with a signature, so `version` is sure of them. A file is a row of blocks, and lists of blocks that lead to them.
- **WriteNow 2.2 and older** begin with eight zeros, and then two copies of a head with places in the file. `version` looks whether those lead to lists of texts, so its yes is a
  "maybe".

`File::parse` keeps every byte, and `to_bytes` gives the same file. `File::parts` takes it apart, both kinds into the same parts: the texts of the document, the headers and footers, the
footnotes, fonts, colours, styles, pictures, the page and the print record. A text is a row of letters, looks, rulers and marks. `File::from_parts` makes a file of either kind, as one
that WriteNow 4 saved once and closed.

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

## What WriteNow does not know

WriteThen, a word processor that has WriteNow's format for its own, leaves two things in a file that WriteNow has no place for: which characters the `?`s are, and the space between paragraphs. They are
in blocks of kind 0x5754 ("WT") that nothing in the file points at. WriteNow does not mind them and leaves them there, so they are read and written here too, in version 1 of both.

Such a record says of which block of the file it is by the place, the length and a checksum. If WriteNow has changed the text since, the record is of the text that was there before. Its paragraphs are
then looked up in the new text: a character comes back where the same paragraph still asks for it, and a space where the paragraph is still there, or where its neighbours say which one it was.

A table's space, which WriteThen has as well, has no place in the document. That is told.

## What is written

WriteNow 4, or WriteNow 2.2 (below). What WriteNow 4 has no place for is told as a loss, but its words stay:

- fields other than the page number, the date and the time are what they showed last;
- an endnote is a footnote;
- a table in a cell is lines with tabs where its cells begin;
- hidden text is shown;
- a paragraph with a new line, a page break or a column break in it is parted there;
- the text of cells that are joined comes together in the first of them.

Left out are capitals, backgrounds, languages, and pictures that are not QuickDraw's. Superscript and subscript become raised and lowered text. Text can be one point wider or
tighter. One and a half lines become so many points. A character that Mac OS Roman has not is a `?` in WriteNow, and WriteNow shows no space between paragraphs. Both are told, though they are
in the file as above and come back when it is read here. The euro has the place of the sign for any currency, which the fonts of its time show.
Lengths are rounded to points, which is not counted as a loss.

Where WriteNow fails or loses text, the writer keeps away from it:

- Text that is kept on one page and is higher than that is printed beyond the paper, or stops WriteNow. It is not kept.
- WriteNow has a table on one page, with the paragraph after it, and lines below the page's end are gone. A table that is higher becomes several, one below the other. The first of them is
  as high as there is room for on the page, by the writer's estimate, so that a heading above it does not stand alone.
- A row ends where the text of its cells does, and WriteNow does not make it higher when it opens the file. So rows are written with some room to spare.

WriteNow's header starts at the top of the paper and its footer at the top of its room. Empty lines bring them where the document has them.

A header holds for the whole page that its mark is on. If a first page has a header of its own, the mark for the others comes where the second page surely has begun by the writer's estimate, some
paragraphs too late rather than one too early. If the text ends before that, the header of the other pages is left out, and that is told.

The room for header and footer is in the file twice, and WriteNow takes the second pair when it lays out the text anew. The print record has six bytes of the LaserWriter's driver without which WriteNow does
not print before Page Setup was chosen. Both were left at zero until WriteNow itself was tried.

If the page is still as it was read, WriteNow's own page and print record are written back.

## What is written for WriteNow 2.2

The same, with less. All of it is told, but for the last three:

- Styles are gone: text has the look that they gave it. So are colours and lines through text, and every line below text is a single one.
- A table is lines with tabs where its cells begin.
- A new column is a new page.
- A picture of which a part is cut off is whole.
- A font is a number, so one that Apple gave none is Geneva, or the one that it was made after (Arial is Helvetica).
- A paragraph has two bytes for its length. One of more than about 51,000 letters is parted, and a picture of more than 64 KB is left out, since it stands in a paragraph. A header or a note that is longer, or
  a file of more than 16 MB, is an error.
- A header is as high as its text there, and so is the room for it. An empty line below its text fills that room, so that the text of the page starts where it should.
- WriteNow 4 forgets how the first paragraph of a file's first header looks, so where there is room above the header that paragraph is an empty one of WriteNow's own height. Without that room the first line of the header
  is in the middle and 16 points high there.
- The text is cut into blocks of some 500 letters, as WriteNow 4 cuts a long one, which is not to be seen.

What WriteThen leaves for characters and spaces is there as well.

## On what this rests

On 2026-12-27:

- 71,000 random documents written, read, and written and read again: what the file has a place for stays the same, with every character and the space between paragraphs in the last 24,000. 7,000 damaged files read without harm. By themselves the tests take fewer;
  `DOCMELEON_SEEDS` and `DOCMELEON_FROM` set how many.
- 76 documents of versions 1 to 4 that others made, and 3,725 of WriteThen's experiments with WriteNow 4, most of them saved by it. Files made of their parts have the same parts.
- WriteThen's reader makes the same of 71 of the 76, and of 3,704 of the 3,725. The others have 80 dots to an inch, empty headers or several at one place, signs that WriteThen keeps in a way of its own, a
  footnote's number outside the footnote, or a table on a ruler that spreads lines from margin to margin.
- Written and read again, 3,689 of the 3,725 and 53 of the 76 are the same documents. The others have what is named above: label sheets with kept text higher than a page (22 of the 76), tables higher than a
  page, 80 dots to an inch, styles that are based on each other in a ring.
- 111 documents of WriteThen with characters or spaces that WriteNow does not know, most of them changed in WriteNow afterwards: the same in all to WriteThen and here, also written and read again.
- 1,926 of 2,000 random documents are the same to WriteThen, which was measured against WriteNow 4 itself. The others differ in which paragraph after a table is kept with it and in how a table starts a column.
- 399 RTF documents and 247 of MacWrite saved as WriteNow: WriteThen opens all of them, and all words are there.

And of files for WriteNow 2.2:

- 24,000 random documents written, read, and written and read again, and 2,000 that are the same to WriteThen.
- The 3,725 and the 76 documents above, written so: WriteThen's reader and ours make the same of all of them.
- Of the 54 that were of version 2.2 or older themselves, a file made of their parts has the same parts, and 28 are the same document when read, written and read again. The others are the 22 label sheets, which
  lose that text higher than a page is kept on one, and four with 80 dots to an inch, whose page is given in points.
- The 76 written so by WriteThen: read the same here and there.
- 399 RTF documents and 247 of MacWrite: all words are there.

In WriteNow 4.0.2 itself, on an emulated Macintosh, WriteThen's agent tried 21 documents that this library wrote, with all that is named above. WriteNow opened and saved all of them without a message.
What it saved has the same content when it is read here: text, looks, styles, notes, tables, pictures and headers. A WriteNow document keeps the characters and the spaces of its own records as described.
Three faults were seen, and a fourth here in what WriteNow had saved: a paragraph that is in a document more than once did not get its characters back. All are mended.

In a second round WriteNow opened all 21 again, and the same 21 written for version 2.2, without a message and with all their text. The three faults were gone on the screen, in Print Preview, on paper and after Save.
What was left there:

- A heading stood alone above a long table, and in version 2.2 the first header stood 20 points too high.
- Some rows are up to two lines higher than their text needs, and text after a leader stands 1 to 3 points further right than without one.
- What WriteNow 4 makes of a file of version 2.2 has no characters or spaces of WriteThen's records any more, and no height for header and footer but that of their text.
- In lines that stand for a table's rows, a cell with more text than fits before the next tab runs on, and the cells after it follow behind it.

In a third round the five that this concerned of version 4 were right, and so were three of the six of version 2.2. In the other three the headers after the first one stood 11 points too high or 19 too
low: what puts the first one right was in all of them. It is in the first one alone now, as in copies in which WriteNow showed every header in its place.

Not tested: WriteNow 2.2 itself; Zapf Dingbats, which that Macintosh did not have; other printers than a LaserWriter.
