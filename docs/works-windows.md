# Microsoft Works for DOS and for Windows

This library reads the documents of the word processor of Works, and does not write them. They come in two formats that have nothing in common: that of Works 1 to 3 for DOS and 2 to 4 for Windows (`docmeleon_works::pc`), and that of Works 5
and later for Windows (`docmeleon_works::windows`). Those of the Macintosh are a third, in [works.md](works.md).

There is no open description of either. What stands below was found by looking at 1054 documents, and by making small files with one value changed and seeing what LibreOffice shows of them. For a few numbers Microsoft's descriptions of
other programs were a help, because they turned out to be the same ones. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## What is a file of Works

Numbers have their lowest byte first.

| Program | How it is known |
|---|---|
| 1 to 3 for DOS, 2 for Windows | `01 FE` at the start, and behind it the number of the program |
| 3 and 4 for Windows | An OLE file with a stream `MN0` that starts with `04 FE` or `06 FE` |
| 5 and later for Windows | An OLE file with a stream `CONTENTS` that starts with `CHNKINK ` or `CHNKWKS ` |

The number of the program is 0 for DOS 1, 1 for DOS 2, from 0x0D31 on for DOS 3, from 0x4722 on for Windows 2, from 0x4DA1 on for Windows 3 and from 0x5375 on for Windows 4. Converters of others wrote numbers of their own.

Spreadsheets and databases are known too, and `open` says of them that there is no text in them (`Error::NoText`). Up to Works 4 they are records of a number, a length and data, and the first three say which it is: 0 or 0xFF with 0x0404 in
it for a spreadsheet, 0x5420 or 0x54FF for a database, and then 0x5405 with the number of the program. A spreadsheet of Works 6 and later is an OLE file with the streams `WksSSWorkBook` and `Workbook`.

## DOS 1 to 3, and Windows 2 to 4

A head of 256 bytes, the text, and what is said of it.

| Place | What |
|---|---|
| 0x14 | How far tab stops are from each other where a paragraph has none, in twips, as all lengths here |
| 0x1A, 0x1E | Where the paragraphs of the header and that of the footer start, or −1. They stand before the text |
| 0x22, 0x26 | Where the text starts and ends |
| 0x2E, 0x34 | The lists of the pages that say how letters and paragraphs look |
| 0x3A, 0x40 | The header and the footer as one line each. They do not count if there are paragraphs for them |
| 0x4C, 0x52 | Where the marks of notes are, and where their texts start, behind the main text |
| 0x5E | The fonts: a code, the family in the upper half of a byte, the length of the name, and the name |
| 0x64 to 0x6A | The margins at the top, the bottom, the left and the right |
| 0x6C, 0x6E, 0x70 | How high and how wide the paper is; the number of the first page |
| 0x72, 0x74 | 1 if the first page has no header, or no footer |
| 0x76, 0x78 | How far the header and the footer are from the edge |
| 0x80 | Pictures and objects |

A list is said with four bytes for its place and two for its length. Of the charts (0x46) and the bookmarks (0x58) only the place is known.

In the line of a header `&` and a letter is a code: l, c and r for what stands at the left, in the middle and at the right, p for the number of the page, d and n for the date, t for the time, f for the name of the file.

A page has 128 bytes: places in the file (four bytes each), then for each stretch between two of them where in the page its bytes are, and in the last byte how many stretches there are. 0 says that nothing is out of the ordinary.

**Letters** have eight bytes at most: 1 bold, 2 italic, 4 struck through; which of the others hold (0x02 the letter is a code of Works, 0x08 font, 0x10 size, 0x20 underlined, 0x40 raised, 0x80 colour); the font; 0x20 for a line under them;
the size in half points; raised if above zero, lowered if below; one that means nothing; and the colour. Text that says nothing has 12 points, and the font with code 0: all 130 files for Windows with such letters have that code among their
fonts, and of the 518 others only four do.

**Paragraphs** have three bytes that are 0, and then codes with their values.

| Code | What |
|---|---|
| 05 | Alignment: 0 left, 1 in the middle, 2 right, 3 both |
| 07, 08 | Lines stay together; it stays with the next one |
| 09, 0A to 0D, 18 | The kind of line around it; whether it is above, below, left and right; its colour from Windows 3 on. Before, the colour is in the upper half of the kind |
| 0E, 10 | It has a bullet; the size of that |
| 0F | Tab stops: a length, how many are taken away and where, how many there are, where, and a byte each: the kind in two bits (left, in the middle, right, decimal) and from the fourth on what fills the room |
| 11 to 14 | From the right, from the left, the same once more on top of that, the first line |
| 15, 16, 17 | The height of a line (240 is one), the room above, the room below |
| 19 to 1B | Two colours and how they are mixed |

