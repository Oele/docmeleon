# StarWriter

What a document of StarWriter is made of, the word processor of Star Division's StarOffice (`.sdw`, and `.vor` for a template), and what this library makes of it. It reads the files of StarOffice 3, 4 and 5 (1995 to 2001), and those of StarWriter 2 from before StarOffice, which are of [another kind](#starwriter-2). StarOffice 6 and later write files of yet another kind, `.sxw`.

No description of the format was used: neither the source of StarOffice's descendants, nor what others wrote about it. What follows was worked out from 863 documents and templates of the time (788 without the copies), and by changing copies of them, or making small files, and looking at what LibreOffice 26.2 then shows.
What is marked with *probably* was seen in few files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

All numbers have their lowest byte first. Lengths are in twips, 20 to a point, unless something else is said. "Words" are letters with their number before them in two bytes. "Version 3, 4 and 5" are those of StarOffice.

## The file

A file is an OLE file with these streams:

| Stream | What |
|---|---|
| `StarWriterDocument` | The text |
| `SfxStyleSheets` | The styles of characters and paragraphs |
| `SwPageStyleSheets` | The styles of pages, with their headers and footers |
| `SwNumRules` | The numberings, in version 5 only |
| `SfxDocumentInfo` | What the document says of itself |
| `EmbeddedPictures/Pic…` | A picture, for each |
| `Obj…/…` | An object of another program, for each |
| `DrawingLayer` | Drawings in the text. Not read |

A file with `StarCalcDocument`, `StarDrawDocument`, `StarDrawDocument3`, `StarMathDocument` or `StarChartDocument` instead is of another program of StarOffice: it is known, and refused as a file without text.

`StarWriterDocument`, `SwPageStyleSheets` and `SwNumRules` begin with a head of 54 bytes:

| At | What |
|---|---|
| 0 | `SW3HDR`, `SW4HDR` or `SW5HDR`, and a byte 0 |
| 7 | 0x2E, how much comes after the first eight bytes |
| 8 | The version |
| 10 | Bits; 8 says that the file has a password. Such a file is refused |
| 0x2C | The set of characters |
| 0x2E | Date and time |

The sets are numbered in a way of StarOffice's own: 1 is that of Windows, 2 that of the Macintosh, 3 to 8 are 437, 850, 860, 861, 863 and 865, 10 is for fonts with signs, 13 and 33 are 1250, 16 and 34 are 1251, 18 and 35 are 1253, 19 and 37 are 1255, 20 and 36 are 1254. The others are in `letters.rs`; all were seen by giving LibreOffice a file with all letters and another number each time.

### Records

After the head come records: a letter, the length in three bytes with these four counted, and what is in it. A record within another is made in the same way.

Most begin with a byte of which the lower four bits say how many bytes of a fixed kind come after it; the higher bits say what is among those. After them comes the rest, which may be more records. `S`, `F`, `n`, `I`, `O`, `Y`, `K`, `B` and `!` have no such byte. `Z` ends the stream.

In `StarWriterDocument`:

| Record | What |
|---|---|
| `!` | The names that the others mean by their place: the set, the number of names, and each as a number and words |
| `0` | How headings are numbered. In version 5 it is in `SwNumRules` |
| `1`, `4` | Footnotes and endnotes: the kind of number is at 8, or at 2 in version 5 |
| `d` | How much there is: tables, pictures, objects, pages, paragraphs, words, letters |
| `Y` | A kind of field: 1 for one of the user, with the place of its name and what it shows |
| `a` | Bookmarks, each a `B` with a number and its name |
| `F` | Frames that stand on a page |
| `N` | The text: how many nodes there are, and these |
| `C`, `J`, `U`, `j`, `5`, `6`, `7`, `$`, `W`, `8`, `u` | What the program was, the printer, how the lines were broken, and what is not known. Not read |

## The text

The nodes of a text are paragraphs (`T`), tables (`E`), parts with a name (`I`), pictures (`G`), objects (`O`), and `i` with a number of which the meaning is not known.

