//! The keyboard side of layout correction on Windows: which layouts are installed, the system's dictionaries,
//! and the key presses. Key presses are read only while correction is on, and Escape while the panel is shown.
//! The current word and up to eight before it stay in memory, and are never stored, logged or sent anywhere.
//! In a password field nothing is kept.
//!
//! Two threads. The first one holds the system's hooks and must answer at once, or Windows slows the typing down
//! and drops the hook. It only passes key presses on. The second one owns everything else and may wait for
//! other programs. The first waits for the second only on a key that may be kept from the app: Space and undo.
use super::win::{code_app, com, front, hands_off, key, pid_of, send, speller, spelled, Element, Native, OURS};
use panel_core::controller::Focus;
use panel_core::layout::{Dictionary, Layout, Pair, Retype, Stroke, To, Typing};
use panel_core::shortcut::Shortcut;
use panel_core::speech;
use panel_core::text::paragraph_at;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use unicode_normalization::UnicodeNormalization;
use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Globalization::{GetLocaleInfoEx, ISpellChecker, LCIDToLocaleName, LOCALE_SENGLISHLANGUAGENAME};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What the person chose, as far as the keyboard is concerned.
#[derive(Clone, Default, PartialEq)]
pub struct Correction {
    pub on: bool,
    /// By itself while typing.
    pub auto: bool,
    pub words: usize,
    pub pair: Option<String>,
    /// For the names of the layouts.
    pub language: &'static str,
    pub undo: Option<Shortcut>,
}

/// For the settings.
#[derive(Clone, Default, serde::Serialize)]
pub struct KeyboardState {
    /// Id and name of each pair of installed layouts with different alphabets.
    pub pairs: Vec<(String, String)>,
    pub pair: Option<String>,
    /// Windows has a dictionary for both languages, so correcting by itself is safe.
    pub reliable: bool,
    /// The separate app exists only for the Mac.
    pub other_running: bool,
    pub watching: bool,
}

/// While fishy writes into a field, nothing else may.
static BUSY: AtomicBool = AtomicBool::new(false);
static RETYPED: AtomicU64 = AtomicU64::new(0);

fn millis() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

// ---- Keys ----

/// The place of a key on the keyboard (its scan code), by what it types on a US keyboard.
fn scan_code(key: char) -> Option<u16> {
    const ROWS: [(&str, u16); 4] = [("1234567890-=", 0x02), ("qwertyuiop[]", 0x10), ("asdfghjkl;'`", 0x1E), ("\\zxcvbnm,./", 0x2B)];
    ROWS.iter().find_map(|(row, first)| row.chars().position(|k| k == key).map(|i| first + i as u16))
}

const EXTENDED: u16 = 0xE000;
/// The scan code of a recorded shortcut's key.
fn shortcut_code(code: &str) -> Option<u16> {
    if let Some(k) = code.strip_prefix("Key").or(code.strip_prefix("Digit")) {
        return scan_code(k.chars().next()?.to_ascii_lowercase());
    }
    let named = [("Minus", '-'), ("Equal", '='), ("BracketLeft", '['), ("BracketRight", ']'), ("Backslash", '\\'), ("Semicolon", ';'), ("Quote", '\''), ("Comma", ','), ("Period", '.'), ("Slash", '/'), ("Backquote", '`')];
    if let Some((_, k)) = named.iter().find(|n| n.0 == code) {
        return scan_code(*k);
    }
    if let Some(n) = code.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
        return match n {
            1..=10 => Some(0x3A + n),
            11 | 12 => Some(0x57 + n - 11),
            _ => None,
        };
    }
    [("Space", 0x39), ("Backspace", 0x0E), ("Delete", 0x53 | EXTENDED), ("Home", 0x47 | EXTENDED), ("End", 0x4F | EXTENDED), ("PageUp", 0x49 | EXTENDED), ("PageDown", 0x51 | EXTENDED), ("ArrowLeft", 0x4B | EXTENDED), ("ArrowRight", 0x4D | EXTENDED), ("ArrowDown", 0x50 | EXTENDED), ("ArrowUp", 0x48 | EXTENDED)]
        .iter()
        .find(|k| k.0 == code)
        .map(|k| k.1)
}

/// One key press, with what was held during it.
#[derive(Clone, Copy, Debug)]
struct Press {
    vk: u16,
    scan: u16,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    caps: bool,
    window: isize,
}

