//! Keyboard shortcuts for tools (GitHub #6): which keys, which tool and how it acts. A shortcut is an ordinary
//! [`PenBinding`] whose signal starts with [`PREFIX`], so it runs through the same [`crate::pen_shortcuts::SignalRouter`]
//! as the pen buttons. Unlike a learned pen key (`KEY:DESKTOP:…`, any modifiers) it needs exactly its modifiers.
use crate::pen_shortcuts::holdable;
use crate::settings::PenBinding;

/// Signals of keyboard shortcuts: `KEYS:Ctrl+Shift+E`, `KEYS:Space`.
pub const PREFIX: &str = "KEYS:";
/// Marks a binding that only switches to its tool ([`KeyMode::Switch`]); older versions read it as switching to and fro.
const SWITCH_KEY: &str = "switch";

/// How a tool shortcut acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyMode {
    /// Press: the tool; press again: back to the tool before.
    Toggle,
    /// The tool only while the key is down.
    Hold,
    /// Press: the tool, and it stays, however often the key is pressed.
    Switch,
}

impl PenBinding {
    pub fn mode(&self) -> KeyMode {
        if self.hold {
            KeyMode::Hold
        } else if self.extra.get(SWITCH_KEY).and_then(|v| v.as_bool()) == Some(true) {
            KeyMode::Switch
        } else {
            KeyMode::Toggle
        }
    }

    pub fn set_mode(&mut self, mode: KeyMode) {
        self.hold = mode == KeyMode::Hold;
        if mode == KeyMode::Switch {
            self.extra.insert(SWITCH_KEY.into(), true.into());
        } else {
            self.extra.remove(SWITCH_KEY);
        }
    }

    /// A keyboard shortcut (not a pen button).
    pub fn is_key(&self) -> bool {
        self.signal.starts_with(PREFIX)
    }

    /// A shortcut `keys` (as from [`combo`]) for `action`.
    pub fn key(keys: &str, action: &str, mode: KeyMode) -> Self {
        let mut binding = PenBinding {
            signal: format!("{PREFIX}{keys}"),
            action: action.into(),
            hold: false,
            extra: Default::default(),
        };
        binding.set_mode(mode);
        binding
    }

    /// The keys of a shortcut without the prefix.
    pub fn keys(&self) -> Option<&str> {
        self.signal.strip_prefix(PREFIX)
    }
}

/// Name of a key with its modifiers, always in the same order. `command` is Ctrl, on the Mac the command key.
pub fn combo(command: bool, alt: bool, shift: bool, key: &str) -> String {
    let mut out = String::new();
    for (on, name) in [(command, "Ctrl+"), (alt, "Alt+"), (shift, "Shift+")] {
        if on {
            out.push_str(name);
        }
    }
    out.push_str(key);
    out
}

/// Keys that keep their fixed meaning: leaving, deleting, and the commands every program has.
pub fn reserved(keys: &str) -> bool {
    matches!(
        keys,
        "Escape"
            | "Tab"
            | "Shift+Tab"
            | "Enter"
            | "Delete"
            | "Backspace"
            | "Ctrl+Z"
            | "Ctrl+Shift+Z"
            | "Ctrl+Y"
            | "Ctrl+C"
            | "Ctrl+X"
            | "Ctrl+V"
            | "Ctrl+A"
            | "Ctrl+F"
            | "Ctrl+S"
            | "Alt+F4"
    )
}

/// Keys that turn the slides of a presentation; there they are no shortcuts.
pub fn turns_slides(keys: &str) -> bool {
    matches!(
        keys,
        "Space"
            | "ArrowLeft"
            | "ArrowRight"
            | "ArrowUp"
            | "ArrowDown"
            | "PageUp"
            | "PageDown"
            | "Home"
            | "End"
    )
}