### Paragraphs

`T` has the place of the name of its style among the names, a level if bit 0x10 says so, and in version 4 and 5 two bytes FF FE. Then come the words of the paragraph, and records:

| Record | What |
|---|---|
| `S` | Attributes of the paragraph |
| `A` | An attribute of a stretch of letters |
| `l`, `o` | A frame, or a drawing, that stands beside the paragraph |
| `K` | A place with a name: a kind, of which bit 1 says that it ends, the number of the name, and the letter |
| `R` | A numbering that begins here, before version 5 |
| `3` | The level and the number, in version 5 |
| `w` | Words that are spelt wrong. Not read |

In the words, tab and new line are 9 and 10. FF stands for something that an attribute has: a field, a note, a frame. An index mark has such a letter too.

### Attributes

`A` has a number, the version of its form, the letter where it begins if bit 0x10 says so, and the one before which it ends with bit 0x20; and what it says.

| Number | What | In a document |
|---|---|---|
| 1000 | 1 capitals, 4 small capitals, 2 and 3 others | 1 and 4; the others are lost |
| 1002 | Colour: a number of sixteen, or with 0x8000 three parts of two bytes | the same; black is told as no colour |
| 1003, 100C | Outline, shadow | the same |
| 1004 | Struck through: 1 with one line, 2 with two | the same |
| 1005 | Size in percents and how much higher, in percents of the size; more than 100 is as the program likes | super- or subscript; or raised, if the size is 100 |
| 1006 | Font: family, pitch, set, name, style | The name before the first `;` |
| 1007 | Size | the same |
| 1008 | Room between letters | the same |
| 1009 | Language, by its number in Windows | the same |
| 100A | 1, 2 slanted | italic |
| 100D | Line below: 1 one, 2 two, 3 dotted, 5 and further of other kinds | the same, or the nearest |
| 100E | Weight: 5 as usual, 8 bold | from 7 on bold |
| 100F | Line below and through words only | the line below; the other is lost |
| 1014 | Colour behind | the same |
| 2000 | Link: address, and target | a link |
| 2002 | A place with a name for cross-references | a bookmark |
| 2003 | Index mark | lost |
| 2004 | Style of characters | the same |
| 3000 | Field, see below | |
| 3001 | Frame that hangs at a letter | a picture in the line, or its text after the paragraph |
| 3002 | Note: a number, its own mark, and a text | footnote |
| 3003, 3004 | Soft hyphen, hard space | the same |
| 4000 | Height of lines: percents, leading, height, and which of them counts | the same; leading nearly |
| 4001 | 0 left, 1 right, 2 justified, 3 centred | the same |
| 4002, 4003, 4004 | May be split over pages; lines that stay together | the same |
| 4005 | Tab stops: how many, and of each the place, the kind (0 left, 1 right, 2 centred, 3 decimal, 4 there by itself) and two letters, for decimals and to fill | the same |
| 4006, 4007 | Hyphenation, large first letter | the first; the other is lost |
| 4009 | The name of its numbering, in version 5 | see below |
| 5003 | Left, right and first line, each with percents; and the left edge again | the same |
| 5004 | Above and below | the same |
| 5005 | New pages with another style, and the first number | a section |
| 5006 | 1 a new column, 4 a new page | the same |
| 5011 | Colour behind | the same; pictures and patterns are lost |
| 5012 | Lines around it, each with its side, colour and width; and the room in them | the same |
| 5016 | Stays with the next | the same |

**Tab stops are counted from the left edge of the paragraph**, not from that of the text, and may be before it. They are changed into places from the edge of the text here.

### Numbers before paragraphs

A numbering is a number of levels, their numbers, and an `n` for each: words before and behind, a font, more words, the kind of number (0 `A`, 1 `a`, 2 `I`, 3 `i`, 4 `1`, 5 none, 6 a sign, 8 a picture), the sign, how many levels are shown, where it begins, the left edge, how much further the first line begins, and the font again.
A level that is as the program had it at first is not in the file: it is `1.`, 283 further in for each level. What stands behind a sign is stored but not shown.

