# Word 3, 4 and 5 for the Macintosh

Word 3 (1987), 4 (1989) and 5 (1991, with 5.1 of 1992) for the Macintosh save files of a format of their own, mostly without an ending in the name. Version 6 has the format of [Word 6 for Windows](word6.md). This library reads these files and
does not write them. `open` makes a document of them as of any .doc, and [doc.md](doc.md) says what becomes of each thing.

There is no description of this format. What stands below was found by looking at 212 files, with the open description of the format of Word 97 beside it, and by looking at what other programs make of them. The sources are in
[PROVENANCE.md](../PROVENANCE.md). The library makes the tables of an old file into those of Word 97 (`crates/doc/src/old/early.rs`, which also reads the related files of [Word 1 and 2 for Windows](winword.md)), so all that comes after reads one format.

## The file

No OLE file: the head, the text, the pages with looks, the pictures and the tables stand one after another. Numbers have their highest byte first. The file has nothing in the resource fork that counts.

| At in Word 4 and 5 | At in Word 3 | What |
|---|---|---|
| 0x00 | 0x00 | `FE 37`; in Word 3 `FE 34`. `FE 32` is [Word 1](macword1.md), which has another format |
| 0x02 | | The version: 0x1C for Word 4, 0x23 for Word 5 |
| 0x0A | | Flags: 0x2000 saved fast |
| 0x14, 0x18 | 0x78, 0x0E | Where the text starts and ends: it starts at 0x100 |
| 0x24 | 0x7C | How many characters the parts of the text have, in four bytes each: the text itself, footnotes, headers and footers |
| 0x40 | 0x1E | Where the tables are, and how long: four bytes and two for each |
| 0xC2 | | Word 5: where the names of the fonts are |
| 0xD4 | | Word 5: where the title of the document is |

The tables, by their number:

| Number | What |
|---|---|
| 0, 1 | Styles: as they are, and as they were when the file was last saved whole |
| 2, 3 | Marks of footnotes in the text, and where the text of each starts |
| 4 | Sections, with where in the file stands what they say |
| 8 | Where each header and footer starts |
| 9, 10 | The pages with looks of characters and of paragraphs |
| 12 | Which fonts the file uses, by their numbers |
| 15 | Settings |
| 18 (14 in Word 3) | The pieces of the text, if it was saved fast |

A table by places is made as in Word 97: places of four bytes, one more than there are things, and then what is said of each. Not read: the layout that Word last had (5), names for entries of glossaries (6, 7), the settings of the printer (13), its name
(16) and the place of the window (17).

**Pieces.** First come rows of changes, each with a byte 1 and its length in two bytes; then a byte 2, the length of the table in two bytes, and the table. Of each piece it says two bytes that do not matter, where it is in the file, and in two bytes what
is changed for the whole piece: the number of a row if the highest bit is on, or else a code in seven bits and what it is changed to in eight.

**The names of fonts** (Word 5): how many there are, and for each a zero in two bytes, its number, and its name with the length before it. Word 3 and 4 say only the number. That is the Macintosh's own, for which there is a list
([in the library](../crates/packing/src/mac_font.rs)); a number that no list has is told.

**The title** (Word 5): the length of all in two bytes, and then the title, the subject, the author, the version and the words to look for, each with its length before it.

## Text

One byte for each character, in the character set of its font. These have a meaning of their own:

| Character | What |
|---|---|
| 0x07 | The end of a cell, and of a row |
| 0x09, 0x0B, 0x0C, 0x0D, 0x0E | Tab, end of a line, of a page or section, of a paragraph, of a column |
| 0x1E, 0x1F | Hyphen where no line ends, and one that shows only there |
| 0x0A | Nothing of Word's own; text that came from another system ends lines with it, and so it does here |
| 0x06 | The begin of a formula. Its text is kept as it stands and that is told |
| 0x11 to 0x14 | ⌘, ✓, ◆ and an apple, as in the font of the menus |

And with the bit for special characters (below): 0x01 a picture, 0x02 the number of the page, 0x03 the date, 0x04 the time, 0x05 the number of a footnote, 0x1D the date with a short month. Others occur, and are told as lost.

A footnote whose mark has no such bit has a mark that somebody typed, as in later versions.

## Looks

A page with looks has 512 bytes, in Word 3 128. The last one says how many entries there are. Before the entries come the places in the file where each starts and ends, and a byte for each that says where in the page is what is said of it: in units
of two bytes, in Word 3 of one. Zero is nothing.

**Characters.** After a byte with the length comes a row of bytes that ends where all the others are zero:

| Byte | What |
|---|---|
| 0 | From the highest bit on: bold, italic, struck through, outlined, shadowed, small capitals, capitals, hidden. **A bit turns over what the style says**, so bold in a bold style is not bold |
| 1 | What of the rest is said: 0x40 a special character, 0x20 colour, 0x10 font, 0x08 size, 0x04 line below, 0x02 place, 0x01 spacing |
| 2, 3 | The number of the font |
| 4 | The size in half points |
| 5 | How far it is raised or lowered, in half points |
| 6 | How much wider or closer the letters stand, in sixteenths of a point |
| 7 | In the upper half the colour (black, blue, cyan, green, magenta, red, yellow, white), in the lower one twice the kind of line below (none, one line, below words, double, dotted) |
| 8 to 11 | Where the picture is |