/// The set offered for a start, close to other drawing programs.
pub fn suggested() -> Vec<PenBinding> {
    [
        ("Space", "HAND", KeyMode::Hold),
        ("Z", "ZOOM", KeyMode::Hold),
        ("P", "PEN", KeyMode::Switch),
        ("H", "HIGHLIGHTER", KeyMode::Toggle),
        ("E", "ERASER", KeyMode::Toggle),
        ("L", "LASSO", KeyMode::Toggle),
        ("S", "SHAPE", KeyMode::Toggle),
        ("T", "TEXT", KeyMode::Toggle),
    ]
    .into_iter()
    .map(|(keys, action, mode)| PenBinding::key(keys, action, mode))
    .collect()
}

/// Gives shortcut `index` the keys `keys`. Another shortcut with the same keys loses them (one key, one action).
pub fn assign(bindings: &mut Vec<PenBinding>, index: usize, keys: &str) {
    let signal = format!("{PREFIX}{keys}");
    let Some(target) = bindings.get_mut(index) else {
        return;
    };
    target.signal = signal.clone();
    let mut at = 0;
    bindings.retain(|b| {
        let keep = at == index || b.signal != signal;
        at += 1;
        keep
    });
}

/// The ways an action can act: a tool in all three, a command only once.
pub fn has_modes(action: &str) -> bool {
    holdable(action) || action == "TEXT"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pen_shortcuts::{Action, SignalRouter};
    use crate::settings::Settings;

    #[test]
    fn a_mode_survives_saving_and_older_versions_still_read_the_binding() {
        for mode in [KeyMode::Toggle, KeyMode::Hold, KeyMode::Switch] {
            let binding = PenBinding::key("Ctrl+E", "ERASER", mode);
            let text = serde_json::to_string(&binding).unwrap();
            let read: PenBinding = serde_json::from_str(&text).unwrap();
            assert_eq!((read.mode(), read.keys()), (mode, Some("Ctrl+E")));
        }
        let old: PenBinding =
            serde_json::from_str(r#"{"s":"BTN:PRIMARY","a":"LASSO","h":true}"#).unwrap();
        assert!(old.mode() == KeyMode::Hold && !old.is_key());
    }

    #[test]
    fn the_same_keys_belong_to_one_shortcut() {
        let mut all = suggested();
        let before = all.len();
        // The eraser gets the key of the lasso.
        assign(&mut all, 4, "L");
        assert_eq!(all.len(), before - 1);
        assert_eq!(all[4].action, "ERASER");
        assert!(!all.iter().any(|b| b.action == "LASSO"));
        // Its own key again changes nothing.
        assign(&mut all, 4, "L");
        assert_eq!(all.len(), before - 1);
    }

    #[test]
    fn suggested_shortcuts_are_free_unique_and_known() {
        let all = suggested();
        for (i, b) in all.iter().enumerate() {
            assert!(!reserved(b.keys().unwrap()));
            assert!(crate::pen_shortcuts::ACTIONS
                .iter()
                .any(|a| a.0 == b.action));
            assert!(all[i + 1..].iter().all(|c| c.signal != b.signal));
        }
        assert_eq!(combo(true, false, true, "E"), "Ctrl+Shift+E");
    }

    #[test]
    fn the_router_tells_the_three_modes_apart() {
        let mut router = SignalRouter::default();
        let settings = Settings {
            pen_bindings: Some(vec![
                PenBinding::key("Space", "HAND", KeyMode::Hold),
                PenBinding::key("E", "ERASER", KeyMode::Toggle),
                PenBinding::key("P", "PEN", KeyMode::Switch),
            ]),
            ..Default::default()
        };
        router.configure(&settings);
        let action = |id: &str, held, stay| {
            vec![Action {
                id: id.into(),
                held,
                stay,
            }]
        };
        assert_eq!(
            router.emit("KEYS:Space", true, 0),
            action("HAND", Some(true), false)
        );
        assert!(
            router.emit("KEYS:Space", true, 30).is_empty(),
            "key repeat does nothing"
        );
        assert_eq!(
            router.emit("KEYS:Space", false, 60),
            action("HAND", Some(false), false)
        );
        assert_eq!(
            router.emit("KEYS:E", true, 90),
            action("ERASER", None, false)
        );
        assert_eq!(router.emit("KEYS:P", true, 120), action("PEN", None, true));
    }
}
