# Nisus and Nisus Writer

What a document of Nisus is made of, and of Nisus Writer after it: word processors of 1989 to about 2002 for the classic Macintosh, known for their searching, their macros and their many scripts. This library reads them and writes none. No description of the format was found, so all of this comes from comparing files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

The text is in the data fork, and nothing else is, so that every program can open it: letters of the Macintosh, and a CR at the end of each paragraph. All else is in the resource fork. The creator is `NISI`, the type `TEXT` for a document, `STAT` for stationery and `GLOS` for a glossary. Macros (`SMAC`) are texts for the program and no documents: they are not read.

Without its resource fork such a file is a text like any other, of which nobody can tell what program made it. So this format is only seen in MacBinary, AppleSingle or BinHex, which keep both forks.

Numbers have the highest byte first. Numbers of paragraphs, words and letters count from 0. "Points" are 1/72 inch; a fixed number has 16 bits before the point and 16 behind it.

These bytes in the text are signs:

| Byte | What |
|---|---|
| 01 | A picture, if its look has the font FF01 |
| 09, 0B, 0C | A tab, a new line in the same paragraph, a new page |
| 0F, 10, 11 | The date, the time, the name of the document |
| 12 | The number of the page |
| 1C | A note; in the text of a note its number |
| 1D | A number of a series, such as a chapter or a figure, or of a page |

### The resources

Nearly all have the number 1003. The text, the headers with the footers, and the notes each have their own.

| Text | Headers | Notes | What |
|---|---|---|---|
| (the data fork) | `HFTX` | `FNTX` | The letters |
| `FRMT` | `HFRM` | `FFRM` | Which look holds from where on |
| `RULE` | `HRUL` | `FRUL` | Rulers: how paragraphs stand |
| `RLRS` | `HRLR` | | The same in the first versions |
| `VARI` | `HVAR` | `FVAR` | What the program works out |
| `PICD` | `HPIC` | | Pictures that hang on a paragraph |
| | `HF  ` | `FOOT` | Which part of the letters is which header or note |

| For all | What |
|---|---|
| `FTAB`, `FTA2` | The table of looks, and their colours |
| `FLST` | The names of the fonts |
| `STYL`, `STNM` | Looks with a name, and the names |
| `RULE` 1004 | Rulers with a name |
| `MARK`, `MRK7` | Places with a name, in versions up to 3 and in newer ones |
| `DSPL`, `CNTR`, `VRS ` | The series of numbers, and where they count |
| `PGLY` 128 | The page |
| `PICT` | Pictures; the one with number 20000 + n lies on page n + 1 |
| `odLN` 128 | How long the text is, if there are parts of OpenDoc behind it |

### Looks

An entry of `FRMT` has 10 bytes: the paragraph (four bytes), the word in it, the letter in that, and the number of a look (two each). A word ends after each space and each tab. The look holds up to the next entry.

A look in `FTAB` has 98 bytes:

| Byte | What |
|---|---|
| 0 | The number of the `PICT`, for a picture |
| 2 | The number of the font. FF00 is none, and the numbers below it are the same for other scripts |
| 4 | The size in points; FF00 is none |
| 6 | Bits: bold 1, italic 2, underlined 4, outline 8, shadow 10, letters closer together 20, further apart 40 (all of these hexadecimal) |
| 8 | Bits: a lower line below 1, a dotted line 2, the line only below words 4, higher 8, lower 10, struck through 20, a line above 40, small capitals 80, capitals 100, a box 200, hidden 400, higher and lower without being smaller 1000 and 2000, light on dark 4000 |
| 12 | Bits: in the contents 8, in a list 10, a sign that is worked out 20, not to be spelled 100 |
| 14 | The colour: black, red, green, blue, cyan, magenta, yellow, white; FFFF for one of its own |
| 26 | Up to 11 pairs of a number that is not 0 and an entry of `STYL` |
| 66 | How much further the letters are apart, in points (fixed) |
| 70 | For a sign that is worked out its number, else FFFFFFFF |
| 90 | For a picture in the line its edges: top, left, bottom, right |

`FTA2` has 12 bytes for each look: two of which nothing is known, red, green and blue (two bytes each), and four more.

An entry of `STYL` has 58 bytes: font, size, face and the other bits at 0, 2, 4 and 6 (FF00 where it says nothing), at 12 what it is (0 a look with a name, 1 a word for a list, 2 the name of a mark that a reference is to), and the colour at 26. `STNM` has a name for each: two bytes for the length, and the name with its own length before it.

### Rulers

`RULE` has records, each with the paragraph from which it holds (four bytes), its length (four, with these eight), the space from line to line and the room above (fixed), the alignment (two bytes: left, middle, right, both; at 16), the place of the first line, that of the others and that of the right edge, all from the left edge of the text (fixed; at 20, 24 and 28). The byte at 32 says what the first two are: at least so many points, exactly so many, or a number of lines, of which one is 12 points above a paragraph. At 62 is the number of tab stops, and then 8 bytes for each: its place (fixed), its kind (1 left, 2 middle, 3 right, 4 decimal), the letter that fills the room before it, and two more. The name is last. The list ends with a ruler for paragraph 7FFFFFFF.

