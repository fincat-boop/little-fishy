//! Windows: fields through UI Automation, writing through the clipboard and Ctrl+V, and a panel that never
//! takes the keyboard. The typing itself is in windows_keyboard.rs.
use super::{Platform, Written};
use panel_core::controller::{Field, Focus, Replacement};
use panel_core::place::{Display, Rect};
use panel_core::speech;
use panel_core::text::{len16, same_text, slice, Range};
use std::cell::OnceCell;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows::core::{w, Interface, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Globalization::{GetUserDefaultUILanguage, ISpellChecker, ISpellCheckerFactory, LCIDToLocaleName, SpellCheckerFactory};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, SAFEARRAY};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenProcess, QueryFullProcessImageNameW, SetEvent, WaitForSingleObject, INFINITE, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;

/// On every key press that fishy makes, so that it never reacts to itself.
pub(super) const OURS: usize = 0x6669_7368;
/// Longer documents are left alone: reading them ten times a second would slow the other app.
const MAX_FIELD: usize = 100_000;

pub struct Native;

// ---- The system around the app ----

/// Another copy of this app. That one then opens its settings, because a second start means that the person
/// is looking for it.
pub fn already_running() -> bool {
    unsafe {
        // Kept open until the app ends.
        let Ok(_) = CreateMutexW(None, false, w!("Local\\local.fishy.translate")) else { return false };
        let other = GetLastError() == ERROR_ALREADY_EXISTS;
        if other {
            if let Ok(e) = opened_again() {
                let _ = SetEvent(e);
            }
        }
        other
    }
}
unsafe fn opened_again() -> windows::core::Result<HANDLE> {
    CreateEventW(None, false, false, w!("Local\\local.fishy.translate.open"))
}
/// Calls `f` each time the person starts the app again.
pub fn on_open_again(f: impl Fn() + Send + 'static) {
    std::thread::spawn(move || unsafe {
        let Ok(e) = opened_again() else { return };
        while WaitForSingleObject(e, INFINITE).0 == 0 {
            f();
        }
    });
}

/// The language that the person uses Windows in, such as "en-US".
pub fn language() -> Option<String> {
    let mut name = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut name), 0) } as usize;
    Some(String::from_utf16_lossy(&name[..n.checked_sub(1)?]))
}

/// Bytes free for this user on the disk that holds `path`.
pub fn free_space(path: &std::path::Path) -> Option<u64> {
    let mut free = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(path), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// Only for the fixed addresses in `panel_core::model`.
pub fn open_in_browser(page: &'static str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(page), None, None, SW_SHOWNORMAL) };
}

/// The engine and the download end together with the app, also when it crashes: Windows closes the job.
pub fn tie(child: &std::process::Child) {
    static JOB: OnceLock<Option<isize>> = OnceLock::new();
    let job = JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits as *const _ as *const _, size_of_val(&limits) as u32).ok()?;
        Some(job.0 as isize)
    });
    if let Some(job) = job {
        let _ = unsafe { AssignProcessToJobObject(HANDLE(*job as _), HANDLE(child.as_raw_handle())) };
    }
}

/// The taskbar and the apps have a light and a dark mode each.
fn light(what: PCWSTR) -> bool {
    let (mut value, mut size) = (1u32, 4u32);
    let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, path, what, RRF_RT_REG_DWORD, None, Some(&mut value as *mut _ as *mut _), Some(&mut size)) };
    found.is_err() || value != 0
}
/// So that the icon can be the other way.
pub fn light_taskbar() -> bool {
    light(w!("SystemUsesLightTheme"))
}
fn dark_apps() -> bool {
    !light(w!("AppsUseLightTheme"))
}

/// Windows lets any app read and write the fields of other apps, except those that run as administrator.
pub fn request_accessibility() {}

/// Every thread here that uses COM joins the same multithreaded apartment.
pub(super) fn com() {
    thread_local!(static READY: OnceCell<()> = const { OnceCell::new() });
    READY.with(|r| {
        r.get_or_init(|| {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        });
    });
}

pub(super) fn speller(language: &str) -> Option<ISpellChecker> {
    com();
    unsafe {
        let all: ISpellCheckerFactory = CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let tag = HSTRING::from(language);
        all.IsSupported(&tag).is_ok_and(|b| b.as_bool()).then(|| all.CreateSpellChecker(&tag).ok())?
    }
}
pub(super) fn spelled(checker: &ISpellChecker, word: &str) -> bool {
    unsafe {
        let Ok(errors) = checker.Check(&HSTRING::from(word)) else { return true };
        let mut one = None;
        let _ = errors.Next(&mut one);
        one.is_none()
    }
}

