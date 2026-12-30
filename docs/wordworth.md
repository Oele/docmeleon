# Wordworth

What a document of Wordworth is made of, a word processor of Digita for the Amiga (from about 1991 on) and later for Windows, and what this library makes of it. It reads them and writes none.

We know of no published description. What stands here was worked out from 852 documents, and from the help that comes with version 3, which says what the program can do. How high its lines are was found by laying out the texts of 806 files with a small script: 799 of them then have as many pages as the file says. What is marked with *probably* rests on few of them. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is an IFF form with the name `WOWO`: chunks with a name of four letters and a length, the highest byte first in all numbers. Places on paper are in thousandths of a point, four bytes each. Letters are of ISO 8859-1.

| Chunk | What |
|---|---|
| `WVRN` | The version: 1, 2, 3 (also 4), 5 (also 6), and 7 for Windows |
| `WFNT` | A font: its number, a byte, its size in two bytes, its name up to a byte 0. If the size is 0 the real one is at 4 and the name at 14. Fonts of any size have `IF_` before their names. Number `ff` is the font of the style Normal |
| `WINF` | The title, and at 124 the author. Dates and how long somebody worked on it follow |
| `WDOC` | The pages, see below |
| `WKCO` | From version 3 on: how many colours there are, two bytes, then red, green and blue of each, then their names |
| `WSTY`, `WSTT` | A style, and its tab stops |
| `WPAR` | What the paragraphs from here on are like |
| `WTAB` | Their tab stops, six bytes each: the place, what it is (1 left, 2 right, 3 centred, 4 decimal), a byte 0 |
| `WTXT` | A paragraph |
| `WFSC` | How letters of the paragraph before it look: from which on, four bytes, and then the same five bytes as at 21 in `WPAR`; twelve bytes in all. Some are said twice, the second time from the first letter on. The last one holds |
| `WSPC` | Which bookmark a letter `05` is |
| `WPAG`, `WCBK` | A new page, and a new column |
| `WHED`, `WFOT` | A header or a footer begins: on which pages it stands (1 left ones, 2 right ones, 3 both), and whether also on the first (*probably*). It has paragraphs of its own |
| `WBOK` | The name of a bookmark |
| `WPIC`, `BODY` | A picture, in versions 1 and 2: how many dots it is wide and high, how many bits they have, its page, counted from 0 (*probably*: all are on the first one), two bytes each; at 8 its left edge and at 12 its top on the paper; at 17 how it is packed; at 22 its colours, two bytes each with four bits for red, green and blue. `BODY` has the dots as in a form `ILBM` |
| `GTID` | What stands on the pages beside the text, a form |
| `WSMD`, `WPAL`, `WPF0` to `WPF2`, `WGRD`, `WBUL`, `WLNK` | How the screen, the printer and the program were set |

`WDOC` has the number of the first page at 0, then the width and the height of the paper at 4 and 8, what is free at the left, the right, the top and the bottom at 12, 16, 20 and 24, and how far the header is from the top and the footer from the bottom at 28 and 32. At 36 is whether pages have headers and footers (*probably*), at 39 how many columns there are, at 49 the decimal sign, at 50 the room between columns.

`WPAR` begins with four places: that of the first line, that of the others, how far lines end from the right, and how far tab stops are apart if there are none. The first three are measured from the edges of the paper. Then come bytes:

| Byte | What |
|---|---|
| 16, 17 | How high lines are. The second says it: 0 loose, 1 six to an inch, 2 eight to an inch, 3 as many points as the first says, 4 what suits the letters, which is their size and a fifth. In versions 1 and 2 0 means that |
| 18 | The alignment: 0 left, 1 centred, 2 right, 3 justified |
| 19, 20 | The room above and below, in points |
| 21 | The font |
| 22 | The style: 1 underlined, 2 bold, 4 italic |
| 24 | The colour by its number in `WKCO`, the first one 0. In versions 1 and 2 it is a pen of the screen, and 1 is that of text |
| 27 | Its lines stay together on a page (*probably*) |
| 28 | Its words may be parted at the ends of lines |
| 32 | What fills the room before a tab stop: a space, `.` or `_` |
| 34 | The number of its style, two bytes, or 0 |

A 1 to 3 at 25, a 4 at 23, the highest bit at 22 and a 1, 2 or 8 at 26 mean something that we do not know. In version 1 the chunk is shorter and ends before 28.

`WSTY` has the name of the style first, at 20 its number, at 22 that of the style after it, at 26 the same four places as `WPAR`, at 42 the same bytes as from 16 on there, at 47 those from 27 on, at 49 what fills tab stops, at 51 the name of its font, at 112 the size, at 118 the style of letters and at 120 their colour. Its places are measured from the edges of the text. In version 7 its numbers have the lowest byte first, and only these.

In a text `09` is a tab, `01` the number of the page, `02` the date, `03` the time (*probably*), `04` the number of pages, `05` a bookmark. `0f` is where the program ended a line, and stands at the end of each paragraph from version 3 on.

**Beside the text.** `GTID` has a form `GTMP` for what is on all pages, and then a form `GTIP` for each page. In these are objects. Each has a head with its left edge at 2, its top at 7, its width at 12 and its height at 17, measured from the corner of the paper. `WOWO` is a box, and a form `WOWO` with its text follows; the places in that are measured from the edges of the box. The colour behind it is at 44, as a number with the highest bit set, or `fffffffe` for none. `PTXT` is a line of letters drawn as large as the box, `PICT` a picture, `LINE`, `RECT`, `RRCT`, `ELLP`, `CIRC`, `RPOL` and `QS` with two digits are drawings, and after `GROU` a form `OBJF` has what belongs together.

`TABL` is a table, and a form `OA09` follows. In that `AXES` has the heights of the rows (`RHED`) and the widths of the columns (`CHED`), and `CELS` a form `CELL` for each cell that has something in it, with its row and its column in `CLDA` and a form `WOWO`. The head says at 52 and 56 how many rows and columns there are, at 34 and 39 the colour and the width of the line around the table, at 61 the colour behind it, and at 66 and 71 the colour and the width of the lines between the cells. A table is as large as the box says: it can have fifty rows of which three are to be seen.

## What is read

| In the file | In the document |
|---|---|
| Text, tabs, page numbers, date, time | The same. The date and the time are fields without a text: a file does not say what they were |
| Looks, colours, paragraphs, tab stops | The same. Lines that are loose are a sixth further apart than others |
| Styles | The same. What a paragraph has beyond its style is said of it |
| Pages, columns, first page | The same |
| `WPAG`, `WCBK` | A paragraph that starts a new page, and a break to the next column |
| `WHED`, `WFOT` | The same, for odd and for even pages and for the first |
| Boxes with text, tables, pictures of versions 1 and 2 | Paragraphs and tables after the paragraph that they are beside, as far from the sides as they were. The file does not say where on its page a paragraph is: that is counted from the lines before it. A dot of a picture is an 80th of an inch: labels with pictures at all sides fit together then |
| Title, author | The same |

The fonts of the system and those that came with the program, such as topaz, CG Times and Shannon, get the name of a font of today beside their own.

Told as lost: pictures of later versions, and drawings; that text and tables stood in boxes; letters that were drawn, which become plain text; bookmarks; headers and footers that were switched off; what a paragraph or letters have that we do not know.

Not told: how the program, the screen and the printer were set; dates; which style a style was made from.

A file is taken for one of Wordworth if it is an IFF form with the name `WOWO`.
