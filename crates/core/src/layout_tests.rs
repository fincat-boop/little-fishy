use super::*;
use serde_json::Value;
use std::rc::Rc;

struct Recorded(Rc<Value>);
impl Dictionary for Recorded {
    fn languages(&self) -> Vec<String> {
        serde_json::from_value(self.0["languages"].clone()).unwrap()
    }
    fn has(&self, word: &str, language: &str) -> bool {
        self.0["words"][language][word].as_bool().unwrap_or_else(|| panic!("the original never asked about {word:?} in {language}"))
    }
}

fn recorded(file: &str) -> Rc<Value> {
    Rc::new(serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap())
}
fn small() -> Rc<Value> {
    recorded(concat!(env!("CARGO_MANIFEST_DIR"), "/src/fixtures/layout.json"))
}
fn pair(all: &Rc<Value>, second: &str) -> Option<Pair> {
    let layout = |id: &str| {
        let l = all["layouts"].as_array().unwrap().iter().find(|l| l["id"] == id).unwrap();
        let typed: HashMap<String, Option<String>> = serde_json::from_value(l["typed"].clone()).unwrap();
        let key = |k: &[Stroke]| k.iter().map(|(c, shift)| format!("{}{c}", if *shift { '+' } else { ' ' })).collect::<String>();
        Layout::new(id.into(), l["language"].as_str().unwrap().into(), Box::new(move |k| typed[&key(k)].clone().map_or((String::new(), true), |t| (t, false)))).unwrap()
    };
    Pair::new(layout("ABC"), layout(second), Box::new(Recorded(all.clone())))
}
fn split(t: &str) -> Vec<String> {
    t.split(' ').map(String::from).collect()
}

/// PANEL_LAYOUT can name a larger recording.
#[test]
fn answers_like_the_original() {
    let all = std::env::var("PANEL_LAYOUT").map_or_else(|_| small(), |f| recorded(&f));
    let code = |to: Option<To>| to.map_or(0, |t| if t == To::Second { 2 } else { 1 });
    let mut pairs = HashMap::new();
    let (mut checked, mut wrong) = (0, 0);
    for c in all["cases"].as_array().unwrap() {
        let name = c[0].as_str().unwrap();
        let p = pairs.entry(name).or_insert_with(|| pair(&all, name));
        let (got, want) = match (c[1].as_str().unwrap(), p.as_ref()) {
            ("none", p) => (p.is_none().into(), Value::Bool(true)),
            ("reliable", Some(p)) => (p.reliable().into(), c[2].clone()),
            ("convert", Some(p)) => {
                let (text, to) = p.convert(c[2].as_str().unwrap(), c[3].as_bool().unwrap());
                (serde_json::json!([text, code(to)]), serde_json::json!([c[4], c[5]]))
            }
            (_, Some(p)) => {
                let fix = p.fix(&split(c[2].as_str().unwrap()), c[3].as_bool().unwrap(), c[4].as_u64().unwrap() as usize);
                (fix.map_or(Value::Null, |f| serde_json::json!([f.original.join(" "), f.converted.join(" "), code(Some(f.to))])), c[5].clone())
            }
            _ => panic!("{c}"),
        };
        checked += 1;
        if got != want {
            wrong += 1;
            if wrong < 15 {
                println!("{c}\n   got {got}");
            }
        }
    }
    println!("{checked} answers compared, {wrong} differ");
    assert!(checked > 5000 && wrong == 0);
}

/// The original's own checks, with their expected results written out.
#[test]
fn hebrew_and_english() {
    let p = pair(&small(), "Hebrew").unwrap();
    for (typed, want) in [
        ("akuo", "שלום"),
        ("יקךךם", "hello"),
        ("akuo nv eurv", "שלום מה קורה"),
        ("שלום מה קורה איתך היום", "שלום מה קורה איתך היום"),
        ("akuo מה קורה איתך היום", "שלום מה קורה איתך היום"),
        ("תעלה את הקוד ל API של spotify cceav", "תעלה את הקוד ל API של spotify בבקשה"),
        ("שלום, תבדוק את example.co.il עכשיו", "שלום, תבדוק את example.co.il עכשיו"),
        ("kשלום מה קורה", "לשלום מה קורה"),
        ("שורה ראשונה\n\nakuo  nv", "שורה ראשונה\n\nשלום  מה"),
        ("please send me the report today", "please send me the report today"),
    ] {
        assert_eq!(p.convert(typed, false).0, want);
    }
    assert_eq!(p.convert("שלום עולם", true).0, "akuo guko");
    let fix = |t: &str| p.fix(&split(t), false, DEFAULT_WORDS).map(|f| f.converted.join(" "));
    assert_eq!(fix("cut bcsue t,").as_deref(), Some("בוא נבדוק את"));
    assert_eq!(fix("טםו גם מםא").as_deref(), Some("you do not"));
    assert_eq!(fix("akuo DEPLOY kfuk nv").as_deref(), Some("שלום DEPLOY לכול מה"));
    for t in ["i want a plan", "to go do it", "re the new report", "שלום מה קורה איתך", "the backbone of spotify dropbox vercel"] {
        assert_eq!(fix(t), None, "{t}");
    }
}

