# FullWrite

What a document of FullWrite and FullWrite Professional is made of: a word processor of 1988 to about 1998 for the classic Macintosh, known for its outlines, its side bars and its remarks on the text. This library reads its documents and writes none. No description of the format was found, so all of this comes from comparing files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

The creator and the type are both `FWRT`. All of a document is in the data fork; the resource fork says nothing of it, so that a file can be read without it. Numbers have the highest byte first. "Points" are 1/72 inch; a fixed number has 16 bits before the point and 16 behind it.

A file is a number of blocks, two tables, 114 bytes of which nothing is known, and 38 bytes that say where the tables are:

| Byte from the end | What |
|---|---|
| -38 | Where the table of pieces is, and how long it is (four bytes each) |
| -30 | Where the table of blocks is, and how long it is. The table of pieces is right behind it |
| -22 | The numbers of three pieces (two bytes each): what the document says of itself, the list of things, the data of those things |
| -16 | A number of which nothing is known, and three times 1 (four bytes each) |

By that a file is known: both tables are where they should be, and no first bytes are the same in all files.

An entry of the table of blocks has 10 bytes: where the block starts (four), the number of the next block of the same piece, FFFE if there is none, and those of its neighbours in the file. A block ends where the next one starts. An entry of the table of pieces has 22 bytes, of which the first two are the number of its first block, FFFE if it has none. A piece is its blocks, joined.

### The list of things

What a text cannot say in a sign is a thing with a number, which the text names: a ruler, a header, a note, a picture. The list has two bytes with how many numbers there are, 0 among them, and four with a length; then from number 1 on one byte 0 for a number that is free, or six bytes: 1, the kind, the next thing of that kind, and the one it belongs to.

The data of the things is in another piece, one after the other. How long each is depends on its kind:

| Kind | What | Bytes |
|---|---|---|
| 00 | How the text stands in columns | 4 + the length in the first four |
| 01 | A ruler | the same |
| 02 | The number of a paragraph | 25 |
| 03 | A look: what changes, or all of one with a name | 2 + the length in the first two |
| 06 | An entry in a list of contents | 2 |
| 0A | A chapter | 191 |
| 0B | A remark on the text | 76 + the length at 74, made even |
| 0C | A note | 73 |
| 0F | Text for the list of contents | 73 |
| 11, 12 | A header, a footer | 73 |
| 13, 14 | A frame with text beside the main one | 219 + 4 for each of the number at 102 |
| 15 | A picture | 74, or 78 + the length at 73 if the byte at 72 is not 0 |
| 18 | A variable | 78 + the length at 74 |
| 19 | A place that references name | 22 + the length at 20 |
| 1A | A reference | 12 |
| 1E | The use of a variable or a picture | 2: its number |

Kinds 0A to 18 have their own number at 36 and at 34 the number of the piece that has their text or their picture. By that the library finds its way again behind a thing of a kind that it does not know.

### The text

Before the lines of a text are 32 bytes in a chapter, and 98 in every other. A line, as it stood on the screen, has:

- two bytes of bits, which say what follows;
- how long its text is: one byte, or two if the bit 8000 is on;
- for each bit that is on, from the highest to the lowest: 4000 12 bytes, 2000 to 0400 one byte each, 0200 to 0040 two each, 0020 four with the looks, 0010 eight with the font, the size and the room between lines, 0008 two more with bits, of which 0020 is on in the first line of a paragraph, 0200 in the last one, 0400 before a new column, 0800 before a new page and 0080 before a new ruler;
- the text;
- if the bit 0004 is on, two bytes: so many at the end of the text do not count.

No bits and the length FF end the text. Behind it is a record for each page, which the library does not need: how the text was divided depends on the fonts.

The line starts with the looks as they are there, so that they need not be known from before. The text has:

| Byte | What |
|---|---|
| 00 | A space |
| 11 to 14 | In Chicago the signs of the command key, a check mark, a diamond and an apple |
| 20 to 7F | Letters |
| B3 and a byte | A letter of the higher half of the font |
| 80 to 9C | A look, on or off: see below |
| 96 | The end of what a variable shows |
| 98 | A new line in the same paragraph |
| 9D, 9E, 9F | Single, one and a half, double room between lines |
| A0, A1, AE | A soft hyphen, a hard space, a hyphen |
| A7 | A tab |
| A8, A9, AA | The end of a paragraph; and after it a new column; and after it a new page |
| AB, AC | The start of a paragraph, and of one with a number. AB is also found in the middle of a paragraph, where it means nothing: only what ends a paragraph parts it from the next one |
| B2 and a byte | The size of the letters |
| C1 and a number | The font. The file has no names of fonts, only the numbers that Apple gave them |
| C6 and a number | From here on a ruler (kind 01) |
| C7 and a number | The paragraph ends, and the next one has a number (02) |
| CA and a number | A look (03). What it changes stands in the text as well |
| D0, D1 and a number | A header, a footer (11, 12) |
| D2, D3, D4 and a number | A remark (0B), a footnote (0C), text for the contents (0F) |
| D5 and a number | A note at the end. It is in no file that was found; that it is one comes from LibreOffice |
| D9, DA and a number | A frame (13, 14) |
| DC and a number | A picture (15), which stands in the line like a letter |
| E1, E2 and a number | A place, a reference to one (19, 1A) |
| E4 and a number | A variable, or a picture that is there already (1E) |
| E5 and a number | An entry in a list of contents (06) |
| E8 and four bytes | The room between lines, as a fixed number: so many lines, or if negative so many points |

A number has two bytes. C6 ends a paragraph as well, if there is text before it, which still has the ruler before it. A line of only AB and C6 is no paragraph.

