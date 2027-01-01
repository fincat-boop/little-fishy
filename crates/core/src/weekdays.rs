//! The large model mixes up weekdays, whose Hebrew names are ordinals ("third day"). Saying the day
//! in both languages keeps it right: "יום שלישי (Tuesday)".
use crate::abroad;
use crate::lang::Lang;
use regex::Regex;
use std::sync::LazyLock;

const EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const HE: [&str; 7] = ["ראשון", "שני", "שלישי", "רביעי", "חמישי", "שישי", "שבת"];
const TIME: &str = " בבוקר בערב בלילה בצהריים אחרי אחה\"צ לפני הבא הקרוב שעבר בשעה באחת בשתיים בשלוש בארבע בחמש בשש בשבע בשמונה בתשע בעשר ";

/// Only English is helped on its way into Hebrew: with the other languages the hint cost words there.
pub fn spell(text: &str, from: Lang, to: Lang) -> String {
    match from {
        Lang::He => TIMES.iter().fold(hebrew(text, abroad::days(to)), |t, (r, _, new)| r.replace_all(&t, new.replace(EN_AFTER, abroad::day_after_tomorrow(to))).replace(" -15 דקות", " 15 דקות")),
        Lang::En => TIMES.iter().take(2).fold(english(text), |t, (_, r, _)| {
            let he = if r.as_str().contains("after") { "מחרתיים" } else { "שלשום" };
            r.replace_all(&t, format!("$0 ({he})")).into_owned()
        }),
        _ => text.into(),
    }
}

const EN_AFTER: &str = "the day after tomorrow";

/// Times that the models got wrong: in Hebrew, in English, and what the engine is told.
static TIMES: LazyLock<[(Regex, Regex, &str); 4]> = LazyLock::new(|| {
    [
        (r"(^|[^א-ת])([ולמהש]?)מחרתיים", r"(?i)(the )?day after tomorrow", "$1$2מחרתיים (the day after tomorrow)"),
        (r"(^|[^א-ת])([ולמהש]?)שלשום", r"(?i)(the )?day before yesterday|two days ago|2 days ago", "${1}לפני יומיים"),
        (r"(^|[^א-ת])שלושת רבעי ה?שעה", r"(?i)45|forty.five|three.quarters|3/4", "${1}45 דקות"),
        (r"(^|[^א-ת])([בולמהשכ]?)רבע שעה", r"(?i)15|fifteen|quarter", "${1}${2}-15 דקות"),
    ]
    .map(|(he, en, new)| (Regex::new(he).unwrap(), Regex::new(en).unwrap(), new))
});

/// The Hebrew word given as a hint is the right one, whatever the model wrote before it.
pub fn tidy(hebrew: &str) -> String {
    static HINT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:(?:ב?יום )?(?:שאחרי|אחרי|שלמחרת|למחרת)(?: מחר)?|מחר|אתמול|מחרתיים|שלשום|לפני יומיים)\s*\((מחרתיים|שלשום)\)").unwrap());
    HINT.replace_all(hebrew, "$1").into_owned()
}

/// One of these times is in the Hebrew text and not in the English one.
pub fn time_lost(hebrew: &str, english: &str) -> bool {
    TIMES.iter().any(|(h, e, _)| h.is_match(hebrew) && !e.is_match(english))
}

/// The same for the other languages, where only one side is Hebrew.
pub fn time_differs(hebrew: &str, other: &str, l: Lang) -> bool {
    let there = abroad::times(other, l);
    TIMES.iter().zip(there).any(|((h, ..), t)| h.is_match(hebrew) && !t)
}

fn english(text: &str) -> String {
    static DAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?-u:\b)(sunday|monday|tuesday|wednesday|thursday|friday|saturday)(s?)(?-u:\b)(\.com)?").unwrap());
    DAY.replace_all(text, |c: &regex::Captures| {
        if c.get(3).is_some() {
            return c[0].to_string();
        }
        let i = EN.iter().position(|d| d.eq_ignore_ascii_case(&c[1])).unwrap();
        let day = if i == 6 { "" } else if c[2].is_empty() { "יום " } else { "ימי " };
        format!("{}{} ({day}{})", EN[i], &c[2], HE[i])
    })
    .into_owned()
}

