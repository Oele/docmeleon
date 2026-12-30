//! Files of Applix Words, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

/// The style that all others come from, as each document has one.
pub(crate) const NORMAL: &str = "<style \"Normal\" no-pageBreak no-keepWith no-block justifyLeft no-indentToLevel \
firstIndent:0 leftIndent:0 rightIndent:0 lineSpacing:0 preParaSpacing:0 postParaSpacing:0 level:0 no-bold no-italic \
no-strikethru no-hidden no-caps no-underline no-hyphenate color:\"Black\" face:\"Times\" size:12 position:0 tag:\"\" \
lB:0:0:\"\" rB:0:0:\"\" tB:0:0:\"\" bB:0:0:\"\" hB:0:0:\"\" vB:0:0:\"\" shading:18:\"\":\"\":\"\" \
horizontalMargin:0 verticalMargin:0 dropShadow:0>";

/// The section that a document of one section ends with.
pub(crate) const SECTION: &str = "<section pageWidth:8500 pageHeight:11000 leftMargin:1000 rightMargin:1000 \
topMargin:1000 bottomMargin:1000 bindingMargin:0 oddHeader:None oddFooter:None sectNumFmt:-1 pageNumFmt:0 pageNumCtl:0>";

/// The parts of a file.
#[derive(Clone, Debug)]
pub(crate) struct Made {
    pub(crate) globals: String,
    /// Behind the first style: others, glossaries, series and colours.
    pub(crate) styles: String,
    pub(crate) flow: String,
    /// Behind the text: notes, headers and objects.
    pub(crate) rest: String,
    pub(crate) variables: String,
}

impl Default for Made {
    fn default() -> Made {
        Made {
            globals: "levelIndent:500 hyphMethod:0 headerMargin:500 footerMargin:500 changeBarPos:0".into(),
            styles: String::new(),
            flow: SECTION.into(),
            rest: String::new(),
            variables: String::new(),
        }
    }
}

impl Made {
    /// A document with this text in one section.
    pub(crate) fn flow(text: &str) -> Made {
        Made { flow: format!("{text}\n{SECTION}"), ..Made::default() }
    }

    /// The file, with its lines broken where they are full, as the program does it.
    pub(crate) fn file(&self) -> Vec<u8> {
        let Made { globals, styles, flow, rest, variables } = self;
        let text = format!(
            "<Applix Words>\n<asc made by a test>\n<Globals {globals}>\n<start_styles>\n{NORMAL}\n{styles}\n<end_styles>\n\
             <start_flow>\n<WP400 \"\">\n{flow}\n<end_flow>\n{rest}\n<start_vars>\n{variables}\n<end_vars>\n<end_document>\n"
        );
        let mut file = String::from("*BEGIN WORDS VERSION=430/320 ENCODING=7BIT\n");
        for line in text.lines() {
            let mut width = 0;
            for c in line.chars() {
                if width == 78 {
                    file.push_str("\\\n ");
                    width = 0;
                }
                file.push(c);
                width += 1;
            }
            file.push('\n');
        }
        file.push_str("*END WORDS\n");
        file.into_bytes()
    }
}
