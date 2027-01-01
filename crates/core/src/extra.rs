//! A small model sometimes goes on writing after a short or half-typed text: a greeting became a whole letter that
//! asked for an invoice. This finds a translation that says more than its source, and such a one is never shown.
use crate::lang::{is_hebrew, Lang};
use crate::names::{self, Names};
use regex::Regex;
use std::sync::LazyLock;

/// Measured on 1,800 translations. From Hebrew to English good ones stay under 2.4 letters for each letter and ten more,
/// and made-up ones pass 2.6. Hebrew leaves out vowels, and the other languages are longer than English.
fn longest(source: &str, from: Lang, to: Lang) -> usize {
    let each = if from == Lang::He && to != Lang::En { 32 } else { 26 };
    source.trim().chars().count() * each / 10 + 10
}

const GREETINGS: &str = " רבה רב לך לכם לכן לכולם כולם היי הי היוש שלום אהלן הלו בוקר ערב לילה צהריים תודה טוב טובה hi hey hello dear good morning evening night thanks thank you \
hola buenos buenas días dias tardes noches gracias salut bonjour bonsoir merci hallo guten tag danke ciao buongiorno buonasera grazie olá ola oi bom boa dia obrigado obrigada \
привет здравствуйте спасибо مرحبا أهلا شكرا ";

/// Small talk that models like to add, and what in a source explains it.
static TALK: LazyLock<(Regex, Regex)> = LazyLock::new(|| {
    (
        Regex::new(r"(?i)how are you|how's it going|how have you been|what[’']?s up|i hope (you(’re|'re| are) (well|doing)|this (message|email|finds)|all is well|everything is (well|going))|here(’s|'s| is) the translation|please provide the|cómo est|qué tal *([?,.!]|$)|comment (ça va|vas|allez)|wie geht|come stai|come sta\b|come va|tudo bem|como (está|vai)|как дела|как ты|كيف حالك|מה שלומ|מה נשמע|מה קורה|מה המצב").unwrap(),
        Regex::new(r"(?i)מה|איך|שלומ|נשמע|קורה|מצב|עניינים|הולך|חדש|מקווה|בתקווה|יאללה|\bhow\b|what|\bsup\b|בסדר|סבבה|טוב|\bok\b|okay|fine|good|alright|hope|going|doing|you ok|things|cómo|como|qué|que tal|espero|ça va|comment|espère|wie|geht|hoffe|come|spero|tudo|как|надеюсь|كيف|أخبار|شلون|أتمنى|آمل").unwrap(),
    )
});
static ASKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(please|could you|can you|i need|i want|i would|i am writing|i'm writing|invoice)\b").unwrap());
/// What a number in digits may come from.
static NUMBERS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\d|חצי|חצות|רבע|אחד|אחת|שני|שתי|שלוש|שליש|ארבע|רביע|חמש|חמיש|שש|שיש|שבע|שביע|שמונ|שמינ|תשע|תשיע|עשר|עשור|מאה|מאתיי|מאות|אלף|אלפ|מיליון|מליון|תריסר|יים|יומיים|אפס|צהר|ראשונ|כפול|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twel|teen|twenty|thirt|fort|fif|hundred|thousand|million|half|quarter|noon|midnight|dozen|couple|first|second|third|double|zero|once").unwrap()
});

/// Whole Hebrew words of two letters.
const PAIRS: &str = " מה מי לא כן אז גם רק זה זו די נו הי יש פה שם בא או אם על עד את לך לי לו לה בי בו בה כי אל הם הן אח אב חג ים בן בת יד גר רע רץ קר חם דם כל סוף ";
/// Who can follow a greeting without being a name.
const ANYONE: &str = " i mom mum mommy dad daddy grandma grandpa granny sir madam ma'am world team everyone everybody all folks guys girls ladies friend friends mr mrs ms dr doctor professor prof rabbi \
honey sweetie dear darling love bro brother sister sis boss teacher coach again there god bless ";

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric() && !"'’׳\"״".contains(c)).filter(|w| w.chars().any(char::is_alphanumeric)).collect()
}
fn greeting(word: &str) -> bool {
    GREETINGS.contains(&format!(" {} ", word.to_lowercase()))
}

