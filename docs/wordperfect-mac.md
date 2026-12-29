# WordPerfect 2 and 3 for the Macintosh

What this library makes of the documents of WordPerfect 2 and 3 for the Macintosh. They are read and not written. In spirit they are like those of [WordPerfect 5](wordperfect.md), and the same code makes documents of both, but no code is the same in the two.
No file of version 1 was seen.

No description of this format that others may use has been found. What stands below was worked out from 522 documents: by what their text needs, by the small previews that some have in them, and by what LibreOffice shows of them. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

| At | What |
|---|---|
| 0x00 | `FF 57 50 43`, as in all files of WordPerfect Corporation |
| 0x04 | Where the text starts, in four bytes with the lowest first |
| 0x08 | `01 2C`: a document of WordPerfect for the Macintosh |
| 0x0A | The version of the format, 2 or 3 (one file has 4), and one byte for the smaller number |
| 0x0C | 0, or what a password makes of it: such a file gives `Error::Protected` |
| 0x10 | Up to the text the resource fork of a Macintosh file, as Apple's *Inside Macintosh* describes it. Files that other programs made have none |

All other numbers have their highest byte first. Lengths are in points, in four bytes of which the last two are a fraction; `80 00 00 00` says nothing.

The resources: `PtPt` 1 is the print record, with the paper; a picture has a number and is a `PICT` or a `WBOX`, which is one too or a file of WordPerfect's own pictures; `WBFN` is its name, `wPrv` a small preview of the first page. There are also macros, buttons and the like, which are not read.

`File::parse` keeps every byte, `File::parts` gives the resources and the text, and `codes` gives the codes of a text one by one.

## The codes

ASCII stands for itself. One byte: `80` hard return, `81` hard page, `82` `84` `85` tabs, `90` the end of a bookmark, `91` that of a link, `96` a hyphen, `97` one for the end of a line, `A0` a hard space. Others are for the program itself.

Of a length of their own, with the same byte at both ends:

| Code | Bytes | What |
|---|---|---|
| `C0` | 5 | A character: its number for the Macintosh, and the set and the number that WordPerfect has for it, or `FF FF` |
| `C1` | 8 | What moves the text on: 0 a tab, 1 to the middle, 2 to the right, 3 back, 4 letters closer or further apart; what kind of stop it is; by how much |
| `C2` | 7 | An indent, 1 at both sides; by how much |
| `C3` | 4 | An attribute; whether it starts or, with the highest bit, ends: 0 bold, 1 italic, 2 underlined, 3 outline, 4 shadow, 8 redline, 9 struck out, 10 below, 11 above the line, 12 double underlined, 13 to 17 from extra large to fine, 18 small capitals |
| `C5` | 7 | Text that stays together starts, or ends |
| `C6` | 10 | The end of the indents |
| `CD` | 9 | A change, by which it is known: 0 text that was taken out starts, 1 it ends, 2 and 3 the same for text that was put in |

From `D0` on codes are groups: the code, which one of it, a length of two bytes, the data, and the same three in the opposite order. The length counts the last four bytes too. Without data the length at the end may not be there. Most say first what held before, and then what holds now.

| Group | What |
|---|---|
| `D0` | 0 line height, 1 margins, 2 line spacing, 4 tab stops, 5 margins at the top and the bottom, 6 justification, 7 what a page does without, 8 where the page number is, 9 room around paragraphs, 12 first line, 13 no lines alone, 14 hyphenation |
| `D1` | 0 colour, 1 font, 2 size, 3 more room between lines, 4 how large the large and small sizes are |
| `D2` | 1 columns, 2 what the numbers of an outline are like, 3 those of footnotes |
| `D3` | 0 what decimal tabs stand on, 1 underlining, 3 and 12 the next number of an endnote and a footnote, 4 the page number, 5 numbers of lines |
| `D5` | 0 and 1 the headers A and B, 2 and 3 the footers: 3 on all pages, 2 on odd ones, 1 on even ones |
| `D6` | 0 a footnote, 1 an endnote |
| `D7` | Marks for lists and indexes, and references |
| `D8` | 0 date or time, 1 the number of a paragraph, 4 of a box, 6 of the page, 7 and 8 of a note |
| `D9` | 1 so many lines on one page, 2 a bookmark, 3 a link |
| `DA` | 0, 1 and 3 a box with a picture, 2 one with text, 4 a formula, 6 a drawn line |
| `DB` | 1 a style starts, 0 its codes end, 2 it ends, 3 the style that the document starts with |
| `DC` | The end of a line. 0 where the program broke it, 2 a hard return, 4 in a word, 6 a hard return that has no line at the top of a page, 7 a hard page, 8 a new column, 10 a hard return of another program, 12 after a hyphen, 14 and 16 in a word with a hyphen, 22 a cell, 24 a row, 26 the end of a table. One more: the same, where a page ends |
| `DE` | 1 a field to be filled in, by its name |
| `DF` | Lines and what is behind: 0 of letters, 1 of paragraphs, 2 of columns, 3 of pages |
| `E2` | Tables: 1 a table with its columns and lines, 2 a cell over more columns and rows, 3 to 6 its lines, 7 to 10 their colours, 11 what is behind it, 13 where its text stands, 15 how high the row is |
| `E3` | What a cell works out |

## What is read

| In the file | In the document |
|---|---|
| Returns, and the ends of lines that WordPerfect made | Paragraphs; nothing, or the space that the line ended with |
| Characters | Unicode, by WordPerfect's number, and without one by that of the Macintosh. The signs of Symbol, Zapf Dingbats and such keep their numbers in those fonts |
| Fonts, sizes, attributes, colours | The properties of the characters after them |
| Margins, indents, spacing, justification, tab stops, lines and shades around paragraphs | The properties of the paragraphs that start after them |
| Tabs, centred and flush right text | Tabs with a tab stop of the paragraph. The file says how much room a tab took, and not to which stop it went: that is found from about how wide the text is. A line that is centred or flush right as a whole is a paragraph that stands so |
| Paper, margins at the top and bottom, headers, footers, page numbers, columns | Sections, as for version 5 |
| Tables | Tables, with joined cells, lines, colours and heights |
| Footnotes and endnotes | The same, with their first number, their kind of numbers and whether these start again on each page |
| Pictures | In the line. One that stands beside the text, or on a place on the page, is in the line too, and that is told |
| Boxes with text, and the text below a box | Paragraphs after the one that the box is in; told |
| A drawn line | The line below a paragraph. Its thickness is not known: it is 1 point |
| A formula | What was typed for it; told |
| Dates, page numbers, fields to be filled in, bookmarks, links | The same |
| The numbers of paragraphs | Items of a list, if the list shows the same |
| Styles | Styles for characters, with their name and look |

Text that was taken out, and that WordPerfect keeps for "undo", is not read.

Left out, and told: letters that are closer or further apart, lines around letters, columns and pages, numbers of lines, marks for tables of contents, lists and indexes, references, of which the text stays, what cells work out, of which the outcome stays, and sounds and other objects.

## Not known

The groups `D0` 10, `E2` 14 and `D9` 7 to 9; what the third value of a column of a table is; what the styles 5, 6, 8 and 9 of lines in tables look like exactly (they are read as lines of 4 and 6 points and as double ones); how thick a drawn line is; two of the flags of lines around paragraphs.
