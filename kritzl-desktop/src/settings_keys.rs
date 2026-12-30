//! Card "Tastenkürzel" of the settings (GitHub #6): one row per shortcut with its keys, its action and how it acts. The
//! rules (names, fixed keys, one key one action) are in `kritzl_core::key_shortcuts`.
use super::{Card, segmented};
use crate::icons::Icons;
use crate::theme::{AppMenu, Theme};
use eframe::egui::{self, vec2};
use kritzl_core::key_shortcuts::{self as rules, KeyMode};
use kritzl_core::pen_shortcuts::{ACTIONS, action_help, action_name, holdable};
use kritzl_core::settings::{PenBinding, Settings};

/// Waiting for the keys of a row; kept in egui's memory because the key arrives before the next frame.
#[derive(Clone, Default)]
struct Capture {
    /// Row whose key is being pressed; `NEW` for the row being added.
    row: Option<usize>,
    /// Frame in which the card was last drawn: once it is gone nothing waits any more.
    frame: u64,
    keys: Option<String>,
    note: Option<String>,
}

const NEW: usize = usize::MAX;

fn capture_id() -> egui::Id {
    egui::Id::unique("shortcut_capture")
}

/// The card waits for keys: they go there and nowhere else.
pub(crate) fn capturing(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Capture>(capture_id()))
        .is_some_and(|c| c.row.is_some() && c.frame + 3 >= ctx.cumulative_frame_nr())
}

/// The keys pressed for the waiting row; `None` cancels.
pub(crate) fn captured(ctx: &egui::Context, keys: Option<String>) {
    ctx.data_mut(|d| {
        let capture = d.get_temp_mut_or_default::<Capture>(capture_id());
        if keys.is_none() {
            capture.row = None;
        }
        capture.keys = keys;
    });
}

/// Keys as people read them: "Strg+Umschalt+E", "Leertaste".
fn keys_label(keys: &str) -> String {
    // "Ctrl++" does not occur: the plus key is called "Plus".
    keys.split('+')
        .map(|part| match part {
            "Ctrl" if cfg!(target_os = "macos") => "⌘".into(),
            "Ctrl" => crate::i18n::t("Strg").to_string(),
            "Shift" => crate::i18n::t("Umschalt").to_string(),
            "Space" => crate::i18n::t("Leertaste").to_string(),
            "PageUp" => crate::i18n::t("Bild auf").to_string(),
            "PageDown" => crate::i18n::t("Bild ab").to_string(),
            "ArrowLeft" => "←".into(),
            "ArrowRight" => "→".into(),
            "ArrowUp" => "↑".into(),
            "ArrowDown" => "↓".into(),
            other => egui::Key::ALL
                .iter()
                .find(|key| format!("{key:?}") == other)
                .map_or(other, |key| key.symbol_or_name())
                .to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub(super) fn card(c: &mut Card<'_>, s: &mut Settings, th: &Theme, icons: &mut Icons) {
    c.stacked(
        "Werkzeuge mit der Tastatur",
        Some("Umschalten: Die Taste holt das Werkzeug, noch einmal drücken bringt das vorherige zurück. Halten: nur solange die Taste gedrückt ist. Wechseln: bleibt beim Werkzeug. Beim Schreiben von Text gelten die Kürzel nicht."),
        |ui| rows(ui, s, th, icons),
    );
}

fn rows(ui: &mut egui::Ui, s: &mut Settings, th: &Theme, icons: &mut Icons) {
    let ctx = ui.ctx().clone();
    let mut capture = ctx
        .data(|d| d.get_temp::<Capture>(capture_id()))
        .unwrap_or_default();
    if capture.row.is_some() && !capturing(&ctx) {
        capture = Capture::default();
    }
    let before = s.effective_bindings();
    let mut all = before.clone();
    if let (Some(row), Some(keys)) = (capture.row, capture.keys.take()) {
        capture.row = None;
        capture.note = take_keys(&mut all, row, &keys);
    }
    let mut remove = None;
    for (index, binding) in all.iter_mut().enumerate().filter(|(_, b)| b.is_key()) {
        ui.push_id(("shortcut", index), |ui| {
            row(ui, th, icons, binding, index, &mut capture, &mut remove);
        });
    }
    if let Some(index) = remove {
        all.remove(index);
        capture.row = None;
    }
    if capture.row == Some(NEW) {
        ui.horizontal(|ui| {
            crate::widgets::chip(ui, th, true, "Taste drücken …");
            crate::widgets::group_label(ui, th, "Esc bricht ab");
        });
    }
    if let Some(note) = &capture.note {
        ui.label(
            egui::RichText::new(crate::i18n::tx(note))
                .color(th.muted)
                .size(12.5),
        );
    }
    ui.add_space(6.);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8., 8.);
        use crate::widgets::{Kind, button};
        if button(
            ui,
            th,
            icons,
            Kind::Secondary,
            None,
            "Kürzel hinzufügen",
            true,
        )
        .clicked()
        {
            capture.row = Some(NEW);
            capture.note = None;
        }
        // The set for a start: only what is still missing, never over an own shortcut.
        let missing: Vec<PenBinding> = rules::suggested()
            .into_iter()
            .filter(|n| {
                !all.iter()
                    .any(|b| b.signal == n.signal || (b.is_key() && b.action == n.action))
            })
            .collect();
        if !missing.is_empty()
            && button(
                ui,
                th,
                icons,
                Kind::Secondary,
                None,
                "Vorschläge einfügen",
                true,
            )
            .on_hover_text(crate::i18n::t(
                "Leertaste verschiebt, Z zoomt, P Stift, H Textmarker, E Radierer, L Lasso, S Formen, T Text. Eigene Kürzel bleiben.",
            ))
            .clicked()
        {
            all.extend(missing);
        }
    });
    if all != before {
        s.pen_bindings = Some(all);
    }
    capture.frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(capture_id(), capture));
}

