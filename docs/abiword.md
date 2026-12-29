# AbiWord

What a document of AbiWord is made of, the word processor of the AbiSource project for Linux, Windows and others, from 1998 on, and what this library makes of it. It reads the documents (`.abw`), the templates (`.awt`) and both as `gzip` packed them (`.zabw`). It writes none.

No description of the format was found that could be opened. What stands here was worked out from 779 files of versions 0.7 to 3.0, from the pages that explain the program to its users, and by showing small files to LibreOffice. What is marked with *probably* no file showed. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is XML with the root `abiword`, and `awml` in some older ones. How something looks is said in one attribute `props`, as in a style sheet: `font-size:12pt; font-weight:bold`. Lengths have a unit: `in`, `cm`, `mm`, `pt`. The first versions wrote the names of attributes in capitals, and some of those of elements.

| Element | What |
|---|---|
| `metadata`, `m` | What is said of the document, by a `key`: `dc.title`, `dc.creator` and others |
| `styles`, `s` | Styles: `type` is `P` for paragraphs and `C` for letters; `name`, `basedon`, `followedby` and `props` |
| `lists`, `l` | Lists, see below |
| `pagesize` | `width` and `height` of the paper in `units`, as it lies: a page on its side has its longer side as its width |
| `section` | A part of the text with its own pages. One with a `type` `header`, `footer`, and these with `-first` or `-even` behind, is no such part but a header or a footer, and stands behind the text. The sections name it by its `id`: `header="3" footer-first="5"` |
| `p` | A paragraph, with `style`, `props` and its place in a list. Without a style it is of the style `Normal` |
| `c` | Letters that look alike, with `props` and `style`. The style may be one of paragraphs: then the letters look as they do there |
| `a` | A link, with `xlink:href`. A name behind `#` is a bookmark |
| `br`, `cbr`, `pbr` | A new line, a new column, a new page |
| `bookmark` | The start or the end of a place with a name |
| `field` | A text that the program makes, by its `type`: `page_number`, `page_count`, `date` and many like it, `list_label`, and those of notes |
| `foot`, `endnote` | A note, in the middle of the paragraph where its mark stands. Before it comes a field `footnote_ref`, and its own text starts with a field `footnote_anchor` |
| `image` | A picture, with its size. `dataid` is the name of its bytes. `cropl`, `cropr`, `cropt` and `cropb` cut it off |
| `table`, `cell` | A table. Each cell says between which lines of the grid it stands: `left-attach:0; right-attach:1; top-attach:0; bot-attach:2` |
| `frame` | A box with text, or a picture, that stands beside the text |
| `toc` | A list of what is in the document. The file has its headings and looks, not its lines |
| `data`, `d` | The bytes of pictures by their names, in base64; an SVG picture may stand there as text |

Text in a file of the program has no ends of lines. In files that were written by hand they count as spaces.

**Lists.** A paragraph is in a list if it has a `listid` that is not 0 and starts with a field `list_label`. Behind that stands a tab. An `l` has the same number as its `id`. Its `type` says what stands before the paragraphs: 0 numbers, 1 small letters, 3 small Roman ones, 5 bullets, 6 dashes, 9 diamonds; and *probably* 2 and 4 the capitals of these, 7 squares, 8 triangles, 10 to 15 stars, arrows, ticks, boxes, hands and hearts.
`start-value` is the first number, and `list-delim` the text around it, with `%L` for the number itself. `parentid` names the list that it is in. If that has numbers, they stand before its own, with the sign of `list-decimal` between them: 3.1. Older files have no elements for lists and say all of this in the `props` of each paragraph; later ones say it there too.

**Some values.** `line-height` is `1.5` for so many lines, `12pt` for exactly that, `12pt+` for at least that. `tabstops` are places with a letter and a digit: `1in/L0` left, `C` centred, `R` right, `D` at the decimal sign, and *probably* `B` a line; the digits are *probably* 1 for dots, 2 for hyphens and 3 for a line. The lines of cells and paragraphs are `left-style`, `right-style`, `top-style` and `bot-style`: 0 none, 1 plain, 2 dotted, 3 dashed. Cells that do not say it have plain lines.

**Changes.** The program can keep what was changed in a document, with numbers and remarks, as its pages for users say. None of the files has such changes, and nothing that could be used says how they are written. All of the text is read, also what was taken out, and an attribute whose name starts with `revision` is told as a loss. The same holds for formulas and remarks in the margin: no file has them.

## What is read

| In the file | In the document |
|---|---|
| Letters | Font, size, bold, italic, underlined, struck, raised, lowered, colour, background, small and all capitals, hidden, language |
| Paragraphs | Alignment, indents, room above and below, line spacing, tab stops, lines around them, background, lines and paragraphs that stay together, right to left |
| Styles | The same. `Heading 1` to `3`, `Plain Text` and `Block Text` are in the program, and files that use them do not always say what they are like: then they are as in the files that do |
| Lists | Lists with levels. Numbers that are not the next ones, since each list counts for itself, are said at the paragraph |
| Sections | Sections with their pages, columns and the first page number. A section starts on a new page if its paper, margins, headers or footers are others than those before it, and otherwise below it |
| Headers and footers | The same, for the first page, even pages and all others |
| Tables | Tables, also in cells. Cells over more rows or columns, widths, heights, lines, backgrounds, and where the text stands |
| Notes | Footnotes and endnotes, with how they are numbered |
| Pictures | Pictures with their size and what is cut off |
| Fields | Page numbers, the number of pages, date and time. Others are left out: the file has no text for them |
| `toc` | Its heading, and an empty contents field that another program can fill |
| Boxes | Their text or picture, after the paragraph that they stand in |
| Links, bookmarks, breaks | The same |

A font that is not said is Times New Roman of 12 points, and the usual tab stops are half an inch from each other, as nearly all files have it that say so. Paper that is not said is Letter, which is a choice.

Files say with `encoding` if they are not in UTF-8. Some programs put letters of Windows from 80 to 9F (hexadecimal) in the text as they were: these become what they were meant as.

Told as lost: that a document has changes; where boxes stood; headers and footers that no section names; how a date is written; lines above letters; pictures without bytes; elements, attributes and properties that are not known here. The text in an element that is not known is read.

Not told: what the program keeps for itself, such as how far a page was enlarged and which words were passed over by its spelling.

A file is taken for one of AbiWord if its first element is `abiword` or `awml`, packed by `gzip` or not.
