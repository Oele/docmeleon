# Tempus Word

What a document of Tempus Word is made of, a word processor of CCD for the Atari ST from 1990 on (`.twd`, `.tws`, `.dok`), and what this library makes of it. Documents of versions 0.80 to 2.70 were seen, and those of Tempus Word Junior 2.10, which are the same but for their first bytes.

No description of the format was found: it was worked out from 70 documents. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

Numbers have the high byte first. Texts in the head end with a nought or fill their place; behind a nought there may be rests of others.

| At | What |
|---|---|
| 0 | `09`, `T_WORD` or for Junior `J_WORD`, `09` |
| 0x1E | Who wrote it, 20 bytes |
| 0x34 | Its title, 40 bytes |
| 0x5C | Day, month and year less 1900 in which it was made, and the time |
| 0x6F | 32 fonts of 14 bytes: a byte that is not known, and the name of a file |
| 0x330 | Who worked on it last, 20 bytes |
| 0x344, 0x36C | Key words, twice 40 bytes |
| 0x3A2 | Day, month and year in which it was saved, and the time |
| 0x475 | The version, such as `2.10` |
| 0x486 | How many pages there are |
| 0x48B | FF if there are styles |
| 0x48C, 0x490 | How long the tab stops are, and the layouts, four bytes each |
| 0x496, 0x49A | The same for headers and footers |
| 0x4D4 | 32 styles of 108 bytes, if there are any; tab stops; layouts; headers; footers; the text |

## Codes

The text and what is before it are letters with codes between them:

- Bytes below 0x20.
- Short codes: `1B` and a byte from 0x20 on.
- Long codes: `1B 1B`, a length in two bytes, a kind, what is in it, and `1B 01`. The length is that of the kind and what is in it, and two more.

Letters are those of the Atari ST. The fonts of the program have others from 0xC2 to 0xCA: „ “ ‚ ‘ ‹ › – ×, and a 1 that is narrower. In the font `TW_GRAF1` there are signs from 0x21 on, such as arrows and boxes.

### Pages and lines

The program saves the lines and pages as it set them. A page has 8 bytes before it that say nothing about the text, and ends with `0C 0D` if the text just runs on, or `0C 0E` if a new page was asked for. `0C 0F` is the end of a full column.

| Byte | What |
|---|---|
| 02 | The end of the whole text |
| 03 | A blank does belong between this hyphen or stroke at the end of a line and the next word |
| 05 | A place where a hyphen may come |
| 06 | A hyphen that the program put at the end of a line |
| 07 | A blank at which no line ends |
| 08 | The next letter stands over the last one |
| 09, 0A, 0B, 11 | A tab to a stop at the left, at a decimal sign, at the right, or in the middle |
| 0D | The end of a line that the program made |
| 0E | The end of a paragraph |
| 0F, 10 | One dot to the right or back |

At the end of a line all looks of letters end. The next line says them again. So do the long codes for lines.

### Long codes

Lengths in the text are in dots, 90 to the inch.

| Kind | What |
|---|---|
| 20 | How high the line is |
| 21 | How much is free at the left and at the right of the line |
| 22 | 0 left, 1 both edges, 2 right, 3 centered |
| 24 | The level of a heading, from 0 |
| 25 | `01`, and the number of the tab stops from here on; in the list of tab stops `02`, and the stops |
| 26 | At the start of a page: the number on it, its tab stops, 0x8000 and its layout, a byte each for its header and footer, its place in the document |
| 28 | A picture in a file outside, with its name; without a name it belongs to a drawing |
| 29 | The lines of a table or of a drawing |
| 2A | Where the first line of the paragraph begins, where the others do, and how much is free at the right |
| 2B | How high its lines are, and the last one; 0 is as high as the font |
| DD | Its style: 0x20 and more for those of the file, less for those in a file outside |

### Short codes

