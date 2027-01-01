//! Names of products and people. A name on the list goes to the engine already written in English,
//! because an engine that does not know a name replaces it with one it does know.
use crate::firms;
use crate::lang::Lang;
use crate::speech;
use crate::text::len16;
use regex::Regex;
use std::sync::LazyLock;

/// How it appears in English, then the ways people write it in Hebrew.
const BUILT_IN: &[(&str, &[&str])] = &[
    ("monday", &["מנדיי", "מאנדיי", "מונדיי", "מאנדי"]),
    ("Slack", &["סלאק"]), ("GitHub", &["גיטהאב", "גיט האב", "גיטאהב"]), ("GitLab", &["גיטלאב"]), ("Git", &["גיט"]),
    ("Notion", &["נוטיון", "נושן"]), ("Jira", &["ג'ירה", "גירה"]), ("Figma", &["פיגמה"]), ("Zoom", &["זום"]), ("Teams", &["טימס"]),
    ("Google Drive", &["גוגל דרייב"]), ("Drive", &["דרייב"]), ("Google", &["גוגל"]), ("Gmail", &["ג'ימייל", "גימייל", "ג'מייל"]),
    ("Outlook", &["אאוטלוק", "אווטלוק"]), ("WhatsApp", &["וואטסאפ", "ווטסאפ", "ווצאפ", "וואצאפ", "ווטצאפ", "וואטסאפפ"]),
    ("Telegram", &["טלגרם"]), ("Facebook", &["פייסבוק"]), ("Instagram", &["אינסטגרם", "אינסטגראם"]), ("TikTok", &["טיקטוק", "טיק טוק"]),
    ("LinkedIn", &["לינקדאין", "לינקדין"]), ("YouTube", &["יוטיוב"]), ("Supabase", &["סופאבייס", "סופבייס", "סופרבייס"]), ("Railway", &["ריילווי", "ריילוויי"]),
    ("Vercel", &["ורסל", "וורסל"]), ("Claude", &["קלוד"]), ("ChatGPT", &["צ'אט ג'יפיטי", "צאט ג'יפיטי", "צאט גיפיטי", "צ'אט גי'פיטי", "ג'יפיטי"]),
    ("Gemini", &["ג'מיני"]), ("Excel", &["אקסל"]), ("PowerPoint", &["פאוורפוינט", "פאוור פוינט"]), ("Canva", &["קנבה", "קאנבה"]), ("PayPal", &["פייפאל", "פייפל"]),
    ("Paybox", &["פייבוקס"]), ("Trello", &["טרלו"]), ("Asana", &["אסאנה"]), ("ClickUp", &["קליקאפ"]), ("Airtable", &["איירטייבל", "אייר טייבל"]), ("Dropbox", &["דרופבוקס"]),
    ("Zapier", &["זאפייר"]), ("WordPress", &["וורדפרס", "וורדפראס"]), ("Elementor", &["אלמנטור"]), ("Shopify", &["שופיפיי", "שופיפי"]), ("Wix", &["וויקס"]),
    ("Stripe", &["סטרייפ"]), ("HubSpot", &["האבספוט"]), ("Salesforce", &["סיילספורס"]), ("Klaviyo", &["קלאביו"]), ("AppsFlyer", &["אפספלייר", "אפסיילור"]),
    ("Datadog", &["דטאדוג"]), ("Lovable", &["לובאבל"]), ("Cloudflare", &["קלאודפלייר"]), ("Priority", &["פריוריטי"]), ("Hashavshevet", &["חשבשבת"]),
    ("Comax", &["קומקס"]), ("Temu", &["טמו"]), ("eBay", &["איביי"]), ("Amazon", &["אמזון"]), ("Wolt", &["וולט"]), ("Taboola", &["טאבולה"]), ("Outbrain", &["אאוטבריין"]),
    // Israeli companies. Those that are also everyday words are in `firms.rs`.
    ("Isracard", &["ישראכרט", "ישרכרט", "ישראקרט"]), ("Bank Hapoalim", &["בנק הפועלים", "בנק פועלים"]), ("Bank Leumi", &["בנק לאומי"]), ("Discount Bank", &["בנק דיסקונט"]),
    ("Mizrahi Tefahot", &["מזרחי טפחות", "בנק מזרחי טפחות", "בנק מזרחי"]), ("Bank Yahav", &["בנק יהב"]), ("Cellcom", &["סלקום"]), ("Golan Telecom", &["גולן טלקום"]), ("HOT Mobile", &["הוט מובייל"]),
    ("Shufersal", &["שופרסל"]), ("Rami Levy", &["רמי לוי"]), ("Super-Pharm", &["סופר פארם", "סופרפארם", "סופר-פארם"]), ("Yochananof", &["יוחננוף"]), ("Tiv Taam", &["טיב טעם"]),
    ("Clalit", &["קופת חולים כללית"]), ("Maccabi Healthcare", &["קופת חולים מכבי"]), ("Meuhedet", &["קופת חולים מאוחדת"]), ("Leumit", &["קופת חולים לאומית"]),
    ("El Al", &["אלעל"]), ("Israir", &["ישראייר"]), ("Arkia", &["ארקיע"]), ("Isrotel", &["ישרוטל"]), ("IKEA", &["איקאה"]), ("Yad2", &["יד2"]), ("Israel Post", &["דואר ישראל"]), ("Cibus", &["סיבוס"]), ("Waze", &["ווייז"]),
    ("Moovit", &["מוביט"]), ("Yango", &["יאנגו"]), ("KSP", &["קיי אס פי"]), ("Cofix", &["קופיקס"]), ("Max Stock", &["מקס סטוק"]), ("Steimatzky", &["סטימצקי"]),
    ("Harel Insurance", &["הראל ביטוח"]), ("Migdal Insurance", &["מגדל ביטוח"]), ("Menora Mivtachim", &["מנורה מבטחים"]),
];

