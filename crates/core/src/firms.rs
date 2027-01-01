//! Israeli companies whose names are also everyday words. They count as names only next to words that
//! make it clear: "בביט" after a payment, "לפרטנר" after moving from another phone company.
use regex::Regex;
use std::sync::LazyLock;

const CARD: &str = r"חברת|אשראי|נציגה? של|נציגי|שירות הלקוחות של|מוקד|אפליקציית|אפליקציה של|אתר של|לקוחות של|ויזה";
const LINE: &str = r"חברת|סים של|קו של|קו סלולרי של|חבילה של|חשבונית של|מנוי של|נציגה? של|נציגי|שירות הלקוחות של|מוקד|אפליקציית|אפליקציה של|נתב של|ראוטר של|ממיר של|אינטרנט של|טכנאי של|לקוחות של";
const LEAVE: &str = r"להתנתק|התנתקתי|התנתקנו|לעבור|עברתי|עברנו|עוברים|עובר|עוברת|מעבר";
const BANK: &str = r"חשבון|חשבונות|סניף|משכנתא|משכנתה|הלוואה|הלוואות|העברה|בנקאית?|כרטיס|נציגה?|אפליקציה|עו.ש";
const CLINIC: &str = r"תור|רופאה?|רופאים|מרפאה|מרפאת|אחות|בדיקה|בדיקות|בדיקת דם|מרשם|הפניה|טופס 17|מוקד|מבוטחת?|מבוטחים|ביטוח משלים";
const PAID: &str = r"שילמתי|שילמת|שילמנו|שילם|שילמה|שילמו|לשלם|תשלם|תשלמי|תשלמו|משלם|משלמת|תשלום|העברתי|העברת|להעביר|תעביר|תעבירי|אעביר|מעביר|מעבירה|שלחתי|לשלוח|תשלח|תשלחי|אשלח|קיבלתי|כסף|שקל|שקלים|ש.ח|₪";

