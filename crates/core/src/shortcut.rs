//! Keyboard shortcuts: reading, checking and naming them. A key is its place on the keyboard
//! (the browser's `KeyboardEvent.code`), so a Hebrew layout gives the same shortcut as an English one.
use crate::lang::Lang;
use crate::texts::fill;

pub const DEFAULT_TOGGLE: &str = "Ctrl+Alt+T";
pub const DEFAULT_APPROVE: &str = "Ctrl+Alt+R";
pub const DEFAULT_FIX: &str = "CmdOrCtrl+Shift+H";
/// Taken only right after a correction. At any other time the key goes to the app as always.
pub const DEFAULT_UNDO: &str = "CmdOrCtrl+Z";

/// Names of Control, Alt, Shift and Command/Windows, in the order they are shown.
pub fn modifiers(mac: bool) -> [&'static str; 4] {
    if mac { ["⌃", "⌥", "⇧", "⌘"] } else { ["Ctrl", "Alt", "Shift", "Win"] }
}

/// Code, name on the button, name for a screen reader.
const KEYS: [(&str, &str, &str); 34] = [
    ("Space", "Space", "Space"),
    ("Tab", "Tab", "Tab"),
    ("Enter", "Enter", "Enter"),
    ("NumpadEnter", "Enter", "Enter"),
    ("Escape", "Esc", "Escape"),
    ("Backspace", "Backspace", "Backspace"),
    ("Delete", "Delete", "Delete"),
    ("Home", "Home", "Home"),
    ("End", "End", "End"),
    ("PageUp", "Page Up", "Page Up"),
    ("PageDown", "Page Down", "Page Down"),
    ("ArrowUp", "↑", "Up Arrow"),
    ("ArrowDown", "↓", "Down Arrow"),
    ("ArrowLeft", "←", "Left Arrow"),
    ("ArrowRight", "→", "Right Arrow"),
    ("Minus", "-", "Minus"),
    ("Equal", "=", "Equals"),
    ("BracketLeft", "[", "Left Bracket"),
    ("BracketRight", "]", "Right Bracket"),
    ("Backslash", "\\", "Backslash"),
    ("Semicolon", ";", "Semicolon"),
    ("Quote", "'", "Quote"),
    ("Comma", ",", "Comma"),
    ("Period", ".", "Period"),
    ("Slash", "/", "Slash"),
    ("Backquote", "`", "Backquote"),
    ("NumpadAdd", "Num +", "Keypad Plus"),
    ("NumpadSubtract", "Num -", "Keypad Minus"),
    ("NumpadMultiply", "Num *", "Keypad Times"),
    ("NumpadDivide", "Num /", "Keypad Divide"),
    ("NumpadDecimal", "Num .", "Keypad Point"),
    ("NumpadEqual", "Num =", "Keypad Equals"),
    ("Insert", "Insert", "Insert"),
    ("Pause", "Pause", "Pause"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Command on a Mac, the Windows key elsewhere.
    pub meta: bool,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    NoModifier,
    Key,
    Reserved,
    Same,
}

/// "R", "r" and "KeyR" are all KeyR. Older settings files hold the short form.
fn code(token: &str) -> Option<String> {
    let up = token.to_ascii_uppercase();
    let one = |s: &str, ok: fn(&u8) -> bool| s.len() == 1 && s.as_bytes().iter().all(ok);
    let letter = up.strip_prefix("KEY").unwrap_or(&up);
    if one(letter, u8::is_ascii_uppercase) {
        return Some(format!("Key{letter}"));
    }
    let digit = up.strip_prefix("DIGIT").unwrap_or(&up);
    if one(digit, u8::is_ascii_digit) {
        return Some(format!("Digit{digit}"));
    }
    if let Some(n) = up.strip_prefix("NUMPAD").filter(|n| one(n, u8::is_ascii_digit)) {
        return Some(format!("Numpad{n}"));
    }
    if up.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=20).contains(&n)) {
        return Some(up);
    }
    KEYS.iter().find(|k| k.0.eq_ignore_ascii_case(token) || k.1 == token).map(|k| k.0.into())
}