/// Sayings that are translated word by word, in plainer Hebrew.
static SAYINGS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    [
        (r"חבל על הזמן (איזה|איזו|כמה)", "לא ייאמן $1"),
        (r"(יורד|יורדת) (לי|לו|לה|לנו) לחיים", "ממש מציק $2"),
        (r"נעשה מזה סיפור", "נעשה מזה עניין גדול"),
        (r"זה נפל (לנו |אצלנו )?בין הכיסאות", "פספסנו את זה בטעות"),
        (r"(עשה|עושה) לי חור בראש", "משגע אותי"),
        (r"מושך אותנו כבר", "מעכב אותנו כבר"),
        (r"(^|[.!?,] ?)סורי($|[ ,.!])", "${1}סליחה$2"),
        (r"(שכחתי|איחרתי|פספסתי)( לגמרי)? סורי", "$1$2, סליחה"),
        (r"(^|[ +])מעמ($|[ ,.!?])", "${1}מע\"מ$2"),
    ]
    .into_iter()
    .map(|(a, b)| (Regex::new(a).unwrap(), b))
    .collect()
});

fn hebrew(c: char) -> bool {
    ('א'..='ת').contains(&c)
}
/// Letters that attach to the next word: and, that, the, from, to, in, as.
fn prefix(c: char) -> bool {
    "ושהמלבכ".contains(c)
}
fn weekday(name: &str) -> bool {
    ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"].contains(&name.to_lowercase().as_str())
}

/// Finds `word` with no letter or digit touching it. Byte positions.
fn whole(text: &str, word: &str, any_case: bool) -> Vec<(usize, usize)> {
    let pattern = format!("{}{}", if any_case { "(?i)" } else { "" }, regex::escape(word));
    let Ok(r) = Regex::new(&pattern) else { return vec![] };
    let touches = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    r.find_iter(text).filter(|m| !touches(text[..m.start()].chars().last()) && !touches(text[m.end()..].chars().next())).map(|m| (m.start(), m.end())).collect()
}
fn put(text: &str, at: &[(usize, usize)], new: &str) -> String {
    let (mut out, mut from) = (String::new(), 0);
    for (a, b) in at {
        out.push_str(&text[from..*a]);
        out.push_str(new);
        from = *b;
    }
    out + &text[from..]
}

