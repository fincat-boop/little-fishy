//! Accessibility APIs count UTF-16 units, Rust strings count bytes. All ranges here are UTF-16.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize)]
pub struct Range {
    pub start: usize,
    pub len: usize,
}

impl Range {
    pub fn end(self) -> usize {
        self.start + self.len
    }
}

pub fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

fn byte_at(s: &str, unit: usize) -> Option<usize> {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        if n == unit {
            return Some(i);
        }
        n += c.len_utf16();
    }
    (n == unit).then_some(s.len())
}

/// `None` if the range is outside the text or cuts a character in half.
pub fn slice(s: &str, r: Range) -> Option<&str> {
    s.get(byte_at(s, r.start)?..byte_at(s, r.end())?)
}

pub fn splice(s: &str, r: Range, with: &str) -> Option<String> {
    let (a, b) = (byte_at(s, r.start)?, byte_at(s, r.end())?);
    Some(format!("{}{}{}", s.get(..a)?, with, s.get(b..)?))
}

/// Whether an app shows the same text. Web editors swap spaces for non-breaking ones and add a last
/// line break of their own. Offsets stay comparable, because each swap is one unit for one unit.
pub fn same_text(a: &str, b: &str) -> bool {
    let plain = |s: &str| s.trim_end_matches('\n').replace('\u{a0}', " ");
    plain(a) == plain(b)
}

/// The paragraph the caret is in, without surrounding blanks. Lines quoted with `>` and
/// anything after a `-- ` signature line are never picked.
pub fn paragraph_at(text: &str, caret: usize) -> Option<Range> {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        if body == "-- " || body == "--" {
            return None;
        }
        let end = start + len16(line);
        if caret < end || (caret == end && !line.ends_with('\n')) {
            let lead = len16(body) - len16(body.trim_start());
            let inner = body.trim();
            if inner.is_empty() || inner.starts_with('>') {
                return None;
            }
            return Some(Range { start: start + lead, len: len16(inner) });
        }
        start = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf16_ranges_survive_emoji() {
        let s = "היי 😀 מה";
        assert_eq!(slice(s, Range { start: 4, len: 2 }), Some("😀"));
        assert_eq!(slice(s, Range { start: 5, len: 1 }), None);
        assert_eq!(splice(s, Range { start: 7, len: 2 }, "ok").unwrap(), "היי 😀 ok");
        assert_eq!(slice(s, Range { start: 7, len: 50 }), None);
    }
    #[test]
    fn picks_only_the_current_paragraph() {
        let s = "שלום דנה,\n  תודה על המייל.  \n\n> old text\n-- \nJohn";
        let pick = |c| paragraph_at(s, c).and_then(|r| slice(s, r));
        assert_eq!(pick(3), Some("שלום דנה,"));
        assert_eq!(pick(15), Some("תודה על המייל."));
        let blank = len16("שלום דנה,\n  תודה על המייל.  \n");
        assert_eq!(pick(blank), None);
        assert_eq!(pick(blank + 4), None, "quoted");
        assert_eq!(pick(len16(s)), None, "signature");
    }
    #[test]
    fn web_editor_text_counts_as_the_same() {
        assert!(same_text("Hi there", "Hi\u{a0}there\n"));
        assert!(!same_text("Hi there", "Hi there!"));
        assert!(!same_text("a\nb", "a b"));
    }
    #[test]
    fn caret_at_the_very_end() {
        assert_eq!(paragraph_at("אהלן", 4), Some(Range { start: 0, len: 4 }));
        assert_eq!(paragraph_at("אהלן\n", 5), None);
    }
}
