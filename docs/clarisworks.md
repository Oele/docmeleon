# ClarisWorks and AppleWorks 5 and 6

ClarisWorks (1991) was a program with text, drawings, spreadsheets, databases and paintings for the Macintosh and later for Windows. Apple sold it as AppleWorks from version 5 on; the last one is version 6. This
library reads the text documents of versions 1 to 6, and does not write them. The other kinds are recognised, and refused with an error that says so. AppleWorks for the Apple II is another program with another format.

There is no open description of this format that says under which terms it may be used. What stands below was found by looking at 675 files, by changing one thing at a time in copies of them and seeing what LibreOffice makes of
those, and by the rule that numbers which say how long something is have to come out. The sources are in [PROVENANCE.md](../PROVENANCE.md).

`File::parse` keeps the bytes as they are, `File::parts` takes them apart, and `open` makes a document of them.

## The file

Numbers have their highest byte first. A file starts with its version (1, 2, 4, 5 or 6; ClarisWorks 3 writes version 2) and three bytes more, and then `BOBO`. All sizes of the page are in points.

| What | 1 | 2 | 4 | 5, 6 |
|---|---|---|---|---|
| Height and width of the paper | 0x12 | 0x12 | 0x12 | 0x1E |
| Margins: top, left, bottom, right | 0x16 | 0x16 | 0x16 | 0x22 |
| Number of the first page | 0x4C | 0x4E | 0x54 | 0x60 |
| Columns: how many, nine widths, nine gaps | | 0x132 | in sections | in sections |
| Rulers | 0x114 | 0x158 | in styles | in styles |

Most of a file is **lists**: a length in four bytes, and so many bytes. Many of them have items of one size: then six numbers of two bytes come first, which are how many items there are, the first one that is not used or 0xFFFF, how many of those there are, the
size of an item, the size of what stands before the first, and 0.

Then come **data sets**. Each starts with `DSET` and a list, its head. At 12 in the head stands what it is, at 14 its number, and at 18 the number of the one that it is part of:

| Kind | What |
|---|---|
| 0 | Frames: on a page, or in a line of text |
| 1 | Text |
| 2 | A spreadsheet |
| 3 | A database |
| 4 | A painted picture |
| 6 | A table, since version 6 |

The first data set is the document, and says what kind it is. All but text (and spreadsheets) have 0xFFFF at 2, and their head is a list with items. More lists follow, up to the next `DSET`; after a spreadsheet the next one has to be looked for.

After the data sets come **parts** for the whole document, each with a name of four letters. The file ends with `ETBL`, where the table of them is, and `FF FE FD FC FB FA F9 F8 F0 F1 F2 F3` with four bytes more, which are not always the same in version 6. The table
itself is `ETBL`, its length, and for each part its name and its place. Version 1 and some files of version 2 have no table; then the parts are looked for by their names. The resources of a Macintosh file can stand behind it all.

- `DSUM` is what is known of the document: six texts, each with its length in four bytes and in one: title, category, description, author, version and keywords.
- `FNTM`, in version 2, has the fonts: 72 bytes each, with the number of the font on the Macintosh where the file was made, and the name at 8.
- `STYL`, since version 4, has the styles.

## Text

The head of a text is followed by four lists, the pieces of the text, and one list more with the sections, which version 1 does not have.

1. **Rulers:** from which character on, which one, and what stands before the paragraph (see below). Six bytes in version 1, which has no such signs, and eight in the others.
2. **Looks:** from which character on, the font, a word with bits, the size, and the colour. The items have 10, 12 (versions 4 and 5) or 18 bytes (6).
3. **What stands at signs:** which character, what it is (0 a note, 1 a frame, 2 a number), and the number of its data set. 32 bytes, or 36 in version 6.
4. **Pieces:** 10 bytes for each piece of about a thousand characters, with the number of characters at 4. The pieces have room for more than that. They say nothing of how the text looks.

The head goes on with the **columns on the pages**, as the program last laid them out, from 48 (version 1) or 54: 24, 28 or 30 bytes each, with the first character, the width, the height, and at 12 how many lines are in it and how high those are together. This library uses it only
to find the text that is next to something with a place on the page.

Characters are those of the Macintosh, in the script of their font. Those below 32 are signs:

| Sign | What |
|---|---|
| 0 | The end |
| 1 | The end of a column |
| 2 | A note, which is a data set |
| 3 | A frame in the line, which is a data set |
| 4, 5 | The date, the time |
| 6 | A number. What it counts stands at 6 in its item: 0 the pages, 1 the sections, 2 the pages of the section, 3 all pages |
| 7 | In a note: its number |
| 8 | A place where a word may be broken |
| 9, 10 | A tab, a new line |
| 11, 12 | The end of a page, and of a section |
| 13 | The end of a paragraph |