Before version 5 a paragraph has its level by itself. A level with 0x20 has no number, and with 0xC8 it is no part of a list. A record `R` with a numbering says that numbers begin here again. In version 5 the attribute 4009 names the numbering, and the record `3` has the level and the numbers of all levels up to it.
The edges of a numbering are stored in the paragraph too, and those are the ones that count.

Headings have their level in their style. LibreOffice does not show their numbers in files of version 3 and 4. Where such a file has a table of contents, the numbers stand in that, so this library shows them.

### Fields

A field has its kind, its format (two bytes, or four in version 5), and what belongs to it:

| Kind | What | In a document |
|---|---|---|
| 0, C, 10, 17, 19 | From a database, a hidden text, the time, a result, changed | what it showed |
| 1 | Of the user | what it showed |
| 4, 5 | Date and time of today | the same |
| 6 | Number of the page | the same; of the page before or after nearly so |
| 9 | How many pages, words and letters | the same; of tables and the like lost |
| B | Counted in the text, as figures are | `SEQ` |
| F, 24 | A date that stays | as day.month.year |
| 1E | From the address of the user: which part, and what it showed in version 5 only | what it showed, or lost |
| 21 | Link | the same |
| 22 | Somebody has to write something here | the hint between `<` and `>` |
| others | | lost |

### Tables

`E` has a format `f` and lines `L`; a line has a format and boxes `t`; a box has a format and a text `N`, or lines of boxes again. How wide a box is, is its part of the sum in its line. The format of a table has its width, or FFFF for that of the text, its edges, and its place in the attribute 500F.
Formats that boxes have in common are stored once: with a number before version 5; and in version 5 bit 0x40 says that others have it too, and with bit 0x20 stands the number of one of those, counted from 0.

Lines beside each other in boxes become rows, with cells that go down over them. If they do not end at the same height, this is told as a table that is not wholly the same. Formulas are lost; their results are there.

### Frames, pictures and objects

A frame has a size (5001), a place (500E, 500F), what it hangs at (5010: 0 a paragraph, 1 stands as a letter, 2 a page and its number, 4 a letter), and a text (5007).
A document has no such frames: what is in them stands between the paragraphs, near where it hung, and that is told. Those of a page come where that page is known to begin, and else at the end. A picture that stands as a letter stays in its line.

`G` has the name of a picture and the name of its file. In its stream an older form has 44 bytes before the picture, of which the first say what it is: 1 a bitmap, 2 a drawing of StarOffice's own. A newer form begins with `GRF5`, and has the file that was put in as it was after `NAT5`. GIF, JPEG, PNG, TIFF, metafiles and bitmaps of Windows are read; bitmaps can be packed in a way of StarOffice's own ("SD" for the way of packing, then three lengths and data for zlib).
**Drawings of StarOffice's own (`VCLMTF` and the older `SVGDI`) are lost**, as are drawings in the text, with the words that are in them. Of an object of another program the picture stays, if the file has one as OLE keeps it; few do.

## Styles

`SfxStyleSheets` has a list of attributes, each with a number; and the styles, each with its name, that of the one it is based on, that of the one after it, the family (1 characters, 2 paragraphs), and attributes, by their number in the list or in full. After them comes the level of a heading, 9 or more for none. There are two forms, that of version 3 and one for later versions, which has tables of where things are.
The attributes are numbered in one row there. Those of characters begin at 1; those of paragraphs at 1C, 23 or 37, and those of frames at 24, 2E or 4C, by the version of the list. For attributes for which no style says anything the list has what the document has: font, size, how far tab stops are apart. LibreOffice does not look at that font.

`SwPageStyleSheets` has names, and a `P` with a `p` for each style: its name, that of the pages after it, the kind of its numbers, where it is used (1 left, 2 right pages; 0x40 and 0x80 say that header and footer are the same on both), and two sets of attributes, for right and for left pages: size, edges, header (5008), footer (5009), columns (5015).
A style of which the next is another becomes a section with a first page of its own. Header and footer have a size: 1 an exact height, 2 the least, 0 any; **the room to the text is in that height**. LibreOffice does not look at these heights in older files.

