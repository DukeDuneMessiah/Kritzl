//! Thin desktop binding of the shared button rules to existing editor commands.
use super::*;
/// Which keys are shortcuts right now.
struct KeyTaker<'a> {
    bindings: &'a [kritzl_core::settings::PenBinding],
    /// Something is being typed: letters stay letters.
    typing: bool,
    /// The settings wait for the key a pen sends.
    learning: bool,
    /// A notebook is open and nothing lies over it.
    shortcuts: bool,
    /// A presentation with slides runs.
    slides: bool,
}

impl KeyTaker<'_> {
    fn bound(&self, signal: &str) -> bool {
        self.bindings
            .iter()
            .any(|b| b.signal.split('>').any(|s| s == signal))
    }

    /// The signal a pressed key stands for, if it is a shortcut.
    fn signal(&self, key: egui::Key, modifiers: egui::Modifiers) -> Option<String> {
        use kritzl_core::key_shortcuts::{PREFIX, combo, turns_slides};
        let name = format!("{key:?}");
        let pen_key = format!("KEY:DESKTOP:{name}");
        // A key that writes or edits stays one while something is typed; pens send function keys as well.
        let writes = !name
            .strip_prefix('F')
            .is_some_and(|n| n.parse::<u8>().is_ok());
        if self.learning || (self.bound(&pen_key) && !(self.typing && writes)) {
            return Some(pen_key);
        }
        let keys = combo(modifiers.command, modifiers.alt, modifiers.shift, &name);
        let signal = format!("{PREFIX}{keys}");
        (self.shortcuts
            && !self.typing
            && !(self.slides && turns_slides(&keys))
            && self.bound(&signal))
        .then_some(signal)
    }

    /// Takes the shortcut keys and their letters out of `events`; `down` keeps the ones being held.
    fn take(
        &self,
        events: &mut Vec<egui::Event>,
        down: &mut Vec<(egui::Key, String)>,
    ) -> Vec<(String, bool)> {
        let mut signals = vec![];
        let mut suppress_text = false;
        events.retain(|event| {
            let egui::Event::Key {
                key,
                pressed,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            if *key == egui::Key::Escape {
                return true;
            }
            let held = down.iter().position(|(k, _)| k == key);
            if !*pressed {
                let Some(at) = held else { return true };
                signals.push((down.remove(at).1, false));
                return false;
            }
            if held.is_some() || *repeat {
                // Held down the key repeats, and so does its letter.
                suppress_text |= held.is_some();
                return held.is_none();
            }
            let Some(signal) = self.signal(*key, *modifiers) else {
                return true;
            };
            signals.push((signal.clone(), true));
            down.push((*key, signal));
            suppress_text = true;
            false
        });
        if suppress_text {
            events.retain(|e| !matches!(e, egui::Event::Text(_)));
        }
        signals
    }
}

impl App {
    /// Takes the keys that belong to a shortcut or to the pen out of egui's input and turns them into signals.
    pub(super) fn take_shortcut_keys(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        use kritzl_core::key_shortcuts::combo;
        if !raw.focused {
            // The release goes to another window; the router lets go too (`handle_pen_signals`).
            self.shortcut_keys.clear();
        }
        if self.settings_open && settings_ui::keys::capturing(ctx) {
            raw.events.retain(|event| {
                let keys = match event {
                    egui::Event::Key { pressed: false, .. } => return true,
                    egui::Event::Key { key, modifiers, .. } => combo(
                        modifiers.command,
                        modifiers.alt,
                        modifiers.shift,
                        &format!("{key:?}"),
                    ),
                    egui::Event::Copy => "Ctrl+C".into(),
                    egui::Event::Cut => "Ctrl+X".into(),
                    egui::Event::Paste(_) => "Ctrl+V".into(),
                    egui::Event::Text(_) => return false,
                    _ => return true,
                };
                settings_ui::keys::captured(ctx, (keys != "Escape").then_some(keys));
                false
            });
            return;
        }
        // Most frames bring only pointer events.
        if !raw
            .events
            .iter()
            .any(|e| matches!(e, egui::Event::Key { .. }))
        {
            return;
        }
        let bindings = kritzl_core::pen_shortcuts::SignalRouter::bindings(&self.cfg.settings);
        let typing = ctx.egui_wants_keyboard_input()
            || self.editor.as_ref().is_some_and(Editor::takes_typing);
        let taker = KeyTaker {
            bindings: &bindings,
            typing,
            learning: self.settings_open && self.learn_pen,
            shortcuts: !self.settings_open
                && !self.location_dialog_open()
                && self.editor.is_some()
                && ctx.memory(|m| m.top_modal_layer().is_none()),
            slides: self.editor.as_ref().is_some_and(Editor::presents_slides),
        };
        let signals = taker.take(&mut raw.events, &mut self.shortcut_keys);
        self.pen.signals.extend(signals);
    }