fn hebrew(text: &str, names: [&str; 7]) -> String {
    static PARTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\S+?)([.,!?:;)\x22״]*)(\s+|$)").unwrap());
    let words: Vec<(String, String, String)> = PARTS.captures_iter(text).map(|c| (c[1].into(), c[2].into(), c[3].into())).collect();
    let lead = &text[..text.len() - text.trim_start().len()];
    let core: Vec<&str> = words.iter().map(|w| w.0.as_str()).collect();
    let is_day = |w: &str| matches!(w.trim_start_matches(|c| "ובלמהשכ".contains(c)), "יום" | "ימי");
    let ordinal = |w: &str| HE[..6].iter().position(|h| *h == w);
    let index = |w: &str| {
        ordinal(w).or_else(|| {
            let letter = w.strip_suffix(['\'', '׳'])?;
            ["א", "ב", "ג", "ד", "ה", "ו"].iter().position(|l| *l == letter)
        })
    };
    let next = |n: usize| core.get(n + 1).copied().unwrap_or("");
    let attached = |w: &str| w.char_indices().nth(1).and_then(|(i, _)| ordinal(&w[i..]).map(|d| (w[..i].to_string(), d)));
    let sure: Vec<bool> = (0..core.len()).map(|n| n > 0 && is_day(core[n - 1]) && words[n - 1].1.is_empty() && index(core[n]).is_some() && next(n) != "של").collect();
    let any = sure.contains(&true);
    let form = |i: usize| format!("{} ({})", HE[i], names[i]);
    let mut out = lead.to_string();
    for (n, w) in core.iter().enumerate() {
        let new = if sure[n] {
            index(w).map(form)
        } else if let Some(i) = ordinal(w) {
            let clear = matches!(next(n), "הבא" | "הקרוב" | "שעבר") || (any && n > 0 && matches!(core[n - 1], "עד" | "או"));
            clear.then(|| format!("יום {}", form(i)))
        } else if let Some((p, i)) = attached(w).filter(|(p, _)| "בלמו".contains(p.as_str())) {
            let noun = next(n).starts_with('ה') || next(n).ends_with("ים") || next(n).ends_with("ות");
            let other = any || core.iter().enumerate().any(|(m, c)| m != n && attached(c).is_some_and(|(q, _)| "למ".contains(q.as_str())));
            let ends = !words[n].1.is_empty() || n + 1 == core.len();
            let clear = ends || TIME.contains(&format!(" {} ", next(n))) || (other && !noun);
            (clear && (p != "ו" || any)).then(|| format!("{p}יום {}", form(i)))
        } else {
            None
        };
        out.push_str(&new.unwrap_or_else(|| w.to_string()));
        out.push_str(&words[n].1);
        out.push_str(&words[n].2);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_are_named_twice() {
        for (a, b) in [
            ("נפגש ביום חמישי בשמונה?", "נפגש ביום חמישי (Thursday) בשמונה?"),
            ("עברה מיום שלישי ליום חמישי.", "עברה מיום שלישי (Tuesday) ליום חמישי (Thursday)."),
            ("אפשר ביום ג' בערב", "אפשר ביום שלישי (Tuesday) בערב"),
            ("נדבר בשלישי בבוקר", "נדבר ביום שלישי (Tuesday) בבוקר"),
            ("נדבר ברביעי", "נדבר ביום רביעי (Wednesday)"),
        ] {
            assert_eq!(spell(a, Lang::He, Lang::En), b);
        }
        assert_eq!(spell("אגיע עוד רבע שעה, או מחרתיים", Lang::He, Lang::En), "אגיע עוד 15 דקות, או מחרתיים (the day after tomorrow)");
        assert_eq!(spell("נדחה ברבע שעה", Lang::He, Lang::En), "נדחה ב-15 דקות");
        assert_eq!(spell("the day after tomorrow", Lang::En, Lang::He), "the day after tomorrow (מחרתיים)");
        assert_eq!(tidy("אהיה שם ביום שאחרי (מחרתיים)."), "אהיה שם מחרתיים.");
        assert!(time_lost("עוד רבע שעה", "in half an hour") && !time_lost("עוד רבע שעה", "in 15 minutes"));
        assert_eq!(spell("out till monday, or Fridays", Lang::En, Lang::He), "out till Monday (יום שני), or Fridays (ימי שישי)");
    }
    #[test]
    fn days_in_other_languages_only_on_the_way_out() {
        assert_eq!(spell("מיום שלישי ליום חמישי", Lang::He, Lang::Ru), "מיום שלישי (вторник) ליום חמישי (четверг)");
        assert_eq!(spell("אולי מחרתיים", Lang::He, Lang::Es), "אולי מחרתיים (pasado mañana)");
        for (s, l) in [("В среду не могу, может в четверг?", Lang::Ru), ("ما بقدر يوم الأربعاء", Lang::Ar), ("El miércoles no puedo", Lang::Es), ("Mittwoch kann ich nicht", Lang::De)] {
            assert_eq!(spell(s, l, Lang::He), s);
        }
    }
    #[test]
    fn ordinals_and_everything_else_stay() {
        for t in ["יש לי שני ילדים", "הפרק השלישי טוב", "  שתי שורות\n\nועוד אחת  ", "בשני המקרים", "ביום שני של החג", "נעבור ל-monday.com", ""] {
            assert_eq!(spell(t, Lang::He, Lang::En), t);
        }
        assert_eq!(spell("on monday.com", Lang::En, Lang::He), "on monday.com");
    }
}
