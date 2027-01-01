//! The keyboard side of layout correction on a Mac: which layouts are installed, the system's
//! dictionaries, and the key presses. Key presses are read only while correction is on. The current word
//! and up to eight before it stay in memory, and are never stored, logged or sent anywhere. macOS does not
//! deliver key presses from password fields. Everything here lives on the main thread, because the
//! system's keyboard and spelling interfaces require it.
use super::macos::{code_app, Element, Native};
use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFRelease, CFType, CFTypeRef, TCFType};
use core_foundation::data::{CFData, CFDataRef};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation, EventField};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use objc2_app_kit::{NSRunningApplication, NSSpellChecker, NSWorkspace};
use objc2_foundation::{NSLocale, NSString};
use panel_core::controller::Focus;
use panel_core::layout::{Dictionary, Layout, Pair, Retype, Stroke, To, Typing, EXTRA_KEYS, MAIN_KEYS};
use panel_core::shortcut::Shortcut;
use panel_core::speech;
use panel_core::text::paragraph_at;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// On every key press that fishy makes, so that it never reacts to itself.
pub const OURS: i64 = 0x66_6973_6879;
/// The separate app that fishy's correction came from. Two of them would correct twice.
const OTHER: &str = "com.local.hebrewlayoutfixer";

const SHIFT: u64 = 1 << 17;
const CONTROL: u64 = 1 << 18;
const OPTION: u64 = 1 << 19;
const COMMAND: u64 = 1 << 20;
const CAPS: u64 = 1 << 16;
const SPACE: u16 = 49;
const DELETE: u16 = 51;

type Tap = extern "C" fn(*const c_void, u32, *mut c_void, *mut c_void) -> *mut c_void;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, f: Tap, info: *mut c_void) -> *mut c_void;
    fn CGEventTapEnable(port: *mut c_void, on: bool);
    fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> i64;
    fn CGEventGetFlags(event: *mut c_void) -> u64;
    fn CGEventKeyboardGetUnicodeString(event: *mut c_void, max: usize, len: *mut usize, out: *mut u16);
    fn CFMachPortCreateRunLoopSource(a: *const c_void, port: *mut c_void, order: isize) -> *mut c_void;
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopAddSource(l: *mut c_void, s: *mut c_void, mode: CFStringRef);
    static kCFRunLoopCommonModes: CFStringRef;
}
#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
    fn TISCreateInputSourceList(filter: CFDictionaryRef, all: u8) -> CFArrayRef;
    fn TISGetInputSourceProperty(source: CFTypeRef, key: CFStringRef) -> *const c_void;
    fn TISSelectInputSource(source: CFTypeRef) -> i32;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> CFTypeRef;
    fn UCKeyTranslate(layout: *const u8, key: u16, action: u16, mods: u32, kind: u32, options: u32, dead: *mut u32, max: usize, len: *mut usize, out: *mut u16) -> i32;
    fn LMGetKbdType() -> u8;
    static kTISPropertyInputSourceType: CFStringRef;
    static kTISTypeKeyboardLayout: CFStringRef;
    static kTISPropertyInputSourceID: CFStringRef;
    static kTISPropertyUnicodeKeyLayoutData: CFStringRef;
    static kTISPropertyInputSourceLanguages: CFStringRef;
}
#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const i8) -> *mut c_void;
    fn IOServiceGetMatchingService(port: u32, matching: *mut c_void) -> u32;
    fn IOServiceOpen(service: u32, task: u32, kind: u32, connect: *mut u32) -> i32;
    fn IOServiceClose(connect: u32) -> i32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IOHIDSetModifierLockState(connect: u32, which: i32, on: bool) -> i32;
    static mach_task_self_: u32;
}

/// What the person chose, as far as the keyboard is concerned.
#[derive(Clone, Default, PartialEq)]
pub struct Correction {
    pub on: bool,
    /// By itself while typing. Off while the separate app runs.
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
    /// The Mac has a dictionary for both languages, so correcting by itself is safe.
    pub reliable: bool,
    pub other_running: bool,
    pub watching: bool,
}

