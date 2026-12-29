# MacWrite Pro

What a document of MacWrite Pro 1.0 and 1.5 is made of, Claris' word processor of 1993 for the Macintosh, and what this library makes of it. The format is not that of [MacWrite II](macwrite2.md), but it is built in the same way, and the
looks of characters have the same bits.

There is no open description of the format. What follows was worked out from documents of the time, from what LibreOffice makes of them, and from files in which one value was changed. The sources are in [PROVENANCE.md](../PROVENANCE.md).
Places are in bytes from the start of the block or the entry; numbers are big-endian; a *length* is in points, in four bytes of which the last two are behind the point.

## Blocks and chains

A file is a row of blocks of 256 bytes, counted from 1. All but the text itself stands in chains of blocks. The last four bytes of a block are the number of the next one of its chain, with 0 at the end. A negative number names a row: the
block with that number, without the sign, starts with how many blocks there are that follow each other, in four bytes, and only the last of them ends with the number of a next one.

The first two blocks are the head. The tables and the frames of the document are the chain from block 3 on.

`is_macwritepro` looks at the first four bytes and at the sixteen from 0xD2 on, which are the same in all documents. Files of other programs start with the same four.

## The head

| Place | What |
|---|---|
| 0x00 | 0x0004, twice |
| 0x04 | The Print Manager's print record, 120 bytes |
| 0x84 | Flags. 0x0800: left and right pages differ. The rest is not known |
| 0x94, 0x98 | The height and the width of the paper, as lengths |
| 0x9C, 0xA0, 0xA4, 0xA8 | The margins at the top, the bottom, the left and the right. Where left and right pages differ, these are those of a right page |
| 0xC0, 0xC4 | Two dates, in seconds from the start of 1904 |
| 0xD2 | `00 09 00 01 05 05 05 06 01 04 01 4D 50 04 04 06` |

Two pages can stand beside each other on one sheet. Then the width is that of the sheet, and the left margin that of the page in its right half: it is more than half of the width.

## The tables

They follow each other in their chain. A *part* is a table with its length before it, in four bytes; a length of −1 says that there is none.

1. The styles of paragraphs, a part with 262 bytes for each. The first one is "Default".
2. The styles of characters, a part with 66 bytes for each.
3. Two bytes and a part of 8. Not known.
4. The fonts, a part: how many, and for each its number and its name with the length in a byte before it. It can be empty; then the numbers are those that every Macintosh has.
5. How many of what follows, in two bytes, and for each two bytes with a number (10000 or 11000) and a part. Not known.
6. The looks of characters, a part with 20 bytes for each.
7. The rulers of paragraphs, a part with 192 bytes for each.
8. A section that others are made from, a part of 216 bytes.
9. The sections, a part with 216 bytes for each.
10. Two names of persons, each with its length in two bytes before it; whose they are is not known. Then 28 bytes, of which the first four say how often the document was saved, a name of a folder in the same way, and 8 bytes with 0.
11. The headers and footers, and then the pages: see below.

### A look

| Place | What |
|---|---|
| 0 | How often it is used |
| 2, 4 | The number of the font; the size in quarters of a point |
| 6 | The style, four bytes. The bits are those of [MacWrite II](macwrite2.md), from 0x0001 for bold to 0x4000 for all small letters |
| 10, 11 | The number of the colour; 0x64 |
| 12 | The language, by the number that the Macintosh has for a country: 0 is English of the United States. −1 and −2 are none |
| 14 | The number of its style, or −1 |
| 16 | Room between the letters, in hundredths of their size |
| 18 | 0 |

There are 81 colours. 0 is white, 1 black, 2 to 8 shades of grey, and from 9 on they go from dark to light; the list is in the source of the reader. 255 is black too.

### A ruler

| Place | What |
|---|---|
| 0 | How often it is used |
| 2, 6, 10 | The left edge, the first line from there, and the right edge from that of the column |
| 14, 18, 22 | The room from line to line, above and below, as lengths |
| 26, 27, 28 | What those three are in: 0 points, 0xFF lines. From line to line 0 lines is single, and 0.5 one and a half. In points it is the least there is: higher letters get more |
| 29 | In the two lowest bits left (0), in the middle (1), right (2) or both (3). 0x40: together with the next paragraph. 0x80: its lines together |
| 30 | Twenty tab stops of 8 bytes, as those of MacWrite II |
| 190 | The number of its style, or −1 |

### Styles