/// Everyday borrowed words that dictionaries lack.
fn borrowed(word: &str) -> bool {
    let w = word.replace(['׳', '’'], "'");
    ["צ'אט", "קומיט", "דיפלוי", "פיצ'ר", "פיצ'רים", "פידבק", "פרומפט", "סטארטאפ", "לוגין", "דשבורד", "ווידג'ט"].iter().any(|b| w.strip_suffix(b).is_some_and(|p| p.chars().all(prefix)))
}

/// A word to look at again.
#[derive(Clone, Debug, PartialEq)]
pub struct Unsure {
    /// As it was written, without attached letters where that is clear.
    pub word: String,
    pub became: String,
    /// Where it is in the translation, in UTF-16 units.
    pub at: Option<(usize, usize)>,
}

#[derive(Clone, Debug, Default)]
pub struct Names {
    /// The person's own, as (Hebrew, English). They come before the built-in ones.
    own: Vec<(String, String)>,
    /// Names of people who write in English, with no Hebrew in them: as written, and as translated.
    plain: Vec<(String, String)>,
}

/// A name from the settings, in the order in which names are kept: Hebrew first, where there is Hebrew. Otherwise
/// the text that says what is wrong.
pub fn saved(mine: Lang, own: &str, translated: &str) -> Result<(String, String), &'static str> {
    let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (own, translated) = (clean(own), clean(translated));
    let he = |s: &str| s.chars().any(hebrew);
    if he(&own) != (mine == Lang::He) || !own.chars().any(char::is_alphabetic) || !(2..=40).contains(&own.chars().count()) {
        return Err("names.bad.from");
    }
    if !translated.chars().any(char::is_alphanumeric) || mine == Lang::He && he(&translated) || translated.chars().count() > 40 {
        return Err("names.bad.to");
    }
    Ok(if he(&translated) { (translated, own) } else { (own, translated) })
}

impl Names {
    pub fn new(own: &[(String, String)]) -> Self {
        let (own, plain) = own.iter().cloned().partition(|n| n.0.chars().any(hebrew));
        Names { own, plain }
    }

    /// The names that suit a language. One saved in Latin letters goes everywhere, as brands do. One in
    /// other letters is for the languages that use them.
    pub fn fitting(&self, l: Lang) -> Names {
        let fits = |en: &str| {
            let other = |a: char, b: char| en.chars().any(|c| (a..=b).contains(&c));
            (!other('\u{400}', '\u{52f}') || l == Lang::Ru) && (!other('\u{620}', '\u{6ff}') || l == Lang::Ar)
        };
        let fitting = |all: &[(String, String)]| all.iter().filter(|n| fits(&n.1)).cloned().collect();
        Names { own: fitting(&self.own), plain: fitting(&self.plain) }
    }

    fn spellings(&self) -> impl Iterator<Item = (&str, &str)> {
        let own = self.own.iter().map(|(h, e)| (h.as_str(), e.as_str()));
        own.chain(BUILT_IN.iter().flat_map(|(e, all)| all.iter().map(move |h| (*h, *e))))
    }

