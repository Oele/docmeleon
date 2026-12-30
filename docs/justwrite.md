# JustWrite and Q&A Write

What a document of JustWrite is made of, a word processor of Symantec for Windows 3 from 1991 on (`.jw`), and what this library makes of it. Q&A Write for Windows is the same program for users of the database Q&A, and F&A Write its German edition; their documents end in `.qw` and their templates in `.qwt`. Versions 7 and 8 of the format were seen, with 1991 to 1995 as their dates.

No description of the format was found: it was worked out from 32 documents, and from the program's help for what the program can do. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

Numbers have the low byte first. Lengths are in twips, 1,440 to the inch, unless something else is said. Behind the 0 that ends a name there may be rests of others.

| At | What |
|---|---|
| 0 | `FFFFIIII` |
| 0x08 | The version, 7 or 8 |
| 0x14 | The number of the document that is the main text |
| 0x16 | The width and the height of the paper |
| 0x1A | Who made it, 32 bytes, and when: year (2 bytes), month, day, day of the week, hour, minute, second |
| 0x42 | Who saved it last, and when, in the same way |
| 0x6A | The printer |

Then come blocks. Each says where the next one is.

| At | What |
|---|---|
| 0 | `5A FE F0 0D` |
| 4 | Where the next block is, 4 bytes; 0 in the last one |
| 8 | What it is: two bytes, called its kind and its part here |
| 10 | The number of its owner |
| 12 | 0x8000 if it is packed in runs, 0x4000 if with strings |
| 14 | Its number among the blocks of its owner and kind |
| 16 | How long its data is when unpacked, 4 bytes |
| 20 | The data |

In runs, `EE` is followed by a count and a byte. The count has seven bits in each byte, the lowest first, and the high bit says that there are more. The count 0 has no byte behind it and stands for one `EE`.

Strings are packed after Lempel, Ziv and Welch, the highest bits first. Codes have 9 bits, and one more each time the table reaches a power of two, up to 13. 256 begins anew, and 258 is the first string. When the table has 8,192 entries, it begins anew without a code.

| Kind, part | What |
|---|---|
| 1, 0 | About the file |
| 1, 1 | The record of a document: the main text, a header, a footer, an envelope, or the text in a frame |
| 1, 9 | A table |
| 1, 10 | A picture |
| 2, 0 | The fonts |
| 2, 1 | A page |
| 3, 1 | An object |
| 5, 1 | A format of paragraphs |
| 6, 1 | Text |
| 7, 1 | Nothing |

## A document

Its record has the width and height, how far the header and the footer are from the edges, and the margins left, top, right and bottom, two bytes each. At 0x2C is what it is: 1 the main text, 2 a header, 3 a footer, 5 an envelope, 8 the text in a frame. From 0x2E on it names its pages, objects, formats and text: kind, part and owner. For a header the paper is only as high as the header, and its margin at the top says how far it is from the edge; for a footer the one at the bottom.

A font has 40 bytes: at 5 its character set, as Windows has these, and at 9 its name.

The first block of a text is a list. At 4 is how many pieces of text there are, at 6 where the list of the pieces with codes begins, and at 8 how many of these there are. From 10 on there are ten bytes for each: the number of its block, how much would go in, how much is in it, and four more. A piece has up to 4,080 letters or 255 codes.

A code has four bytes: what it is, for how many letters the next code waits, and a value. The code 0 only waits, for as many letters as its value says. All codes together wait for one letter more than there are.

| Code | What |
|---|---|
| 06 | A frame, by its number. The letter is mostly 05 |
| 0C | A field of a database, by its number from 1. The letter is 05 |
| 0E | At a 0D: a new line in the same paragraph |
| 10 | At a 0D: a new page |
| 15 | At a 0D: a new section, by its number. The first code of the text is that of the first one |
| 22, 23 | Bold and italic, 1 or 0 |
| 24 | Underlined: 1 once, 2 twice |
| 25 | The font, by its place in the list |
| 26 | The size, in tenths of a point |
| 28 | The colour, 0 to 15 |
| 2A | At a 09: a tab |
| 2B | A place that a template marks |
| 30 | What the program fills in. The letter is 05 |
| 40 to 5F | At a 0D: the end of a paragraph. The value is the format of the next one. The lowest three bits are its level in the outline, and 10 says that it is a headline |

