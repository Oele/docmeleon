# DeScribe

What a document of DeScribe is made of, and what this library makes of it. DeScribe was a word processor for OS/2 (from 1989 on) and later for Windows. Its files have names of any kind, often without an extension or with `.dwp`; its macros are documents too.

No description of the format was found: it was worked out from 85 files. One of them is a tour that says of its text how it looks. How far apart lines and paragraphs are, a file says itself, for it has the place of each line. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The parts

Numbers have the low byte first. A file begins with `00 00 04 00` and `DeScribe  Copyright DeScribe, Inc., 1988, 1989`, in all files that were seen. At 74 a list begins, with 16 bytes for each part: what it is in two bytes, then its place, its length and how long each of the things in it is, in four bytes each, and two more. A part of kind 1 ends the list.

| Kind | What |
|---|---|
| 3 | The styles, 416 bytes each |
| 4 | The paper: how high and how wide it is |
| 5 | A frame. There is one for the text and more for headers, footers, notes and what else stands on a page |
| 6, 7 | The pages: where the numbers of the frames on it begin in part 7, and how many there are |
| 22 | The title from byte 2 on, the author from 102 on, and at 722 when it was made, in the seconds of Unix |
| 23 | The words that the program can fill in, such as the number of the page and the name of the file |

Parts for the printer, macros and some others are not read.

Lengths are in hundredths of the point that printers used: 7227 are an inch. Only the sizes of letters and lines are in points of today.

## A frame

It begins with its number in four bytes, and then it has a list of parts as the file has:

| Kind | What |
|---|---|
| 3 | The lines, 54 bytes each, with where they stand. Not needed, as programs break lines themselves |
| 5 | Where it is on each of its pages, 96 bytes each: from byte 4 on the left edge, the bottom, the right edge and the top. Heights count from the top of the page and are below nought |
| 6 | The runs, in two numbers: how many styles, and how many letters |
| 7 | The styles of all the runs, one after the other, by their numbers from 0 on |
| 9 | The text |
| 11 | A picture or a drawing |
| 14, 15, 16 | The tables |
| 19, 20, 21 | The same as later versions have it |

**The text** is of letters of one byte, of code page 850. A byte 0 is followed by a code of bits:

| Bit | What |
|---|---|
| `80` | An end, and one more byte: `07` of a line, `14` of a paragraph, `15` of the last paragraph on a page, `0F` of the text |
| `40` | A tab, and one more byte: the number of the tab stop |
| `08` | From here to the next code the letters are those of Windows. The quotes that the program makes have it |

The other bits change nothing that one sees. Such a code counts as one letter in a run if it has one of the first two bits, and else as none.

A frame that is on every page, as a header is, has its text once for each of them, and each time an end `0F`.

## Styles

All looks are styles, also those that a user gives to a few letters: these have no name. The styles of a run lie on each other. The lowest one says everything, and each other one what it changes. For that it has bits at 302, eight bytes of them:

| Bit | At | What |
|---|---|---|
| 0 | 30 | The font, by name |
| 1, 2, 3 | 62, 66, 70 | The size of the letters, how wide they are, and the height of a line |
| 4, 5, 6 | 74 | Bold (1), italic (2), underlined (4) |
| 9 | 74 | A word that the program filled in (32) |
| 10, 11 | 76, 80 | The left and the right margin of a paragraph |
| 12, 13 | 84, 88 | How much farther in the first line is, left and right |
| 14, 15 | 92, 96 | The same of all others |
| 16 | 100 | Room above a paragraph |
| 17 | 104 | How many tab stops there are; their kinds from 106 on (0 left, 1 right, 2 centered), what is before them from 126 on, and their places from 146 on |
| 27 | 236 | 0 left, 1 right, 2 centered, 3 both |
| 34, 35 | 253, 255 | How many columns the text has here, and the room between them |

What is around a paragraph has bits in a word at 370: from bit 2 on the kinds of the lines at 316 (0 plain, 1 double, 2 with a shadow, 3 dashed), from bit 6 on how thick they are at 320, and from bit 10 on the room between them and the text at 340, each time left, right, above and below. The room outside them is at 372. Paragraphs below each other with the same lines are in them together.

The room below a paragraph is at 392, if the highest bit of the word at 226 is there. The name of the style is at 0. A line is as high as the highest letters in it say.

## Tables

Part 14 has a table in each of its records. It begins with how many rows and columns there are; then come the height of a row at 4, how thick lines are at 8, the room beside the text in a cell and above it at 12 and 16 (both sides together), the left edge at 26, and from 30 on the right edges of the columns. Part 19 has the rows and columns at 18 and 20, the line and the room from 26 on, and the edges from 60 on.

Part 15 or 20 is in pairs of numbers: how many letters, and how many cells they are in, or 0 for text outside a table. Part 16 or 21 has six bytes for each cell, row by row: how many letters it has, and which edges have a line (1 left, 2 right, 4 above, 8 below).

The left and right margins of the paragraphs in a table are around the table, and not in its cells.

## What becomes of it

The lowest style with a name in a stack becomes the style of the paragraph, and what lies on it stands beside it. Of the paragraph count the styles of its first letter.

The frame with most text is the document. One that stands above it on the page becomes a header, one below it a footer; first and even pages may have their own. The text of any other frame comes after the document, and the library says so.

Where the text goes on in another number of columns, a new section begins. In a header or footer, a number that the program filled in is the number of the page, or how many pages there are. Other words that it filled in stay as they are.

Lost, and told: pictures and drawings, looks of letters whose bits are not known (the program had hollow letters, letters with a line through them, raised ones and more), and the shadow of a line around a paragraph.