/// The layout that the app in front types with.
fn current_layout(window: HWND) -> HKL {
    unsafe {
        let thread = GetWindowThreadProcessId(window, None);
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        // In some apps another thread, even of another program, holds the field.
        let inner = GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.is_invalid();
        let thread = if inner { GetWindowThreadProcessId(info.hwndFocus, None) } else { thread };
        GetKeyboardLayout(thread)
    }
}

/// What a key types, and whether it is an accent key that waits for the next one. Changes nothing in the
/// typing of the person.
fn types(layout: HKL, vk: u16, scan: u16, shift: bool, caps: bool) -> (String, bool) {
    let mut state = [0u8; 256];
    if shift {
        state[VK_SHIFT.0 as usize] = 0x80;
    }
    if caps {
        state[VK_CAPITAL.0 as usize] = 1;
    }
    let mut out = [0u16; 8];
    // 4: leave the keyboard's own state alone.
    let n = unsafe { ToUnicodeEx(vk as u32, scan as u32, &state, &mut out, 4, Some(layout)) };
    let text = String::from_utf16_lossy(&out[..(n.unsigned_abs() as usize).min(8)]);
    (text, n < 0)
}
fn key_types(layout: HKL, (k, shift): Stroke) -> (String, bool) {
    let Some(scan) = scan_code(k) else { return (String::new(), false) };
    let vk = unsafe { MapVirtualKeyExW(scan as u32, MAPVK_VSC_TO_VK_EX, Some(layout)) } as u16;
    types(layout, vk, scan, shift, false)
}

/// The accent that an accent key adds to the letter after it.
fn accent(dead: &str) -> Option<char> {
    Some(match dead.chars().next()? {
        '´' | '\'' | '\u{384}' | '\u{301}' => '\u{301}',
        '`' | '\u{300}' => '\u{300}',
        '^' | '\u{302}' => '\u{302}',
        '¨' | '"' | '\u{308}' => '\u{308}',
        '~' | '\u{303}' => '\u{303}',
        'ˇ' => '\u{30c}',
        '°' | '˚' => '\u{30a}',
        '¸' => '\u{327}',
        _ => return None,
    })
}

fn typed(layout: HKL, latin: bool, keys: &[Stroke]) -> (String, bool) {
    let (mut text, mut dead) = (String::new(), None::<String>);
    for k in keys {
        let (mut t, waits) = key_types(layout, *k);
        // With Shift the Hebrew and Arabic layouts type some English capitals. Those are English on purpose.
        if !latin && k.1 && t.chars().any(|c| c.is_ascii_alphabetic()) {
            t.clear();
        }
        if waits {
            dead = Some(t);
            continue;
        }
        match dead.take() {
            Some(d) => match accent(&d) {
                Some(a) => text.extend(t.chars().chain([a]).nfc()),
                None => text.push_str(&(d + &t)),
            },
            None => text.push_str(&t),
        }
    }
    (text, dead.is_some())
}

fn language(layout: HKL) -> Option<String> {
    let mut name = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(layout.0 as usize as u32 & 0xFFFF, Some(&mut name), 0) } as usize;
    let full = String::from_utf16_lossy(&name[..n.checked_sub(1)?]);
    Some(full.split('-').next()?.to_string())
}
fn name_of(layout: HKL) -> String {
    format!("{:08X}", layout.0 as usize as u32)
}
fn installed() -> Vec<HKL> {
    unsafe {
        let n = GetKeyboardLayoutList(None).max(0) as usize;
        let mut all = vec![HKL::default(); n];
        let n = GetKeyboardLayoutList(Some(&mut all)).max(0) as usize;
        all.truncate(n);
        all
    }
}
fn read_layout(layout: HKL) -> Option<Layout> {
    let at = layout.0 as isize;
    let latin = key_types(layout, ('a', false)).0.chars().all(|c| c.is_ascii_alphabetic());
    Layout::new(name_of(layout), language(layout)?, Box::new(move |keys: &[Stroke]| typed(HKL(at as _), latin, keys)))
}

