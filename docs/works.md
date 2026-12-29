# Microsoft Works 1 to 4 for the Macintosh

Works was a word processor, a spreadsheet, a database and, from version 3 on, a drawing program in one. This library reads the documents of the word processor, and does not write them. It knows the files of the other three, and `open` says
of them that there is no text in them (`Error::NoText`). The files of Works for DOS and for Windows are other formats: [works-windows.md](works-windows.md).

There is no open description of these formats. What stands below was found by looking at 611 documents, and by changing one thing at a time in some of them and seeing what LibreOffice makes of that. Two parts
are of the Macintosh itself, and stand in Apple's books: the print record and the records of TextEdit. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## What is a file of Works

Numbers have their highest byte first.

| Version | Creator and type on a Macintosh | How it is known |
|---|---|---|
| 1 | `PSIP`, `AWWP` | 4 in the first four bytes |
| 2 | `PSI2`, `AWWP` | 8 in the first four bytes |
| 3 | `MSWK`, `AWWP` | 9 in the first four bytes |
| 4 | `MSWK`, `RLRB` | An OLE file with a stream `MN0` that starts with `CHNKINK ` |

In versions 1 to 3 the place of the window follows (top, left, bottom, right, two bytes each), and at 0x10 in two bytes which program made it: 1 the word processor, 2 the database, 3 the spreadsheet, 12 the drawing program. In version 4 the
stream `MN0` of the last three is as a file of version 3, with 11 at its start.

## Versions 1 to 3

A head of 32 bytes, and then records to the end of the file. A record has a byte for its kind, a byte that means nothing, two for heights, two for the length of its data, and the data.

| Kind | What |
|---|---|
| 0x80 | A ruler: how the paragraphs after it stand. It never stands inside one |
| 0x01 | A picture (versions 1 and 2) |
| 0x02 | The settings |
| 0x03 | What is drawn on the pages (versions 2 and 3). In version 3 its length has four bytes, and takes those of the heights. In a few files of version 2 the list comes after the record and not in it |
| Else | A line of text, as Works broke it. 0x20: the paragraph ends with it. 0x40: there are looks in it. 0x08 and 0x10 are not known, and change nothing in the text |

Of the two heights of a line the second is how many points high it is, or 0 if it never was laid out. The first has flags: 1 for the first line of a page, and 2 if the user started the page there. That this is so was seen from the pages: of 137
such ones 130 end before they are full.

In version 3 the byte at 0x18 says whether there are a header (1) and a footer (2). They stand before the records: the length in four bytes, the number of records in four, the place of a window, a flag, and records as those of the text.

### In a line

| Bytes | What |
|---|---|
| 01 | In version 1, a look: the font in two bytes, the size and the style |
| 02 | In versions 2 and 3, a look, with one byte more at its end |
| 05 | In version 2, a field of a form letter: the name of the database in a room of 32 bytes, a byte, that of the field in as many, and a byte |
| 06 | The same in version 3: 32 bytes and 64 |
| 09 | A tab |
| 10, 11 | The ends of what was selected. They mean nothing |
| 14, 16, 17 | In version 3, with two bytes after it: the mark of a footnote, the time, the date |
| 18, 19 | In version 3: the number of the page, the name of the file |

All else is text in Mac OS Roman. The style has a bit each for bold, italic, underlined, outlined, with a shadow, superscript and subscript. A look holds until the next one, also in the paragraphs after it.

What the last five mean was seen by putting them into a text and looking what LibreOffice makes of it. Only 17 and 18 are in the files at hand; none has a footnote, so it is not known where its text would be. 15 is something of the same kind.

### Rulers and settings

A ruler has the alignment as a letter (L, C, R, F), the spacing (1, 2, 3 for single, one and a half, double), and at 10 in two bytes each: where lines end, where they start, and where the first one starts, in points from the left margin. Then come the tab
stops: 14 bits for the place, and two for the kind (left, decimal, right, centred).

The settings start with the print record of 120 bytes, from which the size of the paper comes. Then the margins at the left, the top, the right and the bottom, in 120ths of an inch. In versions 1 and 2 the header follows at 130 and the footer at 230, each as one line
with its length first, and at 330 the look of text that says none. In these lines `&` and a letter is a code: L, C and R for what stands at the left, in the middle and at the right, P for the number of the page, B and I for bold and italic, and D, T and F
for the date, the time and the name of the file. The last three are in one file only, as `&L&F &C&D &T &RPage &P`. What stands after `&` otherwise is text.

### Pictures and drawings

A picture of version 1 or 2 (record 0x01) says beside which line it is, where lines and rulers are counted together, and where it stands from there. A QuickDraw picture follows.

What is drawn is a list, with the number of things first (at 0x14E in version 2, at 0x162 in versions 3 and 4). Each has a head of 39 bytes, or 57 from version 3 on, with its number, how it looks, and its place from the left margin and the
top of the text. In versions 1 to 3 places go down through all pages, as if they were one.

| Number | What | After the head |
|---|---|---|
| 0 to 3 | A line, a rectangle, one with round corners, an ellipse | Nothing |
| 4 | An arc | 12 bytes |
| 5 | A line with corners | Their number, and the corners |
| 7 | A picture | Its length, and a QuickDraw picture |
| 8 | A group | How many things of the list after it are in it |
| 9 | A box with text | The records that TextEdit keeps: where each style starts, the styles, heights, two that are not needed, and the text |
| 15 | A box with text of version 4 | Where its text ends in the stream for all of them |

