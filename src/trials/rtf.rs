//! The text of an RTF document, for showing a licence agreement as plain text: groups,
//! paragraphs, `\'xx` (Windows-1252) and `\uN` are read; fonts, colours, pictures and other
//! destinations are dropped, and so is all formatting.

use crate::text::from_cp1252;

/// Destinations whose group holds no text of the document.
const SKIPPED: [&str; 20] = [
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "object",
    "header",
    "headerl",
    "headerr",
    "headerf",
    "footer",
    "footerl",
    "footerr",
    "footerf",
    "listtable",
    "listoverridetable",
    "rsidtbl",
    "generator",
    "themedata",
    "datastore",
];

/// What a control word without a number stands for.
fn symbol(word: &str) -> Option<&'static str> {
    Some(match word {
        "par" | "line" | "sect" | "page" => "\n",
        "tab" => "\t",
        "emdash" => "\u{2014}",
        "endash" => "\u{2013}",
        "lquote" => "\u{2018}",
        "rquote" => "\u{2019}",
        "ldblquote" => "\u{201C}",
        "rdblquote" => "\u{201D}",
        "bullet" => "\u{2022}",
        "emspace" | "enspace" => " ",
        _ => return None,
    })
}

struct State {
    out: String,
    /// The characters still to drop after a `\uN` (its fallback in plain text).
    drop: usize,
    /// The first half of a surrogate pair, from a `\uN`.
    high: Option<u16>,
}

impl State {
    fn put(&mut self, c: char) {
        if self.drop > 0 {
            self.drop -= 1;
        } else {
            self.out.push(c);
        }
    }

    fn unit(&mut self, unit: u16) {
        if self.drop > 0 {
            return;
        }
        match (self.high.take(), unit) {
            (Some(h), 0xDC00..=0xDFFF) => {
                self.out
                    .extend(char::decode_utf16([h, unit]).map(|r| r.unwrap_or('\u{FFFD}')));
            }
            (_, 0xD800..=0xDBFF) => self.high = Some(unit),
            _ => self
                .out
                .push(char::from_u32(unit.into()).unwrap_or('\u{FFFD}')),
        }
    }
}

/// The plain text of an RTF document. Text that is not RTF comes out as it is, cleaned of
/// nothing else; a truncated document gives what was read.
pub fn to_text(rtf: &[u8]) -> String {
    let mut st = State {
        out: String::new(),
        drop: 0,
        high: None,
    };
    // Per open group: whether its text is dropped, and the fallback length of `\uN` (`\ucN`).
    let mut groups: Vec<(bool, usize)> = Vec::new();
    let (mut skip, mut uc) = (false, 1usize);
    let mut i = 0;
    while i < rtf.len() {
        let b = rtf[i];
        i += 1;
        match b {
            b'{' => {
                groups.push((skip, uc));
                // A group that opens with `\*` or a skipped destination is dropped whole.
                let word = rtf[i..].strip_prefix(b"\\*").map(|_| "*").or_else(|| {
                    let rest = rtf[i..].strip_prefix(b"\\")?;
                    let n = rest.iter().take_while(|c| c.is_ascii_alphabetic()).count();
                    std::str::from_utf8(&rest[..n])
                        .ok()
                        .filter(|w| SKIPPED.contains(w))
                });
                skip |= word.is_some();
            }
            b'}' => (skip, uc) = groups.pop().unwrap_or((false, 1)),
            b'\r' | b'\n' => {}
            b'\\' => {
                let Some(&c) = rtf.get(i) else { break };
                i += 1;
                match c {
                    b'\\' | b'{' | b'}' if !skip => st.put(c as char),
                    b'~' if !skip => st.put('\u{A0}'),
                    b'_' if !skip => st.put('-'),
                    b'\'' => {
                        let hex = rtf.get(i..i + 2).and_then(|h| std::str::from_utf8(h).ok());
                        let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) else {
                            continue;
                        };
                        i += 2;
                        if !skip {
                            st.put(from_cp1252(v));
                        }
                    }
                    b'a'..=b'z' | b'A'..=b'Z' => {
                        let n = rtf[i..]
                            .iter()
                            .take_while(|c| c.is_ascii_alphabetic())
                            .count();
                        let word = std::str::from_utf8(&rtf[i - 1..i + n]).unwrap_or("");
                        i += n;
                        let digits = rtf[i..]
                            .iter()
                            .enumerate()
                            .take_while(|(k, c)| c.is_ascii_digit() || (*k == 0 && **c == b'-'))
                            .count();
                        let num = std::str::from_utf8(&rtf[i..i + digits])
                            .ok()
                            .and_then(|d| d.parse::<i64>().ok());
                        i += digits;
                        if rtf.get(i) == Some(&b' ') {
                            i += 1;
                        }
                        match (word, num) {
                            ("uc", Some(n)) => uc = n.clamp(0, 8) as usize,
                            ("u", Some(n)) if !skip => {
                                st.unit(n.rem_euclid(65536) as u16);
                                st.drop = uc;
                            }
                            (w, None) if !skip => {
                                if let Some(s) = symbol(w) {
                                    st.out.push_str(s);
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            _ if skip => {}
            _ => st.put(from_cp1252(b)),
        }
    }
    st.out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_paragraphs_and_groups() {
        let rtf = br"{\rtf1\ansi{\fonttbl{\f0 Arial;}}{\*\generator Foo;}\pard Hello\par World {\b bold} done\par}";
        assert_eq!(to_text(rtf), "Hello\nWorld bold done\n");
    }

    #[test]
    fn escapes_and_unicode() {
        // \'e9 is e acute in 1252, \'80 the euro sign; \u8212? is an em dash with a fallback "?";
        // \u-4 is read as 65532; a pair of surrogates is one character; \uc0 keeps the next char.
        assert_eq!(
            to_text(br"a\'e9\'80 b\u8212? c\\\{\}"),
            "a\u{e9}\u{20ac} b\u{2014} c\\{}"
        );
        assert_eq!(to_text(br"\u-10179?\u-8704?"), "\u{1F600}");
        assert_eq!(to_text(br"\uc0\u233 x"), "\u{e9}x");
        assert_eq!(
            to_text(br"\emdash\~\tab\lquote"),
            "\u{2014}\u{a0}\t\u{2018}"
        );
    }

    #[test]
    fn broken_input_gives_what_was_read() {
        assert_eq!(to_text(br"{\rtf1 ab\"), "ab");
        assert_eq!(to_text(br"ab\'"), "ab");
        assert_eq!(to_text(br"ab\'z1c}}}}"), "abz1c");
        assert_eq!(to_text(b""), "");
        assert_eq!(to_text(br"\u99999999999999999999 x"), "x");
    }

    #[test]
    fn running_headers_and_footers_of_every_page_kind_are_not_text() {
        // A first-page header with a tab and a letter, then the text with a registered and a
        // trademark sign.
        let rtf = br"{\rtf1{\headerf\pard\tab X\par}{\headerl L}{\headerr R}{\footerf F}{\footerl G}{\footerr H}\pard Name\'ae\tab is\'99\par}";
        assert_eq!(to_text(rtf), "Name\u{ae}\tis\u{2122}\n");
    }
}
