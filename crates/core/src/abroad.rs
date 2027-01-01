//! What the languages other than Hebrew and English need: which of them a text is in, their weekdays,
//! times and currencies. English has its own rules in `facts`, `weekdays` and `money`.
use crate::lang::Lang;
use crate::speech;
use regex::Regex;
use std::sync::LazyLock;

const ES: &str = " que de la el los las un una es en por para con no sí si pero más muy como cómo qué cuándo dónde hola gracias vale está estás estoy soy eres tengo tienes puedo puedes quiero quieres mañana hoy ahora bien bueno buenos buenas días noches tarde señor favor lo se me te le mi tu su ya también porque cuando donde esto eso este esta hasta desde del al y nos vemos hay ser hacer tiempo dinero precio cuesta llegó mucho muchas nada algo siempre nunca después antes aquí allí claro perfecto ";
const FR: &str = " la le les un une des du de et est je tu il elle nous vous on ne pas que qui quoi où quand comment pour avec sans sur dans mais plus très bien merci bonjour salut oui non ça c'est j'ai t'es d'accord demain aujourd'hui maintenant peux peut veux suis es sont été avoir être fait faire ce cette mon ton son ma ta sa mes tes ses au aux si aussi parce déjà encore toujours jamais rien tout tous combien voir ";
const DE: &str = " der die das ein eine einen und ist ich du er sie es wir ihr nicht kein keine ja nein mit für auf aus bei von zu zum zur im am an in den dem des wie was wo wann warum wer aber oder auch noch schon sehr gut danke bitte hallo morgen heute jetzt kann kannst können habe hast hat haben bin bist sind war mir dir mich dich uns dass wenn nur mehr alles nichts immer gerne vielleicht uhr kommen gehen machen klar ";
const IT: &str = " il lo la gli le un una di che è sono sei ho hai ha non per con ma più molto bene grazie ciao sì no come dove quando perché cosa domani oggi adesso ora mi ti ci si del della al alla nel nella questo questa quello tutto niente anche ancora già sempre posso puoi voglio vuoi va buongiorno buonasera allora fare essere prezzo perfetto ";
const PT: &str = " o a os as um uma de do da em no na para por com não sim que é está estou são mas mais muito bem obrigado obrigada oi olá como onde quando porque você vocês eu ele ela nós meu minha seu sua amanhã hoje agora já também isso este esta tudo nada sempre posso pode quero quer vai fazer ser beleza até pra tá perfeito ";
const LATIN: [(Lang, &str, &str); 5] = [(Lang::Es, ES, "ñ¿¡"), (Lang::Fr, FR, "çêèàùœ"), (Lang::De, DE, "ßäöü"), (Lang::It, IT, ""), (Lang::Pt, PT, "ãõ")];

fn common(list: &str, word: &str) -> bool {
    list.contains(&format!(" {} ", word.replace('’', "'").to_lowercase()))
}
/// An everyday word in one of the Latin-alphabet languages here, English aside.
pub fn everyday(word: &str) -> bool {
    word.chars().count() > 1 && LATIN.iter().any(|l| common(l.1, word))
}

/// The language of a text that is not Hebrew. Between Latin languages the chosen one wins when it is
/// close, but English is never taken for another language.
pub fn source(text: &str, chosen: Lang) -> Lang {
    let count = |f: fn(char) -> bool| text.chars().filter(|c| f(*c)).count();
    let latin = count(|c| c.is_ascii_alphabetic() || ('\u{c0}'..='\u{24f}').contains(&c));
    let cyrillic = count(|c| ('\u{400}'..='\u{52f}').contains(&c));
    let arabic = count(|c| ('\u{620}'..='\u{6ff}').contains(&c) && c.is_alphabetic());
    // Product names are Latin in any language, so a third is enough.
    if cyrillic * 2 >= latin && cyrillic > 0 && cyrillic >= arabic {
        return Lang::Ru;
    }
    if arabic * 2 >= latin && arabic > 0 {
        return Lang::Ar;
    }
    let words: Vec<&str> = text.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).filter(|w| !w.is_empty()).collect();
    let english = words.iter().filter(|w| speech::chat(w)).count();
    let score = |l: &(Lang, &str, &str)| words.iter().filter(|w| common(l.1, w)).count() + 2 * text.to_lowercase().contains(|c| l.2.contains(c)) as usize;
    let own = LATIN.iter().find(|l| l.0 == chosen).map(score);
    let best = LATIN.iter().map(|l| (score(l), l.0)).fold((0, chosen), |b, s| if s.0 > b.0 { s } else { b });
    if best.0 >= 2 && best.0 > english && best.0 > own.unwrap_or(0) + own.is_some() as usize {
        return best.1;
    }
    match own {
        // Endings and letter pairs that the other languages hardly have.
        Some(0) if english == 0 => {
            static LIKE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\w(?:ing|tion|ly|ed|ght|ness|ment)\b|\bth|\bwh|oo|'s\b").unwrap());
            if text.is_ascii() && LIKE.is_match(text) { Lang::En } else { chosen }
        }
        Some(n) if n >= english => chosen,
        _ => Lang::En,
    }
}