/// The words that the system's own dictionary does not have. It works on this computer.
pub fn unknown_words(_: &tauri::AppHandle, words: Vec<String>, language: &'static str) -> Vec<String> {
    if words.is_empty() {
        return vec![];
    }
    let tags: &[&str] = match language {
        "he" => &["he-IL", "he"],
        "en" => &["en-US", "en-GB", "en"],
        other => &[other],
    };
    let Some(checker) = tags.iter().find_map(|t| speller(t)) else { return vec![] };
    words.into_iter().filter(|w| !spelled(&checker, w)).collect()
}

// ---- Which app and which field ----

pub(super) fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}
pub(super) fn front() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// Code editors, terminals and database tools, by the name of their program.
fn is_code_program(name: &str) -> bool {
    const APPS: [&str; 52] = [
        "code", "code - insiders", "vscodium", "cursor", "windsurf", "trae", "devenv", "idea64", "pycharm64", "webstorm64", "phpstorm64",
        "goland64", "clion64", "rider64", "rubymine64", "datagrip64", "rustrover64", "studio64", "zed", "sublime_text", "sublime_merge",
        "notepad++", "vim", "gvim", "nvim", "nvim-qt", "neovide", "emacs", "runemacs", "windowsterminal", "conhost", "openconsole", "cmd",
        "powershell", "pwsh", "powershell_ise", "bash", "wsl", "ubuntu", "wezterm-gui", "alacritty", "hyper", "tabby", "warp", "putty", "kitty",
        "mintty", "ssms", "azuredatastudio", "dbeaver", "pgadmin4", "rstudio",
    ];
    let name = name.to_lowercase();
    APPS.contains(&name.strip_suffix(".exe").unwrap_or(&name))
}

/// Remembers the last answer, because this is asked ten times a second.
pub(super) fn code_app(pid: u32) -> bool {
    static LAST: Mutex<(u32, bool)> = Mutex::new((0, false));
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 != pid {
        *last = (pid, program(pid).is_some_and(|n| is_code_program(&n)));
    }
    last.1
}
fn program(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut name, mut len) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(p);
        let path = String::from_utf16_lossy(&name[..len as usize]);
        ok.then(|| path.rsplit('\\').next().unwrap_or("").to_string())
    }
}

fn automation() -> Option<IUIAutomation> {
    thread_local!(static UIA: OnceCell<Option<IUIAutomation>> = const { OnceCell::new() });
    com();
    UIA.with(|u| {
        u.get_or_init(|| unsafe {
            let a: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
            // A hung app must not freeze the panel.
            if let Ok(two) = a.cast::<IUIAutomation2>() {
                let _ = two.SetConnectionTimeout(300);
                let _ = two.SetTransactionTimeout(300);
            }
            Some(a)
        })
        .clone()
    })
}

/// Apps end a line with "\r\n", "\r" or "\n". Everything outside this file counts one character for each.
fn lines(s: &str) -> String {
    s.replace("\r\n", "\n").replace(['\r', '\u{b}'], "\n")
}

/// Reads a SAFEARRAY of numbers and frees it.
unsafe fn numbers<T: Copy>(array: *mut SAFEARRAY) -> Vec<T> {
    if array.is_null() {
        return vec![];
    }
    let mut out = vec![];
    let mut data = std::ptr::null_mut();
    if let (Ok(a), Ok(b)) = (SafeArrayGetLBound(array, 1), SafeArrayGetUBound(array, 1)) {
        if b >= a && (*array).cbElements as usize == size_of::<T>() && SafeArrayAccessData(array, &mut data).is_ok() {
            out = std::slice::from_raw_parts(data as *const T, (b - a + 1) as usize).to_vec();
            let _ = SafeArrayUnaccessData(array);
        }
    }
    let _ = SafeArrayDestroy(array);
    out
}

/// The field with the keyboard.
pub(super) struct Element {
    uia: IUIAutomation,
    it: IUIAutomationElement,
    text: Option<IUIAutomationTextPattern>,
    /// An older kind of field, which says nothing of its text through UI Automation.
    edit: Option<Edit>,
}

