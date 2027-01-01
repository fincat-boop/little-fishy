//! Small models sometimes change a weekday, a number or a currency while the sentence still reads
//! well. This compares the two texts, so the panel can ask for a second look. It never blocks.

use crate::abroad;
use crate::lang::Lang;
use std::sync::LazyLock;
use regex::Regex;

const DAYS: [(&str, &str); 6] = [
    ("sunday", "ראשון"),
    ("monday", "שני"),
    ("tuesday", "שלישי"),
    ("wednesday", "רביעי"),
    ("thursday", "חמישי"),
    ("friday", "שישי"),
];
const MONEY: [&[&str]; 3] = [
    &["₪", "שקל", "ש\"ח", "ש״ח", "shekel", "nis", "ils"],
    &["$", "דולר", "dollar", "usd", "bucks"],
    &["€", "יורו", "אירו", "euro", "eur"],
];

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| c.is_whitespace() || "-–—,/()".contains(c))
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Hebrew weekdays are ordinals ("third day"), so only a word after "יום" surely is one.
fn days(words: &[String], sure: bool) -> [bool; 6] {
    let mut found = [false; 6];
    for (i, w) in words.iter().enumerate() {
        for (d, (en, he)) in DAYS.iter().enumerate() {
            let after_day = i > 0 && words[i - 1].ends_with("יום");
            let hebrew = if sure { after_day && w == he } else { w.ends_with(he) };
            found[d] |= hebrew || w.trim_end_matches("'s").trim_end_matches('s') == *en;
        }
    }
    found
}

fn numbers(text: &str) -> Vec<String> {
    let plain = text.replace(',', "");
    plain.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).map(str::to_string).collect()
}

fn money(text: &str, words: &[String]) -> [bool; 3] {
    MONEY.map(|names| {
        names.iter().any(|n| {
            if n.chars().count() <= 3 && n.is_ascii() && *n != "$" {
                words.iter().any(|w| w == n)
            } else {
                text.to_lowercase().contains(n)
            }
        })
    })
}

/// Whether the panel should ask for a second look.
pub fn doubt(source: &str, output: &str, from: Lang, to: Lang) -> bool {
    let (changed, source) = crate::halves::compare(source, output, from, to);
    changed
        || match (from, to) {
            (Lang::He, Lang::En) | (Lang::En, Lang::He) => differ(&source, output),
            (Lang::He, _) | (_, Lang::He) => differ_abroad(&source, output, from, to),
            _ => differ_from_english(&source, output, from, to),
        }
}

/// The same question for the other languages, where one of the two texts is Hebrew.
pub fn differ_abroad(source: &str, output: &str, from: Lang, to: Lang) -> bool {
    let (hebrew, other, l) = if from == Lang::He { (source, output, to) } else { (output, source, from) };
    let (words, there) = (words(hebrew), abroad::named(other, l));
    let (sure, maybe) = (days(&words, true), days(&words, false));
    let theirs = abroad::numbers(output);
    (0..6).any(|i| (sure[i] && !there[i]) || (there[i] && !maybe[i]))
        || crate::weekdays::time_differs(hebrew, other, l)
        || abroad::numbers(source).iter().any(|n| !theirs.contains(n))
        || abroad::money(source) != abroad::money(output)
}

