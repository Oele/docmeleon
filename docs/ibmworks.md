# IBM Works for OS/2

What a document of IBM Works is made of, and what this library makes of it. IBM Works came with OS/2 Warp from 1994 on: a word processor, spreadsheets and more in one program, made by Footprint Software. Only documents of the word processor are read. Their names end in `.lwp`, as do those of [Word Pro](wordpro.md), which are another format.

No description of the format was found: it was worked out from 49 files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

Numbers have the low byte first, and lengths are in twips: 1440 are an inch.

| At | What |
|---|---|
| 0 | `IBM Works OS/2`, two noughts, and `WP` for the word processor |
| 0x20 | The version: 1, or 2 twice |
| 0x30 | The title |
| 0x70 | The copyright of the program, and from 0xB0 on the names of the printer |
| 0x170 | What paper: 101 letter, 103 A4. Then in four bytes each its width and height, and the margins: left, top, right, bottom |
| 0x1A8 | Where the list of fonts is |
| 0x200 | Bits: 0x40 is there in all files. 0x01, 0x02, 0x10 and 0x20 are not known |
| 0x202 | 720 twice in all files. The library takes it for the distance of headers and footers from the edges of the paper |
| 0x208 | How many pages there are |
| 0x20A | The records |

A record begins with a number below nought:

| Number | What |
|---|---|
| -3 | A paragraph of the text |
| -6, -7 | A paragraph of the header and of the footer |
| -2 | Something that stands on a page, or in the paragraph before it |
| -5 | A table that stands on a page |
| -4 | The fonts, and the end of the records |

First come the paragraphs of the text, each with what stands in its lines, then those of the header and the footer, and then what stands on the pages. Behind the fonts are `F8 FF`, a number that is not known, and `FF FF`.

## Paragraphs

| At | What |
|---|---|
| 2 | 0 if there are margins at 6 and 8, -1 if not |
| 4 | The right margin, or -1 |
| 6, 8 | The left margin of the first line, and that of the others |
| 10 | Not 0 if there are tab stops |
| 12 | 0 left, 1 right, 2 centered, 3 both |
| 14 | How far lines are apart: 0 one line, 1 one and a half, 2 two |
| 16 | How long the text is |
| 18 | The text |

Tab stops have 84 bytes behind the text: a number that is 0, how many there are, and twenty times a kind (0 left, 1 right, 2 centered, 3 decimal) and a place.

Letters are bytes of the character set that the computer of the writer had, and a file does not say which one: code page 850, or in Czech files 852. The library takes 852 if there are two letters between other letters that would be signs in code page 850. Other sets were not seen.

| Code | What |
|---|---|
| `05` n `05` | From here on the letters have color n |
| `06` n `06` | They have the font with number n. It goes on in the next paragraph |
| `08` n `08` | Not known: 0, or 2 in one file |
| `09` | A tab |
| `0A` | The end of the page. It is the last letter of a paragraph, often the only one |
| `0B`, four bytes, `0B` | Here is a picture. Its record follows the paragraph |
| `0D` | The end of a line, in the cells of a table |
| `0E` | A hyphen that only shows at the end of a line |
| `10` | The number of the page |

## Fonts

The list begins with how many there are. Each has 46 bytes: its number in two, a nought, its name, and from 40 on its size in points, and bits. The name says whether it is bold or italic, as in `Helvetica Bold Italic`. Of the bits, 0x10 is a line under the letters, and 0x0400 is there in most fonts that are neither bold nor italic, and shows nothing. 0x01 and 0x0100 are not known.

## What stands on a page

| At | What |
|---|---|
| 4 | 3 if it stands in the text of the paragraph before it, else 0 or 1 |
| 6 | On which page it is, from 0 on |
| 10 | What it is: 1 a line, 2 and 3 other drawn things, 12 a bitmap, 13 a metafile of OS/2, 14 text |
| 12 | Its color |
| 36 | Its corners, from that of the text on the page: left, top, right, bottom |
| 52 | All its corners again, and the places to take it by |
| 276 | What is in it. Of a bitmap or a metafile the length in four bytes and the file. Of text a font as in the list, the length and the text |

A table has its length in four bytes at 2, and then the same as the others but two bytes nearer. At 310 are how many rows and columns there are, at 334 the columns, each with where it begins and how wide it is, and then the rows, with where they begin, how high they are and a number that means nothing. Then come for each row the heads of its cells, 48 bytes each with the length of the text at the end, and all their texts. Only one table was seen.

## What becomes of it

The file says on which page something stands, but not beside which text, and the library lays nothing out. So a picture, a text or a table on a page goes between the paragraphs about where that page has it, by how much text there is, and not after the end of that page if the file has it. This is told.

Bitmaps are kept. Metafiles of OS/2 and lines and other drawn things are left out, which is told. So are colors, for nothing says which number is which color, and looks that are not known.

The first number of a cell is taken for that of its font. By it all of the only table that was seen would have a line under its letters. That is left out, for it is not sure.

Not tested: the program itself, documents with a password, which the program may not have, and other character sets.