/// A classic Windows text box. It answers to messages instead.
#[derive(Clone, Copy)]
struct Edit {
    window: HWND,
    /// A rich text box counts one character for the end of a line, a plain one two.
    rich: bool,
}
const EM_GETSEL: u32 = 0xB0;
const EM_SETSEL: u32 = 0xB1;
impl Edit {
    fn of(it: &IUIAutomationElement) -> Option<Edit> {
        let window = unsafe { it.CurrentNativeWindowHandle() }.ok().filter(|w| !w.is_invalid())?;
        let mut name = [0u16; 128];
        let n = unsafe { GetClassNameW(window, &mut name) } as usize;
        // "Edit", "RICHEDIT50W", "WindowsForms10.EDIT.app.0.141b42a_r6_ad1".
        let class = String::from_utf16_lossy(&name[..n]).to_lowercase();
        class.contains("edit").then_some(Edit { window, rich: class.contains("richedit") })
    }
    /// An app that hangs must not hold this one.
    fn ask(&self, message: u32, w: usize, l: isize) -> Option<usize> {
        let mut out = 0;
        let ok = unsafe { SendMessageTimeoutW(self.window, message, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 300, Some(&mut out)) };
        (ok.0 != 0).then_some(out)
    }
    fn style(&self, bit: i32) -> bool {
        unsafe { GetWindowLongW(self.window, GWL_STYLE) & bit != 0 }
    }
    fn raw(&self) -> Option<String> {
        let n = self.ask(WM_GETTEXTLENGTH, 0, 0)?;
        if n > MAX_FIELD {
            return None;
        }
        let mut text = vec![0u16; n + 1];
        let n = self.ask(WM_GETTEXT, text.len(), text.as_mut_ptr() as isize)?;
        Some(String::from_utf16_lossy(&text[..n.min(text.len())]))
    }
    /// A place counted here, as the control counts it, and the other way.
    fn inner(&self, raw: &str, at: usize) -> usize {
        if self.rich {
            return at;
        }
        let (mut ours, mut theirs, mut last) = (0, 0, '\0');
        for c in raw.chars() {
            let second = last == '\r' && c == '\n';
            if ours >= at && !second {
                break;
            }
            theirs += c.len_utf16();
            ours += if second { 0 } else { c.len_utf16() };
            last = c;
        }
        theirs
    }
    fn outer(&self, raw: &str, at: usize) -> usize {
        if self.rich {
            return at;
        }
        let units: Vec<u16> = raw.encode_utf16().take(at).collect();
        len16(&lines(&String::from_utf16_lossy(&units)))
    }
    fn selection(&self) -> Option<Range> {
        let raw = self.raw()?;
        let (mut a, mut b) = (0u32, 0u32);
        self.ask(EM_GETSEL, &mut a as *mut u32 as usize, &mut b as *mut u32 as isize)?;
        let (a, b) = (self.outer(&raw, a as usize), self.outer(&raw, b as usize));
        Some(Range { start: a, len: b.checked_sub(a)? })
    }
    fn select(&self, r: Range) -> bool {
        let Some(raw) = self.raw() else { return false };
        self.ask(EM_SETSEL, self.inner(&raw, r.start), self.inner(&raw, r.end()) as isize).is_some()
    }
    fn field(&self, e: &Element, id: u64, code: impl Fn() -> bool) -> Option<Field> {
        const READ_ONLY: i32 = 0x800;
        let (text, selection) = (lines(&self.raw()?), self.selection()?);
        let editable = !self.style(READ_ONLY) && !self.style(WS_DISABLED.0 as i32);
        slice(&text, selection)?;
        (editable || selection.len > 0).then_some(())?;
        Some(Field { id, text, selection, editable, code_app: code(), bounds: e.bounds()? })
    }
    fn choose(&self, r: Range, text: &str) -> bool {
        let before = self.selection();
        let right = self.select(r) && self.selection() == Some(r) && self.raw().is_some_and(|t| slice(&lines(&t), r).is_some_and(|now| same_text(now, text)));
        if let Some(b) = before.filter(|_| !right) {
            self.select(b);
        }
        right
    }
}

