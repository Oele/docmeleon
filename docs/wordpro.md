# Word Pro

What a document of Lotus Word Pro is made of, a word processor for Windows and OS/2 of 1995 and later (`.lwp`; its models for new documents are `.mwp` and are the same), and what this library makes of it. [Ami Pro](amipro.md), which came before it, has files of another kind.

No description of the format was ever published, as far as we know. What follows was worked out from 571 documents of the time by comparing them with each other, with the small picture of its first page that the program put in 561 of them, and with what LibreOffice, used as a program only, shows of a file and of copies of it in which one byte was changed.
The sources are in [PROVENANCE.md](../PROVENANCE.md).

## Kinds of files

| Kind | What it is known by | Files |
|---|---|---|
| Early | Version 0x0700, and the first object after the head has four bytes of nothing where others have their length | 7, of the first months |
| Old | Version 0x0700: Word Pro 96 | 309 |
| New | Version 0x0701 and later (0x0900 is the latest seen): Word Pro 97, Millennium Edition, 9 | 249 |

Six more are damaged: five end too early, and in one bytes are missing in the middle.

All numbers have the lowest byte first. Lengths are in points of 65,536 parts, and lines (one, one and a half) in 65,536 parts too. A colour is red, green and blue of 16 bits each, of which the upper byte holds.

## The container

A file begins with `WordPro`. It is a container of Apple's *Bento*, of which the description was published. The last 24 bytes say where the table of contents is:

| Bytes | What |
|---|---|
| 8 | `A4 43 4D A5 48 64 72 D7` |
| 8 | Flags, length of a block (1,024), versions |
| 4, 4 | Where the table is and how long |

The table gives for each object and each property of it where in the file the value is. An entry is a byte and numbers of 32 bits; none goes over the end of a block of 1,024 bytes.

| Byte | Numbers |
|---|---|
| 1 | A new object, a property, a type |
| 2 | A property and a type, of the same object |
| 5, 6 | Where a value is and how long; with 6 it goes on from the piece before |
| 10 to 15 | A value of one to four bytes, in the table itself |
| 24 | Go on in the next block |

Object 0x10000 has the streams as its properties. Each of these is itself an object with a name in its property 0x18:

| Name | What |
|---|---|
| `WordProData` | The document. It begins at byte 16, so that it can be found also if the end of the file is missing |
| `Gr`count`,`time`-D` | The picture of a graphic, by the number of that object in hexadecimal digits |
| `Gr`count`,`time`-S` | How it looked on the screen: a head of 66 bytes or some more that begins with `X`, the length of a file with a bitmap, and that. Also metafiles, which are not read |
| `Preview` | A small picture of the first page |
| `FileProtection` | A byte, the description of the document and its category; in newer files both again in letters of 16 bits. The byte is 0, and 1 or 3 in four files, which are not written in another way |
| `Header`, `Ole…` | Not read |

The document begins with `LWP7`, or it is packed with the *implode* of PKWARE's Data Compression Library: it then begins with 0 and 4, 5 or 6. That is so in nearly all files of Word Pro 96 and in a few later ones.

## Objects

The first 26 bytes, which begin with `LWP7`, are the head of the first object. Then comes its length (32 bits) and its data: the version (16 bits) and, in the new kind, at byte 16 where the index is, counted from `LWP7`. All other objects come after it.

**In the early and the old kind** the head of an object is four letters, its number (time, 32 bits; count, 16 bits), 12 bytes (early: 16) that are not needed to read it, and the length of its data (32 bits). An object can be there more than once: the last one holds.

**In the new kind**:

| Bytes | What |
|---|---|
| 2 | What it is |
| 1 | Flags. Bits 2 and 3: the bytes between the number and the length, 1 or 2. Bits 4 and 5: the length has 1, 2 or 4 bytes. 0x80: the data are packed |
| 1 | The place of its time in the table of times, from 1 |
| 2 | Its count |
| 1 or 2 | Not needed |
| 1, 2 or 4 | Length |

What is 0xFFF0 or more is a part of the index and has 9 bytes in the place of the place, the count and what is behind it. The first part of the index has the table of times behind it: the number of its entries (16 bits), 6 bytes, for all but the first a byte, after which come 6 more if it is 0xFF, 4 bytes for each, if there are further parts 4 bytes for one more than there are, and then the number of times (16 bits) and those, of 32 bits each.

Packed data are bytes that each say how many zeros and how many other bytes come: 00nnnnnn n+1 zeros; 01zzznnn z+1 zeros and n+1 bytes; 10nnnnnn one zero and n+1 bytes; 11nnnnnn n+1 bytes.

