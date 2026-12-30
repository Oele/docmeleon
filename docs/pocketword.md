# Pocket Word

What a document of Pocket Word is made of, and what this library makes of it. Pocket Word is the word processor that Microsoft made for Windows CE, for handhelds and the first Pocket PCs. Its documents end in `.psw`, and `.pwi` is the ending of InkWriter and Note Taker, which have the same format. The library reads them and writes none.

No description of the format was found: it was worked out from 34 files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

There are two kinds. A file that begins with `{\pwd2` is RTF with another name at the start, and the reader for RTF takes it. The rest of this page is about files that begin with `{\pwi`.

## The file

Numbers have the low byte first. Behind the first 14 bytes stand blocks, each with its kind, its number and its length in numbers of two bytes, and then the data. The length counts groups of four bytes. The last block has the kind `82`, and a few zeros may follow. All numbers of kinds and codes here are hexadecimal.

| Kind | What |
|---|---|
| `00` | The fonts |
| `07` | The paper, in twentieths of a point: at 4 its width and at 8 its height, in four bytes; from 16 on the margins. The width can be that of the screen instead |
| `08` | How the document was shown. The last ten bytes have the language and the character set |
| `40` | The order of the paragraphs, with the number of letters and lines of each |
| `41` | A paragraph |
| `42` | Its lines, as they were on the screen |
| `54` | Something that was drawn. Only one was seen, and it was cut off |

A font has 80 bytes, from 16 on: its number at 0, and its name at 16, in Unicode.

A paragraph:

| At | What |
|---|---|
| 0 | How many letters it has |
| 2 | How long its text is |
| 12 | The indent of the first line, beyond that of the others |
| 14 | The left indent |
| 18 | `ff` if there is a bullet before it |
| 19 | 0 left, 2 centered, 3 along both edges |
| 24 | Its text |

Indents are in 432nds of an inch. That follows from documents that came from Word: 108 of them are the quarter of an inch by which Word hangs a number, and a left indent of 150 with a rest of 220 twentieths of a point, of which more below, is half an inch.

## Text

Bytes from `20` to `7e` are letters. The others are codes:

| Code | What |
|---|---|
| `80` to `bf`, and a byte | A letter in Unicode: the lowest six bits of its number in the first byte, the rest in the second |
| `c1`, and a byte | A letter of Windows in the West |
| `c4 00` | The end of the paragraph |
| `c4 04` | A tab |
| `c5` | What was drawn stands here; two bytes with the number of its block |
| `e5` | The number of the font, in two bytes |
| `e6` | The size in points, in two bytes |
| `e7` | The colour, in two bytes |
| `e8` | How heavy letters are, in two bytes: 4 usual, 7 bold |
| `e9` | Italic, in one byte |
| `ea` | Underlined, in one byte |
| `c4 19`, `ef 11` | Something kept from a document of Word: two bytes that say what |
| `c4 1b`, `f1 13` | The same with a value, in four bytes |

Each paragraph says anew how its letters look.

Pocket Word cannot show all that Word can, but keeps it, to give it back. What was found, with the values in twentieths of a point:

| Number | What |
|---|---|
| `2cd` | A tab stop |
| `372`, `374` | By how much the left indent and that of the first line are larger than the paragraph says |
| `fd3` to `fd6` | The margins: left, right, top, bottom |
| `fd7`, `fda`, `fdb` | The room at the back, and where the header and the footer stand |
| `fd8` | How large the document was shown |
| `fe0`, `fe1` | The height and the width of the paper. `fe3` and `fe4` are the same of a part |

## What becomes of it

The paper is what a document of Word said. Without that it is letter paper, for the width in the file is mostly that of a screen.

Bullets become those of a list. If the file has no indent for one, the text stands a quarter of an inch behind it.

Of the colours only number 6 is known, which links have: blue. Others are told as lost, and so are drawings and the things kept from Word that are not in the table. Of these a value of 0 is taken as none.

Alignment 1 was in no file. It is read as the right edge, for it is the one that is left over.

Not tested: Pocket Word itself, and files with drawings or sound.
