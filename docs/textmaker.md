# TextMaker

What a document of TextMaker is made of, and what this library makes of it. TextMaker is the word processor of SoftMaker, for Windows, Linux and pocket computers. Its own documents (`.tmd`) and templates (`.tmv`) are read of the versions from TextMaker 6 of 1994 to TextMaker 2010. Those of TextMaker for DOS and the later `.tmdx` were not seen.

No description of the format was found: it was worked out from 427 files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

Numbers have the low byte first. A file begins with `4D 56 00 FF 0C 00 0E 00`, the version in two bytes at 8, and `-YA1` at 12. At 20 is the number of tables, and at 22 their list, 8 bytes each: which table it is, how many things are in it (modulo 65,536), and in four bytes where it begins. A table ends where the next one begins.

| Version | Files | Program | Places are in |
|---|---|---|---|
| 0 | 24 | TextMaker 6 | 1/1200 inch |
| 81 | 15 | TextMaker 97 | 1/1200 inch |
| 3 | 27 | TextMaker 97 and later | 1/1200 inch |
| 8 | 160 | TextMaker 2000 and 2002 | 1/1200 inch |
| 19 | 76 | TextMaker 2006 | 1/1200 inch |
| 21 | 64 | TextMaker 2006 and 2008 | 1/1440 inch |
| 23 | 61 | TextMaker 2010 | 1/1440 inch |

The names of the programs follow from the texts and dates in the files, and are not certain. The order is that of time: 81 comes before 3. The first four are called narrow here, for a letter in them is a byte. In the other three it has two, and they are called wide. Files with other numbers are not opened.

| Table | What | How long a record is |
|---|---|---|
| 00 | Fonts | 32 bytes, in 19 and 21 64, in 23 132 |
| 01 | How letters look | 16 in 0 and 81, 21 in 3, 23 in 8, 48 in the wide versions |
| 02 | How paragraphs stand | 28, wide 40 |
| 03 | Styles for letters | 38, wide 524 |
| 04 | The text | |
| 05 | Styles for paragraphs | 42, wide 528 |
| 06 | Tab stops | |
| 07 | What stands before the paragraphs of a list | 14 in 0 and 81, 58 in 3 and 8, wide 100 |
| 08 | Lines and shades of paragraphs | 54 in 0, 56 in 81, else 70 |
| 0A | The paper, and what stands on all pages | |
| 0B | The pages, and what stands on each | |
| 0C | Sections, with their columns | 22 in 0 and 81, 24 in 3 and 8, 94 in 19, 100 in 21 and 23 |
| 17 | The title and the like | 556, in 19 and 21 1112 |
| 19 | Lines and shades of the cells of tables | 38 in 81, else 50 |
| 1F | Colours of the document's own | 29, wide 49 |
| 2A | Drawings, in the wide versions | |

There are others, of which 09 has the name of a database with addresses, 18 the length of the file, 21 dates, 2F an author, and the rest is not known or of no use. The title is at 0 of table 17, the subject at 60, the author at 120, words to find it by at 180 and a description at 300, or at twice that in 19 and 21. The places of the second and the fourth are likely and not certain. In 23 it is these five texts, each with its number of letters in four bytes before it.

In all that follows other things are named by their number in these tables, and places in a record are counted in words of two bytes.

## The text

A story is a list of paragraphs: the text of the document, that of a frame or that of a cell. It begins with three words, the number of paragraphs, the number of pages, and bits. Behind these, but not in version 0, are four bytes that say where the paragraphs end and the pages begin, four that say where the list of the places of all paragraphs is, which only the text of the document has, and a nought. Then come the paragraphs, the pages, and that list. A page has 28 bytes in version 0, 30 in the other narrow ones and 42 in the wide ones, and begins with its first paragraph.

A paragraph begins with bits, how long its text is, how many lines it had, its format (02), its section (0C) and one word that is not known. In 81, 3 and 8 there is one more of these, and in 19 and 21 also one with the number of letters. In 23 it is: bits, the length in four bytes, the format, the section, four bytes, the number of letters in four bytes, and a word. The bits say that it holds a table (1), or something else at its codes (2). Behind the text comes what stands in it, and then 28 bytes for each line as it was on the page (in version 0 the other way around, and in 23 none). Nothing of the lines is used.

Letters in the narrow versions are those of Windows in the West, or of the set that the font has. In the wide versions they are UTF-16. If there are less words than letters, they are UTF-8 with a byte FF at the end to make it even: in 23 the codes are too, and in 19 and 21 only what stands between the codes. Both halves of a pair have three bytes each then.

| Code | What |
|---|---|
| 04 | A soft hyphen |
| 09 | A tab |
| 0A | The end of a line. It was seen too seldom to be sure |
| 01 | From here on letters look different. What changes and its new value follow, a byte and a word in the narrow versions and two words in the wide ones; then in the narrow ones a word that is not used, and 01 again. The value 0x8000 takes it back |
| 02 | Something stands here that is not text. The code is 10 bytes long, or 5 words, and has 02 at the end |
| 03 | A field: its length less one, what is in it, FF, the length again and 03. In the narrow versions the length has two bytes |

