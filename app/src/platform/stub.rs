//! Windows is NOT implemented yet. The plan is UI Automation: IUIAutomation::GetFocusedElement,
//! TextPattern for text, selection and bounds, and paste through SendInput for replacing.
//! The panel needs WS_EX_NOACTIVATE and a WM_MOUSEACTIVATE handler that returns MA_NOACTIVATE.
//! Everything outside this folder is shared and should not need to change.
use super::{Platform, Written};
use panel_core::controller::{Focus, Replacement};
use panel_core::place::Rect;

pub struct Native;
impl Native {
    pub fn new() -> Self {
        Native
    }
}
impl Platform for Native {
    fn trusted(&self) -> bool {
        false
    }
    fn focus(&self) -> Focus {
        Focus::None
    }
    fn replace(&self, _: &Replacement) -> Written {
        Written::No
    }
}
pub fn request_accessibility() {}
pub fn prepare_panel(_: &tauri::WebviewWindow, _: impl Fn(Rect) + Send + 'static) {}
pub fn show_panel(w: &tauri::WebviewWindow) {
    let _ = w.show();
}
pub fn plain(_: &tauri::WebviewWindow) {}
pub fn try_mode(_: &tauri::WebviewWindow, _: bool) {}
pub fn brightness(_: &tauri::WebviewWindow) -> Option<[f64; 2]> {
    None
}
pub fn below_title(_: &tauri::WebviewWindow) -> Option<f64> {
    None
}
pub fn picture(_: &tauri::WebviewWindow, done: impl Fn(Option<Vec<u8>>) + 'static) {
    done(None);
}
pub fn resized(_: &tauri::WebviewWindow) {}
pub fn watch_escape(_: &tauri::WebviewWindow, _: Option<impl Fn() + Send + 'static>) {}
pub fn keep_visible(_: &tauri::WebviewWindow) {}
pub fn dragging() -> bool {
    false
}

#[derive(Clone, Default, PartialEq)]
pub struct Correction {
    pub on: bool,
    pub auto: bool,
    pub words: usize,
    pub pair: Option<String>,
    /// For the names of the layouts.
    pub language: &'static str,
    pub undo: Option<panel_core::shortcut::Shortcut>,
}
#[derive(Clone, Default, serde::Serialize)]
pub struct KeyboardState {
    pub pairs: Vec<(String, String)>,
    pub pair: Option<String>,
    pub reliable: bool,
    pub other_running: bool,
    pub watching: bool,
}
/// The plan: GetKeyboardLayoutList and ToUnicodeEx for the layouts, WH_KEYBOARD_LL for the typing, and
/// ISpellChecker for the dictionaries. The rules themselves are in panel_core::layout.
pub fn keep_correcting(_: &tauri::AppHandle, _: Correction, _: impl Fn() + Send + 'static) -> Option<KeyboardState> {
    None
}
pub fn convert(_: &tauri::AppHandle, _: String, _: bool) -> Option<(String, Option<panel_core::layout::To>)> {
    None
}
pub fn corrected(_: &tauri::AppHandle, _: panel_core::layout::To, _: bool) {}
pub fn writing(_: &tauri::AppHandle, _: bool) {}
pub fn change_by_copying(_: impl Fn(&str) -> Option<String>) -> Option<bool> {
    None
}

pub fn already_running() -> bool {
    false
}
pub fn language() -> Option<String> {
    None
}
pub fn free_space(_: &std::path::Path) -> Option<u64> {
    None
}
pub fn open_in_browser(_: &'static str) {}

/// The words that the system's dictionary does not have. Without a dictionary, none.
pub fn unknown_words(_: &tauri::AppHandle, _: Vec<String>, _: &'static str) -> Vec<String> {
    vec![]
}
