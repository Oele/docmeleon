# Hangul

What a document of Hangul (한/글, `.hwp`) is made of, and what this library makes of it. Hangul is the word processor of Hancom, and most documents of Korean offices are made with it. This library reads the files of versions 2.1 and 3 (for DOS and Windows, up to about 2000) and those of version 5, which Hangul has written since 2002. It does not write them.

## The condition, and why this is off

Hancom has published what is in these files, on [its site](https://www.hancom.com/support/downloadCenter/hwpOwpml) (read on 2026-12-30). Anyone may use that freely. In return, a product that was made with it has to say so. This one was:

> 본 제품은 한글과컴퓨터의 ᄒᆞᆫ글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.

This product was developed with reference to the published documents on Hancom's Hangul document file (.hwp).

So this format is the only one that is not there unless you ask for it: turn the feature `hangul` on, of `docmeleon` or of the program. **Who builds a product with it has to show the Korean sentence** in the interface, the manual, the help and the source of that product, as far as it has them. It is in the constant `docmeleon_hangul::NOTICE`; the program shows it with `--formats` and `--help`.

Hancom says two more things that one should know. Its documents may be passed on only as they are and in their latest version; they are not in this library. And it keeps the right to act against anyone who gets exclusive rights, a patent for instance, on the basis of what was made with the documents, and uses these against Hancom.

What follows is told in our own words. Where files show something else than the documents say, or something that they leave out, it says so. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## Version 3

One stretch of bytes; numbers have the low byte first, and lengths are in 1/1800 inch. It begins with `HWP Document File V3.00` and 7 more bytes. Then come 128 bytes on the paper and 1008 with the title, the author and the like. If byte 124 of the first of these is not 0, all after them is packed, as in ZIP but without a head. Byte 96 is not 0 if there is a password: such a file is not opened.

Then come the fonts, seven lists of them (Korean, Latin, Chinese, Japanese, others, signs, and those of the user), the styles, the paragraphs, and at the end parts with a number and a length: pictures (1) and links (3).

**A paragraph** has a head of 43 bytes with whether it stands as the one before it, how many characters it has, how many lines, its style and the look of its first letters (31 bytes). If it does not stand as the one before, 187 bytes on that follow. Then come 14 bytes for each line that it had on the screen, which are not needed, then for each character whether it has another look, and then the characters, two bytes each. An empty paragraph ends a list of them.

**Characters** are not Unicode. From `8000` on they are syllables of three letters, five bits each. From `4000` on they are Chinese ones in the order of the Korean standard, and from `3400` on the signs of that standard, 96 to a row. The documents say no more than that of the signs. The others were found by what stands around them in files: lines, shapes, keys, quotes. A sign of which this does not say enough becomes `U+FFFD`, and that is told.

**Codes below 32** are more than a letter. Most have a length behind them and the code once more. 10 is a table, a box with text, an equation or a link, 11 a picture or a drawing, 16 a header or footer, 17 a note, 18 a number that the program fills in, 20 the numbers of pages, 28 the number of a heading. Notes count from 1, not from 0 as the documents say.

Files of version 2.1 are the same but for the heads of pictures. Older ones (1.2 and 2.0) are made in another way, and are not opened.

How a paragraph stands:

| At | What |
|---|---|
| 0, 2, 4 | The left and the right margin, and how much farther in the first line is. If that is below nought, the first line stands at the margin and all others farther in |
| 6 | The height of a line: percents of the size of the letters or, with the highest bit, a length |
| 8, 183 | The room below and above |
| 11 | 0 both sides, 1 left, 2 right, 3 centered |
| 12 | 40 tab stops of four bytes: kind, dots before it, place from the margin |
| 172 | How many columns, the line between them, and the room at 174 |
| 180, 181 | How dark it is behind the paragraph, and whether a line is around it |

A table has a record of 27 bytes for each cell, with where it is, how large, and its lines. It has no rows: cells touch each other, now and then a unit or two beside it. The rows and columns are made out of the edges.

## Version 5

An OLE file. `FileHeader` has the version and bits: packed (1), a password (2), for distribution (4), managed rights (16). `DocInfo` has what the text refers to, `BodyText/Section0` and on the text, `BinData` the pictures. All but the first are packed as in version 3 if that bit is there.

A stream is a row of records. Four bytes tell the kind (10 bits), how deep it stands (10) and its length (12; if all of these are ones, the length follows). A record belongs to the last one before it that is less deep.

Lengths are in 1/7200 inch. But **those of paragraphs** (margins, room above and below, lines, tab stops, and how far tab stops are apart) are twice as fine. The documents do not say it; the places of the lines, that a file has too, show it.

| Kind | What |
|---|---|
| 17 | How many there are of each of the next ones |
| 18, 19, 20 | Pictures and objects; fonts; lines and what is behind something |
| 21, 25, 26 | How letters look, how paragraphs stand, styles |
| 22, 23, 24 | Tab stops, numbers, bullets |
| 66, 67, 68 | A paragraph: how it stands, its text in UTF-16, and from which letter on it has which look |
| 70 | Marks on stretches of the text: a colour behind it, or a change that was tracked |
| 71 | A control: its name of four letters says what it is |
| 72 | A list of paragraphs in it: a cell, a box, a note, a header, a caption |
| 73, 74, 75 | The paper, how notes are numbered, lines around the page |
| 76, 77, 85, 88 | A shape, a table, a picture, an equation |

Codes below 32 in the text take the place of one letter or of eight. Those of eight have the name of the control that they stand for: `secd` a section, `cold` columns, `tbl ` a table, `gso ` a shape or a picture, `eqed` an equation, `head`, `foot`, `fn  ` and `en  ` headers, footers and notes, `%hlk` a link. 3 begins a field, 4 ends it.

What the documents have otherwise than files do:

- The part of a table with a border of its own has its first row before its first column, and so for the last ones.
- The line around a shape has four bytes for its width, not two.
- Lines from corner to corner are there only if their kind is not 0, whatever the bits say.
- Text that was taken out while changes were tracked has a mark of kind 17, text that was put in 16, and other looks 18.
- A picture has 75 units for each of its dots, by which one knows what was cut off. Newer files also have its own size.
- The numbers in circles from `U+F02B1` on are signs of Hangul's own.

**Documents for distribution** are made so that they can be looked at but not copied or changed. Hancom has published how their text is kept, and that would do to read it. This library does not, as the one who made such a document did not want it. They give an error, as files with a password or managed rights do.

## What becomes of it

Text, looks, fonts, styles, tab stops, paragraphs, lists, sections, columns, headers, footers, page numbers, notes, links, bookmarks, tables with joined cells, and pictures of the kinds that this library knows. What a font has another font for is kept.

- A language has a font of its own in a look, and a size too. A run is divided where the language changes, if that shows.
- Room between lines that is told in percents is so many of the size of the letters. It becomes *at least* a height, as the lines of other programs count from what the font says.
- A number before a paragraph becomes an item of a list if the lists of this library can have it, and else text. Hangul counts with Korean letters and words too: 가, 나, 다, or 갑, 을, 병.
- A box with text becomes a table of one cell, or text if no line is around it. A box that belongs to no place in the text comes after the paragraph that it hangs on. So does a caption, or before it if it is above.
- Of an equation the text of its script stands in the document: `1 over a`.
- A formula of the document (`%fmu`), a date and the like show what they came to.
- Signs over each other become a sign with the same look if there is one, such as a number in a circle, and else stand after each other.
- A space of fixed width becomes a plain one.
- A colour that goes over into others becomes the one between them.
- Changes that were tracked are as if they were accepted.

What changes something is told as approximated. Only the room between lines is not, as every document would have it, and neither is a caption above or below something.

Lost, and told: drawings without text, objects of other programs, charts, films and forms, pictures that are in a file of their own, letters that are wider or narrower than their font has them, marks of emphasis, lines above letters, remarks, entries of an index or a table of contents, the lines around a page, text behind the pages, a grid for letters, and lines from corner to corner in a cell.

Kinds that are in the documents but in none of the files that were at hand were written after the documents alone: in version 5 equations, endnotes, columns of different width and paper on its side.
