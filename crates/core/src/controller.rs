//! Decides what to translate and when, and whether a replacement is still safe.
//! No clock and no threads: the caller passes the time in, so every race can be tested.
use crate::abroad;
use crate::engine::Tone;
use crate::lang::{is_hebrew, Lang};
use crate::place::Rect;
use crate::names::{Names, Unsure};
use crate::{extra, facts, speech};
use crate::text::{len16, paragraph_at, same_text, slice, splice, Range};
use serde::Serialize;

pub const MAX_CHARS: usize = 2000;

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Stable for as long as the same field keeps the focus.
    pub id: u64,
    pub text: String,
    /// Caret when `len` is 0.
    pub selection: Range,
    pub editable: bool,
    /// The app is a code editor or a terminal.
    pub code_app: bool,
    pub bounds: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Focus {
    /// Nothing readable, or a password field. The two look the same on purpose.
    None,
    Field(Field),
}

#[derive(Clone, Debug, PartialEq)]
struct Subject {
    field: u64,
    range: Range,
    source: String,
    from: Lang,
    to: Lang,
    replaceable: bool,
}

impl Subject {
    fn hebrew(&self) -> bool {
        self.from == Lang::He || self.to == Lang::He
    }
    fn foreign(&self) -> Lang {
        if self.from == Lang::He { self.to } else { self.from }
    }
    /// The marks compare the sounds of Hebrew and Latin letters, and take capitals for names.
    fn names_can_be_judged(&self) -> bool {
        self.hebrew() && self.foreign() == Lang::En
    }
    /// From English to other Latin letters a name stays exactly as it is.
    fn names_stay(&self) -> bool {
        self.from == Lang::En && self.to.latin()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    TooLong,
    EngineMissing,
    EngineFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NothingReady,
    ReadOnly,
    FieldChanged,
    CodeChanged,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Hidden,
    Waiting,
    Streaming,
    Ready,
    Failed(Problem),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Stop whatever the engine is doing.
    Cancel,
    Translate(Job),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub ticket: u64,
    pub text: String,
    pub from: Lang,
    pub to: Lang,
    pub tone: Tone,
    /// Ask with the plain instruction, after the one for the tone made something up.
    pub plain: bool,
}

/// What to write, and what must be in the field right before writing it.
#[derive(Clone, Debug, PartialEq)]
pub struct Replacement {
    pub field: u64,
    pub range: Range,
    pub before: String,
    pub with: String,
    pub after: String,
}

pub struct Controller {
    pub live: bool,
    /// The language that the person writes in and reads replies in.
    pub mine: Lang,
    /// The language to translate into. Never the same one.
    pub foreign: Lang,
    pub tone: Tone,
    debounce_ms: u64,
    ticket: u64,
    subject: Option<Subject>,
    changed_at: u64,
    started: bool,
    output: String,
    /// A weekday, number or currency does not match the source.
    doubt: bool,
    /// A piece of code, a link or a path did not come through as it was.
    broken: bool,
    /// A listed name is missing, or a word that may be a name came out as a guess.
    lost: bool,
    unsure: Option<Unsure>,
    pub names: Names,
    phase: Phase,
    /// The last thing written, so it is not translated straight back, and can be restored.
    last: Option<Replacement>,
}

impl Controller {
    pub fn new(foreign: Lang, debounce_ms: u64) -> Self {
        Controller {
            live: false,
            mine: Lang::He,
            foreign,
            tone: Tone::default(),
            debounce_ms,
            ticket: 0,
            subject: None,
            changed_at: 0,
            started: false,
            output: String::new(),
            doubt: false,
            broken: false,
            lost: false,
            unsure: None,
            names: Names::default(),
            phase: Phase::Hidden,
            last: None,
        }
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }
    pub fn output(&self) -> &str {
        &self.output
    }
    pub fn doubt(&self) -> bool {
        self.doubt && self.phase == Phase::Ready
    }
    pub fn broken(&self) -> bool {
        self.broken && self.phase == Phase::Ready
    }
    /// Whether to ask for a look at a name, and which one.
    pub fn name_doubt(&self) -> bool {
        (self.lost || self.unsure.is_some()) && self.phase == Phase::Ready
    }
    pub fn unsure(&self) -> Option<&Unsure> {
        self.unsure.as_ref().filter(|_| self.phase == Phase::Ready)
    }
    /// Words for the dictionary, once a translation is ready.
    pub fn candidates(&self) -> (Vec<String>, Lang) {
        match self.subject.as_ref().filter(|_| self.phase == Phase::Ready) {
            Some(s) if s.names_stay() => (Names::in_english(&s.source), s.from),
            Some(s) if s.names_can_be_judged() => (self.names.fitting(s.foreign()).candidates(&s.source, s.from), s.from),
            Some(s) => (vec![], s.from),
            None => (vec![], Lang::He),
        }
    }
    /// `unknown` are the candidates that the dictionary does not have, `odd` the capitalised words of the
    /// translation that the English one does not.
    pub fn check_names(&mut self, unknown: &[String], odd: &[String]) {
        let Some(s) = self.subject.as_ref().filter(|_| self.phase == Phase::Ready) else { return };
        if s.names_stay() {
            // A plural or a possessive ending may go, so the name itself is enough.
            let gone = unknown.iter().find(|w| !self.output.contains(w.trim_end_matches("'s").trim_end_matches("’s")));
            self.unsure = gone.map(|w| Unsure { word: w.clone(), became: String::new(), at: None });
        } else if s.names_can_be_judged() {
            self.unsure = self.names.fitting(s.foreign()).unsure(&s.source, &self.output, s.from, unknown, odd);
        }
    }
    pub fn target(&self) -> Option<Lang> {
        self.subject.as_ref().map(|s| s.to)
    }
    /// Whether the replace shortcut has something to do now or in a moment. Otherwise other apps may
    /// have its keys.
    pub fn wants_approval(&self) -> bool {
        self.live && matches!(self.phase, Phase::Waiting | Phase::Streaming | Phase::Ready) && self.subject.as_ref().is_some_and(|s| s.replaceable)
    }
    pub fn replaceable(&self) -> bool {
        self.subject.as_ref().is_some_and(|s| s.replaceable) && !self.broken()
    }