/// Whether a text is English, for someone who writes in it. Typing in another language is not shown.
pub fn english(text: &str) -> bool {
    let (mut latin, mut other) = (0, 0);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        if c.is_ascii() || ('\u{c0}'..='\u{24f}').contains(&c) { latin += 1 } else { other += 1 }
    }
    let words: Vec<&str> = text.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).filter(|w| !w.is_empty()).collect();
    let own = words.iter().filter(|w| speech::chat(w)).count();
    let best = LATIN.iter().map(|l| words.iter().filter(|w| common(l.1, w)).count() + 2 * text.contains(['¿', '¡', 'ß', 'ñ', 'ã', 'õ']) as usize).max().unwrap_or(0);
    latin > other && best <= own
}

/// Sunday to Saturday, as the engine is told them.
pub fn days(l: Lang) -> [&'static str; 7] {
    match l {
        Lang::Es => ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"],
        Lang::Fr => ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"],
        Lang::De => ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"],
        Lang::It => ["domenica", "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato"],
        Lang::Pt => ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"],
        Lang::Ru => ["воскресенье", "понедельник", "вторник", "среда", "четверг", "пятница", "суббота"],
        Lang::Ar => ["الأحد", "الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت"],
        Lang::En | Lang::He => ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"],
    }
}
pub fn day_after_tomorrow(l: Lang) -> &'static str {
    match l {
        Lang::Es => "pasado mañana",
        Lang::Fr => "après-demain",
        Lang::De => "übermorgen",
        Lang::It => "dopodomani",
        Lang::Pt => "depois de amanhã",
        Lang::Ru => "послезавтра",
        Lang::Ar => "بعد غد",
        Lang::En | Lang::He => "the day after tomorrow",
    }
}