#[derive(Default)]
struct State {
    choice: Correction,
    pairs: Vec<Pair>,
    installed: Vec<String>,
    current: Option<usize>,
    reliable: bool,
    asked: Option<Instant>,
    other: bool,
    typing: Typing,
    port: Option<*mut c_void>,
    /// The shortcut corrected something and nothing was typed since.
    fixed: bool,
    undo_fixed: Option<Box<dyn Fn()>>,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}
/// While fishy writes into a field, nothing else may.
static BUSY: AtomicBool = AtomicBool::new(false);
static RETYPED: AtomicU64 = AtomicU64::new(0);

fn millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Runs `f` on the main thread and waits a little for its answer.
fn on_main<T: Send + 'static>(app: &tauri::AppHandle, f: impl FnOnce(&mut State) -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        STATE.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                let _ = tx.send(f(&mut s));
            }
        })
    })
    .ok()?;
    rx.recv_timeout(Duration::from_secs(2)).ok()
}

struct Speller;
impl Dictionary for Speller {
    fn languages(&self) -> Vec<String> {
        NSSpellChecker::sharedSpellChecker().availableLanguages().iter().map(|l| l.to_string()).collect()
    }
    fn has(&self, word: &str, language: &str) -> bool {
        let (word, language) = (NSString::from_str(word), NSString::from_str(language));
        unsafe { NSSpellChecker::sharedSpellChecker().checkSpellingOfString_startingAt_language_wrap_inSpellDocumentWithTag_wordCount(&word, 0, Some(&language), false, 0, std::ptr::null_mut()) }.length == 0
    }
}

/// The key code of a key named by what it types on a US keyboard.
fn key_code(key: char) -> Option<u16> {
    const CODES: [u16; 47] = [
        12, 13, 14, 15, 17, 16, 32, 34, 31, 35, 33, 30, 0, 1, 2, 3, 5, 4, 38, 40, 37, 41, 39, 6, 7, 8, 9, 11, 45, 46, 43, 47, 44, // main
        50, 42, 27, 24, 18, 19, 20, 21, 23, 22, 26, 28, 25, 29, // extra
    ];
    MAIN_KEYS.chars().chain(EXTRA_KEYS.chars()).position(|k| k == key).map(|i| CODES[i])
}

/// The key code of a recorded shortcut's key.
fn shortcut_code(code: &str) -> Option<u16> {
    if let Some(k) = code.strip_prefix("Key").or(code.strip_prefix("Digit")) {
        return key_code(k.chars().next()?.to_ascii_lowercase());
    }
    let named = [("Minus", '-'), ("Equal", '='), ("BracketLeft", '['), ("BracketRight", ']'), ("Backslash", '\\'), ("Semicolon", ';'), ("Quote", '\''), ("Comma", ','), ("Period", '.'), ("Slash", '/'), ("Backquote", '`')];
    if let Some((_, k)) = named.iter().find(|n| n.0 == code) {
        return key_code(*k);
    }
    const F: [u16; 20] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90];
    if let Some(n) = code.strip_prefix('F').and_then(|n| n.parse::<usize>().ok()) {
        return F.get(n.checked_sub(1)?).copied();
    }
    [("Space", SPACE), ("Backspace", DELETE), ("Delete", 117), ("Home", 115), ("End", 119), ("PageUp", 116), ("PageDown", 121), ("ArrowLeft", 123), ("ArrowRight", 124), ("ArrowDown", 125), ("ArrowUp", 126)]
        .iter()
        .find(|k| k.0 == code)
        .map(|k| k.1)
}

