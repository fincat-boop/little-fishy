use super::{Platform, Written};
use accessibility_sys::*;
use core_foundation::base::{CFEqual, CFGetTypeID, CFHash, CFRange, CFRelease, CFType, CFTypeRef, TCFType};
use core_foundation::array::CFArray;
use core_foundation::boolean::CFBoolean;
use core_foundation::string::{CFString, CFStringGetTypeID};
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation, EventField};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use core_foundation::dictionary::CFDictionary;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, ClassType, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBitmapImageFileType, NSCompositingOperation, NSGraphicsContext, NSImage, NSView, NSWindowButton,
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor, NSEvent, NSEventMask, NSEventType, NSPanel, NSPasteboard, NSPasteboardContentsOptions, NSPasteboardItem, NSPasteboardTypeString,
    NSRunningApplication, NSScreen, NSSpellChecker, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSError, NSPoint, NSRect, NSSize, NSString};
use panel_core::controller::{Field, Focus, Replacement};
use panel_core::place::Rect;
use panel_core::speech;
use panel_core::text::{len16, same_text, slice, Range};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const KEY_V: u16 = 9;
const KEY_C: u16 = 8;
/// Longer documents are left alone: reading them ten times a second would slow the other app.
const MAX_FIELD: isize = 100_000;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXTextMarkerRangeCreate(allocator: *const c_void, start: CFTypeRef, end: CFTypeRef) -> CFTypeRef;
    fn AXTextMarkerRangeCopyStartMarker(range: CFTypeRef) -> CFTypeRef;
    fn AXTextMarkerRangeCopyEndMarker(range: CFTypeRef) -> CFTypeRef;
}

pub struct Native;

/// Remembers the last answer, because this is asked ten times a second.
pub(super) fn code_app(pid: i32) -> bool {
    static LAST: Mutex<(i32, bool)> = Mutex::new((0, false));
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 != pid {
        let id = NSRunningApplication::runningApplicationWithProcessIdentifier(pid).and_then(|a| a.bundleIdentifier());
        *last = (pid, id.is_some_and(|id| speech::is_code_app(&id.to_string())));
    }
    last.1
}

/// Another copy of this app, also an early version.
pub fn already_running() -> bool {
    let own = NSBundle::mainBundle().bundleIdentifier();
    own.into_iter().chain([NSString::from_str(super::EARLIER)]).any(|id| {
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&id).iter().any(|a| a.processIdentifier() != std::process::id() as i32)
    })
}

/// The first of the person's languages in System Settings, such as "en-US".
pub fn language() -> Option<String> {
    objc2_foundation::NSLocale::preferredLanguages().firstObject().map(|l| l.to_string())
}

/// Bytes free for this user on the disk that holds `path`.
pub fn free_space(path: &std::path::Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(path.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize)
}

/// Only for the fixed addresses in `panel_core::model`.
pub fn open_in_browser(page: &'static str) {
    let _ = std::process::Command::new("/usr/bin/open").arg(page).spawn().map(|mut c| c.wait());
}

/// The words that the Mac's own dictionary does not have. It works on this computer.
pub fn unknown_words(app: &tauri::AppHandle, words: Vec<String>, language: &'static str) -> Vec<String> {
    if words.is_empty() {
        return vec![];
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = app.run_on_main_thread(move || {
        let checker = NSSpellChecker::sharedSpellChecker();
        let code = NSString::from_str(language);
        let there = checker.availableLanguages().iter().any(|l| l.to_string() == language);
        let unknown = |w: &String| unsafe {
            checker.checkSpellingOfString_startingAt_language_wrap_inSpellDocumentWithTag_wordCount(&NSString::from_str(w), 0, Some(&code), false, 0, std::ptr::null_mut()).length > 0
        };
        let _ = tx.send(if there { words.into_iter().filter(unknown).collect() } else { vec![] });
    });
    rx.recv_timeout(Duration::from_millis(400)).unwrap_or_default()
}

/// Owned accessibility element.
pub(super) struct Element(AXUIElementRef);
impl Drop for Element {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0 as CFTypeRef) }
    }
}

