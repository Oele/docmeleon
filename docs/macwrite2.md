# MacWrite II

What a document of MacWrite II is made of, Claris' word processor of 1989 for the Macintosh, and what this library makes of it. It shares its name with MacWrite 1 to 5 (see [macwrite.md](macwrite.md)), and nothing of their
format. [MacWrite Pro](macwritepro.md) has a format of its own again.

There is no open description of the format. What follows was worked out from documents of the time, from what WriteNow and LibreOffice make of them, and from files in which one value was changed. The sources are in
[PROVENANCE.md](../PROVENANCE.md). Places are in bytes from the start of the block or the entry; numbers are big-endian; a *length* is in points, in four bytes of which the last two are behind the point.

## Blocks and chains

A file is a row of blocks of 256 bytes, counted from 1. All but the text itself stands in chains of blocks. The last two bytes of a block name the next one of its chain, with 0 at the end. A negative number names a row: the
block with that number, without the sign, starts with how many blocks there are that follow each other, and only the last of them ends with the number of a next one.

The first two blocks are the head. The tables of the document are the chain from block 3 on.

`is_macwrite2` looks at the first four bytes, the size of the paper and the start of block 3: data of games starts with the same four bytes.

## The head

| Place | What |
|---|---|
| 0x00 | 0x002E, twice |
| 0x04 | The Print Manager's print record, 120 bytes. Often there is anything in it |
| 0x7E | Flags. 0x0400: the first page has no header and footer. Of the others 0x8000 stands in files without a list of fonts; the rest is not known |
| 0x86 | 1 if left and right pages differ. It is not needed, as the pages show it |
| 0x94 | How many pages there are |
| 0x96, 0x9A | The height and the width of the paper, as lengths, each 2.5 points too much |
| 0x9E, 0xA2, 0xA6, 0xAA | The margins at the top, the bottom, the left and the right, each half a point too much |
| 0xAE, 0xB0 | How many columns there are, and the length between them |
| 0xCA | The number of the first page. It can be 0 |

## The tables

They follow each other in their chain. A *part* is a table with its length before it, in four bytes.

1. The fonts, a part: how many, and for each its number and two texts with their length in a byte before them, its name and that for a PostScript printer. The number is the one that other tables use. The part can be empty, and so can a name; then
   the number is one that every Macintosh has. 0xFFFE is the number of a font that the Macintosh did not have.
