# OpenDocument text

What this library makes of text documents in OpenDocument, the format of LibreOffice and OpenOffice that ISO has as standard 26300, and where it had to choose. The sources are in
[PROVENANCE.md](../PROVENANCE.md).

## The file

An `.odt` is a ZIP file. The first part in it is `mimetype`, stored as it is, so the kind of document stands at a fixed place. `content.xml` has the text, `styles.xml` the named styles with the pages, headers
and footers, `meta.xml` the title and the like, `settings.xml` what only the program that wrote it understands, and `META-INF/manifest.xml` the list of parts. Pictures are parts of their own. An `.ott`, a template,
is the same with another `mimetype`. An `.fodt` is all of it in one XML file, with the pictures as Base64.

`File::parse` takes all of these and keeps every byte. Without a `mimetype` the list of parts, or else the text, says what a file is. `File::parts` takes a file apart and `File::from_parts` makes one. A file with a password gives `Error::Protected`. Spreadsheets
and drawings, which have the same packing, are no text documents and are refused.

## What is read

| In the file | In the document |
|---|---|
| Common styles for paragraphs and text, default styles | Styles, with what they are based on, the next one and the outline level; the document's defaults |
| Automatic styles | Nothing by themselves: what they say goes to the text that has them |
| `text:p`, `text:h` | Paragraphs. The level of a heading is the paragraph's own if its style has another |
| An empty paragraph with an empty `text:span` | The mark at its end looks like the span, for the empty line is as high as that |
| `style:font-family-generic`, `style:font-pitch` | What is known of a font, with the document, if its name does not say as much |
| Percents for sizes and margins | Worked out from the style below |
| Page breaks, master pages and page layouts | Sections, with paper, margins, columns, headers and footers, the first number and the kind of numbers |
| A master page that is followed by another | A first page that differs, and another section where the text says that this page ends and the next ones have other margins; two that follow each other in turn are right and left pages |
| Text, headings and lists without a style, or with one that is not there | The style "Standard"; the one for headings of that level; bullets, 18 points further in for each level. The standard leaves these to the program, and so they are in LibreOffice |
| An automatic style that is based on nothing, or on a style that is not there | Text with it is in the style "Standard", also if it is a heading. LibreOffice does that; the standard has it on nothing |
| `style:rel-width`, `table:align="margins"`, columns without a width | Widths, worked out from the page, or from the cell that the table is in |
| Lists that count all their levels in one row | The numbers, each said by its item; told, for the list itself does not go on so |
| `text:section` with columns | A section that goes on on the same page |
| Lists, numbers of headings, `text:numbered-paragraph` | The list, the level, and a start of its own where the number is not the next one; the label as it is shown |
| Footnotes and endnotes, with how they are numbered | The same. A note with a label of its own keeps it |
| `text:page-number`, `date`, `time`, `title`, … | Fields, with the result that the file has |
| `text:a`, bookmarks, references to them | Links and bookmarks |
| Tables, in each other too | Tables with joined cells, lines, shades and heading rows. A row or cell that the file has once for many becomes many. Tables with nothing between them become one, since a document's rows need not have the same columns; it looks the same, but heading rows of the second no longer come back on a next page. That is not told |
| Pictures: PNG, JPEG, GIF, TIFF, SVG, BMP, PICT, WMF, EMF, WPG, ILBM, GEM's | Pictures in the line, with the size at which they are shown and what is cut off |
| `text:line-break`, `text:s`, `text:tab` | A new line, spaces and a tab. White space in the XML is one space, as the standard has it |

Told as a loss, but with their words kept:

- text in frames and shapes, which comes after the paragraph that the frame hangs on;
- pictures beside or behind the text, or higher or lower in the line, which come to stand on the line;
- tables of contents and other indexes, which are the text that they were when they were made last;
- fields that the document has no word for, which are what they show;
- formulas, which are the letters in them, one after the other;
- labels that are pictures, which become a dot.

Left out, and told: comments, tracked changes (what was put in is there, what was taken out is not), other embedded documents, forms, line numbers in the margin, properties that the user made, and text in cells that are covered by others.
The document has one room at each side for all of a row's cells, so a cell with another room than the first is told. Room above and below a table is left out, and so is room around a paragraph that has no lines around it, above and below it; at the
left and right that goes into the margins. Room between the lines of a paragraph (`style:line-spacing`) goes into their height. All of this is told. A row or cell with a note that the file has once for many has the note
once, and that is told too.

Of two pictures in one frame that show the same, the first is read that is not SVG: few formats have a place for that.

Left out without a word: what programs have for themselves, such as where the cursor was.

## What is written

An `.odt` of version 1.3, with nothing in it that the standard does not have but one attribute of LibreOffice's: how the numbers in a label are put together, where the standard cannot say it. Other programs then see the label with dots
between its numbers.

- A paragraph or a stretch of text that says something itself gets an automatic style. The same looks have one style.
- A page can only end between paragraphs. A page break in a paragraph parts it, and one in a cell or a note becomes a new line. Both are told.
- A document that has footnotes gets the styles that LibreOffice looks for by name, such as "Footnote anchor". It does not look at the names that the standard says to look at.
- A label has its font, size and colour from a style that is called "Label" and a number, since LibreOffice does not look at what the list itself says of them. After reading such a file again these styles are in the document.
- An item shows the number that the list gives it. Where the document says another one before it, as Word does with numbers that it has not renewed, this is told. The number of a note is the first thing in it; text that stood before it comes behind it, and that is told too.
- Where only the first page has a header, or all but the first, that page is of a kind of its own. For left and right pages the one without gets an empty one.
- Text without a style, in a document that has a style "Standard" that is not plain, would get that one: this is told.
- Lines between paragraphs in one frame become lines around each of them. Tab stops that draw a line are left out. Both are told.
- Fields that OpenDocument has not become the text that they show, and so do fields in which more than plain text stands.