/// The same question between English and a language other than Hebrew.
pub fn differ_from_english(source: &str, output: &str, from: Lang, to: Lang) -> bool {
    let (a, b) = (abroad::named(source, from), abroad::named(output, to));
    // "mon", "tues", and Portuguese days that are also "second" to "sixth": the text may be right.
    static SHORT: LazyLock<[Regex; 6]> = LazyLock::new(|| {
        [r"sun\b", r"mon\b|second", r"tues?\b|third", r"wed\b|fourth", r"thu(rs?)?\b|fifth", r"fri\b|sixth"].map(|p| Regex::new(&format!(r"(?i)\b(?:{p})")).unwrap())
    });
    let english = if from == Lang::En { source } else { output };
    let days = (0..6).any(|i| a[i] != b[i] && !SHORT[i].is_match(english));
    // A quarter is also a room in Spanish, so the minutes count only from English.
    let (t, u) = (abroad::times(source, from), abroad::times(output, to));
    let times = (0..4).any(|i| t[i] && !u[i] && (i < 2 || from == Lang::En));
    let theirs = abroad::numbers(output);
    static LATER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(\d{1,2})(?:[:.]\d\d)?\s?p\.?m\b").unwrap());
    // "3pm" is rightly "15:00".
    let later: Vec<(String, String)> = [source, output].iter().flat_map(|t| LATER.captures_iter(t)).filter_map(|c| c[1].parse::<u32>().ok()).map(|n| (n.to_string(), (n + 12).to_string())).collect();
    // The minutes of a full hour may go: "15:00" is "3pm".
    static FULL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d)[:.]00\b").unwrap());
    let numbers = abroad::numbers(&FULL.replace_all(source, "$1")).iter().any(|n| !theirs.contains(n) && !later.iter().any(|(a, b)| (n == a && theirs.contains(b)) || (n == b && theirs.contains(a))));
    days || times || numbers || abroad::money(source) != abroad::money(output)
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// Whether a weekday, number or currency in one text is missing or different in the other.
pub fn differ(source: &str, output: &str) -> bool {
    let (a, b) = (words(source), words(output));
    let within = |x: [bool; 6], y: [bool; 6]| (0..6).all(|i| !x[i] || y[i]);
    if !within(days(&a, true), days(&b, false)) || !within(days(&b, true), days(&a, false)) {
        return true;
    }
    if crate::weekdays::time_lost(source, output) || crate::weekdays::time_lost(output, source) {
        return true;
    }
    let theirs = numbers(output);
    // "15.3" became "March 15th".
    static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[^\d.,])\d{1,2}[./](\d{1,2})(?:[^\d.,/]|[.,]?\s|[.,]?$)").unwrap());
    let low = output.to_lowercase();
    let month = |n: &str| {
        let name = n.parse::<usize>().ok().and_then(|m| MONTHS.get(m.wrapping_sub(1)));
        name.is_some_and(|m| low.contains(m)) && DATE.captures_iter(source).any(|c| c[1].trim_start_matches('0') == n.trim_start_matches('0'))
    };
    if numbers(source).iter().any(|n| !theirs.contains(n) && !month(n)) {
        return true;
    }
    let (x, y) = (money(source, &a), money(output, &b));
    (0..3).any(|i| x[i] != y[i])
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Real outputs, and invented mistakes.
    #[test]
    fn dates_in_words() {
        assert!(!differ("בתוקף עד 15.3, אחרי זה לא", "Valid until March 15th, not after that"));
        assert!(!differ("ניפגש ב-7/9", "Let's meet on September 7"));
        assert!(differ("בתוקף עד 15.3, אחרי זה לא", "Valid until April 15th, not after that"));
        assert!(differ("זה עולה 3 שקל", "It costs a few shekels in March"));
    }
    #[test]
    fn from_english_and_back() {
        for (en, l, t) in [
            ("See you on Monday at 3pm, it costs $40", Lang::Es, "Nos vemos el lunes a las 15:00, cuesta 40 $"),
            ("See you on Monday at 3pm", Lang::De, "Wir sehen uns am Montag um 15 Uhr"),
            ("The day after tomorrow at 10:30", Lang::Fr, "Après-demain à 10h30"),
            ("It's 1,250 euros", Lang::It, "Sono 1.250 euro"),
            ("The second option is fine", Lang::Pt, "A segunda opção está boa"),
            ("Mon or Tues works", Lang::Pt, "Segunda ou terça está bom"),
            ("Friday morning", Lang::Ru, "В пятницу утром"),
            ("It's 20 bucks", Lang::Pt, "São 20 dólares"),
            ("See you Thursday", Lang::Ar, "أراك يوم الخميس"),
            ("In fifteen minutes", Lang::Es, "En quince minutos"),
        ] {
            assert!(!differ_from_english(en, t, Lang::En, l), "{en} / {t}");
            assert!(!differ_from_english(t, en, l, Lang::En), "{t} / {en}");
        }
        for (en, l, t) in [
            ("See you on Monday", Lang::Es, "Nos vemos el martes"),
            ("See you tomorrow", Lang::De, "Bis Montag"),
            ("It costs 250 shekels", Lang::Es, "Cuesta 250 euros"),
            ("It costs $40", Lang::It, "Costa 14 $"),
            ("The day after tomorrow", Lang::Pt, "Amanhã"),
            ("Three quarters of an hour", Lang::Es, "Media hora"),
        ] {
            assert!(differ_from_english(en, t, Lang::En, l), "{en} / {t}");
        }
        assert!(!differ_from_english("Mi cuarto está listo", "My room is ready", Lang::Es, Lang::En));
    }
    #[test]
    fn other_languages() {
        use Lang::*;
        for (s, o, l) in [
            ("הפגישה עברה מיום שלישי ליום חמישי בשעה 10:30.", "Встреча была перенесена с вторника на четверг, на 10:30.", Ru),
            ("הפגישה עברה מיום שלישי ליום חמישי בשעה 10:30.", "تم تأجيل الاجتماع من يوم الثلاثاء إلى يوم الخميس في تمام الساعة 10:30.", Ar),
            ("ביום ראשון אני לא יכולה, אולי ביום רביעי אחרי הצהריים?", "El domingo no puedo, ¿quizás el miércoles por la tarde?", Es),
            ("זה עולה 1,250 שקל כולל משלוח", "Das kostet 1.250 Shekel inklusive Versand.", De),
            ("זה עולה 1,250 שקל כולל משלוח", "Это стоит 1 250 шекелей с доставкой", Ru),
            ("סליחה אחי, אגיע עוד רבע שעה", "Perdona, llego en un cuarto de hora", Es),
            ("שכחתי את המטען, תשמור לי עליו עד שבת", "bitte behalte ihn bis Samstag", De),
            ("יש לי שני ילדים", "Tengo dos hijos", Es),
        ] {
            assert!(!differ_abroad(s, o, He, l), "{s} / {o}");
        }
        for (s, o, l) in [
            ("הפגישה עברה מיום שלישי ליום חמישי", "Встреча была перенесена с вторника на пятницу", Ru),
            ("תשמור לי עליו עד שבת", "يرجى الاحتفاظ به حتى يوم الجمعة.", Ar),
            ("זה עולה 1,250 שקל", "Ça fait 1250€", Fr),
            ("זה עולה 1,250 שקל", "Cuesta 1.200 shekels", Es),
            ("אגיע עוד רבע שעה", "بوصل بعد نص ساعة", Ar),
        ] {
            assert!(differ_abroad(s, o, He, l), "{s} / {o}");
        }
        for (s, o, l) in [
            ("Mittwoch kann ich nicht, vielleicht Donnerstagabend?", "ביום רביעי לא, אולי בערב יום חמישי?", De),
            ("ما بقدر يوم الأربعاء، ممكن الخميس المسا؟", "לא אוכל ביום רביעי, אפשר ביום חמישי בערב?", Ar),
            ("Cuesta 480 séqueles", "זה עולה 480 שקל", Es),
            ("Ok, on se voit dimanche à 9h15 ?", "בסדר, נפגש ביום ראשון בשעה 9:15?", Fr),
        ] {
            assert!(!differ_abroad(s, o, l, He), "{s} / {o}");
        }
        assert!(differ_abroad("Cuesta 480 séqueles", "זה עולה 480 יורו", Es, He));
    }
    /// All of these are real outputs from comparing engines.
    #[test]
    fn catches_real_mistakes() {
        for (s, o) in [
            ("הפגישה עברה מיום שלישי ליום חמישי.", "The meeting has been moved from Wednesday to Friday."),
            ("אשמח לקבל את הצעת המחיר עד יום חמישי.", "I would appreciate receiving the price quote by Friday."),
            ("Can we move it from Tuesday to Thursday at 8:30?", "האם נוכל לשנות את הפגישה מיום שני ליום רביעי בשעה 8:30?"),
            ("אני לא יכול להגיע מחרתיים, רק ביום רביעי.", "I won't be able to make it on Tuesday; I'm only available on Wednesday."),
            ("זה עולה 1,250 שקל כולל מע\"מ.", "It costs $1,250 including VAT."),
        ] {
            assert!(differ(s, o), "{s} / {o}");
        }
    }
    #[test]
    fn stays_quiet_on_good_ones() {
        for (s, o) in [
            ("הפגישה עברה מיום שלישי ליום חמישי.", "The meeting went from Tuesday to Thursday."),
            ("Can we move it from Tuesday to Thursday at 8:30?", "נוכל להזיז אותו מיום שלישי עד חמישי ב-8:30?"),
            ("יאללה, אני יוצא עכשיו, אגיע עוד רבע שעה.", "I'm going out now, I'll be there in 15 minutes."),
            ("יש לי שני ילדים", "I have two kids"),
            ("זה עולה 1,250 שקל", "It costs 1250 shekels"),
            ("It's $1,250 plus tax, due on Sunday.", "זה 1,250 $ בתוספת מס, עד יום ראשון."),
            ("מה קורה?", "What's up?"),
        ] {
            assert!(!differ(s, o), "{s} / {o}");
        }
    }
}