    pub fn set_live(&mut self, live: bool) -> Vec<Action> {
        self.live = live;
        self.reset()
    }

    /// Not worth translating as it is, so show nothing until it changes.
    pub fn hold(&mut self) {
        self.ticket += 1;
        self.output.clear();
        self.phase = Phase::Hidden;
    }

    /// Restart from scratch, for example after the target language changed.
    pub fn reset(&mut self) -> Vec<Action> {
        self.ticket += 1;
        self.subject = None;
        self.started = false;
        self.output.clear();
        self.phase = Phase::Hidden;
        vec![Action::Cancel]
    }

    fn subject_of(&self, focus: &Focus) -> Option<Subject> {
        let Focus::Field(f) = focus else { return None };
        let range = if f.selection.len > 0 {
            f.selection
        } else if f.editable {
            paragraph_at(&f.text, f.selection.start)?
        } else {
            return None;
        };
        let source = slice(&f.text, range)?.to_string();
        // Text in another language is only for reading, and only when it was selected on purpose.
        if f.selection.len == 0 {
            let own = match self.mine {
                Lang::He => source.chars().any(|c| ('א'..='ת').contains(&c)),
                _ => !f.code_app && abroad::english(&speech::words_only(&source)) && speech::typed_english(&f.text, range),
            };
            if !own {
                return None;
            }
        }
        let language = match (f.code_app, f.selection.len > 0) {
            (true, false) => false,
            (true, true) => speech::surely_language(&source),
            (false, true) => speech::is_language(&source) && (source.contains('\n') || !speech::inside_code(&f.text, range)),
            (false, false) => speech::is_language(&source) && !speech::inside_code(&f.text, range),
        };
        if !language {
            return None;
        }
        // Names of functions and files say nothing about the language of the message.
        let start: String = source.chars().take(MAX_CHARS).collect();
        let hebrew = is_hebrew(&speech::words_only(&start))?;
        if let Some(last) = &self.last {
            if last.field == f.id && same_text(&f.text, &last.after) {
                return None;
            }
        }
        let from = match hebrew {
            true => Lang::He,
            // What is typed was found to be English above.
            false if self.mine == Lang::En && f.selection.len == 0 => Lang::En,
            false => abroad::source(&speech::words_only(&start), self.foreign),
        };
        let to = if from == self.mine { self.foreign } else { self.mine };
        Some(Subject {
            field: f.id,
            range,
            source,
            from,
            to,
            // Both directions, but only where the person can type.
            replaceable: f.editable,
        })
    }

