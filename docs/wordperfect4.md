# WordPerfect 4

What this library makes of the documents of WordPerfect 4.0 to 4.2, WordPerfect Corporation's word processor for DOS of 1984 to 1986, and where it had to choose. It reads them and does not write them. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is nothing but a text: ASCII, codes of one byte, and longer codes that start and end with the same byte, which `codes` gives one by one. Nothing in it says what it is. So `is_wordperfect` goes through all of it: every longer code has to end where it should, there is at least one such code or a pair of codes for bold or underlined text, and lines do not end as in a text of DOS. A file for which that holds *may* be one, and `docmeleon` says "maybe". Of more than 60,000 files of other kinds, from other word processors to plain texts of all sorts, it held for none. A text of WordPerfect without any code is a plain text and is refused, and so are most files with damage.

## What is read

| In the file | In the document |
|---|---|
| Hard returns; soft returns and soft pages | Paragraphs; a space |
| Characters that ASCII does not have, in the set of DOS (code page 437) | Unicode; for those below 32 the signs that DOS shows |
| A character on top of the one before it | A letter with its accent if it is that. Else they come one after another, and that is told |
| Bold, underlined once or twice, struck through | The same |
| Superscript and subscript, for one character; half a line up or down | Superscript and subscript. Of the last that is told |
| The pitch and the font | Courier New, so large that as many letters go in an inch; or Times New Roman if letters have widths of their own. Which font a number is, only WordPerfect's file for the printer said |
| Margins, tab stops of all kinds, columns: in characters from the edge of the paper | Lengths, by the pitch that holds there |
| Tabs, centred and flush right text, indents | Tabs with a tab stop of the paragraph; an indent at the start is the paragraph's edge. As all letters count as equally wide, it is known where each tab goes |
| Lines per inch, spacing | Exact line spacing |
| The length of the page, the top margin, how many lines are text | A section with that paper and those margins. How wide the paper is, the file does not say: 8.5 inches, or 11 or 14 if the margins need it |
| Headers and footers A and B, for all, odd or even pages; page numbers | The same |
| "Block protect", "conditional end of page" | Paragraphs that are kept together and with the next |
| Newspaper columns; parallel columns | Columns; a table without lines |
| Footnotes and endnotes, with their first number and kind of numbers | The same |
| The number of a paragraph in an outline | The number, worked out as WordPerfect does. That is told |
| The date or the time of today | A field |
| The summary | Author and comment |

Left out, and told: comments, marks for tables of contents, lists, indexes and references, codes for merging and for sums, line numbers, text at a place of its own on the page, a page that stands in the middle from top to bottom, codes for the printer, and the date and the typist in the summary.

What holds in every document of WordPerfect until a code says something else: Courier of 10 characters in an inch, 6 lines in an inch, margins at the 10th and the 74th character, a tab stop at every 5th, text that is flush on both sides, pages of 66 lines with 54 lines of text that starts after 6.

## What the description does not say

- A header or footer takes as many half lines from the text as its code says, and one line of those is empty: with one of 4 half lines pages of 108 are full at 104.
- An indent or a jump to the left with a zero, as in lists that WordPerfect made itself, goes to the next or the last tab stop.
- `^N` stands for the page number in headers, as `^B` does.

## On what this rests

On 2026-12-28:

- 33 documents of WordPerfect 4.2 that others made: all are opened. Saved as .docx, OpenDocument and RTF, all letters are there.
- Beside what LibreOffice 26.2 makes of them: every letter that it shows is there. Of the lines 2,600 of 7,346 are the same: it leaves out hyphens and headers, and the width of the paper is a guess.
- 30,000 files of random codes and as many damaged ones are read without harm.

Not tested: any of it beside WordPerfect itself. No real file had a footnote, so those are only read as the description has them.
