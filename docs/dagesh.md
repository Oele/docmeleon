# Dagesh and Accent

What a document of Dagesh or Accent is made of, and what this library makes of it. Dagesh is the word processor for Windows that Kivun in Jerusalem made for Hebrew and many other languages. Accent is the same program for the rest of the world, by Accent Software International, of which Kivun was a part. Its documents end in `.dgs` or `.acc`, and there are Accent Express, Special Edition, Professional, Duo and Accent with an Internet Publisher, which all write the same. The library reads them and writes none.

No description of the format was found: it was worked out from 301 files, the help of the program, and 22 documents that the program itself had saved as HTML too. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is text with tags between `<` and `>`, a little like HTML. A tag has a name in capitals and often words behind it. In quotes a `>` means nothing. It begins with who made it:

    <VER Accent Software International, Accent for Windows, Version 2.0>
    <FILEFORMAT 0 4>

The first number behind `FILEFORMAT` is a sum:

| Number | What |
|---|---|
| 2 | The rest of the file is packed |
| 4 | It is a sheet with styles and no document |
| 8 | Seen where the document uses the styles of such a sheet |

A file with another number than these was not seen. The program can also protect a file with a password; no such file was seen either. The library opens none of them and says so.

A file that is packed is plain up to the end of the line with `FILEFORMAT`. Then come codes of 13 bits, the highest bit first, by the method of Lempel, Ziv and Welch: the first 256 stand for the bytes, each new one from 256 on for the piece before it and one byte more, and 8191 ends the text. There is no code that empties the table. When it is full it stays as it is.