/// `mods` as UCKeyTranslate takes them: 2 is Shift, 4 is Caps Lock.
fn translate(data: &[u8], keys: &[(u16, u32)], options: u32) -> (String, bool) {
    let (mut dead, mut text) = (0u32, String::new());
    for (key, mods) in keys {
        let (mut len, mut out) = (0usize, [0u16; 8]);
        let ok = unsafe { UCKeyTranslate(data.as_ptr(), *key, 0, *mods, LMGetKbdType() as u32, options, &mut dead, 8, &mut len, out.as_mut_ptr()) } == 0;
        if ok {
            text.push_str(&String::from_utf16_lossy(&out[..len.min(8)]));
        }
    }
    let waiting = text.is_empty() && dead != 0;
    (text, waiting)
}

fn sources(only: Option<&str>) -> Vec<CFType> {
    unsafe {
        let (key, value) = match only {
            Some(id) => (kTISPropertyInputSourceID, CFString::new(id)),
            None => (kTISPropertyInputSourceType, CFString::wrap_under_get_rule(kTISTypeKeyboardLayout)),
        };
        let filter = CFDictionary::from_CFType_pairs(&[(CFString::wrap_under_get_rule(key).as_CFType(), value.as_CFType())]);
        let list = TISCreateInputSourceList(filter.as_concrete_TypeRef(), 0);
        if list.is_null() {
            return vec![];
        }
        CFArray::<CFType>::wrap_under_create_rule(list).iter().map(|s| s.clone()).collect()
    }
}
fn layout_data(source: CFTypeRef) -> Option<Vec<u8>> {
    unsafe {
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        (!data.is_null()).then(|| CFData::wrap_under_get_rule(data as CFDataRef).bytes().to_vec())
    }
}
fn source_id(source: &CFType) -> Option<String> {
    unsafe {
        let id = TISGetInputSourceProperty(source.as_CFTypeRef(), kTISPropertyInputSourceID);
        (!id.is_null()).then(|| CFString::wrap_under_get_rule(id as CFStringRef).to_string())
    }
}
fn read_layout(source: &CFType) -> Option<Layout> {
    let data = layout_data(source.as_CFTypeRef())?;
    let language = unsafe {
        let all = TISGetInputSourceProperty(source.as_CFTypeRef(), kTISPropertyInputSourceLanguages);
        if all.is_null() {
            return None;
        }
        CFArray::<CFType>::wrap_under_get_rule(all as CFArrayRef).get(0)?.downcast::<CFString>()?.to_string()
    };
    let typed = move |keys: &[Stroke]| {
        let codes: Vec<(u16, u32)> = keys.iter().filter_map(|(k, shift)| Some((key_code(*k)?, if *shift { 2 } else { 0 }))).collect();
        translate(&data, &codes, 0)
    };
    Layout::new(source_id(source)?, language, Box::new(typed))
}

fn select_layout(id: &str) {
    #[cfg(debug_assertions)]
    if check::DRY.load(Ordering::Relaxed) {
        return println!("select {id}");
    }
    if let Some(s) = sources(Some(id)).first() {
        unsafe { TISSelectInputSource(s.as_CFTypeRef()) };
    }
}

/// What the layout in use really types. With Caps Lock, the Hebrew one reports English letters.
fn really_typed(key: u16, flags: u64) -> Option<String> {
    let data = unsafe {
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return None;
        }
        let data = layout_data(source);
        CFRelease(source);
        data?
    };
    let mods = if flags & CAPS != 0 { 4 } else { 0 } | if flags & SHIFT != 0 { 2 } else { 0 };
    // 1: accent keys type at once.
    Some(translate(&data, &[(key, mods)], 1).0)
}

fn caps_lock_off() {
    unsafe {
        let service = IOServiceGetMatchingService(0, IOServiceMatching(c"IOHIDSystem".as_ptr()));
        let mut connect = 0;
        if IOServiceOpen(service, mach_task_self_, 1, &mut connect) == 0 {
            IOHIDSetModifierLockState(connect, 1, false);
            IOServiceClose(connect);
        }
        IOObjectRelease(service);
    }
}

