# RTF

What this library makes of Rich Text Format, and where it had to choose. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is a row of tokens: braces, control words, control symbols, bytes as `\'hh`, runs of text, line ends that mean nothing, and
the data of `\bin`. `File::parse` accepts all that begins with `{\rtf` and keeps every byte, so `to_bytes` gives the same file. Braces that do not match
are no reason to refuse a file: the reader closes what is open at the end, and stops where the first group ends.

## What is read

| In the file | In the document |
|---|---|
| `\ansi`, `\mac`, `\pc`, `\pca`, `\ansicpg`, `\fcharset`, `\cpg`, `\u`, `\upr` | Unicode. The font's character set goes before the document's |
| A font with `\fcharset2` | The codes, at U+F000 and up, with the font |
| `\stylesheet` | Styles for paragraphs and characters, each with only what differs from the one it is based on |
| `\deff`, `\deflang`, `\defchp`, `\defpap` | The document's defaults |
| `\trowd` … `\row`, `\nestcell` … | Tables, in each other too. Cells that are one with the cell at their left (`\clmrg`) become one cell |
| `\chftn` with `\footnote` | A note with a number |
| `\field`, `\chpgn`, `\chdate`, … | Fields, with the result the file has |
| `\pict`, `\shppict` | Pictures, with the size at which they are shown and what is cut off |
| `\shp`, `\do`, `\object` | Only a text, a picture or a result in them, told as a loss |

Lists keep their numbers and dots as text. Changes that were tracked are read as if they were accepted. Bookmarks, comments, and lines and
shades of paragraphs have no place in the document yet. Each of these is told.

## Styles and the text

RTF repeats in the text all that a style says, for programs without styles. So what a paragraph or a piece of text says is compared with what its style comes to, and only
the difference stays with it. A property that the style has and the text does not repeat is off in the text: that is what the
specification says of `\plain` and `\pard`.

The style sheet, too, says of each style all that it comes to. In files by LibreOffice it says only what differs from the style it is based on, and the text
does not repeat what the other said; the reader follows that where the file names LibreOffice as its maker.

The writer does the reverse, and gives all text everything that it comes to.

## Where programs differ

- **The end of a note.** `\par` stands between the paragraphs of a note. One at its end gives an empty paragraph more, in LibreOffice too. In
  headers, cells and the main text it ends a paragraph, and nothing follows it.
- **`\uc0`.** LibreOffice 26.2 forgets in headers, footers and notes that the start of a file has it, and leaves out the character after each
  `\u`. The writer always writes `\u` with one character to stand in for it.
- **Cropped pictures.** The size shown is that of the picture less what is cut off, times the scale. LibreOffice 26.2 takes off what is cut only if
  the scale is not 100 percent. So the writer gives a cropped picture twice as large, at 50 percent.
- **A scale of 0 percent** is one below 1 percent, rounded down. LibreOffice writes it for small pictures. The reader takes half a percent, and tells it.
- **Double spaces.** LibreOffice 26.2 reads each of them as a thin space (U+2006) and a space. The file does not cause it.
- **Rows without a definition.** LibreOffice sometimes writes the definition of a row after its cells. Such cells get no width.
- **A paragraph after a table.** Word and LibreOffice always have one. The document has it only if the file does.

## On what this rests

On 2026-12-27:

- 8,000 random documents written, read back and the same; 16,000 damaged files read without harm. By themselves the tests take fewer; `DOCMELEON_SEEDS` and
  `DOCMELEON_FROM` set how many.
- 279 documents, converted from old formats to RTF by another program: all read without a loss, and with the same text after saving and reading again.
- 46 of those shown by LibreOffice 26.2 before and after, 121,869 words: 41 have every word in the same place. In 3 others the original loses characters
  after `\uc0` (above) and ours does not. In one, text stands 3 points lower after a page break. In one, with pages full of lines that have to stay
  together, LibreOffice leaves out another page break than it does in the original.
- The same 46 as LibreOffice writes them itself: 40 the same. In the other 6 words stand up to 5 points off, by the size of a small picture or by the font that
  LibreOffice takes for signs that are not in the document's.
- 20 MB of text is read in a second. Files made to take much memory or time stop within 5 seconds.

Not tested: any version of Word, files that Word wrote, and how colours, lines and shades look. Of 30 random documents, LibreOffice crashed
on one and took more than 25 seconds for six, on a busy computer; why is not known.