/// Windows names a language "he-IL", and the rules expect "he_IL".
#[derive(Default)]
struct Speller(RefCell<HashMap<String, Option<ISpellChecker>>>);
impl Dictionary for Speller {
    fn languages(&self) -> Vec<String> {
        installed().into_iter().filter_map(language).flat_map(|l| tags(&l)).filter(|t| self.of(t).is_some()).map(|t| t.replace('-', "_")).collect()
    }
    fn has(&self, word: &str, language: &str) -> bool {
        self.of(&language.replace('_', "-")).is_none_or(|c| spelled(&c, word))
    }
}
impl Speller {
    fn of(&self, tag: &str) -> Option<ISpellChecker> {
        self.0.borrow_mut().entry(tag.into()).or_insert_with(|| speller(tag)).clone()
    }
}
/// The dictionaries to ask for, for a language.
fn tags(language: &str) -> Vec<String> {
    let usual = [("he", "he-IL"), ("en", "en-US"), ("en", "en-GB"), ("ru", "ru-RU"), ("ar", "ar-SA"), ("el", "el-GR"), ("uk", "uk-UA")];
    usual.iter().filter(|u| u.0 == language).map(|u| u.1.to_string()).chain([language.to_string()]).collect()
}

/// Windows names languages in its own language or in English, so the Hebrew names are here.
fn name_in(own: &str, language: &str) -> String {
    let all = [("he", "עברית"), ("en", "אנגלית"), ("ar", "ערבית"), ("ru", "רוסית"), ("uk", "אוקראינית"), ("el", "יוונית"), ("fr", "צרפתית"), ("de", "גרמנית"), ("es", "ספרדית"), ("pt", "פורטוגזית"), ("it", "איטלקית"), ("fa", "פרסית"), ("bg", "בולגרית"), ("pl", "פולנית"), ("nl", "הולנדית"), ("tr", "טורקית")];
    if let Some(l) = all.iter().find(|l| own == "he" && l.0 == language) {
        return l.1.to_string();
    }
    let mut name = [0u16; 80];
    let n = unsafe { GetLocaleInfoEx(&HSTRING::from(language), LOCALE_SENGLISHLANGUAGENAME, Some(&mut name)) } as usize;
    String::from_utf16_lossy(&name[..n.saturating_sub(1)])
}

fn select_layout(id: &str) {
    let window = front();
    let Some(layout) = installed().into_iter().find(|l| name_of(*l) == id) else { return };
    let thread = unsafe { GetWindowThreadProcessId(window, None) };
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let inner = unsafe { GetGUIThreadInfo(thread, &mut info) }.is_ok() && !info.hwndFocus.is_invalid();
    let to = if inner { info.hwndFocus } else { window };
    let _ = unsafe { PostMessageW(Some(to), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(layout.0 as isize)) };
}

fn caps_lock_off() {
    let (down, up) = (KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP);
    send(&[key(VK_CAPITAL, 0x3A, down), key(VK_CAPITAL, 0x3A, up)]);
}

fn retype(r: &Retype) {
    // With Control still down from the undo shortcut, a Backspace would delete a whole word.
    if !hands_off() {
        let up = |k: VIRTUAL_KEY| key(k, 0, KEYEVENTF_KEYUP);
        send(&[up(VK_LCONTROL), up(VK_RCONTROL), up(VK_LSHIFT), up(VK_RSHIFT)]);
    }
    let mut all = vec![];
    for _ in 0..r.erase {
        all.extend([key(VK_BACK, 0x0E, KEYBD_EVENT_FLAGS(0)), key(VK_BACK, 0x0E, KEYEVENTF_KEYUP)]);
    }
    for unit in r.text.encode_utf16() {
        all.extend([key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE), key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
    }
    send(&all);
    RETYPED.store(millis(), Ordering::Relaxed);
}

/// Asked only when a correction is about to happen: not in a password field, not in a code editor on a web
/// page, and not among lines of code.
fn may_correct() -> bool {
    let start = Instant::now();
    let Some(e) = Element::focused() else { return false };
    // An app that answers slowly would hold back the typing.
    if e.secure() || start.elapsed() > Duration::from_millis(120) {
        return false;
    }
    match Native::read(&e) {
        Focus::Field(f) => !f.code_app && !paragraph_at(&f.text, f.selection.start).is_some_and(|r| speech::inside_code(&f.text, r)),
        Focus::None => true,
    }
}

// ---- The thread with the hooks ----

/// Only one side decides about a key: the worker when it starts to act, or the hook when it stops waiting.
#[derive(Clone)]
struct Gate(Arc<AtomicU8>, Sender<bool>);
impl Gate {
    fn claim(&self) -> bool {
        let first = self.0.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst).is_ok();
        if first {
            let _ = self.1.send(true);
        }
        first
    }
}
/// Windows gives a hook 300 ms.
const WAIT: Duration = Duration::from_millis(220);

