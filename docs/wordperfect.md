# WordPerfect 5.0 and 5.1

What this library makes of the documents of WordPerfect 5, WordPerfect Corporation's word processor for DOS of 1988 and 1989, and where it had to choose. The versions for Unix and for Windows up to 5.2 have the
same files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file begins with `ff 57 50 43`, so `version` is sure of it. A head of 16 bytes leads to blocks of an index, those to packets (the summary, the fonts, the codes that hold from the start, pictures, styles), and
after them comes the text. The text is a row of bytes: ASCII, codes of one byte, codes of a fixed length, and codes with their length in them, which `codes` gives one by one.

`File::parse` keeps every byte, and `to_bytes` gives the same file. `File::parts` takes it apart and `File::from_parts` makes a file of 5.0 or 5.1. A file with a password gives `Error::Protected`, one of WordPerfect 6
or later `Error::UnsupportedVersion`: [those](wordperfect6.md) have a reader of their own, `six`.

## What is read

| In the file | In the document |
|---|---|
| Hard returns; soft returns and soft pages | Paragraphs; nothing, or the space that the line ended with |
| WordPerfect's own characters | Unicode: 1,371 of the 1,454 of 5.0 and 1,528 of the 1,618 of 5.1. The others are � and are told; most are parts of signs that are built of several |
| A hyphen where a line can end; one where it cannot | `-` for both |
| Codes for fonts, sizes and attributes | The properties of the characters after them. The size is that of the font that the code names, for the large and small attributes too. The file has a bit for each kind of serifs and for script; which family that makes is kept where the name of the font does not tell it |
| Codes for margins, spacing, justification, tabs | The properties of the paragraphs that start after them |
| Tabs, centred and flush right text, indents | Tabs with a tab stop of the paragraph; an indent at the start is the paragraph's edge. The stops that a line does not use are kept only if they are not the usual ones, or lie before the place where the lines after the first start |
| Text after a code that brings it back to the left | The first line's place |
| "Block protect" and "conditional end of page" | Paragraphs that are kept together and with the next |
| Room below a hard return | Room below the paragraph. The last line of a cell, a header or a note has none |
| Text that is further down than it would be ("advance") | Room between paragraphs, if it holds for a whole line. Text that is higher up, or on another place in its line, is where it would be without that, and that is told |
| Paper, margins at the top and bottom, page numbers | A section. A code in the middle of a page holds from the next page on, as in WordPerfect |
| Headers and footers A and B, for all, odd or even pages | The same. If the first page has none, or others, it has headers of its own |
| Newspaper columns; parallel columns | Columns; a table without lines |
| Tables | Tables, with joined cells, lines and shades |
| Footnotes and endnotes | The same. A note that WordPerfect numbered anew only says so in a loss |
| Boxes | A picture stands in the line, as WPG with the head of a file of its own, and lies in its box as in WordPerfect: in its own form, larger or moved as was asked. One that is turned is told. A box with text becomes paragraphs after the one that it is in, and so does a caption |
| Lines that are drawn | One from left to right that is alone in its line of text: the line below a paragraph without text. One as wide as the text, in a paragraph with text: the line below that. Both are told as nearly the same |
| A formula | The text that was typed for it |
| The number or the sign of a paragraph in an outline | An item of a list, with the label as the file shows it. See [below](#styles-and-lists) |
| The summary | Title, subject, author, keywords and comment |
| Styles with an end in the text | Styles for characters, with their name and look. See [below](#styles-and-lists) |
| Styles that hold from one place on | The look that they give. That is told |

Left out, and told: comments, marks for tables of contents, lists and references, codes for merging and for sums, other lines that are drawn, line numbers, text at a place of its own on the page, how wide letters
and spaces are, pairs of letters that come closer, text from right to left, codes for a printer, and what else the summary says, such as the date and who typed the text.

Left out without a word: how far spaces may be stretched to fill a line, where words may be broken, and what WordPerfect worked out for the screen and the printer.

## Styles and lists

A style of WordPerfect 5 holds from one place in the text to another, whether that is a word or ten paragraphs, so it is a style for characters here. What it says of margins and the like is said by the paragraphs. The text says only what the style
does not, so all looks as it did. The styles of an outline are named after it, with the number of their level. A style that stays on to the end of the text has no such place, and is only its look.

A number is an item of a list if it starts its paragraph and the list then shows the same label with the same look; the rest is as in [version 6](wordperfect6.md#styles-and-lists). What the numbers of each level look like is in a code before
them. A text without that code has the outline that WordPerfect has of itself: I. A. 1. a. (1) (a) i) a). A sign is one only if the text shows the sign that the code names.

## What is written

A file of WordPerfect 5.1. It says that it has to be formatted, so WordPerfect works out the lines and pages itself when it opens the file, for the printer that it has. What has no place is told as a loss,
but its words stay:

- a style is the look that it gives;
- fields other than the page number, the date and the time are what they showed last;
- a new line in a paragraph is a hard return, and so the paragraph is parted there;
- text in capitals only for show is written in capitals (a `ß` becomes `SS`);
- a table in a table, a header or a note is in a box, which WordPerfect allows there, or lines with tabs where its cells begin;
- the text of cells that are joined comes together in the first of them;
- a note in a header, a note or a box is text below the paragraph, with a `*`.

The room between two paragraphs is that below a hard return. Where a document leaves only the larger of the room below the one and that above the other, so does the file. What has no paragraph before it (at the top of a page or a cell, or after a table) is itself further down.

A line below a paragraph without text is drawn, in black or grey. Other lines and colours around paragraphs are left out, and told.

Hidden text is shown. Left out are backgrounds of text, the space between letters, languages that WordPerfect does not know, text from right to left, and pictures that are not WPG. What is cut off of a picture is kept by how much larger it is than its box, in hundredths, and how far it is moved, so that it comes back within a hundredth of the size.
Raised and lowered text becomes superscript and subscript. A character that WordPerfect has not is a `?`, or a bullet if it is the sign before an item of a list; signs of the fonts Symbol and Wingdings become the characters that they show. A space of another width is a space, and what is not seen, such as the sign that joins two letters, is left out.

How high things are is known only to a program that lays text out, so three things are estimates:

- "Auto" line height goes by the letters' size, as WordPerfect's for Courier. WordPerfect takes 1.13 times that for some other fonts.
- A header has a height in the file. It is worked out from its fonts and the number of its lines.
- Where a first page has a header of its own, the code for the others comes after the first paragraph.

A paragraph has at most forty tab stops, and a page 24 columns.

## On what this rests

On 2026-12-27:

- 17,000 random documents written, read, and written and read again: every letter is there, those of notes too. Fewer than 1 in 100 is still a little different after the second time, all in heights
  that are estimates, in margins that two parts of the text have equally often, or in an empty line where columns start. Damaged files are read without harm. By themselves the tests take fewer;
  `DOCMELEON_SEEDS` and `DOCMELEON_FROM` set how many.
- 70 documents of 5.0 (30) and 5.1 (40) that others made. Files made of their parts have the same parts. Read and written, all have their letters, and written again they are the same documents.
- 2,550 RTF documents and 5,164 of MacWrite and WriteNow, most of the last from experiments, saved as WordPerfect: all words are there. What differs is a `ß` in capitals and Vietnamese letters without their accents.
- The 70 saved as RTF, MacWrite and WriteNow: all words are there.
- LibreOffice 26.2 opens all 70 as this library wrote them. Beside the originals in LibreOffice, 33 show exactly the same words on paper and 43 have as many pages. The others differ in where words are broken
  at the end of a line, in how often a header is repeated, and in fonts. One with 767 ends of columns in its 66 pages has 79 there, and the original 773.
- 146 documents, those 70 among them, for styles and lists on 2026-12-28. 8 have 67 styles, and 64 have 10,255 items of lists, of which 47 say their number. For every item the list shows the same label with the same look as the file. 32 numbers in
  three files stay text, and 24 styles that hold from one place on are only their look. Resolved, every paragraph and letter looks as it does without styles and lists.
- The 70 of them with styles or lists, saved as .docx and OpenDocument and laid out by LibreOffice: the same words and labels as when they are saved without. A list that begins with an item of its third level goes on with 1 at
  the first level in the file, where Word and LibreOffice count 2, so that item says its number.

Not tested: any of it in WordPerfect itself.