/// The English name and where it is one. `a` holds attached letters, `n` the name itself.
static FIRMS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    let mut all: Vec<(&str, String)> = vec![
        ("Cal", format!(r"(?:{CARD}|ישראכרט או|מקס או|ישראכרט,|מקס,) (?P<a>)(?P<n>כאל)")),
        ("Cal", r"(?P<a>[מלב]|)(?P<n>כאל)(?: או | ו)(?:ישראכרט|מקס)".into()),
        ("Cal", r"(?:ישראכרט|מקס) (?P<a>ו)(?P<n>כאל)".into()),
        ("Cal", r"(?:התקשרו אליי|התקשרתי|חיוב|הודעה|כרטיס|כרטיס אשראי) (?P<a>[מלב])(?P<n>כאל)".into()),
        ("Max", format!(r"(?:{CARD}|ישראכרט או|כאל או|ישראכרט,|כאל,|כרטיס|כרטיס של) (?P<a>)(?P<n>מקס)")),
        ("Max", r"(?:ישראכרט|כאל) (?P<a>ו)(?P<n>מקס)".into()),
        ("Max", r"(?:התקשרו אליי|התקשרתי|חיוב|הודעה|כרטיס|כרטיס אשראי) (?P<a>[מלב])(?P<n>מקס)".into()),
        ("Bit", format!(r#"(?:{PAID})(?: (?:לי|לך|לו|לה|לנו|לכם|לו את זה|לך את זה|את זה|אותו|אליי|אליך|את הכסף|כסף|את הסכום|שקל|שקלים|ש"ח|[\d,.]+))* (?P<a>ב|מ|)(?:דרך |עם )?(?P<n>ביט)"#)),
        ("Bit", r"(?P<a>[במל]|)(?P<n>ביט)(?: או | ו)(?:ב|ל)?פייבוקס".into()),
        ("Bit", r"פייבוקס (?:או )?(?P<a>ב|וב|ו|)(?P<n>ביט)".into()),
        ("Bit", r"(?:אפליקציית|בקשת) (?P<a>)(?P<n>ביט)".into()),
        ("Discount Bank", format!(r"(?:{BANK}) (?:של )?(?P<a>[במל])(?P<n>דיסקונט)")),
        ("Leumi", format!(r"(?:{BANK}) (?:של )?(?P<a>[במל])(?P<n>לאומי)")),
        ("Mizrahi Tefahot", format!(r"(?:{BANK}) (?:של )?(?P<a>[במל])(?P<n>מזרחי)")),
        ("Bank Hapoalim", format!(r"(?:{BANK}) (?P<a>[במל])(?P<n>פועלים)")),
        ("El Al", r"(?:טיסה|טיסות|טיסת|טסים|טסנו|טסתי|טס|טסה|לטוס|חברת|נקודות|כרטיסים|כרטיס|הזמנה) (?:של |עם )?(?P<a>[במל]|)(?P<n>אל על)".into()),
        ("Egged", r"(?:אוטובוס|אוטובוסים|חברת|נהג|קו) (?:של )?(?P<a>)(?P<n>אגד)".into()),
    ];
    for (en, he) in [("Partner", "פרטנר"), ("HOT", "הוט"), ("yes", "יס"), ("Bezeq", "בזק"), ("Pelephone", "פלאפון")] {
        let others = r"סלקום|פרטנר|הוט|יס|בזק|פלאפון|גולן טלקום";
        all.push((en, format!(r"(?:{LINE}) (?P<a>)(?P<n>{he})")));
        all.push((en, format!(r"(?:{others}),? (?:או )?(?P<a>[ולמב]|)(?P<n>{he})")));
        all.push((en, format!(r"(?P<a>[ולמב]|)(?P<n>{he})(?:,| או) [ולמב]?(?:{others})")));
        // "לעבור לפלאפון" is also to go on by phone.
        if en != "Pelephone" {
            all.push((en, format!(r"(?:{LEAVE}) (?P<a>[מל])(?P<n>{he})")));
        }
    }
    for (en, he) in [("Maccabi", "מכבי"), ("Clalit", "כללית"), ("Meuhedet", "מאוחדת"), ("Leumit", "לאומית")] {
        all.push((en, format!(r"(?:{CLINIC}) (?:של )?(?P<a>[במל])(?P<n>{he})")));
    }
    all.into_iter().map(|(en, p)| (en, Regex::new(&format!("(?:^|[^א-ת])(?:[ושהמלבכ]{{0,2}}?)(?:{p})")).unwrap())).collect()
});