fn press(t: &mut Typing, p: &Pair, text: &str, need: usize) -> Option<Fix> {
    let mut last = None;
    for c in text.chars() {
        last = if c == ' ' { t.space(p, false, need) } else { t.text(&c.to_string()); None };
    }
    last
}

#[test]
fn typing_is_corrected_and_taken_back() {
    let p = pair(&small(), "Hebrew").unwrap();
    let mut t = Typing::default();
    assert_eq!(press(&mut t, &p, "cut bcsue ", 3), None, "two words are not enough");
    let fix = press(&mut t, &p, "t, ", 3).unwrap();
    // The third Space was not typed yet.
    assert_eq!(t.apply(fix), Retype { erase: 12, text: "בוא נבדוק את ".into(), to: To::Second });
    assert_eq!(t.undo(), Some(Retype { erase: 13, text: "cut bcsue t, ".into(), to: To::First }));
    assert_eq!(t.undo(), None);
    assert_eq!(press(&mut t, &p, "cut bcsue t, ", 3), None, "taken back once, not corrected again");
    t.forget();
    assert_eq!(press(&mut t, &p, "akuo nv eurv ", 3).map(|f| f.original.len()), Some(3), "other words still are");
}

#[test]
fn how_many_words_are_needed() {
    let p = pair(&small(), "Hebrew").unwrap();
    let mut t = Typing::default();
    assert!(press(&mut t, &p, "akuo ", 1).is_some());
    t.forget();
    assert!(press(&mut t, &p, "akuo ", 2).is_none() && press(&mut t, &p, "nv ", 2).is_some());
}

#[test]
fn a_click_a_double_space_or_an_arrow_starts_over() {
    let p = pair(&small(), "Hebrew").unwrap();
    let mut t = Typing::default();
    press(&mut t, &p, "cut bcsue ", 3);
    t.forget();
    assert_eq!(press(&mut t, &p, "t, ", 3), None);
    t.forget();
    assert_eq!(press(&mut t, &p, "cut bcsue  t, ", 3), None);
    t.forget();
    press(&mut t, &p, "cut bcsue", 3);
    t.text("\u{1c}");
    assert_eq!(press(&mut t, &p, " t, ", 3), None);
    t.forget();
    press(&mut t, &p, "cut bcsuex", 3);
    t.backspace();
    assert!(press(&mut t, &p, " t, ", 3).is_some());
}

#[test]
fn the_shortcut_changes_only_what_is_wrong() {
    let p = pair(&small(), "Hebrew").unwrap();
    let field = |text: &str, start, len| Field { id: 1, text: text.into(), selection: Range { start, len }, editable: true, code_app: false, bounds: Default::default() };
    let run = |f: &Field| change(f, |t, force| Some(p.convert(t, force)));
    let c = run(&field("akuo מה קורה איתך היום", 22, 0)).unwrap();
    assert_eq!((c.after.as_str(), c.to), ("שלום מה קורה איתך היום", To::Second));
    // The caret is in the middle, so the words after the correction are not written again.
    let c = run(&field("akuo מה קורה איתך היום", 2, 0)).unwrap();
    assert_eq!((c.range, c.with.as_str()), (Range { start: 0, len: 4 }, "שלום"));
    assert_eq!(run(&field("שלום מה קורה איתך היום", 3, 0)), Err(NoChange::Nothing));
    assert_eq!(run(&field("שלום עולם", 0, 9)).unwrap().after, "akuo guko", "selected, so all of it");
    let sql = "select id from users where id = 5;";
    assert_eq!(run(&field(sql, 0, len16(sql))), Err(NoChange::Code));
    assert_eq!(run(&field(sql, 0, 0)), Err(NoChange::Code));
    let both = format!("akuo nv eurv\n{sql}");
    assert_eq!(run(&field(&both, 0, 0)).unwrap().after, format!("שלום מה קורה\n{sql}"));
    let editor = Field { code_app: true, ..field("akuo nv eurv", 0, 0) };
    assert_eq!(run(&editor), Err(NoChange::Code));
    assert_eq!(run(&Field { selection: Range { start: 0, len: 12 }, ..editor }).unwrap().after, "שלום מה קורה");
}

