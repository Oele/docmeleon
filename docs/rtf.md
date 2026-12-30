# RTF

What this library makes of Rich Text Format, and where it had to choose. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is a row of tokens: braces, control words, control symbols, bytes as `\'hh`, runs of text, line ends that mean nothing, and
the data of `\bin`. `File::parse` accepts all that begins with `{\rtf`, or with `{\pwd` as the RTF of [Pocket Word](pocketword.md) does, and keeps every byte, so `to_bytes` gives the same file. Braces that do not match
are no reason to refuse a file: the reader closes what is open at the end, and stops where the first group ends.

## What is read

| In the file | In the document |
|---|---|
| `\ansi`, `\mac`, `\pc`, `\pca`, `\ansicpg`, `\fcharset`, `\cpg`, `\u`, `\upr` | Unicode. The font's character set goes before the document's |
| A font with `\fcharset2` | The codes, at U+F000 and up, with the font |
| `\froman`, `\fswiss`, `\fmodern`, `\fscript`, `\fdecor`, `\fprq`, `\falt` | What is known of a font, with the document, if its name does not say as much |
| `\stylesheet` | Styles for paragraphs and characters, each with only what differs from the one it is based on |
| `\deff`, `\deflang`, `\defchp`, `\defpap` | The document's defaults |
| `\trowd` … `\row`, `\nestcell` … | Tables, in each other too. Cells that are one with the cell at their left (`\clmrg`) become one cell |
| `\listtable`, `\listoverridetable`, `\ls`, `\ilvl` | Lists that have items, and of each item its list, its level, and its number if that is not the next one: see below |
| `\listtext`, `\pntext` | What stands before an item |
| `\pn` | How a number or sign looks that stands there without looks of its own, and the sign itself if no `\pntext` has it. A number that only this says is not counted; that is told |
| `\chftn` with `\footnote`, `\ftnnar`, `\ftnstart`, … | A note with a number or with a typed mark, and how notes are numbered |
| `\bkmkstart`, `\bkmkend` | A place with a name |
| `\brdrt`, `\box`, …, `\cbpat`, `\shading` | Lines around a paragraph and the colour behind it. A pattern becomes one colour |
| `\hyphpar`, `\hyphauto` | Whether words may be parted |
| `\colno`, `\colw`, `\colsr` | Columns that are not as wide as each other, if the file says that of each |
| `\pgndec`, …, `\vertalc`, `\vertalb` | The form of page numbers, and where text stands between top and bottom |
| `\field`, `\chpgn`, `\chdate`, … | Fields, with the result the file has |
| `\pict`, `\shppict` | Pictures, with the size at which they are shown, what is cut off, and their description (`wzDescription`) |
| `\shp`, `\do`, `\object` | Only a text, a picture or a result in them, told as a loss |
| `\moMath`, `\moMathPara` | A formula as text on one line, told as a loss: see below |

Numbers and dots before paragraphs of which the file has no list, as in files by Word 6, are read as text only. Changes that were tracked are read as if they were accepted. Comments, lines around
pages, and the place of a table with text around it have no place in the document yet. Each of these is told.

## What only RTF has

Some of what a file by Word says has no place in the document, but the text moves without it. The reader keeps it beside the
document, as `Own` of this format. The writer of RTF puts it back; those of other formats leave it out and tell so.

| Key | On | What |
|---|---|---|
| `options` | the document | Word's options for how a text is laid out, such as `\dntblnsbdb`, `\nocolbal`, `\wraptrsp`; what goes with `\hyphauto`; and rare kinds of numbers of notes. They stay with RTF: a .docx does not get them |
| `east` | the document | The name of the font of `\stshfdbch`, for East Asian letters |
| `section` | a section | Line numbers, how its notes are numbered, rare kinds of page numbers, and text that is spread from top to bottom |
| `frame` | a paragraph, a style | A place of its own on the page: `\posx`, `\absw`, `\pvpara`, … Where a frame is as wide as its text and in the middle or at the right, as the numbers of pages mostly are, the document has the paragraph there too |
| `borders`, `shading` | a paragraph, a style | Lines around it and the shade behind it, with the colours themselves and not their numbers. Only if the document cannot have all of it, such as a pattern or a rare kind of line, and only written if the document still has what it says |
| `spacing` | a paragraph, a style | `\sbauto` and `\saauto`: the room is up to Word. The document has the length that comes to, as [docx.md](docx.md) tells |
| `font` | a style | It names its font, although that is the document's default one. Only kept if the text has double spaces: see below |