/// Puts the pressed keys into their row; returns a note when they are not free.
fn take_keys(all: &mut Vec<PenBinding>, row: usize, keys: &str) -> Option<String> {
    if rules::reserved(keys) {
        return Some(crate::i18n::trs(format!(
            "{} hat schon eine feste Aufgabe.",
            keys_label(keys)
        )));
    }
    let row = if row == NEW {
        all.push(PenBinding::key("", "ERASER", KeyMode::Toggle));
        all.len() - 1
    } else {
        row
    };
    let signal = format!("{}{keys}", rules::PREFIX);
    let taken = all
        .iter()
        .enumerate()
        .find(|(i, b)| *i != row && b.signal == signal)
        .map(|(_, b)| action_name(&b.action).to_owned());
    rules::assign(all, row, keys);
    taken.map(|name| {
        crate::i18n::trs(format!(
            "{} gehörte bisher zu {}.",
            keys_label(keys),
            crate::i18n::tx(&name)
        ))
    })
}

fn row(
    ui: &mut egui::Ui,
    th: &Theme,
    icons: &mut Icons,
    b: &mut PenBinding,
    index: usize,
    capture: &mut Capture,
    remove: &mut Option<usize>,
) {
    ui.add_space(4.);
    // Columns where they fit, otherwise the ways to act go below the key and its action.
    let wide = ui.available_width() >= 560.;
    let line = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
        crate::widgets::row(ui, |ui| add(ui));
    };
    let cell = |ui: &mut egui::Ui, width: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
        ui.allocate_ui_with_layout(
            vec2(width, crate::widgets::row_height()),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(width);
                add(ui);
            },
        );
    };
    let (key_w, action_w) = if wide { (130., 170.) } else { (120., 170.) };
    line(ui, &mut |ui| {
        cell(ui, key_w, &mut |ui| key_chip(ui, th, b, index, capture));
        cell(ui, action_w, &mut |ui| action_choice(ui, th, icons, b));
        if wide {
            mode_choice(ui, th, b);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::widgets::icon_button(ui, th, icons, "r_del", false, "Kürzel entfernen")
                .clicked()
            {
                *remove = Some(index);
            }
        });
    });
    if !wide && modes(&b.action).len() > 1 {
        line(ui, &mut |ui| mode_choice(ui, th, b));
    }
}

