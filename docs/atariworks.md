# Atari Works

What a document of Atari Works is made of, and what this library makes of it. Atari Works came out in 1993 for the Atari ST, TT and Falcon: a word processor, a spreadsheet and a database in one program. Only documents of the word processor are read, whose names end in `.stw`. Templates (`.stt`) are the same.

No description of the format was found: it was worked out from 296 files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

Numbers have the high byte first. A dot is one of the screen: 640 are 7 inches.

| At | What |
|---|---|
| 0 | `10`, two bytes of which the second is 1, and `00 10` |
| 0x22 | The page: its width and height, and the margins at the left, the right, the top and the bottom |
| 0x52 | The header |
| 0xC8 | The footer |
| 0x13E | Counts: their own length 26, a number not known, the number of the first page, and how many there are of pages, paragraphs, lines, objects, fields of a database, fonts and notes. The last two are the height of the text in dots |
| 0x172 | The lines, 16 bytes each |
| | The paragraphs, 32 bytes each, with their tab stops and their fields |
| | The objects, 176 bytes each, with their pictures |
| | The notes, 144 bytes each with the length of their text at 2, and their text |
| | The text of all paragraphs, each with `0A` behind it |
| | The fonts, 36 bytes each: the number in four bytes, and the name, as in `Swiss 721 Bold` |

Lengths on the page are numbers with a point, in quarters of an inch. They have eight bytes: a bit for the sign, 8 bits for the power of two, 127 more than it is, and 55 bits behind the point.

A header or footer has 72 bytes of text, 32 with the name of a font, its number, size and look as in a paragraph, and how far it is from the edge of the paper. In the text `#L`, `#C` and `#R` begin what is at the left, in the middle and at the right, and `#P` is the number of the page.

A line has bits at 0: 1 a page begins with it, 2 the user wants that. 4 is not known. At 6 is its width and at 8 its height.

## Paragraphs

| At | What |
|---|---|
| 0, 2 | The left edge of the first line, and that of the others |
| 4 | The right edge, from the left edge of the text on the page as well |
| 6 | How many tab stops there are |
| 8 | In the high four bits how far lines are apart: 1 one line, 2 one and a half. In the low four: 1 left, 2 right, 4 centered, 8 both |
| 10 | How the letters look: the number of the font, the size in points, and bits |
| 16 | So many points more between the lines, or less |
| 20 | How long the text is, with the codes in it |
| 22 | How many fields of a database there are |
| 30 | The number of the first line of the next paragraph |

A tab stop has two bytes behind that: the place in dots, and in the highest two bits what it is: 0 left, 1 right, 2 centered, 3 decimal. A field has 54 bytes: where its sign is in the text, four bytes that are not known, 14 with the name of the database and 32 with the name of the field.

The bits of a look are those of the system: 1 bold, 2 light, 4 italic, 8 underlined, 0x10 outline, 0x20 shadow; and then 0x40 higher and 0x80 lower.

Letters are those of the Atari ST. In the text `00` begins a new look: the three numbers follow, and `00` again. `01` is the sign for a field. `09` is a tab.

## Objects

At 2 is what it is: 1 a line, 3 and 4 boxes, 5 a metafile of GEM, 6 an image. At 4, 6, 10 and 12 are the left edge, the top, the width and the height; the top has four bytes and the others two. They are in dots, from the start of the text through all pages: the top is that of a line if the heights of all lines before it are added up. The rest is not known. A metafile and an image have their length in four bytes behind the entry, and then their bytes: the whole metafile, but of an image only its head, for the rest of it stays in a file of its own.

## What becomes of it

A metafile becomes a picture in a paragraph of its own, behind the one in which its top is. In the program pictures lie on the page, and the text makes room for them with empty paragraphs: those where a picture begins, and those of which it covers the half, go. Pictures that are side by side share a paragraph. That they had a place of their own is told. A program can [make SVG of them](pictures.md).

Told as lost: images, of which the file has only the head; lines, boxes and notes; metafiles of no more than 8 dots wide or high, which are lines as well; letters that are light; spacing between lines and alignments that were not seen; a page that the user made begin in the middle of a paragraph.

If a paragraph has points more or less between its lines, these get the height that the program itself worked out for the highest of them.

Not tested: the program itself.
