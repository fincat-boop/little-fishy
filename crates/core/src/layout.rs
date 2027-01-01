//! Text typed in the wrong keyboard layout: "akuo" is "שלום", "יקךךם" is "hello". The rules come from
//! hebrew-layout-fixer (MIT). `fixtures/layout.json` holds that program's own answers, and the tests
//! check that this one gives the same. The keyboards and the dictionaries belong to the system.
use crate::controller::{Field, Replacement};
use crate::speech;
use crate::text::{len16, paragraph_at, slice, splice, Range};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// A key, named by what it types on a US keyboard, and whether Shift is held.
pub type Stroke = (char, bool);
/// The keys that move around between layouts.
pub const MAIN_KEYS: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,./";
/// Letters in some layouts (ё on the backslash key, é on the 2 key).
pub const EXTRA_KEYS: &str = "`\\-=1234567890";

pub fn strokes() -> impl Iterator<Item = Stroke> {
    [false, true].into_iter().flat_map(|shift| MAIN_KEYS.chars().chain(EXTRA_KEYS.chars()).map(move |k| (k, shift)))
}

/// The text that keys type one after the other. True: nothing yet, waiting for the next key (an accent).
pub type Typed = Box<dyn Fn(&[Stroke]) -> (String, bool)>;
/// Whether a word is in the dictionary of a language, by the name that `languages` gives it.
pub trait Dictionary {
    fn languages(&self) -> Vec<String>;
    fn has(&self, word: &str, language: &str) -> bool;
}

fn is_letter(c: char) -> bool {
    c.is_alphabetic() && !is_combining_mark(c)
}
/// Character by character, without the special rule for a Greek sigma at the end of a word.
fn lower(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}
fn trimmed(s: &str) -> &str {
    s.trim_matches(|c: char| !(c.is_alphabetic() || is_combining_mark(c)))
}

pub struct Layout {
    pub id: String,
    pub language: String,
    typed: Typed,
    /// Every letter that it types, in lower case.
    letters: HashSet<char>,
    /// Hebrew and Arabic have no capital letters.
    capitals: bool,
}