## Looks of characters

| Bits | What |
|---|---|
| 0x0001, 0x0002, 0x0004 | Bold, italic, underlined |
| 0x0008, 0x0010 | Outlined, with a shadow |
| 0x0020, 0x0040 | Letters a point closer together, and a point further apart |
| 0x0080 | Struck out |
| 0x0100, 0x0200 | Higher and lower by a fifth of the size, and as large as before |
| 0x0400, 0x0800 | Higher and lower by a third, and smaller |
| 0x2000 | Underlined twice |

The font is its number on the Macintosh in versions 1 and 2, and since version 4 its place in the fonts of the styles. The numbers from 0x4000 on are for fonts of other scripts, 512 for each: the first are Japanese.

There are 256 colours: sixteen of the program (0 is white, 1 black), and then the usual ones of the Macintosh without those sixteen. Its first red, `EE0000`, is left out for the program's `DD0000`.

## Paragraphs

A ruler has, from 2 on in versions 1 and 2 and from 14 on since version 4: a word with the alignment and the room between lines, the first line (from the left side of the others), the left side, the right side, the room above and below (not in version 1), how many tabs there are, and the tabs. All
places are in points, and are counted from the edge of the text.

- **Alignment:** the two highest bits; in version 6 the three highest. 0 is left, 1 centred, 2 right, 3 both sides.
- **Room between lines:** the lowest three bits are the unit that the program shows it in, and the bits above them the number. Unit 0 is half lines, beyond one line; all others are points. In version 1 there is no unit, and 0x2000 is for points, which only one file has.
- **Room above and below:** the number is in the upper byte, in points, and the unit in the lower.
- **Tabs:** a place, a byte with the kind in its two highest bits (left, centred, right, at a character) and in the lowest what fills the room (1 dots, 2 hyphens, 3 a line), and the character. In version 1 the kind is in the lowest bits.
- Without tabs there is one at every half inch.
- The first or the last line of a paragraph can stand alone on a page: 91 pages of the files at hand start with such a last line.

**What stands before a paragraph:** its level in the upper byte, and in the five highest bits of the lower one of these: 1 a diamond, 2 a bullet, 3 a box to check, 4 numbers by level (I., A., 1., a), (1), and so on), 5 a plus, 6 numbers with those of the levels above (1.2.1.),
7 `A.`, 8 `a.`, 9 `1.`, 10 `I.`, 11 `i.`. The file does not have the numbers. Here a count ends at a paragraph of a lower level and at one of the same level without a number; one below it does not end it. LibreOffice ends it at any. No file
decides between them. The program shows some of the signs otherwise if a paragraph has others below it, and a box can be checked; where that is said was not found. The room before the text is the usual 18 points, as far as there is any: the file does not say it.

## Styles

`STYL` has lists with items, each with its own name before the items; between them are tables to look things up quickly, which are not needed. In versions 5 and 6 the length of all stands before them.

- `LKUP`: the number that a paragraph says is a place in this list, where the number of its style is.
- `STYL`: 28 bytes, and 30 in version 6. At 16 the style that it is based on, at 18 its place in `CHAR`, at 24 the one in `RULR`, and at the end the one in `NAME`. Nearly all have no name: they are how some paragraph looks, and are based on one with a name.
- `CHAR`: 20 bytes, and 26 in version 6. At 6 stands in four bytes what of it the style says, and at 14 a look as in a text.
- `RULR`: 108 bytes. At 6 stands in two bytes what of it the style says, and at 14 a ruler.
- `NAME`: two bytes, and the name with its length.
- `FNTM`: the fonts, 68 bytes, with the name at 4.

A document gets the styles with a name that its paragraphs have or are based on, and a paragraph what it looks like beyond its style. In the files at hand no paragraph has a style that a user made; those come with the program.

## Sections, headers and footers

Since version 4 a text has a list with its sections, of 78 bytes: the first character; from 12 on how many columns, their widths, and the gaps; at 52 where it starts (0 where the last one ended, 1 on a new page, 3 on a right page); at 54 the number of its first page, and at 58 whether pages are counted on instead;
at 57 whether the first page is without header and footer; and from 62 on the data sets with the header of right pages, of left pages, and the footers of these. If both are the same, all pages have it.