## Lists

An item names a use of a list by `\ls`, the use names the list by `\listid`, and that has one level or nine. What the item shows stands in the file too, in `\listtext`, for
programs that do not know lists. That is what the document gets as its label. If there is none, it gets what the list shows.

The numbers are counted as Word does: per text (the main text, a header, a note) and per list, so that all uses of a list count together. After the items of a level
those of deeper ones begin again. A level that has had no item has its first number after an item of a deeper one, so that after `1.a` comes `2`. A use may give a level a number to begin with, but that holds only for the first item that names this use, and only for the level of that item. In the files by Word below this
gives 11,236 of 11,376 labels. The other 140, in 12 files, are mostly numbers that Word had not renewed, dots of another font, and labels that show nothing. Those keep the label that the file has.

The writer:

- gives each item the list, and its label in `\listtext`. Is the label not what the list shows there, then it becomes text, and the paragraph is no item. That is told.
- makes a copy of a list where it begins with another number than the next one, with that number in `\levelstartat`. LibreOffice 26.2 follows a number that a use gives only if the
  list has not begun yet. The copies have a `\listtemplateid` in common, and by that the reader knows them as one list. So does a list that is in more than one text.
- fills a list up to nine levels with levels that show nothing.

A list has up to 2,000 copies and uses in one file, and a level up to 100 signs between its numbers. Items beyond that become text.

## Formulas

Word 2007 and later write a formula as an object with parts. It becomes text in reading order, with the looks of its first piece:
`a/b`, `(a+b)/c`, `x^2`, `x_(i+1)`, `√x`, `√[n]x`, `∑_(i=1)^n i`, `sin x`, `(a|b)`, and `a, b; c, d` for a matrix. Each formula is told as
an object that is not exactly the same. A piece that was deleted while changes were tracked is left out, and told. The formula is hidden only if all its pieces are.
Pictures, notes and boxes in a formula are left out, and told. The picture of it that is meant for older programs (`\mmathPict`) is left out, so nothing comes twice.

## Styles and the text

RTF repeats in the text all that a style says, for programs without styles. So what a paragraph or a piece of text says is compared with what its style comes to, and only
the difference stays with it. A property that the style has and the text does not repeat is off in the text: that is what the
specification says of `\plain` and `\pard`.

The style sheet, too, says of each style all that it comes to. In files by LibreOffice it says only what differs from the style it is based on, and the text
does not repeat what the other said; the reader follows that where the file names LibreOffice as its maker. It does so for what only RTF has as well: a box, a shade.

The writer does the reverse, and gives all text everything that it comes to.

## Where programs differ

- **The end of a note.** `\par` stands between the paragraphs of a note. One at its end gives an empty paragraph more, in LibreOffice too. In
  headers, cells and the main text it ends a paragraph, and nothing follows it.
- **`\uc0`.** LibreOffice 26.2 forgets in headers, footers and notes that the start of a file has it, and leaves out the character after each
  `\u`. The writer always writes `\u` with one character to stand in for it.
- **Cropped pictures.** The size shown is that of the picture less what is cut off, times the scale. LibreOffice 26.2 takes off what is cut only if
  the scale is not 100 percent. So the writer gives a cropped picture twice as large, at 50 percent.
- **A scale of 0 percent** is one below 1 percent, rounded down. LibreOffice writes it for small pictures. The reader takes half a percent, and tells it.
- **Double spaces.** LibreOffice 26.2 makes the first of two spaces wider, as wide as in the font for East Asian letters (`\stshfdbch`), unless
  the file has `\dntblnsbdb`. So both are kept. A font of the theme is not: LibreOffice does not use it for this. For a document that says neither, and comes from
  another format, the writer puts `\dntblnsbdb`.