A file from LibreOffice has a hundred or so settings that decide where its lines and pages end. The document keeps those that are a yes or no as `own` data named "layout", and they go back into the next
`.odt`. Other formats have no place for them, and tell so. A document from elsewhere gets those that LibreOffice itself gives to
the documents of other word processors. Without any, it takes a file for one of OpenOffice 1 and has other heights of lines, other numbers and other places for pictures.

## Where programs differ

This is of LibreOffice 26.2, the only one that was tried.

- **Tab stops** count from the paragraph's margin, unless a setting says that they count from the edge of the page's text. The document always has the second. The stops that all paragraphs have follow the setting, so a document from elsewhere is written with the second.
- **Small capitals and capitals** are two properties in the standard and one in LibreOffice. It says only the one that holds, also over a style that has the other, and by the standard both would hold then. So the last level that says anything of
  either counts, and the writer says one of them too. Where a style says both, LibreOffice does not always take the last.
- **A section that goes on in the midst of a page** has no margins or headers of its own here, so one that has them starts a page. That is told. If it was at the start of a page already, there is no empty page between.
- **The room above and below a paragraph,** and whether there is none between two of the same style, are three properties in the standard and one in LibreOffice: what a style does not say is nothing there, and not what
  the style below it says. The writer says all three as soon as one is said.
- **Tab stops in the default style** do nothing in LibreOffice. The writer says them again in each style that is based on none, and in "Standard", which it makes if the document has none; the reader knows that one for its own and does not make a style of it.
- **A page that says no margins** has 2 cm in LibreOffice, and so here. So far tab stops are apart if a file does not say it, too; in an `.fodt` LibreOffice has 1.25 cm for that.
- **A table that does not say where it stands,** or says no width, takes all of the width that is there, whatever else it says. The width of a table goes before those of its columns.
- **Lists that say where their labels stand as before 2009** count that from the margin of the paragraph. In the newer way the paragraph's own margin goes before the list's.
- **Letters closer in pairs**: the file says for them whether they are, a document from which size on (Word's way). The writer says what holds at the size of the letters.
- **Room between two paragraphs** is what both ask for, unless the setting `AddParaTableSpacing` is false: then it is the larger of the two, which the model can say (`shared_room`).
- **Whether the first line of an item begins where its paragraph says** is up to a setting, `IgnoreFirstLineIndentInNumbering`. A file with settings but not this one has it, and a file without settings has not. The writer says that it does.
- **An automatic first line** (`style:auto-text-indent`) is twice the size of the letters.
- **How high a header is** goes by its text where the file gives it less room. That is a guess here, by the sizes of its letters, and told if there is room between the header and the text.
- **A `styles.xml` without `office:master-styles`,** as some converters write it: LibreOffice then does not give a style what the one says that it is based on. This library follows the standard, so such files get another look.
- **Two vocabularies have older addresses** in files from before the standard, `http://www.w3.org/1999/XSL/Format` and `http://www.w3.org/2000/svg`. They are read as the present ones.
- **What stands before and after the sign of an item** is not shown, so it is not read.
- **Rows with text that the file has once for many** are shown once by LibreOffice. This reader follows the standard, and repeats them.
- **The height of a header** has the room below it in it.
- **Where a list goes on** in a later `text:list`, the file says so by the other one's name. Without that it begins again. An item that only has a list in it, and no paragraph, does not count.
- **The number of the first note** is one less in the file.
- **A link** has its look from a style in the file only if that is a common one.
- **Columns with room at both sides**, as some converters write them, keep their widths, but the document has no room at the left of the first. They start a few points further to the left, and that is told.

## On what this rests

On 2026-12-27 and 28:

- 30,000 random documents written and read back, and all the same but for what stands above. As many with anything in them that a document can have: no letter was lost without a word. As many damaged files are read without
  harm. By themselves the tests take fewer; `DOCMELEON_SEEDS` and `DOCMELEON_FROM` set how many.
- 851 files of others. 846 are read, 4 have a password, and 1 is no such file. Written and read again, 805 are the same. In the others these differ: a header that is empty where a page had none, cells without a width, the styles of
  labels, links in links, the order of lists, and a cut of a picture by less than a point.
- 279 files that LibreOffice made of old documents. All are read; written and read again, 266 are the same. In the others these differ: widths of columns by less than a twip, and the styles of the numbers of notes.
- What this library wrote of 600 random documents and of all those files fits the schemas of the standard, part by part, but for the one attribute named above. One file has links to `http://` and nothing more, which is no address by the
  standard; they are kept as they are.
- How LibreOffice lays out a file and what this library makes of it, word by word. Of 805 files of others every word stands in the same place in 457. The rest was looked at in part: pictures and
  frames beside the text, room in cells, and columns with room at their left. Of the 279 files, with one font for all letters, it is so in 200.
- 216 RTF files, saved by this library as RTF and as `.odt` and laid out by LibreOffice with one font for all letters: every word in the same place in 128, and at the same height in 6 more. Before that three things were made the
  same that LibreOffice does by itself in RTF only: letters closer in pairs, the first of two spaces wider, and no words parted at the end of a line. Without that it is 47. In the other 82 these differ: paragraphs in a frame, which the
  document has no place for and which mostly are page numbers (some 20); sections that go on in the midst of a page with other margins; and the line that a paragraph with nothing but the end of a section has here and in RTF not.

Not tested: Word, OpenOffice, Google Docs and every other program but LibreOffice; and whether colours, lines and shades look the same, for only the places of words were compared.

Still open: a formula is its letters only.