    /// Every listed name in a Hebrew text: byte range of the word, its attached letters, the English.
    fn listed(&self, text: &str) -> Vec<(usize, usize, String, String)> {
        let chars: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, if c == '׳' || c == '’' { '\'' } else { c })).collect();
        let end = |i: usize| chars.get(i).map_or(text.len(), |c| c.0);
        let list: Vec<(Vec<char>, &str)> = self.spellings().map(|(h, e)| (h.replace(['׳', '’'], "'").chars().collect(), e)).collect();
        let (mut found, mut i) = (vec![], 0);
        while i < chars.len() {
            if !hebrew(chars[i].1) || (i > 0 && (hebrew(chars[i - 1].1) || chars[i - 1].1 == '\'')) {
                i += 1;
                continue;
            }
            let mut best: Option<(usize, usize, &str)> = None;
            for skip in 0..=3 {
                if skip > 0 && !chars.get(i + skip - 1).is_some_and(|c| prefix(c.1)) {
                    break;
                }
                for (name, en) in &list {
                    let stop = i + skip + name.len();
                    let same = chars.len() >= stop && !name.is_empty() && name.iter().zip(&chars[i + skip..]).all(|(a, b)| *a == b.1);
                    let ends = !chars.get(stop).is_some_and(|c| hebrew(c.1)) && !(chars.get(stop).is_some_and(|c| "\"'״".contains(c.1)) && chars.get(stop + 1).is_some_and(|c| hebrew(c.1)));
                    if same && ends && best.is_none_or(|b| stop > b.1) {
                        best = Some((skip, stop, *en));
                    }
                }
            }
            match best {
                Some((skip, stop, en)) => {
                    found.push((chars[i].0, end(stop), chars[i..i + skip].iter().map(|c| c.1).collect(), en.to_string()));
                    i = stop;
                }
                None => i += 1,
            }
        }
        for f in firms::find(text) {
            if !found.iter().any(|g| g.0 < f.1 && f.0 < g.1) {
                found.push(f);
            }
        }
        found.sort_by_key(|f| f.0);
        found
    }

    /// Makes a text easier for the engine. Only Hebrew needs it.
    pub fn before(&self, text: &str, from: Lang) -> String {
        if from != Lang::He {
            return text.into();
        }
        let text = SAYINGS.iter().fold(text.to_string(), |t, (r, new)| r.replace_all(&t, *new).into_owned());
        let (mut out, mut at) = (String::new(), 0);
        for (a, b, attached, en) in self.listed(&text) {
            out.push_str(&text[at..a]);
            if !attached.is_empty() {
                out.push_str(&attached);
                out.push('-');
            }
            out.push_str(&en);
            // Otherwise it is read as the day.
            if weekday(&en) {
                out.push_str(".com");
            }
            at = b;
        }
        out + &text[at..]
    }

    /// Listed names in an English text, where they surely are names.
    fn listed_english(&self, text: &str) -> Vec<(&str, &str)> {
        let mut seen: Vec<(&str, &str)> = vec![];
        for (he, en) in self.spellings() {
            let inner = en.chars().skip(1).any(char::is_uppercase);
            // "Drive safe!" is not about a product.
            let middle = |a: usize| !text[..a].trim_end().is_empty() && !text[..a].trim_end().ends_with(['.', '!', '?', '\n']);
            if !en.is_empty() && !weekday(en) && !seen.iter().any(|s| s.1 == en) && speech::pieces(en).is_empty() && whole(text, en, false).iter().any(|m| inner || middle(m.0)) {
                seen.push((he, en));
            }
        }
        // "Drive" is part of "Google Drive".
        let all = seen.clone();
        seen.retain(|s| !all.iter().any(|o| o.1.len() > s.1.len() && o.1.contains(s.1)));
        seen
    }

    pub fn after(&self, source: &str, output: &str, from: Lang) -> String {
        let mut out = output.to_string();
        if from == Lang::He {
            for (.., en) in self.listed(source) {
                if weekday(&en) {
                    out = put(&out, &whole(&out, &format!("{en}.com"), true), &en);
                    if source.contains("שני") {
                        continue;
                    }
                }
                out = put(&out, &whole(&out, &en, true), &en);
            }
            return out;
        }
        for (he, en) in self.listed_english(source) {
            let Ok(r) = Regex::new(&format!(r"(^|[^א-תA-Za-z])([ושהמלבכ]{{1,3}})\s?[-־]\s?{}", regex::escape(en))) else { continue };
            out = r.replace_all(&out, format!("${{1}}${{2}}{he}")).into_owned();
            out = put(&out, &whole(&out, en, false), he);
        }
        out
    }

    /// From English to a language other than Hebrew: the person's own names as they chose to translate them.
    pub fn chosen(&self, source: &str, output: &str) -> String {
        let mut out = output.to_string();
        for (a, b) in self.plain.iter().filter(|(a, b)| a != b && !whole(source, a, false).is_empty() && whole(output, b, false).is_empty()) {
            out = put(&out, &whole(&out, a, false), b);
        }
        out
    }
    /// One of them that is missing.
    pub fn missing(&self, source: &str, output: &str) -> bool {
        self.plain.iter().any(|(a, b)| !whole(source, a, false).is_empty() && whole(output, b, false).is_empty())
    }

    /// A listed name that is not in the translation.
    pub fn lost(&self, source: &str, output: &str, from: Lang) -> bool {
        if from == Lang::He {
            return self.listed(source).iter().any(|(.., en)| whole(output, en, false).is_empty());
        }
        let there: Vec<String> = self.listed(output).into_iter().map(|f| f.3).collect();
        self.listed_english(source).iter().any(|(_, en)| !there.iter().any(|t| t.contains(en)) && !output.contains(en))
    }

    /// The translation without its listed names, so that "monday" is not taken for a day.
    pub fn hidden(&self, source: &str, output: &str) -> String {
        self.listed(source).iter().fold(output.to_string(), |o, (.., en)| put(&o, &whole(&o, en, false), ""))
    }

    /// Words of the source that may be names. The caller asks a dictionary which of them it knows.
    pub fn candidates(&self, source: &str, from: Lang) -> Vec<String> {
        let text = speech::words_only(&self.before(source, from));
        let words: Vec<String> = if from == Lang::He {
            text.split(|c: char| !hebrew(c) && !"'׳\"״".contains(c)).map(|w| w.trim_matches(|c| !hebrew(c)).to_string()).filter(|w| w.chars().count() > 2 && !w.contains(['"', '״']) && !borrowed(w)).collect()
        } else {
            capitals(&text).into_iter().map(|(a, b)| text[a..b].to_string()).filter(|w| !self.spellings().any(|s| s.1.split(' ').any(|p| p == w))).collect()
        };
        words
    }

    /// Capitalised words of an English source that are not days, months or languages.
    pub fn in_english(source: &str) -> Vec<String> {
        let text = speech::words_only(source);
        Names::capitals(&text).into_iter().filter(|w| !speech::chat(w) && !USUAL.contains(&format!(" {} ", w.to_lowercase()))).collect()
    }

    /// Capitalised words of an English translation. The caller asks a dictionary about these too.
    pub fn capitals(output: &str) -> Vec<String> {
        capitals(output).into_iter().map(|(a, b)| output[a..b].to_string()).collect()
    }

    /// `unknown` holds the candidates that the dictionary does not know, `odd` the capitalised words of
    /// the translation that the English one does not. An odd word must sound just like the source:
    /// "IsraCredit" for ישראכרט is close, but made up. The Hebrew dictionary did know ישראכרט.
    pub fn unsure(&self, source: &str, output: &str, from: Lang, unknown: &[String], odd: &[String]) -> Option<Unsure> {
        let place = |a: usize, b: usize| Some((len16(&output[..a]), len16(&output[a..b])));
        let words: Vec<(usize, usize)> = WORD.find_iter(output).map(|m| (m.start(), m.end())).collect();
        if let Some(word) = unknown.first() {
            let mut best = (0.45, None);
            for &(a, b) in &words {
                let w = &output[a..b];
                let listed = self.spellings().any(|s| s.1.eq_ignore_ascii_case(w));
                let (alike, _) = alike(if from == Lang::He { word } else { w }, if from == Lang::He { w } else { word });
                let alike = alike + if w.starts_with(char::is_uppercase) { 0.1 } else { 0.0 };
                if alike > best.0 && !listed {
                    best = (alike, Some((a, b)));
                }
            }
            let became = best.1.map(|(a, b)| output[a..b].to_string()).unwrap_or_default();
            let skip = if from != Lang::He {
                0
            } else if became.is_empty() {
                (word.chars().count() > 4 && word.starts_with(prefix)) as usize
            } else {
                alike(word, &became).1
            };
            return Some(Unsure { word: word.chars().skip(skip).collect(), became, at: best.1.and_then(|(a, b)| place(a, b)) });
        }
        if from != Lang::He {
            return None;
        }
        // A name in the translation that no word of the source sounds like.
        let latin = source.to_lowercase();
        let own: Vec<String> = self.listed(source).into_iter().map(|f| f.3).collect();
        let heard: Vec<&str> = source.split(|c: char| !hebrew(c) && !"'׳".contains(c)).filter(|w| !w.is_empty()).collect();
        capitals(output).into_iter().find_map(|(a, b)| {
            let w = &output[a..b];
            let fine = speech::chat(w) || USUAL.contains(&format!(" {} ", w.to_lowercase())) || latin.contains(&w.to_lowercase()) || own.iter().any(|n| n.contains(w));
            let enough = if odd.iter().any(|o| o == w) { 0.85 } else { 0.6 };
            // ח is written h as often as ch, and h has no sign of its own.
            if fine || heard.iter().any(|h| alike(h, w).0 >= enough || alike(&h.replace('ח', "ה"), w).0 >= enough) {
                return None;
            }
            Some(Unsure { word: String::new(), became: w.into(), at: place(a, b) })
        })
    }
}