impl Element {
    pub(super) fn focused() -> Option<Element> {
        let uia = automation()?;
        let it = unsafe { uia.GetFocusedElement() }.ok()?;
        Some(Self::new(uia, it))
    }
    fn new(uia: IUIAutomation, it: IUIAutomationElement) -> Element {
        let text = unsafe { it.GetCurrentPatternAs(UIA_TextPatternId) }.ok();
        let edit = if text.is_none() { Edit::of(&it) } else { None };
        Element { uia, it, text, edit }
    }
    pub(super) fn secure(&self) -> bool {
        if self.edit.is_some_and(|e| e.style(0x20)) {
            return true;
        }
        // An app that does not answer may be hiding a password field.
        unsafe { self.it.CurrentIsPassword() }.map_or(true, |b| b.as_bool())
    }
    fn pid(&self) -> u32 {
        unsafe { self.it.CurrentProcessId() }.unwrap_or(0) as u32
    }
    fn same(&self, other: &Element) -> bool {
        unsafe { self.uia.CompareElements(&self.it, &other.it) }.is_ok_and(|b| b.as_bool())
    }
    fn id(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let parts: Vec<i32> = unsafe { self.it.GetRuntimeId().map(|a| numbers(a)).unwrap_or_default() };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.pid(), parts).hash(&mut h);
        h.finish()
    }
    fn editable(&self) -> bool {
        unsafe {
            if !self.it.CurrentIsEnabled().is_ok_and(|b| b.as_bool()) {
                return false;
            }
            if let Ok(v) = self.it.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                return v.CurrentIsReadOnly().is_ok_and(|b| !b.as_bool());
            }
            let Some(all) = self.all() else { return false };
            // Word and the like. A mixture of both is not an answer, and then nothing is written.
            all.GetAttributeValue(UIA_IsReadOnlyAttributeId).is_ok_and(|v| bool::try_from(&v).is_ok_and(|read_only| !read_only))
        }
    }
    /// Class names, identifiers and descriptions of the field and of what it sits in, as far as the
    /// browser tells. Asked once for each field.
    fn code_field(&self, id: u64) -> bool {
        static LAST: Mutex<(u64, bool)> = Mutex::new((0, false));
        // The other thread may hold it while it waits for a slow app.
        let mut kept = LAST.try_lock().ok();
        let mut fresh = (0, false);
        let last = kept.as_deref_mut().unwrap_or(&mut fresh);
        if last.0 != id {
            let own = |e: &IUIAutomationElement| unsafe {
                let all = [e.CurrentClassName(), e.CurrentAutomationId(), e.CurrentLocalizedControlType(), e.CurrentName()];
                // The name of a field can be its whole text.
                let all: Vec<String> = all.into_iter().flatten().map(|s| s.to_string()).filter(|s| s.len() < 300).collect();
                speech::is_code_field(&all.join(" "))
            };
            let mut code = own(&self.it);
            if let Ok(walker) = unsafe { self.uia.RawViewWalker() } {
                let mut above = unsafe { walker.GetParentElement(&self.it) }.ok();
                for _ in 0..5 {
                    let Some(e) = above.filter(|_| !code) else { break };
                    code = own(&e);
                    above = unsafe { walker.GetParentElement(&e) }.ok();
                }
            }
            *last = (id, code);
        }
        last.1
    }
    fn bounds(&self) -> Option<Rect> {
        unsafe { self.it.CurrentBoundingRectangle() }.ok().and_then(points)
    }

    fn all(&self) -> Option<IUIAutomationTextRange> {
        unsafe { self.text.as_ref()?.DocumentRange() }.ok()
    }
    fn chosen(&self) -> Option<IUIAutomationTextRange> {
        unsafe {
            let all = self.text.as_ref()?.GetSelection().ok()?;
            (all.Length().ok()? > 0).then(|| all.GetElement(0).ok())?
        }
    }
    /// The text of a range. `None` when it is too long.
    fn read(range: &IUIAutomationTextRange) -> Option<String> {
        let text = unsafe { range.GetText(MAX_FIELD as i32 + 1) }.ok()?;
        (text.len() <= MAX_FIELD).then(|| lines(&text.to_string()))
    }
    /// Everything before the start of `range`.
    fn before(&self, range: &IUIAutomationTextRange) -> Option<String> {
        unsafe {
            let head = self.all()?;
            head.MoveEndpointByRange(TextPatternRangeEndpoint_End, range, TextPatternRangeEndpoint_Start).ok()?;
            Self::read(&head)
        }
    }
    fn whole(&self) -> Option<String> {
        match self.edit {
            Some(e) => e.raw().map(|t| lines(&t)),
            None => Self::read(&self.all()?),
        }
    }
    fn selection(&self) -> Option<Range> {
        let chosen = self.chosen()?;
        Some(Range { start: len16(&self.before(&chosen)?), len: len16(&Self::read(&chosen)?) })
    }
    /// The place `target` units into the text, as an empty range. Apps move by characters of their own, which
    /// may be longer than one unit, so the distance is measured again after each move.
    fn place(&self, target: usize) -> Option<IUIAutomationTextRange> {
        unsafe {
            let at = self.all()?;
            at.MoveEndpointByRange(TextPatternRangeEndpoint_End, &at, TextPatternRangeEndpoint_Start).ok()?;
            for _ in 0..16 {
                let off = target as i64 - len16(&self.before(&at)?) as i64;
                if off == 0 {
                    return Some(at);
                }
                // The end first when going on, the start first when going back, so that they never cross.
                let (a, b) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
                let (one, two) = if off > 0 { (b, a) } else { (a, b) };
                if at.MoveEndpointByUnit(one, TextUnit_Character, off as i32).ok()? == 0 {
                    return None;
                }
                at.MoveEndpointByRange(two, &at, one).ok()?;
            }
            None
        }
    }
    fn range(&self, r: Range) -> Option<IUIAutomationTextRange> {
        let (start, end) = (self.place(r.start)?, self.place(r.end())?);
        unsafe { start.MoveEndpointByRange(TextPatternRangeEndpoint_End, &end, TextPatternRangeEndpoint_Start) }.ok()?;
        Some(start)
    }
    /// Selects `r`, and makes sure that it holds `text`. Some apps count characters differently in the text
    /// and in its ranges, and writing there would replace the wrong words.
    fn choose(&self, r: Range, text: &str) -> bool {
        if let Some(e) = self.edit {
            return e.choose(r, text);
        }
        let before = self.chosen();
        let Some(range) = self.range(r) else { return false };
        if !Self::read(&range).is_some_and(|t| same_text(&t, text)) {
            return false;
        }
        let right = unsafe { range.Select() }.is_ok()
            && (0..8).any(|i| {
                std::thread::sleep(Duration::from_millis(if i == 0 { 0 } else { 20 }));
                // Some apps accept the call and ignore it, so ask again, also where the selection is.
                self.selection() == Some(r) && self.chosen().and_then(|c| Self::read(&c)).is_some_and(|t| same_text(&t, text))
            });
        if !right {
            if let Some(b) = before {
                let _ = unsafe { b.Select() };
            }
        }
        right
    }
}

