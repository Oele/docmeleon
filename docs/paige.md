# Paige

What a file of Paige is made of, and what this library makes of it. Paige was a text engine of DataPak Software, for the Macintosh and Windows, that makers of other programs built in from 1994 on. Such programs saved its files, as they are or with things of their own: America Online for the Macintosh, the database Panorama, the word processor Mariner Write Lite (Pascal Write in Japan), and lessons on disc. The library reads them and writes none.

No description of the format was used: it was worked out from 678 files. One of them came with Panorama and names each look in its text. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The records

A file is a row of records. Each begins with 20 hexadecimal digits: four for what it is, eight for how many bytes follow, and eight for which one of its kind it is, or how many things it has. The first one is `FFFF`, with the version of the engine as its last number: 1.0005 to 4.0 have been seen. `FFFE` ends the file. What may stand behind that is not of Paige: resources of the Macintosh, or nothing at all. Files of older versions have no last record.

Most records are made of numbers and bytes, and end with `03`:

| Byte | What |
|---|---|
| `01`, `02` | A short or a long number, in hexadecimal digits, with `-` before it if it is negative |
| `81`, `82` | The last number again |
| `c1`, `c2` | The last number again, as often as the next byte says |
| `00` | Bytes: how many, in hexadecimal digits, a comma, and the bytes |

| Record | What |
|---|---|
| 0 | The document. Its second number tells the Macintosh (1) from Windows (257), and one further on has the dots of an inch: 72 or 96, twice in one number |
| 2 | Text. A long one is in parts, each with the place where it begins |
| 4, 5 | Pairs: a place in the text, and the number of the look or the format that holds from there on |
| 6 | Looks of letters |
| 7 | Formats of paragraphs |
| 8 | Fonts: a name, one to take without it, and numbers. The third of these is that of the font on the Macintosh |
| 20 | Something in the text that is no text |
| 30, 31 | The print record of the Macintosh, as it is |

Others are about how the text was laid out, or belong to a program.

## Looks and formats

A **look** has 71 to 78 numbers, more in later versions. In most versions these are, counted from 0: 1 the font; 2 and 39 that something else stands here, and what; 10 to 12 the color; 14 to 16 the color behind it; 19 the size, in 65,536ths of a point; 24 more room between letters. From 40 on there is a number for each effect, zero if it is not there:

bold, italic, underlined, outline, shadow, condensed, extended, double underlined, words underlined, dotted, hidden, struck out, superscript, subscript, one that is not known, all capitals, all small letters, small capitals, overlined.

Superscript and subscript say how far, in hundredths of the size.

A **format** has, counted from 0: 0 how it is aligned (0 or 3 left, 1 in the middle, 2 right, 4 both); 3 and 4 how far it is in at the left and the right, 5 its first line; 6 the room from line to line, in 65,536ths of a line; 7 more of that, in dots. Further on comes how many tab stops there are, with four numbers for each: 1 left, 2 middle, 3 right and 4 decimal; the place; what fills the room before it; and one that is not known. Then the way from one usual stop to the next. How many numbers there are before and after that differs from version to version.

## The text

Letters are those of the Macintosh or of Windows. `0d` ends a paragraph, `0a` a line, `09` is a tab, `0c` a new page and `1f` a place where a word may be parted.

Where something else stands, the text has `[]`, and its look has the number of a record 20. That has its kind, its width and height, what it shows, and data. Kind 20 is a picture of the Macintosh. Mariner Write has kinds of its own: the number of the page, where a note hangs, the number in a note, and what is filled in for letters to many. It also has more texts in a file, each a whole row of records again: a note begins with its number, and the others are what stands below the pages, the second of them below the first one. In its tables `07` ends a cell and `07 06` a row.

## What is read

| In the file | In the document |
|---|---|
| Text, looks, formats, colors | The same. Condensed and extended letters are a point closer and wider |
| Fonts | The same names. Letters of Symbol and other fonts with signs keep their codes |
| Pictures | PICT, as they are |
| Paper | That of the print record, if there is one. Its margins are not known |
| Notes, numbers of pages | The same |
| Other texts of a file | Below all pages, or the first one |

Told as lost: overlined letters, letters shown small, two kinds of lines at once, more room between lines or letters, pictures of version 4, commands for letters to many, links, and that tables come as lines with tabs. Bold and shadowed letters mostly come with a point less between them. That is how the engine makes up for the way the Macintosh made them, and is left out without a word.

## On what this rests

678 files: 294 transcripts and mail of America Online and others of version 1.0012, 168 of version 2, 27 of version 4, and so on. All are read; the words, some 890,000, are those that a script of our own finds, but for two that are damaged or have the memory of a program in them, and those in Japanese, which it cannot read. The pages of twelve files were looked at, among them a manual of a hundred pages with its pictures.

Not tested: a program with Paige in it. Not known: what is in the pictures of version 4, and how wide the cells of a table are.