fn retype(r: &Retype) {
    #[cfg(debug_assertions)]
    if check::DRY.load(Ordering::Relaxed) {
        return println!("erase {} type {:?} to {:?}", r.erase, r.text, r.to);
    }
    let Ok(source) = CGEventSource::new(CGEventSourceStateID::Private) else { return };
    let post = |key: u16, text: Option<&[u16]>| {
        for down in [true, false] {
            let Ok(e) = CGEvent::new_keyboard_event(source.clone(), key, down) else { continue };
            e.set_flags(CGEventFlags::empty());
            e.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OURS);
            if let Some(t) = text {
                e.set_string_from_utf16_unchecked(t);
            }
            e.post(CGEventTapLocation::Session);
        }
    };
    for _ in 0..r.erase {
        post(DELETE, None);
    }
    // One event holds up to 20 units.
    for part in r.text.encode_utf16().collect::<Vec<_>>().chunks(20) {
        post(0, Some(part));
    }
    RETYPED.store(millis(), Ordering::Relaxed);
}

/// Asked only when a correction is about to happen: not in a password field, not in a code editor on a web
/// page, and not among lines of code.
fn may_correct() -> bool {
    #[cfg(debug_assertions)]
    if check::DRY.load(Ordering::Relaxed) {
        return true;
    }
    let start = Instant::now();
    let Some(e) = Element::focused() else { return true };
    // An app that answers slowly would hold back the typing.
    if e.secure() || start.elapsed() > Duration::from_millis(150) {
        return false;
    }
    match Native::read(&e) {
        Focus::Field(f) => !f.code_app && !paragraph_at(&f.text, f.selection.start).is_some_and(|r| speech::inside_code(&f.text, r)),
        Focus::None => true,
    }
}

extern "C" fn on_event(_: *const c_void, kind: u32, event: *mut c_void, _: *mut c_void) -> *mut c_void {
    let swallow = STATE.with(|s| s.try_borrow_mut().is_ok_and(|mut s| s.event(kind, event)));
    if swallow { std::ptr::null_mut() } else { event }
}

impl State {
    fn pair(&self) -> Option<&Pair> {
        self.pairs.get(self.current?)
    }

    fn forget(&mut self) {
        self.typing.forget();
        self.fixed = false;
    }