What a 01 can change:

| | | | |
|---|---|---|---|
| 1 | The font | 19 | The style for letters |
| 2 | The size | 22 | The language, in version 8 |
| 3 | The colour | 26, 27, 30 | The language of Latin, Asian and complex letters |
| 6 | How much higher it stands, in percent of the size | 28, 31 | The font of Asian and complex letters |
| 7 | How large raised text is, in percent | 29, 32 | Their size |
| 8 | The weight: 4 normal, 7 bold | 33, 35 | Whether they are bold |
| 9 | Underlined: 1 single, 2 double, 3 only words, 4 double and only words | 34, 36 | Whether they are italic |
| 12 | Italic | 17 | The colour behind it |
| 15 | Small capitals, in percent of the size of the others | 0 | Not known |

## Formats

A **look** (01) has the font in word 1 and the size in word 2, which can be negative and says the same then. The weight, the line below (times 16) and 0x80 for italic are in one word of bits. The rest by version:

| | 0, 81 | 3 | 8 | Wide |
|---|---|---|---|---|
| Bits | word 3 | word 6 | word 6 | word 16 |
| Colour | byte 10 | word 3 | word 3 | word 3 |
| Colour behind it | | word 4 | word 4 | word 4 |
| Style for letters | | | word 5 | word 5 |
| Small capitals | byte 9 | byte 15 | byte 15 | |
| Size of raised text | byte 13 | byte 18 | byte 19 | byte 43 |
| How much higher | byte 14 | byte 19 | byte 21 | byte 45 |
| Language | | | byte 20, without the country | words 6, 7 and 10 |
| Asian font and size | | | | words 8 and 9 |
| Complex font and size | | | | words 11 and 12 |
| Asian bold and italic, complex bold and italic | | | | word 18: 1, 2, 4 and 8 |

A size of raised text of 0 or 255 says nothing.

A **paragraph's format** (02) has these words. The wide versions have one more after the first, and one more before the last.

| Word | What |
|---|---|
| 0 | Bits: 0x3 the alignment (left, right, centre, both), 0x10 it begins in a new column, or on a new page if there is one column, 0x80 keep with the next, 0x300 hyphens. 0x4 and 0x8000 are nearly always set and not known |
| 1 | The level in the outline. In version 8 it is the high byte |
| 2, 3, 4 | How far it is in at the left and at the right, and its first line beyond that |
| 5, 6 | Room above and below |
| 7 | How far lines are apart, in percent of what the font needs |
| 8, 9 | Its style (05) and its look (01) |
| 10, 11 | Its tabs (06), and its list (07) |
| 12 | Its lines and its shade (08) |

In the narrow versions the last one is word 13. Version 0 has no bit for hyphens and always puts them in.

**Styles** have a name, the style that they are based on, the next one, bits and a format. A style for letters says at its end which things of its look count: bit n - 1 stands for the number n of the code 01. The bit 0x2000 is in styles that the program does not show, often with the same name as another. They are left out if nothing uses them.

**Tab stops** are a list for each entry: how many, with 0x8000 for none; how far the usual ones are apart; and for each a word with its kind (0 left, 1 right, 2 centred, 3 decimal, and in the high byte what leads to it) and its place.

**Lists** have the kind in the low four bits of the first word: 1 nothing, 2 a bullet, 4 a sign of Wingdings, 10 a number. In 0 and 81 the third word is how far it hangs out, the sixth the sign and the seventh its look. In the others these are the second, the fifth (its low byte) and the fourth. The sign counts only if its font is one with signs, and else it is `•`.

**Lines** are five words: 0 none, 1 single or 2 double, how thick the first is, the room, how thick the second is, and the colour. In 0 and 81 the colour is in the high byte of the first word. A paragraph has five of them, one that was never used and those above, below, left and right; then the room between these and the text: left, above, right, below. A cell has the last four, and in both a word that is not known comes behind the lines. What follows is the shade: a pattern in the high byte, a percent, and two colours. The pattern 1 mixes these by the percent. In 0 and 81 both colours are in the low byte of the pattern, and in 0 the pattern less one is the percent.

**Colours** 0 to 15 are black, blue, cyan, green, magenta, red, yellow, white, then the first seven darker, dark gray and light gray, with brown in place of dark yellow. From 0x200 on they are those of the document, and in some files of versions 3 and 8 from 16 on. These are a name, 1 for red, green and blue or 2 for cyan, magenta, yellow and black, and the four parts.

## Frames

What is not text begins with a byte (not in version 0), its kind, bits, and its left edge, top, width and height. What is in it comes so many bytes further on:

