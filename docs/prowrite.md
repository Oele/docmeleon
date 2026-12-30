# ProWrite

What a document of ProWrite is made of, a word processor of New Horizons Software for the Amiga (1987 to 1992), and what this library makes of it. It reads them and writes none. The files have no extension of their own; the front door calls the format `pw`.

New Horizons described the form for everybody in March 1987, in the registry of IFF forms that Commodore kept. What later versions added was worked out from 55 documents, most of them samples and texts that came with programs. What is marked with *probably* rests on few of them. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is an IFF form with the name `WORD`: chunks with a name of four letters and a length, the highest byte first in all numbers. Places on paper are in tenths of a point. Letters are of ISO 8859-1.

| Chunk | What |
|---|---|
| `FONT` | A font: its number, a byte 0, its size in two bytes, its name up to a byte 0. In later versions the size can be 0: then the look of the letters says it |
| `COLR` | Eight colours, by the numbers that terminals have for them: 30 black, 31 red, 32 green, 33 yellow, 34 blue, 35 magenta, 36 cyan, 37 white. The first is that of the paper |
| `PSET` | The paper: at 2 its width and at 6 its height, four bytes each |
| `DOC ` | The document begins: the number of its first page, and how numbers look (0 `1`, 1 `I`, 2 `i`, 3 `A`, 4 `a`) |
| `SECT` | Later versions: the same two again, at 6 how many columns there are, at 8, 10, 12 and 14 what is free at the top, the bottom, the left and the right of the paper, at 16 the room for binding, at 18 that between columns |
| `HEAD`, `FOOT` | A header or a footer begins: on which pages it stands (1 left ones, 2 right ones, 3 both), and whether also on the first |
| `PARA` | What the paragraphs from here on are like |
| `TABS` | Their tab stops, four bytes each: the place, what it is (0 left, 1 centred, 2 right, 3 decimal), a byte 0 |
| `TEXT` | A paragraph |
| `FSCC` | Letters of the paragraph before it that look otherwise than its first one: from which on, and the look, eight bytes each |
| `PAGE` | A new page |
| `PCTS`, `PINF`, `BODY`, `BMAP` | Pictures, by the page on which they stand and the place on it |
| `INFO`, `PREC` | How the program and the printer were set |

`PARA` has at 0 where the first line starts, at 2 where the others do and at 4 how far lines end from the right; at 6 the room between lines (0 single, `08` one and a half, `10` double), at 7 the alignment (0 left, 1 centred, 2 right, 3 justified), and from 8 on a look: the font, the style (1 underlined, 2 bold, 4 italic, 8 extended), whether letters are raised (1) or lowered (2), and the colour. In later versions the size follows at 15; in `FSCC` it is the last byte. Places are measured from what `SECT` leaves free, which is a quarter of an inch if there is none. A 12 at byte 12 of a paragraph means something that we do not know.

In a text a tab is `09`. `80` is the number of the page, `81` the date and `82` the time.

## What is read

| In the file | In the document |
|---|---|
| Text, tabs, page number, date, time | The same. The date and the time are fields without a text: a file does not say what they were |
| Looks | The same. A colour that is black is not said |
| Paper, margins, columns, first page | The same. The margins of the page are those that most of the text has, and the indents of paragraphs are measured from there |
| Paragraphs, tab stops | The same. Where a file has no tab stops they are half an inch apart, which we assume |
| `HEAD`, `FOOT` | The same, for odd and for even pages and for the first |
| `PAGE` | A paragraph that starts a new page |

The fonts of the system and of its printers, such as topaz and CG Times, get the name of a font of today beside their own.

Told as lost: pictures; letters that are extended; what a paragraph has that we do not know; chunks that we do not know.

Not told: how the program and the printer were set.

A file is taken for one of ProWrite if it is an IFF form with the name `WORD`.
