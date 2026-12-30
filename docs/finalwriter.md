# Final Writer and Final Copy

What a document of Final Writer is made of, a word processor of SoftWood for the Amiga (from about 1993 on), and of Final Copy II before it, and what this library makes of it. It reads them and writes none.

We know of no published description. What stands here was worked out from 77 documents, and tried on 255 more. Among them are samples and forms that came with the program, and a few manuals that say on their pages what they show. What is marked with *probably* rests on few of them. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is an IFF form with the name `SWRT`: chunks with a name of four letters and a length, the highest byte first in all numbers. Places on paper are in tenths of a point, two bytes each if nothing else is said. Letters are of ISO 8859-1. There are two generations, which `DINF` names at its start: `FCOP2` for Final Copy II and `FCOP3` for Final Writer.

| Chunk | What |
|---|---|
| `FDTA` | A font: the name of its file at 0, its number at 46, its folder at 48. The name says the face as well: `SoftSans_Bold`, `CENTURY-BOLD.PFB` |
| `SWCL` | The colours, 20 bytes each: a byte 0, red, green, blue, the name. They are counted from 0, and the first one is black |
| `PAGE` | The pages in Final Copy II, see below |
| `PAG3` | The paper in Final Writer: its width at 2 and its height at 4. What follows are the edges that printers leave free, *probably* |
| `SEC1` | In Final Writer: what each kind of part has if nobody set anything, nine times 32 bytes. The sixth is the text itself |
| `PASD` | A style, in Final Writer |
| `SHD1` | A part of the document begins. Its kind is at 0 (1 title page, 3 contents, 5 text, 8 index), its zone at 16, its name at 48 |
| `TBDY` | Its text begins |
| `RMST`, `LMST` | Its right and its left master page begin: what is on all pages |
| `RULE` | A paragraph begins, and what it is like |
| `TABS` | A tab stop of it: what it is (1 left, 2 right, 4 centred, 8 decimal), a 1, and the place in four bytes |
| `ATTR` | How the letters in the next chunk look |
| `CHRS` | These letters. In some files its length is wrong, and that in `ATTR` is right |
| `GINF` | An object on the pages, see below. `TXOB` after it is a line of letters that was drawn, and a form `ILBM` a picture |
| `BUTD` | A button |
| `IDX…`, `TOC…`, `TOI…`, `BIB…`, `FNT…`, `OUT…`, `TSS…` | How the lists that the program makes were set: index, contents, pictures, books, notes, outlines, tables of styles. The lists themselves are text |
| All others | How the program, the screen and the printer were set |

**Pages.** A zone is nine numbers: the margins at the top, the bottom, the left and the right, the room for headers and for footers that the text leaves free within them, the number of columns, the room between these, and the number of the first page. In `PAGE` the paper is at 2 and 4 as in `PAG3`, and the zone at 14, with two bytes more before its columns.

**Master pages.** Each is a whole page of text between the margins: the header, empty paragraphs, the footer. Where nobody made one, the program itself fills the middle with up to three empty paragraphs of up to 255 points. If the left one is empty, the right one is on all pages (*probably*).

**Paragraphs.** `RULE` has 24 bytes. At 0 is the place of the left side, at 2 that of the right side, at 4 that of the first line, all measured from the edges of the text. At 6 is a number for the height of lines, at 8 are bits, at 11 is the number of the style, at 14 how long the text is, at 18 and 22 how many bytes of `ATTR` and of `TABS` follow.

| Bit | What |
|---|---|
| 1, 2, 4, 8 | Left, right, centred, justified |
| 20 | It starts a new page |
| 40 | Its lines have a fixed height, in points at 20 in `ATTR` |
| 200 | Its lines are as many thousandths of the size of the letters higher than that size as the number at 6 says. 180 is usual |
| 80, 100 | Two other ways for the height of lines, which we do not know |
| 2000 | It stays with the next paragraph (*probably*) |

Where a paragraph has no tab stops they are half an inch apart.

That lines are 1.18 of the size apart, and that a zone means what stands above, was found by adding up: a calendar has columns of 41 such lines and no 42nd fits in its zone, and the master pages that the program filled are as high as their zone to a point and a half. The page numbers in the index of one manual and in the contents of another do not agree with it: the text comes to more pages than they say. We think that they were made before the pages got their last margins, but do not know it.

**Letters.** `ATTR` has 22 bytes. At 0 is how many letters there are (four bytes), at 4 the number of the font, at 6 the size in points, at 8 the colour. At 9 is the style: 1 underlined, 2 underlined twice, 10 bold, 20 italic. A 2 at 10 is superscript; a 20 there means something that we do not know. At 11 is what they are: 1 a tab, 2 the date, 4 the page number, of which the letters say what it was last, or `#`. At 16 is how many points higher they stand, a byte with a sign, at 18 their width in per cent, at 20 the height of a line.

**Styles.** `PASD` has the name of the font at 0, the size at 144, the three places as in `RULE` from 166 on, the name at 246, and the number at 266. Styles that come with the program are *Document Title*, *Section Name*, *Topic Name*, *Sub Topic*, *Body* and *Indented Body*.

**Objects.** `GINF` has the kind at 4 (four bytes: 1 a line, 2 a box, 4 an oval, 5 text, 9 the area of a text, 80 a picture, whose form `ILBM` follows), and at 300 the left edge, the top, the width and the height, four bytes each. The top is counted through all pages. `TXOB` has the name of the font at 4, the colour at 155, the style at 157, how many letters there are at 176, and then the letters. They are as large as the object is high.

## What is read

| In the file | In the document |
|---|---|
| Text, tabs, page numbers, date | The same. Page numbers and dates are fields, with what they said last |
| Looks, colours, paragraphs, tab stops | The same |
| Styles | The same. What a paragraph has beyond its style is said of it |
| Parts of the document | Sections, each with its margins, columns and first page |
| Master pages | Headers and footers: what is above and below the highest empty room on the page. With a left one, even pages have their own |
| Letters that were drawn, and pictures | Paragraphs at the end of the document, from the first page to the last. Where they are on the pages is known, but not where the pages begin in the text |

SoftSans, SoftSerif and NimbusRoman, which came with the program, get the name of a font of today beside their own. The widths of lines that were drawn show that SoftSans is as wide as Arial.

Five files say neither what paper nor which colours they have. They get pages of 8.5 by 11 inches.

Told as lost: lines, boxes, ovals and other drawings; that letters were drawn, with their place, and that of pictures; how wide letters are; heights of lines that we do not know; the letter `90`, which one file has before words; damaged parts.

Not told: buttons; how lists, the program and the printer were set.

A file is taken for one of Final Writer if it is an IFF form with the name `SWRT`.
