# .doc

What this library makes of the documents of Word 97 to 2003, which later versions of Word and other programs save too, and where it had to choose. Those of Word 6 and 95 have another format inside, which is in
[word6.md](word6.md); the document that comes of them is as told here. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is an OLE file: a small file system in one file, with streams in the place of files. `docmeleon_packing::ole` reads and writes these. Of a .doc four streams count: `WordDocument` with the text and pages of properties,
`0Table` or `1Table` with the tables that say where everything is, `Data` with the pictures, and the summary with the title and the author. `is_doc` goes by the stream `WordDocument`.

`File::parse` keeps the bytes, and `to_bytes` gives the same file. `File::stream` gives a stream by its name, `File::records` the tables taken apart, and `File::from_streams` makes a file of streams.

A file with a password gives `Error::Protected`. One of Word 2 or older gives `Error::UnsupportedVersion`.

## What is read

| In the file | In the document |
|---|---|
| The text, also of a file that was saved fast, with the changes behind the old text | The text in the right order |
| Styles for paragraphs and characters | The same, each with what it says itself. Word's own styles have their English names, in whatever language the file was made |
| Properties that a paragraph style and a character style both switch on | Off, as in Word |
| A property in the form of Word 97 and in that of a later one | The one that comes last |
| Superscript and subscript that is raised or lowered as well | Superscript or subscript. That is told |
| A font whose letters are signs | The codes, at U+F000 and up, with the font |
| What the file says of a font: with serifs, without, as on a typewriter, like handwriting, for titles; whether all letters are as wide; a font to take in its place | With the document, if its name does not say as much |
| Lists | Lists, and at each item its number as Word shows it. Where a list goes on in another one, or an item starts anew, the item says its number |
| Tables, with their style | Tables, also in each other. What the table style says of the first row, of bands and of corners is said by the cells and their text |
| Fields | Fields, with the result that the file has; links too. Which field it is goes by its number, as French files have French words |
| Footnotes and endnotes, with their marks | The same. How they are counted holds for the whole document |
| Headers and footers of sections | The same. A section without one goes on with that of the section before |
| Pictures in the text and beside it | Pictures in the text, in the size and with the parts cut off that the file says. That it stood beside the text is told |
| Text boxes | Paragraphs after the one that they are in. That is told |
| Changes that were tracked | As if they were accepted. That is told. A paragraph whose mark was taken out goes on in the next one |
| Formulas and other objects, also those in a file of their own | Their pictures, if the file has these with the pictures. That is told |
| Boxes to check in a form | ☐ or ☒ |
| The switches for how older versions of Word, and WordPerfect, lay out a page | With the document, for .doc and .docx only. Those that came with Word 2007 ask for what Word 2003 did, so an older file has them too |
| Room above and below a paragraph that is up to Word | The length that Word gives it, as [docx.md](docx.md) tells. That is told |
| A large letter at the start of a paragraph | The letter in the text. That is told |
| A paragraph in a frame that is as wide as its text, in the middle of the page or at the right: mostly the number of a page | A paragraph in the middle or at the right. That is told |

Left out, and told: comments, drawings, objects without a picture of their own, other frames, lines around text and text that is wider or that moves, text that runs up or down in a table, lines around pages, line numbers, the grid that the lines of
Chinese and Japanese pages stand on, and the text in the instruction of a field without an end.

Left out without a word: marks of spelling and of editing sessions, that text is in no language, what is only for the screen, macros, which letters a font has, and the
width that a table would like to have.

Tables stand out at the left by the room in their cells, as they do in Word. `Row::left` says where the side of the table is.

## What is written

A file as Word 2000 has it, which Word 97 reads too. Where a later version has a better way to say something, such as a colour or the width of a cell, the file says it in both ways. The text is in one piece and in UTF-16. What the document
says stays where it says it: a style says what the style says, and text says only what differs. What has no place, or has it in another way:

- **Text without a style.** In Word all text has one. If the document has a style by the name of Normal and text without a style, that text gets a style *NoStyle*, which this reader takes out again. If it has no Normal, that is what
  Normal is, and NoStyle is its second name.
