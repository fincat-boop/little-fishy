//! `--start-check <new folder>`: starts the whole app and asks every part of it to answer. Nothing is shown, no
//! other app's field is read, and the shortcuts are ones that nobody uses. The settings are read from and written
//! to the given folder only. With a model in its `models` folder the engine translates one invented sentence.
//! `--pictures <folder>` also keeps a picture of every window, title bar and all, drawn by the app itself.
//! `--answer he`, `en` or `close` is for the first window: it must be there, and lead to the settings.
use crate::*;
use panel_core::controller::Field;
use panel_core::extra;
use panel_core::text::Range;

pub fn folder() -> Option<PathBuf> {
    let mut args = std::env::args().skip_while(|a| a != "--start-check");
    args.next()?;
    Some(args.next().expect("a folder for the settings").into())
}

/// Shortcuts that take nothing from the person, and no watch on the typing.
pub fn quiet(s: Settings) -> Settings {
    let keys = |k: &str| format!("Ctrl+Alt+Shift+Super+{k}");
    Settings { toggle: keys("F16"), approve: keys("F17"), fix: keys("F18"), correct: false, ..s }
}

pub fn begin(app: AppHandle) {
    std::thread::spawn(move || {
        let answer = std::env::args().skip_while(|a| a != "--answer").nth(1);
        let failed = answer.map_or_else(|| parts(&app), |a| welcome(&app, &a)).err();
        println!("start check: {}", failed.as_deref().unwrap_or("everything answers"));
        // Not through the app, which may be what hangs.
        std::process::exit(failed.is_some().into());
    });
}

fn answers<T: Send + 'static>(what: &str, ask: impl FnOnce(Sender<T>) + Send + 'static) -> Result<T, String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || ask(tx));
    rx.recv_timeout(Duration::from_secs(5)).map_err(|_| format!("no answer from {what}"))
}

fn parts(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window("welcome").is_some() {
        return Err("the first window came up where settings were saved".into());
    }
    let alive = |when: &str| {
        let a = app.clone();
        answers(&format!("the loop, {when}"), move |tx| drop(a.state::<Shared>().tx.send(Msg::Ping(tx))))?;
        let a = app.clone();
        answers(&format!("the main thread, {when}"), move |tx| drop(a.run_on_main_thread(move || _ = tx.send(()))))
    };
    alive("at the start")?;
    std::thread::sleep(Duration::from_secs(2));
    alive("with both pages open")?;
    colours(app, "setup")?;
    for l in ["en", "he"] {
        let a = app.clone();
        answers("a new language", move |tx| drop(tx.send(save_language(a.clone(), l.into(), a.state()))))??;
        // The page looks for a change that it did not make itself every second and a half, and later on a busy computer.
        let since = Instant::now();
        let mut shown = String::new();
        while shown != format!("{l:?}") && since.elapsed() < Duration::from_secs(12) {
            std::thread::sleep(Duration::from_millis(500));
            shown = on_page(app, "setup", "document.documentElement.lang")?;
        }
        if shown != format!("{l:?}") {
            return Err(format!("the settings are in {shown} and not in {l}"));
        }
        looks(app, "setup", l, &["live", "fix", "keys", "names", "more"])?;
    }
    let a = app.clone();
    let languages = answers("the settings", move |tx| _ = tx.send(setup_state(a.state()).languages.len()))?;
    if languages == 0 {
        return Err("no languages to choose from".into());
    }
    for l in ["en", "he"] {
        let a = app.clone();
        answers("a new language", move |tx| drop(tx.send(save_language(a.clone(), l.into(), a.state()))))??;
        alive("in a new language")?;
        let a = app.clone();
        answers("a translation", move |tx| drop(tx.send(translation(&a))))??;
        alive("after a translation")?;
    }
    for t in ["casual", "professional"] {
        let a = app.clone();
        answers("the tone", move |tx| drop(tx.send(save_tone(t.into(), a.state()))))??;
    }
    let a = app.clone();
    answers("the names", move |tx| drop(tx.send(add_name("מנדליי".into(), "Mandalay".into(), a.state()))))?.ok();
    engine(app)?;
    alive("at the end")
}

