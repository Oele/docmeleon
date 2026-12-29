# WordPerfect 6 and later

What this library makes of the documents of WordPerfect 6 for DOS and Windows and of all versions after it, which have the extension `.wpd`, and where it had to choose. They are quite other files than those of
[WordPerfect 5](wordperfect.md); what the two have in common in meaning is read and written in the same way. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file begins with `ff 57 50 43` and has a 2 at byte 10, so `is_wordperfect` is sure of it. A head leads to an index of packets: the fonts, the styles of boxes and lines, the texts of headers and notes, the pictures, the summary. After them comes the text. It is a row of bytes: ASCII, codes of one byte, codes of a fixed length, and groups with their length at both ends, which `codes` gives one by one. A group names the packets that go with it by their numbers.

`File::parse` keeps every byte, and `to_bytes` gives the same file. `File::parts` takes it apart and `File::from_parts` makes a file of packets and a text. A document with objects of other programs may be a stream in an OLE file; it is taken out of that. A file with a password gives `Error::Protected`, one of WordPerfect 5 `Error::UnsupportedVersion`.

## What is read

| In the file | In the document |
|---|---|
| Hard returns; soft returns and soft pages | Paragraphs; nothing, or the space that the line ended with |
| WordPerfect's own characters | Unicode, by the same table as for version 5. The others are � and are told |
| A hyphen where a line can end; one where it cannot | `-` for both |
| Characters on top of each other | A letter with its accents if they are that. Else they come one after another, and that is told |
| Codes for fonts, sizes, attributes, colours and languages | The properties of the characters after them. "Bold" and "Italic" at the end of a font's name count as that. Whether a font has serifs, is for script or has letters that are all as wide is kept where its name does not tell it: names are right more often than files, some of which say of Arial what is so of Courier |
| Codes for margins, indents, room, spacing, justification, tab stops, lines and shades around paragraphs | The properties of the paragraphs that start after them |
| Text that is further down than it would be ("advance") | Room between paragraphs, if it holds for a whole line. Text that is higher up, or on another place in its line, is where it would be without that, and that is told |
| Tabs, centred and flush right text, indents | Tabs with a tab stop of the paragraph; an indent at the start is the paragraph's edge. The stops that a line does not use are kept only if they are not the usual ones, or lie before the place where the lines after the first start |
| "Block protect", "conditional end of page", "keep lines together" | Paragraphs that are kept together and with the next |
| Paper, margins at the top and bottom, page numbers with the text around them | A section. A code in the middle of a page holds from the next page on, as in WordPerfect |
| Headers and footers A and B, for all, odd or even pages | The same. If the first page has none, or others, it has headers of its own |
| Newspaper columns; parallel columns | Columns; a table without lines |
| Tables | Tables, with joined cells, lines, shades, heights and headings |
| Footnotes and endnotes | The same, with their first number and kind of numbers |
| Boxes | A picture stands in the line, as WPG, with room around it where it keeps its own form in a box of another; larger, smaller or moved as the box says. One that is turned, turned over or in other colours stands there without that, and is told. A box with text becomes paragraphs after the one that it is in, and so does a caption |
| Lines that are drawn | One from left to right that is alone in its line of text: the line below a paragraph without text. One as wide as the text, in a paragraph with text: the line below that. Both are told as nearly the same |
| A formula | The text that was typed for it |
| Bookmarks and links | The same |
| Hidden text | The same |
| The number or the sign of a paragraph, of an outline or a list | An item of a list, with the label as the file shows it. See [below](#styles-and-lists) |
| Styles | Styles for paragraphs or characters, with their name and look. See [below](#styles-and-lists) |
| The summary | Title, subject, author, keywords and comment |

Left out, and told: comments, marks for tables of contents, lists and references, codes for merging and for sums, sound and other objects, other lines that are drawn, lines between columns and around the page, line numbers, text at a place of its own on the page, watermarks, large first letters, how wide letters and spaces are, pairs of letters that come closer, what changed since a document was reviewed, and what else the summary says, such as dates and who typed the text.

Left out without a word: how far spaces may be stretched to fill a line, where words may be broken, and what WordPerfect worked out for the screen and the printer.

Text that was deleted, but that WordPerfect keeps to put back, is not read.

## Styles and lists

A style that text uses is a style of the document. One that WordPerfect puts around whole paragraphs is for paragraphs, one with an end in the text is for characters. The text names it and says only what the style does not, so all looks as it did.

- What a style says is what its codes come to in a document without other codes: those for the whole paragraph and those before its text. Text, lines and numbers that a style puts in are in the text as well, and are read from there.
- WordPerfect's own styles have a number and no name in the file. They get the usual names: "Heading 1" to "Heading 8", which have that level in an outline, "Level 1", "TOC 1", "Caption" and so on. Of two styles with the same name the second gets a number.
- Nothing can say that a text has no font, size or language of its own. Where a style names one and some of its text has none, the style does not say it.
- A style that starts in a paragraph where there is text already belongs to the next one; for the first that is told. So is a style that the file does not have.
- The style that a text starts with, which holds for all of it, is only its look. What the Enter key does in a style, and which style comes next, is not read.

A number is an item of a list if it starts its paragraph and the list then shows the same label with the same look. The kinds of numbers come from the file's definition of the outline, and what stands around the number from the first item of each level. An item says its number itself where the count would come to another one. Headers, footers and notes count each for themselves.

- Tabs before a number only say where the first line starts. One word before it ("Article 1") belongs to the label.
- A level has one label, one look for it, and one answer to whether a tab comes after it. If an item has another label, or another look than most, it stays text. So does a number in the middle of a line, one of a kind that lists do not have, and one that is not right by the numbers around it. That is told.
- Some lists have no codes for numbers, only a style with a sign and an indent before the text. Those are items with that sign.

## What is written

One kind of file for WordPerfect 6 and all later versions. It has nothing in it of where lines and pages end, so WordPerfect works that out itself. What has no place is told as a loss, but its words stay:

- a style is the look that it gives;
- numbers and signs of lists are text;
- fields other than page numbers, the date and links are what they showed last;
- a table in a cell with a note in it is lines of text;
- a note in a header or a note is text below the paragraph, with a `*`;
- text in capitals only for show is written in capitals;
- the text of cells that are joined comes together in the first of them, and cells have room beside their text only;
- pictures that are not WPG are left out: WordPerfect shows no others from such a file.

A character that WordPerfect has not is a `?`, or a bullet if it is the sign before an item of a list. A space of another width is a space, and what is not seen, such as the sign that joins two letters, is left out. Signs of the fonts Symbol and Wingdings, which many programs put before such items, become the characters that they show.

A table in a cell is a table in a box with a text, as WordPerfect has no other place for it. The box is as wide as the cell and stands in a line of its own.

The room between two paragraphs is that below a hard return, as in WordPerfect. Where a document leaves only the larger of the room below the one and that above the other, so does the file. What has no paragraph before it (at the top of a page or a cell, or after a table) is itself further down.

How high things are is known only to a program that lays text out, so the height of a header, which is in the file, is worked out from its fonts and the number of its lines.

Where a first page has headers of its own, the code for the others comes after the first paragraph.

## Where the files are otherwise than the description

- A cell that is under another one has bit 7 set in the number of columns that it takes, not in that of the rows.
- Tab stops that go along with the margin go along with the left indent of the paragraph too. The description does not say so. The places that WordPerfect noted with its tabs fit that in 254 cases, and only the margin in 6, all in one file.
- A margin can be one that is wider than any paper; it is taken for a mistake.
- Places in a box count from the edge of the box, not from that of the paper.
- What a code for a tab notes of where the text went on is first or last in what follows, by the version. The one that is a tab stop is taken.
- The code that changes the size of a font names a font as well. The description says that it is the font from before; we take none from it. LibreOffice takes it for a new one.

LibreOffice shows the picture of a box only if the style of the box says that there is a picture in it, and that is how it is written here. In a box with a text it has a font of its own, not that of the document, so what is written here says the font there once more.

## On what this rests

On 2026-12-28:

- 30,000 random documents written, read, and written and read again: every letter is there, those of notes too. Fewer than 1 in 50 is still a little different after the second time, all in heights that are estimates, in margins that two parts of the text have about equally often, or in an empty line between a table and a new page. 30,000 files of random codes and as many damaged ones are read without harm, and so are 16,640 damaged copies of the files below. By themselves the tests take fewer; `DOCMELEON_SEEDS` and `DOCMELEON_FROM` set how many.
- 416 files of WordPerfect 6 and later that others made. Files made of their parts have the same parts. Read and written, all have their words, and written again 328 are the same documents; the others differ in the looks of the end of an empty paragraph, in heights that are estimates, and in which of two sections on a page has the header.
- 108 of the 416 have styles or lists: 280 styles, and 730 items of 83 lists, of which 17 say their number. For every item the list shows the same label with the same look as the file. 4 numbers stay text, and in one file two places have only the look of their style. Resolved, every paragraph and letter looks as it does without styles and lists, in 2,700 damaged copies too.
- Those 108 saved as .docx and OpenDocument and laid out by LibreOffice: the same words and labels as when they are saved without styles and lists.
- 1,398 RTF documents, 648 of .docx and 416 of OpenDocument, saved as WordPerfect: all letters are there but those that WordPerfect does not have, which are question marks and told.
- The 416 saved as .docx, OpenDocument and RTF: all letters are there.
- LibreOffice 26.2 opens all 416 as this library wrote them. Beside the originals in LibreOffice, 274 show exactly the same lines on paper, and of all lines 85,668 of 107,126 are the same. In 59 there are more or fewer pages, for instance where LibreOffice starts one at every set of columns side by side in the original, or takes edges that change in the text as those of the page.
- What this library reads was laid beside what LibreOffice reads, both as OpenDocument text: 147 show the same lines, and 79,661 of all 108,408 lines are the same. Where they differ was looked at paragraph by paragraph, and the description and what WordPerfect noted in the files decided.

Not tested: any of it in WordPerfect itself. LibreOffice leaves out lines that are drawn, lines around paragraphs and text that is further down, so those were not seen in any program.
