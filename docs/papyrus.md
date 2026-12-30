# Papyrus

What a document of Papyrus is made of, a word processor of R.O.M. logicware for the Atari ST and later for OS/2, Windows and the Mac, and what this library makes of it. It reads them and writes none.

We know of no published description. What stands here was worked out from 400 documents of versions 2 to 8.2, among them the manuals of the program itself. What is marked with *probably* rests on few of them. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file starts with `PAP1`, the version of the program that wrote it (two bytes, the highest first: 8027 is 8.027) and the oldest version that can read it. From 4.0 on two letters follow: `LL` if the highest byte of a number is first in the rest of the file, and `BB` if the lowest one is. Older files have the highest one first. Then come blocks: a name of four letters, a length in four bytes, and the data.

| Block | What |
|---|---|
| `OBJC` | The objects on the pages, and the text in them |
| `RTAG` | The styles |
| `FONT` | The fonts; in files before 4.0 this is `EFNT` |
| `FRM ` | The paper |
| `PAGS`, `PAGN` | The pages, and the number of the first one; before 4.0 both are in `PAGS` |
| `DPIC` | The pictures |
| All others | How the program and the printer were set, colours at hand, and who wrote it |

**Numbers.** Many numbers are of any length: seven bits in each byte, the highest first, and the bit 80 says that more follow. They are called *long numbers* here. Lengths are in 320ths of a point, places on a page in 90ths of an inch.

**Pages.** `PAGS` has how many pages there are and how many of them are master pages. For each page: how many objects are on it, and the numbers of the master pages for it if its number is even and if it is odd. Page 0 has what lies beside the paper. The master pages come next, and then those of the text. The objects in `OBJC` have the order of the pages, so that their counts say on which page each is.

**Objects.** `OBJC` is a row of records, each with its length before it as a long number: an object, and then the lines of text in it. Nothing says which of the two a record is; an object has its own length in it, or zeros where a line cannot have them. A shape that is no rectangle has its corners behind it. Here are the places in an object from 4.0 on; in files before 4.0 they are others, with the same meaning.

| At | What |
|---|---|
| 0 | What it is: 1 a rectangle, 3 text, 4 a picture, 5 a line, 6 an ellipse |
| 18 | What it is filled with |
| 28 | Its number, by which others name it |
| 36, 3C | Its left upper and its right lower corner. Each is a place from the left (two bytes and a fraction of one byte) and one from the top (a byte, and a number of two bytes: together 16 bits and a fraction of one byte) |
| 42 | In a picture: its number in `DPIC`, and what of it is shown, in dots: from where, and how wide and high less one |
| 43 | In text: 81 the text itself, 80 where that goes on pages with this master page, 82 footnotes, 1 a header, 2 a footer, 3 a cell, others text that stands on its own |
| 74 | In text: the frame before it whose text goes on in it |
| 68, 6A | In a cell: the room beside its text and above it |
| 78, 7A | In a cell: how many columns and rows more it takes |
| 80 | In a cell: which sides have a line: 1 right, 2 below, 4 left, 8 above. The lines follow in this order, eight bytes each, also if they are not there: the width, a kind, the colour |

**Lines.** A line has its bits, its height, how far its letters go up and down, how much room is left in it, and one long number more for each of the bits 100 to 800. Then come letters and codes. The bit 80 begins a paragraph. The lowest three bits say how a line ends: 0 with the paragraph, 1 at a space, which is not in the line, 2 and 3 without one, 4 with a line break, 6 with the text, 7 with a new page or a new column. Lines with the bits 100 or 200 stand beside an object and may have no text.

**Letters** are Unicode from 4.0 on, as long numbers. Older files have a byte for each, those of the Atari, and behind the ones from 80 on another byte. `1B` is a hyphen that shows only at the end of a line, `1C` a tab, `1D` a place where a line may end, `1E` a space, and `20` one where no line ends.

**Codes** below 20 hold for the letters behind them. A long number follows.

| Code | What |
|---|---|
| 1 | The size |
| 3, 4 | Bits that begin and end: 1 bold, 2 light, 4 italic, 8 underlined, 10 outline, 20 shadow, 40 superscript, 80 subscript, 200 struck through, 400 small capitals |
| 5 | How much higher they are, or lower: fourteen bits with a sign |
| 6 | The colour |
| 9 | The font; before 4.0 it is `D`, with one byte |
| C | Whether they are a link (2) or the target of one (1) |
| D | Whether they are what a formula comes to |
| 13 | Their style, counted from 1 |
| 14 | The language: 1 German, 4 English |

