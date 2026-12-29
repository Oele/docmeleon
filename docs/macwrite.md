# MacWrite 1 to 5

What this library makes of the documents of MacWrite, Apple's word processor of 1984 to 1989, and where it had to choose. [MacWrite II](macwrite2.md) and Pro have formats of
their own. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

The document is in the data fork; on a Macintosh its type is `WORD` and its creator `MACA`. There is no signature. The first number is 6 in files of version 4.5 and
later, and 3 in those of 2.2 and older. `is_macwrite` looks whether the numbers and places after it lead to a paragraph in the file, so its yes is a "maybe".

`File::parse` keeps every byte, and `to_bytes` gives the same file. `File::parts` takes it apart: three windows (the main text, the header and the footer), each a row
of rulers, texts, pictures and page breaks, and the places of the page number, the date and the time. `File::from_parts` makes a file of version 6.

The resource fork is not read. Two things in it matter to few documents:

- the letters of packed text (`STR ` 700), if they are not those of English MacWrite: `File::with_letters` takes them;
- the names of the document's fonts (`STR ` 801). Without them a font is known by the number that Apple gave it, and one with another number becomes Geneva. That is told; it is so
  in 19 of 247 documents.

## What is read

| In the file | In the document |
|---|---|
| Rulers, in dots of the printer from an inch right of the paper's left edge | The properties of the paragraphs after them. The page's margins at the left and the right are those that most of the text has |
| The print record | The paper. MacWrite has no margins at the top and the bottom: the header and the text start where the printer does. The record itself is kept, as MacWrite's own |
| One and a half and two lines; six lines to an inch | 1½ and 2 times the letters' height; exactly 12, 18 or 24 points |
| The size and the font of most of the text | The document's defaults |
| Size, style and font of characters | The same; superscript and subscript as the program that shows them does it |
| Codes 0x11 to 0x14 in Chicago | ⌘ ✓ ◆ and the apple, with which manuals wrote what keys to press |
| Text in Symbol and Zapf Dingbats | The codes, at U+F000 and up, with the font |
| Code 0xDB | ¤, which it was until 1998 |
| Other control characters | Nothing. That is told |
| A text without a carriage return, with another text after it | One paragraph with that. An empty text after it stays by itself |
| Pictures | A paragraph with the picture, where it stood |
| A title page | A first page that differs, without header and footer |
| A header or footer that was taken out, whose text MacWrite keeps | Nothing: MacWrite does not show it |
| The page number, the date and the time in a header or footer | Fields in the text (below) |

The page number, the date and the time are icons that the user puts anywhere on the header; MacWrite prints them over the text. The reader looks which letters stand
at that place, by about how wide letters are, and puts the field in the spaces that were left for it, or beside the word there. Where there is no
text, it adds a tab and a stop.

## What is written

Version 6, without packed text. What MacWrite has no place for is told as a loss, but its words stay:

- a table's rows are lines with tabs where the cells begin;
- a footnote comes after the paragraph that names it, and an endnote after the text, with their numbers as digits;
- fields in the main text are what they showed last, if the document says so;
- there is one header and one footer: of several, the first that says something;
- a paragraph with a picture, a new line or a page break in it is parted there;
- hidden text is shown.

Properties: right tabs are decimal ones, which do the same with text that has no point; centred tabs are left ones; leaders, room between paragraphs, colours, lines through text and
languages are left out. If the document says how far its default tab stops are apart, those that a paragraph uses are in its ruler. Lengths are rounded to dots of the printer,
which is not counted as a loss. Neither is it that MacWrite does not keep single lines from standing alone on a page.

If there is a header and the text begins further down than the header ends, empty lines below the header make that room, as users did it.

A picture has to be a QuickDraw picture of at most 65,527 bytes; others are left out. A window has room for 4,095 rulers, texts, pictures and page breaks: a longer
document is refused.

## On what this rests

On 2026-12-27:

- 30,000 random documents written, read, and written and read again: what MacWrite has a place for stays the same. 24,000 damaged files read without harm. By themselves the tests take fewer;
  `DOCMELEON_SEEDS` and `DOCMELEON_FROM` set how many.
- 247 documents of MacWrite 4.5 to 5.0. Files made of their parts have the same parts, and written and read again all 247 are the same documents.
- WriteThen's reader, which was compared with that of WriteNow 4, finds the same text, looks, rulers, tabs, page breaks and paper in all 247, and in all 247 as this library writes them.
- In 17 of them there are 23 page numbers, dates and times in headers and footers. All stand beside the same words as in WriteThen but for one, which this library puts after "Page #" and WriteThen before it.
- On the full pages of these documents text ends where the reach of the printer ends, less the header and the footer, and it starts right below the header: that is where the margins at the top and the
  bottom come from.

Not tested: MacWrite itself, and whether it opens what is written here; a real document of version 2.2 or older, of which none was found (that part rests on the description and on files made
by hand).