What the program fills in has the order of its menu: 2 is the number of the page, 3 how many there are, 7 the date, and 10 who works on it. The menu has before, between and behind these the name of the file, short and long, the time now, and when and by whom the document was made and saved.

The font and size of letters that say none are in no place of their own. Most levels of the outlines have them.

### Formats of paragraphs

| At | What |
|---|---|
| 0 | 06 |
| 2 | The lowest two bits: 0 left, 1 centered, 2 right, 3 both edges |
| 4, 6, 8 | The left indent, that of the first line from there, and the right one, with a sign |
| 10, 11, 12 | The room above, below and from line to line, in halves of a line |
| 13 | How many tab stops there are, of two bytes each, from 14 on |

The lowest two bits of a tab stop are 0 left, 1 centered, 2 right, 3 decimal; the next two are 0 nothing, 1 dots, 2 a line. The other twelve are its place, in 8 twips.

### Objects

The first byte says what an object is.

- **04**: the names of the fields of a database, from 0x196 on, each with a 0 behind it.
- **07**: the frames of a page. At 2 is how many there are, and 20 bytes for each: its corners, in twips and in dots, and its number.
- **0A**: a section. At 4 the lowest three bits are the number of columns less one; 0x20 says that the numbers of the pages begin anew, 0x40 that the outline does. Then come the room between columns, the kind of the numbers of pages, the first of them, and the number of the outline; at 14 and 18 the header and the footer, as kind, part and owner.
- **0B**: an outline. Seven levels of 13 bytes: the size (1000 added is bold, 2000 italic), the font (1 byte), the left indent, which adds up from level to level, the right one, the kind of number, for how many characters there is room (1 byte), a byte that is not known, the sign (1 byte), 0.
- **0C**: a frame. At 2 are the kind, the part and the owner of what is in it, then its width, its height, how it stands, and at 14 and 16 its place on the page.

Kinds of numbers are 0 `I.`, 1 `A.`, 2 `1.`, 3 `a)`, 4 `(1)`, 5 `(a)`, 6 `i)`, 9 `1`, and 13 for a sign. The program has six others, 7, 8 and 10 to 12: here they are taken for `I`, `A`, `a`, `i` and `i.`.

### Pages

The program saves the pages as it set them: at 0 the number of the next one, at 28 where in the text it begins, and from 16 on four numbers of lists of frames. From page 1 on they make a chain; others are left from before.

### Tables and pictures

A table has a first block with, at 4, the number of columns, at 6 of rows, at 20 the number of the block with the columns, and at 22 with the rows. The first column and the first row are only the headings that the program shows. A column has 8 bytes: its right edge, and the margins left and right. A row has 16: its lower edge, at 6 its first column, at 12 the block that says how its cells look, and at 14 the one with their texts. The latter has a count, the lengths, and the texts with a 0 behind each. How a cell looks takes 25 bytes: the size with bold and italic at 12, the font at 14, the alignment at 16 (4 centered, 8 right), and the lines at 17. Rows from before may still be in the file.

A picture has a block 1 with its width and height and the room at its left, top, right and bottom, and one more with a bitmap or a picture of Windows without the head that a file has.

## What becomes of it

Text and tables in frames of their own on a page come before the paragraph in which the page begins, from top to bottom, and pictures too, each in a paragraph. Frames in the line stay there if they are pictures; others come before the paragraph.

A number of the outline has room for its characters and one more, and stands where the first line begins. How exactly the program places it is not known.

Half a line is taken for 6 points around paragraphs.

A few documents from Russia have fonts that Windows takes for Western ones, but with the letters of Russia. If most letters in a file are not of ASCII and enough of them are what is an `о` there, all such fonts are read that way.

## Told as lost

- Colours. They have numbers, and which is which is not known.
- The check boxes of a paragraph: whether words may be parted, whether it may be broken, and whether it stays with the next. Which bit is which is not known; paragraphs that differ from the usual are told.
- The codes 11, 12, 27 and 29. The last two are probably strikeout and superscript, but no file has letters with them.
- That a text, a table or a picture was in a place of its own on the page, and frames without text, which are bars and lines.
- How thick the lines of a table are.
- Envelopes, and texts that are left in the file but stand nowhere.
- Who saved it last.

Not seen in any file: footnotes, breaks of columns, and formulas in tables. Not tested: the program itself.
