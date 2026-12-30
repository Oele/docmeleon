# Ichitaro

What a document of Ichitaro (一太郎) is made of, the word processor of JustSystems for DOS and Windows, and what this library makes of it. The endings are `.jsw` for versions 3 and 4, `.jaw` for version 5, `.jbw` for versions 6 and 7, and `.jtd` for version 8 and later, of which files up to version 12 were seen.

No description of the format was found: it was worked out from 103 documents, 6, 38, 15 and 44 of these. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## A page of letters

Ichitaro sets its text on a grid. A line has so many half letters: a Latin letter takes one, a Japanese one two. A table is not made of cells. The user draws rules, and these stand at places in the grid as letters do. So a document is a list of lines, and on each line there are texts and rules at their columns.

## The older files

They begin with `DOC` and five noughts. Numbers have the low byte first, unless said otherwise, and text is in Shift JIS.

| At | What |
|---|---|
| 0x12 | 1 for versions 3 and 4, 2 for version 5, 3 for versions 6 and 7 |
| 0x40 | The title |
| 0x100 | Which block follows which |
| 0x400, or 0x600 from version 5 on | Eight parts, 64 bytes each, and block 0 |

A block has 1024 bytes in versions 3 and 4 and 512 bytes after that. The entry of a part has 1 or 2 at 0 if it is there, its number at 2, its first block at 8, and its size at 12, or at 16 in versions 6 and 7. There the numbers of blocks have four bytes, and two otherwise. From version 5 on a part begins with its size once more.

The table of blocks starts with the first and the last block that it is about, and the block with the next piece of the table, or all ones; from the ninth number on it says for each block which one follows. The first piece has 0x300 bytes, or 0x100 from version 5 on, and the others have 1024.

| Part | What |
|---|---|
| 0 | Settings |
| 2 | The text |
| 3 | Looks, four bytes each |
| 0x0F | For how many bytes of the text each of these holds, in four bytes |
| 0x10 | Notes, frames and what is in them |
| 0x17 | What was drawn |
| 0x1D | Macros |

### Versions 3 and 4

The parts 0, 2 and 3 cannot be read as they are. Each word was changed by XOR with a number that follows from the one before it: twice that, and if a bit falls off at the top, XOR a second number. The numbers begin again after 1024 bytes. The first is what stands in the file at the start of part 0 for that part, and at the start of part 3 for both others, as these parts start with 0. The second is the first XOR 0x89F6 for part 0, and XOR 0x45C3 for the others.

There are no looks for runs of text. The settings are a row of words: 21 the height of the paper, 22 its width, 24 the number of the first page, 26 to 29 the margins left, right, top and bottom, 30 half letters a line, 31 lines a page.

### Settings from version 5 on

They are records: a number, the length with this head, and data. All lengths are in fortieths of a millimetre.

| Record | Words |
|---|---|
| 3061 | 2 the height of the paper, 3 its width, 4 to 7 the margins left, right, top and bottom |
| 3062 | 1 half letters a line, 7 lines a page, 8 from line to line, 10 the size of letters |
| 3069 | 1 the number of the first page |
| 306A | The form of the numbers of pages. `- ? -` is there from the start |
| 30A1 | From byte 2 on fonts of 64 bytes, with the number at 2 and the name at 32 |
| 30B1 | 1 the font of the text |

`ｼｽﾃﾑ明朝` and `ｼｽﾃﾑｺﾞｼｯｸ` are fonts of the printer. They become ＭＳ 明朝 and ＭＳ ゴシック.

### Text

| Bytes | What |
|---|---|
| `11` and two | The next letter is in this font |
| `12` and two | The next letter has this form: from 0x8000 on a size, otherwise bits: 2 wide, 0x20 high, 0x11 a quarter, with 0x100 for a raised one |
| `1C` and two | A sign that is not in Shift JIS, with the high byte first: `F54B` ㊞, `F66D` ✓, `F8AE` to `F8C7` Ⓐ to Ⓩ |
| `1D` and one | Versions 3 and 4: the form of what follows: 2 wide, 8 high, `0A` both, `14` lowered, `15` raised |
| `1E` | A field |
| `1F` | What is said of the line, before it |
| `FD` and one | A rule |
| `FE` and one | The end of a line: `42` of the page too, `49` of a note, `41`, `45`, `46` and `48` of others |

Letters from `86A2` to `86ED` are the rules that a PC-98 had among its letters, in the order of Unicode from U+2500 on.

A rule is a sign with bits for where it goes from its middle: 1 down, 2 up, 4 right, 8 left. With 0x80 it is as wide as a full letter.

`1F` has its length in two bytes, high byte first, a nought, and then things with their number and length:

| Number | What |
|---|---|
| 2 | Rules between this line and the next: a sign for each half letter |
| 4 | From line to line: of the last two bytes 2 is a half, 3 a third, 4 a quarter, 5 two thirds and 6 three quarters, and from 0x8001 on it is a measure |
| 5 | Where the first line starts and where the others do, in half letters |
| 10 | The line is a remark, which is not printed |
| 12 | 2 in the middle, 3 at the right |

A field has its kind, its length, and how many half letters it takes. Many have a field of the kind 80 within, with the text that is shown from byte 12 on.

| Kind | What |
|---|---|
| 0 | A mark for the list of contents or the index |
| 1 | Where a frame hangs |
| 4 | Text that is spread over some room |
| 5 | A note, with its number at 26 |
| 7 | A button that starts a macro, or a picture |

The notes are in part 10, in the record 4022 from byte 4 on, one behind the other, each with a field of the kind 5 at its start.