## What a file says of itself

`SfxDocumentInfo` has words with its own name, three bytes, the set, two bytes; three times a name of up to 31 letters with date and time: who made it, changed it and printed it; the title and the subject in 63 letters, a comment in 255, and keywords in 127. All fields have that length, whatever is in them.

## StarWriter 2

Before StarOffice, StarWriter had files of its own kind. Those that were found are from about 1995, with the letters of Windows, of the Macintosh, or of code page 850. They say the same things in other words, and this library rewrites them as a file of version 5 and reads that.
LibreOffice does not open them. What their numbers mean was found with files of which there is a later copy, with the same text, in the form above; and with the counts of pages and words that they have.

They begin with `SWG2`, and the version, 0x0205 to 0x0207. From 0x375 on they are records: **a number of one byte**, the length in three bytes with these four counted, and what is in it. A record with number 0 and nothing in it is no end. Lengths have three bytes and may be negative. Words are a record `1A`.

| Record | What |
|---|---|
| `06` | The set of characters, in the second byte |
| `02` | Twice: a name; and how many frames stand on pages, and these |
| `04` | First how much there is: tables, pictures, objects, pages and paragraphs in two bytes each, words and letters in three. After the styles the text |
| `28`, `29` | How headings are numbered; how many other numberings there are, and a `2B` for each |
| `05` | What holds for all: a format of each kind |
| `13` | How many styles there are, and a `16` for each |
| `19` | How many styles of pages there are, and a `12` for each |
| `01`, `17`, `18`, `2F`, `31`, `33`, `35` | Of what machine it is, the printer, the line above notes, how the lines were broken, formats that nothing uses, the names of fields. Not read |

A **format** is a record with a head `34` (two numbers of two bytes, of which the second is its own), a name, and a set `1C`: how many attributes there are, and each as a record by itself. `0B` has what is around a paragraph or a frame, `0A` letters, and `09` a paragraph.

A **style** has a head `34` (the level of a heading or C9; the number of the style that it is based on, and that of the one after it, both counted from 1), a name, and the three formats.
A **page style** has a name, a head (the place of the next one counted from 0, the kind of number, where it is used), and the formats `08` for right pages and `07` for left ones.

A **text** has two bytes, the number of its nodes, and these:

| Node | What |
|---|---|
| `0F` | A paragraph |
| `24` | A table: a byte, how many lines, how many boxes, the number of its format, and that; then lines `25`, each with the number of its format and how many boxes there are; and boxes `26`, each with the number of its format, how many lines, and a text `04` or lines |
| `10` | A picture: in `1D` its name and that of its filter, and then the same as in a stream of a later version |
| `11` | An object. Lost |
| `2D` | A table of contents, with its text in `04` |
| `32` | A piece of text to put in elsewhere, with two names and its nodes |

A **paragraph** has a byte with bits, and for each bit two bytes: 1 the number of its style, 2, 4 and 8 those of its formats `0B`, `0A` and `09`; and with 0x10 a level and the number of a numbering, counted from 0. **A format is there only where it is used first.** After them come the text; `1B` with the attributes of stretches (how many, and of each the first letter, the one after the last, and a record); frames `0C`; and `1F`, places with names, which are not read.

The width of a box is a part of 7FFFFFFF, which is the whole table, and stands where others have their height.

What the attributes mean; those of formats and of stretches have other numbers:

