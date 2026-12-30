# DeskMate

What a document of Text is made of, the word processor in DeskMate, which Tandy gave with its computers with DOS (`.doc`, often sent on as `.txt`), and what this library makes of it.

No description of the format was found: it was worked out from 51 documents. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

| At | What |
|---|---|
| 0 | 0D, `DOC`, 00 |
| 5 | 11 bytes that say nothing about the document, as far as is known: they are the same in files that have nothing else in common |
| 16 | How many lines a page has: 60 mostly, also 55, 63 and 66 |
| 17 | Four bytes, 0 in all files but one |
| 21 | 01 |
| 22 | The text, up to 1A |

Letters are those of the first PCs (code page 437). A paragraph ends with 0D 0A and runs on until then. Between the letters there are codes:

| Bytes | What |
|---|---|
| 09 | A tab |
| 10, 11 | Not underlined, underlined |
| 12, 13 | Not bold, bold |
| 03, three bytes, 04 | How many letters paragraphs are indented from here on: the first line, the other lines, the right side |
| 05, a byte, letters, 06 | Something that is filled in. With 09 it is the number of the page, and the letters are `###` |
| 01, a length in four bytes, a drawing, the lower half of the length, 02 | A drawing, with lines and with letters made of lines |

### How it was found

- Lines of forms have blanks between 11 and 10, where something is to be written: that is underlined. Headings are between 13 and 12. That these are bold is taken for likely, not proven.
- A line has 70 letters. In one document the ends of the paragraphs had been filled up with blanks when it was sent: with lines of 70 letters and a blank all of it stands in its place, and the first of the three numbers counts for the first line only.
- To put a line in the middle the program sets that number to half of what is left of 69 letters, the lower one.
- Two long documents have the number of the page typed at the top of each page. With 70 letters on a line and 55 lines on a page, as the head says, each of the ten numbers comes out on a page of its own, and all but the first ones on its first line.

## What becomes of it

Paragraphs run on, in Courier of 12 points. The page is Letter with the text in the middle, as the file says only how many lines and letters there are. If one in twenty lines is a little longer than 70 letters, and more of them are than run on, somebody ended the lines by hand at the edge of the screen: then the margins are smaller, so that they stay whole.

A line that the program put in the middle is centered. The number of the page is a field in the text, where it stands.

## Told as lost

- Drawings. How they are framed is known, and that they have lines and letters with places in them, but they are not read: two documents have them.
- The four bytes of the head that are not known, if they are not 0.
- Something filled in that is no number of a page: what stands for it stays as text. None was seen.

Not known is how far tab stops are apart: 5 letters are taken, as twelve tabs stand on one line of a document. Not tested: DeskMate itself.
