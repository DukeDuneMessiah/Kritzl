//! On-screen keyboard of the tablet: how much of the window it covers, and keeping the focused text field above it.
//!
//! The covered strip is handed to egui as a safe-area inset, so `Context::content_rect` ends at the keyboard and every
//! dialog, window, popup and menu stays above it by itself. The canvas keeps the whole window (`viewport_rect`) and
//! only moves the page when the caret would be covered (`Editor::keep_caret_visible`).
use eframe::egui::{self, Rect};

/// Free space between the caret and the keyboard: the rest of the field, and in most dialogs the buttons below it.
const BELOW_CARET: f32 = 72.0;

/// Pass in which the covered height changed last.
#[derive(Clone, Copy)]
struct Changed(u64);

fn changed_key() -> egui::Id {
    egui::Id::unique("kritzl_keyboard_changed")
}

/// Reserves the strip the keyboard covers (`cover` in points; 0 when it is closed).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn apply(ctx: &egui::Context, raw: &mut egui::RawInput, cover: f32) {
    if (covered(ctx) - cover).abs() > 0.5 {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(changed_key(), Changed(pass)));
        ctx.request_repaint();
    }
    // Always set: without a value egui keeps the last one, and the strip would stay after closing.
    raw.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
        bottom: cover,
        ..Default::default()
    }));
}

/// Height at the lower edge of the window that the keyboard covers, in points.
pub(crate) fn covered(ctx: &egui::Context) -> f32 {
    ctx.input(|i| i.viewport_rect().bottom() - i.content_rect().bottom())
        .max(0.0)
}

/// Place of a bar docked at the lower edge: moved up above the keyboard, its top not above `top` (then it gets lower).
pub(crate) fn above(ctx: &egui::Context, bar: Rect, top: f32) -> Rect {
    let limit = ctx.content_rect().bottom() - 8.0;
    if covered(ctx) <= 0.0 || bar.bottom() <= limit {
        return bar;
    }
    let mut moved = bar.translate(egui::vec2(0.0, limit - bar.bottom()));
    moved.min.y = moved.min.y.max(top.min(limit));
    moved
}

/// Scrolls a focused field back into view when the keyboard has just opened and made its scroll area smaller.
pub(crate) fn reveal(field: &egui::Response) {
    if !field.has_focus() {
        return;
    }
    let now = field.ctx.cumulative_pass_nr();
    let changed = field.ctx.data(|d| d.get_temp::<Changed>(changed_key()));
    // Two passes: the first one still lays out with the old height of the scroll area.
    if changed.is_some_and(|c| now <= c.0 + 3) {
        field.scroll_to_me(None);
    }
}

/// Gives a dialog's text field the focus once, when it appears. Asking again in every frame makes egui restart the
/// input each time, and the tablet's keyboard closed and opened without end (it "blinked").
pub(crate) fn focus_on_open(field: &egui::Response) {
    // A dialog's very first pass only measures it, disabled: a focus given there is lost again.
    if !field.enabled() {
        return;
    }
    let key = field.id.with("focus_on_open");
    let now = field.ctx.cumulative_pass_nr();
    let before = field.ctx.data(|d| d.get_temp::<u64>(key));
    if before.is_none_or(|pass| pass + 1 < now) {
        field.request_focus();
    }
    field.ctx.data_mut(|d| d.insert_temp(key, now));
}

/// How far a dialog of this `height` must move up beyond its place at the top, so that its caret (`caret_bottom`,
/// measured from the dialog's top edge) lies above the keyboard. 0 when the whole dialog fits into `room`.
fn lift(height: f32, caret_bottom: f32, room: f32) -> f32 {
    (caret_bottom + BELOW_CARET - room).clamp(0.0, (height - room).max(0.0))
}

fn lift_key(id: egui::Id) -> egui::Id {
    id.with("keyboard_lift")
}

/// The dialog's lift from the last pass, see [`remember_lift`].
pub(crate) fn dialog_lift(ctx: &egui::Context, id: egui::Id) -> f32 {
    if covered(ctx) <= 0.0 {
        return 0.0;
    }
    ctx.data(|d| d.get_temp(lift_key(id))).unwrap_or(0.0)
}

/// After drawing a dialog at `rect`: works out its lift for the next pass. `margin` is its distance from the top.
pub(crate) fn remember_lift(ctx: &egui::Context, id: egui::Id, rect: Rect, margin: f32) {
    if covered(ctx) <= 0.0 {
        return;
    }
    // A field that lies completely under the keyboard is not drawn and reports no caret: then its own place counts.
    let caret = ctx.output(|o| o.ime.map(|ime| ime.cursor_rect));
    let field = || {
        ctx.memory(|m| m.focused())
            .and_then(|id| ctx.read_response(id))
    };
    let Some(caret) = caret.or_else(|| field().map(|r| r.rect)) else {
        return;
    };
    let room = ctx.content_rect().height() - 2.0 * margin;
    let next = lift(rect.height(), caret.bottom() - rect.top(), room);
    if (next - dialog_lift(ctx, id)).abs() > 0.5 {
        ctx.data_mut(|d| d.insert_temp(lift_key(id), next));
        ctx.request_repaint();
    }
}

/// Reads the keyboard's height from Android. Runs only while a text field has the focus or the keyboard is still
/// open; drawing never comes here.
#[cfg(target_os = "android")]
pub(crate) mod android {
    use super::*;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// After the focus changed the keyboard slides in or out: look often. Afterwards only the user can close it.
    const MOVING: Duration = Duration::from_millis(1500);
    const LOOK_MOVING: Duration = Duration::from_millis(60);
    const LOOK_RESTING: Duration = Duration::from_millis(500);