| Code | What |
|---|---|
| 20 to 3F | The font |
| 40 to 4F | On (even) and off (odd): bold, wide, italic, light, white on black, outlined, with a shadow, on grey |
| 54, 55, 56 | Underlined, twice, not |
| 57, 58, 59 | Large, small, neither |
| 5A, 5B, 5C | Superscript, subscript, neither |
| 5D, 5E | One dot up or down |
| 60 | The paragraph is hidden. It may say `var1=text` |
| 62, 61 | An entry of the index begins and ends |
| 72, 73 | Around the number of a heading, which the program counts |
| 74, 75 | Around a field: digits, what is shown, the digit 0. Of a field that begins with 1 the program works out the value; 2 comes from a list of addresses |
| 78, 79 | Around the number of a place that is referred to |
| 7A, 7B | Around a reference: two digits, the number of the place in four, and the number of its page |
| E1 to F0 | The digits 0 to 15 |

Not known are 50 and 51, seen around blanks in one document, and 5F, probably a setting of paragraphs.

In the letters themselves `` `## `` is the number of the page, `` `#X `` how many there are, `` `t ``, `` `mo `` and `` `jhr `` the date, and `` `var1 `` what a hidden paragraph before says.

### Styles

At 0 is a short name, at 14 the long one. At 8 is the number of the tab stops, from 1. At 10 is what its numbers look like: 1 for 1, 3 for A, 5 for I. From 56 on there is a byte for each look, FF if it is on, in this order: bold, wide, italic, light, white on black, outlined, on grey, shadow, underlined, underlined twice; from 67 large, small, superscript, subscript. FF at 71 is a heading, of the level at 72. Then come words in points: at 74 the first line, 76 the others, 78 the right side, 82 the lines, 84 the last line. At 86 is the name of the font; without one it is the first of the file. At 100 is where lines stand as in the text, and 5 for the outer edge of the page. With 2 at 105 left and right change places on odd pages.

### Tab stops and layouts

A stop has a kind as the tab in the text, its place in dots, and its place in points, with 0x4000 if there are dots before it. A stop of the kind 0 ends them.

A layout is a long code of the kind 2F with 256 words in points: 115 for even pages, 115 for odd ones, one that is not known, and the width and height of the paper. The 115 words are eleven rectangles, for the header, nine columns and the footer, and then how many columns there are. Of a rectangle there are the four corners and one more point.

A header or footer ends as a page does. If it ends with `0C 0D`, the next one is that of even pages.

## What becomes of it

Paragraphs run on: the ends of lines go, with the hyphens that the program put there. A German `ck` that was parted as `k-k` becomes one again if the word looks like it. If more than one in eight of these lines has only blanks, the text came line by line from somewhere else, and each line stays a paragraph.

Lengths are in points if a style has the same in points. A tab says to which kind of stop it goes and passes the others, so these are left out where they are passed. Numbers of headings become a list with levels, if they are what a list would count; otherwise they are text.

Pages with the same layout, header and footer are one section. The end of a page that was asked for stays; the others go. If a header changes while a paragraph runs on to the next page, the new section begins with that paragraph, as its headers are for the page after. Not every program follows that: LibreOffice keeps the old ones.

A font is a file, and the size is in its name: `TIMES10.TWF` is Times of 10 points. `CENTURB.S11` was made of a font of Signum! Names that are known become families of today, others stay.

An entry of the index becomes a field before its words, a reference a field for the page of a bookmark, and a field for addresses one with the name `Feld` and its number. The date is a field too. Lines under blanks alone get blanks that all programs underline.

## Told as lost

- Pictures, which are in files outside, and drawings with the lines of tables. The room for them stays.
- Styles in a file outside.
- How a value was worked out. The value stays.
- A header that stands beside the text: it is put behind it. One that reaches far down the page is told too, as text then makes way for it.
- A `var` in a header that has more than one value in the text.
- Headers and footers that no page has.
- Light, grey and small letters, and those that are large in one way only, are nearly the same.
- Left and right that change with the pages are as on even ones.
- The pages of a file without layouts, as of versions before 1.00, are guessed.
- Who worked on it last.

Not seen in any file: footnotes. Not tested: Tempus Word itself, and versions after 2.70.