/// How the days and times are found in a text: Sunday to Friday, then the day after tomorrow, the day
/// before yesterday, 45 minutes and a quarter of an hour.
fn told(l: Lang) -> &'static [Regex; 10] {
    fn all(p: [&str; 10]) -> [Regex; 10] {
        p.map(|p| Regex::new(&format!("(?i){p}")).unwrap())
    }
    static T: LazyLock<[[Regex; 10]; 8]> = LazyLock::new(|| {
        [
            all([r"\bdomingos?\b", r"\blunes\b", r"\bmartes\b", r"\bmi[eé]rcoles\b", r"\bjueves\b", r"\bviernes\b", "pasado mañana", "anteayer|antier|antes de ayer|hace (dos|2) días", "45|cuarenta y cinco|tres cuartos", r"\b15\b|quince|cuarto"]),
            all([r"\bdimanches?\b", r"\blundis?\b", r"\bmardis?\b", r"\bmercredis?\b", r"\bjeudis?\b", r"\bvendredis?\b", "après-demain|surlendemain", "avant-hier|il y a (deux|2) jours", "45|quarante-cinq|trois quarts", r"\b15\b|quinze|quart"]),
            all([r"\bsonntag", r"\bmontag", r"\bdienstag", r"\bmittwoch", r"\bdonnerstag", r"\bfreitag", "übermorgen", "vorgestern|vor (zwei|2) tagen", "45|fünfundvierzig|dreiviertel", r"\b15\b|fünfzehn|viertel"]),
            all([r"\bdomenic", r"\bluned[iì]", r"\bmarted[iì]", r"\bmercoled[iì]", r"\bgioved[iì]", r"\bvenerd[iì]", "dopodomani", "altro ?ieri|ieri l.altro|(due|2) giorni fa", "45|quarantacinque|tre quarti", r"\b15\b|quindici|quarto"]),
            all([r"\bdomingos?\b", r"\bsegundas?\b", r"\bter[cç]as?\b", r"\bquartas?\b", r"\bquintas?\b", r"\bsextas?\b", "depois de amanhã", "anteontem|(dois|2) dias", "45|quarenta e cinco|três quartos", r"\b15\b|quinze|quarto"]),
            // "среди" is "among".
            all([r"\bвоскресен", r"\bпонедельник", r"\bвторник", r"\bсред(а|у|ы|е|ой|ам)\b", r"\bчетверг", r"\bпятниц", "послезавтра", "позавчера|(два|2) дня назад", "45|сорок пять|три четверти|без четверти", r"\b15\b|пятнадцать|четверть"]),
            // "اثنين" alone is "two", and "أحد" alone is "someone".
            all(["(ال|لل)[أا]حد", "(ال|لل)[اإ]?[ثت]نين", "[ثت]لا[ثت]ا", "[أا]ربعا", "خميس", "(ال|لل)جمع[ةه]", "بعد (غد|بكر)|بعد ال?غد", "[أا]ول (من )?([أا]مس|[اإ]مبارح)|(قبل|منذ) يومين", "45|خمسة? و ?[أا]ربع|[ثت]لا[ثت]ة? [أا]رباع", r"\b15\b|ربع|خمسة? ?عشر"]),
            all([r"\bsundays?\b", r"\bmondays?\b", r"\btuesdays?\b", r"\bwednesdays?\b", r"\bthursdays?\b", r"\bfridays?\b", "day after tomorrow", "day before yesterday|(two|2) days ago", "45|forty.five|three.quarters", r"\b15\b|fifteen|quarter"]),
        ]
    });
    let i = match l {
        Lang::Es => 0,
        Lang::Fr => 1,
        Lang::De => 2,
        Lang::It => 3,
        Lang::Pt => 4,
        Lang::Ru => 5,
        Lang::Ar => 6,
        Lang::En => 7,
        Lang::He => unreachable!("it has its own rules"),
    };
    &T[i]
}
/// Which of the six weekdays a text names.
pub fn named(text: &str, l: Lang) -> [bool; 6] {
    std::array::from_fn(|i| told(l)[i].is_match(text))
}
/// Whether each of the four times that models get wrong is in a text.
pub fn times(text: &str, l: Lang) -> [bool; 4] {
    std::array::from_fn(|i| told(l)[6 + i].is_match(text))
}

const RUSSIAN: [[&str; 6]; 7] = [
    ["воскресенье", "воскресенье", "воскресенья", "воскресенью", "воскресеньем", "воскресенье"],
    ["понедельник", "понедельник", "понедельника", "понедельнику", "понедельником", "понедельнике"],
    ["вторник", "вторник", "вторника", "вторнику", "вторником", "вторнике"],
    ["среда", "среду", "среды", "среде", "средой", "среде"],
    ["четверг", "четверг", "четверга", "четвергу", "четвергом", "четверге"],
    ["пятница", "пятницу", "пятницы", "пятнице", "пятницей", "пятнице"],
    ["суббота", "субботу", "субботы", "субботе", "субботой", "субботе"],
];

/// The model sometimes keeps the day that was written beside the word: "в пятницу (четверг)". What is in
/// the brackets is right, and takes the case of the word before.
pub fn unbracket(output: &str, to: Lang) -> String {
    static PAIR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([\p{L}-]+) ?\(([\p{L}-]+)\)").unwrap());
    let names = days(to);
    PAIR.replace_all(output, |c: &regex::Captures| {
        let (word, inside) = (c[1].to_lowercase(), c[2].to_lowercase());
        let is = |d: usize, w: &str| if to == Lang::Ru { RUSSIAN[d].contains(&w) } else { names[d].to_lowercase() == w };
        let day = |w: &str| (0..7).find(|d| is(*d, w));
        match (day(&word), day(&inside)) {
            (Some(a), Some(b)) if a == b => c[1].to_string(),
            (Some(a), Some(b)) if to == Lang::Ru => {
                // Masculine days look the same as subject and object. After "в" and "на" it is the object.
                let before = output[..c.get(0).unwrap().start()].trim_end().to_lowercase();
                let object = [" в", " на", " во"].iter().any(|p| format!(" {before}").ends_with(p));
                let case = RUSSIAN[a].iter().position(|w| *w == word).unwrap();
                RUSSIAN[b][if object && case == 0 { 1 } else { case }].into()
            }
            (Some(_), Some(b)) => names[b].into(),
            _ => c[0].into(),
        }
    })
    .into_owned()
}