- **The font that a style names.** LibreOffice takes the width of double spaces from it, also if it is the document's default font, and from another one if
  the style names none. By the specification the two mean the same. The font for East Asian letters of a single piece of text is not kept.
- **Margins that are not in the file** are 1800 twips at the sides by the specification, and 1440 in LibreOffice. The reader follows the
  specification, and the writer always writes margins.
- **Looks that a style has and the text does not.** After `\plain` they are off by the specification. LibreOffice leaves capitals and some others on. So
  the writer says that they are off, such as `\caps0`, where the style has them.
- **The font of a style.** A style with the document's default font gets no `\f` unless the file had it, as in files by Word. LibreOffice makes a difference between
  the two where a style is based on another.
- **What a style does not say.** A style with a base and without a size, or without `\b`, has 12 points and is not bold by the specification. LibreOffice takes the size and the
  bold of the style it is based on. The writer always says them.
- **A box that a style has and its paragraph, or a style based on it, has not.** LibreOffice draws it all the same if the style says `\box`; single edges such as `\brdrb` it does not. So the
  writer says `\brdrnone` there, and likewise `\hyphpar1`.
- **`\pard` in a group** that ends before its paragraph does: by the specification what the paragraph had before comes back. In LibreOffice the `\pard` holds on.
- **Raised and superscript.** RTF says apart that a text is superscript (`\super`) and how far it is raised (`\up`), and a file can say both. By the specification both hold then, and the text
  is small as well. LibreOffice 26.2 only raises it, whatever comes first. The model can say one of them: it is superscript, as in .doc and .docx, and the reader tells a loss. `\up0` and `\dn0` leave a superscript as it is, and `\nosupersub` does not lower
  what is raised. A style that says `\up` is a superscript in LibreOffice, and where a style says either, no word brings its text back to the line.
- **The mark of a paragraph that is raised.** If the paragraph itself has `\super`, LibreOffice 26.2 forgets the indents of the next one, if that begins with a raised character. So the
  writer puts such a mark in a group, `{\super\par}`, as Word does.
- **An empty header**, `{\header }`, has a line of the default font at 12 points. LibreOffice takes a font of its own for it. The writer says the font.
- **Rows that end before others.** LibreOffice forgets how the text of the last cell looks if another row of the table goes on further. The writer gives the
  room at the left and right of such a row, with `\trwWidthB` and `\trwWidthA`, also where the file did not.
- **Room in cells.** Where a row has `\trpaddl` in twips, that counts, and `\trgaph` does not. A single cell says its room with `\clpadl` and the like, but in the files of Word `\clpadt` is the room at the left and `\clpadl` that above, against the
  specification. LibreOffice reads and writes it so too. The document has one room for all cells of a row; if they differ, that is told. By the specification `\trleft` is the edge of the row all the same.
  LibreOffice moves such a row to the left by that room; ours stays where the file says.
- **Labels of lists.** Word and LibreOffice show what the list says, and not `\listtext`. LibreOffice 26.2 shows nothing for the kinds of numbers 9 (`*`, `†`), 57 (`- 1 -`), and
  255.
- **Two styles of one level.** If two styles name the same list and the same level by `\ilvl`, LibreOffice 26.2 shows no labels in the paragraphs of the second. So the writer leaves out
  `\ilvl0`, as Word mostly does, unless the style of the paragraph has a deeper level: LibreOffice takes that where the paragraph says none. For deeper levels there is no such way: 20 of 388 files with lists have two such styles, but in none that we could compare is a label missing for it.