    struct State {
        wanted: bool,
        since: Instant,
        looked: Option<Instant>,
        pixels: i32,
    }
    impl State {
        fn every(&self, now: Instant) -> Duration {
            if now - self.since < MOVING {
                LOOK_MOVING
            } else {
                LOOK_RESTING
            }
        }
    }
    static STATE: Mutex<Option<State>> = Mutex::new(None);

    pub(crate) fn feed(ctx: &egui::Context, raw: &mut egui::RawInput) {
        let Ok(mut guard) = STATE.lock() else {
            return;
        };
        let now = Instant::now();
        let state = guard.get_or_insert(State {
            wanted: false,
            since: now,
            looked: None,
            pixels: 0,
        });
        let wanted = ctx.egui_wants_keyboard_input();
        if wanted != state.wanted {
            state.wanted = wanted;
            state.since = now;
        }
        if wanted || state.pixels > 0 {
            if state.looked.is_none_or(|at| now - at >= state.every(now)) {
                state.looked = Some(now);
                state.pixels = crate::dialoge::keyboard_height().unwrap_or(0).max(0);
            }
        }
        apply(ctx, raw, state.pixels as f32 / ctx.pixels_per_point());
    }

    /// Asks for the frame that looks at the keyboard next. Call it while drawing: egui forgets a request made in the
    /// input hook when the pass begins, and a closed keyboard went unnoticed until the next touch.
    pub(crate) fn look_again(ctx: &egui::Context) {
        if let Ok(guard) = STATE.lock()
            && let Some(state) = guard.as_ref()
            && (state.wanted || state.pixels > 0 || ctx.egui_wants_keyboard_input())
        {
            ctx.request_repaint_after(state.every(Instant::now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Pos2, vec2};

    fn frame(ctx: &egui::Context, cover: f32, ui: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
            focused: true,
            ..Default::default()
        };
        apply(ctx, &mut raw, cover);
        let mut out = ctx.run_ui(raw, ui);
        out.textures_delta.clear();
        out
    }

    #[test]
    fn lift_only_moves_a_dialog_that_does_not_fit() {
        assert_eq!(lift(200.0, 150.0, 360.0), 0.0);
        // The field at the top of a tall dialog stays where it is.
        assert_eq!(lift(600.0, 80.0, 360.0), 0.0);
        // At its lower end: up, but never further than the dialog's end.
        assert_eq!(lift(600.0, 400.0, 360.0), 112.0);
        assert_eq!(lift(600.0, 590.0, 360.0), 240.0);
    }

    #[test]
    fn focus_is_requested_once_so_the_keyboard_does_not_blink() {
        let ctx = egui::Context::default();
        let mut text = String::new();
        let mut interrupts = 0;
        for _ in 0..12 {
            let out = frame(&ctx, 0.0, |ui| {
                let field = ui.text_edit_singleline(&mut text);
                focus_on_open(&field);
            });
            let ime = out.platform_output.ime;
            interrupts += usize::from(ime.is_some_and(|i| i.should_interrupt_composition));
        }
        assert!(ctx.egui_wants_keyboard_input());
        assert!(interrupts <= 1, "{interrupts} restarts of the input");
    }

    #[test]
    fn a_dialog_opened_for_the_first_time_gets_the_focus() {
        let ctx = egui::Context::default();
        let mut text = String::new();
        for open in [false, true, true, true] {
            frame(&ctx, 0.0, |ui| {
                if open {
                    egui::Modal::new(egui::Id::unique("test_dialog")).show(ui.ctx(), |ui| {
                        focus_on_open(&ui.text_edit_singleline(&mut text));
                    });
                }
            });
        }
        assert!(ctx.egui_wants_keyboard_input());
    }

    #[test]
    fn docked_bar_moves_above_the_keyboard() {
        let ctx = egui::Context::default();
        let bar = Rect::from_min_max(Pos2::new(10.0, 456.0), Pos2::new(890.0, 692.0));
        let _ = frame(&ctx, 0.0, |_| {});
        assert_eq!(above(&ctx, bar, 60.0), bar);
        let _ = frame(&ctx, 340.0, |_| {});
        let moved = above(&ctx, bar, 60.0);
        assert_eq!((moved.top(), moved.bottom()), (116.0, 352.0));
        assert_eq!(above(&ctx, bar, 200.0).top(), 200.0);
    }

    /// A short dialog and one whose field lies at the end of a long list: both fields end above the keyboard.
    #[test]
    fn dialog_fields_stay_above_the_keyboard() {
        for list in [0.0, 420.0] {
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            let th = crate::theme::Theme::from_ctx(&ctx);
            let id = egui::Id::unique("keyboard_test_dialog");
            let mut text = String::new();
            let mut field = Rect::NOTHING;
            for pass in 0..16 {
                let cover = if pass < 5 { 0.0 } else { 340.0 };
                let _ = frame(&ctx, cover, |ui| {
                    crate::material::card(ui.ctx(), &th, id, 340.0, |ui| {
                        ui.add_space(list);
                        let r = crate::widgets::text_field(ui, &th, &mut text, "Name", 300.0);
                        focus_on_open(&r);
                        field = r.rect;
                        ui.add_space(50.0);
                    });
                });
            }
            assert!(field.top() >= 0.0 && field.bottom() <= 360.0, "{field:?}");
            // Closed again: no strip stays reserved.
            let _ = frame(&ctx, 0.0, |_| {});
            assert_eq!(covered(&ctx), 0.0);
        }
    }
}
