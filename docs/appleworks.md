# AppleWorks for the Apple II

What a word processor document of AppleWorks is made of, the program of Apple, Claris and Quality Computers for the Apple II of 1984 to the 1990s, and what this library makes of it. III E-Z Pieces for the Apple III has the same files. On discs they have the file type `1a`, which is also called AWP. The library reads them and writes none.

The program of the same name for the Macintosh and Windows is another one, with other files: see [ClarisWorks](clarisworks.md). The databases and spreadsheets of AppleWorks for the Apple II (file types `19` and `1b`) are not read.

Apple published how these files are made. What it does not say was worked out from 884 documents of the time. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is a head of 300 bytes, and then one record after the other up to `ff ff`. What stands behind that is of other programs.

| Byte in the head | What |
|---|---|
| 4 | `4f`, the only mark |
| 5 to 83 | The tab stops, a letter for each place of a line: `=` none, `\|` a stop, and since version 3 `<` left, `^` centre, `>` right, `.` decimal. The French program has `!` for `\|`, as four documents show |
| 91 | The least left margin in the text, in tenths of an inch. Lines on the screen do not have it, and the first tab stop is there |
| 183 | 0, or 30 if the file is for version 3 and later. The first two bytes behind the head mean nothing then |

A record begins with two bytes. The second one says what it is:

| Second byte | What |
|---|---|
| `00` | A line of text. The first byte is how long the rest is. Then come the column on the screen where it begins, or `ff` if this is no text but the tab stops from here on; the length of the text, with 80 added if a paragraph ends here; and the text |
| `d0` | An empty line, or the end of a paragraph of which the last line was full |
| `d4` to `fe` | An option, and the first byte is its number |
| `ff` | The end |

The options, with sizes in tenths of an inch:

| Option | What | Option | What |
|---|---|---|---|
| `d5`, `d6` | End of header, of footer (version 3) | `e5` | Lines to an inch, 6 or 8 |
| `d7` | At the right (version 3) | `e6`, `e7`, `e8` | One, two, three lines for each |
| `d8` | Platen: how far the printer goes | `e9` | New page |
| `d9`, `da` | Left and right margin | `ea`, `eb` | A group that stays together, and its end |
| `db` | Letters to an inch, 4 to 24 | `ec`, `ed` | Header, footer |
| `dc`, `dd` | Letters that are not equally wide | `ee` | Lines to leave empty |
| `de` | Indent, in letters | `ef`, `f3` | Number of this page, and that with 256 added |
| `df`, `e0`, `e1` | Justified, not justified, centred | `f0`, `f1` | The printer waits, at each page or here |
| `e2`, `e3`, `e4` | Length of the paper, top and bottom margin | `f2` | Marker with a number |
| | | `f4` to `f7` | Where the program last ended a page |

In a text, bytes below 20 are codes:

| Code | What |
|---|---|
| `01`, `02` | Bold, and its end |
| `03`, `04`; `05`, `06` | Raised, lowered, and their ends |
| `07`, `08` | Underlined, and its end |
| `09`, `0e`, `0f` | The number of the page, the date, the time |
| `0a` | Something to type while the text is printed |
| `0b` | A space where no line ends |
| `0c` | The field of a letter to many people follows, as `<NAME>` |
| `10` to `15` | Codes for the printer that the user made up |
| `16`, `17` | A tab, and what it fills on the screen |

Bytes from 80 on are not in the description. `c0` to `df` are the signs that an Apple II has beside its letters (MouseText), with which people drew frames. The others are letters with their colours turned around: `80` to `9f` are those of `40` to `5f`, and `a0` to `bf` and `e0` to `ff` those of 80 less. They come from programs that work with AppleWorks.

## What is read

| In the file | In the document |
|---|---|
| Lines | Paragraphs. An empty line is an empty paragraph |
| Bold and underlined | The same, up to the end of the paragraph if nothing ends it |
| Raised and lowered | The same, up to the end of the line |
| Margins, right one too | The page's margins are those that most lines have. Other lines have indents |
| Indent | All lines of a paragraph but the first are that much further in |
| Centred, justified, at the right | The same |
| Tabs | Tabs. A paragraph with tabs has the stops |
| Lines to an inch, one to three lines for each | The height of lines |
| Letters to an inch | Courier of 12 points for 10, smaller for more, and with room between the letters for fewer |
| Lines to leave empty | Room above the next paragraph |
| Paper, top and bottom margin | The page, see below |
| New page | A page break, or a section if the pages from there on are other ones |
| Header, footer | The same. Before version 3 they are one line, with two empty ones between them and the text |
| Number of the page, date, time | Fields |
| Numbers of pages | The number of a section's first page |
| Groups | Paragraphs that stay together, and with the next |
| Markers | Bookmarks: `Marker_12`, and `Marker_12_2` for the second one with that number |
| Fields `<NAME>` | Their text as it stands |
| MouseText | The signs of Unicode, those of the Apple IIGS where models have other ones |

No line of a paragraph stands alone on a page, as in the program.

**The page.** What a file does not say is as in the program: a platen of 8 inches, margins of 1 inch at both sides, 10 letters and 6 lines to an inch, paper of 11 inches, a top margin of 0 and a bottom margin of 2 inches. A top margin of 0 is meant for paper that is put in the printer where the text begins, so half of the
bottom margin is above the text then. The paper is 8.5 inches wide, or as wide as the platen if that is more, with the platen in the middle.

Pages may still end a little elsewhere than in the program: it lets empty lines at the end of a page fall away, and puts a last line or two in the bottom margin rather than on a page of their own. Of 137 documents that say where their pages ended, 119 have as many pages in LibreOffice, and most others one more.

**Options for pages** hold from the page on which they stand. If a header comes after the first text of a page, that page has none and the next ones have it. If it comes later, it is for the pages from the next page break in the text on; if there is none, it is told as lost, and so are other options for pages and numbers of pages in
that place.

**French letters.** An Apple II of another country shows other letters for some codes of ASCII, and a file does not say so. In a file of the French program, which is known by its tab stops, `@ \ { | }` become à ç é ù è. Other texts keep the letters of ASCII: `caract}re` may stand in one that was written in French with the English program.

Told as lost: letters that are not equally wide, for which Courier is taken; codes for the printer; what is to be typed while printing; that a field is one; and that letters were inverse.

Not told, because a document has no place for how it was printed or shown: where the program last ended pages, waits of the printer, and the zoom.

A damaged file is read again from the next line that is whole.

A file is taken for one of AppleWorks if its byte 4 is `4f`, the tab stops are nothing else, and a record follows the head.