/// The smallest rectangle around all lines of a range.
fn around(range: &IUIAutomationTextRange) -> Option<Rect> {
    let all: Vec<f64> = unsafe { range.GetBoundingRectangles().map(|a| numbers(a)).ok()? };
    let mut lines = all.chunks_exact(4).filter(|r| r[3] > 0.0);
    let first = lines.next()?;
    let mut r = [first[0], first[1], first[0] + first[2], first[1] + first[3]];
    for l in lines {
        r = [r[0].min(l[0]), r[1].min(l[1]), r[2].max(l[0] + l[2]), r[3].max(l[1] + l[3])];
    }
    points(RECT { left: r[0] as i32, top: r[1] as i32, right: r[2] as i32, bottom: r[3] as i32 })
}

impl Native {
    pub fn new() -> Self {
        Native
    }

    pub(super) fn read(e: &Element) -> Focus {
        Self::field(e).map_or(Focus::None, Focus::Field)
    }

    fn field(e: &Element) -> Option<Field> {
        let pid = e.pid();
        if pid == 0 || pid == std::process::id() || e.secure() {
            return None;
        }
        let id = e.id();
        let code = || code_app(pid) || e.code_field(id);
        if let Some(old) = e.edit {
            return old.field(e, id, code);
        }
        let chosen = e.chosen()?;
        let words = Element::read(&chosen)?;
        if e.editable() {
            let text = e.whole()?;
            let start = len16(&e.before(&chosen)?);
            let selection = Range { start: start.min(len16(&text)), len: len16(&words) };
            let near = if words.is_empty() { None } else { around(&chosen) };
            return Some(Field { id, selection, editable: true, code_app: code(), bounds: near.or_else(|| e.bounds())?, text });
        }
        // A web page or a message list: only the selected words matter.
        if words.is_empty() {
            return None;
        }
        let selection = Range { start: 0, len: len16(&words) };
        Some(Field { id, selection, editable: false, code_app: code(), bounds: around(&chosen).or_else(|| e.bounds())?, text: words })
    }

    fn holds(e: &Element, text: &str) -> bool {
        // Give the app a moment: pasting is handled on its own event loop.
        let text = lines(text);
        (0..60).any(|_| {
            std::thread::sleep(Duration::from_millis(25));
            e.whole().is_some_and(|now| same_text(&now, &text))
        })
    }
}

impl Platform for Native {
    fn trusted(&self) -> bool {
        true
    }

    fn focus(&self) -> Focus {
        Element::focused().map_or(Focus::None, |e| Self::read(&e))
    }

    fn replace(&self, r: &Replacement) -> Written {
        // Control and Alt from the shortcut may still be down. Pasting then would press Ctrl+Alt+V, so wait
        // for the hand to leave the keys.
        if !hands_off() {
            return Written::No;
        }
        let Some(e) = Element::focused() else { return Written::No };
        match Self::read(&e) {
            Focus::Field(f) if f.id == r.field && f.text == r.before && f.editable => {}
            _ => return Written::No,
        }
        // Without a confirmed selection a paste could land in the wrong place, so stop here.
        if !slice(&r.before, r.range).is_some_and(|old| e.choose(r.range, old)) {
            return Written::No;
        }
        // Pasting, because apps then offer it in their own Undo, and web editors treat it as real typing.
        let Some(saved) = Clipboard::save() else { return Written::No };
        if !(saved.put(&r.with) && Element::focused().is_some_and(|now| now.same(&e)) && control('V')) {
            saved.restore();
            return Written::No;
        }
        // The old clipboard comes back only after the paste was seen, or after 1.5 seconds: a slow app
        // would otherwise paste the old clipboard into the message. For the same reason there is no
        // second attempt.
        let seen = Self::holds(&e, &r.after);
        saved.restore();
        if seen { Written::Yes } else { Written::Unsure }
    }
}

// ---- Keys and the clipboard ----

