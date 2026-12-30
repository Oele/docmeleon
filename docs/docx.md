# .docx

What this library makes of the documents of Word 2007 and later, and of other programs that save such files, and where it had to choose. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is a ZIP package with parts, most of them XML. `is_docx` goes by what is in the package: the main part has to be a document of Word's, by its relation or its type. A template (.dotx) and a file with macros
(.docm) are the same to it, and the macros stay behind.

`File::parse` keeps the bytes, and `to_bytes` gives the same file. `File::part` gives a part by its name, and `File::from_parts` makes a file of parts. A package that ends too soon gives the parts that are there. Both forms of
the standard are read, the strict one and the transitional one that Word saves. A file with a password gives `Error::Protected`.

The same parts one after the other in one XML file (`pkg:package`), which Word saves as "Word XML document", are read too: `File::form` says so. The [XML of Word 2003](wordml.md) is another format.

## What is read

| In the file | In the document |
|---|---|
| The defaults and the styles for paragraphs and characters | The same, each with what it says itself. The name is the one that Word shows |
| Properties that a paragraph style and a character style both switch on | Off, as in Word |
| Fonts of the theme | Their names |
| Superscript and subscript that is raised or lowered as well | Superscript or subscript. That is told |
| A font whose letters are signs | The codes, at U+F000 and up, with the font |
| What the file says of a font: with serifs, without, as on a typewriter, like handwriting, for titles; whether all letters are as wide; a font to take in its place | With the document, if its name does not say as much |
| Lists | Lists, and at each item its number as Word shows it. Where a list goes on in another one, or an item starts anew, the item says its number |
| Tables, with their style | Tables, also in each other. What the table style says of the first row, of bands and of corners is said by the cells and their text. A cell that is wider stays so; cells that are one down the page are joined |
| Fields | Fields, with the result that the file has; links too |
| Footnotes and endnotes, with their marks | The same. How they are counted holds for the whole document |
| Headers and footers of sections | The same. A section without one goes on with that of the section before |
| Pictures in the text and beside it | Pictures in the text, in the size and with the parts cut off that the file says |
| Text boxes | Paragraphs after the one that they are in. That is told |
| Changes that were tracked | As if they were accepted. That is told |
| Formulas | Text on one line: `(a+b)/2`. That is told |
| How an older version of Word lays out a page: its "compatibility mode" and the settings beside it | With the document, for .doc and .docx only |
| Room above and below a paragraph that is up to Word (`w:beforeAutospacing`) | The length that Word gives it, see below. That is told |
| A paragraph in a frame that is as wide as its text, in the middle of the page or at the right: mostly the number of a page | A paragraph in the middle or at the right. That is told |
| Content controls, smart tags | What is in them |

Left out, and told: comments, charts and other drawings, documents within the document, other frames, text that runs up or down, lines around pages, line numbers, the grid that the lines of Chinese and Japanese pages stand on, titles of tables.

Left out without a word: marks of spelling and of editing sessions, what is only for the screen, ligatures, and which letters a font has.

**Automatic room** is what a browser would leave, says the standard. In LibreOffice that is 14 points above and below; none above the first paragraph of a text, a cell or a note, none below the last one of a cell or a note, and none between
two items of the same list. In a file with the switch `doNotUseHTMLParagraphAutoSpacing` it is 5 points above and 10 below by the standard, and only items of a list have nothing between them; there LibreOffice takes the numbers that stand
beside it in the file, which mostly are 5 and 5. The reader does as the standard says. RTF and .doc have the same, by the same code.

Where a file has a thing in two forms, one for newer programs, the reader takes the one that it knows all of.

## What is written

The transitional form, as Word 2013 and later save it. A document that came from a file of an older version stays one for that version, since Word sets some things otherwise there: the sides of tables stand out by the room in
their cells, and the space above a paragraph counts at the top of a page or not. Any other needs no "compatibility mode", but the switch
`doNotUseHTMLParagraphAutoSpacing` where a document has all the room between two paragraphs that they both ask for: today's Word leaves the larger of the two. What the document says stays where it says it: a style says what the style says, and text says only what differs. What
has no place, or has it in another way:

- **Text without a style.** In Word all text has one. If the document has a style by the name of Normal, text without a style gets an empty one, *Without Style*, which this reader takes out again. If it has none, the empty one is Normal.
- **Names of styles.** Of two with the same name the second gets a number. Capitals make no difference in the names that Word has itself.
- **Letters in a font of signs,** such as Symbol. Word shows signs for them, so they are written in the font of the document, and that is told.
- **An item that shows something else than Word would count to** is text with a typed number.
- **Text in a cell that goes on from the one above it.** Word does not show it, so it goes to the first of these cells. Cells are joined only if they are as wide as each other.
- **A note in a header or in another note** becomes text below the paragraph, with its mark or a `*`.
- **A text ends with a paragraph,** also after a table.
- **Lines** are at most 12 points wide, and lengths at most 22 inches.
- **Limits of Word.** Microsoft says of the next ones that Word takes a file that goes over them for damaged, or allows no more. A row has at most 63 cells, and what stands in the others goes to the last one; text has 45 columns and a
  document 4079 styles; the name of a font has 31 letters and that of a style 253. An item of a list whose label is longer than 31 is text with a typed number. All of it is told. A second name of a font that is too long is left out.
- **Sizes of letters** go from 1 point to 1638, in half points. It is told if that makes a difference of more than a twentieth of a point, as it is in .doc and RTF.
- **Two tab stops in one place** are one in Word. The first of the document stays, and the other is told. Of a file that says two, the last holds, as it does for LibreOffice.
- **Leaders** of tabs are those of Word. One of `=` becomes one of `-`.
- **Endnotes** cannot be counted anew on each page.
- **A picture without a size** gets that of its file, or an inch if this library cannot find it there.

Two tables with nothing between them look like one in Word. That is told.

## On what this rests

On 2026-12-27 and 28:

- 20,000 random documents written and read back, and all the same but for what stands above; and the same once more after that. Damaged files are read without harm. By themselves the tests take fewer; `DOCMELEON_SEEDS` and
  `DOCMELEON_FROM` set how many.
- 10,442 files of others. 72 are none of ours: they have a password, are no .docx, or have no text in them on purpose. Of the other 10,370, 8,779 are read without a loss. The text of all was
  compared with the text in the file: only what Word does not show either is missing.
- All 10,370 written and read again: 10,300 are the same, and what differs in the others stands above.
- 200,440 damaged copies of 5,024 files of others, of all formats: 156,851 could be read, written in their own format, as RTF and as .docx, and read again. None did harm.
- 400 random documents and 660 of those files fit the schemas of the standard, part by part. So do 4,286 files of all formats that this library reads, written as .docx, and a script finds nothing in them that goes over Word's limits.
- 643 files, nearly all of them read without a loss, and what this library makes of them, laid out by LibreOffice with one font for all letters: in 553 every word stands in the same place. In about half of the others the file says nothing of
  styles, and LibreOffice takes 11 points where this library takes 10. In the rest LibreOffice goes its own way (tables that do not say where they stand, `w:firstLineChars` of 0, page numbers in a simple field, numbers that go on from
  another list), a paragraph stands after a last table, or the page has the grid of a Chinese page, which is told as a loss.
- With the fonts of a computer that does not have Calibri it is so in 299 of them. LibreOffice takes a font with serifs for Calibri if the text has it from the file's theme, and one without if the text names it, as it does in what this library writes.
- 648 files to the other formats of this library: the same words, but for what those formats have no place for.

Not tested: Word itself.