A byte 0 comes before all others. Codes below 60 have a long number behind them, those from 60 on a length and so many bytes.

| Code | What |
|---|---|
| 21 | 0 left, 1 justified, 2 centred, 3 right |
| 24 | The style of the paragraph |
| 40, 20 | The height of its lines in 320ths of the size of the letters, or as a length if the second one is not 0 |
| 41, 42, 43 | The first line, the left side, the right side |
| 45, 46 | The room above and below |
| 56 | The colour behind the letters |
| 60 | Tab stops: how many, and a long number for each: the place in 21 bits, and above it 8 centred, 10 right, 40 at a sign (which follows), 100 filled (three bytes follow; the first is 11 to 13 for lines and 31 to 33 for dots). Before 4.0 nothing follows |
| 80 | An object has its place here: its number |
| 82 | An entry of the index: a byte, a byte, the entry, and what it stands under |
| 83 | A row of a table, see below |
| 84, 85 | A link: four bytes, the file or the address, the target. The target of one: four bytes, its name |
| 86 | Letters for a page of the web |
| 87 | A formula |
| 88, 89 | A comment; text that was deleted |
| A0, AA | The number of the page; how many pages there are |
| A1, A2 | A footnote, and the start of its text. Both begin with its number among all notes |
| A3 | A field of a form letter: four bytes and its name |
| A4, A8 | The date; the name of the file |
| A9 | The number or the sign of a paragraph: four bytes, a bit for the level as in a style, how it looks beyond the paragraph, its letters |

What a code sets holds from there on, through all lines and frames that the text goes through. A frame on its own, a cell too, begins with letters of 10 points and lines of 1.4 times that. The text says all that its styles say once more, so that it can be read without them.

**Tables.** A row is a paragraph with nothing but a code 83: its height, how far it is from the left (both four bytes), how many columns there are, which row it is, two bytes, how many bytes follow, and four bytes for each column: the number of the cell. With the bit 40000000 another cell takes this column, from the left or from above, and four bytes of nothing follow.

**Styles.** `RTAG` has how many there are. From 4.0 on a style that is not there is one byte 0. All others have 25 bytes and three parts with their length in a byte before them: the name, how its paragraphs are numbered, and codes as in a line. At 4 is whether it is for paragraphs, and at D are bits for the level of a heading: 2 is the first level, 4 the second. Those from 400 on are for the numbers of pictures, of tables and of lists.

**Colours** are numbers up to 15, or 1000000 and more: red, green and blue in one byte each. Of the numbers a manual shows that 4 is blue, 6 red and 15 green. 0 and 1 are black. We do not know the others.

**Paper.** `FRM ` has two bytes, the name of the paper, its width and its height. Its last two bytes are 1 if it lies on its side.

**Pictures.** `DPIC` has 16 bytes, the number of pictures and one more, and for each a length, 120 bytes in which its width and height are at 62, the bytes of the picture, and the name of its file. In most files these bytes are not there: the picture is only in its own file. Those that are there are mostly PNG, or bitmaps of GEM.

## What is read

| In the file | In the document |
|---|---|
| Text, tabs, breaks, spaces and hyphens | The same |
| Looks, paragraphs, tab stops | The same |
| Styles | The same. Before 4.0 only their names |
| Numbers and signs of paragraphs | Labels with what they showed |
| Tables | The same, with joined cells, lines and fills |
| Footnotes | The same |
| Master pages | Margins, columns, headers and footers. Pages with others begin a new section. If only the first page has others and the text goes on over its end, it has a header and a footer of its own |
| Text on its own | Paragraphs behind the one that it has its place in, or that begins last on its page |
| Pictures in the file | The same, in the line. Bitmaps of GEM become those of Windows |
| Links, targets, page numbers, date, name of the file, fields of form letters, entries of the index | Links, bookmarks and fields |

Told as lost: pictures that are only in their own files, or of a kind that nobody else knows; lines, boxes and ellipses; that a text or a picture stood elsewhere on its page; what is beside the paper; what the first page has of its own beyond header and footer; colours that we do not know; formulas (what they came to is there); comments and deleted text; codes that we do not know; damaged parts.

Not told: objects on master pages that no page has; the names of papers and master pages; how lists were numbered; how the program and the printer were set.

A file is taken for one of Papyrus if it starts with `PAP1`, a version, and `LL` or `BB` if it is one of 4.0 or later.