    pub fn tick(&mut self, now: u64, focus: &Focus) -> Vec<Action> {
        if !self.live {
            return vec![];
        }
        let next = self.subject_of(focus);
        if next.is_none() {
            return if self.subject.is_some() { self.reset() } else { vec![] };
        }
        let mut actions = vec![];
        if next != self.subject {
            self.ticket += 1;
            // Text moved but did not change (typing in an earlier paragraph): still a new job,
            // because the range to replace is different.
            self.subject = next;
            self.changed_at = now;
            self.started = false;
            self.phase = Phase::Waiting;
            actions.push(Action::Cancel);
        }
        if !self.started && now.saturating_sub(self.changed_at) >= self.debounce_ms {
            self.started = true;
            let s = self.subject.as_ref().unwrap();
            if s.source.chars().count() > MAX_CHARS {
                self.output.clear();
                self.phase = Phase::Failed(Problem::TooLong);
            } else {
                actions.push(Action::Translate(Job {
                    ticket: self.ticket,
                    text: s.source.clone(),
                    from: s.from,
                    to: s.to,
                    tone: self.tone,
                    plain: false,
                }));
            }
        }
        actions
    }

    fn current(&self, ticket: u64) -> bool {
        self.live && self.started && ticket == self.ticket
    }

    /// `text` is the whole translation so far.
    pub fn partial(&mut self, ticket: u64, text: &str) -> bool {
        if !self.current(ticket) || text.trim().is_empty() {
            return false;
        }
        self.output = text.trim().to_string();
        self.phase = Phase::Streaming;
        true
    }

    pub fn finished(&mut self, ticket: u64, result: Result<String, Problem>) -> bool {
        if !self.current(ticket) {
            return false;
        }
        match result {
            // Not shown and not written anywhere. The next letter asks again.
            Ok(t) if self.subject.as_ref().is_some_and(|s| extra::added(&s.source, &t, s.from, s.to, &self.names.fitting(s.foreign()))) => self.hold(),
            Ok(t) if !t.trim().is_empty() => {
                self.output = t.trim().to_string();
                self.broken = self.subject.as_ref().is_some_and(|s| !speech::intact(&s.source, &self.output));
                if let Some(s) = &self.subject {
                    let names = self.names.fitting(s.foreign());
                    let output = names.hidden(&s.source, &self.output);
                    self.doubt = facts::doubt(&s.source, if s.hebrew() { &output } else { &self.output }, s.from, s.to);
                    // In other letters a name may rightly be written another way.
                    self.lost = s.foreign().latin() && (s.hebrew() || s.to.latin()) && names.lost(&s.source, &self.output, s.from) || !s.hebrew() && s.from == Lang::En && names.missing(&s.source, &self.output);
                }
                self.unsure = None;
                self.phase = Phase::Ready;
            }
            Ok(_) => self.fail(Problem::EngineFailed),
            Err(p) => self.fail(p),
        }
        true
    }

    fn fail(&mut self, p: Problem) {
        self.output.clear();
        self.phase = Phase::Failed(p);
    }

    /// `focus` must be read at the moment of the key press, not reused from the last tick.
    pub fn approve(&self, focus: &Focus) -> Result<Replacement, Refusal> {
        let Some(s) = self.subject.as_ref().filter(|_| self.phase == Phase::Ready) else {
            return Err(Refusal::NothingReady);
        };
        if !s.replaceable {
            return Err(Refusal::ReadOnly);
        }
        if self.broken {
            return Err(Refusal::CodeChanged);
        }
        let Focus::Field(f) = focus else { return Err(Refusal::FieldChanged) };
        // Asks again whether this is language, with whatever is around it now.
        if self.subject_of(focus).as_ref() != Some(s) {
            return Err(Refusal::FieldChanged);
        }
        let after = splice(&f.text, s.range, &self.output).ok_or(Refusal::FieldChanged)?;
        Ok(Replacement {
            field: f.id,
            range: s.range,
            before: f.text.clone(),
            with: self.output.clone(),
            after,
        })
    }