/// One weekday in a foreign message and another one in its Hebrew: the Hebrew is put right.
pub fn right_day(source: &str, output: &str, from: Lang) -> String {
    static HE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(יום |ימי )(ראשון|שני|שלישי|רביעי|חמישי|שישי)|מוצאי שבת|(?:יום )?שבת").unwrap());
    let there: Vec<usize> = named(source, from).iter().enumerate().filter(|d| *d.1).map(|d| d.0).collect();
    let found: Vec<&str> = HE.find_iter(output).map(|m| m.as_str()).collect();
    let saturday = source.to_lowercase().contains(&days(from)[6].to_lowercase()) || source.contains("суббот") || source.contains("سبت");
    let ([day], [wrong]) = (&there[..], &found[..]) else { return output.into() };
    let right = format!("יום {}", ["ראשון", "שני", "שלישי", "רביעי", "חמישי", "שישי"][*day]);
    if saturday || **wrong == right || wrong.starts_with("ימי") { output.into() } else { output.replacen(wrong, &right, 1) }
}

/// Numbers without signs between the thousands ("1.250", "1 250", "1,250") and without zeros in front.
pub fn numbers(text: &str) -> Vec<String> {
    let c: Vec<char> = text.chars().map(|c| match c {
        '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
        '٬' => ',',
        _ => c,
    }).collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let (mut all, mut now) = (vec![], String::new());
    for i in 0..c.len() {
        if digit(i) {
            now.push(c[i]);
        } else if !now.is_empty() {
            let group = now.len() <= 9 && !now.starts_with('0') && ".,'’ \u{a0}\u{202f}".contains(c[i]) && (1..=3).all(|n| digit(i + n)) && !digit(i + 4);
            if !group {
                all.push(std::mem::take(&mut now));
            }
        }
    }
    all.push(now);
    all.iter().filter(|n| !n.is_empty()).map(|n| n.trim_start_matches('0')).map(|n| if n.is_empty() { "0".into() } else { n.to_string() }).collect()
}

const SHEKEL: &str = r#"₪|shek|schek|shequel|s[eé]quel|chekel|\bsiclos?\b|\bsicli\b|\bnis\b|\bils\b|шекел|شي[كق]ل|شوا[كق]ل|שקל|ש["״]ח\b"#;
const DOLLAR: &str = r"\$|d[oó]l+ar|доллар|бакс|دولار|\busd\b|\bbucks?\b|דולר";
const EURO: &str = r"€|\beuros?\b|\beur\b|евро|يورو|[أا]ورو|יורו|אירו";

/// Shekels, dollars and euros in a text of any language here.
pub fn money(text: &str) -> [bool; 3] {
    static ALL: LazyLock<[Regex; 3]> = LazyLock::new(|| [SHEKEL, DOLLAR, EURO].map(|p| Regex::new(&format!("(?i){p}")).unwrap()));
    std::array::from_fn(|i| ALL[i].is_match(text))
}

/// The model did not know the Spanish "séqueles" and wrote euros. It knows "shekels".
pub fn plain_shekels(text: &str, from: Lang) -> String {
    static ODD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:s[eé]quel(?:es)?|shequel(?:es)?|chekels?|siclos?|sicli)\b").unwrap());
    if matches!(from, Lang::Es | Lang::Pt | Lang::It | Lang::Fr) { ODD.replace_all(text, "shekels").into_owned() } else { text.into() }
}

