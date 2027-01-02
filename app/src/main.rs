#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod check;
mod held;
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
use panel_core::texts::{self, fill, text};
use panel_core::{engine, names};
use held::Held;
use platform::{Correction, KeyboardState, Native, Platform, Written};
use serde::{Deserialize, Serialize};
use server::Server;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const POLL: Duration = Duration::from_millis(100);
const DEBOUNCE_MS: u64 = 350;
const NOTE_MS: u64 = 1600;
const MAC: bool = cfg!(target_os = "macos");

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// "My language": of every text here, of what the person writes, and of the replies they read.
    language: String,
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
        // A file from before this setting has no language, and those people all used Hebrew.
        Settings {
            language: "he".into(),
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
    /// The first time: the computer's language where there are texts for it, otherwise English.
    fn first(computer: Option<&str>) -> Self {
        let code = computer.and_then(|c| c.split(['-', '_']).next()).map(|c| if c == "iw" { "he" } else { c });
        let mine = texts::languages().find(|l| Some(l.code()) == code).unwrap_or(Lang::En);
        let target = if mine == Lang::En { Lang::Es } else { Lang::En };
        Settings { language: mine.code().into(), target: target.code().into(), ..Settings::default() }
    }
    fn mine(&self) -> Lang {
        texts::languages().find(|l| l.code() == self.language).unwrap_or(Lang::En)
    }
    /// A saved language may be one that is not offered, or the person's own.
    fn foreign(&self) -> Lang {
        let mine = self.mine();
        Lang::offered(mine).find(|l| l.code() == self.target).unwrap_or(Lang::En.target_for(mine))
    }
    fn in_language(self, mine: Lang) -> Self {
        let target = self.foreign().target_for(mine);
        Settings { language: mine.code().into(), target: target.code().into(), ..self }
    }
    fn correction(&self) -> Correction {
        Correction {
            on: self.correct,
            auto: self.auto,
            words: self.words,
            pair: self.pair.clone(),
            language: self.mine().code(),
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
    /// "My language" and the one to translate into.
    Languages(Lang, Lang),
    Tone(Tone),
    Names(Names),
    /// Only for the start-up check.
    Ping(Sender<()>),
    Partial(u64, String),
    Done(u64, Result<String, Problem>),
}

struct Shared {
    settings: Held<Settings>,
    file: PathBuf,
    tx: Sender<Msg>,
    server: Arc<Server>,
    /// Where a downloaded model goes.
    models: PathBuf,
    install: Mutex<Install>,
    stop_install: AtomicBool,
    size: Held<(f64, f64)>,
    /// While a shortcut is being recorded, fishy's own shortcuts are off.
    recording: AtomicBool,
    /// The last word that may be a name the engine guessed, and what it became. In memory only.
    guess: Held<Option<(String, String)>>,
    /// The person chose to teach it, so the settings should put the cursor there.
    teach: AtomicBool,
    /// Nothing was saved before this start, not by an earlier version either.
    first: bool,
    menu: Labels,
    keyboard: Held<KeyboardState>,
    live: AtomicBool,
}
impl Shared {
    fn mine(&self) -> Lang {
        self.settings.get().mine()
    }
    fn use_correction(&self, next: Settings) -> Result<(), String> {
        let auto = next.correct && next.auto;
        let saved = self.save(next);
        let s = self.settings.get();
        let _ = self.menu.auto.set_checked(if saved.is_ok() { auto } else { s.correct && s.auto });
        let _ = self.tx.send(Msg::Correction);
        saved
    }
    /// The separate app holds this same shortcut, and both would answer it.
    fn other(&self) -> bool {
        self.keyboard.get().other_running
    }
    fn save(&self, next: Settings) -> Result<(), String> {
        // Through a second file, so that a full disk or a crash never leaves half a file.
        let new = self.file.with_extension("new");
        let write = || std::fs::write(&new, serde_json::to_vec_pretty(&next)?).and_then(|()| std::fs::rename(&new, &self.file));
        write().map_err(|_| text(next.mine(), "error.save"))?;
        self.settings.set(next);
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
    let trial = check::folder();
    // Two at once would correct and translate everything twice.
    if trial.is_none() && platform::already_running() {
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![panel_size, setup_state, texts, save_language, choose_language, welcome_done, save_target, save_tone, save_correction, toggle_live, record, save_shortcut, reset_shortcuts, add_name, remove_name, open_accessibility, open_page, get_model, stop_model])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(if trial.is_some() { tauri::ActivationPolicy::Prohibited } else { tauri::ActivationPolicy::Accessory });

            let dir = trial.clone().map_or_else(|| app.path().app_data_dir(), Ok)?;
            std::fs::create_dir_all(&dir)?;
            let file = dir.join("settings.json");
            // Early versions kept the same files under another name. They are read and never changed.
            let earlier = dir.with_file_name(platform::EARLIER);
            let read = |f: PathBuf| std::fs::read(f).ok().and_then(|b| serde_json::from_slice::<Settings>(&b).ok());
            let old = earlier.join("settings.json");
            let first = !file.exists() && !old.exists();
            let settings = read(file.clone()).or_else(|| read(old)).unwrap_or_else(|| if first { Settings::first(platform::language().as_deref()) } else { Settings::default() });
            let settings = if trial.is_some() { check::quiet(settings) } else { settings };
            let models = dir.join("models");
            let server = Arc::new(Server::new(app.path().resource_dir().ok(), vec![models.clone(), earlier.join("models")]));
            server.keep();
            let (tx, rx) = channel();

            let menu = build_tray(app.handle(), tx.clone(), settings.mine(), settings.correct && settings.auto, trial.is_none())?;
            let bound = bind_shortcuts(app.handle(), &settings, false, &tx);
            let (languages, tone) = ((settings.mine(), settings.foreign()), Tone::from_name(&settings.tone));
            let names = Names::new(&settings.names);
            app.manage(Shared {
                settings: Held::new(settings),
                file,
                tx: tx.clone(),
                server: server.clone(),
                models,
                install: Mutex::default(),
                stop_install: AtomicBool::new(false),
                size: Held::new((160.0, 44.0)),
                recording: AtomicBool::new(false),
                guess: Held::new(None),
                teach: AtomicBool::new(false),
                first,
                menu,
                keyboard: Held::default(),
                live: AtomicBool::new(false),
            });
            #[cfg(windows)]
            {
                let _ = model::TIE.set(platform::tie);
                let again = app.handle().clone();
                platform::on_open_again(move || {
                    let app = again.clone();
                    let _ = again.run_on_main_thread(move || open_setup(&app));
                });
            }
            // After the state is there, because the panel asks for its texts at once.
            build_windows(app.handle(), tx.clone())?;
            let no_model = server.model().is_none();
            let handle = app.handle().clone();
            std::thread::spawn(move || run(handle, languages, tone, names, server, tx, rx));
            // "--welcome" shows the first window again, and changes only the language, if one is chosen.
            let welcome = first || std::env::args().any(|a| a == "--welcome");
            if welcome {
                welcome_window(app.handle(), trial.is_none())?;
            }
            if trial.is_some() {
                if !welcome {
                    setup_window(app.handle(), false)?;
                }
                check::begin(app.handle().clone());
                return Ok(());
            }
            if welcome {
                return Ok(());
            }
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
        .additional_browser_args(OFFLINE)
        .title("little fishy")
        .inner_size(160.0, 44.0)
        .decorations(false)
        .transparent(true)
        // On Windows a shadow brings a frame around the page, which then no longer fits.
        .shadow(cfg!(not(windows)))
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

/// Only Windows reads this. The windows are drawn by WebView2, which is a whole Edge and would also look for updates and report to
/// Microsoft by itself. It finds no address, and the pages come from inside the app. The first part is what wry passes anyway.
const OFFLINE: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-background-networking \
    --disable-component-update --disable-domain-reliability --disable-sync --no-pings --host-resolver-rules=\"MAP * ~NOTFOUND\"";

/// The windows show fishy's own pages and nothing else.
fn own_page(url: &tauri::Url) -> bool {
    url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost")
}

fn open_setup(app: &AppHandle) {
    open_settings(app, true);
}

/// Not visible only in the start-up check.
fn open_settings(app: &AppHandle, visible: bool) {
    // The first window leads to the settings by itself.
    if let Some(w) = app.get_webview_window("welcome").or_else(|| app.get_webview_window("setup")) {
        if visible {
            let _ = w.set_focus();
        }
        return;
    }
    let _ = setup_window(app, visible);
}

/// Without the title bar. Every page of the settings fits in this, with its warnings. Only what is missing at first may scroll.
const HEIGHT: f64 = 444.0;

fn setup_window(app: &AppHandle, visible: bool) -> tauri::Result<tauri::WebviewWindow> {
    // Smaller screens get a shorter window, and the page scrolls.
    let height = app.primary_monitor().ok().flatten().map_or(HEIGHT, |m| (m.work_area().size.height as f64 / m.scale_factor() - 40.0).clamp(400.0, HEIGHT));
    let w = plain_window(app, "setup", (640.0, height), visible)?;
    let handle = app.clone();
    // Also covers a page that is gone before it could say that recording ended.
    w.on_window_event(move |e| {
        if matches!(e, tauri::WindowEvent::Focused(false) | tauri::WindowEvent::Destroyed) {
            stop_recording(&handle);
        }
    });
    Ok(w)
}

/// The first start: one question, and then the settings, also for a person who closes it without an answer.
fn welcome_window(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    let w = plain_window(app, "welcome", (360.0, 320.0), visible)?;
    let handle = app.clone();
    w.on_window_event(move |e| {
        if matches!(e, tauri::WindowEvent::Destroyed) {
            let (app, again) = (handle.clone(), handle.clone());
            // After this event, when the window is gone from the app's list too.
            std::thread::spawn(move || {
                app.run_on_main_thread(move || open_settings(&again, visible))
            });
        }
    });
    Ok(())
}

/// A window of the page `label`.html, in the one colour of the page.
fn plain_window(app: &AppHandle, label: &str, (width, height): (f64, f64), visible: bool) -> tauri::Result<tauri::WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("{label}.html").into())).additional_browser_args(OFFLINE);
    // The page starts below the title bar. The usual style puts it underneath. The title is still there for VoiceOver and the
    // Window menu.
    #[cfg(target_os = "macos")]
    let w = w.title_bar_style(tauri::TitleBarStyle::Transparent).hidden_title(true);
    let w = w
        .title("little fishy")
        .inner_size(width, height)
        .center()
        .resizable(false)
        .maximizable(false)
        // Shown once the window has its colour. The page draws nothing of its own before it is ready.
        .visible(false)
        .focused(visible)
        .background_color(tauri::window::Color(0, 0, 0, 0))
        .on_navigation(own_page)
        .build()?;
    platform::plain(&w);
    if visible {
        w.show()?;
        w.set_focus()?;
    }
    Ok(w)
}

/// The items of the menu, to name them again when the language changes.
struct Labels {
    all: Vec<(MenuItem<tauri::Wry>, &'static str)>,
    teach: MenuItem<tauri::Wry>,
    auto: CheckMenuItem<tauri::Wry>,
}
impl Labels {
    fn speak(&self, mine: Lang) {
        for (item, key) in &self.all {
            let _ = item.set_text(text(mine, key));
        }
        let _ = self.auto.set_text(text(mine, "menu.auto"));
        self.teach(mine, None);
    }
    /// With a name the item can be used.
    fn teach(&self, mine: Lang, name: Option<&str>) {
        let _ = self.teach.set_text(name.map_or(text(mine, "menu.teach").into(), |n| fill(mine, "menu.teach.one", &[("name", &shortcut::isolate(n))])));
        let _ = self.teach.set_enabled(name.is_some());
    }
}

fn build_tray(app: &AppHandle, tx: Sender<Msg>, mine: Lang, auto: bool, visible: bool) -> tauri::Result<Labels> {
    let item = |id: &str, on: bool| MenuItem::with_id(app, id, "", on, None::<&str>);
    let auto = CheckMenuItem::with_id(app, "auto", "", true, auto, None::<&str>)?;
    let (toggle, restore, follow) = (item("toggle", true)?, item("restore", true)?, item("follow", true)?);
    let (teach, setup, quit) = (item("teach", false)?, item("setup", true)?, item("quit", true)?);
    let menu = Menu::with_items(app, &[&toggle, &auto, &restore, &teach, &follow, &setup, &quit])?;
    let all = vec![(toggle, "menu.toggle"), (restore, "menu.restore"), (follow, "menu.follow"), (setup, "menu.settings"), (quit, "menu.quit")];
    let labels = Labels { all, teach, auto };
    labels.speak(mine);
    if !visible {
        return Ok(labels);
    }
    tauri::tray::TrayIconBuilder::with_id("tray")
        .icon_templated(tray_icon())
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
                let s = shared.settings.get();
                let on = !(s.correct && s.auto);
                let _ = shared.use_correction(Settings { correct: s.correct || on, auto: on, ..s });
            }
            "setup" => open_setup(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(labels)
}

/// Black, which the Mac recolours by itself. On a dark Windows taskbar it has to be white.
fn tray_icon() -> tauri::image::Image<'static> {
    let icon = tauri::include_image!("icons/tray.png");
    #[cfg(windows)]
    if !platform::light_taskbar() {
        let white = icon.rgba().chunks_exact(4).flat_map(|p| [255 - p[0], 255 - p[1], 255 - p[2], p[3]]).collect();
        return tauri::image::Image::new_owned(white, icon.width(), icon.height());
    }
    icon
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
    all.into_iter().try_for_each(|(combo, what)| bind(app, combo, what, tx, s.mine()))
}

fn bind(app: &AppHandle, combo: &str, what: Bound, tx: &Sender<Msg>, mine: Lang) -> Result<(), String> {
    let tx = tx.clone();
    let down = AtomicBool::new(false);
    // On release: by then the app underneath no longer sees the shortcut's own key. A release alone
    // does not count, because a shortcut is recorded and bound while its keys are still held.
    let bound = app.global_shortcut().on_shortcut(combo, move |_, _, e| match e.state {
        ShortcutState::Pressed => {
            #[cfg(windows)]
            platform::shortcut_pressed();
            down.store(true, Ordering::Relaxed);
        }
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
        fill(mine, "keys.taken", &[("keys", &shortcut::isolate(&shortcut::label(combo, MAC)))])
    })
}

/// A shortcut that is bound never reaches the app underneath. This one may be ⌘2, which moves between
/// tabs, so it is bound only while there is something to replace.
fn hold_approve(app: &AppHandle, on: bool, tx: &Sender<Msg>) {
    let shared = app.state::<Shared>();
    if shared.recording.load(Ordering::Relaxed) {
        return;
    }
    let (combo, mine) = (shared.settings.get().approve.clone(), shared.mine());
    let keys = app.global_shortcut();
    match (on, keys.is_registered(combo.as_str())) {
        (true, false) => drop(bind(app, &combo, Bound::Approve, tx, mine)),
        (false, true) => drop(keys.unregister(combo.as_str())),
        _ => {}
    }
}

fn stop_recording(app: &AppHandle) {
    let shared = app.state::<Shared>();
    if shared.recording.swap(false, Ordering::Relaxed) {
        let current = shared.settings.get();
        let _ = bind_shortcuts(app, &current, shared.other(), &shared.tx);
    }
}

/// Binds and saves, or goes back to the shortcuts that worked.
fn use_shortcuts(app: &AppHandle, shared: &Shared, next: Settings) -> Result<(), String> {
    shared.recording.store(false, Ordering::Relaxed);
    let old = shared.settings.get();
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

fn run(app: AppHandle, languages: (Lang, Lang), tone: Tone, names: Names, server: Arc<Server>, tx: Sender<Msg>, rx: Receiver<Msg>) {
    let native = Native::new();
    let mut c = Controller::new(languages.1, DEBOUNCE_MS);
    c.mine = languages.0;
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
                        Focus::Field(f) if f.id == r.field && panel_core::text::same_text(&f.text, &r.before) => native.replace(&Replacement { before: f.text.clone(), ..r }),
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
                let next = Settings { spot, ..shared.settings.get() };
                let _ = shared.save(next);
            }
            Ok(Msg::Languages(mine, foreign)) => {
                (c.mine, c.foreign) = (mine, foreign);
                // A message in the language before this one.
                note = None;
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
            Ok(Msg::Ping(answer)) => drop(answer.send(())),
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
                let correct = app.state::<Shared>().settings.get().correct;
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
    let choice = shared.settings.get().correction();
    let tx = tx.clone();
    let Some(state) = platform::keep_correcting(app, choice, move || drop(tx.send(Msg::UndoFix))) else { return };
    let changed = shared.keyboard.set(state.clone()).other_running != state.other_running;
    if changed && !shared.recording.load(Ordering::Relaxed) {
        let s = shared.settings.get();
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
    View { phase: "failed", text: String::new(), note: Some(note), rtl: false, replaceable: false, approve: String::new(), mark: None, fresh: true }
}

fn check_names(app: &AppHandle, c: &mut Controller) {
    let (words, from) = c.candidates();
    let unknown = platform::unknown_words(app, words, from.code());
    let odd = if from == Lang::He { platform::unknown_words(app, Names::capitals(c.output()), Lang::En.code()) } else { vec![] };
    c.check_names(&unknown, &odd);
    if let Some(u) = c.unsure().filter(|_| from == Lang::He && c.mine == Lang::He) {
        let shared = app.state::<Shared>();
        let name = if u.word.is_empty() { &u.became } else { &u.word };
        shared.menu.teach(c.mine, Some(name));
        shared.guess.set(Some((u.word.clone(), u.became.clone())));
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
        approve: shortcut::label(&app.state::<Shared>().settings.get().approve, MAC),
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
    let size = shared.size.get();
    let spot = shared.settings.get().spot;
    let screens = screens(&panel);
    let at = match spot {
        Some(a) => fixed(a, size, &screens),
        None => follow(field, size, &screens),
    };
    if shown.as_ref().is_none_or(|s| s.view != view) {
        let _ = app.emit_to("panel", "state", &view);
    }
    #[cfg(not(windows))]
    if shown.as_ref().is_none_or(|s| s.size != size) {
        let _ = panel.set_size(tauri::LogicalSize::new(size.0, size.1));
    }
    #[cfg(windows)]
    if shown.as_ref().is_none_or(|s| s.at != at || s.size != size) {
        platform::place(&panel, at, size);
    }
    // Always after a new size, because a window grows from its top left corner.
    #[cfg(not(windows))]
    if shown.as_ref().is_none_or(|s| s.at != at || s.size != size) {
        let _ = panel.set_position(tauri::LogicalPosition::new(at.0, at.1));
    }
    if shown.is_none() {
        platform::show_panel(&panel);
    } else if shown.as_ref().is_some_and(|s| s.size != size) {
        platform::resized(&panel);
    }
    *shown = Some(Shown { view, at, size });
}

#[cfg(windows)]
fn screens(_: &tauri::WebviewWindow) -> Vec<Rect> {
    platform::screens()
}
#[cfg(not(windows))]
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
    shared.size.set((width.clamp(24.0, MAX.0), height.clamp(24.0, MAX.1)));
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
    /// The same, before it is put in words.
    #[serde(skip)]
    failure: Option<Failure>,
}

fn gigabytes(n: u64) -> String {
    shortcut::isolate(&format!("{:.1}GB", n as f64 / 1e9))
}

fn explain(f: &Failure, mine: Lang) -> Option<String> {
    Some(match f {
        Failure::Cancelled => return None,
        Failure::NoSpace(n) => fill(mine, "model.space", &[("size", &gigabytes(*n))]),
        Failure::Network => text(mine, "model.network").into(),
        Failure::Damaged => text(mine, "model.damaged").into(),
        Failure::Disk => text(mine, "model.disk").into(),
    })
}

/// The only thing in fishy that uses the internet. Runs on a click, after agreeing to the terms.
#[tauri::command]
fn get_model(app: AppHandle, agreed: bool, shared: State<Shared>) -> Result<(), String> {
    if !agreed {
        return Err(text(shared.mine(), "model.disagree").into());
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
        *shared.install.lock().unwrap() = Install { failure: result.err(), ..Install::default() };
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
    /// Whether this system asks for a permission at all.
    asks: bool,
    trusted: bool,
    engine: bool,
    model: bool,
    install: Install,
    /// What "my language" can be: code, and the name in that language.
    my_languages: Vec<[&'static str; 2]>,
    /// Whether the tone changes what is written in this pair of languages.
    tone_matters: bool,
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
    let mut settings = shared.settings.get();
    let (mine, foreign) = (settings.mine(), settings.foreign());
    // What is in use, also when the file says something else.
    (settings.language, settings.target) = (mine.code().into(), foreign.code().into());
    let install = shared.install.lock().unwrap().clone();
    SetupState {
        shortcuts: [&settings.toggle, &settings.approve, &settings.fix, &settings.undo].map(|s| (shortcut::label(s, MAC), shortcut::spoken(s, MAC))),
        // Undo is taken only right after a correction.
        warnings: [shortcut::warning(&settings.toggle, false, MAC, mine), shortcut::warning(&settings.approve, true, MAC, mine), shortcut::warning(&settings.fix, false, MAC, mine), None],
        live: shared.live.load(Ordering::Relaxed),
        keyboard: shared.keyboard.get(),
        modifiers: shortcut::modifiers(MAC),
        guess: shared.guess.get(),
        teach: shared.teach.swap(false, Ordering::Relaxed),
        asks: MAC,
        trusted: Native::new().trusted(),
        engine: shared.server.ready(),
        model: shared.server.model().is_some(),
        install: Install { size: GEMMA.size, error: install.failure.as_ref().and_then(|f| explain(f, mine)), ..install },
        languages: Lang::offered(mine).map(|l| [l.code(), l.name_in(mine)].into_iter().chain(l.weakness().map(|w| text(mine, w))).collect()).collect(),
        my_languages: texts::languages().map(|l| [l.code(), l.name_in(l)]).collect(),
        tone_matters: engine::tone_matters(mine, foreign),
        settings,
    }
}

#[tauri::command]
fn save_target(target: String, shared: State<Shared>) -> Result<(), String> {
    let mine = shared.mine();
    let foreign = Lang::offered(mine).find(|l| l.code() == target).ok_or(text(mine, "error.language"))?;
    let next = Settings { target, ..shared.settings.get() };
    shared.save(next)?;
    let _ = shared.tx.send(Msg::Languages(mine, foreign));
    Ok(())
}

#[derive(Serialize)]
struct Texts {
    language: &'static str,
    texts: &'static texts::Table,
}

#[tauri::command]
fn texts(shared: State<Shared>) -> Texts {
    let mine = shared.mine();
    Texts { language: mine.code(), texts: texts::table(mine) }
}

/// Everything follows at once: the texts, the menu, and what is translated into what.
#[tauri::command]
fn save_language(app: AppHandle, language: String, shared: State<Shared>) -> Result<(), String> {
    let mine = texts::languages().find(|l| l.code() == language).ok_or(text(shared.mine(), "error.language"))?;
    speak(&app, &shared, mine, shared.settings.get().in_language(mine))
}

/// The answer in the first window. Where nothing was saved yet, the language to translate into starts as if the computer
/// were in the chosen one. Otherwise it follows the same rules as in the settings.
#[tauri::command]
fn choose_language(app: AppHandle, language: String, shared: State<Shared>) -> Result<(), String> {
    let now = shared.settings.get();
    if !shared.first || shared.file.exists() {
        return save_language(app.clone(), language, app.state());
    }
    let mine = texts::languages().find(|l| l.code() == language).ok_or(text(now.mine(), "error.language"))?;
    let Settings { language, target, .. } = Settings::first(Some(mine.code()));
    speak(&app, &shared, mine, Settings { language, target, ..now })
}

/// Really closes the window, so that the fish is not drawn any more. That opens the settings.
#[tauri::command]
fn welcome_done(app: AppHandle) {
    if let Some(w) = app.get_webview_window("welcome") {
        let _ = w.close();
    }
}

fn speak(app: &AppHandle, shared: &Shared, mine: Lang, next: Settings) -> Result<(), String> {
    let foreign = next.foreign();
    shared.save(next)?;
    shared.guess.set(None);
    shared.menu.speak(mine);
    let _ = shared.tx.send(Msg::Languages(mine, foreign));
    let _ = shared.tx.send(Msg::Correction);
    let _ = app.emit("texts", ());
    Ok(())
}

#[tauri::command]
fn save_tone(tone: String, shared: State<Shared>) -> Result<(), String> {
    let next = Settings { tone, ..shared.settings.get() };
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
    let old = shared.settings.get();
    let rebind = old.correct != correct;
    let next = Settings { correct, auto, words: words.clamp(1, 6), pair, ..old };
    shared.use_correction(next.clone())?;
    if rebind { bind_shortcuts(&app, &next, shared.other(), &shared.tx) } else { Ok(()) }
}

fn use_names(shared: &Shared, names: Vec<(String, String)>) -> Result<(), String> {
    let next = Settings { names, ..shared.settings.get() };
    let list = Names::new(&next.names);
    shared.save(next)?;
    let _ = shared.tx.send(Msg::Names(list));
    Ok(())
}

#[tauri::command]
fn add_name(he: String, en: String, shared: State<Shared>) -> Result<(), String> {
    let mine = shared.mine();
    let (he, en) = names::saved(mine, &he, &en).map_err(|key| text(mine, key))?;
    let mut names = shared.settings.get().names.clone();
    names.retain(|n| n.0 != he);
    names.insert(0, (he.clone(), en));
    use_names(&shared, names)?;
    if shared.guess.get().is_some_and(|g| g.0 == he) {
        shared.guess.set(None);
        shared.menu.teach(mine, None);
    }
    Ok(())
}

#[tauri::command]
fn remove_name(he: String, shared: State<Shared>) -> Result<(), String> {
    let mut names = shared.settings.get().names.clone();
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
    let mut next = shared.settings.get();
    let mine = next.mine();
    let all = [("toggle", &next.toggle), ("approve", &next.approve), ("fix", &next.fix), ("undo", &next.undo)];
    let others: Vec<&str> = all.iter().filter(|a| a.0 != which).map(|a| a.1.as_str()).collect();
    match shortcut::accept(&keys, &others, which == "undo", MAC, mine) {
        Ok(s) => *next.shortcut(&which).ok_or(text(mine, "keys.unknown"))? = s.stored(),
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
    let next = Settings { toggle: d.toggle, approve: d.approve, fix: d.fix, undo: d.undo, ..shared.settings.get() };
    use_shortcuts(&app, &shared, next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn my_language() {
        let read = |t: &str| serde_json::from_str::<Settings>(t).unwrap();
        // Someone who already uses it sees no change.
        let old = read(r#"{"target":"es","tone":"casual"}"#);
        assert_eq!((old.mine(), old.foreign()), (Lang::He, Lang::Es));
        // Edited by hand: never into the person's own language.
        for (file, mine, foreign) in [
            (r#"{"language":"en","target":"en"}"#, Lang::En, Lang::He),
            (r#"{"language":"he","target":"he"}"#, Lang::He, Lang::En),
            (r#"{"language":"xx","target":"xx"}"#, Lang::En, Lang::He),
            (r#"{"language":"en","target":"fr"}"#, Lang::En, Lang::Fr),
            // Not offered from Hebrew.
            (r#"{"language":"he","target":"fr"}"#, Lang::He, Lang::En),
        ] {
            assert_eq!((read(file).mine(), read(file).foreign()), (mine, foreign), "{file}");
        }
        for (computer, mine, foreign) in [(Some("he-IL"), Lang::He, Lang::En), (Some("iw"), Lang::He, Lang::En), (Some("en-GB"), Lang::En, Lang::Es), (Some("fr-FR"), Lang::En, Lang::Es), (None, Lang::En, Lang::Es)] {
            let s = Settings::first(computer);
            assert_eq!((s.mine(), s.foreign()), (mine, foreign), "{computer:?}");
        }
        let s = Settings::default().in_language(Lang::En);
        assert_eq!((s.language.as_str(), s.target.as_str()), ("en", "he"));
        assert_eq!(s.in_language(Lang::He).target, "en");
        assert_eq!(old.clone().in_language(Lang::En).target, "es");
        // French is offered from English only, so it does not stay when the language changes.
        let french = read(r#"{"language":"en","target":"fr"}"#);
        assert_eq!(french.in_language(Lang::He).target, "en");
    }
}
