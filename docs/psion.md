# Word for the pocket computers of Psion

What the documents are made of that Word wrote on the Psion Series 3 (1991 and later, with the 3a, 3c, 3mx, Siena and Workabout; `.wrd`) and on the Series 5 (1997 and later, with the 5mx, Series 7, Revo and netBook; mostly without an extension), and what this library makes of them. It reads both and writes neither. They have nothing in common but their name.

What stands here comes from published descriptions, named in [PROVENANCE.md](../PROVENANCE.md), and from 1188 documents of the time, which were held beside them: 411 of the Series 3 and 777 of the Series 5. Numbers begin with their lowest byte. Distances are in twentieths of a point.

## Series 3

A file begins with `PSIONWPDATAFILE` and a zero. At 16 is a word for the version: 1, or 256 for a file with a password. From 40 on there are records: a word for the kind, one for the length, and that many bytes.

| Record | What |
|---|---|
| 1 | How the program was left |
| 2 | Pages, see below |
| 3 | The printer |
| 4, 5 | The header and the footer, up to a zero. `%P` in them is the number of the page, `%M` how many there are, `%D` the day, `%T` the time and `%F` the name of the file |
| 6 | A style, 80 bytes; one record for each |
| 7 | An emphasis, which is a style of letters: the first 28 of those bytes |
| 8 | The text, with a zero between paragraphs |
| 9 | Runs of the text, six bytes each: how many letters, and the two capitals that name a style and an emphasis |

The runs count one letter more than the text has. A few files of other programs do not, and one is a text without runs. What was left on the disk may come after the records, or bytes `1a` that a program for sending files put there.

Letters are of code page 850. In the text 7 is a hyphen where no line ends, 9 a tab, 10 a new line, 14 a soft hyphen and 15 a space where no line ends.

**Pages** (record 2), words unless said otherwise: 0 and 2 the width and height of the paper as it stands upright, 4 and 6 the left and upper margin, 8 and 10 how wide and high the text is, 12 and 14 how far the header is above it and the footer below it, 16 is 1 for paper on its side; from 24 on the header and from 32 on the footer: the font, a byte for the look, the size at 4, a byte at 6 for the alignment and one at 7 for whether it is on the first page; 40 the number of the first page less one, 44 how numbers are written, and a byte at 53 for whether one line of a paragraph may stand alone.

**Styles**: 0 the two capitals, 2 the name, a byte at 18 of which bit 2 marks the style that text has where nobody chose one, 20 the number of the font, 22 a byte with a bit for each of underlined, bold, italic, raised and lowered, 24 the size, 26 which of those bits come from elsewhere, 28 and 30 the left and right indent, 32 where the first line starts, 34 the alignment (left, right, middle, both), 36 the line spacing, 38 and 40 the room above and below, 42 a byte with bits to stay with the next paragraph, to stay on one page and to start one, 44 the outline level, 46 how many tab stops there are, and from 48 on up to eight of them. A size of 0 or a font `ffff` comes from elsewhere too.

What an emphasis takes from elsewhere comes from the style of the paragraph, and what a style does from the style marked as the usual one. The first line starts at a place from the edge of the text, not from the left indent. Level 9 is that of text.

## Series 5

A file begins with the numbers `10000037`, `1000006d` and `1000007f` and a sum of them. At 16 is where a table is. That has a byte for how many longs follow, and for each part its number and its place.

| Part | What |
|---|---|
| `100000cd` | There is a password |
| `10000104` | Styles |
| `10000105` | Pages, the header and the footer |
| `10000106` | The text: how long it is, and its letters |
| `10000143` | How the text looks |
| `10000243` | How the program was left |
| `10000089` | The name of the program |

How long something is takes one byte (twice the length), two (four times it, and 1) or four (eight times it, and 3).

Letters are of code page 1252. In the text 6 ends a paragraph, 7 a line and 8 a page, 9 and 10 are tabs, 11 is a hyphen where no line ends, 12 a soft one, 14 stands for an object, 15 is a space and 16 one where no line ends.

**Looks** are lists: a long for their length, and codes, each with what it says.

| Paragraphs | |
|---|---|
| `01` | The colour behind it |
| `02` to `04` | The left and right indent, and how much further its first line starts |
| `05` | The alignment: left, middle, right, both |
| `07`, `08` | The line spacing, and whether it is exact or the least |
| `09`, `0a` | The room above and below |
| `0b` to `0d` | On one page, on one with the next, on a new one |
| `0e` | One line may stand alone |
| `10` to `14` | The room between lines around it and the text, and those lines: above, below, left, right |
| `15` | A sign before it: size, letter, whether the text stands beside it, colour, font |
| `16`, `17` | How far tab stops are apart, and one of its own |

| Letters | |
|---|---|
| `19`, `1c` | Colour, size |
| `1d` to `21` | Italic, bold, raised or lowered, underlined, struck out |
| `22` | The font, with a number for the one on the screen: 1 without serifs, 2 of a typewriter, 3 with serifs |

The codes `06`, `0f`, `18`, `1a`, `1b`, `23` and `24` are for other programs, and Word shows nothing of them. Some files count more bytes than their codes take, and have zeros there.

**Styles**: the lists for paragraphs and letters of the first one, which is called Normal and has no name in the file; the keys that choose them; how many others there are, and for each its name, its key, its outline level, and the lists for letters and for paragraphs. The text names the first by 0 and the others by 255, 254 and so on. The earlier editions of the program wrote no outline levels, also not for the headings that come with it.

**How the text looks**: kinds of paragraphs that come more than once, with a number, a list and a style, and the looks of their letters; then for each paragraph how long it is and the number of its kind, or 0 with a list of its own, a style and how many runs of letters it has; and then all those runs. A run may have an object: its place in the file and its size.

**Pages**: the number of the first one; how far the header is from the top and the footer from the bottom; the margins left, right, above and below; the header and the footer, each with whether it is on the first page, looks, and a text of its own with its looks and with fields (the day and the time by a pattern, the number of the page, how many there are, the name of the file); and the size of the paper.

**Objects** are files in the file. One of the program for sketches has dots of 1, 2, 4 or 8 bits in rows filled up to whole longs, the first dot in the lowest bits, and mostly packed: a byte below `80` says how often the next one comes, less one, and one from there on how many follow as they are.

## What is read

| In the file | In the document |
|---|---|
| Styles, emphases | Styles of paragraphs and letters, with outline levels |
| Looks of paragraphs and letters | The same. Black letters are without a colour, and white behind them is none |
| Line spacing of the Series 3 | The least that a line has: Word of the Series 5 takes it so when it converts a file |
| Letters in a font of signs, such as Symbol (Series 5) | The numbers that programs have for them, with the font |
| A sign before a paragraph | A list with that sign |
| Tab stops at even distances | One distance for the document, the most common of its paragraphs with a tab. The others have stops of their own |
| Pages, headers, footers, their fields | The same. One that is not on the first page makes that page a different one |
| Two or three columns in a header (Series 3) | Tab stops in the middle and at the right |
| A sketch | A picture as Windows has it, which becomes a PNG where that is asked for |
| The fonts of the Series 3 | Names by their numbers, as the description has them |

Told as lost: objects that are not sketches (spreadsheets, charts, sounds); the sides of a sketch that are cut off, which are shown; the way in which a date with a time is written; codes and signs that are not known; what was left on the disk behind the text; parts that are damaged, of which what is there is read.

Not told: how the program was left, the keys for styles, the choice of the printer, and which pages to print.

A file with a password is refused, with an error that says so.

A run of the Series 3 that names a style which the file does not have gets the usual one, and that is told.