/// Shekels that came out as dollars or euros go back, where only shekels were in the source.
pub fn keep_shekels(source: &str, output: &str, to: Lang) -> String {
    static AFTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(\d)[ \u{a0}\u{202f}]?(?:€|\$|euros?\b|eur\b|usd\b|d[oó]l+ar(?:es|s|i)?\b|евро|доллар\p{L}*|يورو|دولار\p{L}*|יורו|אירו|דולר(?:ים)?)").unwrap());
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[€$][ \u{a0}]?(\d[\d.,]*\d|\d)").unwrap());
    if money(source) != [true, false, false] || money(output)[0] {
        return output.into();
    }
    let sign = if to == Lang::He { "שקל" } else { "₪" };
    let once = BEFORE.replace_all(output, format!("$1 {sign}"));
    AFTER.replace_all(&once, format!("$1 {sign}")).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Lang::*;
    #[test]
    fn finds_the_language() {
        for (t, chosen, want) in [
            ("Хорошо, увидимся завтра", Es, Ru), ("Хорошо, увидимся завтра", En, Ru), ("تمام، بكرا الصبح", De, Ar), ("Скинь мне в Google Drive", Ru, Ru),
            ("Vale, nos vemos mañana", Es, Es), ("Vale, nos vemos mañana", En, Es), ("Perfecto", Es, Es), ("Muchas gracias", Es, Es), ("Klaviyo", Es, Es),
            ("Ok, bis morgen", De, De), ("Kannst du mir das bitte schicken?", De, De), ("Kannst du mir das bitte schicken?", Es, De), ("Alles klar", De, De),
            ("Va bene, ci vediamo domani", It, It), ("D'accord, on se voit demain", Fr, Fr), ("Beleza, até amanhã", Pt, Pt), ("Obrigado, você é demais", Es, Pt),
            // English is never another language.
            ("See you at 5", Es, En), ("No problem", Es, En), ("Can you send me the contract?", De, En), ("Thanks a lot!", Ru, En), ("Excellent presentation", Es, En),
            ("Was it in the office?", De, En), ("I am in", De, En), ("Invoice attached", Pt, En), ("On me", Fr, En), ("Send it to me", It, En), ("Ok thanks", Ar, En), ("Sounds good", De, En),
            ("Did you talk to Maria de la Cruz?", Es, En), ("hello world", En, En), ("Amazing", En, En),
        ] {
            assert_eq!(source(t, chosen), want, "{t} with {chosen:?}");
        }
    }
    #[test]
    fn numbers_in_any_writing() {
        for t in ["1.250 séqueles a las 9:15", "1 250 shekels à 9h15", "1,250 שקל ב-09:15", "١٢٥٠ شيكل 9:15", "1\u{202f}250 9.15"] {
            assert_eq!(numbers(t), ["1250", "9", "15"], "{t}");
        }
        assert_eq!(numbers("99,90 y 1.250.000, tel. 052 123"), ["99", "90", "1250000", "52", "123"]);
    }
    #[test]
    fn days_are_put_right() {
        assert_eq!(unbracket("Встреча на вторник (понедельник), перенесена на среду (среду) в 16:45", Ru), "Встреча на понедельник, перенесена на среду в 16:45");
        assert_eq!(unbracket("подпишем в пятницу (четверг), не в четверг (среда)", Ru), "подпишем в четверг, не в среду");
        assert_eq!(unbracket("el martes (jueves) (o antes)", Es), "el jueves (o antes)");
        assert_eq!(unbracket("Dana (Haifa)", Es), "Dana (Haifa)");
        assert_eq!(right_day("Давай лучше во вторник в 18:30", "בואו נדבר ביום שני בשעה 18:30.", Ru), "בואו נדבר ביום שלישי בשעה 18:30.");
        assert_eq!(right_day("antes del viernes", "עד מוצאי שבת?", Es), "עד יום שישי?");
        for (s, o, l) in [("bis Freitag oder Montag", "עד יום שישי או יום שני", De), ("am Dienstag", "ביום שלישי", De), ("vor Samstag, nicht Freitag", "לפני שבת", De), ("mañana", "ביום שני", Es)] {
            assert_eq!(right_day(s, o, l), o);
        }
        assert!(!money("אשלח לך, אני שמח")[0] && money("300 ש\"ח")[0]);
    }
    #[test]
    fn shekels_stay_shekels() {
        assert_eq!(plain_shekels("Cuesta 480 séqueles", Es), "Cuesta 480 shekels");
        assert_eq!(keep_shekels("Cuesta 480 séqueles", "המחיר הוא 480 יורו, אבל", He), "המחיר הוא 480 שקל, אבל");
        assert_eq!(keep_shekels("זה 1,250 שקל", "Ça fait 1250€ avec", Fr), "Ça fait 1250 ₪ avec");
        assert_eq!(keep_shekels("זה 50 שקל", "Das kostet €50.", De), "Das kostet 50 ₪.");
        assert_eq!(keep_shekels("50 שקל או 20 דולר", "50 dólares o 20 dólares", Es), "50 dólares o 20 dólares");
        for t in ["480 séqueles", "480 шекелей", "480 شيكل", "480 شواقل", "480 Schekel", "480 Shekel", "480 siclos", "₪480", "480 NIS"] {
            assert_eq!(money(t), [true, false, false], "{t}");
        }
        assert_eq!(money("Wir fliegen nach Europa, European Schekelchen? nein"), [true, false, false]);
        assert_eq!(money("viaje a Europa"), [false; 3]);
    }
}