enum Work {
    Press(Press, Option<Gate>),
    /// A click moves the caret.
    Click,
    Do(Box<dyn FnOnce(&mut State) + Send>),
}

/// What the hooks need to know.
#[derive(Default)]
struct Wanted {
    keys: bool,
    space: bool,
    undo: Option<Shortcut>,
    escape: Option<Box<dyn Fn() + Send>>,
}
static WANTED: Mutex<Wanted> = Mutex::new(Wanted { keys: false, space: false, undo: None, escape: None });
fn wanted() -> std::sync::MutexGuard<'static, Wanted> {
    WANTED.lock().unwrap_or_else(|e| e.into_inner())
}
const LOOK_AGAIN: u32 = WM_APP + 1;

struct Threads {
    hooks: u32,
    work: Mutex<Sender<Work>>,
}
fn threads() -> &'static Threads {
    static ALL: OnceLock<Threads> = OnceLock::new();
    ALL.get_or_init(|| {
        let (work, inbox) = channel();
        std::thread::spawn(move || worker(inbox));
        let (id, ready) = channel();
        std::thread::spawn(move || hooks(id));
        Threads { hooks: ready.recv().unwrap_or(0), work: Mutex::new(work) }
    })
}
fn give(w: Work) {
    let _ = threads().work.lock().unwrap_or_else(|e| e.into_inner()).send(w);
}

pub(super) fn on_escape(f: Option<Box<dyn Fn() + Send>>) {
    wanted().escape = f;
    look_again();
}
fn look_again() {
    let _ = unsafe { PostThreadMessageW(threads().hooks, LOOK_AGAIN, WPARAM(0), LPARAM(0)) };
}

/// Holds the hooks only while something is wanted from them.
fn hooks(id: Sender<u32>) {
    unsafe {
        let mut m = MSG::default();
        // Makes the queue, so that messages to this thread arrive.
        let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
        let _ = id.send(GetCurrentThreadId());
        let (mut keys, mut mouse): (Option<HHOOK>, Option<HHOOK>) = (None, None);
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message != LOOK_AGAIN {
                continue;
            }
            let (k, c) = {
                let w = wanted();
                (w.keys || w.escape.is_some(), w.keys)
            };
            set(&mut keys, k, WH_KEYBOARD_LL, on_key);
            set(&mut mouse, c, WH_MOUSE_LL, on_mouse);
            HOOKED.store(keys.is_some(), Ordering::Relaxed);
        }
    }
}
static HOOKED: AtomicBool = AtomicBool::new(false);
unsafe fn set(slot: &mut Option<HHOOK>, on: bool, kind: WINDOWS_HOOK_ID, f: unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT) {
    if on && slot.is_none() {
        let own = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).ok().map(Into::into);
        *slot = SetWindowsHookExW(kind, Some(f), own, 0).ok();
    } else if !on {
        if let Some(h) = slot.take() {
            let _ = UnhookWindowsHookEx(h);
        }
    }
}

unsafe extern "system" fn on_mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == 0 && matches!(wp.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        give(Work::Click);
    }
    CallNextHookEx(None, code, wp, lp)
}

unsafe extern "system" fn on_key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == 0 && matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo != OURS && pressed(k) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

