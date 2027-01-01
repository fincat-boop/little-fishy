//! What the engine needs around it: names, sayings, weekdays and code.
use crate::code::Code;
use crate::controller::{Job, Problem};
use crate::engine::Engine;
use crate::lang::Lang;
use crate::names::Names;
use crate::{abroad, halves, money, senses, speech, weekdays};
use std::sync::atomic::AtomicBool;

pub fn translate(engine: &dyn Engine, names: &Names, job: &Job, cancel: &AtomicBool, on_text: &mut dyn FnMut(&str)) -> Option<Result<String, Problem>> {
    let hebrew = job.from == Lang::He || job.to == Lang::He;
    let foreign = if job.from == Lang::He { job.to } else { job.from };
    let names = &names.fitting(foreign);
    // Between English and the rest the names and days stay as the engine writes them, and are only checked.
    let mut text = names.before(&job.text, job.from);
    if job.from == Lang::He {
        text = senses::spell(&text, job.to);
    }
    text = halves::spell(&text, job.from);
    text = abroad::plain_shekels(&text, job.from);
    if hebrew {
        text = weekdays::spell(&text, job.from, job.to);
    }
    let fix = |t: &str| {
        if !hebrew {
            let t = abroad::keep_shekels(&job.text, t, job.to);
            return if job.from == Lang::En { names.chosen(&job.text, &t) } else { t };
        }
        let t = &if job.to == Lang::He { senses::tidy(t) } else { t.to_string() };
        let t = if foreign != Lang::En {
            let t = if job.to == Lang::He { abroad::right_day(&job.text, t, job.from) } else { abroad::unbracket(t, job.to) };
            abroad::keep_shekels(&job.text, &t, job.to)
        } else if job.from == Lang::He { money::after(&job.text, t) } else { weekdays::tidy(t) };
        names.after(&job.text, &t, job.from)
    };
    let mut ask = |text: String, back: &dyn Fn(&str) -> String| {
        let job = Job { text, ..job.clone() };
        engine.translate(&job, cancel, &mut |t| on_text(&back(t))).map(|r| r.map(|t| back(&t)))
    };
    let first = ask(text.clone(), &fix)?;
    let whole = first.as_ref().is_ok_and(|t| speech::intact(&job.text, t));
    if whole || first.is_err() {
        return Some(first);
    }
    // The model changed a piece of code: once more, with numbers in its place.
    let (code, marked) = Code::take(&text);
    let Some((asked, marks)) = code.numbered(&marked) else { return Some(first) };
    let second = ask(asked, &|t| fix(&code.put_back(&marks.iter().fold(t.to_string(), |t, (c, n)| t.replace(n.as_str(), &c.to_string())))))?;
    Some(if second.as_ref().is_ok_and(|t| speech::intact(&job.text, t)) { second } else { first })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{Action, Controller, Field, Focus};
    use crate::engine::LlamaServer;
    use crate::text::{len16, Range};
    use std::sync::atomic::Ordering;

    struct Says(Vec<&'static str>, std::sync::atomic::AtomicUsize);
    impl Engine for Says {
        fn translate(&self, _: &Job, _: &AtomicBool, _: &mut dyn FnMut(&str)) -> Option<Result<String, Problem>> {
            Some(Ok(self.0[self.1.fetch_add(1, Ordering::Relaxed)].into()))
        }
    }
    #[test]
    fn changed_code_is_asked_again_with_numbers() {
        let job = Job { ticket: 1, text: "תשנה את user_id במנדיי".into(), from: Lang::He, to: Lang::En, tone: Default::default() };
        let ask = |all: Vec<&'static str>| translate(&Says(all, 0.into()), &Names::default(), &job, &AtomicBool::new(false), &mut |_| {}).unwrap().unwrap();
        assert_eq!(ask(vec!["Change user_id on Monday.com"]), "Change user_id on monday");
        assert_eq!(ask(vec!["Change user ID on monday.com", "Change (1) on monday.com"]), "Change user_id on monday");
        assert_eq!(ask(vec!["Change user ID", "Change it"]), "Change user ID");
    }

    /// In the released app a panic ends fishy, so no text may cause one, however odd.
    #[test]
    fn odd_text_never_panics() {
        const PARTS: [&str; 40] = [
            "שלום", "ביום שלישי", "במנדיי", "כאל", "מחרתיים", "100 ₪", "$", "€5", "15:30", "3/4", "😀", "👨‍👩‍👧", "\u{202b}", "\u{a0}", "ש\u{5c1}ָ", "\n", "\n\n> ", "-- ",
            "`", "\"", "'", "(1)", "\u{e000}", "user_id", "a@b.co", "/tmp/x", "https://x.y/é", "Monday", "on Monday.com", "the day after tomorrow", "вторник", "الثلاثاء", "martes (Tuesday)",
            "İ", "ß", "׳", "״", "\t", "…", "0",
        ];
        let mut seed = 7u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let mut text = |glue: &[&str]| (0..next(9)).map(|_| format!("{}{}", PARTS[next(PARTS.len())], glue[next(glue.len())])).collect::<String>();
        let names = Names::new(&[("טופי".into(), "Toffy".into())]);
        for i in 0..4000 {
            let (source, output) = (text(&[" ", "", ", "]), text(&[" ", "", "."]));
            let mut c = Controller::new(Lang::FOREIGN[i % 8], 0);
            c.names = names.clone();
            if i % 3 == 0 && c.foreign != Lang::En {
                c.mine = Lang::En;
            }
            c.set_live(true);
            let len = len16(&source);
            for selection in [Range { start: len, len: 0 }, Range { start: 0, len }, Range { start: len / 2, len: len / 3 }] {
                let focus = Focus::Field(Field { id: 1, selection, text: source.clone(), editable: true, code_app: false, bounds: Default::default() });
                let mut actions = c.tick(0, &focus);
                actions.extend(c.tick(900, &focus));
                for a in actions {
                    let Action::Translate(job) = a else { continue };
                    let said: &'static str = output.clone().leak();
                    let out = translate(&Says(vec![said; 4], 0.into()), &names, &job, &AtomicBool::new(false), &mut |_| {});
                    c.finished(job.ticket, out.unwrap());
                    let words = c.candidates().0;
                    c.check_names(&words, &words);
                    let _ = (c.doubt(), c.name_doubt(), c.unsure().is_some(), c.approve(&focus).is_ok());
                }
            }
        }
    }

    /// The whole way with the real model. PANEL_PORT is a llama-server, PANEL_SETS are files in bench/,
    /// PANEL_UNKNOWN is a list of words that the system's dictionary does not have.
    #[test]
    #[ignore]
    fn whole_way() {
        let var = |n: &str| std::env::var(n).expect("set the variables");
        let engine = LlamaServer::new(var("PANEL_PORT").parse().unwrap(), String::new());
        let unknown: Vec<String> = serde_json::from_slice(&std::fs::read(var("PANEL_UNKNOWN")).unwrap()).unwrap();
        for set in var("PANEL_SETS").split(',') {
            let rows: Vec<Vec<serde_json::Value>> = serde_json::from_slice(&std::fs::read(format!("{}/../../bench/{set}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
            for row in rows {
                let text = row[1].as_str().unwrap().to_string();
                let mut c = Controller::new(std::env::var("PANEL_LANG").ok().and_then(|l| Lang::from_code(&l)).unwrap_or(Lang::En), 0);
                c.mine = std::env::var("PANEL_MINE").ok().and_then(|l| Lang::from_code(&l)).unwrap_or(Lang::He);
                c.tone = crate::engine::Tone::from_name(&std::env::var("PANEL_TONE").unwrap_or_default());
                c.set_live(true);
                let focus = Focus::Field(Field { id: 1, selection: Range { start: 0, len: len16(&text) }, text: text.clone(), editable: true, code_app: false, bounds: Default::default() });
                let Some(Action::Translate(job)) = c.tick(0, &focus).pop() else {
                    println!("{}", serde_json::json!({"set": set, "text": text, "quiet": true}));
                    continue;
                };
                let (start, mut first) = (std::time::Instant::now(), None);
                let out = translate(&engine, &c.names.clone(), &job, &AtomicBool::new(false), &mut |_| {
                    first.get_or_insert(start.elapsed().as_millis() as u64);
                });
                let ms = start.elapsed().as_millis() as u64;
                c.finished(job.ticket, out.unwrap());
                let words = c.candidates().0.into_iter().filter(|w| unknown.contains(w)).collect::<Vec<_>>();
                c.check_names(&words, &[]);
                println!("{}", serde_json::json!({"set": set, "from": job.from.code(), "text": text, "out": c.output(), "ms": ms, "first": first, "broken": c.broken(), "doubt": c.doubt(), "name": c.name_doubt(), "unsure": c.unsure().map(|u| [&u.word, &u.became])}));
            }
        }
    }
}