### Looks

Those of letters have 4 bytes:

| Byte | Bits |
|---|---|
| 0 | 0x10 bold, 0x20 white on black, 0x40 slanted, 0x80 outlined |
| 1 | 1 to 3: turned by a quarter, a half and three quarters |
| 2 | 0 to 2 the colour, 3 to 5 the colour behind it, 0x40 struck out |
| 3 | 0 to 3 the line below, 4 to 7 the pattern behind it |

Those of rules have a byte each for the parts down, up, right and left: in the lower half the kind, 1 thin, 2 thicker, 3 thick, 4 to 6 dotted, 7 double, and above it the colour.

Colours are 0 black, 1 yellow, 2 cyan, 3 green, 4 magenta, 5 red, 6 blue, 7 that of the paper.

## The newer files

They are OLE files. Numbers have the high byte first, and text is in UTF-16.

| Stream | What |
|---|---|
| `DocumentText` | The text. An empty document has none |
| `DocumentViewStyles` | Settings |
| `Font` | The fonts |
| `Header`, `Footnote` | Text 0 is the form of the numbers. The others are the headers and notes |
| `LayoutBoxText` | The text of frames |
| `EmbedItems/Embedding n/Contents` | A picture: the name of its file at 17, with the length at 16, and 25 bytes behind that the file as it was |
| `EmbedItems/EmbeddingInfo` | How large it is shown |

A stream of texts begins with `SsmgV.01`, how many texts there are, the size of a block and how many blocks there are, four bytes each. Behind the blocks there are for each text its number, 0, its length, its number of blocks twice, and the numbers of these. A text begins with `TextV.01` and how many units it has. Behind the units it says where the looks change. If it begins with `QLSTV.01`, it was cut into pieces: how many there are, and the units and the number of each.

### Units

`1C`, a kind, the number of units with these and the end, data, and `1F` is a mark. If it ends with `1D`, text belongs to it, up to `1E`, a number of units and `1F`.

| Kind | What |
|---|---|
| 0 | A field, the kind of which is the second unit of the data |
| 1 | A part of a field: 0 or 4 what is shown, 1 how it is made, 2 where a link goes |
| 10 | What is said of the paragraph or row |
| 30 | Text for the columns of a row from the second unit of the data on. It ends with `0A` |

`0A` ends a paragraph, `0C` a page and `0E` a row. In three files with exercises in geometry, U+008D stands for ℓ.

Of a paragraph there are things with their number and how many units they have:

| Number | What |
|---|---|
| 20 | From line to line, in the third unit, as in the older files, but in hundredths of a millimetre |
| 24 | 1 in the middle, 2 at the right |
| 26 | Where the first line starts (the fourth) and where the others do (the second), in half letters |
| 2A | A style |
| 8F | Rules: pairs of a sign and how often it comes once more, behind how many columns there are |
| 90 | Rules: a sign for each column |

A column of rules is as wide as a quarter of a full letter. In a sign 1 is a rule up, 2 down, 4 to the right, and 8 below the text.

Fields are 07 spread text, 09 an object, 0A a number that the program counts, 0B a reference, 0F the number of a note, 15 a drawing, 22 a button, 30 a frame, 35 the number of the page, 48 a link.

### Looks

`00` and a number of four bytes: so many units stay as they are. `FE`, then things with their number and length, up to `FF` and a byte: these change with the next unit.

| Number | What |
|---|---|
| 02 | The size, in hundredths of a millimetre |
| 03 | The font |
| 04, 05 | The width and the height in percent |
| 0D | The kind of the line below, in the lower four bits |
| 0F | The colour: 0, blue, green, red |
| 14 | Bits: 0x04000000 bold, 0x10 a line below, 0xC00 raised |

For rules, 01 to 03 are the kinds of those up, down and across, and 0F to 11 their colours.

### Settings

The first record from byte 4 on, with its number and its length in four bytes, is about the document. Its things have their number and length in two bytes, and then bits that say which numbers follow. Lengths are in hundredths of a millimetre.

| Thing | Bits |
|---|---|
| 1001 | 1 the width of the paper, 2 its height |
| 1002, from byte 1 on | 3 to 6 the margins top, bottom, left and right, which are 30 mm otherwise |
| 1006 | 0 the font, 1 the size of letters, otherwise 3.7 mm |
| 100B | 1 what is free between two lines, 7 half letters a line |

## What becomes of it

Each line with its end is a paragraph. Its lines are at least as far from each other as those of the page.

Lines with rules that follow each other become a table. Rules across part its rows, and rules up and down the cells of a row. If there is no rule above a cell and it is as wide as the one above, both are one. Letters of another size take more or less room than their number of columns, so that such a line would be longer than those around it: the difference is spread over these letters. Where there are only rules across, the paragraph gets a border.

Notes become footnotes. The text of frames follows the text, and so do pictures, as the file does not say in the text where they are.

## Told as lost

- Where frames and pictures are, and in what way text goes around them.
- Drawings, equations and other objects. Pictures in the older files.
- Buttons, of which the text stays, and macros.
- Text that is spread over some room, turned letters, and those that are larger in one way only.
- Numbers and references that the program counts stay as text.
- Lines that were closer to each other than letters are high.
- The form of the numbers of pages, if the user changed it: nothing seen says whether they are shown.
- Names of styles, and marks for the list of contents and the index.
- Headers from version 8 on are read, but whether pages differ is not known.
- Bits of looks and things of lines that are not known.

Not seen in any file: a password, columns, vertical text. Not tested: Ichitaro itself, and versions after 12.