**Codes of Works in the text:** 2 the page number, 3 the date, 4 the time, 5 the name of the file, 6 the mark of a note, 7 a picture or an object. As plain text 0B is a line break, 0C a page break, 11 a hyphen and 12 a space where no line
ends, and 1F a hyphen that shows only there.

**Pictures and objects** have entries of 36 bytes: the kind (4 in the lowest four bits for an object), the size as it was and as it is, and where the data is. It is a metafile, an object of OLE 1 in Windows 2, and later `MO` and a number:
then the object is the storage `MatOST/MatadorObject` with that number, and what it looks like is in its stream `OlePres000`.

**The character set** is not said. It is that of DOS (437, and 850 in Windows 2), and that of Windows from 3 on. A text for DOS with more Russian letters of code page 866 than Latin ones is taken for Russian: that is a guess.

## Windows 5 and later

The stream `CONTENTS` starts with eight letters and two numbers: 4 and 7 after `CHNKINK `, 4 and 8 after `CHNKWKS `. Greeting cards of the same time have 4 and 6. They are put together the same way but say their values in another, and are
not read (`Error::UnsupportedVersion`).

At 0x18 is a list of the parts, in blocks: 0x1F8, how many entries there are, where the next block is (−1 for none), and the entries. An entry has its own length (24, or more if a name stands behind it), four letters, a number, 1, four
letters more, and where the part is and how long.

| Part | What |
|---|---|
| `TEXT` | All texts after each other, two bytes for a character |
| `STRS` | How long each text is, and what it is: 1 the main one, 5 that of a table or a box, 6 the header, 7 the footer |
| `FDPC`, `FDPP` | Pages of 512 bytes: how letters and paragraphs look |
| `STSH` | 0: the names of the styles. 1: how their letters and paragraphs look |
| `FONT` | The names of the fonts, and their families |
| `DOP ` | The page |
| `FRAM` | What stands on pages by itself |
| `EOBJ` | What stands in a text, by its place there |
| `TCD ` | Where the cells of a table end in its text |
| `MCLD` | How the cells of tables look |
| `PICT` | Pictures |
| `BMKT`, `IBGF`, `BDR `, `FRCD` | Bookmarks, the picture behind the pages, borders made of small pictures, and notes of the program on its own templates. They are not read |

**Values.** Nearly all is said with blocks: a length of four bytes, and values with a number and a kind. In its upper half the kind says how long the value is: 0 nothing (it is a yes if 8 is in it), 1 two bytes, 2 four bytes, 8 a length and
as many bytes, which are often a block again. 0x2A is the name of a part and its number. Of a value of two bytes without 8 in its kind only the first byte means something. Lengths are in EMU, 914,400 to an inch.

In the lists `STRS`, `EOBJ` and `TOKN` a value that is not said is as in the entry before.

| Letters | | Paragraphs | |
|---|---|---|---|
| 00 | Something else than text: 2 an object, 5 a field, 6 a place to fill in | 04 | Alignment: 0 left, 1 right, 2 in the middle, 3 both |
| 02, 03, 04, 05 | Bold, italic, outlined, with a shadow | 0C, 0D, 0E | The first line, from the left, from the right |
| 0C, 0F | The size; 1 raised, 2 lowered | 12, 13 | The room above and below |
| 10, 13, 14 | Struck through, small capitals, capitals | 14, 15 | The list, and the number of this item if it is not 1 |
| 12, 18, 1B | The language; from which size on letters are kerned; the room between them | 03 | The bullet is a sign of Wingdings |
| 16, 17 | Embossed, engraved (told as lost) | 18, 19 | It stays with the next one; the style |
| 1E | The line under it, with the numbers of Word | 1E to 22 | On which sides a line is, its colour, kind, width and distance |
| 22, 23 | The field: −1 the page number, −4 the date, −5 the time; how a date is shown | 23 to 25 | Two colours and how they are mixed, with the numbers of Word |
| 24 | The fonts for kinds of script. The first is that of Latin letters | 32 | Tab stops |
| 2E | The colour. A highest byte that is not 0 says that there is none | 34 | The height of a line: 1,219,200 is one |

What is not said is as in the style of the paragraph, and what the style does not say is as in the first style, which is `Normal`. Styles of the program's own have no name but a number, below zero, and those are Word's.

