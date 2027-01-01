use crate::test_support::Xorshift;

pub(super) const NAMES: [&str; 24] = [
    "p",
    "b",
    "div",
    "a",
    "svg",
    "math",
    "script",
    "style",
    "title",
    "textarea",
    "table",
    "td",
    "template",
    "font",
    "plaintext",
    "xmp",
    "iframe",
    "noframes",
    "select",
    "object",
    "foreignObject",
    "desc",
    "mi",
    "annotation-xml",
];
const VALUES: [&str; 14] = [
    "",
    " c",
    " c=d",
    " c='>'",
    " c = \"<p>\"",
    " c=d\"",
    " c\"d='e'",
    "/",
    " / ",
    " =c",
    "\n",
    " c=\u{feff}\">\"",
    " c=",
    "\u{feff}",
];
const PIECES: [&str; 26] = [
    "x ",
    "<",
    ">",
    "\"",
    "'",
    "&am",
    "&#65",
    "</>",
    "<!",
    "<!>",
    "<?",
    "</ ",
    "<!-- ",
    "-->",
    "--!>",
    "<![CDATA[",
    "]]>",
    "]",
    "<!doctype html ",
    "\u{feff}",
    "\0",
    "=",
    "/",
    "\r\n",
    "<svg><![CDATA[]]>",
    "<svg><style><![CDATA[",
];

const OPENINGS: [&str; 11] = [
    "</>",
    "<p c = ",
    "<p c=",
    "<p c=\"",
    "<!-- ",
    "<svg><![CDATA[",
    "<svg><![CDATA[]]>",
    "<![CDATA[",
    "<script>",
    "<? ",
    "</ ",
];
const CONTENTS: [&str; 9] = [
    "",
    "x\"",
    "\"x>\"",
    " > ",
    "<a c=\" ",
    "<a c=\" -->",
    "]]>",
    "\0",
    "</s</script",
];
const FORMATTING: [&str; 6] = ["a", "b", "nobr", "i", "font", "code"];
const HOLDERS: [&str; 4] = ["applet", "marquee", "object", "template"];

impl Xorshift {
    fn piece(&mut self) -> String {
        let name = NAMES[self.index(NAMES.len())];
        match self.index(4) {
            0 => format!("<{name}{}", VALUES[self.index(VALUES.len())]),
            1 => format!("<{name}{}>", VALUES[self.index(VALUES.len())]),
            2 => format!("</{name}{}>", VALUES[self.index(VALUES.len())]),
            _ => PIECES[self.index(PIECES.len())].to_owned(),
        }
    }

    pub(super) fn page(&mut self) -> String {
        let mut page = String::new();
        let count = 1 + self.index(12);
        let padded = self.index(count * 2);
        for at in 0..count {
            if at == padded {
                let step = [4_096, 65_536][self.index(2)];
                page.push_str(&" ".repeat(step - self.index(24)));
            }
            page.push_str(&self.piece());
        }
        if self.index(2) == 0 {
            page.push_str("<p");
        }
        page.push_str(&words(2_500));
        page.push_str(&self.piece());
        page.push_str(">x</p>");
        page
    }

    pub(super) fn opening(&mut self) -> String {
        let opening = OPENINGS[self.index(OPENINGS.len())];
        let content = CONTENTS[self.index(CONTENTS.len())];
        let tag = ["", "<p"][self.index(2)];
        format!("{opening}{content}{tag}") + &words(2_500) + ">x</p>"
    }

    pub(super) fn repeated(&mut self, count: usize) -> String {
        let outer = self.index(FORMATTING.len());
        let inner = (outer + 1 + self.index(FORMATTING.len() - 1)) % FORMATTING.len();
        format!("<div><{}><{}>", FORMATTING[outer], FORMATTING[inner]).repeat(count)
    }

    pub(super) fn spread(&mut self) -> (String, String) {
        let holder = HOLDERS[self.index(HOLDERS.len())];
        let name = FORMATTING[self.index(FORMATTING.len())];
        (
            format!("<{holder}></{holder}>"),
            format!("<{name}>x</{name}>"),
        )
    }
}

pub(super) fn words(count: usize) -> String {
    (0..count).map(|at| format!(" a{at}")).collect()
}
