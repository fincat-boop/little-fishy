//! Every text that people see, one file for each language in texts/. Another language is another file there and a
//! line here. A text that is missing in a file is shown in English.
use crate::lang::Lang;
use std::collections::BTreeMap;
use std::sync::LazyLock;

const FILES: [(Lang, &str); 2] = [(Lang::He, include_str!("../../../texts/he.json")), (Lang::En, include_str!("../../../texts/en.json"))];

pub type Table = BTreeMap<String, String>;

static ALL: LazyLock<Vec<(Lang, Table)>> = LazyLock::new(|| {
    let read = |text: &str| serde_json::from_str::<Table>(text).expect("a file in texts/ is not valid");
    let english = read(FILES.iter().find(|f| f.0 == Lang::En).unwrap().1);
    FILES.iter().map(|(l, text)| (*l, english.clone().into_iter().chain(read(text)).collect())).collect()
});

/// The languages that can be "my language".
pub fn languages() -> impl Iterator<Item = Lang> {
    FILES.iter().map(|f| f.0)
}

pub fn table(l: Lang) -> &'static Table {
    &ALL.iter().find(|t| t.0 == l).or(ALL.iter().find(|t| t.0 == Lang::En)).unwrap().1
}

pub fn text(l: Lang, key: &str) -> &'static str {
    table(l).get(key).map_or("", |t| t)
}

/// A text with values in place of its {names}.
pub fn fill(l: Lang, key: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(text(l, key).to_string(), |t, (name, v)| t.replace(&format!("{{{name}}}"), v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;

    fn raw(l: Lang) -> Table {
        serde_json::from_str(FILES.iter().find(|f| f.0 == l).unwrap().1).unwrap()
    }

    #[test]
    fn every_language_says_the_same_things() {
        let holes = Regex::new(r"\{\w+\}").unwrap();
        let of = |t: &str| {
            let mut all: Vec<String> = holes.find_iter(t).map(|m| m.as_str().into()).collect();
            all.sort();
            all
        };
        let english = raw(Lang::En);
        for l in languages() {
            let own = raw(l);
            assert!(own.keys().eq(english.keys()), "{l:?}");
            for (k, t) in &own {
                assert!(!t.trim().is_empty() && of(t) == of(&english[k]), "{l:?} {k}");
            }
        }
        // The example of a wrong layout is in the other alphabet on purpose.
        assert!(!english.iter().filter(|t| t.0 != "fixFrom").any(|(_, t)| t.chars().any(|c| ('\u{590}'..='\u{5ff}').contains(&c))));
    }

    /// Every key in the code is in the files, and nothing in the files is left over.
    #[test]
    fn keys_and_code_agree() {
        let code = [include_str!("../../../ui/setup.html"), include_str!("../../../ui/setup.js"), include_str!("../../../ui/panel.js"), include_str!("../../../app/src/main.rs"), include_str!("shortcut.rs"), include_str!("lang.rs"), include_str!("names.rs")].concat();
        // Keys that are put together from a part that is fixed and one that is not.
        let joined = ["lang.", "weak.", "note.", "keys.", "model.", "tone."];
        let unused: Vec<&String> = table(Lang::En).keys().filter(|k| !code.contains(&format!("\"{k}\"")) && !joined.iter().any(|j| k.starts_with(j))).collect();
        assert!(unused.is_empty(), "{unused:?}");
        let used = Regex::new(r#"(?:\bt\(|data-t(?:-\w+)?=|\btext\(\w+, |\bfill\(\w+, )"([\w.]+)""#).unwrap();
        let missing: Vec<&str> = used.captures_iter(&code).map(|c| c.get(1).unwrap().as_str()).filter(|k| !table(Lang::En).contains_key(*k)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn holes_are_filled() {
        assert_eq!(fill(Lang::En, "words.many", &[("n", "3")]), "3 words");
        assert_eq!(fill(Lang::He, "words.many", &[("n", "3")]), "3 מילים");
        assert_eq!(text(Lang::Fr, "menu.quit"), "Quit");
    }
}