    /// Call only once the field was read back and holds the new text.
    pub fn replaced(&mut self, done: Replacement) -> Vec<Action> {
        self.last = Some(done);
        self.reset()
    }

    /// Puts the original back, if the field still holds exactly what was written.
    pub fn restore(&self, focus: &Focus) -> Result<Replacement, Refusal> {
        let last = self.last.as_ref().ok_or(Refusal::NothingReady)?;
        match focus {
            Focus::Field(f) if f.id == last.field && same_text(&f.text, &last.after) => Ok(Replacement {
                field: f.id,
                range: Range { start: last.range.start, len: len16(&last.with) },
                before: f.text.clone(),
                with: slice(&last.before, last.range).ok_or(Refusal::FieldChanged)?.to_string(),
                after: last.before.clone(),
            }),
            _ => Err(Refusal::FieldChanged),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str) -> Focus {
        at(1, text, Range { start: len16(text), len: 0 }, true)
    }
    fn at(id: u64, text: &str, selection: Range, editable: bool) -> Focus {
        Focus::Field(Field { id, text: text.into(), selection, editable, code_app: false, bounds: Rect::default() })
    }
    fn live() -> Controller {
        let mut c = Controller::new(Lang::En, 350);
        c.set_live(true);
        c
    }
    fn job(actions: Vec<Action>) -> Option<Job> {
        actions.into_iter().find_map(|a| match a {
            Action::Translate(j) => Some(j),
            _ => None,
        })
    }
    fn ready(c: &mut Controller, f: &Focus, out: &str) -> Job {
        c.tick(0, f);
        let j = job(c.tick(350, f)).expect("job");
        assert!(c.finished(j.ticket, Ok(out.into())));
        j
    }

    #[test]
    fn waits_for_a_pause_and_starts_once() {
        let mut c = live();
        assert!(job(c.tick(0, &field("מה"))).is_none());
        assert!(job(c.tick(300, &field("מה קורה"))).is_none());
        assert!(job(c.tick(600, &field("מה קורה"))).is_none());
        let j = job(c.tick(650, &field("מה קורה"))).unwrap();
        assert_eq!((j.text.as_str(), j.from, j.to), ("מה קורה", Lang::He, Lang::En));
        assert!(job(c.tick(5000, &field("מה קורה"))).is_none());
    }

    #[test]
    fn late_results_never_overwrite_newer_ones() {
        let mut c = live();
        c.tick(0, &field("אני בא"));
        let old = job(c.tick(400, &field("אני בא"))).unwrap();
        assert!(c.partial(old.ticket, "I'm"));
        assert!(c.tick(500, &field("אני בא מחר")).contains(&Action::Cancel));
        assert!(!c.partial(old.ticket, "I'm coming"));
        assert!(!c.finished(old.ticket, Ok("I'm coming".into())));
        assert_eq!(c.approve(&field("אני בא מחר")), Err(Refusal::NothingReady));
        let new = job(c.tick(900, &field("אני בא מחר"))).unwrap();
        assert!(c.finished(new.ticket, Ok("I'm coming tomorrow".into())));
        assert!(!c.finished(old.ticket, Ok("I'm coming".into())));
        assert_eq!(c.output(), "I'm coming tomorrow");
    }

    #[test]
    fn a_half_finished_translation_cannot_be_approved() {
        let mut c = live();
        let f = field("נתראה מחר בבוקר");
        c.tick(0, &f);
        let j = job(c.tick(350, &f)).unwrap();
        c.partial(j.ticket, "See you");
        assert_eq!(c.approve(&f), Err(Refusal::NothingReady));
    }

    #[test]
    fn a_made_up_translation_is_never_shown_or_written() {
        let mut c = live();
        let f = field("היי שלו");
        ready(&mut c, &f, "Hi Shlomo, could you please send me the invoice?");
        assert!(*c.phase() == Phase::Hidden && c.output().is_empty() && !c.wants_approval());
        assert_eq!(c.approve(&f), Err(Refusal::NothingReady));
        assert!(c.tick(2000, &f).is_empty());
        let f = field("היי שלומי");
        c.tick(2100, &f);
        let j = job(c.tick(2500, &f)).unwrap();
        assert!(c.finished(j.ticket, Ok("Hi Shlomi".into())) && c.approve(&f).is_ok());
    }

    #[test]
    fn held_text_shows_nothing_until_it_changes() {
        let mut c = live();
        let f = field("טםו גם מםא");
        c.tick(0, &f);
        let j = job(c.tick(350, &f)).unwrap();
        c.hold();
        assert!(*c.phase() == Phase::Hidden && !c.finished(j.ticket, Ok("x".into())) && c.tick(900, &f).is_empty());
        assert!(c.approve(&f).is_err());
        let f = field("שלום מה קורה");
        c.tick(1000, &f);
        assert!(job(c.tick(1400, &f)).is_some());
    }
    #[test]
    fn replaces_only_the_current_paragraph() {
        let mut c = live();
        let text = "Hi Dana,\nתודה על העזרה\n> quoted";
        let f = at(1, text, Range { start: 12, len: 0 }, true);
        ready(&mut c, &f, "Thanks for the help");
        let r = c.approve(&f).unwrap();
        assert_eq!(r.after, "Hi Dana,\nThanks for the help\n> quoted");
        assert_eq!(r.before, text);
    }

    #[test]
    fn refuses_when_the_text_or_field_changed() {
        let mut c = live();
        let f = field("תודה רבה");
        ready(&mut c, &f, "Thank you");
        assert_eq!(c.approve(&field("תודה רבה לך")), Err(Refusal::FieldChanged));
        let other = at(2, "תודה רבה", Range { start: 8, len: 0 }, true);
        assert_eq!(c.approve(&other), Err(Refusal::FieldChanged));
        assert_eq!(c.approve(&Focus::None), Err(Refusal::FieldChanged));
        assert!(c.approve(&f).is_ok());
    }

    #[test]
    fn a_selected_reply_is_shown_in_hebrew_and_never_replaced() {
        let mut c = live();
        let text = "The food was awful";
        let f = at(9, text, Range { start: 0, len: len16(text) }, false);
        let j = ready(&mut c, &f, "האוכל היה על הפנים");
        assert_eq!((j.from, j.to), (Lang::En, Lang::He));
        assert_eq!(c.approve(&f), Err(Refusal::ReadOnly));
        assert!(!c.replaceable());
        // The same text without a selection is nobody's business.
        let mut c = live();
        assert!(c.tick(0, &at(9, text, Range::default(), false)).is_empty());
        assert_eq!(c.phase(), &Phase::Hidden);
    }

    #[test]
    fn does_not_translate_its_own_output_back_and_can_restore() {
        let mut c = live();
        let f = field("בוקר טוב");
        ready(&mut c, &f, "Good morning");
        let r = c.approve(&f).unwrap();
        c.replaced(r);
        let now = field("Good morning");
        assert!(job(c.tick(2000, &now)).is_none());
        assert!(job(c.tick(3000, &now)).is_none());
        assert_eq!(c.restore(&now).unwrap().after, "בוקר טוב");
        assert_eq!(c.restore(&field("Good morning!")), Err(Refusal::FieldChanged));
    }

    #[test]
    fn english_needs_a_selection() {
        let mut c = live();
        let typed = field("Good morning");
        assert!(c.tick(0, &typed).is_empty() && c.tick(900, &typed).is_empty());
        let f = at(1, "Good morning", Range { start: 0, len: 12 }, true);
        let j = ready(&mut c, &f, "בוקר טוב");
        assert_eq!((j.from, j.to), (Lang::En, Lang::He));
        assert_eq!(c.approve(&f).unwrap().after, "בוקר טוב");
        assert_eq!(c.approve(&typed), Err(Refusal::FieldChanged));
    }

    #[test]
    fn code_is_never_shown_or_replaced() {
        let line = "and p.tags ? 'sale') as products_on_sale";
        let query = format!("select s.id,\n  -- מוצרים במבצע\n  count(*) filter (where p.kind = 'web'\n  {line}\nfrom shops s\njoin products p on p.shop_id = s.id\nwhere s.city = 'חיפה'\n  and s.note = 'לא פעיל'\norder by s.id;");
        let mut lines: Vec<&str> = query.lines().map(str::trim).collect();
        lines.extend(["left join orders o on o.user_id = u.id", "group by city", "u.name,", "const x = items.filter(Boolean)", "} else {", "for i in range(10):", "elif x > 3:", "padding: 0 12px;", "replicas: 3", "- name: build", "for f in *.txt; do", "echo \"$HOME\" | wc -l", "case when paid then 1 else 0 end as paid_count"]);
        for l in &lines {
            for f in [field(l), at(1, l, Range { start: 0, len: len16(l) }, true)] {
                let mut c = live();
                assert!(c.tick(0, &f).is_empty() && c.tick(900, &f).is_empty(), "{l}");
                assert_eq!(c.approve(&f), Err(Refusal::NothingReady));
            }
        }
        // Every place in the whole query, with the caret there.
        for caret in 0..=len16(&query) {
            let mut c = live();
            assert!(c.tick(0, &at(1, &query, Range { start: caret, len: 0 }, true)).is_empty(), "{caret}");
        }
    }

    #[test]
    fn text_that_turned_into_code_is_not_replaced() {
        let mut c = live();
        let msg = "מוצרים במבצע";
        ready(&mut c, &field(msg), "Products on sale");
        let now = format!("/* {msg}");
        assert_eq!(c.approve(&field(&now)), Err(Refusal::FieldChanged));
        let around = format!("/*\n{msg}\n*/");
        assert_eq!(c.approve(&at(1, &around, Range { start: 5, len: 0 }, true)), Err(Refusal::FieldChanged));
    }

    #[test]
    fn a_changed_weekday_raises_doubt_but_does_not_block() {
        let mut c = live();
        let f = field("נפגש ביום חמישי");
        ready(&mut c, &f, "See you on Friday");
        assert!(c.doubt() && c.approve(&f).is_ok());
        let f = field("נפגש ביום שלישי");
        ready(&mut c, &f, "See you on Tuesday");
        assert!(!c.doubt());
    }

    #[test]
    fn code_is_left_alone() {
        let mut c = live();
        for t in ["const a = await load();", "git push origin main", "/Users/dana/a.txt", "// טוען משתמשים"] {
            assert!(c.tick(0, &field(t)).is_empty() && c.tick(900, &field(t)).is_empty(), "{t}");
            assert_eq!(c.phase(), &Phase::Hidden);
        }
        // Moving from a message to code hides the panel.
        c.tick(1000, &field("מה קורה"));
        assert_eq!(c.tick(1100, &field("npm install")), vec![Action::Cancel]);
    }

    #[test]
    fn editors_and_terminals_show_only_selected_language() {
        let text = "הפונקציה לא עובדת";
        let inside = |selection| match at(1, text, selection, true) {
            Focus::Field(f) => Focus::Field(Field { code_app: true, ..f }),
            f => f,
        };
        let mut c = live();
        assert!(c.tick(0, &inside(Range { start: 3, len: 0 })).is_empty());
        assert!(!c.tick(0, &inside(Range { start: 0, len: len16(text) })).is_empty());
    }

    #[test]
    fn changed_code_cannot_be_approved() {
        let mut c = live();
        let f = field("למה getUserName מחזיר null?");
        let j = ready(&mut c, &f, "Why does get user name return null?");
        assert_eq!((j.from, j.to), (Lang::He, Lang::En));
        assert!(c.broken() && !c.replaceable());
        assert_eq!(c.approve(&f), Err(Refusal::CodeChanged));
        let f = field("למה getUserName מחזיר 0?");
        ready(&mut c, &f, "Why does getUserName return 0?");
        assert!(!c.broken() && c.approve(&f).is_ok());
    }

    #[test]
    fn a_doubtful_name_is_marked_and_can_still_be_approved() {
        let mut c = live();
        let f = field("אנחנו עובדים במנדיי");
        ready(&mut c, &f, "We work in Mandalay");
        assert!(c.name_doubt() && c.approve(&f).is_ok());
        ready(&mut c, &field("עברנו לקרסרו"), "We moved to Carsero");
        assert!(!c.name_doubt());
        c.check_names(&["לקרסרו".into()], &[]);
        assert_eq!(c.unsure().unwrap().at, Some((12, 7)));
        // The product is not the day.
        ready(&mut c, &field("עברנו למנדיי"), "We moved to monday");
        assert!(!c.doubt() && !c.name_doubt());
    }

    #[test]
    fn off_means_off() {
        let mut c = live();
        let f = field("שלום");
        c.tick(0, &f);
        let j = job(c.tick(400, &f)).unwrap();
        c.set_live(false);
        assert!(!c.finished(j.ticket, Ok("Hello".into())));
        assert!(c.tick(9000, &f).is_empty());
        assert_eq!(c.phase(), &Phase::Hidden);
    }

    #[test]
    fn losing_focus_hides_and_long_text_is_refused() {
        let mut c = live();
        c.tick(0, &field("שלום"));
        assert_eq!(c.tick(10, &Focus::None), vec![Action::Cancel]);
        assert_eq!(c.phase(), &Phase::Hidden);
        let long = field(&"א".repeat(MAX_CHARS + 1));
        c.tick(20, &long);
        assert!(job(c.tick(400, &long)).is_none());
        assert_eq!(c.phase(), &Phase::Failed(Problem::TooLong));
    }

    fn from_english(foreign: Lang) -> Controller {
        let mut c = Controller::new(foreign, 350);
        c.mine = Lang::En;
        c.set_live(true);
        c
    }

    #[test]
    fn writing_in_english() {
        let mut c = from_english(Lang::Es);
        let text = "See you on Monday at 3pm";
        let f = field(text);
        let j = ready(&mut c, &f, "Nos vemos el lunes a las 15:00");
        assert_eq!((j.from, j.to, j.text.as_str()), (Lang::En, Lang::Es, text));
        assert!(c.replaceable() && !c.doubt() && c.approve(&f).is_ok());
        // What was sent and what came back, selected.
        for (text, from, to) in [("Nos vemos el lunes, ¿qué tal?", Lang::Es, Lang::En), ("נתראה ביום שני, מה שלומך?", Lang::He, Lang::En), ("See you on Monday, how are you?", Lang::En, Lang::Es)] {
            let mut c = from_english(Lang::Es);
            let f = at(2, text, Range { start: 0, len: len16(text) }, false);
            c.tick(0, &f);
            let j = job(c.tick(400, &f)).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((j.from, j.to), (from, to), "{text}");
        }
        // Typed in another language: that is not what the person writes.
        for text in ["Nos vemos el lunes, ¿qué tal?", "נתראה ביום שני, מה שלומך?", "select name from users where", "git push origin main", "Dan Levi"] {
            let mut c = from_english(Lang::Es);
            c.tick(0, &field(text));
            assert!(job(c.tick(400, &field(text))).is_none(), "{text}");
        }
        // For someone who writes in Hebrew nothing changed.
        let mut c = live();
        c.tick(0, &field("See you on Monday"));
        assert!(job(c.tick(400, &field("See you on Monday"))).is_none());
    }

    #[test]
    fn a_slip_from_english_is_noticed() {
        let mut c = from_english(Lang::Es);
        ready(&mut c, &field("See you on Monday at 3pm"), "Nos vemos el martes a las 3");
        assert!(c.doubt());
        let mut c = from_english(Lang::Es);
        ready(&mut c, &field("Please ask Yaron about the invoice"), "Pregúntale a Aarón por la factura");
        assert_eq!(c.candidates().0, ["Yaron"]);
        c.check_names(&["Yaron".into()], &[]);
        assert!(c.name_doubt());
        // Code inside a message stays, or it cannot be used.
        let mut c = from_english(Lang::De);
        let f = field("Can you rename user_id to account_id please?");
        ready(&mut c, &f, "Kannst du Benutzer-ID bitte in account_id umbenennen?");
        assert!(c.broken() && matches!(c.approve(&f), Err(Refusal::CodeChanged)));
    }

    #[test]
    fn a_message_that_became_a_query_is_not_replaced() {
        let mut c = from_english(Lang::Es);
        ready(&mut c, &field("Select the one you like"), "Elige el que más te guste");
        let now = field("select name from users where id = 5");
        assert!(c.approve(&now).is_err());
        let Focus::Field(mut f) = field("Can you check the order and tell me?") else { unreachable!() };
        f.code_app = true;
        let f = Focus::Field(f);
        c.tick(1000, &f);
        assert!(job(c.tick(2000, &f)).is_none());
    }
}