A line ends where it gets long, with `0D 0A`, behind a space, a tab or a tag. That means nothing. In 14 files something had taken the spaces at the ends of the lines away: there, and only there, a line ends between two letters, and that is a space: the HTML that the program made of the same documents has one there. In the text `\` begins a code: `\~` is a space that does not break, `\-` a place where a word may break, `\_` a hyphen that does not break, `\<` and `\\` are the sign itself.

In front stand the fonts, the page and the styles:

| Tag | What |
|---|---|
| `TITLE` | The title of the document |
| `FTNUM` | A font: its number, its character set and its name |
| `DHM` | In what the file counts from left to right: `IN` or `CM`. From top to bottom it is always points |
| `DD` | `R` if the document goes from right to left |
| `TBDEF` | How far tab stops are apart |
| `PAW`, `PAH`, `TM`, `BM`, `LM`, `RM`, `HDD`, `FTD` | The width and the height of the paper, the margins, and where the header and the footer are |
| `PAPER`, `ORIENT` | The number that Windows has for the paper, and which way it lies |
| `COLS`, `COLW`, `LINEBETCOL` | How many columns there are, how wide each is, and whether there is a line between them |
| `MACROFILE` | The sheet with more styles |
| `DMP`, `DMC`, `DMPN`, `/DM` | The start of a style for paragraphs, for letters and for lists, and its end |

## Settings

A tag for how something looks holds from there on: for the next letters, the next paragraphs, the cells of a table, the next section, until another tag says something else. Such a tag has three forms. `<SZ 14>` says it, `<B>` and `</B>` too. `<SZ NONE 12>` and `<B X /B>` say that from here on the styles decide again, and what they say. That way the file tells itself whether it was read well: of 11,859 such tags 9,532 give what the styles in the file come to, and the others speak of something that no style in the file says. The only exception is in a file that is damaged.

| Tag | What |
|---|---|
| `M` | The style: of the paragraph or of the letters, by what it is. `_NOP` and `_NOC` are none. In a style it is what that is based on |
| `P`, `LP`, `RP`, `NP`, `/P` | A paragraph begins: in the direction of the one before, from left to right, from right to left, or as its style says; and it ends |
| `FT`, `SZ` | The number of the font, and the size in points |
| `B`, `I`, `U`, `S`, `H` | Bold, italic, underlined, struck through, hidden |
| `COLORF`, `COLORB` | The colour of the letters and that behind them, by name |
| `POS` | By how many points letters are above the line |
| `LANG` | The language |
| `DIRA`, `L`, `R`, `DIRN` | Letters go as they do by themselves, from left to right, from right to left, or as the style says |
| `AS`, `AL`, `AC`, `AR`, `AJ`, `AN` | Where lines stand: at the start, at the left, in the middle, at the right, at both edges, or as the style says |
| `IL`, `IR`, `IFL`, `INFN` | The indents at the left and at the right, that of the first line, and for how many lines that holds |
| `DPL`, `ALS`, `SPB`, `SPA` | How high lines are, or that they are as high as their letters, and the room above and below |
| `BORD` | Lines around: a sum of 1 above, 2 below, 4 left, 8 right, and for each of them, or once for all, the width, the kind (0 none, 1 a line) and the colour |
| `TB0`, `TBL`, `TBC`, `TBR`, `TBD`, `TBM`, `TBB`, `TBX` | No tab stops; one at the left, in the middle, at the right, by a point, by a comma, a line down; and those of the style again |

A language is a number of four bytes: `0x4f1b4a00` is the country, the character set, the language, and one more. Countries are in the order of their English names. The sets are 22 for the West, 23 for Central Europe, 24 for Russian, 25 for Greek, 26 for Turkish, 27 for Hebrew, 28 and 30 for Arabic, all as Windows has them, and 29 for fonts with signs. The first version has 1 for the West, 8 for Hebrew and 10 for signs.

## From right to left

Hebrew and Arabic letters stand in the order in which they are read. Not all else does:

- **Brackets** are kept by how they look. What a reader meets first is `)`: 261 pairs in Hebrew and Arabic text are `)…(`. The one pair the other way round has only years in it, and stands as a whole as it is seen.
- **Behind `<R>`** all goes from right to left, and so do the digits: 1995 is `5991`.
- **Tab stops** count from the right edge in a paragraph from right to left, and one "at the left" is still one where text has its left edge.

The library puts all that in the order in which it is read, and says of the paragraph that it goes from right to left. Around text behind `<L>` in such a paragraph it puts the two signs of Unicode for that, so that a telephone number with spaces stays as it is.

## Sections, tables and fields

`SECT` begins a section. Its tags are those for the page with `SX` before them, and `SXCOLG` for the room between columns, `SXBCONT` if it goes on on the same page, `SXBPAGE` if it begins a new one. What it does not say is as in the section before. `HDR` and `FTR` begin a header and a footer, for all pages (`A`), the first (`F`), even (`E`) and odd ones (`O`); `HDROFF` and `FTROFF` say that those of the section before do not go on.

A table begins with `T`, `LT` or `RT`; in the last the first cell is at the right. `ROW` begins a row, and before its cells stand their looks: `ROWHGHT` how high it is, `CLMARG` the room around the text, `CLCOLOR` a colour and how light it is (0 black, 50 the full colour, 100 white), `CLBRDR` the lines, and `CELLW` the width of one cell with the looks that were said before it. Then comes each cell between `CELL` and `/CELL`.

In the text:

| Tag | What |
|---|---|
| `NL`, `PB`, `CB` | A new line, a new page, a new column |
| `HYPERLINK URL`, `/HYPERLINK` | A link |
| `FLD ANCHOR` | A place to which a link can go |
| `FLD PGNO`, `FLD DATE`, `FLD TIME` | The number of the page, the date and the time, each with a number for how it is written |
| `FLD DATA` | A place for a word out of a list, for letters to many people |
| `FLD HR` | A line across |
| `FLD GRAPHIC WMF`, `GRAPHIC BMP` | A picture, with how long it is. Behind the tag stand its place and size in twentieths of a point, what Windows has to know of it, and the picture: one of Windows, or dots as Windows has them in memory |
| `FLD LNKGRPH` | A picture in a file of its own |
| `FLD HTMLFORM` and others | A form for the World Wide Web |
| `PNM`, `PNLAST` | From this paragraph on there is a sign or a number before each, and this is the last one. The style of the list says which, in the words of RTF: `PNBLT` a sign, `PNUCRM` Roman numbers, and so on |

## What is made of it

- Text, fonts, looks, languages, styles with what they are based on, paragraphs, tab stops, lines around, pages, columns, headers and footers, tables, lists, links, fields and pictures are kept.
- Lines are exactly as high as `DPL` says: some files have letters that are higher. Only where a picture stands in such a paragraph they are at least so high.
- The signs of fonts such as KivunPi, which came with the program, keep their font and their number, as those of Wingdings do. No other font has them.
- 98 of the files use the sheet for pages of the World Wide Web that came with the program, and it is not in them. How its headings, addresses and quotations look is known, and is put in the document. A style of which nothing is known is there by its name, and is told.
- How far the text of a list is from its sign is only known up to the width of the sign, and that is taken to be two fifths of its size.
- The tag `BR` is in all styles and always the same; nothing was seen that it does. `BIDILAYU` and `BIDILAYO` are two ways to put text of both directions in one line, of which no difference was seen but for the one pair of brackets.

## What is lost

- Pictures in files of their own. The document has only their names.
- Forms, and the colour or the picture behind a page.
- Columns that begin at the right: they are there, but the first one is at the left.
- An indent for more than one line, how the last line of a paragraph stands if it stands otherwise than the rest, and a distance between tab stops that a section has of its own.
- More room between letters: all files say 0, so it is not known what another number means.
- Two ways to write a page number and a date that only Hebrew documents have, and that are not in the help: the usual way is taken.

All of that is told.
