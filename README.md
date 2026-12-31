# Docmeleon

A Rust library that reads and writes the documents of word processors, old ones first. It knows a document's text, looks, styles, tables, notes and
pictures. It lays nothing out, edits nothing and shows nothing.

- **Nothing is lost without a word.** Opening and saving both give a list of what had no place.
- **Safe with any file.** No `unsafe` code. A file that is damaged gives what is left of it; one that asks for too much
  memory or work gives an error.
- **Two layers.** The structure of a file by itself, byte for byte, and the document in it.

| Format | Reads | Writes | |
|---|---|---|---|
| 1st Word and 1st Word Plus | yes | no | [about it](docs/firstword.md) |
| AbiWord (.abw, .awt, .zabw) | yes | no | [about it](docs/abiword.md) |
| Ami Pro | yes | no | [about it](docs/amipro.md) |
| AppleWorks 1 to 5 for the Apple II, III E-Z Pieces | yes | no | [about it](docs/appleworks.md) |
| AppleWorks GS for the Apple IIgs | yes | no | [about it](docs/appleworks-gs.md) |
| Applix Words (.aw, .ah) | yes | no | [about it](docs/applix.md) |
| Atari Works (.stw) | yes | no | [about it](docs/atariworks.md) |
| ChiWriter for DOS (.chi) | yes | no | [about it](docs/chiwriter.md) |
| ClarisWorks 1 to 5, AppleWorks 5 and 6 | yes | no | [about it](docs/clarisworks.md) |
| Clearlook for OS/2 (.ctx) | yes | no | [about it](docs/clearlook.md) |
| Dagesh and Accent (.dgs, .acc) | yes | no | [about it](docs/dagesh.md) |
| Protext for the Amstrad, Atari ST, Amiga and PC (.ptx, .doc) | yes | no | [about it](docs/protext.md) |
| DCA/RFT of IBM DisplayWrite and others (.rft) | yes | no | [about it](docs/dca.md) |
| DeScribe for OS/2 and Windows (.dwp) | yes | no | [about it](docs/describe.md) |
| DeskMate, Text of Tandy (.doc) | yes | no | [about it](docs/deskmate.md) |
| Final Writer, Final Copy II for the Amiga | yes | no | [about it](docs/finalwriter.md) |
| Framework II to IV for DOS (.fw2, .fw3, .fw4) | yes | no | [about it](docs/framework.md) |
| GeoWrite of GeoWorks Ensemble (.000), geoWrite of the Commodore 64 (.cvt) | yes | no | [about it](docs/geowrite.md) |
| Hangul 2.1, 3, and 2002 and later (.hwp), only if it is turned on | yes | no | [about it](docs/hangul.md). 본 제품은 한글과컴퓨터의 ᄒᆞᆫ글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다. |
| IBM Works for OS/2 (.lwp) | yes | no | [about it](docs/ibmworks.md) |
| FullWrite for the Macintosh | yes | no | [about it](docs/fullwrite.md) |
| Ichitaro, versions 3 to 12 (.jsw, .jaw, .jbw, .jtd) | yes | no | [about it](docs/ichitaro.md) |
| JustWrite and Q&A Write for Windows (.jw, .qw, .qwt) | yes | no | [about it](docs/justwrite.md) |
| KindWords for the Amiga | yes | no | [about it](docs/kindwords.md) |
| MacWrite 1 to 5 | yes | yes | [about it](docs/macwrite.md) |
| MacWrite II | yes | no | [about it](docs/macwrite2.md) |
| MacWrite Pro | yes | no | [about it](docs/macwritepro.md) |
| Nisus and Nisus Writer for the Macintosh | yes | no | [about it](docs/nisus.md) |
| OpenDocument text (.odt; .ott and .fodt to read) | yes | yes | [about it](docs/odt.md) |
| OpenOffice 1 and StarOffice 6 and 7 text (.sxw, .stw) | yes | no | [about it](docs/sxw.md) |
| Paige, the text engine in America Online for the Macintosh, Panorama, Mariner Write Lite and others | yes | no | [about it](docs/paige.md) |
| Papyrus for the Atari, OS/2, Windows and the Mac | yes | no | [about it](docs/papyrus.md) |
| PFS:Write, IBM Writing Assistant, Professional Write and First Choice for DOS | yes | no | [about it](docs/pfswrite.md) |
| Pocket Word (.psw, .pwi) | yes | no | [about it](docs/pocketword.md) |
| ProWrite for the Amiga | yes | no | [about it](docs/prowrite.md) |
| Quill for the Sinclair QL and for DOS (.doc) | yes | no | [about it](docs/quill.md) |
| Rich Text Format | yes | yes | [about it](docs/rtf.md) |
| Signum! 1 and 2 for the Atari ST (.sdo) | yes | no | [about it](docs/signum.md) |
| SimpleText and TeachText for the Macintosh | yes | no | [about it](docs/simpletext.md) |
| StarWriter 2, and StarWriter in StarOffice 3 to 5 | yes | no | [about it](docs/starwriter.md) |
| ST Writer for the Atari ST, ST Writer Elite, MagniWriter ST (.stw, .txt) | yes | no | [about it](docs/stwriter.md) |
| Tempus Word for the Atari ST (.twd) | yes | no | [about it](docs/tempusword.md) |
| Text602 for DOS (.602) | yes | no | [about it](docs/text602.md) |
| TextMaker up to 2010 (.tmd, .tmv) | yes | no | [about it](docs/textmaker.md) |
| Windows Write | yes | yes | [about it](docs/write.md) |
| Word 1 and 2 for Windows (.doc) | yes | no | [about it](docs/winword.md) |
| Word 1 for the Macintosh, Write for the Atari ST | yes | no | [about it](docs/macword1.md) |
| Word 3 to 5 for the Macintosh | yes | no | [about it](docs/macword.md) |
| Word 6 and 95 (.doc) | yes | no | [about it](docs/word6.md) |
| Word 97 to 2003 (.doc) | yes | yes | [about it](docs/doc.md) |
| Word 2007 and later (.docx) | yes | yes | [about it](docs/docx.md) |
| XML of Word 2003 (.xml) | yes | no | [about it](docs/wordml.md) |
| Word for DOS | yes | version 5 | [about it](docs/dosword.md) |
| Word for the Psion Series 3 and Series 5 (.wrd) | yes | no | [about it](docs/psion.md) |
| Word Pro 96 and later (.lwp, .mwp) | yes | no | [about it](docs/wordpro.md) |
| WordPerfect 2 and 3 for the Macintosh | yes | no | [about it](docs/wordperfect-mac.md) |
| WordPerfect 4 | yes | no | [about it](docs/wordperfect4.md) |
| WordPerfect 5.0 and 5.1 | yes | version 5.1 | [about it](docs/wordperfect.md) |
| WordPerfect 6 and later (.wpd) | yes | yes | [about it](docs/wordperfect6.md) |
| WordStar 2000 | yes | no | [about it](docs/wordstar2000.md) |
| WordStar 3 to 7 | yes | version 5.5 | [about it](docs/wordstar.md) |
| WordStar for Windows (.wsd, .wst) | yes | no | [about it](docs/wordstarwindows.md) |
| Wordworth for the Amiga and for Windows | yes | no | [about it](docs/wordworth.md) |
| Works 1 to 4 for the Macintosh | yes | no | [about it](docs/works.md) |
| Works for DOS and Windows | yes | no | [about it](docs/works-windows.md) |
| WriteNow 1 to 4 | yes | versions 4 and 2.2 | [about it](docs/writenow.md) |

