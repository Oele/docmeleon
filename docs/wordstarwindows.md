# WordStar for Windows

What a document of WordStar for Windows is made of, and what this library makes of it. The program has nothing in common with [WordStar](wordstar.md) for DOS: NBI made it as Legacy, and WordStar International sold it under its own name in the 1990s. Everything on a page stands in frames. Its documents (`.wsd`) and its templates (`.wst`) are the same format. The library reads them and writes none.

No description of the format was found: it was worked out from 262 files. Most of them are templates and samples that came with the program, and say in words what stands where. The help of the program says what it can do, and that names most of what is in a file. The sources are in [PROVENANCE.md](../PROVENANCE.md).

Numbers have the low byte first. Lengths are in 720ths of an inch, and the sizes of letters in tenths of a point, which is the same.

## The file

A file begins with `# VV # 5.00` and the end of a line. All files that were seen have this number. At `248` (hexadecimal) stands a list of groups, 72 bytes for each:

| At | What |
|---|---|
| 0 | The name, 12 bytes: `WORK1001.!LG` |
| 14 | The kind |
| 26 | Where the group is in the file, in four bytes; 0 for one that has nothing |
| 30 | How long its text is, in four bytes |
| 34 | How long its data is, in four bytes, if it has no items |
| 40 | How many items it has |
| 42 | Of the text of a table: which item of `BUFMAN` says where the cells are |

The list ends where the first group begins. Entries may be empty, and count all the same: others name a group by its place in the list, from 1 on. Where two have the same name, the one with items holds.

A group begins with 16 bytes for each of its items: a kind in two bytes, the place in four, counted from behind these entries, the length in two, and eight more. Before the data of an item stand eight bytes that say which one it is. Those are left out of all places below.

| Group | What |
|---|---|
| `STYLES`, `styinfo` | The styles of paragraphs and frames, and the list of them |
| `FONTS` | The fonts |
| `MISC` | How numbers look |
| `PAGES` | The pages, with their frames |
| `WORK` and a number | A text or a picture |
| `TABL` and a number | The rows and columns of a table |
| `BUFMAN` | Among other things, where the cells of a table are in its text |
| `WSWINOBJ` | What was drawn with the tools of the program |

A file does not say where lines end.

## Text

A text is in items of 1008 bytes. Of the last eight bytes of an entry, the second number says how many of them are used, the third which item comes before, and the fourth which one comes next. Item 0 has only an entry, and the first item of the text is the next one there.

Letters are those of Windows, or those of the PC in a font with the character set 254. In a font with signs they become the characters from U+F000 on.

A byte under `20` is a code. One with a value has its number at both ends: `03 02 03`.

| Code | What | The value |
|---|---|---|
| `01` | Font | One byte |
| `02` | Size | Two bytes |
| `03` | Italic | `02` on |
| `04` | How heavy letters are | Two bytes: 400, 700 |
| `05` | Raised letters | `00` up, `81` back to the line |
| `06` | Underline | `01` none, `02` single, `03` double |
| `07` | Room between letters | Two bytes, in thousandths of the size |
| `08` | Room between two letters | The same |
| `09` | A hyphen at which no line ends | |
| `0a`, `0b` | A place where a word may be parted | |
| `0d` | Letters with a line through them | `00` off |
| `0e` | Tab | |
| `10` | The end of a paragraph | |
| `11`, `12` | The end of a column, and of a page or frame. These end the paragraph too | |
| `15` | Colour | Red, green, blue and `00`; `01` as last byte for that of the style |
| `17` | Alignment | `00` left, `01` right, `02` along both edges, `03` centered |
| `19` | A name to be filled in from a list of addresses | `77 77 00` before it, `77 77 01` behind it |
| `1a` | A number that the program counts | Which kind in two bytes, the number, and bits: `80` it is set to this, `40` it is hidden |
| `1c` | The style of the paragraph | Two bytes |

These values bring back what the style says: `ff` for the font, `ffff` for how heavy letters are, `04ff` for the room between them, `04` for alignment, and `00` for the size, italic, underline and lines through letters. Until then a code holds, also in the next paragraphs and with other styles. Only raised letters end with their paragraph.

Lowered letters were in no file. By the bits of the value they are `01`, and are read so. The same holds for `02` in the code `0d`.

## Styles

Item 3 of `styinfo` has 14 bytes for each style, from number 0 on: at 8 the item of `STYLES` that it is in, and at 11 the number of its name. Names are in item 1 of `STYLES`, 17 bytes each. A paragraph that differs from its style has a style of its own, with the same name. A style without an item is as the other one of its name.

A style of a paragraph:

| At | What |
|---|---|
| 0, 2 | Its number, and that of the style that it is based on or a change of |
| 4 | Room between letters; `04ff` for none |
| `14` | The colour of the letters |
| `18`, `1a` | The size of the letters, and the height of a line |
| `1c` | How heavy they are |
| `1e` | The lowest three bits: underline as above. The next two: 2 for italic |
| `21` | The font |
| `30` | Of a number before the paragraph: which item of `MISC` says how it looks |
| `36` | The lowest four bits: how many large letters it begins with |
| `38` | Bits: `01` in a new column, `02` keep with the next, `04` on a new page, `08` may be parted, `30` the alignment |
| `3b` | Bits: `02` with a number before it, `70` of which level |
| `3c`, `3e` | Room above and below |
| `40`, `42`, `44` | The left indent, the right one, and that of the first line, all from the edge |
| `46` | Where the number or bullet stands |
| `4b` | The lowest four bits: a bullet. 1 is round and filled, 3 a filled box |
| `4d`, `5a` | The lines above and below: 4 bytes on how thick, 6 on the room to the text, 8 on how thick a second line is, 10 on how long: 0 as the column, 1 as the text, 2 a length of its own |
| `67` | How thick a line around the paragraph is |
| `6b` | The colour of the lines |
| `70` | Up to 30 tab stops, four bytes each: the place in two, then the kind: 1 left, 2 right, 3 centered, 4 decimal; the higher half says what is before it: 1 dots, 2 a line |