**Text that says no font and no size is New York of 12 points.** Word's own heights of lines, which it keeps with the paragraphs, show it.

**Paragraphs.** Half the length in a byte (in Word 3 the length), the style in a byte, six bytes on the height of the lines (in Word 3 two), and then changes: a code of one byte with its operand. In styles the same stands without the place in a page.

The codes come in the order of those of Word 97. Take the lowest nine bits of a code of Word 97, and add:

| For | Add | Such as |
|---|---|---|
| Paragraphs | 2 | 0x2403, alignment: 0x05 |
| Lines around paragraphs | -6 | 0x6424, the line above: 0x1E |
| Characters, from bold on | 7 | 0x0835, bold: 0x3C |
| Sections | 0x6C | 0x3009, how a section starts: 0x75 |
| Rows of tables, up to 0x99 | 0x92 | 0x9407, the height of a row: 0x99 |

Not so, or with another operand than in Word 97:

- 0x38 is the ground of a paragraph and 0x9A that of each cell of a row: how dark it is, in hundredths of a percent.
- 0x46 is size and place together, 0x4A size and 0x4C place in one byte, 0x49 one of the eight colours.
- A kind of tab stop has its bits the other way round, and the one byte that says where a frame stands too.
- A line has two bytes: three bits for the width of a second line, three for the room between the two, three for the width of the first, where 6 is dotted and 7 as thin as the printer can, five for the room to the text, and one for a shadow.
- 0x98 are the cells of a row. Each has ten bytes, two for whether it is joined with the one before it and four lines.
- Rows also have the lines of some cells (0x9D, 0xA3), cells that come or go (0x9E, 0x9F), a width (0xA0) and cells that are joined or no longer so (0xA1, 0xA2), in the words of 0xD620 to 0x5625.
- 0x4E, 0x50 and 0x53 have their length before the operand. They say what looks were there before, and change nothing.

**In Word 3** the codes for characters are 0x1E lower and those for sections 0x3F. There are no tables with cells. The line around a paragraph is said in two codes: 0x0A what it is like (one line, a thick one, two, with a shadow) and 0x0B where
(1 above, 2 below, 15 all around, 16 at the left).

**Styles.** How many styles there are that are not Word's own, in two bytes. Then three lists, each with its length in two bytes, of names, looks of characters and changes of paragraphs; each item has its length in a byte before it, and 255 is no item.
Then in pairs of bytes the style after it and the one it is made of, where 222 is none. The first items are Word's own, and count down: the item before the first of the others is 255. These are 247 to 255 for headings, 246 and 245 for footnotes and their
marks, 244 for headers and 243 for footers, 242 for the numbers of pages, 241 for those of lines, 234 to 240 for the index, 225 to 233 for contents, 224 for PostScript. The usual style is 0.

## Pages

The size of the paper and the margins are in the settings, for the whole document: the height, the width, the margins at the top, the left, the bottom and the right, the room for binding and the distance of usual tab stops, in two bytes each. At 16
stand bits: 0x80 for headers of their own on even pages. At 18 is how footnotes are numbered, and at 20 the number of the first page.

What a section says are changes, with their length in one byte before them: columns, how it starts, the number of the page, lines with numbers. In code 0x80 a bit for each header and footer that it has: the headers of even and of odd pages, their
footers, and the header and the footer of the first page. The texts stand in the table in that order, only those that are there. In two files a text is there that no section names: it is taken as the header of all pages.

## Pictures

Where the character says there stands: the length of all, two bytes, the rectangle to show, the length of what follows, two bytes, two more, the rectangle of the picture itself, and the picture as QuickDraw has it, without the 512 bytes that it has in a
file of its own. If the first rectangle is smaller than the second one, the picture is cut off there.

## On what this rests

On 212 files of others, on 2026-12-29: 25 of Word 3, 52 of Word 4 and 135 of Word 5, of which 95 were there to begin with and 117 were found on discs of the 1990s when the reading was done. All are read, 184 of them without a loss. What is lost, and told: the names of fonts whose number no list has
(19 files), frames that stand at a place of their own, which become plain paragraphs (5), and formulas, of which the text is kept (4). One file is damaged.

- **Words:** beside the text that LibreOffice 26.2 makes of them, 195 have the same words. The others were looked at: footnotes that LibreOffice leaves out, hyphens at the ends of lines, dates of today, formulas, and letters in fonts of signs.
- **Looks:** of the first 95, letter by letter beside LibreOffice, 27 are the same in everything. The differences of the others were looked at in the bytes: there the file says what this library gives. LibreOffice gives text that says no size or font
  that of the text before it, makes text bold that the bits turn back, and leaves out 36 points of the margins at the right and at the bottom.
- **Beside WriteNow 4,** which read 15 of these files on a Macintosh and saved them: the fonts, the sizes and the looks of all letters are the same.

- **Written:** all 212 in the twelve formats that this library writes. As .doc, .docx, OpenDocument text, RTF, WordPerfect and WriteNow they have all their words when they are read again; the others have no place for some characters. The .docx
  files are as the schemas of the standard want them.
- **Damage:** 6,360 damaged copies did no harm.
- **Pages** were not compared: LibreOffice gives other fonts and margins than the files say (see above), so that its pages are no measure.

Not tested: Word itself. What bits 0x40 of the settings mean (no single lines at the ends of pages) and the codes for grounds are read from the files alone; no other program at hand shows a ground of a paragraph.
