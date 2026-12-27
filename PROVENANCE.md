# Where our knowledge of each format comes from

One row per source, written down on the day it is first used. Never the source code of a program under another licence.

| Format | Source (description, files, program as a black box) | Address or origin | Used since |
|---|---|---|---|
| RTF | Microsoft, *Word 2007: Rich Text Format (RTF) Specification, version 1.9.1*: `Word2007RTFSpec9.docx`, SHA-256 `d776d05c30a9a4da37685d5a7924a14b5e720b22647365877e7372d30332fc3a` | [Page](https://web.archive.org/web/20180822154709/http://www.microsoft.com/en-us/download/details.aspx?id=10725), [file](https://web.archive.org/web/20180912182711id_/https://download.microsoft.com/download/2/f/5/2f599e18-07ee-4ec5-a1e7-f4e6a9423592/Word2007RTFSpec9.docx) | 2026-12-27 |
| RTF | LibreOffice 26.2.7.3 as a black box: small files made by scripts, random documents of our own tests, and 46 documents converted from old formats. What it writes, shows and makes of them was compared; its source was not opened | <https://www.libreoffice.org> | 2026-12-27 |
| MacWrite 1-5 | WriteThen (Apache-2.0), commit `6a528dc0`: `spec/macwrite.md` and `core/src/macwrite/`, which rest on Apple's Macintosh Technical Notes 11 and 12 and on observation. The parts of a file and what they mean are taken over; how a document is made of them and written is new | WriteThen's repository | 2026-12-27 |
| MacWrite 1-5 | 247 documents of MacWrite 4.5 to 5.0 of 1985 to the early 1990s, read and written again; how high their pages are was measured, and where they have the icons of page numbers | Public archives of Macintosh software, collected by WriteThen | 2026-12-27 |
| MacWrite 1-5 | WriteThen's own reader and writer, compared with ours on those documents | WriteThen's repository | 2026-12-27 |
| WriteNow 1-4 | WriteThen (Apache-2.0), commit `6a528dc0`: `spec/file-format.md`, `file-format-2.md`, `tables.md` and `printing.md`, and the readers and writer in `core/src/`, which rest on observation of WriteNow 4 and of the files it saves. No program was taken apart for them. The parts of a file and what they mean are taken over; how a document is made of them and written is new | WriteThen's repository | 2026-12-27 |
| WriteNow 1-4 | WriteThen, the same commit: its records of characters and spaces beside a text (`spec/file-format.md`; `core/src/unicode.rs`, `rooms.rs`), taken over | WriteThen's repository | 2026-12-27 |
| WriteNow 1-4 | 76 documents of versions 1 to 4, among them the label sheets and samples that came with WriteNow, read and written again | Public archives of Macintosh software, collected by WriteThen | 2026-12-27 |
| WriteNow 4 | 3,725 documents of the experiments on which WriteThen's description of the format rests: most saved by WriteNow 4, the others made by WriteThen. Read and written again | WriteThen | 2026-12-27 |
| WriteNow 3, 4 | 111 documents of WriteThen's experiments with those records, most of them changed by WriteNow 4 afterwards. Read and written again | WriteThen | 2026-12-27 |
| WriteNow 1-4 | WriteThen's own reader and writer, compared with ours on those documents and on random ones | WriteThen's repository | 2026-12-27 |
| WriteNow 4 | WriteNow 4.0.2 as a program: 21 documents that this library wrote, opened and saved in it by WriteThen's agent, and what it saved read again | WriteThen | 2026-12-27 |
