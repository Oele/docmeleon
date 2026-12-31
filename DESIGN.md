# Design

Docmeleon reads and writes the documents of word processors, old ones first. A program gives it bytes and gets a document, or gives it a
document and gets bytes. It lays nothing out, edits nothing and shows nothing.

This page says what is hard to change later, and why it was chosen. What is not built yet is a plan, and may turn out otherwise.

## Packages

| Package | What | Depends on |
|---|---|---|
| `docmeleon-core` | Lengths, colours, losses, limits, errors, reading bytes safely. For every kind of office file | nothing |
| `docmeleon-text` | The model of a text document | core |
| `docmeleon-packing` | MacBinary, AppleSingle, BinHex, OLE, ZIP, IFF; old character sets | core |
| `docmeleon-pictures` | PICT, WPG, WMF, pictures of GEM and bitmaps of Windows and of the Amiga to PNG, JPEG or SVG, when a program asks for it | core, packing |
| `docmeleon-word` | What .doc and .docx have in common, and RTF with them | core, text |
| `docmeleon-rtf`, `docmeleon-macwrite`, … | One per format | core, text, what it needs of the others |
| `docmeleon` | The front door: recognises a file, `open`, `save`, what each format can do. Each format is a Cargo feature. All are on but `hangul`, which asks something of whoever uses it | all chosen |
| `docmeleon-cli` | The program `docmeleon`: says what is in a file, converts it, gives its text | the front door |
| `docmeleon-testing` | Random documents, damaged files, and a way to say what a document comes to. Only for our own tests | core, text |

So far there are the core, the text, character sets, fonts and print records of the Macintosh, OLE files, ZIP, XML and the chunks of IFF in the packing, RTF, MacWrite, MacWrite II, MacWrite Pro, FullWrite, Nisus, Works (for the Macintosh, DOS and Windows), ClarisWorks, ChiWriter, Clearlook, Dagesh and Accent, Protext, AppleWorks for the Apple II, AppleWorks GS, Applix Words, Atari Works, Ami Pro, Word Pro, 1st Word, AbiWord, DCA/RFT, GeoWrite, IBM Works for OS/2, Ichitaro, JustWrite, DeScribe, DeskMate, Signum!, Framework, Hangul (off unless it is turned on: Hancom asks that a product shows a sentence, see [its page](docs/hangul.md)), SimpleText, StarWriter, ST Writer, Tempus Word, Text602, TextMaker, ProWrite, Wordworth, Final Writer, KindWords, Word of Psion, Quill, Paige, Papyrus, PFS:Write and its family, Pocket Word, WriteNow, WordPerfect 4 and later and that for the Macintosh, WordStar, WordStar 2000, WordStar for Windows, .doc, .docx with the XML of Word 2003, OpenDocument text with that of OpenOffice 1, Windows Write, Word for DOS with Word 1 for the Macintosh, the pictures, the front door, the program and the tests.

As a module for a web page (wasm32, `opt-level = "s"`, one unit, brotli), reading and writing, all formats together are 1.2 MB on 2026-12-29, and 1.3 MB with the conversion of pictures. One format alone is 129 KB (MacWrite II) to 348 KB (.doc with all its versions), of which about 120 KB is shared: 91 KB
of that are tables of character sets, mostly of Chinese, Japanese and Korean.

A spreadsheet would get a model of its own beside `docmeleon-text`. It would share the core, the packing, the pictures and the front door. None is built now.

## Two layers per format

1. **The file.** `File::parse(bytes)` takes a file apart into its own structures, unknown parts included; `to_bytes` puts it together again.
   For every file that `parse` accepts, damaged ones too, `parse(bytes).to_bytes() == bytes`.
2. **The meaning.** `read(&File)` gives a document and the losses; `write(&Document)` gives a new `File` and the losses.

The first layer can be tested on any file without an opinion on what it means. The promise of equal bytes is the first layer's alone: opening a
document and saving it through the model writes a new file.

## The model

```text
Document   defaults, styles, lists, sections, notes, pictures, own
Section    page, columns, headers and footers (first, even, other pages), numbering, blocks
Block      Paragraph | Table
Paragraph  style, what it says beyond its style, the label of a list, inlines, the format of its mark
Inline     Text | Tab | LineBreak | Break | Note | Picture | Field | Bookmark, each with a style and what it says beyond that
Table      rows of cells; a cell has blocks
```

- **It holds what is said, not what it looks like.** No line ends, page ends or heights of lines. A file that wants them gets what tells its program
  to work them out.
