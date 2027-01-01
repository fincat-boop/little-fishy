#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod platform;
mod server;

use panel_core::controller::{Action, Controller, Focus, Job, Phase, Problem, Refusal, Replacement};
use panel_core::help;
use panel_core::engine::Tone;
use panel_core::lang::Lang;
use panel_core::layout::{self, NoChange, To};
use panel_core::names::Names;
use panel_core::place::{anchor, fixed, follow, Anchor, Rect, MAX};
use panel_core::model::{self, Failure, Stage, GEMMA};
use panel_core::shortcut;
use platform::{Correction, KeyboardState, Native, Platform, Written};
use serde::{Deserialize, Serialize};
use server::Server;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const POLL: Duration = Duration::from_millis(100);
const DEBOUNCE_MS: u64 = 350;
const NOTE_MS: u64 = 1600;
const MAC: bool = cfg!(target_os = "macos");

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    target: String,
    /// "professional" or "casual".
    tone: String,
    toggle: String,
    approve: String,
    /// Fixing text typed on the wrong keyboard layout.
    correct: bool,
    /// Also by itself, after `words` words in a row.
    auto: bool,
    words: usize,
    /// The two layouts, when more than one pair is installed.
    pair: Option<String>,
    fix: String,
    undo: String,
    /// The person's own names: in Hebrew, and how each appears in English.
    names: Vec<(String, String)>,
    /// Where the person dragged the panel. `None` follows the field.
    spot: Option<Anchor>,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            target: "en".into(),
            tone: "professional".into(),
            toggle: shortcut::DEFAULT_TOGGLE.into(),
            approve: shortcut::DEFAULT_APPROVE.into(),
            correct: true,
            auto: true,
            words: layout::DEFAULT_WORDS,
            pair: None,
            fix: shortcut::DEFAULT_FIX.into(),
            undo: shortcut::DEFAULT_UNDO.into(),
            names: vec![],
            spot: None,
        }
    }
}