#[test]
fn text_on_the_wrong_layout_is_not_translated() {
    let p = pair(&small(), "Hebrew").unwrap();
    let wrong = |t: &str| wrong_layout(t, |t, force| Some(p.convert(t, force)));
    assert!(wrong("טםו גם מםא"));
    assert!(!wrong("שלום מה קורה איתך") && !wrong("תבדוק בבקשה את הדף הזה"));
}

/// Wherever the caret is, the shortcut and its undo leave every other paragraph alone.
#[test]
fn the_shortcut_and_its_undo_stay_in_one_paragraph() {
    let p = pair(&small(), "Hebrew").unwrap();
    let plain = "akuo nv eurv\n\n😀 akuo nv eurv\n-- \nakuo nv eurv\n> akuo nv eurv\nakuo nv eurv";
    // A mail with formatting has no marks: only lines.
    let rich = "akuo nv eurv\nakuo nv eurv\n\n30.12, 17:04:\nakuo nv eurv\nakuo nv eurv";
    let mut fixed = 0;
    for text in [plain, rich] {
        for caret in 0..=len16(text) {
            let f = Field { id: 1, text: text.into(), selection: Range { start: caret, len: 0 }, editable: true, code_app: false, bounds: Default::default() };
            let Ok(c) = change(&f, |t, force| Some(p.convert(t, force))) else { continue };
            fixed += 1;
            let own = crate::text::paragraph_at(text, caret).unwrap();
            assert!(own.start <= caret && caret <= own.end() + 1, "{caret}");
            assert!(own.start <= c.range.start && c.range.end() <= own.end(), "{caret}: {c:?}");
            let differ: Vec<_> = text.split('\n').zip(c.after.split('\n')).filter(|(a, b)| a != b).collect();
            assert_eq!((differ.len(), c.after.split('\n').count()), (1, text.split('\n').count()), "{caret}");
            let signature = slice(text, Range { start: 0, len: caret }).unwrap_or_default().contains("-- \n");
            assert!(!signature, "below the signature at {caret}");
            let back = c.back(&f).unwrap();
            assert_eq!(back.before, c.after);
            assert_eq!(splice(&back.before, back.range, &back.with).as_deref(), Some(text), "{caret}");
            assert!(back.range.start >= own.start);
        }
    }
    assert!(fixed > 60, "{fixed}");
}

/// Return ends what may be corrected, and an undo erases just what was typed in its place.
#[test]
fn typing_never_reaches_the_line_above() {
    let p = pair(&small(), "Hebrew").unwrap();
    let mut t = Typing::default();
    assert!(press(&mut t, &p, "akuo nv", 3).is_none());
    t.text("\r");
    assert!(press(&mut t, &p, "eurv ", 3).is_none(), "two of the three words are on another line");
    let mut t = Typing::default();
    let fix = press(&mut t, &p, "akuo nv eurv ", 3).unwrap();
    let r = t.apply(fix);
    assert_eq!(r.erase, "akuo nv eurv".len());
    let u = t.undo().unwrap();
    assert_eq!((u.erase, u.text.as_str()), (r.text.chars().count(), "akuo nv eurv "));
    assert!(t.undo().is_none());
}

/// No click and no key: a window of another app just appeared in front.
#[test]
fn another_app_in_front_starts_over() {
    let p = pair(&small(), "Hebrew").unwrap();
    let mut t = Typing::default();
    t.in_app(Some(1));
    assert!(press(&mut t, &p, "akuo nv ", 3).is_none());
    assert!(!t.in_app(Some(1)));
    let fix = press(&mut t, &p, "eurv ", 3).expect("the same app goes on");
    t.apply(fix);
    assert!(t.can_undo() && t.in_app(Some(2)));
    assert_eq!(t.undo(), None, "the correction was in the other app");
    assert!(press(&mut t, &p, "akuo nv ", 3).is_none());
    assert!(t.in_app(None) && t.in_app(Some(2)), "also when nothing was in front for a moment");
    assert!(press(&mut t, &p, "eurv ", 3).is_none(), "two of the three words were before that");
}