/// The first window, answered by a real click on its page or closed without an answer.
fn welcome(app: &AppHandle, answer: &str) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let window = app.get_webview_window("welcome").ok_or("the first window did not come up")?;
    if app.get_webview_window("setup").is_some() {
        return Err("the settings came up before an answer".into());
    }
    std::thread::sleep(Duration::from_secs(1));
    colours(app, "welcome")?;
    looks(app, "welcome", answer, &[])?;
    let (had_file, before) = (shared.file.exists(), shared.settings.get());
    if answer == "close" {
        window.close().map_err(|e| e.to_string())?;
    } else {
        window.eval(format!("document.querySelector('[data-mine={answer}]').click()")).map_err(|e| e.to_string())?;
    }
    drop(window);
    let since = Instant::now();
    while app.get_webview_window("welcome").is_some() || app.get_webview_window("setup").is_none() {
        if since.elapsed() > Duration::from_secs(8) {
            return Err(format!("after {answer}: the first window is {}, the settings are {}", app.get_webview_window("welcome").is_some(), app.get_webview_window("setup").is_some()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_secs(1));
    colours(app, "setup")?;
    let (tx, rx) = channel();
    let _ = shared.tx.send(Msg::Ping(tx));
    rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "no answer from the loop after the first window")?;
    let now = shared.settings.get();
    if answer == "close" {
        return if shared.file.exists() == had_file && now.language == before.language { Ok(()) } else { Err("closing the first window saved something".into()) };
    }
    let saved: Settings = std::fs::read(&shared.file).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or("the language was not saved")?;
    let same = |a: &Settings, b: &Settings| serde_json::to_value(a).unwrap() == serde_json::to_value(b).unwrap();
    let only_language = Settings { language: before.language.clone(), target: before.target.clone(), ..saved.clone() };
    if saved.language != answer || !same(&saved, &now) || !same(&only_language, &before) {
        return Err(format!("after {answer} the settings are {}", serde_json::to_string(&saved).unwrap()));
    }
    println!("first window, {answer}: writes in {}, translates into {}", saved.language, saved.target);
    Ok(())
}

/// The title bar and the page are white, and black in dark mode, also when the mode changes while the window is open.
fn colours(app: &AppHandle, window: &'static str) -> Result<(), String> {
    // Elsewhere a hidden window cannot be measured. tools/windows/check.py looks at the real ones.
    if !cfg!(target_os = "macos") {
        return Ok(());
    }
    for dark in [true, false, true] {
        on_window(app, window, move |w, tx| {
            platform::try_mode(w, dark);
            let _ = tx.send(());
        })?;
        std::thread::sleep(Duration::from_millis(700));
        let found = on_window(app, window, |w, tx| _ = tx.send(platform::brightness(w)))?;
        let want = if dark { 0.0 } else { 1.0 };
        if !found.is_some_and(|f| f.iter().all(|v| (v - want).abs() < 0.02)) {
            return Err(format!("dark mode {dark}: the title bar and the page should be {want}, and are {found:?}"));
        }
    }
    Ok(())
}

fn on_window<T: Send + 'static>(app: &AppHandle, window: &'static str, f: impl FnOnce(&tauri::WebviewWindow, Sender<T>) + Send + 'static) -> Result<T, String> {
    let a = app.clone();
    answers(window, move |tx| {
        let _ = a.clone().run_on_main_thread(move || {
            if let Some(w) = a.get_webview_window(window) {
                f(&w, tx);
            }
        });
    })
}

fn on_page(app: &AppHandle, window: &'static str, ask: &'static str) -> Result<String, String> {
    on_window(app, window, move |w, tx| {
        let tx = Mutex::new(tx);
        let _ = w.eval_with_callback(ask, move |s| _ = tx.lock().unwrap().send(s));
    })
}