impl Element {
    pub(super) fn focused() -> Option<Element> {
        unsafe {
            let system = Element(AXUIElementCreateSystemWide());
            // A hung app must not freeze the panel.
            AXUIElementSetMessagingTimeout(system.0, 0.25);
            // Some apps answer only when asked directly.
            let raw = system.raw(kAXFocusedUIElementAttribute).or_else(|| {
                let pid = NSWorkspace::sharedWorkspace().frontmostApplication()?.processIdentifier();
                let app = Element(AXUIElementCreateApplication(pid));
                AXUIElementSetMessagingTimeout(app.0, 0.25);
                let raw = app.raw(kAXFocusedUIElementAttribute);
                if raw.is_none() {
                    Native::wake(pid);
                }
                raw
            })?;
            let element = Element(raw as AXUIElementRef);
            AXUIElementSetMessagingTimeout(element.0, 0.25);
            Some(element)
        }
    }
    /// Follows the Create rule: the caller owns the result.
    fn raw(&self, name: &str) -> Option<CFTypeRef> {
        let mut out: CFTypeRef = std::ptr::null();
        let err = unsafe {
            AXUIElementCopyAttributeValue(self.0, CFString::new(name).as_concrete_TypeRef(), &mut out)
        };
        (err == kAXErrorSuccess && !out.is_null()).then_some(out)
    }
    fn string(&self, name: &str) -> Option<String> {
        let raw = self.raw(name)?;
        unsafe {
            if CFGetTypeID(raw) != CFStringGetTypeID() {
                CFRelease(raw);
                return None;
            }
            Some(CFString::wrap_under_create_rule(raw as _).to_string())
        }
    }
    fn strings(&self, name: &str) -> Vec<String> {
        let Some(raw) = self.raw(name) else { return vec![] };
        unsafe {
            if CFGetTypeID(raw) != CFArray::<CFType>::type_id() {
                CFRelease(raw);
                return vec![];
            }
            let all: CFArray<CFType> = CFArray::wrap_under_create_rule(raw as _);
            all.iter().filter_map(|v| v.downcast::<CFString>()).map(|s| s.to_string()).collect()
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
            let own = |e: &Element| {
                let mut all = e.strings("AXDOMClassList");
                all.extend(["AXDOMIdentifier", "AXRoleDescription", "AXDescription"].iter().filter_map(|n| e.string(n)));
                speech::is_code_field(&all.join(" "))
            };
            let mut code = own(self);
            let mut above = self.raw(kAXParentAttribute).map(|p| Element(p as AXUIElementRef));
            for _ in 0..5 {
                let Some(e) = above.filter(|_| !code) else { break };
                unsafe { AXUIElementSetMessagingTimeout(e.0, 0.25) };
                code = own(&e);
                above = e.raw(kAXParentAttribute).map(|p| Element(p as AXUIElementRef));
            }
            *last = (id, code);
        }
        last.1
    }
    fn ax_value<T: Default>(&self, name: &str, kind: AXValueType) -> Option<T> {
        unwrap_value(self.raw(name)?, kind)
    }
    fn settable(&self, name: &str) -> bool {
        let mut yes = 0u8;
        let err = unsafe {
            AXUIElementIsAttributeSettable(self.0, CFString::new(name).as_concrete_TypeRef(), &mut yes as *mut _ as *mut _)
        };
        err == kAXErrorSuccess && yes != 0
    }
    fn set(&self, name: &str, value: CFTypeRef) -> bool {
        unsafe {
            AXUIElementSetAttributeValue(self.0, CFString::new(name).as_concrete_TypeRef(), value) == kAXErrorSuccess
        }
    }
    fn selection(&self) -> Option<Range> {
        let r: CFRangeBox = self.ax_value(kAXSelectedTextRangeAttribute, kAXValueTypeCFRange)?;
        Some(Range { start: r.0.location.try_into().ok()?, len: r.0.length.try_into().ok()? })
    }
    fn select(&self, r: Range) -> bool {
        if self.is_page() {
            return self.page_range(r).is_some_and(|m| self.set("AXSelectedTextMarkerRange", m.as_CFTypeRef()));
        }
        let range = CFRange { location: r.start as isize, length: r.len as isize };
        unsafe {
            let v = AXValueCreate(kAXValueTypeCFRange, &range as *const _ as *const c_void);
            if v.is_null() {
                return false;
            }
            let ok = self.set(kAXSelectedTextRangeAttribute, v as CFTypeRef);
            CFRelease(v as CFTypeRef);
            // Some apps accept the call and ignore it, so ask again.
            ok && (0..8).any(|i| {
                std::thread::sleep(Duration::from_millis(if i == 0 { 0 } else { 20 }));
                self.selection() == Some(r)
            })
        }
    }
    fn bounds(&self) -> Option<Rect> {
        let p: PointBox = self.ax_value(kAXPositionAttribute, kAXValueTypeCGPoint)?;
        let s: SizeBox = self.ax_value(kAXSizeAttribute, kAXValueTypeCGSize)?;
        Some(Rect { x: p.0.x, y: p.0.y, w: s.0.width, h: s.0.height })
    }
    /// Where the text itself is, which matters in a tall mail body.
    fn bounds_of(&self, r: Range) -> Option<Rect> {
        let range = CFRange { location: r.start as isize, length: r.len.max(1) as isize };
        let mut out: CFTypeRef = std::ptr::null();
        let err = unsafe {
            let v = AXValueCreate(kAXValueTypeCFRange, &range as *const _ as *const c_void);
            if v.is_null() {
                return None;
            }
            let name = CFString::new(kAXBoundsForRangeParameterizedAttribute);
            let e = AXUIElementCopyParameterizedAttributeValue(self.0, name.as_concrete_TypeRef(), v as CFTypeRef, &mut out);
            CFRelease(v as CFTypeRef);
            e
        };
        if err != kAXErrorSuccess || out.is_null() {
            return None;
        }
        let b: RectBox = unwrap_value(out, kAXValueTypeCGRect)?;
        let (o, s) = (b.0.origin, b.0.size);
        (s.height > 0.0).then_some(Rect { x: o.x, y: o.y, w: s.width, h: s.height })
    }
    fn length(&self) -> isize {
        let Some(raw) = self.raw(kAXNumberOfCharactersAttribute) else { return 0 };
        let n = unsafe { CFType::wrap_under_create_rule(raw) };
        n.downcast::<core_foundation::number::CFNumber>().and_then(|n| n.to_i64()).unwrap_or(0) as isize
    }
    fn pid(&self) -> i32 {
        let mut pid = 0;
        unsafe { AXUIElementGetPid(self.0, &mut pid) };
        pid
    }
    /// Answers about a place or a stretch of text on a web page.
    fn ask(&self, name: &str, about: CFTypeRef) -> Option<CFType> {
        let mut out: CFTypeRef = std::ptr::null();
        let err = unsafe { AXUIElementCopyParameterizedAttributeValue(self.0, CFString::new(name).as_concrete_TypeRef(), about, &mut out) };
        (err == kAXErrorSuccess && !out.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(out) })
    }
    fn marker(&self, name: &str) -> Option<CFType> {
        self.raw(name).map(|r| unsafe { CFType::wrap_under_create_rule(r) })
    }
    fn between(a: &CFType, b: &CFType) -> Option<CFType> {
        let r = unsafe { AXTextMarkerRangeCreate(std::ptr::null(), a.as_CFTypeRef(), b.as_CFTypeRef()) };
        (!r.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(r) })
    }
    fn marked_text(&self, range: &CFType) -> Option<String> {
        self.ask("AXStringForTextMarkerRange", range.as_CFTypeRef())?.downcast::<CFString>().map(|s| s.to_string())
    }
    fn number(&self, name: &str, about: &CFType) -> Option<usize> {
        self.ask(name, about.as_CFTypeRef())?.downcast::<core_foundation::number::CFNumber>()?.to_i64()?.try_into().ok()
    }
    fn marked_bounds(&self, range: &CFType) -> Option<Rect> {
        let v = self.ask("AXBoundsForTextMarkerRange", range.as_CFTypeRef())?;
        let b: RectBox = unwrap_value(unsafe { core_foundation::base::CFRetain(v.as_CFTypeRef()) }, kAXValueTypeCGRect)?;
        let (o, s) = (b.0.origin, b.0.size);
        (s.height > 0.0).then_some(Rect { x: o.x, y: o.y, w: s.width, h: s.height })
    }
    /// A web page or a mail that is editable as a whole. It has no text or range of its own, only markers.
    fn is_page(&self) -> bool {
        self.string(kAXRoleAttribute).as_deref() == Some("AXWebArea")
    }
    fn page_range(&self, r: Range) -> Option<CFType> {
        let at = |i: usize| self.ask("AXTextMarkerForIndex", core_foundation::number::CFNumber::from(i as i64).as_CFTypeRef());
        Self::between(&at(r.start)?, &at(r.end())?)
    }
    /// The whole text and what is selected in it.
    fn page_text(&self) -> Option<(String, Range)> {
        let all = Self::between(&self.marker("AXStartTextMarker")?, &self.marker("AXEndTextMarker")?)?;
        if self.number("AXLengthForTextMarkerRange", &all)? > MAX_FIELD as usize {
            return None;
        }
        let chosen = self.marker("AXSelectedTextMarkerRange")?;
        let end = |f: unsafe extern "C" fn(CFTypeRef) -> CFTypeRef| {
            let m = unsafe { f(chosen.as_CFTypeRef()) };
            if m.is_null() {
                return None;
            }
            self.number("AXIndexForTextMarker", &unsafe { CFType::wrap_under_create_rule(m) })
        };
        let (a, b) = (end(AXTextMarkerRangeCopyStartMarker)?, end(AXTextMarkerRangeCopyEndMarker)?);
        Some((self.marked_text(&all)?, Range { start: a.min(b), len: a.abs_diff(b) }))
    }
    /// All the text in the field, to compare with.
    fn text(&self) -> Option<String> {
        if self.is_page() { self.page_text().map(|t| t.0) } else { self.string(kAXValueAttribute) }
    }
    fn selected_text(&self) -> Option<String> {
        if self.is_page() { self.marked_text(&self.marker("AXSelectedTextMarkerRange")?) } else { self.string(kAXSelectedTextAttribute) }
    }
    /// Selects `r`, and makes sure that it holds `text`. Some apps count characters differently in the text
    /// and in its ranges, and writing there would replace the wrong words.
    fn choose(&self, r: Range, text: &str) -> bool {
        let before = if self.is_page() { self.page_text().map(|t| t.1) } else { self.selection() };
        let right = self.select(r) && (0..8).any(|i| {
            std::thread::sleep(Duration::from_millis(if i == 0 { 0 } else { 20 }));
            self.selected_text().map_or(r.len == 0, |now| same_text(&now, text))
        });
        if !right {
            if let Some(b) = before {
                self.select(b);
            }
        }
        right
    }
    pub(super) fn secure(&self) -> bool {
        self.string(kAXSubroleAttribute).as_deref() == Some("AXSecureTextField")
    }
}