## Version 4

The streams are `MN0` with the text, `MacWorks/QHdr` with the header, `MacWorks/QFtr` with the footer, and `MacWorks/QFrm` and a number with the texts of boxes. Each has a list of chunks at 0x18: their names of four letters, places and
lengths.

| Chunk | What |
|---|---|
| `TEXT` | The text in Mac OS Roman. 0D ends a paragraph |
| `FDPC`, `FDPP` | Pages of 512 bytes with the looks of characters and of paragraphs: their number, the place in the stream up to which each holds, and where in the page stands what it says |
| `FONT` | The names of the fonts, with their numbers on the Macintosh |
| `DOP ` | The settings |
| `PGD ` | Where the pages start |
| `TOKN` | What Works fills in itself, with its place. Kind 4 is the number of the page. No other is in the files |
| `RBDR` | What is drawn |

What a page says is a list of codes with their values, with its length in a byte first.

| Characters | | Paragraphs | |
|---|---|---|---|
| 03 | Something of `TOKN` stands here | 1B | Alignment: 0 left, 1 right, 2 centred, 3 justified |
| 04 to 08 | Bold, italic, underlined, outlined, with a shadow | 21 | It starts a page |
| 09, 0A | Letters close together, or far apart | 23 | Spacing: −1 single, −2 one and a half, −3 double |
| 0E | The font: its place in `FONT` | 24, 25 | Where the first line and the others start |
| 0F | The size | 26 | How far lines end from the right margin |
| 18, 19 | Superscript, subscript | 27 | The number of tab stops, and the stops as in the older versions |

The settings have their own codes: 41 and 42 the size of the paper, 43 to 46 the margins (top, left, bottom, right), 48 the size of text that says none, 4C the distance of tab stops where a ruler has none, and 62 flags, where 0x10 says that there is a header and 0x20 a footer.
51, 5F, 60, 61 and 67 are not known.

## What becomes of it in a document

- **A font** that version 1, 2 or 3 names has only a number. Those that Apple gave out have a name; the others become Geneva, and that is told.
- **Lines** are not kept: a paragraph is one again, and the program that shows it breaks its lines.
- **A page that the user started** in the middle of a paragraph is a break in the text.
- **Pictures** stand where the user put them in Works, with text beside or under them. Here a picture comes into the empty paragraph that it was beside, or else into one of its own after the paragraph, and that is told.
- **Boxes with text** become paragraphs after the one that they are beside, and that is told. Version 4 says the page and the place on it, and not how high lines are: there the paragraph is a guess from the size of the text.
- **Lines, rectangles** and the like are left out, and told. A picture that is not higher or wider than 4 points counts as a line: version 1 has nothing else to draw one with.
- **A field of a form letter** becomes one of Word's, `MERGEFIELD`, and shows its name. That of the database is told as lost.
- **The name of the file**, the mark of a footnote and what is not known are left out, and told.
- **Headers and footers:** how far they are from the edge of the paper is not in files of versions 1 to 3. In version 4 they stand five points from the text, and the older ones are put there too. That is a guess.
- **A page number** that a header asks to leave out on the first page was not found in any version.

## On what this rests

On 611 documents, without doubles, from discs of the 1980s and 1990s, on 2026-12-29: 46 of version 1, 288 of version 2, 220 of version 3 and 57 of version 4. All are read, 333 of them without a loss. What is lost, and told: pictures that stand beside
text (174 files), lines and other drawings (158), fonts that have only a number (89), fields of form letters (22), and texts of boxes (22). In four files, which are the same bulletin of several weeks, a line is damaged.
The records and lists of all of them end where the file does, and so do the chunks.

- **Lines:** versions 1 to 3 keep the lines as Works broke them. So it can be seen whether margins, indents and sizes are right: the documents as .docx, laid out by LibreOffice 26.2, have as many lines in the paragraphs as Works had, where
  LibreOffice has a font as wide as the old one: 1,760 for 1,761 in Times and 686 for 691 in Helvetica of version 2, 188 for 190 in Times of version 1, 109 for 109 in Courier and 6,951 for 7,095 in Times of version 3.
- **Pages:** 448 of the 588 documents that Works had laid out have as many pages there as in Works. Most others have one more: pictures need room of their own now, and other fonts are higher. Of fourteen files the pages were looked at.
- **Words:** beside the text that LibreOffice makes of the files themselves, 373 have the same letters, and 207 have all of them and more: LibreOffice leaves out the texts of boxes, and in many files of version 3 all that comes after a certain
  line. The other 30 were looked at: names of databases, dates of today, texts of boxes and the damaged lines. One it does not open.
- **Written:** as .docx all of them come back with the same text, and are as the schemas of the standard want them.
- **Damage:** 24,440 damaged copies of them, and 900,000 of files made by hand, did no harm.
- **Other files:** 43 spreadsheets, databases and drawings are known as such, and none of 502 files of other programs is taken for one of Works.

Not tested: Works itself. Nothing is known of notes, of a title page, or of columns; no file at hand shows that it has them.
