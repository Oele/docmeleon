# Signum!

What a document of Signum! 1 and 2 is made of, word processors of Application Systems Heidelberg for the Atari ST of the late 1980s and early 1990s (`.sdo`), and what this library makes of it. Signum! shows and prints letters from fonts of its own, and a document says of each letter where on the page it stands. It has no blanks, and no word on what is a word or how wide a letter is.

No description of the format was used: it was worked out from 93 files. The sources are in [PROVENANCE.md](../PROVENANCE.md). Files of later versions were not seen.

## The file

Numbers have the high byte first. Places across the page are in 1/90 inch, and places down the page in 1/54 inch.

A file begins with `sdoc0001`. Behind that is the length of the first chunk in four bytes, always 128, and the chunk: 0x48 and 0x4C of it are the days on which the document was made and saved. Then come the others, each with a name of four letters, its length in four bytes, and its bytes. The last three are not in files of Signum! 1.

| Name | What |
|---|---|
| `cset` | The names of eight fonts, of ten bytes each, that end with a nought |
| `sysp` | The settings |
| `pbuf` | The pages |
| `tebu` | The text |
| `hcim` | The pictures |
| `pl01` | Nothing in all files |
| `syp2` | More settings: how far lines are apart, and the tab stops again |

The settings begin with the tab stops, one word each, up to a nought. Behind them, in words:

| At | What |
|---|---|
| 0x50 | How wide a blank is at least |
| 0x52 | The room between letters |
| 0x54 | How far lines are apart |
| 0x56 | How far a raised or lowered line is from its own |
| 0x58 | The left margin and the right one |
| 0x5C | How high headers and footers are |
| 0x60 | How long a page is |
| 0x62 | Bits that are not known |

## Pages

`pbuf` begins with four bytes for the number of pages, and four for the length of this head, 32. Then come 34 bytes for each page:

| At | What |
|---|---|
| 0 | The number by which the text knows it |
| 2 | Its place among the pages, from 1 |
| 4 | The number that is shown on it |
| 6 | How high it is |
| 8 | The left margin and the right one, both from the left edge |
| 12 | How high its header is, and its footer |
| 16 | Bits, and what is left of the page. Not all of it is known |

## The text

`tebu` begins with four bytes that are not known. Then come lines: a word for how much lower a line is than the one before, less one, a word for its length, and its bytes. The first word of these are bits:

| Bit | What |
|---|---|
| 0x8000 | No line, but the beginning of a page with 0x4000, or the end of one with 0x2000 |
| 0x0080 | The number of that page comes next |
| 0x1000 | Lines that stand close to each other. Probably only a setting of the program |
| 0x0800 | A paragraph begins here |
| 0x0400 | A line of the text. Without it the line stands between two of those, or in a header or a footer |
| 0x0001 | Another word comes next, 1 to 4. It is not known |

The text ends with one more head of a line, `00 F9` and a word that says nothing.

A letter has two bytes if it can. From the highest bit on these are: a 1, six bits for its distance from where the letter before it began, two for the font, and seven for the letter. The others have two words. The first one is:

| Bits | What |
|---|---|
| 0x4000 | It is underlined |
| 0x3C00 | Not known. Only 0x0400 was seen, at numbers in one document |
| 0x0380 | The font |
| 0x007F | The letter |

The second word has the distance in its lower eleven bits. The others are 0x8000 wide, 0x4000 bold, 0x2000 italic, 0x1000 tall and 0x0800 small. Letters that are wide and tall are just large.

## Pictures

`hcim` begins with the length of the list of places in four bytes, how many pictures there are and how many places, and eight noughts. A place has 32 bytes, in words: the page by its place among the pages, how far from the left it is and how low, its width, its height in 1/108 inch, how far its top is above the place that was said (in 1/108 inch too), the left edge, the top, the width and the height of the part that is shown in dots, how far that place is below the top of that part in dots, two scales in dots to an inch, the number of the picture from 0, and two that are not known.

The pictures are copies of the screen. Each begins with its length in four bytes and the name of the file that it came from. Then:

| At | What |
|---|---|
| 0x20 | The length from here on, in four bytes |
| 0x24 | Its width and its height in dots, 640 and 400 |
| 0x28 | The same in blocks of 16 by 16 dots, 40 and 25 |
| 0x2C | How many bytes there are with bits, and at 0x30 how many with dots, each in four bytes |
| 0x34 | Two bytes with a pattern. The first one is combined (exclusive or) with all bytes of the rows 0, 2, 4 and so on of the unpacked picture, and the other one with those of the rows between |
| 0x40 | The bits, and then the dots |

