use crate::texts::text;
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
    /// What `mine` can be translated into. French and Italian are good from English only: from Hebrew, French
    /// is often formal with friends, and Italian changed days and relations in the test.
    pub fn offered(mine: Lang) -> impl Iterator<Item = Lang> {
        let all = [Lang::He, Lang::En, Lang::Es, Lang::Fr, Lang::It, Lang::Pt, Lang::De, Lang::Ru, Lang::Ar];
        all.into_iter().filter(move |l| *l != mine && (mine == Lang::En || !matches!(l, Lang::Fr | Lang::It)))
    }
    /// The text about weaker translations in the tests, where there is one.
    pub fn weakness(self) -> Option<&'static str> {
        match self {
            Lang::He => Some("weak.he"),
            Lang::Ar => Some("weak.ar"),
            Lang::Ru => Some("weak.ru"),
            Lang::De => Some("weak.de"),
            Lang::Fr => Some("weak.fr"),
            _ => None,
        }
    }
    /// The target to go on with when someone's own language becomes `mine`.
    pub fn target_for(self, mine: Lang) -> Lang {
        match self == mine {
            true if mine == Lang::En => Lang::He,
            true => Lang::En,
            // One that is not offered from the new language.
            false => if Self::offered(mine).any(|l| l == self) { self } else { Lang::En },
        }
    }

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
    pub fn name_in(self, mine: Lang) -> &'static str {
        text(mine, &format!("lang.{}", self.code()))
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
    fn a_language_is_never_its_own_target() {
        for mine in crate::texts::languages() {
            assert!(Lang::offered(mine).all(|l| l != mine && !l.name_in(mine).is_empty()));
            for l in Lang::offered(mine).chain([mine]) {
                assert!(Lang::offered(mine).any(|o| o == l.target_for(mine)), "{mine:?} {l:?}");
            }
        }
        assert_eq!((Lang::En.target_for(Lang::En), Lang::He.target_for(Lang::He), Lang::Es.target_for(Lang::En)), (Lang::He, Lang::En, Lang::Es));
        assert_eq!((Lang::Fr.target_for(Lang::He), Lang::It.target_for(Lang::En)), (Lang::En, Lang::It));
        assert!(Lang::offered(Lang::En).any(|l| l == Lang::Fr) && !Lang::offered(Lang::He).any(|l| matches!(l, Lang::Fr | Lang::It)));
    }
    #[test]
    fn nothing_to_translate() {
        for t in ["", "  ", "12:30", "👍👍", "https://example.com/a", "a@b.co"] {
            assert_eq!(is_hebrew(t), None, "{t}");
        }
    }
}
