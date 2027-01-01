//! Models sometimes turn shekels into dollars, or drop the currency. A dollar that the source never had is
//! put right after the translation.
use crate::lang::Lang;

/// Replaces `word` where no letter touches it.
fn swap(text: &str, word: &str, new: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(i) = rest.find(word) {
        let after = &rest[i + word.len()..];
        out.push_str(&rest[..i]);
        let free = !out.chars().last().is_some_and(char::is_alphabetic) && !after.chars().next().is_some_and(char::is_alphabetic);
        out.push_str(if free { new } else { word });
        rest = after;
    }
    out + rest
}

/// The length of the number at the start: "1,250" of "1,250." and "99.90" of "99.90".
fn number(s: &str) -> usize {
    let b = s.as_bytes();
    let mut n = 0;
    while n < b.len() && (b[n].is_ascii_digit() || (n > 0 && b",.".contains(&b[n]) && b.get(n + 1).is_some_and(u8::is_ascii_digit))) {
        n += 1;
    }
    n
}

/// "₪50", "50₪" and "50 ₪" all become "50 word".
fn spell(text: &str, sign: char, word: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(i) = rest.find(sign) {
        out.push_str(&rest[..i]);
        rest = &rest[i + sign.len_utf8()..];
        let trimmed = rest.trim_start_matches(' ');
        let n = number(trimmed);
        let before = out.trim_end_matches(' ').ends_with(|c: char| c.is_ascii_digit());
        if n > 0 && !before {
            out.push_str(&trimmed[..n]);
            rest = &trimmed[n..];
        }
        if !out.is_empty() && !out.ends_with(char::is_whitespace) {
            out.push(' ');
        }
        out.push_str(word);
        if rest.starts_with(char::is_alphanumeric) {
            out.push(' ');
        }
    }
    out + rest
}

/// The same amounts with words for signs, to compare by.
fn before(text: &str, from: Lang) -> String {
    let (names, words): (&[&str], [&str; 3]) = match from {
        Lang::He => (&["ש\"ח", "ש״ח", "ש''ח"], ["שקל", "אירו", "פאונד"]),
        _ => (&["NIS", "ILS"], ["shekels", "euros", "pounds"]),
    };
    let text = names.iter().fold(text.to_string(), |t, n| swap(&t, n, "₪"));
    ['₪', '€', '£'].iter().zip(words).fold(text, |t, (s, w)| spell(&t, *s, w))
}

/// The model sometimes drops the currency altogether: "50 אירו" became "50".
fn name_lost(source: &str, output: String) -> String {
    let (told, low) = (before(source, Lang::He), output.to_lowercase());
    for (word, names) in [("שקל", ["shekel", "nis", "₪"]), ("אירו", ["euro", "eur", "€"]), ("פאונד", ["pound", "gbp", "£"])] {
        if names.iter().any(|n| low.contains(n)) {
            continue;
        }
        let Some(i) = told.find(&format!(" {word}")) else { continue };
        let sum = told[..i].rsplit(|c: char| !c.is_ascii_digit() && c != ',' && c != '.').next().unwrap_or("");
        // Only where the same number stands alone in the translation.
        let alone = |at: &usize| {
            let (l, r) = (output[..*at].chars().last(), output[at + sum.len()..].chars().next());
            !l.is_some_and(|c| c.is_alphanumeric() || ".,$".contains(c)) && !r.is_some_and(|c| c.is_alphanumeric() || c == '%' || c == ':')
        };
        if sum.is_empty() {
            continue;
        }
        if let Some(at) = output.match_indices(sum).map(|m| m.0).find(alone) {
            let end = at + sum.len();
            return format!("{} {}s{}", &output[..end], names[0], &output[end..]);
        }
    }
    output
}

/// `source` is Hebrew and `output` English.
pub fn after(source: &str, output: &str) -> String {
    let has = |names: &[&str]| names.iter().any(|n| source.contains(n));
    if !has(&["שקל", "₪", "ש\"ח", "ש״ח", "ש''ח"]) || has(&["$", "דולר", "USD"]) {
        return name_lost(source, output.into());
    }
    let mut out = name_lost(source, spell(output, '$', "shekels"));
    for (bad, good) in [("dollars", "shekels"), ("dollar", "shekel"), ("shekels shekels", "shekels")] {
        out = swap(&out, bad, good);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signs_become_words() {
        for (a, b) in [
            ("זה עולה ₪4,900.", "זה עולה 4,900 שקל."),
            ("99.90 ש״ח בלבד", "99.90 שקל בלבד"),
            ("50₪ או 60 ₪", "50 שקל או 60 שקל"),
            ("€50 לאדם", "50 אירו לאדם"),
            ("כמה ש\"ח?", "כמה שקל?"),
            ("בלי כסף", "בלי כסף"),
        ] {
            assert_eq!(before(a, Lang::He), b);
        }
        assert_eq!(before("NIS 1,250 or ₪300, not UNIS", Lang::En), "1,250 shekels or 300 shekels, not UNIS");
        assert_eq!(before("It's $50", Lang::En), "It's $50");
    }
    #[test]
    fn shekels_stay_shekels() {
        assert_eq!(after("זה עולה 1,250 שקל.", "It costs $1,250."), "It costs 1,250 shekels.");
        assert_eq!(after("50 שקל", "50 dollars"), "50 shekels");
        assert_eq!(after("50 שקל או 20 דולר", "50 shekels or $20"), "50 shekels or $20");
        assert_eq!(after("הכרטיס עולה €50 לאדם.", "The ticket costs 50 per person."), "The ticket costs 50 euros per person.");
        assert_eq!(after("יש הנחה של 100₪ היום.", "There is a discount of 100 today."), "There is a discount of 100 shekels today.");
        assert_eq!(after("50 אירו", "€50"), "€50");
        assert_eq!(after("50 אירו", "in 1950"), "in 1950");
        assert_eq!(after("עולה 20 דולר", "costs $20"), "costs $20");
    }
}