macro_rules! boxed {
    ($name:ident, $t:ty, $zero:expr) => {
        #[derive(Clone, Copy)]
        #[repr(transparent)]
        struct $name($t);
        impl Default for $name {
            fn default() -> Self {
                $name($zero)
            }
        }
    };
}
boxed!(CFRangeBox, CFRange, CFRange { location: 0, length: 0 });
boxed!(PointBox, CGPoint, CGPoint::new(0.0, 0.0));
boxed!(SizeBox, CGSize, CGSize::new(0.0, 0.0));
boxed!(RectBox, CGRect, CGRect::new(&CGPoint::new(0.0, 0.0), &CGSize::new(0.0, 0.0)));

/// `T` must have the layout that `kind` names. Releases `raw`.
fn unwrap_value<T: Default>(raw: CFTypeRef, kind: AXValueType) -> Option<T> {
    let mut out = T::default();
    unsafe {
        let ok = CFGetTypeID(raw) == AXValueGetTypeID()
            && AXValueGetValue(raw as AXValueRef, kind, &mut out as *mut T as *mut c_void);
        CFRelease(raw);
        ok.then_some(out)
    }
}

impl Native {
    pub fn new() -> Self {
        Native
    }

    /// Electron and Chromium only build their accessibility tree when asked.
    fn wake(pid: i32) {
        static LAST: AtomicI32 = AtomicI32::new(0);
        if LAST.swap(pid, Ordering::Relaxed) == pid {
            return;
        }
        unsafe {
            let app = Element(AXUIElementCreateApplication(pid));
            let yes: CFType = CFBoolean::true_value().as_CFType();
            app.set("AXManualAccessibility", yes.as_CFTypeRef());
        }
    }

