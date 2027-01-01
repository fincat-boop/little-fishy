//! Hebrew words that the large model takes for another word spelled the same way, or drops. The right
//! sense is written beside the word, as with weekdays: "המתנה (gift)", which could also be "waiting".
use crate::lang::Lang;
use regex::Regex;
use std::sync::LazyLock;

fn word(l: Lang, all: [&'static str; 8]) -> &'static str {
    let i = [Lang::En, Lang::Es, Lang::Ar, Lang::Ru, Lang::De, Lang::It, Lang::Pt, Lang::Fr].iter().position(|x| *x == l);
    all[i.unwrap_or(0)]
}

pub fn spell(text: &str, to: Lang) -> String {
    // Waiting on the line, in the queue or for something is the other word.
    static GIFT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[^א-ת])((?:[ושבלכ]|מה|וה|שה)?מתנה|ה?מתנות|המתנה)( (?:ה?(?:ראשונה|שנייה|שניה|שלישית|רביעית|אחרונה|יפה|מושלמת)|של[א-ת]+|תישלח|נשלחה|תגיע|הגיעה|יצאה|תצא|ליום|לחג|לך|לו|לה|מ[א-ת]+|ש(?:בחר|קיבל|קבל|של?ח|הזמנ|נתת|נתנ|קנ|הבא|הי[אה] נשלח)[א-ת]*)|[,.!?]|$)").unwrap());
    static CHARGER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[^א-ת])([והבלמש]{0,2}מטען)( (?:שלי|שלך|שלו|שלה|שלנו|של ה?(?:טלפון|מחשב|נייד|אייפון|לפטופ|פלאפון)|לטלפון|לאייפון|למחשב|לנייד|אצל[א-ת]+)|[,.!?]|$)").unwrap());
    // "At the end" of nothing in particular is "after all".
    static LAST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[^א-ת])בסוף( (?:לא|כן|אני|אתה|את|אתם|הוא|היא|אנחנו|הם|זה|[א-ת]+(?:תי|תם|תן|נו)(?:[^א-ת]|$))|[,.!?]|$)").unwrap());
    static HOUR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"((?:איחר|מאחר)[א-ת]*) (?:ב?שעה)([,.!?]| [^\d]|$)").unwrap());
    if text.contains("זמן ההמתנה") || text.contains("זמן המתנה") {
        return text.into();
    }
    let gift = word(to, ["gift", "regalo", "هدية", "подарок", "Geschenk", "regalo", "presente", "cadeau"]);
    let charger = word(to, ["charger", "cargador", "شاحن", "зарядка", "Ladegerät", "caricatore", "carregador", "chargeur"]);
    let t = GIFT.replace_all(text, format!("$1$2 ({gift})$3"));
    let t = CHARGER.replace_all(&t, format!("$1$2 ({charger})$3"));
    let t = LAST.replace_all(&t, "${1}בסופו של דבר$2");
    let t = HOUR.replace_all(&t, "$1 בשעה שלמה$2");
    static PLAIN: LazyLock<[(Regex, &str); 4]> = LazyLock::new(|| {
        [
            // Who owes whom came out the other way round.
            (r"(^|[^א-ת])נשארת חייב ל", "${1}אתה עדיין חייב ל"),
            (r"(^|[^א-ת])נשארת חייבת ל", "${1}את עדיין חייבת ל"),
            // Dear, but in money.
            (r"(^|[^א-ת])יקר(ה|ים|ות|) (לי|לנו) מדי", "${1}יקר$2 מדי בשביל$3"),
            (r"(^|[^א-ת])מורח(ת|ים|) אות", "${1}מעכב$2 אות"),
        ]
        .map(|(a, b)| (Regex::new(a).unwrap(), b))
    });
    let t = PLAIN.iter().fold(t.into_owned(), |t, (r, new)| r.replace_all(&t, *new).replace("בשביללנו", "בשבילנו").replace("בשביללי", "בשבילי"));
    // Without the "you" it is read as a request: "please accept".
    static YOU: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[,.!?] )תקבל(י|ו|) ").unwrap());
    YOU.replace_all(&t, |c: &regex::Captures| format!("{}{} תקבל{} ", &c[1], match &c[2] { "י" => "את", "ו" => "אתם", _ => "אתה" }, &c[2])).into_owned()
}

/// "Happy for you" came out as "happy in your name".
pub fn tidy(output: &str) -> String {
    static GLAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"((?:^|[^א-ת])(?:שמח|שמחה|שמחים|מאושר|מאושרת)(?: מאוד| כל כך)?) בשמ(ך|כם|כן|ו|ה)($|[^א-ת])").unwrap());
    GLAD.replace_all(output, "$1 בשביל$2$3").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_right_sense_beside_the_word() {
        for (a, b) in [
            ("המתנה השנייה שלך על השולחן", "המתנה (gift) השנייה שלך על השולחן"), ("קניתי לה מתנה", "קניתי לה מתנה (gift)"), ("זאת המתנה שלך", "זאת המתנה (gift) שלך"),
            ("תביא את המטען שלי", "תביא את המטען (charger) שלי"), ("בסוף הלכתם?", "בסופו של דבר הלכתם?"), ("אני לא בא בסוף, סליחה", "אני לא בא בסופו של דבר, סליחה"), ("המתנה שבחרת מקסימה", "המתנה (gift) שבחרת מקסימה"), ("ביטלתי, תקבלי אישור", "ביטלתי, את תקבלי אישור"), ("נשארת חייב לי 50 שקל", "אתה עדיין חייב לי 50 שקל"), ("זה יקר לנו מדי", "זה יקר מדי בשבילנו"), ("היא מורחת אותי", "היא מעכבת אותי"), ("הוא איחר בשעה, נמאס", "הוא איחר בשעה שלמה, נמאס"),
        ] {
            assert_eq!(spell(a, Lang::En), b);
        }
        assert_eq!(spell("המטען אצלך?", Lang::De), "המטען (Ladegerät) אצלך?");
        assert_eq!(tidy("אני כל כך שמחה בשמך!"), "אני כל כך שמחה בשבילך!");
        assert_eq!(tidy("הוא שמח בשמחה"), "הוא שמח בשמחה");
        for t in ["אם תקבלי את זה", "זמן ההמתנה שלך ארוך", "המתנה על הקו", "המתנה לתשובה", "נפגש בסוף השבוע", "בסוף הסרט בכיתי", "הוא איחר בשעה 10", "מטען חורג", "המשאית עם המטען הכבד", "הוא התנה את זה"] {
            assert_eq!(spell(t, Lang::En), t);
        }
    }
}