static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}][\p{L}\p{N}'’׳]*").unwrap());
/// Capitals that do not come from a name in the source.
const USUAL: &str = " i i'm i'll i've i'd god sunday monday tuesday wednesday thursday friday saturday january february march april may june july \
august september october november december english hebrew arabic russian french spanish german american israeli israel jewish passover hanukkah purim \
sukkot christmas easter egypt france spain germany italy greece england europe america york states united usa uk mr mrs ms dr internet web shabbat vat ok jerusalem ";

/// Words with a capital in the middle of a sentence, except words that are all capitals.
fn capitals(text: &str) -> Vec<(usize, usize)> {
    WORD.find_iter(text)
        .filter(|m| {
            let before = text[..m.start()].trim_end_matches([' ', '"', '“', '\'', '(']);
            let w = m.as_str();
            !before.is_empty() && !before.ends_with(['.', '!', '?', '…', '\n', ':']) && w.starts_with(char::is_uppercase) && w.chars().skip(1).any(char::is_lowercase)
        })
        .map(|m| (m.start(), m.end()))
        .collect()
}

/// The consonants of a word, one sign for each group of letters that can stand for each other.
fn sounds(word: &str, soft_j: bool) -> String {
    let w = word.to_lowercase().replace("'s", "").replace("וו", "ב").replace("ck", "k").replace("ph", "f").replace("sh", "s").replace("th", "t").replace("tz", "s").replace("ts", "s").replace('x', "ks");
    let mut out = String::new();
    for c in w.chars() {
        let s = match c {
            'b' | 'v' | 'f' | 'p' | 'w' | 'ב' | 'פ' | 'ף' => 'B',
            'k' | 'c' | 'q' | 'ק' | 'כ' | 'ך' | 'ח' => 'K',
            'g' | 'ג' => 'G',
            'j' if !soft_j => 'G',
            'd' | 'ד' => 'D',
            't' | 'ט' | 'ת' => 'T',
            's' | 'z' | 'ס' | 'ש' | 'ז' | 'צ' | 'ץ' => 'S',
            'm' | 'מ' | 'ם' => 'M',
            'n' | 'נ' | 'ן' => 'N',
            'l' | 'ל' => 'L',
            'r' | 'ר' => 'R',
            _ => continue,
        };
        if !out.ends_with(s) {
            out.push(s);
        }
    }
    out
}

/// How alike a Hebrew and a Latin word sound, 0 to 1, and how many attached letters to leave out.
fn alike(he: &str, latin: &str) -> (f32, usize) {
    let most = he.chars().take_while(|c| prefix(*c)).count().min(3).min(he.chars().count().saturating_sub(2));
    let mut best = (0.0, 0);
    for skip in 0..=most {
        let a = sounds(&he.chars().skip(skip).collect::<String>(), false);
        for soft in [false, true] {
            let b = sounds(latin, soft);
            let longest = a.len().max(b.len());
            if longest == 0 {
                continue;
            }
            let score = 1.0 - distance(a.as_bytes(), b.as_bytes()) as f32 / longest as f32;
            if score > best.0 {
                best = (score, skip);
            }
        }
    }
    best
}

/// Whether a Latin name is not the Hebrew one.
pub fn another(he: &str, latin: &str) -> bool {
    let without = |s: String, c: char| s.replace(c, "");
    let forms = [he.to_string(), he.replace('ח', "ה")].map(|h| sounds(&h, false));
    let heard = [false, true].map(|soft| sounds(latin, soft));
    !forms.iter().any(|a| heard.iter().any(|b| a == b || he.contains('ו') && without(a.clone(), 'B') == without(b.clone(), 'B')))
}
/// Whether the Hebrew name is the Latin one with more at its end.
pub fn longer(he: &str, latin: &str) -> bool {
    let a = sounds(he, false);
    [false, true].map(|soft| sounds(latin, soft)).iter().any(|b| !b.is_empty() && a.len() > b.len() && a.starts_with(b.as_str()))
}

fn distance(a: &[u8], b: &[u8]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (corner + (x != y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn he(t: &str) -> String {
        Names::default().before(t, Lang::He)
    }
    #[test]
    fn attached_letters_stay_with_the_name() {
        for (a, b) in [
            ("אנחנו עובדים במנדיי היום", "אנחנו עובדים ב-monday.com היום"),
            ("עוברים מג'ירה למאנדיי", "עוברים מ-Jira ל-monday.com"),
            ("וסלאק לא עובד", "ו-Slack לא עובד"),
            ("הוואטסאפ שלי, ובווטסאפ שלו", "ה-WhatsApp שלי, וב-WhatsApp שלו"),
            ("צ׳אט ג׳יפיטי כתב", "ChatGPT כתב"),
            ("בגוגל דרייב", "ב-Google Drive"),
            ("האתר בורסל", "האתר ב-Vercel"),
        ] {
            assert_eq!(he(a), b);
        }
    }
    #[test]
    fn names_from_the_settings() {
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(saved(Lang::He, " טופי  כהן ", "Toffy"), Ok(s("טופי כהן", "Toffy")));
        assert_eq!(saved(Lang::He, "Toffy", "טופי"), Err("names.bad.from"));
        assert_eq!(saved(Lang::He, "טופי", "טופי"), Err("names.bad.to"));
        assert_eq!(saved(Lang::En, "Toffy", "טופי"), Ok(s("טופי", "Toffy")));
        assert_eq!(saved(Lang::En, "Toffy", "Тоффи"), Ok(s("Toffy", "Тоффи")));
        assert_eq!(saved(Lang::En, "טופי", "Toffy"), Err("names.bad.from"));
        assert_eq!(saved(Lang::En, "T", "Toffy"), Err("names.bad.from"));
        assert_eq!(saved(Lang::En, "Toffy", " ? "), Err("names.bad.to"));

        let n = Names::new(&[s("Toffy", "Тоффи"), s("Acme", "Acme")]);
        assert_eq!(n.fitting(Lang::Ru).chosen("Ask Toffy", "Спроси Toffy"), "Спроси Тоффи");
        assert_eq!(n.fitting(Lang::Es).chosen("Ask Toffy", "Pregunta a Toffy"), "Pregunta a Toffy");
        assert!(n.missing("Ask Acme", "Pregunta a la cumbre") && !n.missing("Ask Acme", "Pregunta a Acme"));
        // They have no part in Hebrew.
        assert_eq!(n.after("Ask Acme today", "תשאל את Acme היום", Lang::En), "תשאל את Acme היום");
    }
    #[test]
    fn ordinary_words_stay() {
        for t in ["נפגש ביום שני", "הזומבי", "דרייבר טוב", "קלודיה באה", "גיטרה חדשה", "אקסלנטי", "חבל על הזמן, לא נספיק", "הוא סורי", "גוגלתי את זה"] {
            assert_eq!(he(t), t);
        }
    }
    #[test]
    fn names_come_back_as_written() {
        let n = Names::new(&[("טופי".into(), "Toffy".into()), ("סלאק".into(), "SLACK".into())]);
        assert_eq!(n.before("תפתח בטופי ובסלאק", Lang::He), "תפתח ב-Toffy וב-SLACK");
        let s = "אנחנו עובדים במנדיי היום";
        assert_eq!(n.after(s, "We work with Monday.com today", Lang::He), "We work with monday today");
        assert_eq!(n.after(s, "We work with Monday today", Lang::He), "We work with monday today");
        assert!(n.lost(s, "We work in Mandalay today", Lang::He) && !n.lost(s, "We work with monday today", Lang::He));
        assert_eq!(n.hidden(s, "We work with monday"), "We work with ");
        // The day and the product in one sentence.
        assert_eq!(n.after("ביום שני נעבור למנדיי", "On Monday we move to monday.com", Lang::He), "On Monday we move to monday");
    }
    #[test]
    fn english_names_come_out_in_hebrew() {
        let n = Names::new(&[("טופי".into(), "Toffy".into())]);
        assert_eq!(n.after("Put it on Toffy please", "שים את זה ב-Toffy בבקשה", Lang::En), "שים את זה בטופי בבקשה");
        assert!(n.lost("Put it on Toffy please", "שים את זה בטופ", Lang::En) && !n.lost("Put it on Toffy", "שים בטופי", Lang::En));
        for t in ["Drive safe!", "See you on Monday", "cut me some slack"] {
            assert!(!n.lost(t, "משהו", Lang::En), "{t}");
        }
    }
    #[test]
    fn a_name_that_nobody_wrote_is_noticed() {
        let n = Names::default();
        let u = |s: &str, o: &str, unknown: &[&str]| n.unsure(s, o, Lang::He, &unknown.iter().map(|w| w.to_string()).collect::<Vec<_>>(), &[]);
        let k = u("העברנו הכול לקרסרו", "We moved it all to Carsero", &["לקרסרו"]).unwrap();
        assert_eq!((k.word.as_str(), k.became.as_str(), k.at), ("קרסרו", "Carsero", Some((19, 7))));
        // Close in sound is not enough.
        assert!(u("אנחנו עובדים במנדליי", "We work in Mandalay", &["במנדליי"]).is_some());
        assert_eq!(u("קניתי את זה שם", "I bought it at Walmart", &[]).unwrap().became, "Walmart");
        for (s, o) in [("דיברתי עם נועם מירושלים", "I talked to Noam from Jerusalem"), ("אביגיל ויעקב פה", "Hey, Avigail and Yaacov are here"), ("ברוך השם", "Well, thank God"), ("נפגש ביום שישי", "Let's meet on Friday"), ("זה ב-Asana", "It's on Asana")] {
            assert_eq!(u(s, o, &[]), None, "{s}");
        }
        // Nearly the right sound, but not a word: a company that the model made up.
        let odd = |s: &str, o: &str| n.unsure(s, o, Lang::He, &[], &Names::capitals(o)).map(|u| u.became);
        assert_eq!(odd("קיבלתי הודעה מישראכרד", "I got a message from IsraCredit").as_deref(), Some("IsraCredit"));
        for (s, o) in [
            ("נסענו להרצליה עם יחזקאל", "We drove to Herzliya with Yehezkel"), ("יונתן וצחי מנהריה", "Meet Yonatan and Tzachi from Nahariya"), ("פגשתי את דני ברעננה", "I met Danny in Ra'anana"),
            ("היא גרה בפתח תקווה", "She lives in Petah Tikva"), ("אביגיל ושירה מכפר סבא", "This is Avigail and Shira from Kfar Saba"), ("דיברתי עם מיכל וחיים", "I spoke with Michal and Haim"), ("אני באשדוד אצל אוריה", "I'm in Ashdod at Uriya's"),
        ] {
            assert_eq!(odd(s, o), None, "{s}");
        }
    }
}