- **Text is only text.** It is Unicode, without control characters or private codes that mean something here. Whatever is not a
  letter is an inline of its own. Where only a font knows what a code shows, the code stays, at U+F000 and up, with that font.
- **Fonts** go by their names. What a file says of one beyond that (serifs or not, letters of one width, a font to take in its place) is with the document, for programs that do not have the font. `known_fonts` adds what the
  name of a font tells by itself, so that a file from an old program says it too. A format without a place for it leaves it out without a word: with the font at hand it changes nothing.
- **Notes and pictures** are kept in lists of the document and named by number. A picture keeps its original bytes. `convert_pictures` puts others in their place when a program
  asks for it: it says which kinds it shows, and nothing else is touched.
- **An item of a list** has its number or sign as it shows, and beside it which list and level it is of. A format without lists writes what it shows as text; one with
  lists writes the list, and its program counts. Every format counts in ways of its own, so the reader counts as its program does, and where the
  model's own simple way (`Counter`) would come to another number, the item says its number.
- **What only today's formats have** (lists, lines around paragraphs, places with names, columns of unequal width) is in the model all the same. `tell_absent` counts it as lost for
  the writers of the others.
- **How far it goes:** what two formats have goes into the model. What one format has goes along as `Own`: the format's name, a key and bytes, on the document,
  a section, a paragraph or an inline. The writer of that format puts it back if it still fits what it hangs on; every other writer leaves it out
  and counts it as a loss.

## Lengths

One type, `Length`: a whole number (`i64`) of 1/914,400 inch, the EMU of Office's drawings. These all fit in it exactly: twips, half and quarter points, WordPerfect's
1/1200 inch, a thousandth of a millimetre, and dots at 72, 80, 96, 144, 160, 300, 360, 600 and 1200 to the inch. Font sizes are lengths too.

- There are no floating-point numbers in the model.
- A length is rounded once, by the writer, to the step of its format, always by the same function: to the nearest, halves away from zero. A reader
  rounds only for a unit that does not fit, with that function too. Layers in between never round.
- Between two paragraphs there is the room below the one and the room above the other. Word of today, and OpenDocument if a setting says so, takes only the
  larger of the two: `Document::shared_room`. A writer whose format cannot say that tells it where two paragraphs both ask for room.
- Indents and tab stops are counted from the edge of the text, not of the paper. A format that counts from the paper is converted with the page's margins.
- Line spacing is a multiple of a line, at least a length, or exactly a length. A multiple stays one: turning it into points takes a font's measures.

## Styles

A style has a name, a kind (paragraph or character), what it is based on, and properties. Every property is an `Option`: `None` means "not said here".
A paragraph and an inline have the same properties for what they say themselves, so "bold by its style" and "bold by hand" stay apart.

- `resolve` gives the full format of a place: defaults, the chain of styles, then its own. Writers of formats without styles use it.
- RTF repeats at each paragraph what its style says. Its reader compares, and keeps only what differs.
- "Based on" can run in a circle in a damaged file. The reader breaks the circle and counts a loss.

## Losses

```rust
pub struct Loss {
    pub what: What,    // Character, Font, Table, Note, Header, Picture, Field, Own, Damage, …
    pub how: How,      // Dropped, Replaced, Approximated
    pub count: u32,
    pub first: Place,  // a byte in the file when reading, a place in the document when writing
}
```

One entry for each pair of `what` and `how`, so that a damaged file cannot make millions. They are data without sentences: a program tells its user in its own
words. Rounding within a format's own step is no loss.

## Limits and hostile files

- No `unsafe`, files, network, threads or clock. A panic is a bug.
- The caller gives `Limits`: memory, work and depth. Readers and writers pay from it before they allocate or loop.
- **Damage is read as far as it goes** and counted as a loss. **A limit that is reached is an error**, never a document that is silently shorter.
- Errors are few: not this format, a version that is not supported, protected by a password, a limit (and which), and on writing: does not fit the format.

## Recognising a file

Each format looks at the bytes and answers no, maybe or sure; a file's name never decides. If no format is sure, the front door takes off the wrappers in which files of a Macintosh travelled (MacBinary, AppleSingle, BinHex; to a fixed depth)
and asks again. The type that such a wrapper says, and the resource fork in it, are used for SimpleText and Nisus only: their files are plain texts without them. The bytes tell enough for the others. So a wrapper can be looked at as a file and as what is in it, and the surer of the two holds.
If two formats are still equal, both are named and the program
chooses.

## An example: MacWrite 1 to 5