/// Whether to keep the key from the other app.
fn pressed(k: &KBDLLHOOKSTRUCT) -> bool {
    let vk = VIRTUAL_KEY(k.vkCode as u16);
    if matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_MENU | VK_LMENU | VK_RMENU | VK_LWIN | VK_RWIN | VK_CAPITAL | VK_NUMLOCK) {
        return false;
    }
    let held = super::win::held;
    let extended = if k.flags.contains(LLKHF_EXTENDED) { EXTENDED } else { 0 };
    let press = Press {
        vk: vk.0,
        scan: (k.scanCode as u16 & 0xFF) | extended,
        ctrl: held(VK_CONTROL),
        alt: held(VK_MENU),
        shift: held(VK_SHIFT),
        win: held(VK_LWIN) || held(VK_RWIN),
        caps: unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0,
        window: front().0 as isize,
    };
    let may_keep = {
        let w = wanted();
        if vk == VK_ESCAPE {
            if let Some(f) = &w.escape {
                f();
            }
        }
        if !w.keys {
            return false;
        }
        (w.space && vk == VK_SPACE && !press.ctrl && !press.alt && !press.win) || is_undo(w.undo.as_ref(), &press)
    };
    if !may_keep {
        give(Work::Press(press, None));
        return false;
    }
    let (answer, reply) = channel();
    let state = Arc::new(AtomicU8::new(0));
    give(Work::Press(press, Some(Gate(state.clone(), answer))));
    // An error is an answer too: the worker let the key go without acting.
    match reply.recv_timeout(WAIT) {
        Ok(keep) => keep,
        Err(_) => state.compare_exchange(0, 2, Ordering::SeqCst, Ordering::SeqCst).is_err(),
    }
}

fn is_undo(undo: Option<&Shortcut>, p: &Press) -> bool {
    undo.is_some_and(|s| shortcut_code(&s.code) == Some(p.scan) && (s.ctrl, s.alt, s.shift, s.meta) == (p.ctrl, p.alt, p.shift, p.win))
}

// ---- The thread that thinks ----

#[derive(Default)]
struct State {
    choice: Correction,
    pairs: Vec<Pair>,
    installed: Vec<String>,
    current: Option<usize>,
    reliable: bool,
    asked: Option<Instant>,
    typing: Typing,
    /// Whether the field with the keyboard is a password. Asked at the first key after a click, a Tab or a
    /// change of app.
    secret: Option<bool>,
    /// The shortcut corrected something and nothing was typed since.
    fixed: bool,
    undo_fixed: Option<Box<dyn Fn() + Send>>,
}

fn worker(inbox: Receiver<Work>) {
    com();
    let mut s = State::default();
    while let Ok(w) = inbox.recv() {
        match w {
            Work::Press(p, gate) => s.press(p, gate),
            Work::Click => s.forget(),
            Work::Do(f) => f(&mut s),
        }
    }
}

/// Runs `f` on the worker and waits a little for its answer.
fn ask<T: Send + 'static>(f: impl FnOnce(&mut State) -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = channel();
    give(Work::Do(Box::new(move |s| drop(tx.send(f(s))))));
    rx.recv_timeout(Duration::from_secs(2)).ok()
}

impl State {
    fn pair(&self) -> Option<&Pair> {
        self.pairs.get(self.current?)
    }
    fn forget(&mut self) {
        self.typing.forget();
        self.fixed = false;
        self.secret = None;
    }

    fn press(&mut self, p: Press, gate: Option<Gate>) {
        if BUSY.load(Ordering::Relaxed) || !self.choice.on {
            return self.forget();
        }
        let claim = || gate.as_ref().is_some_and(Gate::claim);
        let window = HWND(p.window as _);
        let pid = pid_of(window);
        if self.typing.in_app(Some(pid as i32)) {
            self.forget();
        }
        if is_undo(self.choice.undo.as_ref(), &p) {
            if self.typing.can_undo() && claim() {
                if let Some(r) = self.typing.undo() {
                    retype(&r);
                    self.go_on_in(r.to);
                }
                return;
            }
            if self.fixed && claim() {
                self.fixed = false;
                if let Some(f) = &self.undo_fixed {
                    f();
                }
                return;
            }
        }
        self.fixed = false;
        if !self.choice.auto || !self.reliable || p.ctrl || p.alt || p.win || pid == std::process::id() || code_app(pid) {
            return self.typing.forget();
        }
        if *self.secret.get_or_insert_with(|| Element::focused().is_none_or(|e| e.secure())) {
            return self.typing.forget();
        }
        match VIRTUAL_KEY(p.vk) {
            VK_BACK => self.typing.backspace(),
            VK_SPACE => self.space(p.caps, &claim),
            // Moves to another field, or to another place in this one.
            VK_TAB | VK_RETURN | VK_ESCAPE => self.forget(),
            _ => {
                let (text, _) = types(current_layout(window), p.vk, p.scan & 0xFF, p.shift, p.caps);
                if text.is_empty() { self.forget() } else { self.typing.text(&text) }
            }
        }
    }