    pub(super) fn read(e: &Element) -> Focus {
        if e.secure() {
            return Focus::None;
        }
        let pid = e.pid();
        if pid == std::process::id() as i32 {
            return Focus::None;
        }
        if e.length() > MAX_FIELD {
            return Focus::None;
        }
        let id = (pid as u64) << 32 ^ unsafe { CFHash(e.0 as CFTypeRef) } as u64;
        if e.is_page() {
            return Self::read_page(e, id, pid);
        }
        let selected = e.string(kAXSelectedTextAttribute).filter(|s| !s.is_empty());
        let value = e.string(kAXValueAttribute);
        let role = e.string(kAXRoleAttribute).unwrap_or_default();
        let editable = matches!(role.as_str(), "AXTextArea" | "AXTextField" | "AXComboBox" | "AXSearchField")
            && (e.settable(kAXValueAttribute) || e.settable(kAXSelectedTextAttribute));
        match (value, e.selection()) {
            (Some(text), Some(selection)) if editable || selected.is_some() => {
                let near = if selection.len > 0 { e.bounds_of(selection) } else { None };
                let Some(bounds) = near.or_else(|| e.bounds()) else { return Focus::None };
                Focus::Field(Field { id, text, selection, editable, code_app: code_app(pid) || e.code_field(id), bounds })
            }
            // A web page or message list: only the selected words are known.
            _ => match (selected, e.bounds()) {
                (Some(text), Some(bounds)) => {
                    let selection = Range { start: 0, len: len16(&text) };
                    Focus::Field(Field { id, text, selection, editable: false, code_app: code_app(pid) || e.code_field(id), bounds })
                }
                _ => {
                    Self::wake(pid);
                    Focus::None
                }
            },
        }
    }

    /// A mail being written, as a whole page, or words selected on any page.
    fn read_page(e: &Element, id: u64, pid: i32) -> Focus {
        let editable = e.settable(kAXValueAttribute);
        let code_app = || code_app(pid) || e.code_field(id);
        if editable {
            let Some((text, selection)) = e.page_text() else { return Focus::None };
            let near = e.marker("AXSelectedTextMarkerRange").and_then(|m| e.marked_bounds(&m));
            let Some(bounds) = near.or_else(|| e.bounds()) else { return Focus::None };
            return Focus::Field(Field { id, text, selection, editable, code_app: code_app(), bounds });
        }
        let chosen = e.marker("AXSelectedTextMarkerRange").filter(|m| e.number("AXLengthForTextMarkerRange", m).is_some_and(|n| n > 0 && n <= MAX_FIELD as usize));
        let Some((text, bounds)) = chosen.and_then(|m| Some((e.marked_text(&m)?, e.marked_bounds(&m).or_else(|| e.bounds())?))) else { return Focus::None };
        let selection = Range { start: 0, len: len16(&text) };
        Focus::Field(Field { id, text, selection, editable, code_app: code_app(), bounds })
    }

    fn holds(e: &Element, text: &str) -> bool {
        // Give the app a moment: pasting is handled on its own event loop.
        (0..60).any(|_| {
            std::thread::sleep(Duration::from_millis(25));
            e.text().is_some_and(|now| same_text(&now, text))
        })
    }
}

impl Platform for Native {
    fn trusted(&self) -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    fn focus(&self) -> Focus {
        if !self.trusted() {
            return Focus::None;
        }
        Element::focused().map_or(Focus::None, |e| Self::read(&e))
    }