- **A sign with a number in it** (`\levelnfc23` with a level in its `\leveltext`) is made by some program that is not Word. LibreOffice shows `%`. Such a paragraph is not read as an item.
- **Numbers above 2³¹**, as in `\listid2505818058`, are negative numbers without their sign. They are read as those.
- **Lines around paragraphs.** LibreOffice draws `\brdrs` without a width, or with 0, 0.75 point thick; so does the reader where the file says no width. It does not draw `\brdrth` and `\brdrtriple`.
- **`\brdrth`** is a line of twice the thickness by the specification. LibreOffice does not double it.
- **`\linkstyles`.** LibreOffice adds 12 points below paragraphs in files that have it. It is not kept.
- **A star before a style.** Word 6 to 97 writes `\*\cs1` in the text, also in the middle of a group. The star is for what a program may not know, so the text counts.
- **Characters that are fields.** Word writes a character of a symbol font as a field `SYMBOL 176 \f "Symbol"`, without a result. The reader gives it that character as its
  result, in that font. The writer leaves such a result out again: LibreOffice shows it beside its own.
- **A tab that went wrong.** In 81 of the 1,111 files all numbers of lists end with a tab and the letters `ab`, where some program has read `\tab` as `\t`. In a number the letters are left out.
- **Two headers of a kind** in one section: the first that has text counts. LibreOffice takes the first, also if it is empty. The specification does not say.
- **Fonts per kind of letter.** `\loch`, `\hich` and `\dbch` say for which letters the next font is. An `\f` right after `\dbch` is
  for East Asian letters only.
- **Notes with a typed number.** About half of the files with footnotes (22 of 44) have a mark without `\chftn`: the number is typed in the text and in the
  note. If it is the number that the note has anyway, it becomes that number. Any other mark stays text, and such a note does not count for the numbers of others. LibreOffice
  sees that a mark is typed only if it is raised and stands in one group with the note, `{\super *{\footnote …}}`. Otherwise it adds a number, so the writer puts them in one group.
- **How a section numbers its notes** (`\sftnnalc`, `\sftnstart`, …) is kept, but LibreOffice does nothing with it.
- **Rows without a definition.** LibreOffice sometimes writes the definition of a row after its cells. Such cells get no width.
- **A paragraph after a table.** Word and LibreOffice always have one. The document has it only if the file does.

## On what this rests

On 2026-12-27. First our own files, and files by other programs than Word:

- 100,000 random documents written, read back and the same; 100,000 damaged files read without harm. By themselves the tests take fewer; `DOCMELEON_SEEDS` and
  `DOCMELEON_FROM` set how many.
- 279 documents, converted from old formats to RTF by another program: all read without a loss, and with the same text after saving and reading again.
- 46 of those shown by LibreOffice 26.2 before and after, 121,869 words: 41 have every word in the same place. In 3 others the original loses characters
  after `\uc0` (above) and ours does not. In one, text stands 3 points lower after a page break. In one, with pages full of lines that have to stay
  together, LibreOffice leaves out another page break than it does in the original.
- The same 46 as LibreOffice writes them itself: 40 the same. In the other 6 words stand up to 5 points off, by the size of a small picture or by the font that
  LibreOffice takes for signs that are not in the document's.
- 20 MB of text is read in a second. Files made to take much memory or time stop within 5 seconds.

Files that Word wrote, or that others did (see [PROVENANCE.md](../PROVENANCE.md)):

- 1,111 files of Govdocs1, 980 of them surely or probably by Word 97 to 2003, and 287 by Word 2007 or newer. All are read, written and read again with the
  same text, without a crash, and nothing is lost the second time.
- That says nothing of what is lost at the first reading. So LibreOffice read 690 of them too, and wrote their text: all 287 newer ones, and 403 of the others, nearly all drawn by lot.
  Of the 2.1 million words with three letters or more, 672 files miss none. In the other 18 these are: words that were deleted while changes were tracked (5 files),
  marks for a table of contents that LibreOffice shows as text (5), dates, names and titles that LibreOffice fills in anew (6), numbers of a list (1), and a sign (1).
  This comparison found that text after `\*\cs` was left out in 10 files, and `SYMBOL` characters in 52.
