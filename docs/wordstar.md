# WordStar

What this library makes of the documents of WordStar, MicroPro's word processor for CP/M and DOS of 1978 to 1992, and where it had to choose. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A document of WordStar is its text, with codes in it. Bytes below 0x20 are print controls, which are switched on and off. A line that begins with a dot is a command: `.lm 5` is the left margin. A line that WordStar broke ends with a soft
return, `8d 0a`, and a paragraph with a hard one, `0d 0a`.

Up to version 4 that is all there is, and nothing says that a file is of WordStar. These versions set the eighth bit of the last letter of words. From version 5 on a file begins with a header of 128 bytes that says the version, and the text has
sequences: a byte `1d`, a length, a kind, data, the length and `1d` again. They are for fonts, colours, tabs, styles, notes and more. A list of styles stands behind the text.

`File::parse` keeps every byte. `File::parts` takes a file apart, `File::from_parts` makes one, and `codes` gives what is in the text one by one.

**Which files are WordStar's.** The header is a sure sign. For an old file `version` guesses, and the front door only says that it may be one. The guess needs soft returns on more than one line in twenty, or marked letters at the ends of most words, or dot
commands beside print controls. A text that has neither is taken for no document of WordStar, though it may be one: that is so for texts that were typed without word wrap.

## What is read

| In the file | In the document |
|---|---|
| Hard returns; soft returns | Paragraphs; a space where the text has none, and nothing after a hyphen |
| Spaces that WordStar put in | The margin, at the start of a line; nothing where they fill it; a space where they stand alone |
| Hyphens for the end of a line, used or not; spaces that bind | The characters for them in Unicode |
| Bold, underline, italic, strikeout, raised and lowered text | The same. Underlined text has no line below its spaces, unless `.ul on` says so |
| Double strike | Bold, which is told |
| A letter over another | The letter with an accent that both make, an underlined letter, or a bold one; otherwise both, which is told |
| Letters that are not in ASCII | Those of code page 437, or of 850 where the font says so. Fonts of signs have their codes from U+F000 on |
| `.lm`, `.rm`, `.pm`, `.tb`, `.rr`, `.ls`, `.lh`, `.oj`, `.oc` | Margins, first line, tab stops, line spacing and alignment. A paragraph has the commands that hold where it starts |
| `.pl`, `.mt`, `.mb`, `.po`, `.hm`, `.fm`, `.pr or=l`, `.co`, `.pn` | Sections, a new one where something changes. The right margin of a page is where most lines end |
| `.he`, `.fo`, `.h1` to `.h5`, `.f1` to `.f5`, for odd or even pages too | Headers and footers. `#` is the number of the page |
| No footer, and no `.op` | A footer with the number of the page, as WordStar prints it |
| `.pa`, `.cb` | A new page and a new column, before a paragraph or in it |
| `.cw` | The size of the letters, if there is no font: 12 to the inch are 10 points |
| Fonts, sizes, colours | The same, with the names of the description's 245 typestyles |
| Tabs with a place | Tabs, with a tab stop there if there is none. One tab for the middle or the right edge before a line sets the paragraph so |
| Styles | Styles, if they have a name; otherwise what they say goes to the text |
| Footnotes, endnotes, notes with a mark of one's own | Notes. Those with marks are footnotes |

Other commands that WordStar knows (`.cp`, `.sv`, `.if`, …) and remarks (`..`) stay with the next paragraph, as `own` data named "line". They go back into the next file of WordStar, and other formats tell that they are lost.

Told as a loss, with what there is kept: the numbers of paragraphs, which are text; a line that is printed over another, which becomes the next line; a line with a dot that is no command, which is text. WordStar prints no line that begins with a dot, but
whoever wrote `...and so on` saw it on the screen.

Left out, and told: comments, pictures (the file has only their names), marks for an index, codes for a printer, pauses, wide or narrow letters, and another edge of the page for even pages.

Where the lines of a text say something else than the commands, the lines count: a paragraph that hangs out because its writer pulled its margin in has that place, though no command says so. If no command says how lines are set, they are taken for filled if WordStar put spaces in
more than half of them.

## What is written

A file of version 5.5. It is the first version of which documents were seen with tabs for the middle and the right edge, and the files of 6 and 7 that were seen are built the same way. 5.0 has the same sequences but was not seen with those tabs. Older versions have no fonts, notes and sizes.

- Places are in hundredths of an inch. A paragraph has commands only for what is different from the one before.
- Lines are broken at about the place where WordStar would, by guesses of how wide letters are. `.pf on` at the start asks WordStar to do it again when it prints.
- Styles go into the text, and their names are lost, which is told.
- The text is in code page 437. If more of its letters are in 850, all of it is in that, and its fonts say so. Quotes, dashes and the like become those of ASCII, which is told; a letter that has nothing near it is a question mark, which is told too.
- Fonts are found by their names, or by the name of one that looks the same. Others become Times Roman, which is told.
- A tab stop for the middle or the right edge is only there in the middle or at the edge. Others become plain stops and stops for decimal points, which is told.
- Rows of a table are lines with tabs. A new line in a paragraph is a new paragraph.
- A note whose text takes more than 60,000 bytes comes after its paragraph.
- Headers have five lines at most, and none of their own for a first page.
- A page has the width of letter or A4 paper, by its length.
- Room above and below paragraphs, the title and the like, pictures and bookmarks have no place.

## On what this rests

On 2026-12-28:

- 798 documents of others: 141 of version 4 and older, 198 of 5.0, 265 of 5.5, 42 of 6.0 and 152 of 7.0. All are read, 683 of them without any loss. Written and read again all have the same letters, and 680 are the same in everything. In the others these differ: the names of
  styles, new lines that became paragraphs, a page break that now stands before a paragraph and not at its start, where a header would be on pages without one, tab stops that no tab goes to, and the look of the ends of lines. Written once more, every file is the same byte for byte.
- 23,331 other files, such as documents of other word processors, texts, programs and packed files: none is taken for one of WordStar.
- 31,000 random documents, written and read back: no letter was lost without a word. What was read was written and read once more, and was the same, and so was the next file byte for byte. As many of those files were read with damage in them, and as many of an
  old version and of one with styles: each gave a document or an error.
  By themselves the tests take fewer; `DOCMELEON_SEEDS` and `DOCMELEON_FROM` set how many.
- The text of some twenty of the documents was looked at by eye.

**Not tested: WordStar itself.** No program was at hand that opens these files, so nobody has seen yet what WordStar makes of a file that this library writes. LibreOffice does not open them.

Some things rest on the description only, for none of those documents has them: notes, comments, pictures, marks for an index and colours. The description does not say from what place the sequence with a note's mark is counted. Notes with a number do without it. For a
note with a mark it is counted from the start of the note's text, which is a guess.

Left as it is: the names of styles are not written, and the numbers of paragraphs are not read as a list. Of the 798 documents 24 choose a style and 7 have such numbers. The description leaves open how WordStar numbers the styles that it makes while
somebody writes, and a list of styles that nobody could try would be a risk for the whole file.