These parts come back in all objects:

- **A reference**: in the older kinds a number of 16 bits that is 0xFFFF if there is none, and else the time and the count. In the new kind the place of the time in the table and the count; with place 0 the time stands behind it in full, and if that and the count are 0 too there is none.
- **The ends of a row**: references to its first and its last object; the last only if there is a first. Early: both, and 16 bits.
- **Words**: the length (16 bits, with the two of the next number), the number of letters, and the bytes. With length 0 there are none.
- **A node**: the next one and the one before it, the ends of the row of those in it, what it is in, and a name. Early: 16 bits after each of the references.
- **Additions** of later versions: pieces with their length (16 bits) before them, up to one of 0.
- **A property**: 0 and additions; or 1, bits that are on, bits that are said, 16 bits, additions, what it says, additions. A bit that is not said is as in the style, or in what that is based on.

What the library looks at:

| Letters | New | What |
|---|---|---|
| `Doc ` | 0x05 | A document |
| `DSox` | 0x9B | Its place among the documents of the file |
| `DivI` | 0x07 | A division of it |
| `Sect` | 0x88 | A stretch of text with a name |
| `DocD` | 0x89 | What the file says of itself |
| `Stry`, `Para` | 0x0D, 0x00 | A text and a paragraph |
| `PSty`, `CSty` | 0x17, 0x6A | Styles of paragraphs and of letters |
| `SBul`, `Tab ` | 0x7F, 0x26 | What stands before paragraphs; tab stops |
| `SMrk`, `TMrL`, `CHMk` | 0x2D, 0x57, 0x5E | A bookmark, a field, a place to click |
| `Page`, `HdrL`, `FtrL`, `Fram`, `GrpL` | 0x8F, 0x8B, 0x8C, 0x8D, 0x6C | Layouts of a page, a header, a footer, a frame, a group of frames |
| `STbL`, `SuTb` | 0x6D, 0x73 | The frame of a table, and what is in it |
| `TbLy`, `Tabl`, `RowL`, `ColL` | 0x1F, 0x11, 0x20, 0x23 | The layout of a table, its size, rows, columns |
| `CelL`, `CnCL`, `HnCL` | 0x12, 0x1C, 0x1D | A cell, one that is one with others, and each of those others |
| `TbHL`, `RoHL` | 0x75, 0x76 | Which rows are the heading |
| `Tstl` | 0x95 | The frame of a table of contents |
| `SPCL`, `PCol`, `PCLy` | 0xAE, 0xA3, 0xCE, and 0xCF for a cell | The same as for a table, for texts beside each other |
| `Grph`, `OleO` | 0x29, 0x36 | A picture, an object of another program |

## Documents, divisions and texts

A file can have many documents, which the program shows as tabs at the edge of its window. The place of each has the document that it is in, the one after it and the first of those in it. This library puts the texts of all after each other, each document before those in it.

A document has divisions, in a row. After the node (early: and 16 bits) of a division come a reference, flags (bit 0: it has a text; without it it is a script, which is told as lost), the name of another file if it is one, two more names, and the layout of its pages. What is in that is the text.

A text is a node (early: and 16 bits), a reference, ends, 32 bits, words, and then, early: 16 bits; old: three references and 32 bits; new: two references, a byte, and if its bit 0 is off 16 bits, else a reference and 32 bits. Then come its first and its last paragraph.

A stretch with a name (run 0x11 below) has a node, two references, 16 bits, whether it begins on the same page (16 bits), and a layout of pages. On the same page only its columns count.

`DocD` has 16 bits, four words, 6 bytes, two lists of letters that no line of Asian text begins or ends with (not in the new kind; each is their number, those letters of 16 bits, and 16 bits), 16 bits, and then a remark, words to find it by, and who wrote it.

## Paragraphs

| What | Bits |
|---|---|
| The next paragraph (early: and 16 bits), the one before | references |
| Flags: 1 short; 2 (new) it has a notice | new 8, others 16 |
| Not if it is short | 32 |
| Two references with 16 bits after each. New: with flag 2; others: if it is not short | |
| | 16 |
| The style | reference |
| Not if it is short: how wide and high it was on paper | 64 |
| The text that it is in | reference |
| Not if it is short: a reference (not new), and | 16 |

Then come runs, up to a byte 0. A run is its kind, a byte, if the kind has 0x80 what it says of itself, the length (16 bits) and the data. The bit 0x40 of the kind is on in letters of a set of signs.