impl Shortcut {
    pub fn parse(text: &str, mac: bool) -> Option<Self> {
        let mut s = Shortcut { ctrl: false, alt: false, shift: false, meta: false, code: String::new() };
        for token in text.split('+').map(str::trim) {
            if !s.code.is_empty() {
                return None;
            }
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => s.ctrl = true,
                "alt" | "option" => s.alt = true,
                "shift" => s.shift = true,
                "cmd" | "command" | "super" => s.meta = true,
                "cmdorctrl" | "cmdorcontrol" | "commandorctrl" | "commandorcontrol" => {
                    if mac { s.meta = true } else { s.ctrl = true }
                }
                _ => s.code = code(token)?,
            }
        }
        (!s.code.is_empty()).then_some(s)
    }

    /// The form that is saved and given to the system.
    pub fn stored(&self) -> String {
        let key = self.code.strip_prefix("Key").or(self.code.strip_prefix("Digit")).unwrap_or(&self.code);
        self.join(["Ctrl", "Alt", "Shift", "Super"], key, "+")
    }

    pub fn label(&self, mac: bool) -> String {
        self.join(modifiers(mac), &self.key(false), if mac { "" } else { "+" })
    }

    /// For a screen reader, which may skip or misread the symbols.
    pub fn spoken(&self, mac: bool) -> String {
        let names = if mac { ["Control", "Option", "Shift", "Command"] } else { ["Control", "Alt", "Shift", "Windows"] };
        self.join(names, &self.key(true), " ")
    }

    fn key(&self, spoken: bool) -> String {
        if let Some(k) = KEYS.iter().find(|k| k.0 == self.code) {
            return if spoken { k.2 } else { k.1 }.into();
        }
        if let Some(n) = self.code.strip_prefix("Numpad") {
            return if spoken { format!("Keypad {n}") } else { format!("Num {n}") };
        }
        self.code.strip_prefix("Key").or(self.code.strip_prefix("Digit")).unwrap_or(&self.code).into()
    }

    fn join(&self, names: [&str; 4], key: &str, between: &str) -> String {
        let held = [self.ctrl, self.alt, self.shift, self.meta];
        let mut parts: Vec<&str> = names.into_iter().zip(held).filter(|(_, h)| *h).map(|(n, _)| n).collect();
        parts.push(key);
        parts.join(between)
    }

    /// Shortcuts that people use everywhere. fishy would take them away from every other app.
    fn reserved(&self, mac: bool) -> bool {
        let Shortcut { ctrl, alt, shift, meta, .. } = *self;
        let key = self.code.as_str();
        let letter = |set: &str| key.strip_prefix("Key").is_some_and(|k| set.contains(k));
        // Enter sends messages, with or without modifiers.
        if matches!(key, "Enter" | "NumpadEnter" | "Tab" | "Escape") {
            return true;
        }
        let moves = key.starts_with("Arrow") || matches!(key, "Backspace" | "Delete" | "Home" | "End" | "PageUp" | "PageDown");
        if !mac {
            return meta
                || (moves && !(ctrl && alt))
                || (ctrl && alt && key == "Delete")
                || (ctrl && !alt && (letter("ABCFINOPSTUVWXYZ") || key == "Space"))
                || (alt && !ctrl && matches!(key, "F4" | "Space"));
        }
        if key == "Space" {
            return !(shift && ctrl && (alt || meta));
        }
        match (ctrl, alt, meta) {
            _ if moves && !(ctrl && (alt || meta)) => true,
            (false, false, true) => {
                (letter("ACHMQVXZ") && !(shift && key == "KeyH"))
                    || matches!(key, "Comma" | "Backquote" | "F5")
                    || (shift && matches!(key, "Digit3" | "Digit4" | "Digit5"))
            }
            (false, true, true) => letter("DHMVW"),
            (true, false, true) => letter("DFQ"),
            // Moving and deleting inside text fields.
            (true, false, false) => letter("ABDEFHKLNOPTVY"),
            _ => false,
        }
    }

    /// Common in other apps but not dangerous to lose: allowed, with a warning.
    fn common(&self, mac: bool) -> bool {
        let Shortcut { ctrl, alt, shift, meta, .. } = *self;
        let digit = self.code.strip_prefix("Digit").is_some_and(|d| d != "0");
        if !mac {
            return ctrl && !alt && !shift && digit;
        }
        meta && !ctrl && !alt && ((!shift && digit) || self.code.strip_prefix("Key").is_some_and(|k| "BFGIKLNOPRSTUW".contains(k)))
    }

    /// `undo`: used only right after a correction, so it may be the usual one.
    pub fn check(&self, others: &[Shortcut], undo: bool, mac: bool) -> Result<(), Refused> {
        if !(self.ctrl || self.alt || self.meta) {
            return Err(Refused::NoModifier);
        }
        if others.contains(self) {
            return Err(Refused::Same);
        }
        let usual = undo && self.code == "KeyZ";
        if self.reserved(mac) && !usual { Err(Refused::Reserved) } else { Ok(()) }
    }
}