    fn replace(&self, r: &Replacement) -> Written {
        // Control and Option from the shortcut may still be down. Pasting then would press
        // Control+Option+Cmd+V, so wait for the hand to leave the keys.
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
        // Pasting, because apps then offer it in their own Undo, and web editors (which can ignore or
        // half-apply an accessibility write while reporting success) treat it as real typing.
        let saved = Clipboard::save();
        if !(saved.put(&r.with) && still_focused(&e) && command(KEY_V)) {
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

fn hands_off() -> bool {
    (0..50).any(|_| {
        let free = unsafe { CGEventSourceFlagsState(1) } & MODIFIERS == 0;
        if !free {
            std::thread::sleep(Duration::from_millis(20));
        }
        free
    })
}

/// For apps that do not tell what is selected: copies the selection, changes it and pastes it back. Not in
/// password fields, code editors or terminals. `None`: nothing was selected.
pub fn change_by_copying(change: impl Fn(&str) -> Option<String>) -> Option<bool> {
    let pid = NSWorkspace::sharedWorkspace().frontmostApplication()?.processIdentifier();
    if super::keyboard::secure_typing() || code_app(pid) || pid == std::process::id() as i32 || Element::focused().is_some_and(|e| e.secure()) || !hands_off() {
        return None;
    }
    let saved = Clipboard::save();
    let before = saved.board.changeCount();
    if !command(KEY_C) || !(0..20).any(|_| {
        std::thread::sleep(Duration::from_millis(15));
        saved.board.changeCount() != before
    }) {
        return None;
    }
    // The person may have moved on to another app meanwhile. Nothing is pasted there.
    let same = || NSWorkspace::sharedWorkspace().frontmostApplication().is_some_and(|a| a.processIdentifier() == pid) && !super::keyboard::secure_typing();
    let copied = saved.board.stringForType(unsafe { NSPasteboardTypeString }).map(|s| s.to_string());
    saved.ours.set(saved.board.changeCount());
    let done = copied.filter(|t| !t.trim().is_empty()).map(|t| match change(&t) {
        Some(new) => {
            let ok = same() && saved.put(&new) && command(KEY_V);
            // There is nothing to read back here, so give a slow app time to paste.
            std::thread::sleep(Duration::from_millis(600));
            ok
        }
        None => false,
    });
    saved.restore();
    done
}

/// Shift, Control, Option and Command.
const MODIFIERS: u64 = 0x1E0000;
extern "C" {
    fn CGEventSourceFlagsState(state: i32) -> u64;
}

fn still_focused(e: &Element) -> bool {
    Element::focused().is_some_and(|now| unsafe { CFEqual(now.0 as CFTypeRef, e.0 as CFTypeRef) != 0 })
}

fn command(key: u16) -> bool {
    // A private source, so the shortcut keys still held down do not leak into Cmd+V.
    let Ok(source) = CGEventSource::new(CGEventSourceStateID::Private) else { return false };
    for down in [true, false] {
        let Ok(key) = CGEvent::new_keyboard_event(source.clone(), key, down) else { return false };
        key.set_flags(CGEventFlags::CGEventFlagCommand);
        key.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, super::keyboard::OURS);
        key.post(CGEventTapLocation::HID);
    }
    true
}

/// Everything on the clipboard, in every format, to put back after pasting.
struct Clipboard {
    board: Retained<NSPasteboard>,
    items: Vec<Retained<NSPasteboardItem>>,
    ours: std::cell::Cell<isize>,
}

impl Clipboard {
    fn save() -> Self {
        let board = NSPasteboard::generalPasteboard();
        let mut items = vec![];
        for item in board.pasteboardItems().iter().flat_map(|a| a.iter()) {
            let copy = NSPasteboardItem::new();
            for kind in item.types().iter() {
                if let Some(data) = item.dataForType(&kind) {
                    copy.setData_forType(&data, &kind);
                }
            }
            items.push(copy);
        }
        Clipboard { board, items, ours: std::cell::Cell::new(-1) }
    }
    fn put(&self, text: &str) -> bool {
        // Not clearContents: Universal Clipboard would offer the text to nearby Apple devices.
        self.board.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
        let ok = self.board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
        // Asks clipboard managers not to record it.
        self.board.setString_forType(&NSString::from_str(""), &NSString::from_str("org.nspasteboard.ConcealedType"));
        self.ours.set(self.board.changeCount());
        ok
    }
    fn restore(self) {
        // If something else was copied meanwhile, that newer copy wins.
        if self.board.changeCount() != self.ours.get() {
            return;
        }
        // Password managers mark what must not travel to other devices.
        let private = NSString::from_str("org.nspasteboard.ConcealedType");
        if self.items.iter().any(|i| i.types().containsObject(&private)) {
            self.board.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
        } else {
            self.board.clearContents();
        }
        if self.items.is_empty() {
            return;
        }
        let items: Vec<_> = self
            .items
            .into_iter()
            .map(objc2::runtime::ProtocolObject::from_retained)
            .collect();
        self.board.writeObjects(&NSArray::from_retained_slice(&items));
    }
}

/// Shows the system's own request, which also puts the app in the list. The person decides there.
pub fn request_accessibility() {
    unsafe {
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let options = CFDictionary::from_CFType_pairs(&[(key.as_CFType(), CFBoolean::true_value().as_CFType())]);
        AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef());
    }
}

static DRAGGING: AtomicBool = AtomicBool::new(false);
/// Mouse position inside the panel when the drag began.
static GRIP: Mutex<(f64, f64)> = Mutex::new((0.0, 0.0));
static ON_DROP: Mutex<Option<Box<dyn Fn(Rect) + Send>>> = Mutex::new(None);

pub fn dragging() -> bool {
    DRAGGING.load(Ordering::Relaxed)
}

define_class!(
    /// A panel that the mouse can move and that can never hold the keyboard.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "FishyPanel"]
    struct FishyPanel;

    impl FishyPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            false
        }
        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }
        /// The web page never sees the mouse: every press on the panel moves it.
        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            let mouse = NSEvent::mouseLocation();
            let frame = self.frame();
            match event.r#type() {
                NSEventType::LeftMouseDown => {
                    *GRIP.lock().unwrap() = (mouse.x - frame.origin.x, mouse.y - frame.origin.y);
                }
                NSEventType::LeftMouseDragged => {
                    DRAGGING.store(true, Ordering::Relaxed);
                    let grip = *GRIP.lock().unwrap();
                    self.setFrameOrigin(NSPoint::new(mouse.x - grip.0, mouse.y - grip.1));
                }
                NSEventType::LeftMouseUp => {
                    // A click without movement is not a placement.
                    if dragging() {
                        // Cocoa counts from the bottom of the main screen, everything else here from its top.
                        let top = NSScreen::screens(self.mtm()).iter().next().map_or(0.0, |s| s.frame().size.height);
                        let (o, s) = (frame.origin, frame.size);
                        if let Some(f) = ON_DROP.lock().unwrap().as_ref() {
                            f(Rect { x: o.x, y: top - o.y - s.height, w: s.width, h: s.height });
                        }
                        DRAGGING.store(false, Ordering::Relaxed);
                    }
                }
                NSEventType::RightMouseDown | NSEventType::RightMouseUp | NSEventType::OtherMouseDown | NSEventType::OtherMouseUp => {}
                _ => unsafe { objc2::msg_send![super(self), sendEvent: event] },
            }
        }
    }
);