    /// Whether to keep the event from the other app.
    fn event(&mut self, kind: u32, event: *mut c_void) -> bool {
        // The system turned the watch off, because an answer took too long.
        if kind >= 0xFFFF_FFFE {
            if let Some(p) = self.port.filter(|_| self.choice.on) {
                unsafe { CGEventTapEnable(p, true) };
            }
            self.forget();
            return false;
        }
        if unsafe { CGEventGetIntegerValueField(event, EventField::EVENT_SOURCE_USER_DATA) } == OURS {
            return false;
        }
        // A click moves the caret.
        if kind != 10 || BUSY.load(Ordering::Relaxed) || !self.choice.on || unsafe { IsSecureEventInputEnabled() } != 0 {
            self.forget();
            return false;
        }
        let front = NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier());
        if self.typing.in_app(front) {
            self.fixed = false;
        }
        let (flags, key) = unsafe { (CGEventGetFlags(event), CGEventGetIntegerValueField(event, EventField::KEYBOARD_EVENT_KEYCODE) as u16) };
        if self.is_undo(key, flags) {
            if let Some(r) = self.typing.undo() {
                retype(&r);
                self.go_on_in(r.to);
                return true;
            }
            if std::mem::take(&mut self.fixed) {
                if let Some(f) = &self.undo_fixed {
                    f();
                }
                return true;
            }
        }
        self.fixed = false;
        if !self.choice.auto || self.other || !self.reliable || flags & (COMMAND | CONTROL | OPTION) != 0 || front.is_some_and(|p| p == std::process::id() as i32 || (code_app(p) && !cfg!(debug_assertions))) {
            self.typing.forget();
            return false;
        }
        match key {
            DELETE => self.typing.backspace(),
            SPACE => return self.space(flags & CAPS != 0),
            _ => {
                let (mut len, mut out) = (0usize, [0u16; 4]);
                unsafe { CGEventKeyboardGetUnicodeString(event, 4, &mut len, out.as_mut_ptr()) };
                let mut typed = String::from_utf16_lossy(&out[..len.min(4)]);
                if flags & CAPS != 0 {
                    typed = really_typed(key, flags).unwrap_or(typed);
                }
                // Shift with a letter types nothing in the Hebrew layout: the field is as it was.
                if typed.is_empty() && flags & SHIFT != 0 && MAIN_KEYS.chars().any(|k| key_code(k) == Some(key)) {
                    return false;
                }
                self.typing.text(&typed);
            }
        }
        false
    }

    fn space(&mut self, caps: bool) -> bool {
        let Some(pair) = self.current.and_then(|i| self.pairs.get(i)) else { return false };
        let Some(fix) = self.typing.space(pair, caps, self.choice.words) else { return false };
        if !may_correct() {
            self.typing.forget();
            return false;
        }
        // Caps Lock is what typed English in the Hebrew layout. Off, so that typing goes on in Hebrew.
        let caps = caps && fix.to == To::Second && !pair.second.has_capitals();
        let r = self.typing.apply(fix);
        retype(&r);
        self.go_on_in(r.to);
        if caps {
            caps_lock_off();
        }
        true
    }

    fn go_on_in(&self, to: To) {
        if let Some(p) = self.pair() {
            select_layout(&p.layout(to).id);
        }
    }

    fn read_layouts(&mut self) {
        let found = sources(None);
        let ids: Vec<String> = found.iter().filter_map(source_id).collect();
        if ids != self.installed {
            self.installed = ids;
            self.pairs.clear();
            for i in 0..found.len() {
                for other in &found[i + 1..] {
                    if let (Some(a), Some(b)) = (read_layout(&found[i]), read_layout(other)) {
                        self.pairs.extend(Pair::new(a, b, Box::new(Speller)));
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

    /// Watching key presses needs the Accessibility permission. It is not asked for here: a request without
    /// the permission could bring up the system's prompt.
    fn watch(&mut self) {
        let wanted = self.choice.on && unsafe { accessibility_sys::AXIsProcessTrusted() };
        if let Some(p) = self.port {
            unsafe { CGEventTapEnable(p, wanted) };
        } else if wanted {
            let mask = 1 << 10 | 1 << 1 | 1 << 3;
            unsafe {
                let port = CGEventTapCreate(1, 0, 0, mask, on_event, std::ptr::null_mut());
                if !port.is_null() {
                    CFRunLoopAddSource(CFRunLoopGetMain(), CFMachPortCreateRunLoopSource(std::ptr::null(), port, 0), kCFRunLoopCommonModes);
                    CGEventTapEnable(port, true);
                    self.port = Some(port);
                }
            }
        }
        if !wanted {
            self.forget();
        }
    }

    fn is_undo(&self, key: u16, flags: u64) -> bool {
        self.choice.undo.as_ref().is_some_and(|s| {
            let held = [(s.ctrl, CONTROL), (s.alt, OPTION), (s.shift, SHIFT), (s.meta, COMMAND)];
            shortcut_code(&s.code) == Some(key) && held.iter().all(|(on, bit)| *on == (flags & bit != 0))
        })
    }

    fn describe(&self) -> KeyboardState {
        let own = NSLocale::localeWithLocaleIdentifier(&NSString::from_str(self.choice.language));
        let name = |l: &Layout| own.localizedStringForLocaleIdentifier(&NSString::from_str(&l.language)).to_string();
        KeyboardState {
            pairs: self.pairs.iter().map(|p| (p.id(), format!("{} ⇄ {}", name(&p.first), name(&p.second)))).collect(),
            pair: self.pair().map(Pair::id),
            reliable: self.reliable,
            other_running: self.other,
            watching: self.port.is_some() && self.choice.on,
        }
    }
}

/// Called with every change of the settings and every few seconds. `undo` puts back what the shortcut
/// corrected.
pub fn keep_correcting(app: &tauri::AppHandle, choice: Correction, undo: impl Fn() + Send + 'static) -> Option<KeyboardState> {
    on_main(app, move |s| {
        if s.choice != choice {
            s.choice = choice;
            s.forget();
        }
        s.undo_fixed = Some(Box::new(undo));
        s.other = !NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(OTHER)).is_empty();
        s.read_layouts();
        s.watch();
        s.describe()
    })
}

/// `None` when there are no two layouts to convert between, or nothing answered.
pub fn convert(app: &tauri::AppHandle, text: String, force: bool) -> Option<(String, Option<To>)> {
    on_main(app, move |s| s.pair().map(|p| p.convert(&text, force)))?
}

/// The shortcut corrected a field: typing goes on in the right layout, and the undo shortcut is ready.
pub fn corrected(app: &tauri::AppHandle, to: To, can_undo: bool) {
    on_main(app, move |s| {
        s.forget();
        s.fixed = can_undo;
        s.go_on_in(to);
    });
}

/// fishy is writing into a field, so the keyboard side waits.
pub fn writing(app: &tauri::AppHandle, on: bool) {
    BUSY.store(on, Ordering::Relaxed);
    if on {
        // A correction that was just typed needs a moment to reach the field.
        let since = millis().saturating_sub(RETYPED.load(Ordering::Relaxed));
        std::thread::sleep(Duration::from_millis(250u64.saturating_sub(since)));
    } else {
        on_main(app, |s| s.forget());
    }
}

pub fn secure_typing() -> bool {
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// `fishy --keyboard-check` in a debug build: reads the installed layouts and feeds made-up key presses to the
/// code above. Nothing is watched, typed or selected.
#[cfg(debug_assertions)]
pub mod check {
    use super::*;
    pub static DRY: AtomicBool = AtomicBool::new(false);
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *mut c_void;
        fn CGEventKeyboardSetUnicodeString(event: *mut c_void, len: usize, text: *const u16);
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
    }
    fn press(s: &mut State, key: u16, text: &str, flags: u64) -> bool {
        let units: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let e = CGEventCreateKeyboardEvent(std::ptr::null(), key, true);
            CGEventKeyboardSetUnicodeString(e, units.len(), units.as_ptr());
            CGEventSetFlags(e, flags);
            let kept = s.event(10, e);
            CFRelease(e);
            kept
        }
    }
    pub fn run() {
        for s in sources(None) {
            let Some(l) = read_layout(&s) else { continue };
            let typed: Vec<_> = panel_core::layout::strokes().map(|k| l.types(&[k])).collect();
            println!("{}", serde_json::json!([l.id, l.language, typed]));
        }
        DRY.store(true, Ordering::Relaxed);
        STATE.with_borrow_mut(|s| {
            s.choice = Correction { on: true, auto: true, words: 3, pair: None, language: "en", undo: Shortcut::parse("Super+Z", true) };
            s.read_layouts();
            println!("{}", serde_json::json!(s.describe()));
            let write = |s: &mut State, t: &str| {
                for c in t.chars() {
                    let key = if c == ' ' { SPACE } else { key_code(c).unwrap_or(0) };
                    if press(s, key, &c.to_string(), 0) {
                        println!("kept back a Space");
                    }
                }
            };
            write(s, "cut bcsue t, ");
            println!("undo: {}", press(s, 6, "z", COMMAND));
            println!("second undo: {}", press(s, 6, "z", COMMAND));
            write(s, "please send me the report ");
            write(s, "cut bcsue");
            press(s, 123, "\u{f702}", 0);
            write(s, " t, ");
            press(s, 9, "v", COMMAND);
            write(s, "טםו גם מםא ");
            s.other = true;
            write(s, "akuo nv eurv ");
            s.other = false;
            s.fixed = true;
            s.undo_fixed = Some(Box::new(|| println!("shortcut's correction taken back")));
            println!("undo: {}", press(s, 6, "z", COMMAND));
        });
    }
}