2. Four bytes that are 0.
3. How many looks have a name, in two bytes, and 42 bytes for each: the name in 34, and then font, size, style and colour, two bytes each. They are those that the user has put in the Style menu, and nothing in the text refers to them.
4. The looks of characters, a part with 10 bytes for each: how often it is used, the font, the size in quarters of a point (0 is that of the system's font, 12 points), the style, a byte for the colour, and 0x64.
5. The rulers of paragraphs, a part with 202 bytes for each.
6. The pages.

### The style and the colour of characters

| Bit | Look | Bit | Look |
|---|---|---|---|
| 0x0001 | Bold | 0x0100 | Small and high, as the mark of a note |
| 0x0002 | Italic | 0x0200 | A line through it |
| 0x0004 | Underlined | 0x0400 | All capitals |
| 0x0008 | Outline | 0x0800 | Small capitals |
| 0x0010 | Shadow | 0x1000 | Words underlined |
| 0x0020 | Higher, in its own size | 0x2000 | Underlined twice |
| 0x0040 | Lower, in its own size | 0x4000 | All small letters |
| 0x0080 | On a space or a hyphen: the line does not end here | 0x8000 | Not known |

The colours are 0 white, 1 black, 2 red, 3 green, 4 blue, 5 cyan, 6 magenta and 7 yellow.

### A ruler

| Place | What |
|---|---|
| 0 | How often it is used. An entry with 0 is free, with anything in it |
| 2 | Left (0), in the middle (1), right (2) or both (3) |
| 4, 5 | Lines together; together with the next paragraph |
| 6, 10, 14 | The left edge, the first line from there, and the right edge from that of the column |
| 18, 22, 26 | The room from line to line, above and below, as lengths |
| 30, 34, 38 | What those three are in: 0 points, −1 lines. From line to line 0 lines is single, and 0.5 one and a half. In points it is the least there is: in one document a header with 16 points between its lines is 2 points higher where one of them is in 14 points |
| 42 | Twenty tab stops of 8 bytes, of which the first with the place −1 ends the list. Behind it stands anything |

A tab stop has the kind (0 left, 1 in the middle, 2 right, 3 at a character), the character that fills the room before it (a space for none), its place from the left edge of the column as a length, and the character for kind 3. Where there is no stop, there is one every half inch.

## The pages

First there are two that show how right and left pages are, then all that the document has. Each page is:

- a head of 11 bytes: 4 with 0, its number in two bytes (1 and 2 for the first two; older files have 0 everywhere), 0xFF, a byte with anything, and three with 0;
- its frames, with a byte before each: 1 before the first, 0 before the others;
- 2.

A frame:

| Place | What |
|---|---|
| 0 | 3 if it has a text; 0xFD for the place of the main text in the first two pages |
| 26 | The block where the text begins; in a frame that goes on with the text of a page before it, which one of them it is |
| 28, 36 | The top, the left, the bottom and the right in points, two bytes each, and then what is behind the point of each |
| 44 | The first character that it has, in three bytes |

It is 78 bytes long if a text begins in it, 75 if it goes on with one, and 90 if it has none.

The first frame of a page is that of the main text. On the first two pages the others are the header and the footer, by where they stand; on other pages they are notes. If the second page has no header or footer, that of the first one is on all pages.
MacWrite II goes by where a page is in the document: the first page is a right one, whatever its number.

## A text

The chain of a text has:

1. how long it is, in four bytes;
2. its blocks, a part with 4 bytes for each: the number of the block, and how many characters are in it;
3. its looks, a part with 6 bytes for each stretch: the number of the look, and how many characters have it, in four bytes;
4. its rulers, in the same way, one for each paragraph;
5. the characters that stand for something else, a part with 8 bytes for each: the character, how many characters it is from the one before it, in three bytes, and a value;
6. for each picture 62 bytes, the last picture first: the block where its chain begins and its length, four bytes each, and its top, left, bottom and right in points. Its chain has the length again and a QuickDraw picture. If the user has cut something off, that picture has a smaller frame than it was made with; whatever shows it has to leave out the rest.

The characters are those of the Macintosh, and these:

| Code | What |
|---|---|
| 0x02 | The number of the page |
| 0x03 | The number of the note, in its own text |
| 0x04 | A picture, which is scaled to the size that the text gives |
| 0x05 | A note |
| 0x07 | A new line |
| 0x0B, 0x0C | A new column, a new page. They end the paragraph too |
| 0x0D | The end of a paragraph |
| 0x15 to 0x19 | The date, probably each in another form |
| 0x1A | The time |
| 0x1F | A hyphen that shows only at the end of a line |

A date whose value is not 0 is one that does not change: the value is then the moment, in seconds from the start of 1904. One document has it.

## What this library makes of it

- **Looks:** the font and the size that most of the text has are those of the document, and the others say where they differ. The colours are those of the Macintosh's screen. Letters that stand higher or lower go up or down by a third of their
  size; how far MacWrite II moves them is not known. All small letters are left as they are, and that is told. The looks with a name become styles that nothing uses.
- **Fonts:** one without a name is known by its number, or becomes Geneva, and that is told. Text in Symbol and Zapf Dingbats keeps its codes, at U+F000 and up.
- **Paragraphs:** a break is no paragraph by itself; the next one starts the page or the column. Room above and below in lines becomes 1.2 times the size of the letters for each line, and that is told.
- **Tabs** at another character than a point or a comma, and room filled with another character than those that documents of today have, become the nearest thing, and that is told.
- **Pages:** header and footer make the margins as large as they are high. If the document's first page has an even number, the headers of left and right pages change places, as a document of today goes by the number.
- **Notes** have only their order in common with their marks: the first mark is that of the first text.
- **A date that does not change** becomes text, as 1991-09-17, and that is told. Others are fields.
- **Damage:** what is there is read, and that something is not whole is told. If the pages cannot be read, the longest text is the document.

The library does not write this format.

## On what this rests

On 269 different documents from discs of the early 1990s, with 3.5 million characters, 2,064 pages and 970 pictures, on 2026-12-29. All are read, and in all of them each table ends where its length says. 258 have no loss at all; the others have room above or below in lines (6), a font that is
not known (3), a picture without anything in it, and a date that does not change. 99 have a header or a footer, 23 a first page without them, 3 others on left pages, 5 have notes, 20 have columns, and 21 have no list of fonts.

- **WriteNow** 4.0.2 opened four of them itself. Its files have the same words, paragraphs, spaces and tabs, the same looks, and the same note; it left out one empty paragraph at the end of a text.
- **LibreOffice** 26.2 has the same words in all, but for three things: it shows the date of today where a date stands, it turns letters in fonts of signs into other characters, and it leaves out hyphens for the end of a line. It leaves out the paper, the margins, the number of the first page, some tabs and some empty paragraphs, which WriteNow has.
- **Letter by letter** LibreOffice has the same looks for the 2.6 million letters and digits, apart from the shades of colours, and but that it underlines words with their spaces, has no outlines, and has another size in places of two documents.
- **Three documents name the looks of their own words.** Two are samples of a maker of translators, with text such as "Outline is converted" in that look: bold, italic, underlined once and twice, a line through it, outline, shadow, higher and lower, red, green, blue and cyan, left, right and in the
  middle. The third is Claris' own demonstration of MacWrite II, which speaks of a style "Headline" in the menu, of a footnote, and of left, centred and right tabs, and has them.
- **Its own pages:** where MacWrite II began a page in the middle of a paragraph in Times, Helvetica or Courier, that is the start of a line in this library's .docx in LibreOffice in 55 of 96 cases, and in 34 of the others such a line starts at most two words from there. So the widths are right. Its lines were less high than those of today:
  65 lines of Times in 12 points were 783 points, so that a document has some more pages now.
- **Written** as .docx all are as the schemas of the standard want them. 33,240 damaged copies did no harm.

What each bit of a style and each colour is, was also seen in LibreOffice with files in which only that was changed.

Not known or not seen: what the other flags mean; where the document says that its notes stand at its end, or that they are not numbered, both of which MacWrite II offers; two notes on one page; left pages without a header where right pages have one; tab stops at another character than a point or a comma; the capitals of 0x0800 and 0x4000 in a document.

Not tested: MacWrite II itself.