pub(super) fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}
pub(super) fn hands_off() -> bool {
    (0..50).any(|_| {
        let free = ![VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(held);
        if !free {
            std::thread::sleep(Duration::from_millis(20));
        }
        free
    })
}

pub(super) fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OURS } } }
}
pub(super) fn send(all: &[INPUT]) -> bool {
    unsafe { SendInput(all, size_of::<INPUT>() as i32) == all.len() as u32 }
}
fn control(letter: char) -> bool {
    let vk = VIRTUAL_KEY(letter as u16);
    let scan = |k: VIRTUAL_KEY| unsafe { MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_VSC) as u16 };
    let (c, l, down, up) = (scan(VK_CONTROL), scan(vk), KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP);
    send(&[key(VK_CONTROL, c, down), key(vk, l, down), key(vk, l, up), key(VK_CONTROL, c, up)])
}

/// An app that sees Alt go down and up with nothing between opens its menu, and the shortcut's own key never
/// reaches it. This key means nothing to any app.
pub fn shortcut_pressed() {
    let nothing = VIRTUAL_KEY(0xE8);
    send(&[key(nothing, 0, KEYBD_EVENT_FLAGS(0)), key(nothing, 0, KEYEVENTF_KEYUP)]);
}

/// For apps that do not tell what is selected: copies the selection, changes it and pastes it back. Not in
/// password fields, code editors or terminals. `None`: nothing was selected.
pub fn change_by_copying(change: impl Fn(&str) -> Option<String>) -> Option<bool> {
    let window = front();
    let pid = pid_of(window);
    if window.is_invalid() || code_app(pid) || pid == std::process::id() || Element::focused().is_none_or(|e| e.secure()) || !hands_off() {
        return None;
    }
    let saved = Clipboard::save()?;
    let before = unsafe { GetClipboardSequenceNumber() };
    if !control('C') || !(0..20).any(|_| {
        std::thread::sleep(Duration::from_millis(15));
        unsafe { GetClipboardSequenceNumber() != before }
    }) {
        return None;
    }
    // The app may still be writing its other formats.
    std::thread::sleep(Duration::from_millis(30));
    let copied = Clipboard::text();
    saved.mark();
    // The person may have moved on to another app meanwhile. Nothing is pasted there.
    let same = || front() == window && Element::focused().is_some_and(|e| !e.secure());
    let done = copied.filter(|t| !t.trim().is_empty()).map(|t| match change(&t) {
        Some(new) => {
            let ok = same() && saved.put(&new) && control('V');
            // There is nothing to read back here, so give a slow app time to paste.
            std::thread::sleep(Duration::from_millis(600));
            ok
        }
        None => false,
    });
    saved.restore();
    done
}

/// Everything on the clipboard that is plain memory, in every format, to put back after pasting.
struct Clipboard {
    items: Vec<(u32, Vec<u8>)>,
    ours: std::cell::Cell<u32>,
}

/// Open until dropped. Another app may hold the clipboard for a moment.
struct Opened;
impl Opened {
    fn new() -> Option<Opened> {
        // The panel's window owns what is written. Its thread always answers, so no other app waits for it.
        let owner = PANEL.load(Ordering::Relaxed);
        (0..20).find_map(|i| {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(10));
            }
            unsafe { OpenClipboard((owner != 0).then_some(HWND(owner as _))) }.ok().map(|()| Opened)
        })
    }
}
impl Drop for Opened {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

const UNICODE: u32 = 13;
/// Formats that are not memory: bitmaps, palettes, metafiles and what an app draws by itself. Windows makes the
/// bitmap again from the picture's other formats.
fn is_memory(format: u32) -> bool {
    !matches!(format, 2 | 3 | 9 | 14 | 0x80..=0x8E | 0x300..=0x3FF)
}
/// These point back to the app that copied, and mean nothing in a copy.
fn is_live(format: u32) -> bool {
    let mut name = [0u16; 64];
    let n = unsafe { GetClipboardFormatNameW(format, &mut name) } as usize;
    matches!(String::from_utf16_lossy(&name[..n]).as_str(), "DataObject" | "Ole Private Data" | "FileContents")
}
unsafe fn bytes(h: HANDLE) -> Option<Vec<u8>> {
    let h = HGLOBAL(h.0);
    let (p, n) = (GlobalLock(h), GlobalSize(h));
    if p.is_null() {
        return None;
    }
    let all = std::slice::from_raw_parts(p as *const u8, n).to_vec();
    let _ = GlobalUnlock(h);
    Some(all)
}
/// The clipboard must be open.
unsafe fn write(format: u32, data: &[u8]) -> bool {
    let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)) else { return false };
    let p = GlobalLock(h);
    if p.is_null() {
        return false;
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), p as *mut u8, data.len());
    let _ = GlobalUnlock(h);
    SetClipboardData(format, Some(HANDLE(h.0))).is_ok()
}
/// Not in the clipboard history, and not to the person's other devices.
unsafe fn keep_here() {
    for (name, data) in [(w!("ExcludeClipboardContentFromMonitorProcessing"), &[0u8; 4][..]), (w!("CanIncludeInClipboardHistory"), &[0; 4]), (w!("CanUploadToCloudClipboard"), &[0; 4])] {
        write(RegisterClipboardFormatW(name), data);
    }
}