fn everywhere() -> NSWindowCollectionBehavior {
    NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::Stationary
        | NSWindowCollectionBehavior::IgnoresCycle
}

fn with_window(window: &tauri::WebviewWindow, f: impl FnOnce(&NSWindow) + Send + 'static) {
    let w = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(p) = w.ns_window() {
            f(unsafe { &*(p as *const NSWindow) });
        }
    });
}

fn modes() -> Retained<NSArray<NSString>> {
    unsafe { NSArray::from_slice(&[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]) }
}

/// A window of one colour, title bar included: white, or black in dark mode. It follows the computer by itself, because
/// AppKit asks for the colour again when the mode changes. Call on the main thread.
pub fn plain(window: &tauri::WebviewWindow) {
    if MainThreadMarker::new().is_none() {
        return;
    }
    if let Ok(p) = window.ns_window() {
        let ns = unsafe { &*(p as *const NSWindow) };
        let provider = block2::RcBlock::new(|a: std::ptr::NonNull<NSAppearance>| {
            let dark = unsafe { a.as_ref() }.bestMatchFromAppearancesWithNames(&modes()).is_some_and(|m| &*m == unsafe { NSAppearanceNameDarkAqua });
            let c = if dark { NSColor::blackColor() } else { NSColor::whiteColor() };
            std::ptr::NonNull::new(Retained::autorelease_ptr(c)).unwrap()
        });
        let colour = unsafe { NSColor::colorWithName_dynamicProvider(None, &provider) };
        ns.setTitlebarAppearsTransparent(true);
        ns.setBackgroundColor(Some(&colour));
        // The page is see-through until it is ready. The window behind it is not.
        ns.setOpaque(true);
    }
}

/// Only for the start-up check: puts the window in light or in dark mode, whatever the computer is in. On the main thread.
pub fn try_mode(window: &tauri::WebviewWindow, dark: bool) {
    if let Ok(p) = window.ns_window() {
        let name = unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
        unsafe { &*(p as *const NSWindow) }.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    }
}

/// Only for the start-up check: how bright the title bar and the foot of the page really are, from 0 to 1, without showing
/// the window. On the main thread.
pub fn brightness(window: &tauri::WebviewWindow) -> Option<[f64; 2]> {
    let ns = unsafe { &*(window.ns_window().ok()? as *const NSWindow) };
    let frame = unsafe { ns.contentView()?.superview() }?;
    let shot = frame.bitmapImageRepForCachingDisplayInRect(frame.bounds())?;
    frame.cacheDisplayInRect_toBitmapImageRep(frame.bounds(), &shot);
    let at = |y| {
        // Right of the title, and on the page right of everything.
        let c = shot.colorAtX_y(shot.pixelsWide() * 49 / 50, y)?;
        (c.alphaComponent() > 0.99).then(|| (c.redComponent() + c.greenComponent() + c.blueComponent()) / 3.0)
    };
    Some([at(shot.pixelsHigh() / 50)?, at(shot.pixelsHigh() * 24 / 25)?])
}

/// Only for the start-up check: how far the page starts below the window's three buttons and its title bar. Less than
/// zero means that they lie on top of each other. On the main thread.
pub fn below_title(window: &tauri::WebviewWindow) -> Option<f64> {
    let ns = unsafe { &*(window.ns_window().ok()? as *const NSWindow) };
    let page = page_frame(window)?;
    let mut low = ns.contentLayoutRect().size.height + ns.contentLayoutRect().origin.y;
    for b in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
        let button = ns.standardWindowButton(b)?;
        low = low.min(button.convertRect_toView(button.bounds(), None).origin.y);
    }
    Some(low - (page.origin.y + page.size.height))
}

fn page_view(window: &tauri::WebviewWindow) -> Option<&NSView> {
    let (tx, rx) = std::sync::mpsc::channel();
    // On the main thread this runs at once.
    window.with_webview(move |w| _ = tx.send(w.inner() as usize)).ok()?;
    unsafe { (rx.recv_timeout(Duration::from_secs(1)).ok()? as *const NSView).as_ref() }
}