Not known are 2D of letters, 17, 1D and 2A of paragraphs, and 2C of cells. The first four are told as lost where they are.

A list has in its lower half what counts (2 numbers, 3 and 4 letters, 5 and 6 Roman numbers) and in the upper half what stands around it (0 a bracket behind it, 1 brackets around it, 2 a full stop, 3 nothing). These are the numbers that
Microsoft's *Text Object Model* has for lists. A number from 0x21 on is the sign of a bullet.

**Frames** (`FRAM`) have at 0 the page, at 1 the kind, at 4 to 7 the place and the size. The kinds are 3 a picture, 6 the header, 7 the footer, 8 an object, 9 a box with text, 12 a table, and 4 one that only gives a page its name. The
number of the text is at 0x18. A table has its columns at 0x2C, its rows at 0x2D and the number of its looks at 0x2A. An object or a table has at 0x11 the number that the text has for it in `EOBJ`.

**Pictures** are metafiles, 20 bytes behind `MEF4` or 12 behind `META`. An object is a storage `Object` and a number, with what it looks like in `OlePres000`, or a stream `CONTENTS` that is a metafile with a head of 22 bytes, or a JPEG or a
newer metafile with one of 36. Cards have two more kinds. `UWAOleObjData` has words that are drawn as a picture: `WordArt `, then the words and the name of the font, each with its length first. `UPicOleObjData` stands for a picture of the
program's own collection: in nearly all of them there is only a green rectangle, the same in each.

## What becomes of it in a document

- **What stands on the page by itself** becomes paragraphs: before the text if it is on the first page, and after it if not, from top to bottom. That is told. Cards consist of nothing else.
- **Words that are drawn as a picture** become text in their font, and that is told.
- **Pictures of the program's own collection** are not in the files. That they are missing is told.
- **Objects** of other programs become the picture that they show, and that is told. So does a table in Works 3 and 4, which is a spreadsheet put into the text: its words are in the picture, and no longer in the text.
- **A place to fill in** of a template, which has a `#` in the text, is left out, and told.
- **The picture behind the pages, borders made of small pictures, bookmarks and embossed letters** are left out, and told. How a date is written is told too: it becomes a plain date.
- **Fonts of the programs for DOS** have only the number that a printer gave them. They become Courier, and that is told if there is more than one.
- **Colours of a paragraph** up to Works 4 are mixed in a way that is not known. They are left out, and told.
- **Room above and below** a paragraph of Works 5 and later is taken as it is said. LibreOffice shows five sixths of it.

## On what this rests

On 1054 documents, without doubles, on 2026-12-29: 26 of DOS 1, 82 of DOS 2, 24 of DOS 3, 288 of Windows 2, 201 of Windows 3, 103 of Windows 4, and 330 of the later format (211 `CHNKINK `, 119 `CHNKWKS `). Of those last ones only 18 are
documents that somebody wrote; the others are the templates of Works and cards that came with it. The numbers below count doubles too, 1156 files.

- **Read:** all of them.
- **Written:** as .docx, .doc and .rtf all of them come back with the same text. As .odt and WordPerfect some have a page break, a tab or a sign that is said in another way there. The letters are the same, but WordPerfect gets capitals
  where only the look makes them so.
- **Damage:** 20,928 damaged copies of them and of databases did no harm.
- **Other files:** 142 spreadsheets and databases of Works were looked at, and are known as such.
- **Without a loss:** 645 of the 784 files of the older format, but only 15 of the 372 of the later one, because cards and templates consist of boxes, pictures and places to fill in.
- **Words:** beside the text that LibreOffice makes of 1150 of the files themselves, 1075 have the same words, and 15 have all of them and more: the words that are drawn, which LibreOffice leaves out. Of all its words 99.5% are there. Most
  others are in tables that are spreadsheets. Left out of this are three Russian texts, which LibreOffice reads with the character set of the West.
- **Looks:** the same documents as .docx, opened by LibreOffice, were set beside what it makes of the files itself: 79,351 paragraphs of the older format, and 3,614 of the later one. In the older one they are the same but for the font of
  letters that name none, where LibreOffice takes Times New Roman, for the fonts of DOS, of which it knows some names by their numbers, for indents to the left of the margin, which it leaves out, and for some bold text behind tables. In the
  later one LibreOffice passes over most of what styles say, and mixes colours that are whole here with white.

Not tested: Works itself. No file of the later format has a note, so it is not known where that would stand.
