# GeoWrite

What a document of GeoWrite is made of, and what this library makes of it. The parts up to *Beside the text* are about version 2 and later; [version 1](#version-1) and [the Commodore 64](#the-commodore-64) have parts of their own. GeoWrite is the word processor of GeoWorks Ensemble (1990), a system with windows for the PC, and of New Deal Office and Breadbox Ensemble, which came after it. The system under them is PC/GEOS.

Documents of all versions are read: those of GeoWorks Ensemble 1.x (1990 to 1992), and those of version 2 of the system and later, which are made another way. Not those with letters of two bytes, as in Japan: no such file was found. geoWrite of GEOS for the Commodore 64 (1986), by the same makers, is another program with another format. It is read too.

What stands here is from the source of PC/GEOS, which its owner has published under the Apache License, and from 769 documents, 49 of them of version 1. What stands here about the Commodore 64 is from the guide for programmers that the makers published, and from 258 documents. [PROVENANCE.md](../PROVENANCE.md) says which.

On a disc of DOS these files have names like `MY_LETTE.000`: the system keeps the name that its user sees in the file.

## The file

Numbers have the low byte first. A file begins with a head of 256 bytes:

| At | What |
|---|---|
| 0 | `C7 45 C1 53` |
| 4 | The name of the document, 36 bytes |
| 40 | What kind of file: 2 is a document made of blocks |
| 42 | Bits: 0x8000 a model for new documents, 0x4000 and 0x2000 for more users at once, 0x0400 letters have two bytes |
| 44 | The version of the program, four words, and at 52 that of the format, two words: 3 and 0 in all files |
| 56 | Of which program it is: four letters and a word. `WDAT` is GeoWrite |
| 62 | The program that made it, the same way: `WP00` is GeoWrite, `DP00` GeoDraw, `GCAL` GeoCalc, `GFIL` GeoFile |
| 68 | What its user wrote about it, 100 bytes |
| 200 | The day and the time that it was made |
| 204 | A password, 8 bytes. The system has room for it and did not use it when its source was written; it is 0 in all files |

A day is a word with the years since 1980 (7 bits), the month (4) and the day (5); a time has the hour (5), the minute (6) and half the seconds (5).

All after the head is a small memory. **Places are counted from byte 256.** There stand `EB AD`, the length of the list of blocks in two bytes, and its place in four. The list begins with `FB 00`. At 20 is the number of the first block to look at. From 32 on come lines of 12 bytes, one for each block; how far a line is into the list is the number of its block.

| At | What |
|---|---|
| 2 | Odd if the block is there. Others are free, or the block as it was at the last time that the document was saved |
| 3 | 1 if it has chunks, 0x10 if it is packed. That was not seen |
| 6 | Its length, two bytes |
| 8 | Its place, four bytes |

**Chunks.** A block with chunks begins with 16 bytes: at 2 where the list of its chunks is, at 8 its length, at 10 how many chunks there are. The list has a word for the place of each chunk. Where that word stands is the handle of the chunk, by which others name it. Before each chunk stands its length, and that counts its own two bytes.

**Arrays.** An array in a chunk begins with how many elements it has, how long each is, a word that is no matter, and where the first one is. If the length is 0, a list of places comes first, one word for each. Elements that are shared begin with three bytes that say how often they are used; the third one is `FF` if the place is free.

**Arrays over blocks.** The block at the start has, at 18, the handle of an array with lines of 8 bytes: the number of the last element, the length and the block with the elements. The first line is no matter. At 20 is another such block if there are too many lines for one.

## The document

The first block has these words from 16 on: the blocks with the elements for letters, paragraphs, graphics, links and names, the block with the styles, three for what is drawn, the block with what stands beside the text, a number, how many pages there are, and the width and the height of the page in points. At 68 are the day and the time of the last change. Its first chunk is an array of sections, its second one of texts. There is always one text.

A **section** has, after its three bytes:

| At | What |
|---|---|
| 3 | 0x8000 if the numbers of its pages go on from the section before |
| 5 | The number of its first page |
| 7 | How many master pages it has: 2 if they take turns, the first one for the first page |
| 9 | How many columns, at 11 how wide the line between them is, and at 13 how far they are apart |
| 15 | The margins: left, top, right, bottom |
| 23 | The blocks of its master pages |
| 42 | How many pages it has |
| 60 | Its name |

Nearly all lengths are in eighths of a point.

The **text** is an object in the block that the element of the text says at 3. Its chunk 0x1E is the object, and 0x20 an array of 54 bytes for each column that it goes through: how many letters stand there (4 bytes), at 8 the section, and at 10 and 14 how far it is to the right and down. Pages stand below each other.

In the object, the word at 4 says where its second part begins, and 17 bytes further are the places of the letters, of the runs for letters and of the runs for paragraphs. Four bytes after these is a byte with 0x80 if they are arrays over blocks; else they are chunks. At the end stand further places, each behind a word for what it is and the length 6: 0x4803 runs for links, 0x4807 runs for graphics.

A run is where it begins, in three bytes, and the number of an element. It lasts until the next one.

**Letters** are those of the Macintosh from 0x80 on, but `DE` and `DF` are ý and Ý, and `F0` is a sign of the makers. The text ends with a 0.

| Byte | What |
|---|---|
| `09` | A tab |
| `0B` | The section ends |
| `0C` | The column ends, or the page if there is one column |
| `0D` | The paragraph ends. It does at `0B` and `0C` too |
| `19` | Nothing |
| `1A` | A picture or a field, which a run for graphics tells |
| `1B`, `1C`, `1D` | A thin space, one as wide as an n and one as wide as an m |
| `1E`, `1F` | A hyphen where no line may end, and one that shows only there |

## Elements

**Letters**, 38 bytes:

| At | What |
|---|---|
| 3 | The number of the style |
| 5 | The font |
| 7 | The size: a byte for 256ths of a point, a word for points |
| 10 | Bits: 1 a line below, 2 a line through, 4 lowered, 8 raised, 0x10 italic, 0x20 bold, 0x40 only the outline |
| 11 | The color |
| 15 | How much further they are apart, in 256ths of the size; it can be less than 0 |
| 17 | How heavy they are and, at 18, how wide, in percent of the font |
| 19 | More bits: 0x8000 a frame, 0x4000 a button, 0x1000 capitals, 0x0800 small capitals, 0x0400 hidden, 0x0200 a mark of a change, 0x0100 a color behind them |
| 21 | How much of the color is there |
| 24, 28 | The color behind them, and how much of that is there |

A **color** has four bytes. The second says how: 0 the first byte is its number, 1 it is a gray, 3 cyan, magenta and yellow in the bytes 0, 2 and 3, 0x80 red, green and blue there. The numbers are the 16 colors of the first screens, from 0x10 on 16 grays and from 0x28 on 216 mixes of six steps of red, green and blue. **How much** of it is there: 25 all, and each one more a 64th less, to 89 for nothing.

**Fonts** have a number: 0x1000 for the one that is like Times, 0x1200 like Helvetica, 0x1A00 like Courier. The first digit is the maker; the others are the same for the makers 1, 2 and 3.

**Paragraphs**, 72 bytes and 8 for each tab stop:

| At | What |
|---|---|
| 3 | The number of the style |
| 5 | Lines around it: 0x8000 left, 0x4000 above, 0x2000 right, 0x1000 below, 0x0800 double, 0x0400 between paragraphs, 0x0200 a shadow |
| 7 | Their color, at 32 how thick they are, at 33 how far from the text, at 35 how much of the color is there |
| 11 | Bits: the two highest left, right, middle or both sides; 0x2000 on one page with the next, 0x1000 on one page, 0x0800 words may be parted, 0x0200 it starts a column, 0x01C0 a number before it, 0x0020 a large first letter, 0x0010 no line alone |
| 13, 15, 17 | How far from the margins: left, right, and left for the first line |
| 19 | The height of lines in 256ths, or at 21 a height that is always the same |
| 23, 25 | Room above and below |
| 27, 36 | The color behind it, and how much of that is there |
| 31 | How many tab stops it has |
| 41 | How far tab stops are apart after its own |

A **tab stop** has its place, a byte with its kind (0 left, 1 middle, 2 right, 3 at a letter) and what fills the room before it (4 points, 8 a line, 12 bullets), then how much of that is there, how thick the line is that stands there from top to bottom and how far before it, and the letter.

**Styles** have at 3 the style that they are based on, at 13 the bit 0x8000 if they are for letters only, at 17 and 19 the elements for letters and paragraphs, and their name from 21 on.

**Graphics** have at 7 and 9 their width and height in points, and at 11 the kind: 0 a picture, 1 a field. A picture has at 5 the block with an array over blocks of what is drawn, one after the other. A field has at 20 what it shows (0 the page, 1 the page in its section, 2 how many pages, 3 how many in the section, 4 the section, 5 how many sections, 6 when the document was made, 7 when it was changed, 8 now, 9 a time that is in it from 24 on), and at 22 how: numbers as 1, A, a, I or i, or one of 21 ways for days and times.

## Pictures

What is drawn begins with a byte that says what it is: 0 the end, 0x10 to 0x1F the picture is moved, stretched or turned, 0x20 to 0x4F lines, shapes and letters, 0x50 a bitmap, 0x51 one at the last place, 0x54 more rows of it, and from 0x60 on what color and pen come next. A bitmap stands after 7 bytes at 0x50, and after 3 at 0x51 and 0x54:

| At | What |
|---|---|
| 0, 2 | How many dots it is wide and high |
| 4 | How it is packed: 0 not, 1 as PackBits, 2 in a way that was not seen |
| 5 | The three lowest bits: 0 black and white, 1 with 4 bits for a dot, 2 with 8, 3 with 24; then 8 if there is more than these 6 bytes, 0x10 a mask, 0x40 colors of its own |
| 6, 8 | The first row that is here, and how many there are. At 0x50 it is often none, and all come after it |
| 12 | Where the rows begin |
| 14 | Where the colors are, 0 if there are none: how many, and three bytes for each. Without them they are those with a number |
| 16, 18 | How many dots go in an inch |

A row ends at a whole byte. If there is a mask, that of a row stands before the row: a bit for each dot, 0 if the paper shows there.

## Beside the text

What is drawn on pages is a list of objects, some of them in groups. A master page has such a list too. An object begins with what it is of, in two words: 0x3003 and the number of its class, or 0x6000 for those of GeoWrite itself. Its second part, from the place that the word at 4 says, begins with the handle and the block of the next object. At 17 of it is the chunk with its place: the middle, the width and the height, each with 16 bits for the fraction before it, on a page that stands below those before it. At 25 are, for a text, the handle and the block of an object like that of the text, and for a group its first object. A block is told as 0x4000 for the same one, or as 0x7000 and the number of its line in the list of blocks.

A master page has at 26 and 30 the handles and the blocks of the boxes with its header and its footer.

## Version 1

The head is 200 bytes long: `C7 45 CF 53`, at 4 the kind of file, which is 1 for a document of blocks, at 20 and 26 of which program it is and which one made it, at 32 its name and at 68 what its user wrote about it. `EB AD` and the list of blocks come after it. **Places are counted from the begin of the file.** Blocks and chunks are the same. Lengths are in points.

The first block has at 0x1A the list of pages: how many, how long each line is, and the lines, which begin with the block of the page. At 0x1C is one line of what all pages are like; it begins with the width and the height of the paper. At 0x1E is this:

| At | What |
|---|---|
| 2 | 1 if the paper lies on its side |
| 3, 4, 5 | How many columns, how far they are apart, and how wide the line between them is |
| 8 | 1 if the first page is a title, with a header and a footer of its own |
| 10 | The margins: left, top, right, bottom |
| 20, 22, 24 | The blocks with the elements for letters, for paragraphs and for graphics |

**Pages.** Each page has its own header, footer and columns, with their texts. The object 0x22 in the block of the page is the page. In its second part stand its left, upper, right and lower edge, at 13 the handle and the block of the object after it, and at 17 those of the first one in it. The handle is odd if it points back. Objects of the class 13 are the header and the footer, those of the class 12 the columns. All places are 36 points further than on the paper. A paragraph can begin on one page and end on the next one: it ends only where the text says so.

Such an object has at 17 the handles of its text and of its runs for letters, paragraphs, links and graphics, in its own block. Runs begin after 10 bytes: two for where, up to 8000, and two for the element. For letters and graphics that is how far the element is into its chunk; for paragraphs it is the number that the element has at 4.

**Elements** are in the chunk 0x22 of their block, from 6 on, and begin with how often they are used. Those for letters have 18 bytes: at 4 the font, at 6 the size as above, at 9 the same bits, at 10 the color, at 14 how much further letters are apart. Those for paragraphs have 36 bytes, and 4 for each tab stop:

| At | What |
|---|---|
| 4 | Its number |
| 6 | Lines around it: the six highest bits as above; from 0x0080 on three bits for how thick they are, less 1; from 0x0010 on three for how far from the text; from 0x0004 on two for the shadow, or for how far double lines are apart |
| 8 | Their color |
| 12 | The two highest bits: left, right, middle or both sides. The two next ones: tab stops at no place, at each half inch, inch or centimeter |
| 13, 15, 17 | How far from the margins: left, right, and left for the first line |
| 19, 21 | The height of lines in 256ths, or a height that is always the same |
| 23, 25 | Room above and below, in 256ths of a point |
| 27 | The color behind it |
| 31 | How many tab stops it has |

A tab stop has its place, a byte and the letter of its kind: the lowest two bits are the kind, the next two are points or a line before it, then how far the line at the stop is from it, and how thick that is.

A **color** has its number or its red, how, green and blue. How: 0x80 if it has three parts, 0x60 how much of it is there (a quarter, half, three quarters, all), 0x10 nothing at all.

**Graphics** have 58 bytes, at 40 the kind. 3 is a question to the document, at 42: 0x4007 is the number of the page. Pictures are kept in another way than in version 2, and are not read.

## The Commodore 64

GEOS keeps a document on its disks as a list of records, which a file elsewhere cannot have. Programs that copy a document make one file of it, mostly called `.cvt`. It is made of sectors of 254 bytes.

| At | What |
|---|---|
| 0 | What the directory of the disk says of it: at 3 the name, 16 letters and `A0` after it, at 21 a 1 for a file with records, at 22 a 7 for a document of a program |
| 30 | `PRG formatted GEOS file V1.0`, or `SEQ` |
| 252 | From here on places in the sector with facts are counted: at 77 the class, `Write Image V` and `1.1`, `2.0` or `2.1`; at 137 the number of the first page; at 139 the bit 0x80 if the first page has no header and footer; at 140, 142 and 144 how high the header, the footer and the page are; at 160 what its user wrote about it |
| 508 | The list of 127 records, each two bytes: how many sectors, and how many bytes the last one has, and one more. Without a sector there is no record |
| 762 | The records, one after the other, each from the begin of a sector |

The records 0 to 60 are the pages, 61 is the header and 62 the footer, and from 64 on are pictures. In version 1 there is no header and no footer, and 61 to 63 are pages too. A text goes on on the next page as if there were none.

A page is letters, and these bytes. It ends with 0.

| Byte | What | After it |
|---|---|---|
| 9, 13 | A tab, the end of a paragraph | |
| 12 | A new page. The guide says that this is 1, but no file has that | |
| 16 | A picture | Its width in 8 dots, its height in dots (two bytes), its record |
| 17 | A ruler, for all paragraphs from here on | 26 bytes: the left and the right edge, 8 tab stops, where the first line begins, how it is, a color that nothing uses, 2 bytes |
| 23 | How letters look from here on | A word with the font in the 10 highest bits and the size in points in the others; bits: 0x80 underlined, 0x40 bold, 0x20 white on black, 0x10 italic, 8 outline, 4 superscript, 2 subscript |

All places are from the left edge of the page, 80 dots per inch. Heights are 72 dots per inch. A tab stop with the bit 0x8000 is for numbers; those that are not used stand at the right edge. How a paragraph is: the two lowest bits are left, middle, right or both sides; the two next ones are 1 for one and a half lines, and 2 for two. A page of version 1 begins with a ruler without its first byte, 20 bytes long: the edges and the tab stops. There is no other ruler on it.

The page is 480 dots wide, and 640 in version 2.1. That is taken to be in the middle of paper of 8½ by 11 inches, which the file does not name.

**Letters** are ASCII. A German system has `Ä Ö Ü ä ö ü ß` in place of `[ \ ] { | } ~`, and no file says that it is German. It is taken for German if parts of words are in it that German texts have and English ones have not, such as `}ber`.

In the header and the footer, the program puts the number of the page, the date and the time in place of the words `PAGE`, `DATE` and `TIME`; a German one does that with `SEITE`, `DATUM` and `ZEIT`.

**Pictures** begin with their width in 8 dots, one byte, and their height, two bytes. What comes then is packed: first the dots, row by row, then a color for each 8 by 8 of them. A byte up to 127 says how often the next one is there; one from 128 on, that so many bytes less 128 come as they are; one from 221 on, that the part of so many bytes less 220 after the next byte is there as often as that one says. That part is packed in the first two ways itself.

## What is read

| In the file | In the document |
|---|---|
| Text, styles, looks of letters and paragraphs, tabs, lines and colors | The same |
| The fonts that came with the system | Times New Roman, Arial and Courier New. That is told. Others keep their name if it is known |
| Sections, columns, margins, numbers of pages | The same. Columns that their user moved or stretched are as wide as they were, if they are so on all pages of the section. If they stand anywhere on the page, there is one column, and that is told |
| Headers and footers | The same, as wide as their boxes were: mostly wider than the text |
| Master pages that take turns | Headers and footers for odd and for even pages |
| In version 1, headers and footers of each page | Those of the first page; if that is a title, those of the second one for all others |
| Fields | Fields, as Word has them if there is none in the document. Months and days of the week are in English |
| Pictures in the text that are one bitmap | Bitmaps. Dots that the mask leaves out are white |
| Boxes with text | Paragraphs after the text of their page, from top to bottom. That is told |
| Boxes with text on a master page | Paragraphs in the header, or in the footer if they are in the lower half |
| A tab stop with a line | A tab stop, and one that is a line |
| On the Commodore: fonts | The names that the guide has |
| On the Commodore: pictures | Bitmaps in black and white. That is told if they had colors |
| On the Commodore: text after a 0 that is not the end | The same. The files where that is so were damaged by a copy: that is told |
| The name and the remark in the head | The title and the comment |

Told as lost: other pictures, in the text and on pages; what is drawn; links and their targets; numbers before paragraphs, large first letters, shadows; frames around letters, buttons and marks of changes; letters that are made heavier, lighter, wider or narrower; fonts that have no known name.

Not told: the language (it says English in all files, German ones too), and what is only for the screen.

A file with a password is refused. None was found.

A file is taken for this format if its head says that it is a document of GeoWrite, GeoDraw, GeoCalc or GeoFile. The last three are refused, since they are no texts. So are documents of other programs on the Commodore. Whole disks of it (`.d64`) are not opened.
