# Applix Words

What a document of Applix Words is made of, and what this library makes of it. Applix Words is the word processor of Applixware, an office suite for Unix, Linux and Windows of the nineties; before that it was called Aster\*x. Its files end with `.aw`, and those with help for the program with `.ah`. The library reads them and writes none.

The makers described the format in a chapter of the book for who writes programs with Applixware, which comes with it. The sources are in [PROVENANCE.md](../PROVENANCE.md).

Only the word processor is read, not the drawings (`.ag`), spreadsheets (`.as`) and other documents of Applixware, though they are made alike.

## The file

A file is ASCII text. The first line says what it is, and the last one that nothing is missing:

```
*BEGIN WORDS VERSION=430/320 ENCODING=7BIT
…
*END WORDS
```

430 is release 4.3, and 320 the oldest release that can read the file. Seen are 400 to 441.

Lines are at most some eighty characters long. One that ends with `\` goes on in the next line behind its first space, also in the middle of a word. Lines that begin with `**` are remarks.

All else is statements: `<`, a name, items, and `>`. An item is a word or a text between quotes, and both can have values behind colons: `<P "Standard" leftIndent:1500 lB:27:0:"Black" bold >`. No space is needed around quotes and colons. Many names have a short form: `T` is `text`, `P` is `para`.

In a text these are not themselves:

| Written | Is |
|---|---|
| `\"`, `\\`, `^^` | A quote, a backslash, a caret |
| `\n` | A new line in the same paragraph |
| `^oj` | Two letters from `a` (0) to `p` (15): a character of ISO 8859-1, here `e9`, é. `^aj` is a tab |
| `^)!+` | Three characters from space (0) to `_` (63), of 6, 5 and 5 bits: here `242b`, か of the Japanese set JIS X 0208. A backquote stands for a quote |

In the fonts Symbol and Zapf Dingbats the codes are those of the font.

Lengths are in thousandths of an inch, and the sizes of letters in points.

| Part | What |
|---|---|
| `Globals` | How far a level is indented, where headers and footers begin, and whether there are left and right pages |
| `start_styles` … `end_styles` | Styles, glossaries (`S_G` … `E_G`: text with a name), numbered series and colors |
| `start_flow` … `end_flow` | The text |
| `start_footnote "1"` …, `start_hdrftr "_AX_HF_1"` … | Notes, headers and footers |
| `object "object1"` | A drawing or an equation. Its data stand behind it between `start_data` and `end_data`, as a file of another part of Applixware |
| `start_vars` … `end_vars` | Variables: `V "title@" "…"` |

## The text

What something is stands behind it:

```
<T "A word in ">
<T "bold" bold >
<P "Standard" justifyFull >
<section next_page pageWidth:8500 …>
```

- **`T`** is text with what it says beyond the style of its paragraph: `bold`, `italic`, `underline` and others, each also with `no-` before it, `size:`, `face:`, `color:`, and `position:` in points above the line.
- **`P`** ends a paragraph. It says the style, and what the paragraph has beyond it: how it is aligned, the indents, the room above and below, tab stops, lines around it. What it says of letters is for the mark at its end. A paragraph with tab stops of its own has none of the style.
- **`RS`** begins a row of a table, `CE` ends a cell, and the last cell of a row has `last`. Rows behind each other are one table.
- **`section`** ends a section. It says how that one began, the paper, the margins, the columns, how pages are numbered, and which headers and footers it has. The sides of the paper stay the same with `landscape`.

**Styles** have a `parent`, and the first one is where all come from. The text before the paragraphs of a style, such as a bullet, is in a glossary, and stands in the text again as a field.

**Colors** have a name with cyan, magenta, yellow and black behind it, each from 0 to 255.

**Borders** are how thick, whether double, and a color. `shading:18` is none; the numbers of the patterns are not described.

`lineSpacing` is how much lines are further apart than they would be: 0 in nearly all documents.

## Fields

`S_F`, a method, `FV`, a value, `E_F`. The method is text such as `date 4 -readEval`, and the value is what it showed last. Both can have fields in them, and a value can have paragraphs. What stands between `start_eval_value` and `end_eval_value` is what the program worked out before, and no text.

| Method | In the document |
|---|---|
| `page_number`, `page_count` | The same field |
| `date`, `time` | A field in the same form, if it is worked out again when the document is opened, saved or printed; else the text |
| `footnote`, `footnote_body` | A footnote or an endnote (`endDoc`), and its number in it. One with a text of its own as mark keeps that |
| `glossary`, `plain` | The text |
| `index` | A word for the index |
| `hyper_target`, and the statement `marker` | A place with a name |
| `macro` with `wp_hyperlink@` or `wp_help_hyperlink@` | A link to a place in the document, or to the file or address that it names. To a place that is not there: the text |
| `-` | A place where a word may be parted |
| `series`, `make_index`, `xref`, `var_string`, `if_var`, `merge` and others | The text that they showed last. It is told that they were fields |

## Help files

A file with help has no text of its own. What the program shows is in the glossary `helpGlossary@`, and so that is read. In other documents glossaries are what the writer can put in the text, and they are left out.

## What is told as lost

Drawings and equations; that a paragraph stands in a frame beside the text (it stands in the text here); shades and shadows, of which only the color is known; that text is marked as added or changed; the header of a last page.

The language of a document is only taken over if it is German or French: most files say English, whatever they are in.