/// Whether the translation, or as much of it as there is, holds something that the source does not explain.
pub fn added(source: &str, output: &str, from: Lang, to: Lang, names: &Names) -> bool {
    let output = output.trim();
    let lines = |t: &str| t.lines().filter(|l| !l.trim().is_empty()).count();
    if output.chars().count() > longest(source, from, to) || lines(output) > lines(source).max(1) {
        return true;
    }
    if TALK.0.is_match(output) && !TALK.1.is_match(source) {
        return true;
    }
    if matches!(from, Lang::He | Lang::En) && output.contains(|c: char| c.is_ascii_digit()) && !source.contains(|c: char| c.is_numeric()) && !NUMBERS.is_match(source) && names.hidden(source, output).contains(|c: char| c.is_ascii_digit()) {
        return true;
    }
    let all = words(source);
    // One letter, or two that are no word, can become anything.
    let letters = |w: &str| w.chars().count();
    if from == Lang::He && all.len() <= 2 && all.last().is_some_and(|w| is_hebrew(w) == Some(true) && (letters(w) == 1 || all.len() == 1 && letters(w) == 2 && !PAIRS.contains(&format!(" {w} ")))) {
        return true;
    }
    if !all.first().is_some_and(|w| greeting(w)) || all.len() > 4 {
        return false;
    }
    let rest: Vec<&str> = all.into_iter().filter(|w| !greeting(w)).collect();
    if rest.len() < 2 && ASKS.is_match(output) && !ASKS.is_match(source) {
        return true;
    }
    // After a greeting comes a name, and half a name must not be completed into a whole one.
    if rest.len() != 1 || rest[0].contains(['\'', '’', '׳', '"', '״']) {
        return false;
    }
    let output = names.hidden(source, output);
    words(&output).into_iter().skip(1).filter(|w| !greeting(w)).any(|w| match (from, to) {
        (Lang::He, _) if to.latin() => w.starts_with(char::is_uppercase) && !ANYONE.contains(&format!(" {} ", w.to_lowercase())) && names::another(rest[0], w),
        (_, Lang::He) => is_hebrew(w) == Some(true) && names::longer(w, rest[0]),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn he(source: &str, output: &str) -> bool {
        added(source, output, Lang::He, Lang::En, &Names::default())
    }
    /// Real outputs of the model.
    #[test]
    fn made_up_text_is_found() {
        for (s, o) in [
            ("היי שלו", "Hi Shlomo,\n\nCould you please send me the invoice for the services provided? I need it for our records."),
            ("היי שלו", "Hi Shlomo, could you send the invoice?"),
            ("בוקר טוב ענ", "Good morning, Oren."), ("היי א", "Hey, Adi"), ("תו", "Okay"), ("היי שלו", "Hi Shlomo"), ("היי שלו", "Hello, Sarah"), ("היי מיכ", "Hi, Michael"), ("היי דנה", "Hi Dana, I need"),
            ("היי שלום", "Hello, how are you?"), ("רגע", "Hey, like, what's up?"), ("אפ", "I need help with something."),
            ("היי א", "Hi,\n\nI"), ("ו", "Okay, here is the translation:\n\n\"And\""), ("אני אגיע לפגישה ב", "I will arrive at the meeting at 10:00 AM."),
            ("שיהיה בהצלחה מחר", "Good luck tomorrow, btw, did you get the thing from Avi? And did you manage to get the tickets for the concert?"),
        ] {
            assert!(he(s, o), "{s} => {o}");
        }
        assert!(added("Hi Dana, did y", "Hola Dana, ¿cómo estás?", Lang::En, Lang::Es, &Names::default()));
        assert!(added("Hi Mich", "שלום, מיכאל", Lang::En, Lang::He, &Names::default()));
    }
    #[test]
    fn ordinary_translations_pass() {
        for (s, o) in [
            ("היי שלו", "Hi Shlo"), ("היי שלו", "Hi Shalev"), ("היי דנה", "Hi Dana"), ("היי רחל", "Hi Rachel"), ("שלום יצחק", "Hello Yitzhak"), ("היי יונתן", "Hi Jonathan"),
            ("היי אבא", "Hi Dad"), ("שלום עולם", "Hello World"), ("היי חן", "Hi Hen"), ("היי ג'ון", "Hi John"), ("שיהיה בהצלחה מחר", "I hope you have success tomorrow."), ("כן", "Yes"), ("תודה", "Thank you."), ("מה", "What's up"),
            ("היי מה נשמע", "Hi, how are you?"), ("נדבר מחרתיים בבוקר", "We will talk the day after tomorrow in the morning."), ("מבחינתי אפשר להתקדם", "From my point of view, it is possible to move forward."),
            ("אגיע עוד רבע שעה", "I'll be there in about 15 minutes"), ("מתי אתה מפרסם את זה", "When are you publishing this?"), ("אשמח לקבל את הקובץ", "Could you please send me the file?"),
            ("שורה\n\nעוד שורה", "A line\n\nAnother line"),
        ] {
            assert!(!he(s, o), "{s} => {o}");
        }
        assert!(!added("Hi Michael", "היי מייקל", Lang::En, Lang::He, &Names::default()));
        assert!(!added("I'm starving, let's grab something to eat on the way.", "Tengo mucha hambre, ¿qué tal si buscamos algo para comer en el camino?", Lang::En, Lang::Es, &Names::default()));
        assert!(!added("מתי נוח לך שאתקשר?", "¿Qué horario te resulta más conveniente para que te llame?", Lang::He, Lang::Es, &Names::default()));
        assert!(!added("תודה רבה", "Muchas gracias", Lang::He, Lang::Es, &Names::default()));
        assert!(!added("Hi Dana", "Hola Dana", Lang::En, Lang::Es, &Names::default()));
    }
}