A style for paragraphs has its name in 0x20 bytes with the length in the first, at 0x22 the number of the style that it was made from and at 0x24 that of the one for the next paragraph (−1 for none), at 0x2A a ruler and at 0xF2 a look, both without how
often they are used and without a style. All in them holds, also what is the same in the style that it was made from. A paragraph has its style's number in its ruler, and all that it looks like in its own ruler and looks.

A style for characters has its name in the same way, the style that it was made from at 0x22, and a look at 0x30. In that a font, a size or a style of −1, the colour 255, the language −2 and room between letters of −1000 say nothing. At 0x28 stands what the program
uses it for: 1 and 2 for the marks of notes, 4 to 8 for tables of contents.

### A section

| Place | What |
|---|---|
| 0 | How many characters it has. All but the last one end with the character 0x0E |
| 8 | 1 if it starts on the same page, 2 on the next one, 3 on a left and 4 on a right page |
| 0x0A | What the numbers of its pages look like: 1 for 1, 2, 3; 2 and 3 are others |
| 0x0C | 1 if the numbers of its pages do not go on from the section before |
| 0x0D | 1 in what the program itself made as a table of contents, as it seems |
| 0x0E | The number of its first page. It can be 0 |
| 0x10 | 1 if its first page has no header and footer |
| 0x12 | 0 if each column has a width of its own |
| 0x14, 0x16 | How many columns there are, and the length between them |
| 0x1A | For each column its left and its right edge from the left margin |
| 0xC8, 0xCC | The numbers of the frames with the header and the footer of left pages, or 0 |
| 0xD0, 0xD4 | Those of right pages. Without left and right pages they are the same |

## The frames

Everything on a page stands in a frame, the main text too. Frames stand in lists: first one with the headers and footers, then one for each page. Before each frame stands in two bytes how much deeper it is than the one before: 1 if it stands in that one, 0 if beside it,
−1 and less for one further out. 0x7FFF ends the list. A frame has its length in four bytes, and then six bytes more than that:

| Place | What |
|---|---|
| 2 | What it is: 4 a text, 5 the main text, 6 a header or a footer, 7 a note, 8 a picture, 10000 a table, 10100 a cell, 11000 a remark that somebody stuck on the page |
| 6 | Its top, left, bottom and right, from those of the paper, as lengths |
| 22 | How far its contents are from its edges, in the same order |
| 38 | Flags. 0x80000000: it stands in the line of text, as a letter. 0x20000000: a character of a text stands for it |
| 42 | The block where its text or its picture begins, or 0 |
| 46 | Its number |
| 64, 66 | The colour behind it, and the pattern in which: 1 is none, 2 all of it |
| 68, 70, 72, 74 | The line around it: its colour, its pattern (1 is none), how thick it is and of which kind |

Lines are 1 none, 2 a quarter of a point, 3 one point, 4 two points, 5 four points thick; the kind is 1 one line, 2 two, 3 and 4 a thin and a thick one.

- **The main text** has a frame on each page, the first of its list. That of the first page has the block of the whole text. On the others the first character that stands there is at 84. At 76 is the number of the frame that goes on with the text; on the last page it is 0, and what stands behind
  that page means nothing.
- **A picture** has at 78 its own top, left, bottom and right within the frame, so that the frame can show a part of it, and at 110 its length. Its chain is a part with a QuickDraw picture.
- **A table** has at 84 how many rows it has, and at 86 how many columns. Its cells are the frames in it, row by row.
- **A cell** ends with 56 bytes: for its top, left, bottom and right a line of 10 bytes, as at 68 and with the number of the side behind it; the first and the last row and the first and the last column that it is in, counted from 1; flags, of which 0x0800 says that somebody made it higher; and a height.

Headers and footers stand within the margins, and the text between them.

## A text

The chain of a text has:

1. how long it is, in four bytes;
2. its blocks, a part with 6 bytes for each: the number of the block in four, and how many characters are in it;
3. its looks, a part with 6 bytes for each stretch: the number of the look, and how many characters have it, in four bytes;
4. its rulers, in the same way, one for each paragraph;
5. what each character 0x00 stands for, a part with 10 bytes for each: a kind and a byte more, how many characters it is from the one before it, and a value, four bytes each.

| Kind | What |
|---|---|
| 1 | The number of the page |
| 2 | A note; the value is the number of its frame |
| 3 | The number of the note, in its own text |
| 4 | A frame; the value is its number |
| 6, 7 | The date, the time. The value says in which form |
| 8 | The name of the document |
| 9 | How often it was saved |
| 10 | Probably the number of the section |