What a run says of itself is a row of keys, each with a byte for its length, up to a key 0:

| Key | What |
|---|---|
| 1 | The number of an entry in the table of attributes, and one in that of faces |
| 3 | A style of letters |
| 4 | Property: 1 hidden, 0x10 it does not show at some levels of a list, with one bit for each level after it |
| 5 | Property: the language, by its number in Windows |
| 8 | The set of characters, by its number in Windows |

Of all other keys the meaning is not known.

| Kind | What | In a document |
|---|---|---|
| 0x01 | The end of the paragraph, with the look of its mark | the same |
| 0x02, 0x0E | Text | the same |
| 0x03, 0x06 | A table; a frame | below |
| 0x04, 0x13 | A tab; a tab with a place of its own | a tab |
| 0x05 | A new page. If it names a layout, pages are like that from there on | a break; a section |
| 0x08, 0x09 | A new column, a new line | the same |
| 0x0A | A space at which no line ends | the same |
| 0x0C | Only in what stands before a paragraph: a number, by its kind and its level (32 bits each). Of kind 0 it does not show | the same |
| 0x0D | A sign | the same |
| 0x11 | A stretch with a name begins | a section if its pages or columns are others |
| 0x14 | The number of the page: the kind, words before and behind it, how many pages come before the first one that has it, the first number, and bits of which 2 and 4 say that it goes on from the text before | the same |
| 0x15 | A remark | told as lost |
| 0x16 | 2 the name of the file, 9 how many pages it has | the same; others are told as lost |
| 0x17 | A bookmark begins (1) or ends (2) | the same |
| 0x19 | A field begins or ends. Between is what it showed | see below |
| 0x1A | A place to click begins or ends | its text |
| 0x0B, others | Not known | told as lost |

Text is in the set of characters that the run says, or the font tells by its name, or the western one of Windows. **Between two zeros stand letters of 16 bits.** In fonts with signs a letter is the sign with that code, also if it is written as the letter that Windows has for the byte (0x0178 is 0x9F).

`TMrL` has the formula of a field. `Now()`, with a form in which there is `Time` or which begins with `%T`, is a time and otherwise a date; `NumPages` is the number of pages. `Index` shows nothing and is told as lost. Of all others stays what they showed, and it is told.

After the runs come properties, each with four letters, its length (16 bits) and the property. In the new kind they are references to objects, which begin with two references, but not `PBlt`. The last one is `SEnd`.

| Letters | What it says |
|---|---|
| `PAln` | 0 left, 1 right, 2 in the middle, 3 and 4 at both sides, 6 left (in tables); 6 bytes |
| `PIdt` | How far all lines are from the left edge, how much further the first one is, how much further the others are, and how far they are from the right edge. Bits 1, 2, 4, 8 say which count. If the bit 0x400 is said and off, the first line has none of its own |
| `PSpc` | The room between lines, (new: another,) above and below. Each is a property: kind, length, lines. 0 so many lines, 1 so much more than a line, 2 so much, 3 what is usual |
| `PBrk` | Bits: 1 a new page before it, 4 its lines stay together, 0x40 it stays with the next one, 0x80 the name of the next style, which stands there |
| `PNum` | Bits: 4 it is a heading. The level of the heading and that of its number |
| `PBlt` | Bits: 1 something stands before it, 0x10 which is hidden. What that is |
| `PTab` | The object with its tab stops |
| `PBrd` | Lines around it, see below; 26 bytes; how far they are from the text at the left, the right, the top and the bottom; 16 bytes |
| `PBak` | What is behind it, see below |

**With something before it, the first line has that at the edge of all lines**, and its text begins where the indent of the first line says.

Lines are 16 bits that say which there are (left, right, top, bottom), and for each its kind (0x15 to 0x1B are two lines), its width, its colour and 2 bytes (new) or 10. What is behind something is a kind (0 nothing, 1 the first colour, others patterns), and two colours, each with 16 bits that are 0 if it is one.

Of a pattern this library takes the second colour, and tells it.

Tab stops are a reference (early: and 16 bits), their number, and for each its place, its kind (2 middle, 3 right, 4 at the point), what fills it (1 hyphens, 2 dots, 3 a line), from where it counts (2 from the right edge, 3 from the middle) and 4 bytes.

## Looks and styles

Each document has its tables of fonts. Where in the object they are depends on what else is in it; this library looks for the first place that fits.

