# KindWords

What a document of KindWords is made of, and what this library makes of it. KindWords is a word processor of The Disc Company for the Amiga, from 1987 on, which came with many of these computers. Documents of versions 1.2 to 2.0 were seen; those of version 3 were not.

No description of what the program puts in its files was found: it was worked out from 27 documents. The way in which they are put together is IFF, which is published. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is a list of forms, a chunk `CAT ` with a blank name. In it are forms `FTXT` with text and forms `ILBM` with pictures, in the order in which they are in the document. After the text come a form for the header and one for the footer.

| Chunk | What |
|---|---|
| `TCHF`, `TCFF` | This form is the header, or the footer. They are empty |
| `TCPP` | The page, in numbers of two bytes: at 2 how many lines it has, 6 to the inch, at 12 and 14 how many of them are free at the top and at the bottom. The others are not known |
| `KWVR` | The version: 6 in documents of version 1.9 and 2.0, not there in older ones |
| `TCPH` | How the paragraphs from here on stand |
| `CHRS` | Text |

`TCPH` has 17 bytes. Places are columns from the edge of the paper, 10 to the inch.

| At | What |
|---|---|
| 0 | 0 left, 1 centered, 2 right, 3 both; 255 for a picture |
| 1, 2, 3 | The left edge, the right edge, and the left edge of the first line |
| 4 | Up to eleven tab stops; those that are 0 are none |
| 16 | How far lines are apart: 1 one line, 2 two. For a picture, how many lines high it is |

Letters are those of ISO 8859-1. In the text are codes:

| Code | What |
|---|---|
| `09` | A tab |
| `0A` | The end of a paragraph |
| `0C` | The number of the page, in headers and footers |
| `9B 10` to `9B 1F` | The font from here on. In files of the oldest version it is `9B 80` to `9B 8F` |
| `9B 40` to `9B 5F` | The style from here on. Bits: 4 underlined, 8 bold, 0x10 italic |

The fonts are those on the disk of the program: 0 is Roman of 12 points, 1 of 8 and 2 of 14 points. The one with signs is 5 in version 1, 6 in the oldest files and 8 in files with the number of a version. Its signs were seen in the font itself: `1 2 3 q w e a s d x z` are the lines of tables, `t` is ™.

## What becomes of it

All letters are as wide as a column, also those of 8 and 14 points, and writers made tables with blanks. So the font becomes Courier, with less or more room between the letters if they are larger or smaller.

The paper is 8.5 inches wide, or wider if the text needs it: the file does not say so. If it has fewer than 20 lines, as for labels, the page gets the usual 66, which is told.

Pictures stand between the paragraphs where the file has them.

Told as lost: fonts of which no letters were seen (superscript, subscript, mathematical signs, Greek, Novell), whose letters stay as they are typed; signs for which there is no letter; chunks and codes that are not known.

Not tested: the program itself, and documents of version 3.