- **The defaults of the document.** A file has none, so styles that rest on no other say them.
- **The order of styles.** Normal and the headings come first, as they have fixed places.
- **The level of a heading** in Word's own styles Heading 1 to 9 is fixed.
- **Names of styles.** Of two with the same name the second gets a number. Capitals make no difference in the names that Word has itself, and a comma has no place in a name.
- **Letters in a font of signs,** such as Symbol. Word shows signs for them, so they are written in the font of the document, and that is told.
- **An item that shows something else than Word would count to** is text with a typed number. So are numbers in words that are not English.
- **A list** has one level or nine.
- **Text in a cell that goes on from the one above it.** Word does not show it, so it goes to the first of these cells. Cells are joined only if they are as wide as each other. A row has at most 63 cells.
- **A note in a header or in another note** becomes text below the paragraph, with its mark or a `*`.
- **A text ends with a paragraph,** also after a table.
- **Pictures** are PNG, JPEG, TIFF, BMP, EMF, WMF or PICT. GIF, SVG, WPG and pictures of GEM have no place, and are left out. Sizes are whole twentieths of a point. One without a size gets that of its file, or an inch if this library cannot find it there, which is told.
- **A field of a form** is written as the text that it shows, and an object as its picture.
- **Lengths** are at most 22 inches, and lines at most 31 points from the text.
- **Leaders** of tabs are those of Word. One of `=` becomes one of `-`.
- **Endnotes** cannot be counted anew on each page.
- **Names of places** end and start in an order of the file's own where some do so at the same character.

Two tables with nothing between them look like one in Word. That is told.

## What surprises

Files differ from the description, or say more than one would think:

- Word 97 leaves all the room between two paragraphs that they both ask for. Later versions leave the larger of the two, and have a switch for the old way. A file whose settings are too short to have it is laid out in the old way.
- Most files have a property twice, in the old form and in the new one. The old forms for left and right mean the paper, the new ones where lines start and end.
- Places in the pages of properties are bytes in the stream, not characters; text that was saved fast has them in another order than the text.
- The settings have two bytes for how endnotes are counted, and older bits for the same thing which are to be left alone.
- That a row stays on one page is said twice too. Later versions of Word write the old one for rows with joined cells, and do not look at it.
- Styles for headings do name their level, though the description says that this is not looked at.
- After "1.a" the next item of the first level is 2, also if no item was 1. By the way of counting that is described only items of its own level count, and it would be 1. Two files by Word have the numbers in their text too, one after
  each label and one in its table of contents, and there it is so. LibreOffice does the same.
- There are files with sections that have nothing in them.
- A paragraph can be an item of list 0. That takes away the list that its style has.
- Word 97 says in two places what is cut off from a picture. If it says it in the older one, the scale is of what is left; else it is of the whole picture.
- In a file that was saved fast, a piece can give its paragraphs another style. What these said themselves goes with the old one.
- LibreOffice takes the tab stop behind the number of a list item only if it is of a kind of its own and said with a code of its own, as Word does; and the colour of a line of a cell only in the newest of three ways.

## On what this rests

On the published descriptions, and on 285 files (without doubles) from seven public repositories, on 2026-12-28. Of these 256 are read, 148 of them without a loss. The other 29 are of Word 6 or 95, which [word6.md](word6.md) counts, or older (17), have a password (5), or
are of another format or broken beyond reading (7).

- **Written and read again:** 236 of the 256 give the same document. For 18 of the others the writer tells what changes: fields of forms, two styles of one name, the start of a list. In one file only the order of names of places at one character
  differs, and one gets an empty paragraph in a header. Of 970 .docx files that were written as .doc and read again 895 are the same; the rest are mostly told losses.
- **LibreOffice 26.2** opens all 256 files that were written. It was asked to save them and the originals as .docx: 130 of the 254 pairs are exactly the same, and 109 of the 148 without a loss. As pages, 156 of 245 pairs have each word in
  the same place, and 136 of the 146 of these without a loss. What differs was looked at by kind, not file by file: text boxes and frames, wanted widths of tables, and numbers of lists that start anew.
- **Random documents,** 20,000 of them, are the same after writing and reading, and 20,000 damaged files do no harm.


Not tested: Word itself.