/// In the window's own measure, from its lower left corner.
fn page_frame(window: &tauri::WebviewWindow) -> Option<NSRect> {
    let page = page_view(window)?;
    Some(page.convertRect_toView(page.bounds(), None))
}

/// Only for the start-up check: the whole window as a PNG, title bar and all, drawn by the app itself. The window stays
/// hidden and nothing is read from the screen. On the main thread.
pub fn picture(window: &tauri::WebviewWindow, done: impl Fn(Option<Vec<u8>>) + 'static) {
    let w = window.clone();
    let taken = block2::RcBlock::new(move |image: *mut NSImage, _: *mut NSError| done(unsafe { image.as_ref() }.and_then(|i| compose(&w, i))));
    if let Some(page) = page_view(window) {
        let none: *const AnyObject = std::ptr::null();
        unsafe {
            let _: () = objc2::msg_send![page, takeSnapshotWithConfiguration: none, completionHandler: &*taken];
        }
    }
}

fn compose(window: &tauri::WebviewWindow, page: &NSImage) -> Option<Vec<u8>> {
    let ns = unsafe { &*(window.ns_window().ok()? as *const NSWindow) };
    let frame = unsafe { ns.contentView()?.superview() }?;
    let shot = frame.bitmapImageRepForCachingDisplayInRect(frame.bounds())?;
    frame.cacheDisplayInRect_toBitmapImageRep(frame.bounds(), &shot);
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&shot)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    page.drawInRect_fromRect_operation_fraction(page_frame(window)?, NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)), NSCompositingOperation::SourceOver, 1.0);
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    Some(unsafe { shot.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?.to_vec())
}

/// Turns the window into a non-activating panel that floats over full-screen apps and every desktop.
/// Call on the main thread, before the window is first shown.
pub fn prepare_panel(window: &tauri::WebviewWindow, on_drop: impl Fn(Rect) + Send + 'static) {
    *ON_DROP.lock().unwrap() = Some(Box::new(on_drop));
    if MainThreadMarker::new().is_none() {
        return;
    }
    if let Ok(p) = window.ns_window() {
        unsafe {
            // FishyPanel adds no fields to NSPanel, so the existing window can take its class.
            objc2::ffi::object_setClass(p as *mut AnyObject, FishyPanel::class());
            let ns = &*(p as *const NSWindow);
            ns.setStyleMask(ns.styleMask() | NSWindowStyleMask::NonactivatingPanel);
            // AppKit tells the window server about this only when a panel is created with the style. Set
            // later, a click on the panel would still take the keyboard from the app underneath.
            let sel = objc2::sel!(_setPreventsActivation:);
            if objc2::runtime::NSObjectProtocol::respondsToSelector(ns, sel) {
                let _: () = objc2::msg_send![ns, _setPreventsActivation: true];
            }
            ns.setCollectionBehavior(everywhere());
            ns.setHidesOnDeactivate(false);
            // NSStatusWindowLevel: above full-screen apps and their own floating windows.
            ns.setLevel(25);
        }
    }
}

pub fn show_panel(window: &tauri::WebviewWindow) {
    with_window(window, |ns| ns.orderFrontRegardless());
    rejoin(window);
}

/// The shadow of a transparent window is traced from its pixels, so it is stale until the page has
/// drawn its rounded corners at the new size.
pub fn resized(window: &tauri::WebviewWindow) {
    let w = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        with_window(&w, |ns| ns.invalidateShadow());
    });
}

/// macOS can take an all-spaces window off every space when a full-screen window closes. Dropping the
/// behaviour while it is shown and setting it again a moment later brings it back.
fn rejoin(window: &tauri::WebviewWindow) {
    with_window(window, |ns| ns.setCollectionBehavior(NSWindowCollectionBehavior::empty()));
    let w = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        with_window(&w, |ns| {
            ns.setCollectionBehavior(everywhere());
            ns.invalidateShadow();
        });
    });
}

thread_local! {
    static ESCAPE: std::cell::RefCell<Option<Retained<AnyObject>>> = const { std::cell::RefCell::new(None) };
}

/// A monitor only observes copies of events, so the app in front always gets its own Escape. It exists
/// only while the panel is shown, and looks at nothing but the key code.
pub fn watch_escape(window: &tauri::WebviewWindow, f: Option<impl Fn() + Send + 'static>) {
    const ESC: u16 = 53;
    let _ = window.run_on_main_thread(move || {
        ESCAPE.with_borrow_mut(|slot| {
            if let Some(old) = slot.take() {
                unsafe { NSEvent::removeMonitor(&old) };
            }
            if let Some(f) = f {
                let seen = block2::RcBlock::new(move |e: std::ptr::NonNull<NSEvent>| {
                    if unsafe { e.as_ref() }.keyCode() == ESC {
                        f();
                    }
                });
                *slot = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &seen);
            }
        });
    });
}

pub fn keep_visible(window: &tauri::WebviewWindow) {
    let w = window.clone();
    with_window(window, move |ns| {
        if !ns.isOnActiveSpace() {
            rejoin(&w);
        }
    });
}