- 176 of them shown by LibreOffice 26.2 before and after: how many have every word in the same place, within 0.15 point. The third row says most
  of other files: what the first two showed was put right as far as it was ours, and only then these 60 were drawn by lot. What they
  showed in turn has been put right too, but changed no number. The last gain, in all three rows, is that lists are lists and no longer text.

  | Files | As they are, at first | As they are, now | With what LibreOffice reads otherwise said in the file, now |
  |---|---|---|---|
  | 31 by Word 2002 and 2003 | 5 | 23 | 28 |
  | 85 others: 60 of all versions up to 2003, 25 by Word 2007 or newer | 25 | 53 | 69 |
  | 60 more: 45 of all versions up to 2003, 15 by Word 2007 or newer | 12 | 29 | 36 |

  For the last column the original first gets the margins and the room in cells written out as we read them, so that LibreOffice reads them the same.
- Labels of lists in the 388 files that have them. LibreOffice wrote the text of 386 twice: once from what we write with real lists, and once with the same labels as plain text. In 374
  it is the same. In 3 a sign is another than in that text, and in 3 there is no label in some paragraphs, such as empty ones; LibreOffice shows both in the same way in the original.
  In 6 a list shows numbers that the file does not have as text. In the original LibreOffice shows the same numbers in 2 of these, and partly others in 2: one names a level that
  its list does not have, and one has older words beside its list (`\pn`), which LibreOffice goes by and we do not. The original of the last 2 it wrote in part or not at all.
  This comparison found the two styles of one level (above).
- What is left in the 19 files of the first two rows: numbers and signs that LibreOffice draws in another font, or with another sign, than the text of the file has (4);
  drawings and text boxes (5); the time, which is another each time (2); numbers that LibreOffice leaves out in files with the tab that went wrong (4);
  `\brdrth` (1); lines of tables with merged cells (1); rounding (1); a word that was
  deleted while changes were tracked, which LibreOffice still shows (1).
- What is left in the 24 files of the third: numbers and signs of lists that LibreOffice shows otherwise than the text of the file has them, or leaves out (4); drawings, objects, boxes and pictures in them (5);
  an empty header (3); a size or bold that a style does not say (3); `\pard` in a group (2); `\brdrth` and marks for a table of contents (1); widths of a table in percents,
  which are not read (1); a word that is off by less than half a point (1); a heading at the start of a field, which stands on another page (1); a heading that LibreOffice makes as good as invisible in the original (1). In a table of contents that is a field, words stand up to 3 points elsewhere: only partly explained (1). In
  one, LibreOffice shows the last cells of rows in another font than the original says, and it is not known why (1).
- 24 others were picked because they are difficult. In the 12 with the tab that went wrong none is the same: LibreOffice leaves out numbers of lists there, up to 121 in a file, and
  ours shows them. Of the 12 with `SYMBOL` fields 7 are the same; the others have drawings, objects or pictures in them (3), merged
  cells (1), and two such signs that LibreOffice leaves out of the original (1).
- 216 other files, saved by this library and laid out by LibreOffice with one font for all letters: every word in the same place in 173. The original first got the paper and margins that the specification has where a file says none, and lost its
  `\generator`, for LibreOffice has other ways for files of some programs. Among the other 43 are files with old numbers that LibreOffice leaves out (8), right-to-left or Tibetan text, the time of today, and tables in tables; the rest was not looked into.
- In 198 files, 65 of the 66 below included, every word is in the same place. Pictures of their first twelve pages, for lines and shades, look the same in 187. In 9 lines that were drawn
  are lost; in one LibreOffice leaves a line out of the original; in one the text is off by less than those 0.15 point.
- The 66 examples that go with a book about RTF, each of one thing: 65 the same, and in one a word is off by a third of a point.

Not tested: any version of Word. No file that we have has a formula, so formulas rest on the specification, on files made by hand,
and on 14 formulas of ours that LibreOffice wrote as RTF. Colours were compared only as
shades of grey, and only on the pages of these files. Of 30 random documents, LibreOffice crashed on one and took more than 25 seconds for six, on a busy
computer; why is not known.
