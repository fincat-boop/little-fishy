//! Swaps code inside a message for numbers while the model translates the words around it.
use crate::speech;

/// Stand-ins for pieces of code while a text is on its way through the model.
const FIRST: u32 = 0xE000;
fn stand_in(c: char) -> bool {
    (FIRST..FIRST + 256).contains(&(c as u32))
}

/// Swaps each piece of code for one stand-in character, and back.
pub(crate) struct Code<'a>(Vec<&'a str>);
impl<'a> Code<'a> {
    pub(crate) fn take(text: &'a str) -> (Self, String) {
        let found = speech::pieces(text);
        if found.len() > 256 || text.contains(stand_in) {
            return (Code(vec![]), text.into());
        }
        let (mut out, mut at) = (String::new(), 0);
        for (i, (a, b)) in found.iter().enumerate() {
            out.push_str(&text[at..*a]);
            out.push(char::from_u32(FIRST + i as u32).unwrap());
            at = *b;
        }
        out.push_str(&text[at..]);
        (Code(found.iter().map(|(a, b)| &text[*a..*b]).collect()), out)
    }
    /// With "(1)" in place of each stand-in, and which number is which.
    pub(crate) fn numbered(&self, text: &str) -> Option<(String, Vec<(char, String)>)> {
        let marks: Vec<char> = text.chars().filter(|c| stand_in(*c)).collect();
        let names = (1..).map(|n| format!("({n})")).filter(|n| !text.contains(n.as_str()));
        let marks: Vec<_> = marks.into_iter().zip(names).collect();
        let asked = marks.iter().fold(text.to_string(), |t, (c, n)| t.replace(*c, n));
        (!marks.is_empty()).then_some((asked, marks))
    }
    pub(crate) fn put_back(&self, text: &str) -> String {
        let mut out = String::new();
        for c in text.chars() {
            match self.0.get((c as u32).wrapping_sub(FIRST) as usize) {
                Some(piece) => out.push_str(piece),
                None => out.push(c),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn code_is_swapped_out_and_back() {
        let s = "תבדוק את getUserName ב-config.json ותריץ --force";
        let (code, words) = Code::take(s);
        assert_eq!(words, "תבדוק את \u{E000} ב-\u{E001} ותריץ \u{E002}");
        assert_eq!(code.put_back(&words), s);
        let (asked, marks) = code.numbered(&words).unwrap();
        assert_eq!((asked.as_str(), marks.len()), ("תבדוק את (1) ב-(2) ותריץ (3)", 3));
    }
}