| In a format | In a stretch | What |
|---|---|---|
| 40 | | Capitals |
| 42, 43 | 61, 62 | Colour in three parts of two bytes; outline |
| 44 | 63 | Struck through: the letter to do it with, and whether it is. *Probably* |
| 46, 47 | 64, 65 | Font: family, pitch, set, name; size |
| 49 | 81 | Higher or lower. Nothing in the files is |
| 4A, 4C, 4E | 67, 69, 6B | Language; 3 slanted; shadow, *probably* |
| 4F, 50 | 6C, 6D | Line below; weight: 4 as usual, 6 bold |
| | 88 | A field: its kind, a byte, its format, a byte, and what a later version has too, with words as records |
| | 8A, 8B, 8C, 8D | Index mark, soft hyphen, note, hard space |
| A0 | | Height of lines: a number and what it is divided by, the rule, leading, height |
| A2, A3, A4, A5 | | Alignment, may be split, lines that stay together |
| A6, A7, A8 | | Tab stops, hyphenation, large first letter |
| D1 | | Size |
| D2 | | A new page: 1 before it, 2 after it |
| D7, D8 | | Left, right and first line; above and below |
| D9, DA, DB | | Text, header, footer |
| E0, E1, E3 | | Places, and what it hangs at: 1 a page |
| E4, E5, E6 | | Colour behind, lines around it, shadow |
| E7, E9, EA | | Page style by its name, stays with the next, columns |

The numbers in them mean what they do in later versions, but for those that are said here. 6E and 87 in stretches are not known. In some page styles with columns a byte differs that may stand for a line between them; it is not read.

## Files for DOS

StarWriter 5 and 6 for DOS have files of text that begin with `.\\\ WRITER 6 \\\`. They are known, and refused as a version that is not read.

## What is not known, or not sure

- What stands as `i` among the nodes, and in the records `5`, `6`, `7`, `8`, `u` and `$`.
- Notes at the end of a document: no file has any, so nobody knows here how they differ.
- How the date fields were shown: that is a number in the file, of a list that is not known.
- How letters of the font StarBats look: they stay codes of a font with signs.
- The very first files of version 3, with `DocumentContents` one storage further in: of the two copies of one that were found, tables are not read.

## Evidence

1,707 OLE files with the extensions `.sdw` and `.vor` were tried. All 863 that have a text of StarWriter 3 to 5 open (788 of them differ from each other). One with a password is refused, and so are 72 of other programs of StarOffice. The rest is of programs of others.

Set beside LibreOffice's reading of 861 of them, which has 291,473 words, paragraph by paragraph:

- 952 of its words are missing here. Nearly all are in drawings, or are LibreOffice's own: the current user's name, a new count of the letters, signs. 3,759 words are here only: what database fields and those with the address of the user showed, and dates.
- 25,986 paragraphs with text were found on both sides. In these the edges at the left and in lists are the same in all; the first line differs in 4, alignment in 16, the room below in 43, line height in 22, lines around it in 10. Tab stops differ in 92, of which most are stops that LibreOffice writes out by itself.
- 3,737 paragraphs with text are here and 2,711 there without a partner. 1,517 of them have the same text in another order; most of the others are lines with fields, which show something else. Their looks were not compared, nor were empty paragraphs.
- The names of styles could not be compared: LibreOffice's files have only two, for text and for tables. Numbers of headings and lists differ in 504 paragraphs of 18 files. 230 of them are in five files with the same headings and no table of contents, so there nothing confirms the numbers that are shown here.
- Letters: size differs in 9 paragraphs, colour in 1, bold, italic and the like in 257, of which 215 are in two files; the font in 822, all where only the list of the document has it.
- 901 tables on both sides but in 3 files, with 24,461 cells: the rows and cells are the same but in 2 files. The widths differ in 207 tables: there LibreOffice makes all columns as wide as each other.

All 153 files of StarWriter 2 that were tried open (151 of them differ). No program is there to compare with, but:

- A tool of its own, which only takes the text out of the records, finds 40,737 words in the main texts. All but 4 are in what the library reads.
- Of 151 the file says how many pages there are. Made into a `.docx` file and laid out by LibreOffice, 75 have as many pages, 64 one more, and 12 more than that; none has less. What stands beside the text in the file stands in it there, which takes more room.
- 1,168 paragraphs have the same text as one in a later copy of the file. Many of those copies were changed, so what differs was looked at by eye.