impl Settings {
    /// A saved language may be one that is not offered.
    fn foreign(&self) -> Lang {
        Lang::OFFERED.iter().map(|l| l.0).find(|l| l.code() == self.target).unwrap_or(Lang::En)
    }
    fn correction(&self) -> Correction {
        Correction {
            on: self.correct,
            auto: self.auto,
            words: self.words,
            pair: self.pair.clone(),
            undo: shortcut::Shortcut::parse(&self.undo, MAC),
        }
    }
    fn shortcut(&mut self, which: &str) -> Option<&mut String> {
        Some(match which {
            "toggle" => &mut self.toggle,
            "approve" => &mut self.approve,
            "fix" => &mut self.fix,
            "undo" => &mut self.undo,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy)]
enum Bound {
    Toggle,
    Approve,
    Fix,
}

enum Msg {
    Toggle,
    Approve,
    /// Fix the layout now, and take that back.
    Fix,
    UndoFix,
    /// The settings for layout correction changed.
    Correction,
    Restore,
    Dismiss,
    Dropped(Rect),
    Follow,
    Target(Lang),
    Tone(Tone),
    Names(Names),
    Partial(u64, String),
    Done(u64, Result<String, Problem>),
}

struct Shared {
    settings: Mutex<Settings>,
    file: PathBuf,
    tx: Sender<Msg>,
    server: Arc<Server>,
    /// Where a downloaded model goes.
    models: PathBuf,
    install: Mutex<Install>,
    stop_install: AtomicBool,
    size: Mutex<(f64, f64)>,
    /// While a shortcut is being recorded, fishy's own shortcuts are off.
    recording: AtomicBool,
    /// The last word that may be a name the engine guessed, and what it became. In memory only.
    guess: Mutex<Option<(String, String)>>,
    /// The person chose to teach it, so the settings should put the cursor there.
    teach: AtomicBool,
    teach_item: MenuItem<tauri::Wry>,
    auto_item: CheckMenuItem<tauri::Wry>,
    keyboard: Mutex<KeyboardState>,
    live: AtomicBool,
}
impl Shared {
    fn use_correction(&self, next: Settings) -> Result<(), String> {
        let auto = next.correct && next.auto;
        let saved = self.save(next);
        let s = self.settings.lock().unwrap();
        let _ = self.auto_item.set_checked(if saved.is_ok() { auto } else { s.correct && s.auto });
        let _ = self.tx.send(Msg::Correction);
        saved
    }
    /// The separate app holds this same shortcut, and both would answer it.
    fn other(&self) -> bool {
        self.keyboard.lock().unwrap().other_running
    }
    fn save(&self, next: Settings) -> Result<(), String> {
        // Through a second file, so that a full disk or a crash never leaves half a file.
        let new = self.file.with_extension("new");
        let write = || std::fs::write(&new, serde_json::to_vec_pretty(&next)?).and_then(|()| std::fs::rename(&new, &self.file));
        write().map_err(|_| "ההגדרות לא נשמרו. בדקו שיש מקום פנוי בדיסק.")?;
        *self.settings.lock().unwrap() = next;
        Ok(())
    }
}

#[derive(Clone, Serialize, PartialEq)]
struct View {
    phase: &'static str,
    text: String,
    note: Option<&'static str>,
    rtl: bool,
    replaceable: bool,
    approve: String,
    /// The doubtful name in the text, in UTF-16 units.
    mark: Option<(usize, usize)>,
    fresh: bool,
}

fn main() {
    #[cfg(all(target_os = "macos", debug_assertions))]
    if std::env::args().any(|a| a == "--keyboard-check") {
        return platform::check::run();
    }
    // Two at once would correct and translate everything twice.
    if platform::already_running() {
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![panel_size, setup_state, save_target, save_tone, save_correction, toggle_live, record, save_shortcut, reset_shortcuts, add_name, remove_name, open_accessibility, open_page, get_model, stop_model])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let file = dir.join("settings.json");
            // Early versions kept the same files under another name. They are read and never changed.
            let earlier = dir.with_file_name(platform::EARLIER);
            let read = |f: PathBuf| std::fs::read(f).ok().and_then(|b| serde_json::from_slice::<Settings>(&b).ok());
            let settings = read(file.clone()).or_else(|| read(earlier.join("settings.json"))).unwrap_or_default();
            let models = dir.join("models");
            let server = Arc::new(Server::new(app.path().resource_dir().ok(), vec![models.clone(), earlier.join("models")]));
            server.keep();
            let (tx, rx) = channel();

            build_windows(app.handle(), tx.clone())?;
            let (teach_item, auto_item) = build_tray(app.handle(), tx.clone(), settings.correct && settings.auto)?;
            let bound = bind_shortcuts(app.handle(), &settings, false, &tx);
            let (foreign, tone) = (settings.foreign(), Tone::from_name(&settings.tone));
            let names = Names::new(&settings.names);
            app.manage(Shared {
                settings: Mutex::new(settings),
                file,
                tx: tx.clone(),
                server: server.clone(),
                models,
                install: Mutex::default(),
                stop_install: AtomicBool::new(false),
                size: Mutex::new((160.0, 44.0)),
                recording: AtomicBool::new(false),
                guess: Mutex::new(None),
                teach: AtomicBool::new(false),
                teach_item,
                auto_item,
                keyboard: Mutex::default(),
                live: AtomicBool::new(false),
            });
            let no_model = server.model().is_none();
            let handle = app.handle().clone();
            std::thread::spawn(move || run(handle, foreign, tone, names, server, tx, rx));
            if bound.is_err() || no_model || !Native::new().trusted() {
                open_setup(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("could not start")
        .run(|app, event| match event {
            // Closing the setup window leaves the menu bar app running.
            tauri::RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            // The menu bar icon can end up behind the notch, so opening the app again is another way in.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => open_setup(app),
            tauri::RunEvent::Exit => {
                let shared = app.state::<Shared>();
                shared.stop_install.store(true, Ordering::Relaxed);
                shared.server.stop();
            }
            _ => {}
        });
}

fn build_windows(app: &AppHandle, tx: Sender<Msg>) -> tauri::Result<()> {
    let panel = WebviewWindowBuilder::new(app, "panel", WebviewUrl::App("panel.html".into()))
        .title("fishy")
        .inner_size(160.0, 44.0)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .on_navigation(own_page)
        .build()?;
    platform::prepare_panel(&panel, move |r| drop(tx.send(Msg::Dropped(r))));
    Ok(())
}

/// The windows show fishy's own two pages and nothing else.
fn own_page(url: &tauri::Url) -> bool {
    url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost")
}

fn open_setup(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("setup") {
        let _ = w.set_focus();
        return;
    }
    // Smaller screens get a shorter window, and the page scrolls.
    let height = app.primary_monitor().ok().flatten().map_or(812.0, |m| (m.work_area().size.height as f64 / m.scale_factor() - 40.0).clamp(400.0, 812.0));
    if let Ok(w) = WebviewWindowBuilder::new(app, "setup", WebviewUrl::App("setup.html".into()))
        .title("fishy")
        .inner_size(860.0, height)
        .resizable(false)
        .on_navigation(own_page)
        .build()
    {
        let handle = app.clone();
        // Also covers a page that is gone before it could say that recording ended.
        w.on_window_event(move |e| {
            if matches!(e, tauri::WindowEvent::Focused(false) | tauri::WindowEvent::Destroyed) {
                stop_recording(&handle);
            }
        });
        let _ = w.set_focus();
    }
}

fn build_tray(app: &AppHandle, tx: Sender<Msg>, auto: bool) -> tauri::Result<(MenuItem<tauri::Wry>, CheckMenuItem<tauri::Wry>)> {
    let auto = CheckMenuItem::with_id(app, "auto", "תיקון שפת מקלדת אוטומטי", true, auto, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "הפעלה או כיבוי של התרגום", true, None::<&str>)?;
    let restore = MenuItem::with_id(app, "restore", "החזרת הטקסט המקורי", true, None::<&str>)?;
    let follow = MenuItem::with_id(app, "follow", "החזרת החלונית ליד הטקסט", true, None::<&str>)?;
    let teach = MenuItem::with_id(app, "teach", "תיקון שם", false, None::<&str>)?;
    let setup = MenuItem::with_id(app, "setup", "הגדרות", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "יציאה", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle, &auto, &restore, &teach, &follow, &setup, &quit])?;
    tauri::tray::TrayIconBuilder::with_id("tray")
        .icon_templated(tauri::include_image!("icons/tray.png"))
        .menu(&menu)
        .on_menu_event(move |app, e| match e.id().as_ref() {
            "toggle" => drop(tx.send(Msg::Toggle)),
            "restore" => drop(tx.send(Msg::Restore)),
            "follow" => drop(tx.send(Msg::Follow)),
            "teach" => {
                app.state::<Shared>().teach.store(true, Ordering::Relaxed);
                open_setup(app);
            }
            "auto" => {
                let shared = app.state::<Shared>();
                let s = shared.settings.lock().unwrap().clone();
                let on = !(s.correct && s.auto);
                let _ = shared.use_correction(Settings { correct: s.correct || on, auto: on, ..s });
            }
            "setup" => open_setup(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok((teach, auto))
}

fn bind_shortcuts(app: &AppHandle, s: &Settings, other: bool, tx: &Sender<Msg>) -> Result<(), String> {
    let keys = app.global_shortcut();
    keys.unregister_all().map_err(|e| e.to_string())?;
    let mut all = vec![(&s.toggle, Bound::Toggle), (&s.approve, Bound::Approve)];
    let theirs = shortcut::label(&s.fix, MAC) == shortcut::label(shortcut::DEFAULT_FIX, MAC);
    if s.correct && !(other && theirs) {
        all.push((&s.fix, Bound::Fix));
    }
    // The replace shortcut is tried here too, to say so if it is taken. `hold_approve` lets it go.
    all.into_iter().try_for_each(|(combo, what)| bind(app, combo, what, tx))
}

fn bind(app: &AppHandle, combo: &str, what: Bound, tx: &Sender<Msg>) -> Result<(), String> {
    let tx = tx.clone();
    let down = AtomicBool::new(false);
    // On release: by then the app underneath no longer sees the shortcut's own key. A release alone
    // does not count, because a shortcut is recorded and bound while its keys are still held.
    let bound = app.global_shortcut().on_shortcut(combo, move |_, _, e| match e.state {
        ShortcutState::Pressed => down.store(true, Ordering::Relaxed),
        ShortcutState::Released if down.swap(false, Ordering::Relaxed) => {
            let _ = tx.send(match what {
                Bound::Toggle => Msg::Toggle,
                Bound::Approve => Msg::Approve,
                Bound::Fix => Msg::Fix,
            });
        }
        ShortcutState::Released => {}
    });
    bound.map_err(|_| {
        let name = shortcut::isolate(&shortcut::label(combo, MAC));
        format!("המחשב לא מאפשר את הקיצור {name}. כנראה הוא כבר תפוס. בחרו אחר.")
    })
}

/// A shortcut that is bound never reaches the app underneath. This one may be ⌘2, which moves between
/// tabs, so it is bound only while there is something to replace.
fn hold_approve(app: &AppHandle, on: bool, tx: &Sender<Msg>) {
    let shared = app.state::<Shared>();
    if shared.recording.load(Ordering::Relaxed) {
        return;
    }
    let combo = shared.settings.lock().unwrap().approve.clone();
    let keys = app.global_shortcut();
    match (on, keys.is_registered(combo.as_str())) {
        (true, false) => drop(bind(app, &combo, Bound::Approve, tx)),
        (false, true) => drop(keys.unregister(combo.as_str())),
        _ => {}
    }
}

fn stop_recording(app: &AppHandle) {
    let shared = app.state::<Shared>();
    if shared.recording.swap(false, Ordering::Relaxed) {
        let current = shared.settings.lock().unwrap().clone();
        let _ = bind_shortcuts(app, &current, shared.other(), &shared.tx);
    }
}

/// Binds and saves, or goes back to the shortcuts that worked.
fn use_shortcuts(app: &AppHandle, shared: &Shared, next: Settings) -> Result<(), String> {
    shared.recording.store(false, Ordering::Relaxed);
    let old = shared.settings.lock().unwrap().clone();
    let done = bind_shortcuts(app, &next, shared.other(), &shared.tx).and_then(|()| shared.save(next));
    if done.is_err() {
        let _ = bind_shortcuts(app, &old, shared.other(), &shared.tx);
    }
    let _ = shared.tx.send(Msg::Correction);
    done
}

/// Newest job wins. The engine runs on its own thread and is told to stop through the flag.
fn engine_thread(server: Arc<Server>, tx: Sender<Msg>) -> Sender<(Job, Names, Arc<AtomicBool>)> {
    let (jobs, inbox) = channel::<(Job, Names, Arc<AtomicBool>)>();
    std::thread::spawn(move || {
        while let Ok((job, names, cancel)) = inbox.recv() {
            if cancel.load(Ordering::Relaxed) {
                continue;
            }
            let ticket = job.ticket;
            let result = help::translate(&*server, &names, &job, &cancel, &mut |t| {
                let _ = tx.send(Msg::Partial(ticket, t.to_string()));
            });
            if let Some(r) = result {
                let _ = tx.send(Msg::Done(ticket, r));
            }
        }
    });
    jobs
}

fn run(app: AppHandle, foreign: Lang, tone: Tone, names: Names, server: Arc<Server>, tx: Sender<Msg>, rx: Receiver<Msg>) {
    let native = Native::new();
    let mut c = Controller::new(foreign, DEBOUNCE_MS);
    c.tone = tone;
    let jobs = engine_thread(server.clone(), tx.clone());
    c.names = names;
    let clock = Instant::now();
    let now = || clock.elapsed().as_millis() as u64;
    let mut cancel = Arc::new(AtomicBool::new(false));
    let mut bounds = Rect::default();
    let mut looked = Instant::now() - POLL;
    let mut checked = Instant::now();
    let mut escape = false;
    let mut shown: Option<Shown> = None;
    // A short message that stays up although the controller has moved on.
    let mut note: Option<(View, u64)> = None;
    let mut synced: Option<Instant> = None;
    // The last correction that the shortcut made, to put it back.
    let mut fixed: Option<(Replacement, To)> = None;

    loop {
        let mut acts = vec![];
        if synced.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
            synced = Some(Instant::now());
            sync_correction(&app, &tx);
            server.keep();
        }
        match rx.recv_timeout(POLL) {
            Ok(Msg::Toggle) => {
                note = None;
                acts.extend(c.set_live(!c.live));
                if let Some(tray) = app.tray_by_id("tray") {
                    let _ = tray.set_title(c.live.then_some("·"));
                }
            }
            // Escape hides the panel by turning live mode off, so it stays away until asked for.
            Ok(Msg::Dismiss) => {
                note = None;
                acts.extend(c.set_live(false));
                if let Some(tray) = app.tray_by_id("tray") {
                    let _ = tray.set_title(None::<&str>);
                }
            }
            Ok(Msg::Correction) => synced = None,
            Ok(Msg::Fix) => {
                let focus = native.focus();
                if let Focus::Field(f) = &focus {
                    bounds = f.bounds;
                }
                platform::writing(&app, true);
                let done = fix_layout(&app, &native);
                platform::writing(&app, false);
                match done {
                    Ok((r, to)) => {
                        platform::corrected(&app, to, r.is_some());
                        fixed = r.map(|r| (r, to));
                    }
                    Err(n) => note = matches!(focus, Focus::Field(_)).then(|| (say(n), now() + NOTE_MS)),
                }
            }
            Ok(Msg::UndoFix) => {
                if let Some((r, to)) = fixed.take() {
                    platform::writing(&app, true);
                    let done = match native.focus() {
                        Focus::Field(f) if f.id == r.field && panel_core::text::same_text(&f.text, &r.after) => native.replace(&Replacement { before: f.text.clone(), ..r }),
                        _ => Written::No,
                    };
                    platform::writing(&app, false);
                    match done {
                        Written::Yes => platform::corrected(&app, to.back(), false),
                        _ => note = Some((say("fieldChanged"), now() + NOTE_MS)),
                    }
                }
            }
            Ok(m @ (Msg::Dropped(_) | Msg::Follow)) => {
                let spot = match m {
                    Msg::Dropped(r) => app.get_webview_window("panel").map(|p| anchor(r, &screens(&p))),
                    _ => None,
                };
                let shared = app.state::<Shared>();
                let next = Settings { spot, ..shared.settings.lock().unwrap().clone() };
                let _ = shared.save(next);
            }
            Ok(Msg::Target(l)) => {
                c.foreign = l;
                acts.extend(c.reset());
            }
            Ok(Msg::Tone(t)) => {
                c.tone = t;
                acts.extend(c.reset());
            }
            Ok(Msg::Names(n)) => {
                c.names = n;
                acts.extend(c.reset());
            }
            Ok(Msg::Partial(t, s)) => drop(c.partial(t, &s)),
            Ok(Msg::Done(t, r)) => {
                if c.finished(t, r) {
                    check_names(&app, &mut c);
                }
            }
            Ok(m @ (Msg::Approve | Msg::Restore)) => {
                let approve = matches!(m, Msg::Approve);
                if approve && !c.live {
                    continue;
                }
                let before = view(&app, &c);
                platform::writing(&app, true);
                let focus = native.focus();
                let plan = if approve { c.approve(&focus) } else { c.restore(&focus) };
                let outcome = match plan {
                    Ok(r) => match native.replace(&r) {
                        Written::Yes => {
                            acts.extend(c.replaced(r));
                            Ok(())
                        }
                        Written::No => Err("writeFailed"),
                        Written::Unsure => Err("unsure"),
                    },
                    Err(Refusal::NothingReady) => Err("nothingReady"),
                    Err(Refusal::ReadOnly) => Err("readOnly"),
                    Err(Refusal::FieldChanged) => Err("fieldChanged"),
                    Err(Refusal::CodeChanged) => Err("codeChanged"),
                };
                platform::writing(&app, false);
                if let Some(mut v) = before {
                    match outcome {
                        Ok(()) => v.phase = "replaced",
                        Err(n) => v.note = Some(n),
                    }
                    note = Some((v, now() + NOTE_MS));
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }

        app.state::<Shared>().live.store(c.live, Ordering::Relaxed);
        // Streamed words arrive faster than the field needs to be read.
        if c.live && looked.elapsed() >= POLL {
            looked = Instant::now();
            let focus = native.focus();
            if let Focus::Field(f) = &focus {
                bounds = f.bounds;
            }
            acts.extend(c.tick(now(), &focus));
        }
        for a in acts {
            cancel.store(true, Ordering::Relaxed);
            if let Action::Translate(job) = a {
                // Typed on the wrong layout: first the correction, then a translation of what comes out.
                let correct = app.state::<Shared>().settings.lock().unwrap().correct;
                if correct && job.from == Lang::He && layout::wrong_layout(&job.text, |t, force| platform::convert(&app, t.into(), force)) {
                    c.hold();
                    continue;
                }
                cancel = Arc::new(AtomicBool::new(false));
                let _ = jobs.send((job, c.names.clone(), cancel.clone()));
            }
        }

        if note.as_ref().is_some_and(|(_, until)| now() > *until) {
            note = None;
        }
        let next = note.as_ref().map(|(v, _)| v.clone()).or_else(|| view(&app, &c));
        // Also while "replaced" shows: a second press must not do something else in the app underneath.
        hold_approve(&app, c.wants_approval() || note.is_some(), &tx);
        draw(&app, next, bounds, &mut shown);
        // Noticed only while the panel is up, and never taken from the app underneath.
        if shown.is_some() != escape {
            escape = shown.is_some();
            if let Some(p) = app.get_webview_window("panel") {
                let tx = tx.clone();
                platform::watch_escape(&p, escape.then_some(move || drop(tx.send(Msg::Dismiss))));
            }
        }
        if escape && checked.elapsed() > Duration::from_secs(1) {
            checked = Instant::now();
            if let Some(p) = app.get_webview_window("panel") {
                platform::keep_visible(&p);
            }
        }
    }
}

fn sync_correction(app: &AppHandle, tx: &Sender<Msg>) {
    let shared = app.state::<Shared>();
    let choice = shared.settings.lock().unwrap().correction();
    let tx = tx.clone();
    let Some(state) = platform::keep_correcting(app, choice, move || drop(tx.send(Msg::UndoFix))) else { return };
    let changed = std::mem::replace(&mut *shared.keyboard.lock().unwrap(), state.clone()).other_running != state.other_running;
    if changed && !shared.recording.load(Ordering::Relaxed) {
        let s = shared.settings.lock().unwrap().clone();
        let _ = bind_shortcuts(app, &s, state.other_running, &shared.tx);
    }
}

/// Corrects the selection, or the wrong words in the paragraph of the caret. With an answer, it can be put back.
fn fix_layout(app: &AppHandle, native: &Native) -> Result<(Option<Replacement>, To), &'static str> {
    let convert = |t: &str, force: bool| platform::convert(app, t.into(), force);
    let Focus::Field(f) = native.focus() else {
        let to = std::cell::Cell::new(None);
        let done = platform::change_by_copying(|t| {
            if t.lines().any(|l| panel_core::speech::code_line(l.trim())) {
                return None;
            }
            let (new, way) = convert(t, true)?;
            to.set(way);
            way.map(|_| new)
        });
        // The app that pasted it has its own undo.
        return match (done, to.get()) {
            (Some(true), Some(to)) => Ok((None, to)),
            _ => Err("fixNothing"),
        };
    };
    if !f.editable {
        return Err("readOnly");
    }
    let c = layout::change(&f, convert).map_err(|e| if e == NoChange::Code { "fixCode" } else { "fixNothing" })?;
    let back = c.back(&f);
    match native.replace(&Replacement { field: f.id, range: c.range, before: f.text, with: c.with, after: c.after }) {
        Written::Yes => Ok((back, c.to)),
        Written::No => Err("writeFailed"),
        Written::Unsure => Err("unsure"),
    }
}

/// A short message on the panel, also while translation is off.
fn say(note: &'static str) -> View {
    View { phase: "failed", text: String::new(), note: Some(note), rtl: true, replaceable: false, approve: String::new(), mark: None, fresh: true }
}

fn check_names(app: &AppHandle, c: &mut Controller) {
    let (words, from) = c.candidates();
    let unknown = platform::unknown_words(app, words, from.code());
    let odd = if from == Lang::He { platform::unknown_words(app, Names::capitals(c.output()), Lang::En.code()) } else { vec![] };
    c.check_names(&unknown, &odd);
    if let Some(u) = c.unsure().filter(|_| from == Lang::He) {
        let shared = app.state::<Shared>();
        let name = if u.word.is_empty() { &u.became } else { &u.word };
        let _ = shared.teach_item.set_text(format!("תיקון השם {}", shortcut::isolate(name)));
        let _ = shared.teach_item.set_enabled(true);
        *shared.guess.lock().unwrap() = Some((u.word.clone(), u.became.clone()));
    }
}

fn view(app: &AppHandle, c: &Controller) -> Option<View> {
    let to = c.target()?;
    let (phase, note) = match c.phase() {
        Phase::Hidden => return None,
        Phase::Waiting => ("waiting", None),
        Phase::Streaming => ("streaming", None),
        Phase::Ready => ("ready", match () {
            _ if c.broken() => Some("codeChanged"),
            _ if c.doubt() => Some("checkFacts"),
            _ => c.name_doubt().then_some("checkName"),
        }),
        Phase::Failed(Problem::TooLong) => ("failed", Some("tooLong")),
        Phase::Failed(Problem::EngineMissing) => ("failed", Some("engineMissing")),
        Phase::Failed(Problem::EngineFailed) => ("failed", Some("engineFailed")),
    };
    Some(View {
        phase,
        text: c.output().to_string(),
        note,
        rtl: to.rtl(),
        replaceable: c.replaceable(),
        approve: shortcut::label(&app.state::<Shared>().settings.lock().unwrap().approve, MAC),
        mark: c.unsure().and_then(|u| u.at),
        fresh: c.output().is_empty(),
    })
}

struct Shown {
    view: View,
    at: (f64, f64),
    size: (f64, f64),
}

fn draw(app: &AppHandle, next: Option<View>, field: Rect, shown: &mut Option<Shown>) {
    let Some(panel) = app.get_webview_window("panel") else { return };
    // A panel in someone's hand stays there, and does not vanish or change size.
    if platform::dragging() {
        return;
    }
    let Some(view) = next else {
        if shown.take().is_some() {
            let _ = panel.hide();
        }
        return;
    };
    let shared = app.state::<Shared>();
    let size = *shared.size.lock().unwrap();
    let spot = shared.settings.lock().unwrap().spot;
    let screens = screens(&panel);
    let at = match spot {
        Some(a) => fixed(a, size, &screens),
        None => follow(field, size, &screens),
    };
    if shown.as_ref().is_none_or(|s| s.view != view) {
        let _ = app.emit_to("panel", "state", &view);
    }
    if shown.as_ref().is_none_or(|s| s.size != size) {
        let _ = panel.set_size(LogicalSize::new(size.0, size.1));
    }
    // Always after a new size, because a window grows from its top left corner.
    if shown.as_ref().is_none_or(|s| s.at != at || s.size != size) {
        let _ = panel.set_position(LogicalPosition::new(at.0, at.1));
    }
    if shown.is_none() {
        platform::show_panel(&panel);
    } else if shown.as_ref().is_some_and(|s| s.size != size) {
        platform::resized(&panel);
    }
    *shown = Some(Shown { view, at, size });
}

fn screens(panel: &tauri::WebviewWindow) -> Vec<Rect> {
    let list = panel.available_monitors().unwrap_or_default();
    list.iter()
        .map(|m| {
            let (p, s) = (m.position().to_logical::<f64>(m.scale_factor()), m.size().to_logical::<f64>(m.scale_factor()));
            // Leaves room for the menu bar.
            Rect { x: p.x, y: p.y + 28.0, w: s.width, h: s.height - 28.0 }
        })
        .collect()
}

/// The interface measures its text and reports the size it needs.
#[tauri::command]
fn panel_size(width: f64, height: f64, shared: State<Shared>) {
    *shared.size.lock().unwrap() = (width.clamp(24.0, MAX.0), height.clamp(24.0, MAX.1));
}

#[tauri::command]
fn open_accessibility() {
    platform::request_accessibility();
}

/// Links to the model's terms, in the person's own browser.
#[tauri::command]
fn open_page(which: String) {
    let page = if which == "policy" { model::POLICY } else { model::TERMS };
    platform::open_in_browser(page);
}

/// How far the download of the model is, for the settings.
#[derive(Clone, Default, Serialize)]
struct Install {
    /// "downloading", "checking" or "preparing" while it runs.
    stage: Option<&'static str>,
    done: u64,
    total: u64,
    /// For the first screen: how much there is to download.
    size: u64,
    error: Option<String>,
}

fn gigabytes(n: u64) -> String {
    format!("{:.1}", n as f64 / 1e9)
}

fn explain(f: Failure) -> Option<String> {
    Some(match f {
        Failure::Cancelled => return None,
        Failure::NoSpace(n) => format!("אין מספיק מקום בדיסק. צריך {}GB פנויים בזמן ההתקנה.", gigabytes(n)),
        Failure::Network => "ההורדה נעצרה. בדקו את החיבור לאינטרנט ונסו שוב, והיא תמשיך מאותו מקום.".into(),
        Failure::Damaged => "הקובץ שהגיע לא תואם לקובץ המקורי, ולכן הוא נמחק. נסו שוב.".into(),
        Failure::Disk => "לא הצלחתי לשמור את הקובץ. בדקו שיש מקום פנוי בדיסק ונסו שוב.".into(),
    })
}

/// The only thing in fishy that uses the internet. Runs on a click, after agreeing to the terms.
#[tauri::command]
fn get_model(app: AppHandle, agreed: bool, shared: State<Shared>) -> Result<(), String> {
    if !agreed {
        return Err("כדי להוריד את המודל צריך לאשר את תנאי השימוש שלו.".into());
    }
    let mut now = shared.install.lock().unwrap();
    if now.stage.is_some() || shared.server.model().is_some() {
        return Ok(());
    }
    *now = Install { stage: Some("downloading"), total: GEMMA.size, ..Install::default() };
    drop(now);
    shared.stop_install.store(false, Ordering::Relaxed);
    std::thread::spawn(move || {
        let shared = app.state::<Shared>();
        let result = model::install(&GEMMA, &shared.models, platform::free_space, &shared.stop_install, &|stage, done| {
            let (stage, total) = match stage {
                Stage::Downloading => ("downloading", GEMMA.size),
                Stage::Checking => ("checking", GEMMA.size),
                Stage::Preparing => ("preparing", GEMMA.text_size),
            };
            *shared.install.lock().unwrap() = Install { stage: Some(stage), done, total, ..Install::default() };
        });
        *shared.install.lock().unwrap() = Install { error: result.err().and_then(explain), ..Install::default() };
        shared.server.try_again();
    });
    Ok(())
}

#[tauri::command]
fn stop_model(shared: State<Shared>) {
    shared.stop_install.store(true, Ordering::Relaxed);
}

#[derive(Serialize)]
struct SetupState {
    trusted: bool,
    engine: bool,
    model: bool,
    install: Install,
    /// Code and name, then a sentence about weaker quality where there is one.
    languages: Vec<Vec<&'static str>>,
    /// What to show and what a screen reader says: toggle, approve, fix, undo.
    shortcuts: [(String, String); 4],
    /// Where a shortcut is one that other apps use: the same order.
    warnings: [Option<String>; 4],
    live: bool,
    keyboard: KeyboardState,
    modifiers: [&'static str; 4],
    guess: Option<(String, String)>,
    teach: bool,
    #[serde(flatten)]
    settings: Settings,
}

#[tauri::command(async)]
fn setup_state(shared: State<Shared>) -> SetupState {
    let settings = shared.settings.lock().unwrap().clone();
    SetupState {
        shortcuts: [&settings.toggle, &settings.approve, &settings.fix, &settings.undo].map(|s| (shortcut::label(s, MAC), shortcut::spoken(s, MAC))),
        // Undo is taken only right after a correction.
        warnings: [shortcut::warning(&settings.toggle, false, MAC), shortcut::warning(&settings.approve, true, MAC), shortcut::warning(&settings.fix, false, MAC), None],
        live: shared.live.load(Ordering::Relaxed),
        keyboard: shared.keyboard.lock().unwrap().clone(),
        modifiers: shortcut::modifiers(MAC),
        guess: shared.guess.lock().unwrap().clone(),
        teach: shared.teach.swap(false, Ordering::Relaxed),
        trusted: Native::new().trusted(),
        engine: shared.server.ready(),
        model: shared.server.model().is_some(),
        install: Install { size: GEMMA.size, ..shared.install.lock().unwrap().clone() },
        languages: Lang::OFFERED.iter().map(|(l, weak)| [l.code(), l.hebrew_name()].into_iter().chain(*weak).collect()).collect(),
        settings,
    }
}

#[tauri::command]
fn save_target(target: String, shared: State<Shared>) -> Result<(), String> {
    let lang = Lang::OFFERED.iter().map(|l| l.0).find(|l| l.code() == target).ok_or("שפה לא מוכרת.")?;
    let next = Settings { target, ..shared.settings.lock().unwrap().clone() };
    shared.save(next)?;
    let _ = shared.tx.send(Msg::Target(lang));
    Ok(())
}

#[tauri::command]
fn save_tone(tone: String, shared: State<Shared>) -> Result<(), String> {
    let next = Settings { tone, ..shared.settings.lock().unwrap().clone() };
    let tone = Tone::from_name(&next.tone);
    shared.save(next)?;
    let _ = shared.tx.send(Msg::Tone(tone));
    Ok(())
}

#[tauri::command]
fn toggle_live(shared: State<Shared>) {
    let _ = shared.tx.send(Msg::Toggle);
}

#[tauri::command]
fn save_correction(app: AppHandle, correct: bool, auto: bool, words: usize, pair: Option<String>, shared: State<Shared>) -> Result<(), String> {
    let old = shared.settings.lock().unwrap().clone();
    let rebind = old.correct != correct;
    let next = Settings { correct, auto, words: words.clamp(1, 6), pair, ..old };
    shared.use_correction(next.clone())?;
    if rebind { bind_shortcuts(&app, &next, shared.other(), &shared.tx) } else { Ok(()) }
}

fn use_names(shared: &Shared, names: Vec<(String, String)>) -> Result<(), String> {
    let next = Settings { names, ..shared.settings.lock().unwrap().clone() };
    let list = Names::new(&next.names);
    shared.save(next)?;
    let _ = shared.tx.send(Msg::Names(list));
    Ok(())
}

#[tauri::command]
fn add_name(he: String, en: String, shared: State<Shared>) -> Result<(), String> {
    let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (he, en) = (clean(&he), clean(&en));
    let hebrew = |s: &str| s.chars().any(|c| ('א'..='ת').contains(&c));
    if !hebrew(&he) || he.chars().count() < 2 || he.chars().count() > 40 {
        return Err("בשדה הראשון כותבים את השם בעברית, לפחות שתי אותיות.".into());
    }
    if !en.chars().any(char::is_alphanumeric) || hebrew(&en) || en.chars().count() > 40 {
        return Err("בשדה השני כותבים איך השם ייראה בתרגום.".into());
    }
    let mut names = shared.settings.lock().unwrap().names.clone();
    names.retain(|n| n.0 != he);
    names.insert(0, (he.clone(), en));
    use_names(&shared, names)?;
    let mut guess = shared.guess.lock().unwrap();
    if guess.as_ref().is_some_and(|g| g.0 == he) {
        *guess = None;
        let _ = shared.teach_item.set_text("תיקון שם");
        let _ = shared.teach_item.set_enabled(false);
    }
    Ok(())
}

#[tauri::command]
fn remove_name(he: String, shared: State<Shared>) -> Result<(), String> {
    let mut names = shared.settings.lock().unwrap().names.clone();
    names.retain(|n| n.0 != he);
    use_names(&shared, names)
}

// The shortcut commands are not async: they must run in the order in which the page sent them.

#[tauri::command]
fn record(app: AppHandle, on: bool, shared: State<Shared>) {
    if !on {
        return stop_recording(&app);
    }
    shared.recording.store(true, Ordering::Relaxed);
    let _ = app.global_shortcut().unregister_all();
}

#[tauri::command]
fn save_shortcut(app: AppHandle, which: String, keys: String, shared: State<Shared>) -> Result<(), String> {
    let mut next = shared.settings.lock().unwrap().clone();
    let all = [("toggle", &next.toggle), ("approve", &next.approve), ("fix", &next.fix), ("undo", &next.undo)];
    let others: Vec<&str> = all.iter().filter(|a| a.0 != which).map(|a| a.1.as_str()).collect();
    match shortcut::accept(&keys, &others, which == "undo", MAC) {
        Ok(s) => *next.shortcut(&which).ok_or("קיצור לא מוכר.")? = s.stored(),
        Err(e) => {
            stop_recording(&app);
            return Err(e);
        }
    }
    use_shortcuts(&app, &shared, next)
}

#[tauri::command]
fn reset_shortcuts(app: AppHandle, shared: State<Shared>) -> Result<(), String> {
    let d = Settings::default();
    let next = Settings { toggle: d.toggle, approve: d.approve, fix: d.fix, undo: d.undo, ..shared.settings.lock().unwrap().clone() };
    use_shortcuts(&app, &shared, next)
}