In versions 1 and 2 headers and footers are frames next to that of the text, with the bit 0x0400. They stand within the margins: the text makes room for them. This library puts them at the margin, which comes to the same.

## Frames, pictures and tables

A frame has 38 (version 1), 40, 46 or 50 bytes (version 6): at 0 what it is, at 2 bits, at 4 its place (top, left, bottom, right) in 256ths of a point, and at 30 (version 1) or 32 the data set in it.

- 1 shows a data set: a text, more frames, a painting, a table or a spreadsheet.
- 2 to 7 are lines, boxes and other shapes; in version 1 these are 4 to 9.
- 8 is a picture; in version 1 this is 11 or 15. The pictures are in the lists after the items, in their order, and as the Macintosh has them (`PICT`).
- 11, since version 2, is a text that is turned. It does not say which data set that is; it is one that is part of this one.

The frames of the pages are in the data set of which one item has the bit 0x0800. Pages stand below each other in it, without their margins.

A **painting** has at 12 in what stands before its items how many bits a dot has, and at 68 and 70 its height and width. Its first list has the colours, and the second the dots, with a dot more on every side, in rows of an even number of bytes. It becomes a bitmap.

A **table** has a list with its lines and one with its cells, 32 bytes each: the place in the table, and at 26 the data set with the text.

## What becomes of it

| In the file | In the document |
|---|---|
| Text, looks, rulers, styles, sections, columns, notes, headers, footers, pictures in the line, paintings, what is known of the document | The same |
| Something with a place on the page: a picture, a text, a table | Before or after the paragraph that it is next to, and told |
| A turned text | A text that is not turned, after the paragraph |
| Lines, boxes and other shapes; spreadsheets in a text | Left out, and told |
| Tables | Tables, with a thin line around each cell instead of their own lines and colours, and told |
| The number of a section in its second form | The number, and told: what the form is was not found |
| The version that someone gave the document | Left out, and told |

## On what this rests

On 675 files from discs of the 1990s and 2000s, on 2026-12-29. 411 of them are texts: 40 of version 1, 67 of version 2, 48 of version 4, 227 of version 5 and 29 of version 6. All are read, 329 of them without a loss; one was damaged before it came here. The other 264 are
refused as what they are. What is lost, and told: lines, shapes and spreadsheets (60 files), things with a place on the page (51), pictures there (28), and the version of the document (22).

- **Words:** 387 texts have the same words as LibreOffice 26.2 makes of them. The others were looked at. LibreOffice has the words of a spreadsheet in ten, which this library leaves out, and shows four in Japanese with the wrong letters; in four it leaves out the places where
  a word may be broken; in five one of the two has a header more often; and one is the damaged one.
- **Looks:** of 27,086 paragraphs beside LibreOffice's, alignment, indents and the room around them each differ in fewer than one in a hundred, but for the right side: LibreOffice takes 28 points from it, and gives the page other margins than the file says. Fonts differ in 62
  files. In some LibreOffice takes the place in the list of fonts for a number of the Macintosh, and in others it has no font where the file has only a number; this library then takes the font that Apple gave that number.
- **Pages, by the files:** a file says which character each of its pages starts with. The programs' own fonts are not here, so lines break elsewhere, and only the size of it can be compared. Of 361 texts in one column, as
  .docx in LibreOffice, 266 have as many pages as the file says, and 339 differ by at most one page or a tenth. Of 1,271 later pages 290 start with the same words. LibreOffice's own view of the old files comes to 281, 337 and 112.
- **Pages, beside LibreOffice:** as .docx, with the margins that LibreOffice takes for the old file and all in one font, 89 have each word in the same place,
  and 360 of the 407 with words as many pages. Of all words just under half stand within two points of where they were. Of the others about twenty were looked at: things with a place on the page, which stand in the text here; a space at the start of a line, which
  LibreOffice leaves out though the file has it; lines, shapes and spreadsheets in the text; and lines with both sides straight, which break elsewhere, probably because LibreOffice may make spaces narrower in a .docx.
- **Written:** all 411 as .docx, which are as the schemas of the standard want them.
- **Damage:** 24,660 damaged copies did no harm: 22,848 of them were read, and each .docx and RTF file that came of those opened again.

Not tested: the programs themselves. Not seen in any file, or not understood:

- a section that starts on a left page (2 at 52), which is a guess from what 3 is, itself seen in one file only; and pages of a section that are counted on;
- the second form of a number, and what tells that a box is checked;
- where version 1 has the columns, if it has them: none of its files has more than one;
- the lines, colours and backgrounds of tables, of which only two texts have one;
- files with a password.