    fn space(&mut self, caps: bool, claim: &dyn Fn() -> bool) {
        let Some(pair) = self.current.and_then(|i| self.pairs.get(i)) else { return };
        let Some(fix) = self.typing.space(pair, caps, self.choice.words) else { return };
        // Caps Lock is what typed English in the Hebrew layout. Off, so that typing goes on in Hebrew.
        let caps = caps && fix.to == To::Second && !pair.second.has_capitals();
        if !may_correct() || !claim() {
            return self.typing.forget();
        }
        let r = self.typing.apply(fix);
        retype(&r);
        self.go_on_in(r.to);
        if caps {
            caps_lock_off();
        }
    }

    fn go_on_in(&self, to: To) {
        if let Some(p) = self.pair() {
            select_layout(&p.layout(to).id);
        }
    }

    fn read_layouts(&mut self) {
        let found = installed();
        let mut ids: Vec<String> = found.iter().map(|l| name_of(*l)).collect();
        // Windows may put the one in use first, which is no change.
        ids.sort();
        if ids != self.installed {
            self.installed = ids;
            self.pairs.clear();
            for i in 0..found.len() {
                for other in &found[i + 1..] {
                    if let (Some(a), Some(b)) = (read_layout(found[i]), read_layout(*other)) {
                        self.pairs.extend(Pair::new(a, b, Box::new(Speller::default())));
                    }
                }
            }
            self.asked = None;
        }
        let chosen = self.pairs.iter().position(|p| Some(p.id()) == self.choice.pair);
        let current = chosen.or((!self.pairs.is_empty()).then_some(0));
        if current != self.current || self.asked.is_none() {
            self.current = current;
            self.reliable = false;
            self.asked = None;
            self.forget();
        }
        if !self.reliable && self.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            self.asked = Some(Instant::now());
            self.reliable = self.pair().is_some_and(Pair::reliable);
        }
    }

    fn watch(&mut self) {
        {
            let mut w = wanted();
            w.keys = self.choice.on;
            w.space = self.choice.auto && self.reliable;
            w.undo = self.choice.undo.clone();
        }
        look_again();
        if !self.choice.on {
            self.forget();
        }
    }

    fn describe(&self) -> KeyboardState {
        let name = |l: &Layout| name_in(self.choice.language, &l.language);
        KeyboardState {
            pairs: self.pairs.iter().map(|p| (p.id(), format!("{} ⇄ {}", name(&p.first), name(&p.second)))).collect(),
            pair: self.pair().map(Pair::id),
            reliable: self.reliable,
            other_running: false,
            watching: HOOKED.load(Ordering::Relaxed) && self.choice.on,
        }
    }
}

/// Called with every change of the settings and every few seconds. `undo` puts back what the shortcut
/// corrected.
pub fn keep_correcting(_: &tauri::AppHandle, choice: Correction, undo: impl Fn() + Send + 'static) -> Option<KeyboardState> {
    ask(move |s| {
        if s.choice != choice {
            s.choice = choice;
            s.forget();
        }
        s.undo_fixed = Some(Box::new(undo));
        s.read_layouts();
        s.watch();
        s.describe()
    })
}

/// `None` when there are no two layouts to convert between, or nothing answered.
pub fn convert(_: &tauri::AppHandle, text: String, force: bool) -> Option<(String, Option<To>)> {
    ask(move |s| s.pair().map(|p| p.convert(&text, force)))?
}

/// The shortcut corrected a field: typing goes on in the right layout, and the undo shortcut is ready.
pub fn corrected(_: &tauri::AppHandle, to: To, can_undo: bool) {
    ask(move |s| {
        s.forget();
        s.fixed = can_undo;
        s.go_on_in(to);
    });
}

/// fishy is writing into a field, so the keyboard side waits.
pub fn writing(_: &tauri::AppHandle, on: bool) {
    BUSY.store(on, Ordering::Relaxed);
    if on {
        // A correction that was just typed needs a moment to reach the field.
        let since = millis().saturating_sub(RETYPED.load(Ordering::Relaxed));
        if RETYPED.load(Ordering::Relaxed) != 0 {
            std::thread::sleep(Duration::from_millis(250u64.saturating_sub(since)));
        }
    } else {
        ask(State::forget);
    }
}