A bit says for each row of blocks whether there is anything in it. If there is, a bit says that for each block of the row, and if there is, two more say how the block is packed: 0 as it is, 1 each row of dots combined with the one above it, 2 with the one two above it, 3 not packed at all. Of the last kind all 32 bytes are there, two for each row. For the others four bits say in which quarters of the block there is something: upper left, upper right, lower left, lower right. Each of those has a byte with a bit for each of its eight rows, the highest one first, and then the bytes of the rows that have theirs set. A set dot is black.

## Fonts

What stands at which place of a font is in the files of the fonts, which a document does not have. Nearly all have the usual letters at the same places. They are those of ASCII, but for `@ [ \ ] ^ _ { } ~ DEL`: these are `ü ö Ü ä ^ – Ö Ä`, a hyphen that the program put there, and `ß`. A space is `§`. Places below 32 are brackets, digits and signs, which are not the same in all fonts. For the fonts that were seen the library knows them by the names.

There are also fonts with Cyrillic letters, whose names begin with `R_` or `RUSS_`, with signs of phonetics (`PHONETIK`) and with those of mathematics (`MATHEM`), and some of the usual ones in which the letters are placed as on the keys of a German Atari. The library knows the last ones by the letters that stand within words.

Fonts with signs, lines or pieces of pictures (`GRAPH`, `PICTURE`, `CHEMIE` and others) have no letters of Unicode. Each such sign becomes U+F000 and its place, with the name of its font. This is told, as is any other place that is not known.

## What is read

| In the file | In the document |
|---|---|
| Room between letters | Blanks, see below |
| Room that is much wider than the other blanks of its line | Tabs, with stops of the paragraph's own at the same places: in the middle or at the right if the text stands so, and else at the left |
| Lines | Paragraphs, see below |
| Lines with their middle in the middle of the page, or that end at the right margin | A centred paragraph, or one at the right |
| Lines that all end at the same place | A justified paragraph |
| Hyphens of the program at the end of a line | Nothing: the word is one again |
| Lines between two lines | Raised and lowered text in the line that they belong to |
| Low dashes in or below a line | Underlined text, or `_` where nothing stands above them |
| Looks | Bold, italic, underlined, and letters of twice, one and a half and 0.7 times the size |
| Pages | Text flows on from one page to the next. If four lines or more are free at the end of a page, the next one begins with a page break |
| Headers and footers | The same. Pages that have the same one, but for a number that goes up with the page, are one section with a field for the number. If the first page has another one, that is the header of the first page |
| Pictures | Bitmaps, of which the part is shown that the page has, in a paragraph of their own |

**Blanks.** How wide a letter is follows from how near the next one usually comes. Of letters that are too rare for that it is worked out from what such a letter mostly has, as a part of the size of its font. If there are 3/90 inch or more beyond that, there is a blank. Checked with the widths in the real fonts, at 813,431 places between letters, this was right in all but 405.

**Paragraphs.** The file marks the first line of a paragraph, but writers often began lines by hand without that mark. So a line without the mark goes on in the paragraph above it only if its first word had no room there: at the right margin, or where the paragraph before ended, or where most of these lines end. A line also stands by itself if it has text at places of its own (as in a table), begins with a dash or a bullet, or has no letters or digits.

**Sizes.** A file has only the names of fonts. How large the letters are is worked out from their widths, and told once for each font as not exactly the same.

**Paper.** This is not in the file. It is taken for A4, with the page in its middle, or for larger if the page does not fit on that.

**Pictures** are put between the paragraphs where they begin, and side by side if they stand so. If a picture stands beside text, or over text or another picture, that is told: the library lays nothing out.

If the text is damaged, the library looks for the next place where four proper lines follow each other, and goes on there. One file with six bytes too many in it has nearly all of its 95 pages in this way.

## Not read

- The word that some lines have before their letters, and the unknown bits of letters. They are told.
- Tab stops: a file has only those of the program at the time it was saved, and not those of a paragraph.
- Notes: the files show no mark for them. Those of the documents that we have are plain text.
- Signs that are made of letters on top of each other, and drawings made of letters: these become the letters.

Not tested: the program itself, and documents of later versions.