A bullet or a number is there only if the paragraph itself begins with the code for its style. The help of the program names three more bullets. They were in no file, and are read as 2, 4 and 5 in the order of the help.

The items of `FONTS` with the names are named in the head of the file, at `e1`, `e7` and `13f`: where each name begins, the names, and 42 bytes for each font, with its family at 39, its character set at 40 and its number at 41.

An item of `MISC` has 52 bytes for each level: at 16 the kind of number in the highest three bits (0 to 4: `1`, `I`, `i`, `A`, `a`); at 17 bits: `08` a number of pages, `01` one of notes, `04` with the numbers of the levels around it; at 18 and 34 the text before and after; at 51 what stands between two numbers.

## Pages and frames

An item of `PAGES` is a page, from item 1 on. It has 108 bytes for each frame, and the first one is the page itself. Here they are counted in numbers of two bytes:

| Number | What |
|---|---|
| 0 | The item of its style |
| 1 to 4 | The left edge, the top, the right edge and the bottom |
| 5 | The kind: 0 deleted, 1 a page, 2 on the page, 4 and 5 a caption below and above another frame, 8 a header, 9 a footer |
| 12, 14 | The pages before and after |
| 16 | The frame that it is in: the item and the place in it |
| 18 | The frame whose caption it is |
| 21 | The number that the page shows |
| 33 | What it holds: 0 text, 1 a picture, 2 a table, 3 a header, 5 a note, 6 a drawing |
| 34 | The group with its text or its picture |
| 35, 43 | The groups with the text of a table, and with its rows and columns |

At byte 70 stands in four bytes where the text of the page begins, in a text that goes over several pages. A style of a frame has its margins at 10, 12, 14 and 16 (left, above, right, below), its colour at 18, how many columns it has at 26, its lines from 32 on, 10 bytes for each side, and the room between columns at 81.

A deleted frame stays in the file, and so may its text. No page shows it, and the library does not read it and does not count it as lost.

## Tables

Item 1 of a `TABL` group is the table, and in each other one the second number says what it is: 2 a column, 3 a row. Numbers of two bytes again:

| Of | Number | What |
|---|---|---|
| The table | 14, 16 | The first row and the first column |
| | 18 | How many rows are its heading |
| | 24 | The colour of all lines |
| | 28, 33, 38, 43 | How thick the lines around it are: left, right, above, below. Next to each a second one |
| A row | 2 | The next one |
| | 4 | The item with its cells |
| | 5 | Its height |
| | 6, 7 | The room above and below the text |
| | 10 | The colour behind it |
| | 14 | How thick the line below it is |
| A column | 2 | The next one |
| | 4 | The column that it is a part of |
| | 5 | Its width |
| | 6, 7 | The room left and right of the text |
| | 9 | How many parts it has |
| | 10 | Which of the cells of a row are in it, from 1 on |
| | 14 | The colour behind it |
| | 28 | How thick the line at its right is |

The item with the cells has five numbers for each, from the seventh on: the first is its height, and the last the number of the cell. The item of `BUFMAN` has 10 bytes for each cell: where its text begins, in four, and how long it is, in two.

A column that has parts has cells too: a heading over all of them. Where that has no height, the row does not have it. A row without a height is hidden. In a table that the program never showed no row has one, and all are read.

## Pictures

All pictures are drawings of Micrografx, a list of records: the length in one byte, or `ff` and the length in two, then the kind and the data. In the data `ff n v` is `n` times the byte `v`, but not in records of the kind `ff`. A record `fe` ends it.

A picture that came from elsewhere may be in such a drawing as a metafile of Windows: a record `07` whose first byte is `1e` says where it is, and the records `26` behind it have the metafile in pieces. At `2a` the first one says which piece of the plane the metafile fills. The metafile does not say so itself, and the library puts it in there.

## What becomes of it

Pages with the same paper, margins, columns and headers are one section. Where a page begins with the code for it, the next paragraph begins on a new page.

The library lays nothing out, and a file does not say between which lines a frame stands. So what stands by itself in the upper half of a page comes before the text of that page, and the rest after it, from the top down. A frame in another one comes behind that one, and a caption with its frame. All this is told, as are tables and pictures, for they no longer stand where they were.

Headers may differ on the first page, and on odd and even ones. A number of a page stays one that the program counts; any other number in a text, which no file has, would become plain text, and that is told. A name to be filled in becomes a field `MERGEFIELD`, which shows the name.

A heading over several columns of a table becomes a row of its own.

Lost, and told: drawings that are not a metafile, and what was drawn with the tools of the program; large letters at the start of a paragraph; the length of lines that are not as wide as their paragraph; colours and lines around pages and frames; room between two letters.

Not seen in any file, and counted if they come: the codes for notes, for entries of an index or a list, for bookmarks and references, and for spaces of a certain width. Not tested: WordStar for Windows itself, Legacy, and files of versions with another number at the start.