    pub(super) fn handle_pen_signals(&mut self, ctx: &egui::Context) {
        let now = self.input_clock.elapsed().as_millis() as u64;
        let mut actions = self.pen_router.configure(&self.cfg.settings);
        let signals = std::mem::take(&mut self.pen.signals);
        #[cfg(windows)]
        for (signal, down) in &signals {
            if signal.starts_with("BTN:") {
                crate::pen_button_diag::log(format_args!("Kritzl {signal} down={down}"));
            }
        }
        let focused = ctx.input(|i| i.focused);
        for (signal, down) in &signals {
            if *down {
                if let Some((last, at)) = &self.last_pen_press
                    && last == signal
                {
                    self.pen_press_gap = Some((signal.clone(), now.saturating_sub(*at)));
                }
                self.last_pen_press = Some((signal.clone(), now));
            }
        }
        if self.settings_open || self.location_dialog_open() || !focused {
            actions.extend(self.pen_router.cancel());
            if let Some(ed) = &mut self.editor {
                ed.release_pen_hold();
            }
            for (signal, down) in signals {
                if down {
                    self.last_pen_signal = Some(signal.clone());
                    if self.learn_pen && self.settings_open {
                        let mut bindings = self.cfg.settings.effective_bindings();
                        if !bindings.iter().any(|b| b.signal == signal) {
                            bindings.push(kritzl_core::settings::PenBinding {
                                signal,
                                action: self.cfg.settings.pen_action.clone(),
                                hold: false,
                                extra: Default::default(),
                            });
                            self.cfg.settings.pen_bindings = Some(bindings);
                            if let Err(e) = self.cfg.save() {
                                self.toast(e);
                            }
                        }
                        self.learn_pen = false;
                    }
                }
            }
            return;
        }
        for (signal, down) in signals {
            if down {
                self.last_pen_signal = Some(signal.clone());
            }
            actions.extend(self.pen_router.emit(&signal, down, now));
        }
        // A custom single-press assignment of the second button takes precedence over the pen's eraser. A
        // double-click alone leaves the eraser in place while holding.
        if self.pen_router.has_single("BTN:SECONDARY") {
            self.pen.eraser = false;
        }
        actions.extend(self.pen_router.tick(now));
        if let Some(deadline) = self.pen_router.deadline() {
            ctx.request_repaint_after(Duration::from_millis(deadline.saturating_sub(now)));
        }
        for action in actions {
            // Screen clip from another program: the app starts the system tool (Kritzl steps aside first).
            if action.id == "SCREEN_CLIP" {
                if action.held != Some(false) {
                    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
                    if let Err(e) = self.screen_clip.start(ctx, true) {
                        self.toast(e);
                    }
                }
                continue;
            }
            if let Some(ed) = &mut self.editor {
                let done = if action.stay {
                    ed.pen_choice(&action.id)
                } else {
                    ed.pen_action(&action.id, action.held)
                };
                if let Err(e) = done {
                    self.toast(e);
                }
            } else if action.held != Some(false)
                && (action.id == "QUICK_NOTE" || self.cfg.settings.quick_pen_button)
            {
                self.new_note(true, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kritzl_core::key_shortcuts::KeyMode;
    use kritzl_core::settings::PenBinding;

    fn event(key: egui::Key, pressed: bool, repeat: bool, ctrl: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat,
            modifiers: if ctrl {
                egui::Modifiers::COMMAND
            } else {
                egui::Modifiers::NONE
            },
        }
    }

    fn bindings() -> Vec<PenBinding> {
        let mut pen = PenBinding::key("", "UNDO", KeyMode::Toggle);
        pen.signal = "KEY:DESKTOP:B".into();
        let mut button = pen.clone();
        button.signal = "KEY:DESKTOP:F20".into();
        vec![
            PenBinding::key("E", "ERASER", KeyMode::Toggle),
            PenBinding::key("Space", "HAND", KeyMode::Hold),
            PenBinding::key("Ctrl+E", "LASSO", KeyMode::Hold),
            pen,
            button,
        ]
    }

    fn taker(bindings: &[PenBinding]) -> KeyTaker<'_> {
        KeyTaker {
            bindings,
            typing: false,
            learning: false,
            shortcuts: true,
            slides: false,
        }
    }

    /// GitHub #6: a shortcut needs exactly its keys, does not repeat and leaves no letter behind.
    #[test]
    fn a_shortcut_takes_its_key_once_and_lets_go_whatever_the_modifiers_are_then() {
        let all = bindings();
        let taker = taker(&all);
        let mut down = vec![];
        let mut events = vec![
            event(egui::Key::E, true, false, true),
            egui::Event::Text("e".into()),
        ];
        assert_eq!(
            taker.take(&mut events, &mut down),
            [("KEYS:Ctrl+E".to_owned(), true)]
        );
        assert!(events.is_empty());
        let mut events = vec![event(egui::Key::E, true, true, true)];
        assert!(taker.take(&mut events, &mut down).is_empty());
        assert!(events.is_empty(), "the repeated key is not for anyone else");
        // Ctrl was released first.
        let mut events = vec![event(egui::Key::E, false, false, false)];
        assert_eq!(
            taker.take(&mut events, &mut down),
            [("KEYS:Ctrl+E".to_owned(), false)]
        );
        assert!(down.is_empty());
        // Another combination is nobody's shortcut.
        let mut events = vec![event(egui::Key::Space, true, false, true)];
        assert!(taker.take(&mut events, &mut down).is_empty());
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn letters_stay_letters_while_typing_and_slides_keep_the_space_key() {
        let all = bindings();
        let mut down = vec![];
        let typing = KeyTaker {
            typing: true,
            ..taker(&all)
        };
        for key in [egui::Key::E, egui::Key::B, egui::Key::Space] {
            let mut events = vec![
                event(key, true, false, false),
                egui::Event::Text("x".into()),
            ];
            assert!(typing.take(&mut events, &mut down).is_empty(), "{key:?}");
            assert_eq!(events.len(), 2, "{key:?}");
        }
        // The button of a pen that sends a function key works on.
        let mut events = vec![event(egui::Key::F20, true, false, false)];
        assert_eq!(typing.take(&mut events, &mut down).len(), 1);
        down.clear();
        let slides = KeyTaker {
            slides: true,
            ..taker(&all)
        };
        let mut events = vec![
            event(egui::Key::Space, true, false, false),
            event(egui::Key::E, true, false, false),
        ];
        assert_eq!(
            slides.take(&mut events, &mut down),
            [("KEYS:E".to_owned(), true)]
        );
        assert_eq!(events.len(), 1);
    }
}