/// `text` comes from the setup screen, for example "Ctrl+Alt+KeyR".
pub fn accept(text: &str, others: &[&str], undo: bool, mac: bool, mine: Lang) -> Result<Shortcut, String> {
    let tell = |r: Refused, label: &str| match r {
        Refused::NoModifier if mac => fill(mine, "keys.modifier", &[]),
        Refused::NoModifier => fill(mine, "keys.modifier.windows", &[]),
        Refused::Key => fill(mine, "keys.odd", &[]),
        Refused::Reserved => fill(mine, "keys.reserved", &[("keys", &isolate(label))]),
        Refused::Same => fill(mine, "keys.same", &[]),
    };
    let s = Shortcut::parse(text, mac).ok_or_else(|| tell(Refused::Key, ""))?;
    let others: Vec<Shortcut> = others.iter().filter_map(|o| Shortcut::parse(o, mac)).collect();
    s.check(&others, undo, mac).map_err(|r| tell(r, &s.label(mac)))?;
    Ok(s)
}

/// What people should know about a shortcut that other apps use too. The replace shortcut is taken
/// only while the panel shows a translation, the others as long as the app is open.
pub fn warning(stored: &str, replace: bool, mac: bool, mine: Lang) -> Option<String> {
    let s = Shortcut::parse(stored, mac).filter(|s| s.common(mac))?;
    Some(fill(mine, if replace { "keys.shared.replace" } else { "keys.shared" }, &[("keys", &isolate(&s.label(mac)))]))
}

/// Keeps a shortcut in left-to-right order inside a sentence of either direction.
pub fn isolate(label: &str) -> String {
    format!("\u{2066}{label}\u{2069}")
}

/// A saved shortcut as people see it. An unknown one is shown as it was written.
pub fn label(stored: &str, mac: bool) -> String {
    Shortcut::parse(stored, mac).map_or_else(|| stored.into(), |s| s.label(mac))
}