/// In light and dark mode, and on every tab: the page starts below the title bar, and nothing on it is out of sight.
fn looks(app: &AppHandle, window: &'static str, name: &str, tabs: &[&str]) -> Result<(), String> {
    let folder = std::env::args().skip_while(|a| a != "--pictures").nth(1).map(PathBuf::from);
    for dark in [false, true] {
        on_window(app, window, move |w, tx| {
            platform::try_mode(w, dark);
            let _ = tx.send(());
        })?;
        for tab in if tabs.is_empty() { &[""] } else { tabs } {
            let what = format!("{window}-{name}-{} {tab}", if dark { "dark" } else { "light" }).trim_end().replace(' ', "-");
            let press = if tab.is_empty() { String::new() } else { format!("document.getElementById('tab-{tab}').click();") };
            on_window(app, window, move |w, tx| _ = tx.send(w.eval(press).is_ok()))?;
            std::thread::sleep(Duration::from_millis(500));
            let below = on_window(app, window, |w, tx| _ = tx.send(platform::below_title(w)))?;
            if below.is_none_or(|b| b < 0.0) && cfg!(target_os = "macos") {
                return Err(format!("{what}: the page starts {below:?} below the title bar"));
            }
            // Missing at first: the model and the permission. Only with both of these may the page scroll.
            let tall = on_page(app, window, "document.querySelector('.alert:not([hidden])') ? 0 : document.documentElement.scrollHeight - innerHeight")?;
            if tall != "0" {
                return Err(format!("{what}: {tall} of the page is out of sight"));
            }
            if let Some(folder) = &folder {
                let png = on_window(app, window, |w, tx| platform::picture(w, move |p| _ = tx.send(p)))?.ok_or("no picture")?;
                std::fs::write(folder.join(format!("{what}.png")), png).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// An invented message, from typing to the shortcut that replaces it.
fn translation(app: &AppHandle) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let mut c = Controller::new(Lang::En.target_for(shared.mine()), 1);
    c.mine = shared.mine();
    c.set_live(true);
    let (typed, became) = if c.mine == Lang::He { ("נתראה מחר בבוקר, מה שלומך?", "See you tomorrow morning, how are you?") } else { ("See you tomorrow, how are you?", "Nos vemos mañana, ¿qué tal?") };
    let end = typed.encode_utf16().count();
    let f = Focus::Field(Field { id: 1, text: typed.into(), selection: Range { start: end, len: 0 }, editable: true, code_app: false, bounds: Rect::default() });
    c.tick(0, &f);
    let ticket = c.tick(1000, &f).into_iter().find_map(|a| if let Action::Translate(j) = a { Some(j.ticket) } else { None }).ok_or("nothing was sent to translate")?;
    c.finished(ticket, Ok(became.into()));
    let shown = view(app, &c).ok_or("no panel")?;
    if shown.text != became || !shown.replaceable || shown.approve.is_empty() {
        return Err(format!("the panel would show {:?}, {:?}", shown.text, shown.note));
    }
    for on in [true, false] {
        hold_approve(app, on, &shared.tx);
    }
    Ok(())
}

fn engine(app: &AppHandle) -> Result<(), String> {
    let server = app.state::<Shared>().server.clone();
    if server.model().is_none() {
        return Ok(());
    }
    let since = Instant::now();
    while !server.ready() {
        if since.elapsed() > Duration::from_secs(if cfg!(windows) { 180 } else { 60 }) {
            return Err("the engine did not start".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    // The model once made a letter out of a greeting. Whatever it says to this, the panel must not show more than a greeting.
    let hello = Job { ticket: 1, text: "היי שלו".into(), from: Lang::He, to: Lang::En, tone: Tone::Professional, plain: false };
    let greeting = help::translate(server.as_ref(), &Names::new(&[]), &hello, &AtomicBool::new(false), &mut |_| {});
    let job = Job { ticket: 1, text: "See you tomorrow morning, how are you?".into(), from: Lang::En, to: Lang::Es, tone: Tone::Professional, plain: false };
    let out = help::translate(server.as_ref(), &Names::new(&[]), &job, &AtomicBool::new(false), &mut |_| {});
    server.stop();
    match greeting {
        Some(Ok(t)) if !extra::added(&hello.text, &t, hello.from, hello.to, &Names::new(&[])) => println!("a greeting stays a greeting: {t}"),
        other => return Err(format!("a greeting became {other:?}")),
    }
    match out {
        Some(Ok(t)) if t.to_lowercase().contains("mañana") => {
            println!("the engine translated: {t}");
            Ok(())
        }
        other => Err(format!("the engine answered {other:?}")),
    }
}