impl Clipboard {
    /// `None` when the clipboard could not be read: then nothing may be written over it.
    fn save() -> Option<Self> {
        let _open = Opened::new()?;
        let (mut items, mut format) = (vec![], 0);
        loop {
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                break;
            }
            if is_memory(format) && !is_live(format) {
                if let Some(b) = unsafe { GetClipboardData(format).ok().and_then(|h| bytes(h)) } {
                    items.push((format, b));
                }
            }
        }
        Some(Clipboard { items, ours: std::cell::Cell::new(0) })
    }
    fn text() -> Option<String> {
        let _open = Opened::new()?;
        let all = unsafe { bytes(GetClipboardData(UNICODE).ok()?) }?;
        let units: Vec<u16> = all.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
        Some(lines(&String::from_utf16_lossy(&units)))
    }
    /// What is there now is ours to replace.
    fn mark(&self) {
        self.ours.set(unsafe { GetClipboardSequenceNumber() });
    }
    fn put(&self, text: &str) -> bool {
        let units: Vec<u8> = text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let ok = Opened::new().is_some_and(|_open| unsafe {
            let ok = EmptyClipboard().is_ok() && write(UNICODE, &units);
            keep_here();
            ok
        });
        self.mark();
        ok
    }
    fn restore(self) {
        // If something else was copied meanwhile, that newer copy wins.
        if unsafe { GetClipboardSequenceNumber() } != self.ours.get() {
            return;
        }
        let Some(_open) = Opened::new() else { return };
        unsafe {
            let _ = EmptyClipboard();
            for (format, data) in &self.items {
                write(*format, data);
            }
            if !self.items.is_empty() {
                keep_here();
            }
        }
    }
}

// ---- Screens ----

/// Windows counts in pixels, and each screen has its own scale. Everything outside this file counts in points.
fn displays() -> Vec<Display> {
    unsafe extern "system" fn one(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let out = &mut *(out.0 as *mut Vec<Display>);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut x, mut y) = (96, 96);
        if GetMonitorInfoW(m, &mut info).as_bool() {
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            let rect = |r: RECT| Rect { x: r.left as f64, y: r.top as f64, w: (r.right - r.left) as f64, h: (r.bottom - r.top) as f64 };
            out.push(Display { whole: rect(info.rcMonitor), free: rect(info.rcWork), scale: x as f64 / 96.0 });
        }
        true.into()
    }
    let mut out: Vec<Display> = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut out as *mut _ as isize)) };
    out
}
/// Without the taskbar.
pub fn screens() -> Vec<Rect> {
    displays().iter().map(|d| d.points(d.free)).collect()
}
fn points(r: RECT) -> Option<Rect> {
    let r = Rect { x: r.left as f64, y: r.top as f64, w: (r.right - r.left) as f64, h: (r.bottom - r.top) as f64 };
    (r.w > 0.0 && r.h > 0.0).then(|| Display::to_points(r, &displays()))
}

// ---- The other windows ----

/// A window of one colour, title bar included: white, or black in dark mode. Windows 10 keeps its own title bar.
pub fn plain(window: &tauri::WebviewWindow) {
    unsafe extern "system" fn events(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
        let done = DefSubclassProc(h, msg, wp, lp);
        if matches!(msg, WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED) {
            paint(h, dark_apps());
        }
        done
    }
    if let Ok(h) = window.hwnd() {
        let _ = unsafe { SetWindowSubclass(h, Some(events), 2, 0) };
        paint(h, dark_apps());
    }
}
fn paint(h: HWND, dark: bool) {
    let (back, text) = if dark { (0u32, 0xFF_FFFFu32) } else { (0xFF_FFFF, 0) };
    let set = |what, v: &u32| unsafe { DwmSetWindowAttribute(h, what, v as *const u32 as *const _, 4) };
    let _ = set(DWMWA_USE_IMMERSIVE_DARK_MODE, &(dark as u32));
    let _ = set(DWMWA_CAPTION_COLOR, &back);
    let _ = set(DWMWA_TEXT_COLOR, &text);
}
/// Only for the start-up check.
pub fn try_mode(window: &tauri::WebviewWindow, dark: bool) {
    let _ = window.set_theme(Some(if dark { tauri::Theme::Dark } else { tauri::Theme::Light }));
}
pub fn brightness(_: &tauri::WebviewWindow) -> Option<[f64; 2]> {
    None
}
pub fn below_title(_: &tauri::WebviewWindow) -> Option<f64> {
    None
}
pub fn picture(_: &tauri::WebviewWindow, done: impl Fn(Option<Vec<u8>>) + 'static) {
    done(None);
}