impl Layout {
    pub fn new(id: String, language: String, typed: Typed) -> Option<Self> {
        let letters: HashSet<char> = MAIN_KEYS.chars().chain(EXTRA_KEYS.chars()).flat_map(|k| lower(&typed(&[(k, false)]).0).chars().collect::<Vec<_>>()).filter(|c| is_letter(*c)).collect();
        let capitals = letters.iter().any(|c| !c.to_uppercase().eq([*c]));
        (!letters.is_empty()).then_some(Layout { id, language, typed, letters, capitals })
    }
    fn owns(&self, c: char) -> bool {
        self.letters.contains(&c) || c.to_lowercase().all(|l| self.letters.contains(&l))
    }
    pub fn has_capitals(&self) -> bool {
        self.capitals
    }
    pub fn types(&self, keys: &[Stroke]) -> (String, bool) {
        (self.typed)(keys)
    }
    fn in_text(&self, text: &str) -> bool {
        text.chars().any(|c| self.owns(c))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    /// Typed on the first layout, meant for the second: "akuo" is "שלום".
    Second,
    First,
}
impl To {
    pub fn back(self) -> To {
        if self == To::Second { To::First } else { To::Second }
    }
}

/// How one word reads on its own.
#[derive(Clone, Debug)]
struct Reading {
    converted: String,
    to: To,
    /// The converted word is a real word in the other language.
    target: bool,
    /// The typed word is itself a real word in its own language.
    source: bool,
    /// In neither dictionary, but looks like the second language typed on the first one's keys.
    slang: bool,
}
impl Reading {
    /// Above 0: typed in the wrong layout. Below 0: fine as typed. 0: cannot tell.
    fn score(&self) -> i32 {
        match (self.target, self.source) {
            (true, false) => 2,
            (false, true) => -2,
            (true, true) => 0,
            _ if self.slang => 0,
            _ => if self.to == To::Second { -2 } else { 0 },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    pub original: Vec<String>,
    pub converted: Vec<String>,
    pub to: To,
}

/// Two layouts. When one of them is Latin, it is `first`.
pub struct Pair {
    pub first: Layout,
    pub second: Layout,
    to_second: HashMap<String, String>,
    to_first: HashMap<String, String>,
    words: Box<dyn Dictionary>,
    /// The dictionaries' names of the two languages.
    named: [Option<String>; 2],
    proven: Cell<bool>,
}

/// Characters that may sit next to a word in any layout ("akuo?").
const BESIDE: &str = "?!:-\"";
/// How many finished words a run may reach back.
pub const MAX_RUN: usize = 8;
/// How many words in the wrong layout, one after the other, before anything is touched.
pub const DEFAULT_WORDS: usize = 3;

impl Pair {
    /// `None` when the two share letters (English and French): a word typed in the wrong one looks
    /// almost the same, so there is nothing reliable to fix.
    pub fn new(a: Layout, b: Layout, words: Box<dyn Dictionary>) -> Option<Self> {
        if !a.letters.is_disjoint(&b.letters) {
            return None;
        }
        let (first, second) = if b.letters.contains(&'a') { (b, a) } else { (a, b) };
        let (mut to_second, mut to_first) = (HashMap::<String, String>::new(), HashMap::<String, String>::new());
        let letter = |t: &str| t.chars().any(is_letter);
        let add = |keys: &[Stroke], to_second: &mut HashMap<String, String>, to_first: &mut HashMap<String, String>| {
            let ((x, dead), (y, dead2)) = ((first.typed)(keys), (second.typed)(keys));
            // Two keys count as one only when they make one accented letter.
            if dead || dead2 || x.is_empty() || y.is_empty() || (keys.len() > 1 && x.chars().count().min(y.chars().count()) != 1) {
                return;
            }
            to_second.entry(x.clone()).or_insert(y.clone());
            to_first.entry(y).or_insert(x);
        };
        for key in strokes() {
            let ((x, dead), (y, dead2)) = ((first.typed)(&[key]), (second.typed)(&[key]));
            if dead || dead2 {
                // An accent key counts together with the letter after it (Greek ";a" is "ά").
                for next in strokes().filter(|n| letter(&(first.typed)(&[*n]).0)) {
                    add(&[key, next], &mut to_second, &mut to_first);
                }
            } else if !key.1 {
                if MAIN_KEYS.contains(key.0) || letter(&x) || letter(&y) {
                    add(&[key], &mut to_second, &mut to_first);
                }
            } else if letter(&x) {
                // A capital is the Shift letter where there is one (Russian П, Arabic أ), else the plain letter.
                let one = letter(&y) && y.nfc().count() == 1;
                let plain = (second.typed)(&[(key.0, false)]).0;
                if one {
                    to_first.entry(y.clone()).or_insert(x.clone());
                }
                to_second.entry(x).or_insert(if one { y } else { plain });
            } else if second.language != "he" && !(y.chars().count() == 1 && "(){}[]<>".contains(&y)) && !y.is_empty() {
                // Punctuation that sits on another key (Russian "." is Shift-7).
                add(&[key], &mut to_second, &mut to_first);
            }
        }
        if second.language == "he" {
            // The plain apostrophe comes from the other Hebrew layout.
            for geresh in ["'", "\u{5f3}"] {
                to_first.entry(geresh.into()).or_insert("w".into());
            }
        }
        let all = words.languages();
        let named = [&first, &second].map(|l| {
            let with = format!("{}_", l.language);
            all.iter().find(|a| **a == l.language).or(all.iter().find(|a| a.starts_with(&with))).cloned()
        });
        Some(Pair { first, second, to_second, to_first, words, named, proven: Cell::new(false) })
    }

    pub fn id(&self) -> String {
        format!("{}|{}", self.first.id, self.second.id)
    }
    pub fn layout(&self, after: To) -> &Layout {
        if after == To::Second { &self.second } else { &self.first }
    }

    fn known(&self, word: &str, to: To) -> bool {
        self.named[(to == To::Second) as usize].as_ref().is_none_or(|l| self.words.has(word, l))
    }

    /// A language without a dictionary accepts anything, so correcting by itself would be a guess. Only a
    /// good answer is kept: right after login the checker may not be up yet.
    pub fn reliable(&self) -> bool {
        if !self.proven.get() {
            let good = [(&self.first, To::First), (&self.second, To::Second)].into_iter().all(|(l, to)| {
                let mut letters: Vec<char> = l.letters.iter().copied().collect();
                letters.sort();
                // Twelve made-up words of 7 letters, the same ones every time.
                let accepted = (1..=12usize).filter(|n| {
                    let w: String = (1..=7usize).map(|i| letters[(n * 7919 + i * i * 31 + n * i * 13) % letters.len()]).collect();
                    self.known(&w, to)
                });
                accepted.count() <= 4
            });
            self.proven.set(good);
        }
        self.proven.get()
    }

    /// The text on the other layout, and whether every character exists there. `split` reads "لا" as two
    /// keys (gh), not as the one key that types both (b).
    fn map(&self, text: &str, to: To, split: bool) -> (String, bool) {
        let table = if to == To::Second { &self.to_second } else { &self.to_first };
        let c: Vec<char> = text.chars().collect();
        let (mut out, mut whole, mut i) = (String::new(), true, 0);
        while i < c.len() {
            if let Some(m) = c.get(i..i + 2).filter(|_| !split).and_then(|two| table.get(&two.iter().collect::<String>())) {
                out.push_str(m);
                i += 2;
                continue;
            }
            match table.get(&c[i].to_string()) {
                Some(m) => out.push_str(m),
                None => {
                    out.push(c[i]);
                    whole &= BESIDE.contains(c[i]);
                }
            }
            i += 1;
        }
        (out, whole)
    }

    /// `None`: cannot be a word in the wrong layout at all (both alphabets, digits, too long).
    fn reading(&self, word: &str) -> Option<Reading> {
        let (a, b) = (self.first.in_text(word), self.second.in_text(word));
        if word.chars().count() > 30 || a == b {
            return None;
        }
        let to = if a { To::Second } else { To::First };
        let (mut converted, whole) = self.map(word, to, false);
        if !whole {
            return None;
        }
        let real = |t: &str| {
            let t = trimmed(t);
            // The checker lets any word in capitals through: "ПРИВЕТ" is checked as "привет".
            let plain = if t == t.to_uppercase() { lower(t) } else { t.to_string() };
            // The Hebrew dictionary accepts almost anything with a geresh as an abbreviation.
            !t.is_empty() && !(self.second.language == "he" && t.contains('\u{5f3}')) && self.known(&plain, to)
        };
        let mut target = real(&converted);
        if !target {
            let split = self.map(word, to, true).0;
            if split != converted && real(&split) {
                (converted, target) = (split, true);
            }
        }
        // The source may shrink: "ch," is "בית", the comma key being ת.
        let typed = lower(trimmed(word));
        let source = !typed.is_empty() && self.known(&typed, to.back()) && !(to == To::Second && self.false_english(&typed, word));
        let slang = to == To::Second && !target && !source && self.like_second(&typed, &converted);
        Some(Reading { converted, to, target, source, slang })
    }

    /// Typed with Shift held ("DEPLOY", "S3"). Where the other language has no capitals that is English on
    /// purpose, so it is never converted.
    fn shifted(&self, word: &str) -> bool {
        let core: Vec<char> = word.chars().filter(|c| !BESIDE.contains(*c)).collect();
        !self.second.capitals && core.iter().any(char::is_ascii_uppercase) && core.iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    }

    /// Rules out names ("spotify"), which no dictionary knows either.
    fn like_second(&self, typed: &str, converted: &str) -> bool {
        if self.second.language != "he" {
            return !typed.contains(|c| "aeiouy".contains(c));
        }
        // Final letters (ךםןףץ) only end a word, and כ, מ and נ never do.
        let letters: Vec<char> = converted.chars().filter(|c| self.second.owns(*c)).collect();
        letters.split_last().is_some_and(|(last, rest)| !rest.iter().any(|c| "ךםןףץ".contains(*c)) && !"כמנ".contains(*last))
    }

    /// What the English dictionary accepts but nobody types as a word: single letters, ",i". In Hebrew also
    /// very common words: "tbh" is אני, "fi" is כן, "chi" is בין, "ku" is לו.
    fn false_english(&self, typed: &str, word: &str) -> bool {
        self.first.language == "en"
            && ((typed.chars().count() == 1 && !matches!(typed, "a" | "i")) || word.starts_with(',') || (self.second.language == "he" && matches!(typed, "tbh" | "fi" | "chi" | "ku")))
    }

    /// From the words finished so far, latest last: whether the last ones were typed in the wrong layout,
    /// and what to write instead. `need` words have to read that way, one after the other.
    pub fn fix(&self, words: &[String], caps_lock: bool, need: usize) -> Option<Fix> {
        let need = need.clamp(1, MAX_RUN);
        // Of those, how many must be gibberish as typed, not merely real in both languages.
        let gibberish = need.min(2);
        // With Caps Lock on, capitals are just how everything comes out.
        let shifted = |w: &String| !caps_lock && self.shifted(w);
        if shifted(words.last()?) {
            return None;
        }
        let mut run: Vec<(&String, Option<Reading>)> = vec![];
        let mut to = None;
        for word in words.iter().rev() {
            // A word typed with Shift held stays as it is and does not break the run.
            if shifted(word) {
                run.insert(0, (word, None));
                continue;
            }
            // A word that no dictionary knows (slang, a name, a typo) goes along with the words after it.
            let capital = word.chars().next().is_some_and(char::is_uppercase);
            match self.reading(word) {
                Some(r) if to.is_none_or(|t| t == r.to) && (r.target || (to.is_some() && r.slang && (caps_lock || !capital))) => {
                    to = Some(r.to);
                    run.insert(0, (word, Some(r)));
                }
                _ => break,
            }
        }
        let real = |run: &[(&String, Option<Reading>)]| run.iter().filter(|w| w.1.as_ref().is_some_and(|r| r.target)).count();
        let last: Vec<&Reading> = run.iter().rev().filter_map(|w| w.1.as_ref()).filter(|r| r.target).take(need).collect();
        if last.len() < need || last.iter().filter(|r| !r.source).count() < gibberish {
            return None;
        }
        // Earlier words join the run too, but a word that is real as typed joins only if nothing came
        // before it: in "יש deploy …" the "יש" is Hebrew, not "ha".
        if run.len() < words.len() {
            while real(&run) > need && run[0].1.as_ref().is_none_or(|r| r.source) {
                run.remove(0);
            }
        }
        while run.first().is_some_and(|w| w.1.is_none()) {
            run.remove(0);
        }
        // With combining marks one Backspace may not be one character. The shortcut handles those.
        if run.iter().any(|w| w.0.chars().any(is_combining_mark)) {
            return None;
        }
        Some(Fix {
            original: run.iter().map(|w| w.0.clone()).collect(),
            converted: run.iter().map(|w| w.1.as_ref().map_or(w.0.clone(), |r| r.converted.clone())).collect(),
            to: to?,
        })
    }

    /// Converts only the words typed in the wrong layout. `force`: the text was selected on purpose, so if
    /// no word looks wrong, all of it is converted. The direction is that of the last converted word.
    pub fn convert(&self, text: &str, force: bool) -> (String, Option<To>) {
        // Words and the blanks between them, in order.
        let mut parts: Vec<String> = vec![];
        for c in text.chars() {
            match parts.last_mut() {
                Some(p) if p.ends_with(char::is_whitespace) == c.is_whitespace() => p.push(c),
                _ => parts.push(c.into()),
            }
        }
        let indexes: Vec<usize> = (0..parts.len()).filter(|i| !parts[*i].starts_with(char::is_whitespace)).collect();
        let has_second = self.second.in_text(text);
        let mut words: Vec<(usize, Reading)> = vec![];
        let mut changed = None;
        for &i in &indexes {
            if let Some(fixed) = self.mixed(&parts[i]) {
                parts[i] = fixed;
                changed = Some(To::Second);
                continue;
            }
            // "API" inside Hebrew is English on purpose, and a dot inside a word is an address (in Hebrew;
            // elsewhere those keys are ordinary letters).
            if (has_second && self.shifted(&parts[i])) || (self.second.language == "he" && address(&parts[i])) {
                continue;
            }
            if let Some(r) = self.reading(&parts[i]) {
                words.push((i, r));
            }
        }
        for unknown in [0, 1] {
            if changed.is_some() {
                break;
            }
            let scores: Vec<(To, i32)> = words
                .iter()
                .map(|(i, r)| (r.to, if r.score() == 0 && r.slang && !parts[*i].starts_with(char::is_uppercase) { unknown } else { r.score() }))
                .collect();
            for ((i, r), convert) in words.iter().zip(decide(&scores)) {
                if convert {
                    parts[*i] = r.converted.clone();
                    changed = Some(r.to);
                }
            }
        }
        if changed.is_none() && (force || indexes.len() == 1 || !words.iter().any(|w| w.1.score() < 0)) {
            let count = |l: &Layout| text.chars().filter(|c| l.owns(*c)).count();
            let (a, b) = (count(&self.first), count(&self.second));
            if a != b {
                let to = if a > b { To::Second } else { To::First };
                return (self.map(text, to, false).0, Some(to));
            }
        }
        (parts.concat(), changed)
    }

    /// "kשלום": a letter typed just before the layout was switched.
    fn mixed(&self, word: &str) -> Option<String> {
        if !self.first.in_text(word) || !self.second.in_text(word) {
            return None;
        }
        let fixed: String = word.chars().map(|c| if self.first.owns(c) { self.map(&c.to_string(), To::Second, false).0 } else { c.into() }).collect();
        self.reading(&fixed).filter(|r| r.source).map(|_| fixed)
    }
}

/// A dot or a slash between letters ("example.co.il"): never Hebrew, where those keys are ץ and a period.
fn address(word: &str) -> bool {
    let b = word.as_bytes();
    b.windows(3).any(|w| w[0].is_ascii_alphanumeric() && matches!(w[1], b'.' | b'/') && w[2].is_ascii_alphanumeric())
}

/// Keep or convert, for each word. Neighbours in the same alphabet tend to share the decision, so an
/// unknown word follows the words around it. Ties keep the text.
fn decide(words: &[(To, i32)]) -> Vec<bool> {
    let (mut keep, mut convert) = (0, 0);
    let mut from = vec![];
    for (i, (to, score)) in words.iter().enumerate() {
        let penalty = (i > 0 && words[i - 1].0 == *to) as i32;
        let to_keep = convert - penalty > keep;
        let stay = convert >= keep - penalty && (penalty > 0 || convert > keep);
        from.push((to_keep, stay));
        (keep, convert) = (if to_keep { convert - penalty } else { keep } - score, if stay { convert } else { keep - penalty } + score);
    }
    let mut out = vec![false; words.len()];
    let mut state = convert > keep;
    for i in (0..words.len()).rev() {
        out[i] = state;
        state = if state { from[i].1 } else { from[i].0 };
    }
    out
}

/// What the shortcut changes in a field.
#[derive(Debug, PartialEq)]
pub struct Change {
    pub range: Range,
    pub with: String,
    pub after: String,
    pub to: To,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoChange {
    Nothing,
    Code,
}

/// Corrects the selection, or the wrong words in the paragraph of the caret. Never more than that: the rest of
/// the field may be a signature, a quoted message or older text, and a mail does not mark which is which.
/// `convert` is `Pair::convert`.
pub fn change(f: &Field, mut convert: impl FnMut(&str, bool) -> Option<(String, Option<To>)>) -> Result<Change, NoChange> {
    let selected = f.selection.len > 0;
    if !selected && f.code_app {
        return Err(NoChange::Code);
    }
    let range = if selected { f.selection } else { paragraph_at(&f.text, f.selection.start).ok_or(NoChange::Nothing)? };
    let text = slice(&f.text, range).ok_or(NoChange::Nothing)?;
    if text.lines().any(|l| speech::code_line(l.trim())) || speech::inside_code(&f.text, range) {
        return Err(NoChange::Code);
    }
    let (out, to) = convert(text, selected).ok_or(NoChange::Nothing)?;
    let to = to.filter(|_| out != text).ok_or(NoChange::Nothing)?;
    // Only what is different is written. With the caret at the end, up to the end, so that it stays there.
    let (a, b): (Vec<char>, Vec<char>) = (text.chars().collect(), out.chars().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let most = a.len().min(b.len()) - head;
    let tail = if selected || f.selection.start >= range.end() { 0 } else { a.iter().rev().zip(b.iter().rev()).take(most).take_while(|(x, y)| x == y).count() };
    let units = |c: &[char]| c.iter().map(|c| c.len_utf16()).sum::<usize>();
    let range = Range { start: range.start + units(&a[..head]), len: units(&a[head..a.len() - tail]) };
    let with: String = b[head..b.len() - tail].iter().collect();
    let after = splice(&f.text, range, &with).ok_or(NoChange::Nothing)?;
    Ok(Change { range, with, after, to })
}

impl Change {
    /// Puts back what was there, in the same place and nowhere else.
    pub fn back(&self, f: &Field) -> Option<Replacement> {
        Some(Replacement {
            field: f.id,
            range: Range { start: self.range.start, len: len16(&self.with) },
            before: self.after.clone(),
            with: slice(&f.text, self.range)?.to_string(),
            after: f.text.clone(),
        })
    }
}

/// Hebrew letters that are English on the wrong layout, judged by the last words. Not worth translating.
pub fn wrong_layout(text: &str, mut convert: impl FnMut(&str, bool) -> Option<(String, Option<To>)>) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    let last = words[words.len().saturating_sub(MAX_RUN)..].join(" ");
    convert(&last, false).is_some_and(|(t, to)| to == Some(To::First) && !t.chars().any(|c| ('א'..='ת').contains(&c)))
}

/// What the person is typing: this word and up to eight before it. In memory only, and forgotten at every
/// click, arrow, Return or change of app.
#[derive(Default)]
pub struct Typing {
    word: String,
    history: Vec<String>,
    last: Option<Fix>,
    /// The app that was typed in last.
    app: Option<i32>,
    /// Runs that the person took back, whole: one undo must not switch off a common word for good.
    refused: HashSet<String>,
}

/// Delete `erase` characters before the caret and type `text`.
#[derive(Debug, PartialEq)]
pub struct Retype {
    pub erase: usize,
    pub text: String,
    pub to: To,
}

impl Typing {
    pub fn forget(&mut self) {
        self.word.clear();
        self.history.clear();
        self.last = None;
    }
    /// Before every key: which app is in front. One can come there without a click or a key, and nothing may be
    /// erased in it. True when it is another app than before.
    pub fn in_app(&mut self, app: Option<i32>) -> bool {
        let other = std::mem::replace(&mut self.app, app) != app;
        if other {
            self.forget();
        }
        other
    }
    pub fn text(&mut self, typed: &str) {
        self.last = None;
        if typed.is_empty() || typed.chars().any(char::is_control) {
            self.forget();
        } else if self.word.chars().count() < 40 {
            self.word.push_str(typed);
        }
    }
    pub fn backspace(&mut self) {
        self.last = None;
        if self.word.is_empty() {
            return self.forget();
        }
        while self.word.pop().is_some_and(is_combining_mark) {}
    }
    /// Space ends a word. With an answer, that Space must not reach the field: it is part of `text`.
    pub fn space(&mut self, pair: &Pair, caps_lock: bool, need: usize) -> Option<Fix> {
        let word = std::mem::take(&mut self.word);
        self.last = None;
        if word.is_empty() {
            self.forget();
            return None;
        }
        self.history.push(word);
        if self.history.len() > MAX_RUN {
            self.history.remove(0);
        }
        pair.fix(&self.history, caps_lock, need).filter(|f| !self.refused.contains(&f.original.join(" ")))
    }
    pub fn apply(&mut self, fix: Fix) -> Retype {
        let r = Retype { erase: fix.original.join(" ").chars().count(), text: fix.converted.join(" ") + " ", to: fix.to };
        self.forget();
        self.last = Some(fix);
        r
    }
    pub fn can_undo(&self) -> bool {
        self.last.is_some()
    }
    pub fn undo(&mut self) -> Option<Retype> {
        let fix = self.last.take()?;
        let original = fix.original.join(" ");
        self.refused.insert(original.clone());
        Some(Retype { erase: fix.converted.join(" ").chars().count() + 1, text: original + " ", to: fix.to.back() })
    }
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