A file has a print record and three windows (text, header, footer). Each window is a row of rulers, texts, pictures and page breaks. The first layer keeps all of them with
their place in the file, and the bytes between them.

| In the file | In the model | Lost when writing MacWrite |
|---|---|---|
| Ruler: indents and tabs in dots of the printer, from an inch right of the paper's edge | Properties of the paragraphs after it, as lengths | Tab stops after the tenth, and leaders; right tabs become decimal ones, centred tabs left ones |
| Spacing in half lines, or six lines to an inch | A multiple, or exactly a length | Other spacing becomes the nearest |
| Text in Mac OS Roman, perhaps packed; runs with size, style and font number | Inlines; the font's name, looked up by number | Characters outside the set become `?` |
| Header, footer, "title page" | Those of the section; an empty one for the first page | All but one header and one footer |
| Heights and places of lines and paragraphs | Nothing | Nothing: written as they are likely to be, and MacWrite works them out anew |
| Print record | Page size and margins, and the record as `Own` | Nothing |
| – | Styles | Names; the text keeps its looks |
| – | Tables, notes | Tables become lines with tabs; notes follow their paragraph |

## What others have made

From their descriptions and the crate registry on 2026-12-27. Their code was not opened and none was tried.

| Crate | Licence | What it says it does | Here |
|---|---|---|---|
| `rwml` 0.1.8 | MIT | Reads .doc; reads, writes and edits .docx; from published specifications. First released in July 2026 | Try it when .doc and .docx come |
| `rdocx` 0.18.0 | MIT or Apache-2.0 | Reads, writes and shows .docx | The same |
| `cfb` 0.17.0 | MIT | OLE files | Likely, with .doc |
| `quick-xml` 0.43.0, `zip` 9.10.1 | MIT | XML, ZIP | No: WriteThen's own code for both is small, reads damaged files as far as they go, and was taken over |
| `miniz_oxide` 0.9.1 | MIT, Zlib or Apache-2.0 | DEFLATE | Yes, for ZIP |
| `encoding_rs` 0.8.44 | (Apache-2.0 or MIT) and BSD-3-Clause | Character sets of Windows, the Mac and East Asia | Yes, from RTF on |
| `oem_cp` 2.1.2 | MIT | Character sets of DOS | Likely, with the first DOS format |
| `macbinary` 0.2.1 | Apache-2.0 | Reads MacBinary and resource forks; last release in 2023 | Try it; it does not say that it writes |
| `rtf-parser` 0.5.0, `rtf-grimoire` 0.2.1 | MIT | Reads RTF; splits RTF into tokens | No: neither says it writes, and we need every byte back |
| `xxun-rtf` 0.7.0 | MIT or Apache-2.0 | Reads and writes RTF for a small model: paragraphs, characters, outline levels, tables | No: our model holds more. Good to compare with |
| `wmf-core` 0.1.4 | MIT | WMF to SVG; "a work in progress" | No: it needs seven other crates, and what it draws PICT and WPG need too |
| `carta` 0.0.16, `weavon-rtf` 0.3.3 | MIT or Apache-2.0 | `carta` calls itself a reimplementation of pandoc; Weavon measures itself by pandoc's tests | No, and their code stays shut: pandoc is GPL, and we found nothing on how they were made |
| `unfair-codec-…` 0.1.1 | MPL-2.0 | Some forty crates of one project, since September 2026; most say they read and write. Among them MacWrite, WriteNow 4, ClarisWorks, Works for Windows, WordPerfect 5 and 6, Word for DOS, Windows Write, .doc, RTF | No, and its code stays shut: another licence, and the address it gives for its source answers "not found". As a black box it may be compared with |
| `yolowdoc` 0.2.1 | MIT | Many formats to Markdown, WordPerfect among them | No: Markdown only |
| `xberg-libwpd` 1.5.5 | MIT, around libwpd's MPL | Text of WordPerfect files, by libwpd itself | No, and its code stays shut |
| `binhex` 0.1.0 | GPL-3.0 | BinHex | No: the licence does not go with ours |

No crate under a licence like ours was found that writes WordPerfect, or that reads or writes MacWrite or WriteNow.

## How it is tested

- First layer: every file comes back byte for byte.
- Second layer: random documents are written, read and compared; the losses explain every difference.
- Damaged files by the tens of thousands, within limits of time and memory. The seed of each failure stays as a test.
- What is written is checked by a strict reader made for the test, and opened in another program.
- Each format's page says on how many files and seeds its claims rest. Files in the repository are made by scripts of our own.
