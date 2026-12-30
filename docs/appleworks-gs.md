# AppleWorks GS

What a word processor document of AppleWorks GS is made of, and what this library makes of it. AppleWorks GS (Claris, 1988 to 1990; before that GS Works of StyleWare) is an integrated program for the Apple IIgs. On discs the documents have the file type `50` and the auxiliary type `8010`. The library reads them and writes none.

It is another program than [AppleWorks for the Apple II](appleworks.md) and [ClarisWorks](clarisworks.md), with other files. Its spreadsheets, databases, page layouts and drawings are not read.

Apple published how these files are made, with leave of Claris. What the note does not say was worked out from 61 documents of the time. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

Numbers have the low byte first. A file is a head of 668 bytes, and then the text, the header and the footer, all three made in the same way.

| At | What |
|---|---|
| 0 | The version: `1011` in versions 1.0v2 and 1.1. Some files have 6 |
| 2 | 282, how long the first part of the head is |
| 4 | 48, how long a record of the program is that comes next |
| 54 | 64, how long the colors are: at 56 sixteen words, each with four bits for red, green and blue |
| 120 | 160, how long the print record is. In it stand at 126 and 128 how many dots go in an inch, down and across; at 138 the upper, left, lower and right edge of the paper |
| 286 | Which text was on the screen: 0 the text, 1 the header, −1 the footer |
| 288 | The date that was shown last, with its length before it; at 314 the time |
| 334 | What to add to the numbers of pages |
| 344, 346 | How high the header and the footer are, in dots |
| 348 | The variables of the text on the screen, 80 bytes; at 428, 508 and 588 those of the text, the header and the footer. At 10 is how many paragraphs it has, at 14 and 16 how much is left free above and below. Those of the text on the screen can be older than the ones at 348 |

Such a part begins with a word for how many lines are in its list. A header or footer that has none may have nothing at all in the file; its variables say 0 paragraphs then. The list has 12 bytes for each paragraph:

| At | What |
|---|---|
| 0, 2 | In which block the paragraph is, and where in it |
| 4 | 1 if this is no paragraph but the end of a page |
| 6 | The number of its ruler |
| 8, 10 | How high it is in dots, and how many lines it has |

Then come the rulers, as many as the highest number says, 52 bytes each:

| At | What |
|---|---|
| 0 | How many paragraphs have it |
| 2 | Bits: `80` justified, `40` at the right, `20` centred, `10` at the left, `08` not over the end of a page, `04` two lines high, `02` one and a half, `01` one. The note calls the third one triple and the second one double, and says what they really are |
| 4, 6, 8 | The left edge, that of the first line, and the right edge |
| 10 | How many tab stops there are, at most ten. Each has where it is, and 0 left, 1 right, −1 at the decimal point |

Last come the blocks, as many as the highest number says: a length in four bytes, and then so many bytes. A block begins with how long it is and how much of it is used. The places of paragraphs are counted from there.

## Paragraphs

A paragraph begins with 7 bytes for its first letter: the font, the style, the size, the color, and two bytes that mean nothing. Its text follows, in the letters of the Macintosh, and ends with `0d`. There is always one paragraph more than the user sees.

| Byte | What |
|---|---|
| `01` | Another font: a word |
| `02` | Another style. Bits: `80` below the line, `40` above it, `10` shadow, `08` outline, `04` underlined, `02` italic, `01` bold |
| `03`, `04` | Another size in points, another color |
| `05`, `06`, `07` | The number of the page, the date, the time |
| `09` | A tab |

**Fonts** have the numbers of the Macintosh, such as 20 for Times. `fffe` is Shaston, the one that menus are in, and 0 and 1 are the same one; `fffd` is Chicago.

**Colors** are numbers from 0 to 15. On a screen with 640 dots two dots beside each other make one, each out of four; another of Apple's notes says what they look like. That holds for the colors that a new document has.

**Lengths** across are 80 dots per inch, for the edges and tab stops always. A ruler begins half an inch from the left edge of the paper: so the two margins of a new document, and those of the widest one, are the same. Lengths down are 72 dots per inch, or 36 if the page is printed that way.

## What is read

| In the file | In the document |
|---|---|
| Text, fonts, sizes, styles, tabs, alignment, height of lines | The same |
| Colors | What they look like on the screen, if the document has the usual ones |
| The ruler that most paragraphs have | The left and right margin of the page |
| How much is free above and below, with the header and the footer | The upper and lower margin |
| Header and footer | The same, if there is something in them |
| The number of the page, the date, the time | Fields, that show what the program showed last |
| The end of a page | The next paragraph begins a page |

Told as lost: a font that has a number we do not know, since that number says nothing on another computer, and colors that somebody changed.

Paper that is smaller than two inches or larger than thirty is taken for 8½ by 11 inches.

Some discs have such documents packed: magazines on discs did that with a program of their own, and those files begin with `JCjb`. That is not a part of the format, and they are not opened.