// ---- The panel ----

static PANEL: AtomicIsize = AtomicIsize::new(0);
static DRAGGING: AtomicBool = AtomicBool::new(false);
/// Mouse position inside the panel when the drag began, while the button is down.
static GRIP: Mutex<Option<(i32, i32)>> = Mutex::new(None);
static ON_DROP: Mutex<Option<Box<dyn Fn(Rect) + Send>>> = Mutex::new(None);

pub fn dragging() -> bool {
    DRAGGING.load(Ordering::Relaxed)
}

/// Every press on the panel moves it, and none gives it the keyboard.
unsafe extern "system" fn panel_events(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let mouse = || {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        p
    };
    let frame = || {
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        r
    };
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            let (m, f) = (mouse(), frame());
            *GRIP.lock().unwrap() = Some((m.x - f.left, m.y - f.top));
            SetCapture(h);
        }
        WM_MOUSEMOVE => {
            let grip = *GRIP.lock().unwrap();
            if let Some(g) = grip {
                let (m, f) = (mouse(), frame());
                // A click whose hand shook is not a move.
                let moved = (m.x - g.0 - f.left).abs().max((m.y - g.1 - f.top).abs());
                if dragging() || moved > 2 {
                    DRAGGING.store(true, Ordering::Relaxed);
                    let _ = SetWindowPos(h, None, m.x - g.0, m.y - g.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
        }
        WM_LBUTTONUP => {
            *GRIP.lock().unwrap() = None;
            if dragging() {
                if let (Some(r), Some(f)) = (points(frame()), ON_DROP.lock().unwrap().as_ref()) {
                    f(r);
                }
            }
            DRAGGING.store(false, Ordering::Relaxed);
            let _ = ReleaseCapture();
        }
        // Another window took the mouse in the middle of a drag.
        WM_CAPTURECHANGED => {
            *GRIP.lock().unwrap() = None;
            DRAGGING.store(false, Ordering::Relaxed);
        }
        WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_CONTEXTMENU => {}
        _ => return DefSubclassProc(h, msg, wp, lp),
    }
    LRESULT(0)
}

/// Called on the main thread, which made the window.
pub fn prepare_panel(window: &tauri::WebviewWindow, on_drop: impl Fn(Rect) + Send + 'static) {
    *ON_DROP.lock().unwrap() = Some(Box::new(on_drop));
    let Ok(h) = window.hwnd() else { return };
    PANEL.store(h.0 as isize, Ordering::Relaxed);
    unsafe {
        let _ = SetWindowSubclass(h, Some(panel_events), 1, 0);
        // A disabled child leaves the mouse to the window around it, so the page never sees it.
        unsafe extern "system" fn off(child: HWND, _: LPARAM) -> BOOL {
            let _ = EnableWindow(child, false);
            true.into()
        }
        let _ = EnumChildWindows(Some(h), Some(off), LPARAM(0));
        // The page draws its own edge and corners. Windows 10 knows neither of these and needs neither.
        let (corners, none) = (DWMWCP_DONOTROUND.0, 0xFFFFFFFEu32);
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &corners as *const i32 as _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &none as *const u32 as _, 4);
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, style | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST).0 as isize);
    }
}

fn on_top(window: &tauri::WebviewWindow) {
    let w = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(h) = w.hwnd() {
            let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        }
    });
}
pub fn show_panel(window: &tauri::WebviewWindow) {
    let _ = window.show();
    on_top(window);
}
pub fn resized(_: &tauri::WebviewWindow) {}
/// Another window that is always on top may have come above it.
pub fn keep_visible(window: &tauri::WebviewWindow) {
    on_top(window);
}

/// Moves and sizes the panel, both in points.
pub fn place(window: &tauri::WebviewWindow, at: (f64, f64), size: (f64, f64)) {
    let r = Display::to_pixels(Rect { x: at.0, y: at.1, w: size.0, h: size.1 }, &displays());
    let w = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(h) = w.hwnd() else { return };
        let put = || unsafe { SetWindowPos(h, None, r.x.round() as i32, r.y.round() as i32, r.w.ceil() as i32, r.h.ceil() as i32, SWP_NOZORDER | SWP_NOACTIVATE) };
        let _ = put();
        // On the way to a screen with another scale, Windows suggests another size. This is the right one.
        let _ = put();
    });
}

/// The app in front always gets its own Escape: this only looks, and only while the panel is shown.
pub fn watch_escape(_: &tauri::WebviewWindow, f: Option<impl Fn() + Send + 'static>) {
    super::keyboard::on_escape(f.map(|f| Box::new(f) as Box<dyn Fn() + Send>));
}
