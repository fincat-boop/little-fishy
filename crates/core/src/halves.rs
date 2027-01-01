//! Half hours said in words. The German "halb drei" and the Russian "полтретьего" are half an hour before
//! three, and the model made them 3:00 or 9:30. Hebrew, English, French and Italian also went wrong in the test. In
//! these six the engine gets the time in digits. In every language the panel points out a half hour that changed.
use crate::lang::Lang;
use regex::{Captures, Regex};
use std::sync::LazyLock;

/// Hours from one to twelve, as patterns, and then where a half hour is surely a time and where it only may be:
/// "two and a half" is also an amount. `#` stands for the hour, in words or in digits.
struct Words {
    hours: [&'static str; 12],
    sure: &'static str,
    maybe: &'static str,
    /// The hour that is said is the one that has not come yet.
    before: bool,
}

const ENGLISH: Words = Words {
    hours: ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"],
    sure: r"\bhalf[ -]past #\b",
    maybe: r"\bhalf #\b|\b# thirty\b|\b# and a half\b",
    before: false,
};

fn told(l: Lang) -> Words {
    match l {
        Lang::En => ENGLISH,
        Lang::He => Words {
            hours: ["אחת", "שתיים|שתים", "שלוש", "ארבע", "חמש", "שש", "שבע", "שמונה", "תשע", "עשר", "אחת[ -]?עשרה", "שתי[ם]?[ -]?עשרה|שתיים[ -]?עשרה"],
            sure: r"\b(?:(?:ב|ל|מ|כ)-?|(?:ב?שעה|עד|אחרי|לפני|לקראת|בסביבות) )# ?וחצי\b",
            maybe: r"\b[בלמכוהש]{0,2}-?# ?וחצי\b",
            before: false,
        },
        Lang::De => Words {
            hours: ["eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf"],
            sure: r"\bhalb #(?: uhr)?\b",
            maybe: r"\bhalb #\b|\b# uhr dreißig\b",
            before: true,
        },
        Lang::Ru => Words {
            hours: ["перво", "второ", "третье", "четв[её]рто", "пято", "шесто", "седьмо", "восьмо", "девято", "десято", "одиннадцато", "двенадцато"],
            sure: r"\bпол(?:овин[аеуы] |[ -]?)#го\b",
            maybe: r"\bпол(?:овин[аеуы] |[ -]?)#го\b",
            before: true,
        },
        Lang::Es => Words {
            hours: ["una", "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez", "once", "doce"],
            sure: r"\blas? # y media\b",
            maybe: r"\b# y media\b|\b# (?:y )?treinta\b",
            before: false,
        },
        Lang::Fr => Words {
            hours: ["une", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze|midi|minuit"],
            sure: r"\b(?:à|vers|avant|après|dès) # ?(?:h|heures?)? ?et demie?\b",
            maybe: r"\b# ?(?:h|heures?)? ?et demie?\b|\b# heures? trente\b",
            before: false,
        },
        Lang::It => Words {
            hours: ["una", "due", "tre", "quattro", "cinque", "sei", "sette", "otto", "nove", "dieci", "undici", "dodici"],
            sure: r"\b(?:(?:al|dal)?le |(?:al|dal)?l['’])# e mezz[ao]\b",
            maybe: r"\b# e (?:mezz[ao]|trenta)\b",
            before: false,
        },
        Lang::Pt => Words {
            hours: ["uma", "duas", "três", "quatro", "cinco", "seis", "sete", "oito", "nove", "dez", "onze", "doze"],
            sure: r"\b(?:às?|as|das?) # e meia\b",
            maybe: r"\b# e (?:meia|trinta)\b",
            before: false,
        },
        Lang::Ar => Words {
            hours: ["واحد[ةه]", "[تث]اني[ةه]|[تث]نتين", "[تث]ال[تث][ةه]|[تث]لا[تث][ةه]", "رابع[ةه]|[أا]ربع[ةه]", "خامس[ةه]|خمس[ةه]", "سادس[ةه]|ست[ةه]", "سابع[ةه]|سبع[ةه]", "[تث]امن[ةه]|[تث]ماني[ةه]", "تاسع[ةه]|تسع[ةه]", "عاشر[ةه]|عشر[ةه]", "حادي[ةه] عشر[ةه]?|[إا]?حدعش", "[تث]اني[ةه] عشر[ةه]?|[إا]?[تث]نعش"],
            sure: r"الساع[ةه] (?:ال)?# ?و ?(?:ال)?نصف?\b",
            maybe: r"\b(?:ال)?# ?و ?(?:ال)?نصف?\b",
            before: false,
        },
    }
}

struct Found {
    sure: Regex,
    maybe: Regex,
    hours: Vec<Regex>,
    before: bool,
}

fn rules(l: Lang) -> &'static Found {
    static ALL: LazyLock<Vec<(Lang, Found)>> = LazyLock::new(|| {
        std::iter::once(Lang::He)
            .chain(Lang::FOREIGN)
            .map(|l| {
                let w = told(l);
                // The longer names first: "אחת עשרה" is not "אחת".
                let any = w.hours.iter().rev().copied().collect::<Vec<_>>().join("|");
                // In Russian the digits come with an ending of their own, which is rare enough to leave.
                let hour = format!(r"(?P<h>{any}|1[0-2]|[1-9])");
                let build = |p: &str| {
                    // Each part of an alternative needs its own name for the hour.
                    let mut n = 0;
                    let p = p.split('#').collect::<Vec<_>>().join("\u{1}");
                    let p: String = p.chars().map(|c| if c == '\u{1}' { n += 1; hour.replace("(?P<h>", &format!("(?P<h{n}>")) } else { c.to_string() }).collect();
                    Regex::new(&format!("(?i){p}")).unwrap()
                };
                let hours = w.hours.iter().map(|h| Regex::new(&format!("(?i)^(?:{h})$")).unwrap()).collect();
                (l, Found { sure: build(w.sure), maybe: build(w.maybe), hours, before: w.before })
            })
            .collect()
    });
    &ALL.iter().find(|a| a.0 == l).unwrap().1
}

impl Found {
    /// The hour before the half, from 0 to 11.
    fn hour(&self, c: &Captures) -> Option<usize> {
        let said = (1..=3).find_map(|n| c.name(&format!("h{n}")))?.as_str();
        let n = said.parse().ok().or_else(|| self.hours.iter().position(|h| h.is_match(said)).map(|i| i + 1))?;
        Some((n + 12 - self.before as usize) % 12)
    }
    fn all(&self, r: &Regex, text: &str) -> Vec<usize> {
        r.captures_iter(text).filter_map(|c| self.hour(&c)).collect()
    }
}

static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(^|[^\d:.,])(\d{1,2}) ?[:.h] ?30($|[^\d])").unwrap());

fn in_digits(text: &str) -> Vec<usize> {
    let text: String = text.chars().map(|c| if ('٠'..='٩').contains(&c) { char::from(b'0' + (c as u32 - '٠' as u32) as u8) } else { c }).collect();
    DIGITS.captures_iter(&text).filter_map(|c| c[2].parse::<usize>().ok()).filter(|h| *h < 25).map(|h| h % 12).collect()
}

/// "שתיים וחצי דקות" is not a time.
fn amount(l: Lang, after: &str) -> bool {
    static UNIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^ ?(?:[א-ת]+(?:ים|ות)|אחוז|אלף|מיליון|מיליארד|קילו|גרם|טון|ליטר|מטר|ס["״]מ|ק["״]מ|שקל|ש["״]ח|דולר|יורו|אירו|%|₪|\$|€)(?:$|[^א-ת])"#).unwrap());
    static TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ ?ב?צהריים").unwrap());
    l == Lang::He && UNIT.is_match(after) && !TIME.is_match(after)
}

fn surely(text: &str, l: Lang) -> Vec<usize> {
    let r = rules(l);
    r.sure.captures_iter(text).filter(|c| !amount(l, &text[c.get(0).unwrap().end()..])).filter_map(|c| r.hour(&c)).collect()
}
/// Half hours in digits, in the languages where the words went wrong.
pub fn spell(text: &str, from: Lang) -> String {
    if !matches!(from, Lang::He | Lang::En | Lang::De | Lang::Ru | Lang::Fr | Lang::It) {
        return text.into();
    }
    let r = rules(from);
    let (mut out, mut done) = (String::new(), 0);
    for c in r.sure.captures_iter(text) {
        let (Some(h), all) = (r.hour(&c), c.get(0).unwrap()) else { continue };
        if amount(from, &text[all.end()..]) {
            continue;
        }
        let h = if h == 0 { 12 } else { h };
        let said = (1..=3).find_map(|n| c.name(&format!("h{n}"))).unwrap();
        // The words before the hour stay. In German, Russian and English the half is one of them.
        let start = if r.before || from == Lang::En { all.start() } else { said.start() };
        let time = match from {
            Lang::De => format!("{h}:30 Uhr"),
            Lang::Fr => format!("{h}h30"),
            // A letter that is written together with the word.
            Lang::He if text[..start].ends_with(['ב', 'ל', 'מ', 'כ']) => format!("-{h}:30"),
            // "all'una e mezza" is "alle 1:30".
            Lang::It if text[..start].ends_with(['\'', '’']) => {
                out.push_str(text[done..start].trim_end_matches(['\'', '’']));
                done = start;
                format!("e {h}:30")
            }
            _ => format!("{h}:30"),
        };
        out.push_str(&text[done..start]);
        out.push_str(&time);
        done = all.end();
    }
    out + &text[done..]
}

/// Whether a half hour changed, and the source without those that did not, whose digits may rightly be gone.
pub fn compare(source: &str, output: &str, from: Lang, to: Lang) -> (bool, String) {
    let may = |text: &str, l: Lang| [rules(l).all(&rules(l).maybe, text), rules(l).all(&rules(l).sure, text), in_digits(text)].concat();
    let (here, there) = (may(source, from), may(output, to));
    let changed = surely(source, from).iter().any(|h| !there.contains(h)) || surely(output, to).iter().any(|h| !here.contains(h));
    let (r, worded) = (rules(from), [rules(to).all(&rules(to).maybe, output), rules(to).all(&rules(to).sure, output)].concat());
    let mut rest = source.to_string();
    for p in [&r.sure, &r.maybe] {
        rest = p.replace_all(&rest, |c: &Captures| if r.hour(c).is_some_and(|h| there.contains(&h)) { " ".into() } else { c[0].to_string() }).into_owned();
    }
    rest = DIGITS.replace_all(&rest, |c: &Captures| if c[2].parse::<usize>().is_ok_and(|h| worded.contains(&(h % 12))) { " ".into() } else { c[0].to_string() }).into_owned();
    (changed, rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Lang::*;

    #[test]
    fn the_engine_gets_digits() {
        for (l, a, b) in [
            (De, "Passt dir Mittwoch um halb drei?", "Passt dir Mittwoch um 2:30 Uhr?"),
            (De, "Ich bin bis halb eins Uhr da", "Ich bin bis 12:30 Uhr da"),
            (De, "Um halb 8 vor dem Kino", "Um 7:30 Uhr vor dem Kino"),
            (Ru, "Давай встретимся в полтретьего", "Давай встретимся в 2:30"),
            (Ru, "Буду к половине восьмого, ок?", "Буду к 7:30, ок?"),
            (Ru, "Созвонимся в пол первого?", "Созвонимся в 12:30?"),
            (Fr, "On se voit à deux heures et demie ?", "On se voit à 2h30 ?"),
            (Fr, "Rendez-vous à midi et demi", "Rendez-vous à 12h30"),
            (It, "Ci vediamo alle due e mezza?", "Ci vediamo alle 2:30?"),
            (It, "Vengo all'una e mezza", "Vengo alle 1:30"),
            (En, "The shop opens at half past nine", "The shop opens at 9:30"),
            (He, "ניפגש בשתיים וחצי?", "ניפגש ב-2:30?"),
            (He, "אני במשרד עד שבע וחצי היום", "אני במשרד עד 7:30 היום"),
            (He, "בשעה אחת עשרה וחצי אצלי", "בשעה 11:30 אצלי"),
            (He, "בשתים עשרה וחצי בצהריים", "ב-12:30 בצהריים"),
            (He, "מארבע וחצי עד חמש וחצי", "מ-4:30 עד 5:30"),
        ] {
            assert_eq!(spell(a, l), b);
        }
        // Amounts, other words, and languages that the model reads well.
        for (l, t) in [
            (He, "חיכיתי שלוש וחצי שעות"), (He, "עד שלוש וחצי אחוז"), (He, "אחרי שתיים וחצי דקות"), (He, "בשבע וחצי חדרים"), (He, "שנה וחצי"), (He, "חצי שעה"),
            (De, "halb so wild"), (De, "ein halbes Jahr"), (De, "zweieinhalb Stunden"), (Ru, "полгода"), (Ru, "половина первой части"), (Fr, "pendant deux heures et demie"), (Fr, "une heure et demie de route"), (It, "due ore e mezza"),
            (En, "half the team"), (En, "two and a half hours"), (Es, "a las dos y media"), (Pt, "às duas e meia"), (Ar, "الساعة الثانية والنصف"),
        ] {
            assert_eq!(spell(t, l), t);
        }
    }

    /// Real outputs of the model.
    #[test]
    fn a_changed_half_hour_is_noticed() {
        for (f, t, a, b) in [
            (De, En, "Passt dir Mittwoch um halb drei?", "Would Wednesday at 3:00 PM work for you?"),
            (De, He, "Wir treffen uns um halb acht vor dem Kino", "אנחנו נפגשים בשעה שמונה בערך, מול הקולנוע."),
            (Ru, En, "Давай встретимся в полтретьего", "Let's meet at 9:30 AM."),
            (Ru, En, "Я буду дома к половине восьмого", "I will be home by 8:30."),
            (Fr, He, "On se voit à deux heures et demie ?", "האם נוכל להיפגש בעוד שעה וחצי?"),
            (It, En, "Ci vediamo alle due e mezza?", "How about meeting at 12:30?"),
            (He, En, "ניפגש בשתיים וחצי?", "Would it be possible to meet at 12:30?"),
            (He, Es, "אני במשרד עד שבע וחצי", "Estoy en la oficina hasta las 18:30."),
            (En, De, "Can we meet at half past two?", "Passt es dir um halb zwei?"),
            (En, De, "See you at 3", "Bis halb 3"),
        ] {
            assert!(compare(a, b, f, t).0, "{a} / {b}");
        }
        for (f, t, a, b) in [
            (De, En, "Wir treffen uns um halb acht vor dem Kino", "We will meet at 7:30 in front of the cinema."),
            (De, En, "Passt dir Mittwoch um halb drei?", "Would Wednesday at half past two work?"),
            (Es, He, "¿Quedamos a las dos y media?", "האם נפגש בשעה 14:30?"),
            (Fr, En, "Rendez-vous à midi et demi devant le bureau", "Meet at 12:30 PM in front of the office."),
            (Ar, He, "العشاء الساعة سبعة ونص", "ארוחת הערב בשעה שבע וחצי"),
            (He, Ar, "אני במשרד עד שבע וחצי", "أنا في المكتب حتى الساعة السابعة والنصف."),
            (He, Ru, "ניפגש בשתיים וחצי?", "Встретимся в половине третьего?"),
            (En, Es, "Dinner is at half past seven", "La cena es a las siete y media."),
            (En, Pt, "Can we meet at half past two?", "Será que podemos nos encontrar às 14h30?"),
            (En, De, "See you at 2:30", "Bis halb drei"),
            (He, En, "חיכיתי שלוש וחצי שעות", "I waited for three and a half hours"),
            (En, He, "It took two and a half hours", "זה לקח שעתיים וחצי"),
        ] {
            assert!(!compare(a, b, f, t).0, "{a} / {b}");
        }
        // The digits are then not missed by the check of the numbers.
        assert!(!compare("See you at 2:30", "Bis halb drei", En, De).1.contains("30"));
        assert!(!compare("Um halb 3", "At 2:30", De, En).1.contains('3'));
        assert!(compare("See you at 2:30", "Bis 2:45", En, De).1.contains("30"));
    }
}