Most looks are a sign that turns them on, and off again. The four bytes at the start of a line have the same looks as bits. Of some of them the bit was not seen; if one is on of which it is not known what it is, the library goes by the signs before it.

| Sign | Bit | What | Sign | Bit | What |
|---|---|---|---|---|---|
| 80 | 23 | What was selected; it is no look | 8D | | In a note: the end of its label |
| 81 | 26 | Words are parted by the program | 8E | | Words underlined |
| 82 | 27 | Not known | 8F | | Two lines below |
| 83 | 0 | Bold | 90 | | Letters 1 point closer |
| 84 | 1 | Italic | 91 | | Letters 1 point further apart |
| 85 | 2 | Underlined | 92 | | A dotted line below |
| 86 | 3? | Outline | 93 | | A line above |
| 87 | 4? | Shadow | 94 | | Capitals |
| 88 | 8 | Small capitals | 95 | | Small letters |
| 89 | | Not known | 97 | 28 | Taken for the line in the margin beside what was changed |
| 8A | | Higher | 9B, 9C | 24, 25 | Alignment: neither in the middle, 9B left, 9C right, both at both edges |
| 8B | | Lower | | | |
| 8C | | Struck through | | | |

Bits 3 and 4 are a guess: the first three are as in the styles of the Macintosh itself, where the next two are outline and shadow.

### Things in the text

**Ruler** (after its length): the width of the column in points at 12, and as fixed numbers the left edge at 14, the right edge from the left of the column at 18, the start of the first line at 22; the number of tab stops at 26, and from 28 on 14 bytes for each: its place as a fixed number, four bytes, the sign it aligns at and the one that fills it (two bytes each), and the kind: 0 left, 1 middle, 2 right, 3 decimal. These places count from the start of the thing, with its length.

**Columns**: their number at 16, and from 28 on 10 bytes for each: its left and its right edge as fixed numbers, and two bytes.

**Chapter**: the room above and below its text at 44 and 46, the number of its columns (00) at 48, its number at 76, the number of its first page at 78, how many pages it had at 82. Contents, a title page and what is at the end are chapters with a negative number. The list of things says which chapter is next.

**Header and footer**: at 44 on which pages, 0 all, 1 left ones, 2 right ones; at 45 whether the first page is without. They are named at the start of the chapter. One that is named further on changes the header from that page on.

**Number of a paragraph**: the number at 8, and at 16 whether it is shown.

**Note**: its number at 52. Its text starts with a label that was typed, up to 8D.

**Picture**: its edges at 44: top, left, bottom, right. Its piece has the length of the picture at 96 and from 100 on a PICT.

**Variable**: at 44 what it is: 0 a text of the user's own, 2 and 3 date and time of the last change, 4 the pages of the chapter, 5 the number of the chapter, 6 the pages of the document, 7 the number of the page. What it showed stands in the text, except for numbers of pages.

**Place**: what is numbered there at 0, the page at 4, the number at 6. What the document says of itself has the names of what is numbered, such as "Listing": records of 262 bytes, each after its length, with a name of up to 31 letters at 4 and the number at 260.

**Reference**: the place at 0, and at 7 what it shows: 2 its page, 0 the name and the number of what is there.

**What the document says of itself**: its name at 10; as fixed numbers how high and how wide the paper is at 250 and 254, and the top, left, bottom and right of the text at 274, to which the room of the chapter is added.

## What the library does with it

| In the file | In the document |
|---|---|
| Fonts, sizes, faces | The same. The font and size that most of the text has are those of the document. A font with a number that Apple gave to none has no name, which is told |
| Looks with names | Every look is in the text as well, so nothing changes. That they had names is told as lost |
| A line above, the line in the margin | Lost, and told |
| The room between lines | For a whole paragraph: that of most of its letters |
| Soft hyphens | Those that the program put there are left out where it parts words, and the paragraph says that words may be parted. Others stay |
| Chapters | Sections, each on a new page, with its columns, its headers, and the number of its first page if that does not follow |
| Headers for left and right pages, and not on the first page | The same. One that is named further on is lost, and told |
| Numbers of paragraphs | Text before the paragraph, which is told |
| Notes | Footnotes and endnotes. A label that is not the number stays as it is. The file does not say how the number in the text looks; it is raised here |
| Remarks, text for the contents | Lost, and told |
| Frames | Their paragraphs before the one that names them, which is told: the text does not flow around them |
| Pictures | In the line, as large as they are there |
| Variables | Fields, with what was shown. The user's own ones are text |
| References | "page" and a field, or the name and the number as text, which is told |
| A damaged file whose list of things is lost | The pieces that begin as the text of a chapter does. What they name is told as lost |

## How it was tested

With 52 files of the program from public collections of Macintosh software: 21 different documents of 1988 to 1994, one of them also in two damaged copies.

- **All are read**, of the damaged ones what is left. Files of the program with other types (`FWGL`, `FWXT`, `FWDI`, `FWTI`) are refused.
- **The words:** a small program of its own takes them from the pieces of the file. All 61,313 are there.
- **What is lost** is told: 7 lose nothing. Most of it is where frames stand (21), names of looks (19) and the line in the margin of what was changed (17).
- **LibreOffice** 26.2 has the same looks in 287,725 letters, but for names of fonts, languages and 20 letters. It does not have the tabs of the rulers, starts paragraphs at the ends of some lines, and has other alignment in 766 of 7,738 paragraphs of four documents; the bits that the file has at the start of each line
  say what this library has.
- **Written** as .docx all are as the schemas of the standard want them. 28,080 damaged copies did no harm.

Not known or not seen: a note at the end, and a variable for the number of a chapter, are in no file that was found; what the bits marked so above mean.

Not tested: FullWrite itself.