/// As `Names::listed`: byte range of the word, its attached letters, the English.
pub fn find(text: &str) -> Vec<(usize, usize, String, String)> {
    static MORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^(?:[א-ת]|["'״׳][א-ת]| (?:אחר|אחרת|חדש|חדשה|שני))"#).unwrap());
    let mut found: Vec<(usize, usize, String, String)> = vec![];
    for (en, r) in FIRMS.iter() {
        for c in r.captures_iter(text) {
            let (a, n) = (&c["a"], c.name("n").unwrap());
            // "דרך" and "עם" stand between the letter and the name, and then there is no letter.
            let start = if text[..n.start()].ends_with(a) { n.start() - a.len() } else { n.start() };
            let letter = text[..start].chars().last().is_some_and(|c| ('א'..='ת').contains(&c));
            // "מקס 200 שקל" is "at most".
            let most = *en == "Max" && text[n.end()..].trim_start().starts_with(|c: char| c.is_ascii_digit());
            if !letter && !most && !MORE.is_match(&text[n.end()..]) && !found.iter().any(|f| f.0 < n.end() && start < f.1) {
                found.push((start, n.end(), text[start..n.start()].into(), en.to_string()));
            }
        }
    }
    found.sort_by_key(|f| f.0);
    found
}

#[cfg(test)]
mod tests {
    use crate::lang::Lang;
    use crate::names::Names;
    fn he(t: &str) -> String {
        Names::default().before(t, Lang::He)
    }
    #[test]
    fn companies_in_a_clear_place() {
        for (a, b) in [
            ("קיבלתי הודעה מישראכרט", "קיבלתי הודעה מ-Isracard"), ("הכרטיס בישראכרט, לא בכאל", "הכרטיס ב-Isracard, לא בכאל"),
            ("זה כרטיס של חברת כאל", "זה כרטיס של חברת Cal"), ("ישראכרט וכאל", "Isracard ו-Cal"), ("התקשרתי לכאל", "התקשרתי ל-Cal"), ("התקשרתי למקס", "התקשרתי ל-Max"),
            ("יש לי כרטיס מקס", "יש לי כרטיס Max"), ("שילמתי לך בביט", "שילמתי לך ב-Bit"), ("תעביר לי 50 שקל בביט", "תעביר לי 50 שקל ב-Bit"),
            ("אפשר ביט או פייבוקס?", "אפשר Bit או Paybox?"), ("שילמתי בביט 150 שקל", "שילמתי ב-Bit 150 שקל"), ("שילמתי דרך ביט", "שילמתי דרך Bit"), ("עברתי לפרטנר", "עברתי ל-Partner"), ("עברנו מסלקום לפלאפון", "עברנו מ-Cellcom ל-Pelephone"),
            ("הטכנאי של הוט לא הגיע", "הטכנאי של HOT לא הגיע"), ("להתנתק מיס", "להתנתק מ-yes"), ("הנתב של בזק", "הנתב של Bezeq"),
            ("יש לי חשבון בדיסקונט", "יש לי חשבון ב-Discount Bank"), ("יש לי חשבון בבנק לאומי", "יש לי חשבון ב-Bank Leumi"), ("משכנתא מלאומי", "משכנתא מ-Leumi"), ("חשבון בפועלים", "חשבון ב-Bank Hapoalim"),
            ("קבעתי תור במכבי", "קבעתי תור ב-Maccabi"), ("רופאה של קופת חולים כללית", "רופאה של Clalit"), ("הפניה מכללית", "הפניה מ-Clalit"),
            ("טסנו עם אל על", "טסנו עם El Al"), ("טיסה באל על", "טיסה ב-El Al"), ("קניתי ברמי לוי ובשופרסל", "קניתי ב-Rami Levy וב-Shufersal"), ("בסופר פארם", "ב-Super-Pharm"), ("החבילה בדואר ישראל", "החבילה ב-Israel Post"),
        ] {
            assert_eq!(he(a), b);
        }
    }
    #[test]
    fn the_same_words_in_ordinary_sentences() {
        for t in [
            "הוא התייחס אליי כאל לקוח חדש", "התייחסו לכרטיס כאל מתנה", "מקס בא איתנו לסרט", "יש מקס שלוש דקות", "חיוב באשראי מקס 200 שקל", "הביט בי ושילם", "הביט של השיר מעולה", "שלח לי את הביטים", "שולחן ביטחון",
            "הוט דוג אחד בבקשה", "יס! הצלחנו", "הפרטנר שלי חתם", "חיפשתי פרטנר לטניס", "אני רוצה לעבור לפרטנר אחר", "חנות דיסקונט", "קניתי בדיסקונט", "ביטוח לאומי", "חשבון של ביטוח לאומי", "יום לאומי",
            "קרן קיימת לישראל לאומית", "מכבי ניצחה אתמול", "כרטיס למשחק של מכבי", "בדיקה כללית", "שאלה כללית על ההזמנה", "רשימה מאוחדת", "פועלים בניין", "חשבון של פועלים", "הפלאפון שלי נפל", "בוא נעבור לפלאפון", "שיעור בזק", "מבצע בזק",
            "הוא מביט אל על", "אגד שטרות", "תשלום אל עליזה", "הבנק הבינלאומי", "בנק מזון", "יד שנייה", "אושר עד הגג", "קונים ביטקוין", "ישראלי כרטיס",
        ] {
            assert_eq!(he(t), t);
        }
    }
}
