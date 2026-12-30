# Quill

What a document of Quill is made of, the word processor of Psion that came with the Sinclair QL in 1984 and was sold for other computers too (`_doc` on the QL, `.doc` elsewhere), and what this library makes of it. It reads them and writes none.

We know of no full description. Two texts say how a file begins and which signs are in the text; the rest was worked out from 384 documents of the time and from what the manual says about pages. 383 of them are of the QL and one is of DOS, so that what is said of that rests on one file. One of the two texts says that Xchange, which had Quill in it, writes the same files; we have seen none that is known to be of it. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

Numbers begin with their highest byte on the QL and with their lowest under DOS.

| Place | What |
|---|---|
| 0 | 20, how long this is, in a word |
| 2 | `vrm1qdf0` |
| 10 | Where the text ends and the table of paragraphs starts, in a long |
| 14 | How long that table is |
| 16 | How long the next one is, which says what room in the file is free |
| 18 | How long the last one is: pages and tab stops |

The text starts at 20. Its first paragraph is the header and its second the footer, also if they are not shown.

| Sign | What |
|---|---|
| `00` | The end of a paragraph, and of all looks |
| `09` | A tab |
| `0c` | A new page, mostly in a paragraph of its own |
| `0f`, `10` | Bold and underlined: on, and off where it comes again |
| `11`, `12` | Lowered and raised, in the same way |
| `1e` | A hyphen where a word may be broken |

Letters are those of the QL, which has £ for the sign `` ` `` and letters of its own from `7f` to `bf`, or code page 437 under DOS.

**Paragraphs.** The table has four words: 14 for how long an entry is, a number, how many there are, and for how many there is room. The first entry is of no paragraph. Each of the others has

| Place | What |
|---|---|
| 0 | Where the paragraph starts, in a long |
| 4 | How long it is, with the sign at its end |
| 7, 8, 9 | The columns of its left edge, of its first line and of its last letter, counted from 0 |
| 10 | 0 left, 1 in the middle, 2 filled at both sides, in the lowest two bits |
| 11 | The number of its tab stops |

In three files a paragraph has a sign for its end before its length is over. What comes after it looks like letters of an older text.

**Pages.** Heights are in lines. The places are not the same under DOS:

| QL | DOS | What |
|---|---|---|
| 0, 6 | 0, 4 | Free lines at the bottom and at the top |
| 2 | 1 | Free lines between two lines |
| 3 | 2 | How long a page is; 0 for a text without pages |
| 4 | 3 | The number of the first page |
| 8 | 10 | How many words there are, in a word |
| 10, 12 | 12, 14 | How much room there is for tab stops, and how much they take |
| 14, 15 | 16, 17 | Where the header and the footer are: 0 nowhere, 1 left, 2 in the middle, 3 right |
| 16, 17 | 18, 19 | Free lines between each and the text |
| 18, 19 | 20, 21 | Whether each is bold |
| 20 | 22 | Tab stops |

A row of tab stops begins with its number and its length in bytes, with these two. Each stop has a column and a kind: 0 left, 1 in the middle, 2 right, 3 on the decimal point. Two more bytes are counted with them, mostly zeros. What is behind those is left over.

In a header and a footer `nnn` is the number of the page, `rrr` that in Roman numerals and `aaa` that in letters. It may be in capitals.

## What is read

| In the file | In the document |
|---|---|
| Paragraphs, looks, tab stops | The same |
| The columns of a paragraph | Indents. The left margin of the pages is at the first column that is in use, and the right one where most paragraphs end |
| A new page | A paragraph that starts a page, or a break in the text where letters follow |
| Free lines between lines | The line spacing |
| Pages, the header and the footer, the number of the page | The same. A header stands between the edges of the text, or goes beyond them if it is longer: it is one line |

The font is Courier New of 12 points, ten letters to an inch, and there are six lines to an inch: all letters of the program are as wide. A file does not say how large its paper is. It is A4, on which 70 lines go, and longer or wider if the text needs it. The text gets half a line more room than the file says, so that all lines of a page have a place on it.

Told as lost: signs that are not known. If a table is damaged or not there the text is read all the same, each paragraph as the one before it, and that is told. So are letters behind an end that came too early: they become paragraphs of their own.

Not told: how the screen was, and the text of a header or a footer that the file does not show.

A file is taken for one of Quill if it begins with the length 20 and `vrm1qdf0`. Files of the database that came with it have `vrm1dbf0` there.