A ruler in `RLRS` has the paragraph, a zero, the points from line to line (0 as the letters need), the room above and the alignment, a byte each. Entries of 8 bytes follow that begin with four zeros, then what it is (40 the first line, 41 the others, 42 the right edge, 1 to 4 a tab stop), a byte for the fill, and the place in points.

### Numbers, dates and names

`VARI`, `DSPL`, `VRS ` and `MRK7` are lists of records with values. Each piece starts with its kind and the length of its head (two bytes each), a length and a number (four each). Kind 1 is the list, 2 a record and 3 a value, whose bytes follow, with at least one more up to an even place. For a record its number says what it is: 1 a number of a series, 2 one of pages, 5 a date or a time, 6 a note or a name.

| Value | What |
|---|---|
| 2 | The text before it, such as "Chapter " |
| 4 | For a date its form: 0 short, 1 with names, 2 with short names; and 80 without the day of the week |
| 5 | What the number looks like: 0 is 1, 2, 3; 2 is I, II, III; 4 is a, b, c. The others were not seen |
| 9 | The series: 1 to 4 chapter, section and two below these, 5 table, 6 equation, 7 figure, 8 to 13 for the user, 14 the page, 15 how many pages |
| 10 | What stands there, if it is more than the number: a byte below 10 (hexadecimal) is a series, others are letters |

The records of `VARI` are in the order of the numbers that the looks at 70 have, not in that of the text. Each sign of a series counts one more of it. A new chapter lets sections begin again, and so on down to the fourth.

`CNTR` has a count and then 12 bytes for each place where something counts: the series, the paragraph and one more, four bytes each. One for series 14 says that the numbers of pages begin again there. The record of `VRS ` at the same place in its list has what they look like (5) and the first (6).

### Headers, notes, marks, pictures and the page

A header has 32 bytes in `HF  `: the paragraph of the text on which it hangs, the paragraph behind its last one in `HFTX` (four bytes each), bits for odd pages 1, even pages 2, header 4 and footer 8, and how high it is in points. It holds from the page on which that paragraph ends. A note has 36 bytes in `FOOT`, with its end in `FNTX` at 8. The notes are in the order of their signs in the text.

`MARK` has the paragraph, the word, the letter, 0 for the start or FFFF for the end, and the name. `MRK7` has a record with the start and the end, in letters from the start of the text, and then one with the name (100).

`PICD` has 14 bytes for each picture: the paragraph, its edges from the start of that, and the number of the `PICT`.

`PGLY` has, as top, left, bottom and right in points: at 14 the edges of the text, at 22 those of the first column and at 88 those of the paper. At 36 is how many columns there are beside the first, at 38 the room between them.

## What is read

| In the file | In the document |
|---|---|
| Fonts, sizes, faces, colours | The same. The font and size that most of the text has are those of the document. A dotted line below is dotted, other ones are single |
| Scripts | The font of a text says its script: Roman, Japanese, Chinese, Korean, Arabic, Hebrew, Greek, Cyrillic, Central European. Of others the letters of ASCII are read, and the rest is told |
| Boxes around letters, lines above them | Lost, and told |
| Looks and rulers with names | Styles of characters and of paragraphs |
| Numbers of series | Text with the number that the program would show, which is told |
| Numbers of pages, of all pages, dates, times, the name | Fields. A reference to the page of a mark is a field too |
| Where numbers of pages or headers change | A new section, from the last new page that the text has before it. If the text goes on for long without one the place is told as not exact |
| Headers for odd and for even pages, footers | The same |
| Notes | Footnotes. The file does not say in a way that is known if they are at the end |
| Marks | Bookmarks |
| Words for the index and for lists | Lost, and told |
| Pictures in the line | The same, as large as they are there |
| Pictures that hang on a paragraph or lie on a page | In a paragraph of their own before it, or before the text of that page, which is told: the text does not flow around them |
| Columns, margins, paper | The same |
| Parts of OpenDoc | Their picture |
| Sounds, macros, settings of the program | Not read |

## How it was tested

With 870 files of the program from public collections of Macintosh software, most of them of 1988 to 2004: 662 different ones, with 381 different texts.

- **833 are read.** Of the other 37 the text of 25 is damaged and no text any more, 8 are glossaries with nothing but signs in them, and 4 are archives of other programs. 40 files of macros and 11 of its help are refused, as they are no documents.
- **The words:** a small program of its own takes them from the bytes of the text. All 1.17 million are there.
- **What is lost** is told in 237 of them; 596 lose nothing. Most of it is pictures that text flows around (168), other things on a page (39), and fields (23).
- **LibreOffice** 26.2 reads 536 of the different ones. Letter by letter, 3.07 million, and in 96,419 paragraphs the looks are the same but for names of fonts and languages, and for this: it shows a box as a line below (four documents), gives the look of a paragraph to the ones beside it (four Japanese ones), does not have
  the colours that looks have of their own (four), makes the text of one without any looks red, has another right edge in seven, and outlined words not in two. In each the bits in the file say what this library has. It starts another paragraph at each new page; in the numbers of the paragraphs that the file has for its rulers a new page does not count.
- **Written** as .docx all are as the schemas of the standard want them. 33,320 damaged copies did no harm.

Not known or not seen: whether notes stand at the end; what the settings of the program say that has nothing to do with the text; macros.

Not tested: Nisus and Nisus Writer themselves.