Hangul is off unless the feature `hangul` is turned on. The Korean sentence in its row says that this library was developed with reference to
the published documents on Hancom's Hangul document file (.hwp). Hancom asks that every product made with them shows it, so whoever builds one with
this feature on [has to do so too](docs/hangul.md).

Old files of a Macintosh often come in a wrapper: MacBinary, AppleSingle and BinHex are taken off without asking.

Old documents hold pictures that programs of today do not show. They are kept as they are. When a program asks for it, PICT, WMF, WPG,
pictures of GEM and bitmaps of Windows and of the Amiga [become PNG, JPEG or SVG](docs/pictures.md).

More are to come. [DESIGN.md](DESIGN.md) says how it is made, and [PROVENANCE.md](PROVENANCE.md) where the knowledge of each format comes from.

```rust
use docmeleon::{Format, Limits, open, save};

let opened = open(&std::fs::read("letter.rtf")?, &Limits::default())?;
for loss in opened.losses.iter() {
    eprintln!("{loss:?}");
}
let saved = save(&opened.document, Format::Rtf, &Limits::default())?;
```

With the program: `docmeleon letter.rtf` says what is in a file, `docmeleon --text letter.rtf` gives its text, and
`docmeleon letter.rtf new.rtf` converts it. With `--pictures` before the two names, pictures that programs of today do not show in the new format
become others.

Licence: Apache-2.0.