fn key_chip(ui: &mut egui::Ui, th: &Theme, b: &PenBinding, index: usize, capture: &mut Capture) {
    let waiting = capture.row == Some(index);
    let label = if waiting {
        crate::i18n::t("Taste drücken …").to_string()
    } else {
        keys_label(b.keys().unwrap_or_default())
    };
    if crate::widgets::chip(ui, th, waiting, &label)
        .on_hover_text(crate::i18n::t("Andere Taste wählen"))
        .clicked()
    {
        capture.row = (!waiting).then_some(index);
        capture.note = None;
    }
}

fn action_choice(ui: &mut egui::Ui, th: &Theme, icons: &mut Icons, b: &mut PenBinding) {
    let pick = crate::widgets::dropdown(ui, th, icons, action_name(&b.action), false, 165.);
    let help = action_help(&b.action);
    let pick = if help.is_empty() {
        pick
    } else {
        pick.on_hover_text(crate::i18n::t(help))
    };
    egui::Popup::menu(&pick).app_menu().show(|ui| {
        crate::new_menu::scrolling(ui, 240., |ui| {
            for (action, name) in ACTIONS {
                // Only works in the library, where no shortcuts are read.
                if *action == "QUICK_NOTE" {
                    continue;
                }
                let on = b.action == *action;
                if crate::widgets::choice_row(ui, th, icons, name, on).clicked() {
                    b.action = (*action).into();
                    fit_mode(b);
                    ui.close();
                }
            }
        });
    });
}

fn mode_choice(ui: &mut egui::Ui, th: &Theme, b: &mut PenBinding) {
    let modes = modes(&b.action);
    if modes.len() > 1 {
        let mut mode = b.mode();
        segmented(ui, th, &mut mode, modes);
        if mode != b.mode() {
            b.set_mode(mode);
        }
    }
}

/// The ways an action can act. The pen has nothing to go back to, and text is typed after the press.
fn modes(action: &str) -> &'static [(KeyMode, &'static str)] {
    const ALL: [(KeyMode, &str); 3] = [
        (KeyMode::Hold, "Halten"),
        (KeyMode::Switch, "Wechseln"),
        (KeyMode::Toggle, "Umschalten"),
    ];
    match action {
        "PEN" => &ALL[..2],
        "TEXT" => &ALL[1..],
        "CLIP" => &[(KeyMode::Hold, "Halten"), (KeyMode::Toggle, "Umschalten")],
        _ if holdable(action) => &ALL,
        _ => &[],
    }
}

/// After another action was chosen: a way it does not know becomes one it knows.
fn fit_mode(b: &mut PenBinding) {
    let modes = modes(&b.action);
    if !modes.iter().any(|(mode, _)| *mode == b.mode()) {
        b.set_mode(modes.last().map_or(KeyMode::Toggle, |(mode, _)| *mode));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressed_keys_go_to_their_row_and_fixed_ones_are_refused() {
        let mut all = vec![
            PenBinding::key("E", "ERASER", KeyMode::Toggle),
            PenBinding::key("L", "LASSO", KeyMode::Hold),
        ];
        assert!(take_keys(&mut all, 0, "Ctrl+Z").is_some());
        assert_eq!(all[0].keys(), Some("E"));
        assert!(take_keys(&mut all, 0, "R").is_none());
        assert_eq!(all[0].keys(), Some("R"));
        let note = take_keys(&mut all, NEW, "L").expect("the lasso had this key");
        assert!(note.contains("Lasso"), "{note}");
        assert_eq!(all.len(), 2);
        assert_eq!(
            (all[1].keys(), all[1].action.as_str()),
            (Some("L"), "ERASER")
        );
    }

    #[test]
    fn another_action_keeps_only_a_mode_it_knows() {
        let mut b = PenBinding::key("A", "TEXT", KeyMode::Toggle);
        b.action = "PEN".into();
        fit_mode(&mut b);
        assert_eq!(b.mode(), KeyMode::Switch);
        b.set_mode(KeyMode::Hold);
        b.action = "UNDO".into();
        fit_mode(&mut b);
        assert_eq!(b.mode(), KeyMode::Toggle, "a command acts once");
    }
}