- The number of faces, and for each 34 bytes: which parts hold (1 size, 2 colour, 8 room between letters, 0x10 font, 0x20 what is behind it), a byte, the size, the room between letters in percents of how wide they are, the colour and whether it is one, the same for what is behind it, 2 bytes, the number of the font, 4 bytes.
- The number of fonts, and for each its name and 12 bytes; then 32 bits.
- The number of attributes, and for each 12 bytes: bits that are on and bits that are said (1 bold, 2 italic, 4 struck, 0x100 above the line, 0x200 below it, 0x400 small capitals), 2 bytes, which of the next hold (1 capitals, 2 the line below), a byte, 2 for capitals, 3 for small letters and 4 for a capital for each word (both told, and the letters come as they were typed), the line below (2 one, 3 two, 4 below words), 2 bytes.

The percents of the room between letters are taken as if a letter were two fifths of its size wide, which is only near and is told.

A style has a node, 4 bytes (new 3, early 6), 4 more, two looks as a run has them, of which the second has also what the styles below it say, 6 bytes and a remark. For a paragraph there follow in the older kinds three properties that are not read, what is behind it, the style that it is based on (not early), and `PAln`, `PSpc`, `PIdt`, `PBrd`, `PBrk`, `PNum`, `PTab`, one more and `PBlt`; in the new kind the same as references.

What stands before a paragraph (`SBul`) is a text of one paragraph. For an outline it has the pieces for all nine levels, each of which says at which levels it does not show.

## Layouts

Pages, headers, footers, frames, tables and cells have a layout, with others in it. It begins with a node; new: a byte, and a reference if it is not 0; old: ends; early: 16 bits and a reference; then 10 bytes, flags (32 bits; 2: somebody set its height), 8 bytes, two references, 16 bits, words, 16 bits. A column has no words, nor the 16 bits behind them.

A row and a column then have their number (16 bits) and how high or wide they are, 0 if that is not said. A row of the heading has 32 bits more, and the row that it is.

In the new kind follow what is in it, the layout that says what this one does not, a reference, a byte with which styles it names, and references to pieces; in the older kinds stand which pages it is on, what is in it, and pieces with four letters each, up to `SEnd`:

| Letters | What |
|---|---|
| `LHie` | The layout that says what this one does not |
| `LGeo` | Width, height, how far it is from the left and from the top |
| `LMar` | Margins: left, top, right, bottom |
| `LCol` | The number of columns, and for each its width and the room after it |
| `LBor`, `LBck` | Lines around it, and what is behind it |
| `LRel` | To what it hangs: 3 in the line, 4 in the place of a paragraph, others beside the text; at which corner (3 and 5 right, 9 in the middle); and how far from there |
| `LScl` | How a picture stands in it: bits 2 as large as the frame, 4 and 8 as large as it says, 0x10 with its own shape; 32 bits; width and height; 3 bytes; where it begins |
| `LGut`, `LJoi`, `LSdw`, `LLdr`, `LNum` | Not read: the line between columns, corners, shadows, leaders, numbers |

On which pages: 1 and 32 all, 2 left ones, 8 one page; and from which page on, or on which.

**Pages.** The layouts for left and right pages are in that of the page, or in the one that it is based on. The size of a page holds only from a layout on of which somebody has set it. Otherwise the paper is that of the printer: in the outermost document stands what Windows keeps of it (`DEVMODE`). Headers and footers are in the layout of the page, and the edges of their text are margins of their own.
Frames on a page that are in the room of the header or the footer become a part of it. Others come before the text, or after it, and it is told.

**Frames** that hang in a text come after its paragraph; a picture alone stands in the line. If a frame stood beside the text this is told. A document has no place here for a frame that floats.

**Tables.** The frame has one or two layouts in it: that of the cells, and before it the heading, which names rows. The layout of the cells has rows, and those cells, each with its row and its column, and with how many of each it goes over. Columns of which no width is said share what is left of the width of the frame, or of the text if it has none.

**Pictures** are WMF, BMP, GIF, TIFF, JPEG, PNG and WPG as the program took them in. Of one that is only linked, or that is the program's own drawing, comes how it looked on the screen if that is there, which is told; otherwise it is lost, and so are objects of other programs.

## What is not there

Notes at the foot of a page and revisions were not found in any of the files, so that how they are written is not known. Nor was a file with a password. A file of which the container is whole and the document in it is written in a way that is not known is refused as a version that this library does not have.

- The scripts in a file, remarks, versions of the document and settings of the program are not read. Scripts and remarks are told.
- The kinds of underlining beyond one, two and words, shadows and rounded corners, and the lines between columns have no place in what is read here, or are not known.
- When the numbers of a list begin again is not known for sure: numbers of the same list go on through a document.
