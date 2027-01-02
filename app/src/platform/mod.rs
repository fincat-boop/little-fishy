//! The only part that differs between operating systems.
use panel_core::controller::{Focus, Replacement};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod keyboard;
#[cfg(target_os = "macos")]
pub use {keyboard::*, macos::*};

#[cfg(windows)]
#[path = "windows.rs"]
mod win;
#[cfg(windows)]
#[path = "windows_keyboard.rs"]
mod keyboard;
#[cfg(windows)]
pub use {keyboard::*, win::*};

#[cfg(not(any(target_os = "macos", windows)))]
mod stub;
#[cfg(not(any(target_os = "macos", windows)))]
pub use stub::*;

/// The bundle identifier before the first public version. The one in use is in tauri.conf.json.
pub const EARLIER: &str = "local.dag.translate";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// Read back: the field holds `r.after`.
    Yes,
    /// Nothing was sent to the field.
    No,
    /// Sent, but the field could not be read back as expected. Never tried a second time.
    Unsure,
}

pub trait Platform: Send {
    /// Whether the person has allowed this app to read and write other apps' fields.
    fn trusted(&self) -> bool;
    fn focus(&self) -> Focus;
    /// Must never press Return.
    fn replace(&self, r: &Replacement) -> Written;
}

// Each platform also provides, for the panel window:
//   prepare_panel(window, on_drop)  never takes the keyboard or activates the app; the mouse drags it
//   show_panel(window)              shows it without activating the app
//   resized(window)                 called after its size changed
//   keep_visible(window)            called now and then while it is shown
//   watch_escape(window, Some(f))   calls f on Escape, without taking the key from the other app
//   dragging() -> bool              the mouse is moving it right now
//   keep_correcting(app, choice, undo)  watches the typing and corrects the wrong layout by itself
//   convert(app, text, force)       the text on the other layout; `corrected` goes on typing in it
//   writing(app, on)                the watch above keeps out while a field is being written
//   change_by_copying(f)            corrects a selection that cannot be read
//   free_space(path), open_in_browser(page)
//   request_accessibility()         asks the system for permission, on the person's click
