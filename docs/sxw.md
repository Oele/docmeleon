# OpenOffice 1 text

What this library makes of text documents of OpenOffice 1, StarOffice 6 and StarOffice 7 (`.sxw`, templates `.stw`, master documents `.sxg`), from 2000 to 2005. OpenDocument was made from this format, and most of it is the same. The library
reads it, and writes OpenDocument instead. Sun described the format; the sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

As with an `.odt` it is a ZIP file with `mimetype`, `content.xml`, `styles.xml`, `meta.xml`, `settings.xml` and `META-INF/manifest.xml`. The kinds begin with `application/vnd.sun.xml.writer`. A file that says no kind is known by its
list of parts, or by `office:class="text"` in its text. All in one XML, as an `.fodt` is, is read too. The addresses of the vocabularies begin with `http://openoffice.org/`, whatever version of the format it is.

`File::parse` takes both formats, and `File::edition` says which it is. `File::from_parts` makes OpenDocument only.

## How it is read

Each part is turned into OpenDocument first, element by element, and then the [reader for that](odt.md) reads it. What stands there of what is lost holds here too. These are what differs:

| In OpenOffice 1 | In OpenDocument |
|---|---|
| `style:properties`, for everything that a style can say | An element for each kind: `style:paragraph-properties`, `style:text-properties` and so on. Those of a paragraph style go into both, and the reader takes from each what belongs there |
| `style:text-background-color` | `fo:background-color` of the text; the one of the paragraph has its own |
| `style:text-underline="bold-dash"`, `style:text-crossing-out` | A style, a type and a width of the line |
| `fo:score-spaces` | `style:text-underline-mode` |
| `fo:keep-with-next="true"`, `style:break-inside="avoid"` | `always` for both, and `fo:keep-together` for the second |
| `style:page-number="0"` | None: the numbers go on |
| `style:page-master`, `style:font-decl`, `text:tab-stop`, `table:sub-table` | `style:page-layout`, `style:font-face`, `text:tab`, `table:table` in a cell |
| `text:ordered-list`, `text:unordered-list` | `text:list`: how its items look was in its style already |
| `text:footnote`, `text:endnote` and what is in them | `text:note` with a class |
| `text:level` of a heading | `text:outline-level` |
| `draw:image`, `draw:text-box`, `draw:object` with the place and size in them | The same in a `draw:frame`, which has those |
| `#Pictures/a.png`: a sign for what is in the same file | Without the sign. A link to a place in the text keeps it |
| Margins of a column | `fo:start-indent`, `fo:end-indent` |

Three things a file does not say, for every document had them:

- a row of a table is not parted over two pages;
- styles with the names "Heading 1" to "Heading 10" are those of headings of that level;
- a link looks as the style "Internet link" says.

## On what this rests

On 2026-12-30:

- 993 files, no two the same, from 140 discs, by StarOffice 6 and 7, OpenOffice 1.0 to 3.3, NeoOffice and LibreOffice. All are read.
- LibreOffice made OpenDocument of 342 of them, all that it was given but for five that still were in a wrapper of the Macintosh, and this library made .docx of both. The words are the same but for fields that LibreOffice fills in anew, such as dates, numbers of pages, and the name and
  address of the sender, which are kept here as the file has them. What the text looks like is the same in 188; in the others these differ, and were looked at in part: rounded widths, the look of the mark at the end of a paragraph, the order of
  bookmarks in one place, and cells that were parted, which LibreOffice makes into cells of the table around them and this library keeps as a table in a cell.
- The tests of this library have each of the differences above in a document of both formats, which must give the same.

Not tested: the programs of then themselves.

Pictures in StarOffice's own format (`.svm`) and those that are elsewhere are left out. That is told, as is all else.