/// Against real fields: a page in an invisible window that never gets the focus (tools/field-host.swift).
/// Needs the Accessibility permission for the terminal, so it runs only when asked:
/// `swiftc -o /tmp/host tools/field-host.swift && PANEL_HOST=/tmp/host cargo test -p fishy fields -- --ignored`
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::process::{Child, Command, Stdio};

    struct Page(Child, Vec<Element>);
    impl Drop for Page {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fn walk(e: Element, whole: bool, out: &mut Vec<Element>, depth: usize) {
        let role = e.string(kAXRoleAttribute).unwrap_or_default();
        if role == "AXTextArea" || (whole && role == "AXWebArea") {
            return out.push(e);
        }
        let Some(raw) = e.raw(kAXChildrenAttribute).filter(|_| depth < 20) else { return };
        let all: CFArray<CFType> = unsafe { CFArray::wrap_under_create_rule(raw as _) };
        for c in all.iter() {
            walk(Element(unsafe { core_foundation::base::CFRetain(c.as_CFTypeRef()) } as AXUIElementRef), whole, out, depth + 1);
        }
    }
    impl Page {
        /// `whole`: the page itself is the field.
        fn open(html: &str, whole: bool, fields: usize) -> Page {
            let host = std::env::var("PANEL_HOST").expect("PANEL_HOST");
            let child = Command::new(host).arg(html).stdin(Stdio::piped()).spawn().unwrap();
            let mut page = Page(child, vec![]);
            for _ in 0..60 {
                std::thread::sleep(Duration::from_millis(250));
                page.1.clear();
                walk(Element(unsafe { AXUIElementCreateApplication(page.0.id() as i32) }), whole, &mut page.1, 0);
                if page.1.len() == fields && page.1.iter().all(|e| e.text().is_some_and(|t| !t.is_empty()) || e.selected_text().is_some_and(|t| !t.is_empty())) {
                    return page;
                }
            }
            panic!("the page did not appear");
        }
        fn js(&mut self, code: &str) {
            writeln!(self.0.stdin.as_mut().unwrap(), "{}", code.replace('\n', " ")).unwrap();
            std::thread::sleep(Duration::from_millis(400));
        }
    }
    fn field(e: &Element) -> Field {
        match Native::read(e) {
            Focus::Field(f) => f,
            Focus::None => panic!("not readable"),
        }
    }
    const MAIL: &str = r#"<div dir="rtl">היי דן,</div><div dir="rtl"><br></div><div dir="rtl">הקובץ מוכן 😀, נדבר ביום שלישי</div><ul><li>דבר ראשון</li></ul><div>-- </div><div>דנה <b>לוי</b></div><br><blockquote type="cite"><div>On 30 Dec, Dan wrote:</div><div>מתי זה מוכן?</div></blockquote>"#;
    const OWN: &str = "הקובץ מוכן 😀, נדבר ביום שלישי";

    /// Puts the caret in the paragraph, and replaces it the way `replace` does, except for the paste itself.
    fn one_paragraph(page: &mut Page) {
        let f = field(&page.1[0]);
        assert!(f.editable && !f.code_app, "{f:?}");
        let at = len16(&f.text[..f.text.find(OWN).unwrap()]);
        page.js("let w = document.createTreeWalker(document.body, 4), n; while ((n = w.nextNode())) if (n.data.includes('הקובץ')) getSelection().collapse(n, 7)");
        let f = field(&page.1[0]);
        assert_eq!(f.selection, Range { start: at + 7, len: 0 });
        let range = panel_core::text::paragraph_at(&f.text, f.selection.start).unwrap();
        assert_eq!(slice(&f.text, range), Some(OWN));
        // Where the counting is off, nothing is chosen and the caret goes back.
        assert!(!page.1[0].choose(Range { start: range.start + 1, len: range.len }, OWN));
        assert_eq!(field(&page.1[0]).selection, f.selection);
        assert!(page.1[0].choose(range, OWN));
        let with = "The file is ready 😀, let's talk on Tuesday";
        page.js(&format!("document.execCommand('insertText', false, {with:?})"));
        let after = panel_core::text::splice(&f.text, range, with).unwrap();
        assert!(Native::holds(&page.1[0], &after), "{:?}", page.1[0].text());
    }

    #[test]
    #[ignore]
    fn fields_of_a_web_mail() {
        one_paragraph(&mut Page::open(&format!(r#"<div contenteditable role="textbox" aria-multiline="true">{MAIL}</div>"#), false, 1));
        one_paragraph(&mut Page::open(&format!("<body contenteditable>{MAIL}</body>"), false, 1));
    }
    #[test]
    #[ignore]
    fn fields_that_are_a_whole_page() {
        one_paragraph(&mut Page::open(&format!("<body>{MAIL}<script>document.designMode='on'; getSelection().collapse(document.querySelector('div').firstChild, 0)</script></body>"), true, 1));
    }
    #[test]
    #[ignore]
    fn fields_only_for_reading() {
        let page = Page::open("<p id=a>Hi Dana, the file is ready.</p><p>Other words</p><script>setTimeout(() => getSelection().selectAllChildren(a), 300)</script>", true, 1);
        let f = field(&page.1[0]);
        assert_eq!((f.text.as_str(), f.editable, f.selection.len), ("Hi Dana, the file is ready.", false, 27));
    }
}
