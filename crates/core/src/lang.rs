use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    He,
    En,
    Es,
    Fr,
    Ru,
    Ar,
    De,
    It,
    Pt,
}

impl Lang {
    pub const FOREIGN: [Lang; 8] = [Lang::En, Lang::Es, Lang::Fr, Lang::Ru, Lang::Ar, Lang::De, Lang::It, Lang::Pt];
    /// Offered in the settings, with a warning where tests showed weaker translations. The others
    /// wait: French is often formal with friends, and Italian changed days and relations in the test.
    pub const OFFERED: [(Lang, Option<&'static str>); 6] = [
        (Lang::En, None),
        (Lang::Es, None),
        (Lang::Pt, None),
        (Lang::Ar, Some("התרגום הוא לערבית כתובה ורשמית, ולפעמים מפספס משמעות. כדאי לקרוא לפני ששולחים.")),
        (Lang::Ru, Some("התרגום יוצא לפעמים רשמי מדי לחברים. כדאי לקרוא לפני ששולחים.")),
        (Lang::De, Some("התרגום יוצא לפעמים רשמי מדי לחברים. כדאי לקרוא לפני ששולחים.")),
    ];

    pub fn code(self) -> &'static str {
        match self {
            Lang::He => "he",
            Lang::En => "en",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::Ru => "ru",
            Lang::Ar => "ar",
            Lang::De => "de",
            Lang::It => "it",
            Lang::Pt => "pt",
        }
    }
    pub fn from_code(code: &str) -> Option<Lang> {
        std::iter::once(Lang::He).chain(Self::FOREIGN).find(|l| l.code() == code)
    }
    pub fn english_name(self) -> &'static str {
        match self {
            Lang::He => "Hebrew",
            Lang::En => "English",
            Lang::Es => "Spanish",
            Lang::Fr => "French",
            Lang::Ru => "Russian",
            Lang::Ar => "Arabic",
            Lang::De => "German",
            Lang::It => "Italian",
            Lang::Pt => "Portuguese",
        }
    }
    pub fn hebrew_name(self) -> &'static str {
        match self {
            Lang::He => "עברית",
            Lang::En => "אנגלית",
            Lang::Es => "ספרדית",
            Lang::Fr => "צרפתית",
            Lang::Ru => "רוסית",
            Lang::Ar => "ערבית",
            Lang::De => "גרמנית",
            Lang::It => "איטלקית",
            Lang::Pt => "פורטוגזית",
        }
    }
    /// Written with the same letters as English.
    pub fn latin(self) -> bool {
        !matches!(self, Lang::He | Lang::Ar | Lang::Ru)
    }
    pub fn rtl(self) -> bool {
        matches!(self, Lang::He | Lang::Ar)
    }
}

/// `Some(true)` for Hebrew, `Some(false)` for anything else, `None` when there is nothing to
/// translate (digits, emoji, a bare link).
pub fn is_hebrew(text: &str) -> Option<bool> {
    let (mut he, mut other) = (0usize, 0usize);
    for word in text.split_whitespace() {
        if word.contains("://") || word.starts_with("www.") || word.contains('@') {
            continue;
        }
        for c in word.chars().filter(|c| c.is_alphabetic()) {
            if ('\u{0590}'..='\u{05FF}').contains(&c) || ('\u{FB1D}'..='\u{FB4F}').contains(&c) {
                he += 1
            } else {
                other += 1
            }
        }
    }
    if he + other == 0 {
        return None;
    }
    // Hebrew chat is full of English product names, so a third is enough to call it Hebrew.
    Some(he * 2 >= other)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_direction() {
        assert_eq!(is_hebrew("מה קורה?"), Some(true));
        assert_eq!(is_hebrew("See you at 5"), Some(false));
        assert_eq!(is_hebrew("שלחתי לך את ה-invoice ב-Google Drive"), Some(true));
        assert_eq!(is_hebrew("Say שלום to everyone at the office"), Some(false));
    }
    #[test]
    fn nothing_to_translate() {
        for t in ["", "  ", "12:30", "👍👍", "https://example.com/a", "a@b.co"] {
            assert_eq!(is_hebrew(t), None, "{t}");
        }
    }
}