pub fn spoken(stored: &str, mac: bool) -> String {
    Shortcut::parse(stored, mac).map_or_else(|| stored.into(), |s| s.spoken(mac))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mac(s: &str) -> Result<String, Refused> {
        let k = Shortcut::parse(s, true).ok_or(Refused::Key)?;
        k.check(&[], false, true).map(|_| k.label(true))
    }

    #[test]
    fn old_settings_and_recorded_keys_are_the_same() {
        for s in ["Ctrl+Alt+R", "Ctrl+Alt+KeyR", "control + option + r"] {
            assert_eq!(Shortcut::parse(s, true).unwrap().stored(), "Ctrl+Alt+R");
        }
        assert_eq!(Shortcut::parse("CmdOrCtrl+Shift+Digit7", true).unwrap().stored(), "Shift+Super+7");
        assert_eq!(Shortcut::parse("CmdOrCtrl+Shift+7", false).unwrap().stored(), "Ctrl+Shift+7");
        for s in ["", "Ctrl+Alt", "Ctrl+R+T", "Ctrl+Alt+ק", "Ctrl+IntlBackslash", "Ctrl+F21", "Ctrl+Fn"] {
            assert_eq!(Shortcut::parse(s, true), None, "{s}");
        }
        for s in [DEFAULT_TOGGLE, DEFAULT_APPROVE] {
            for m in [true, false] {
                assert_eq!(accept(s, &[], false, m, Lang::He).unwrap().stored(), s);
            }
        }
    }

    #[test]
    fn names_per_system() {
        for (s, m, w, said) in [
            ("Ctrl+Alt+KeyR", "⌃⌥R", "Ctrl+Alt+R", "Control Option R"),
            ("Ctrl+Alt+Shift+Super+Digit1", "⌃⌥⇧⌘1", "Ctrl+Alt+Shift+Win+1", "Control Option Shift Command 1"),
            ("Ctrl+Alt+ArrowLeft", "⌃⌥←", "Ctrl+Alt+←", "Control Option Left Arrow"),
            ("Alt+F6", "⌥F6", "Alt+F6", "Option F6"),
            ("Ctrl+Alt+Numpad4", "⌃⌥Num 4", "Ctrl+Alt+Num 4", "Control Option Keypad 4"),
            ("Ctrl+Alt+Quote", "⌃⌥'", "Ctrl+Alt+'", "Control Option Quote"),
        ] {
            assert_eq!((label(s, true), label(s, false), spoken(s, true)), (m.into(), w.into(), said.into()));
        }
        assert_eq!(label("something odd", true), "something odd");
    }

    #[test]
    fn everyday_shortcuts_are_refused() {
        for s in ["Super+C", "Super+V", "Super+Z", "Shift+Super+Z", "Super+Q", "Super+Tab", "Super+Space", "Ctrl+Space", "Ctrl+Alt+Space",
            "Super+Enter", "Ctrl+Alt+Enter", "Alt+ArrowLeft", "Alt+Backspace", "Ctrl+ArrowUp", "Shift+Super+4", "Ctrl+A", "Super+Alt+Escape"] {
            assert_eq!(mac(s), Err(Refused::Reserved), "{s}");
        }
        for s in ["R", "Shift+R", "F5", "Shift+F5", "Enter"] {
            assert_eq!(mac(s), Err(Refused::NoModifier), "{s}");
        }
        for s in ["Ctrl+Alt+R", "Alt+E", "Super+J", "Ctrl+Alt+ArrowLeft", "Ctrl+Super+R", "Ctrl+Alt+C", "Ctrl+F6", "Ctrl+Alt+Shift+Space"] {
            assert!(mac(s).is_ok(), "{s}");
        }
        for (s, ok) in [("Ctrl+C", false), ("Alt+F4", false), ("Super+R", false), ("Ctrl+Alt+Delete", false), ("Ctrl+Alt+R", true), ("Ctrl+Shift+J", true)] {
            assert_eq!(Shortcut::parse(s, false).unwrap().check(&[], false, false).is_ok(), ok, "{s}");
        }
    }

    #[test]
    fn shortcuts_of_other_apps_come_with_a_warning() {
        for s in ["Super+2", "Super+T", "Super+W", "Super+F", "Super+S", "Shift+Super+T"] {
            assert!(mac(s).is_ok() && warning(s, true, true, Lang::He).unwrap().contains("כרגיל") && warning(s, false, true, Lang::He).unwrap().contains("לא יפעל"), "{s}");
        }
        for s in [DEFAULT_TOGGLE, DEFAULT_APPROVE, DEFAULT_FIX, DEFAULT_UNDO, "Super+0", "Ctrl+Super+2"] {
            assert_eq!(warning(s, false, true, Lang::He), None, "{s}");
        }
    }

    #[test]
    fn in_english_too() {
        assert!(accept("Super+KeyC", &[], false, true, Lang::En).unwrap_err().starts_with("\u{2066}⌘C\u{2069} is kept"));
        assert!(warning("Super+2", true, true, Lang::En).unwrap().contains("as usual"));
    }

    #[test]
    fn two_actions_need_two_shortcuts() {
        assert!(accept("Ctrl+Alt+KeyT", &[DEFAULT_APPROVE, "control+option+t"], false, true, Lang::He).unwrap_err().contains("אחרת"));
        assert!(accept("Ctrl+Alt+KeyY", &["Ctrl+Alt+T"], false, true, Lang::He).is_ok());
        assert!(accept("Super+KeyC", &[], false, true, Lang::He).unwrap_err().contains("\u{2066}⌘C\u{2069}"));
        // The defaults of the program that the correction came from. ⌘Z only for undo.
        assert_eq!(accept(DEFAULT_FIX, &[], false, true, Lang::He).unwrap().label(true), "⇧⌘H");
        assert!(accept(DEFAULT_UNDO, &[], false, true, Lang::He).is_err() && accept(DEFAULT_UNDO, &[], true, true, Lang::He).is_ok());
        assert!(accept("Super+KeyC", &[], true, true, Lang::He).is_err());
    }
}