Of the other characters below 0x20 a text has these, and else it is that of the Macintosh:

| Code | What |
|---|---|
| 0x09, 0x0A | A tab, a new line |
| 0x0B, 0x0C | A new column, a new page. They end the paragraph too. Where there is one column, both start a page |
| 0x0D | The end of a paragraph |
| 0x0E | The end of a section |
| 0x1F | A hyphen that shows only at the end of a line |

## What this library makes of it

- **Looks:** as with [MacWrite II](macwrite2.md). "Default" is what holds where nothing else is said, and styles, paragraphs and characters say where they differ. Room between letters becomes a length. A language that the reader does not know is left out, and that is told.
- **Paragraphs, tabs and fonts:** as with MacWrite II.
- **Sections:** page numbers of kind 3 become i, ii, iii, and that is told; those of other kinds stay 1, 2, 3, and that too. If the document's first page has an even number, the headers of left and right pages change places.
- **Tables** become tables, with cells that go over rows and columns, lines and colours. A thin and a thick line become two of the same.
- **Pictures** that stand in a line of text stay there. The document has only what the frame shows of them.
- **What stands beside the text** becomes paragraphs of its own, as a document of this library has no places on a page: first the frames in the upper half of a page, then its text, then the other frames. That is told, and that lines and colours around texts and pictures are left out.
  A text that hangs on a character comes after the paragraph with that character.
- **Remarks** on the page are left out, and that is told. So are the two names, and empty frames, with which people drew lines and boxes.
- **The date and the time** become fields, the name of the document one that Word fills in, and how often it was saved becomes text; all that is told.
- **Damage:** what is there is read, and that something is not whole is told. If the pages cannot be read, the longest text is the document.

The library does not write this format.

## On what this rests

On 320 different documents, most of 1993 to 1996, with 3.0 million characters, 1,608 pages, 691 pictures, 27 tables, 609 frames with a text beside or in the main one, and 15 notes, on 2026-12-29. All are read. Two are damaged; in the others each table ends where its length
says, the stretches of looks and rulers are as long as the text, and each page starts behind the one before it. Of 179 nothing is lost but the two names. 84 have a header or a footer, 33 more than one section, 94 columns, 10 left and right pages, 168 styles for
paragraphs beside the first one, 40 use styles for characters.

- **LibreOffice** 26.2 has the same words in all but 35: it shows the remarks among the text (19), the date of today where a date stands (13), turns letters in fonts of signs into other characters (2), and does not read one of the damaged ones, of which this library finds most of the text.
  Frames stand elsewhere in its order. A new line within a paragraph starts another paragraph there.
- **Letter by letter** it has the same looks for the 2.3 million letters and digits: size, bold, italic, lines, capitals, colour, place and the room between them, and the same edges, tabs, alignment and room between lines in 31,657 paragraphs. It has no outlines in three documents, does not know French,
  leaves out the edges of some paragraphs in cells, and takes 10 points for each line of room above and below, whatever the size of the letters.
- **One document names the looks of its own words**, with text such as "Outline is translated" in that look: italic, shadow, outline, higher and lower, and colours.
- **Its own pages:** the room for the text is the same as that of the program's own frame on the first page of all whole documents. Each break that starts a page here is where the program started one: 591 of 591. Where it began a page in the middle of a paragraph in Times, Helvetica or
  Courier, that is the start of a line in this library's .docx in LibreOffice in 39 of 76 cases, and in 30 of the others such a line starts at most 12 letters from there. Of the 215 documents with more than one page 69 have as many pages there, 3 have one less, 42 one more, 64 two more and 37 more than that: its fonts are not those of the time.
- **That room in points is the least** between two lines is seen in headers, which are as high as their text: one with a line of 5 points for letters of 10 is as high as the same one without.
- **Written** as .docx all are as the schemas of the standard want them. 108,800 damaged copies did no harm.

What each bit of a style, each colour and most kinds of characters 0x00 are, was also seen in LibreOffice with files in which only that was changed.

Not known or not seen: what the other flags mean; the forms of the date; how page numbers of the kinds 2 and 3 look: that 3 is i, ii, iii is a guess, as it stands in what comes before the first page 1; where the document says that notes stand at the end of a section, which MacWrite Pro offers;
a text that goes on from one frame into another; patterns in colours and lines; tab stops at another character than a point or a comma.

Not tested: MacWrite Pro itself.