| Kind | What | 0 | 81 | 3 | 8 | Wide |
|---|---|---|---|---|---|---|
| 1 | Text: a story | 66 | 107 | 119 | 157 | 209 |
| 2 | A table | 24 | 27 | 27 | 65 | 117 |
| 3 | A picture. Its length is 4 bytes before it in version 0, 14 in 81 and 16 in 3 and 8 | 84 | 99 | 115 | 153 | |
| 4 | A line | 18 | 21 | 23 | 61 | |
| 5 | A box | 38 | 51 | 51 | 89 | |
| 7 | Frames that belong together. How many is 12 bytes before them | | 37 | 37 | 75 | |
| 9 | A line across the page | | 37 | 37 | 75 | 127 |
| 10 | A box to tick, with a number of letters and these | | | | | 121 |
| 11 | A list to choose from: how many, how long all are, and the words with a nought behind each | | 31 | 31 | 69 | |

A **table** has the number of its rows and that of its cells, then the rows, and then for each cell a record with its story behind it. In version 0 there are 44 bytes before the rows with the lines around it and within, for that version has no table 19. The wide ones have only the number of rows, and 32 bytes that are not known. A row begins with the number of its cells and has its least height in word 4, wide in word 3. A cell without a story goes on from the one above it.

| Cell | Narrow | Wide |
|---|---|---|
| Whether it has a story | word 0, 1 | word 7 |
| Its lines and its shade (19) | word 1 | word 0 |
| Its left edge and its width | words 2 and 3 | words 10 and 11 |
| Room at the left, above, at the right and below | words 5 to 8 | words 1 to 4 |

The left edge is counted from that of the paper in the narrow versions, and from that of the text in the wide ones.

The **paper** (0A) has its width and height in words 2 and 3, the margins at the left, above, at the right and below in words 4 to 7, in word 10 whether the first page has nothing of what stands on all pages, and in word 12 how many lists of that follow after 13, 19 (in 81) or 27 words. A list in the narrow versions is four bytes, the number of frames, and 4 bytes in version 0 and else 6, and then the frames. So is a page in table 0B. In the wide ones it is six words, of which the fourth is a number of drawings and the last says that a frame follows, then 62 bytes from version 21 on, the numbers of the drawings, and the frame. The bits of a frame there say 0x1000 for a header and 0x2000 for a footer.

A **section** (0C) has the number of its columns, the room between them, and the line there: words 2, 3 and 7, wide 1, 2 and 4.

**Drawings** (2A) begin with their number in four bytes. Each has its length in four bytes, and its bytes; if the first word is 6, a frame with text begins at 548. Then come four bytes with the length of the rest, which is Office Art as Microsoft describes it. The shape 1025 is the first drawing, and so on. Its anchor is the program's own: first the paragraph that it belongs to, then bits, of which 0x20 says that it does belong there, and at the end its width, its height, its page, its left edge and its top.

## Fields

The first number says what it is, and texts end with a nought. Places are in bytes for the narrow versions, and in words for the wide ones.

| | What | In the document |
|---|---|---|
| 0 | A field of a database of addresses. The text is so far behind the first number as the next one says | A field of a form letter, if the text is a name in braces. If an address was filled in, that text |
| 1, 14 | The number of the page, and that of all pages | The same |
| 2 | The date or the time: how it is shown at 11 (6), and what was shown | A field for the same with the same picture |
| 6 | The user's own name, address and the like. The next number says which, and the text is at 3 (2) | The text. Version 23 has none, and others often have none either: the program takes it from its settings |
| 8 | A calculation. What came out is at 291 (274) | That text |
| 11 | The name of a place | Nothing |
| 18 | A mark that shows nothing, probably of the spelling checker | Nothing, and it is not told |

## What becomes of it

Text, looks, styles, paragraphs, lists, tables, columns, headers and footers, pictures and what the file says of itself become the same in the document.

What stands beside the text has to go into it. What belongs to a paragraph comes after it. What stands on a page comes before the first paragraph of that page if it is in the upper half, and else after the last one. Each is told as nearly the same.

If something is damaged in a paragraph of the text, reading goes on at the next one, but not in version 0, which does not say where that is.

What is told as lost or changed:

- lines and boxes that are drawn, and frames without text;
- letters that are drawn: their text is there, in the look of the paragraphs;
- pictures in files of their own, of which only the name is in the document, and those as large as the page that stand behind all text;
- fields that became text, or nothing;
- boxes to tick, which become `☐` with their words, and lists to choose from, which become their first choice;
- how the numbers of lists look and where they begin again, which was not found out. They become 1., 2., 3.;
- how large bullets are in versions 0 and 81;
- patterns other than the mix of two colours, which become half of each;
- what leads to a tab, which becomes dots;
- numbers that point to nothing, and bits and codes that are not known.

Not known: the bits 0x4 and 0x8000 of paragraphs, the first of the five lines, and how footnotes, comments, tracked changes, objects of other programs and passwords are kept. None of the files has these, although the program can do at least some of them. So nothing is told of them, if they do not come as something that is not known. The program itself was not used.
