//! Zoom and page controls float over the canvas or sit in the PDF sidebar footer. The percentage opens the zoom
//! presets and a field to type a value. 100 % is one page point per screen point.

use super::*;

/// Preset zoom levels in percent.
const PRESETS: [u32; 7] = [50, 75, 100, 125, 150, 200, 300];
/// Zoom range (as for the wheel and pinch).
const MIN: f32 = 0.1;
const MAX: f32 = 8.0;

/// Width and height of the zoom pill (screen points).
const PILL_W: f32 = 196.0;
const PILL_H: f32 = 46.0;
const PDF_PILL_H: f32 = 48.0;
const PDF_FOOTER_H: f32 = 2.0 * PDF_PILL_H + 8.0;

#[cfg(test)]
thread_local! {
    /// Recordings for the README leave out the zoom and page pills.
    pub(crate) static HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Editor {
    pub(super) fn wants_pdf_sidebar(&self) -> bool {
        self.show_pages
            && !self.navigation_pages
            && !self.full_view
            && self.presentation.is_none()
            && self.changes.is_none()
    }

    pub(super) fn pdf_sidebar_gap() -> f32 {
        if cfg!(target_os = "android") {
            48.0
        } else {
            12.0
        }
    }

    pub(super) fn pdf_sidebar_fits(size: Vec2) -> bool {
        size.x >= Self::pdf_sidebar_min_width() + Self::pdf_sidebar_gap() + 192.0 && size.y >= 250.0
    }

    fn pdf_sidebar_min_width() -> f32 {
        Self::pdf_controls_min_width() + 12.0
    }

    fn pdf_controls_min_width() -> f32 {
        if cfg!(target_os = "android") {
            192.0
        } else {
            144.0
        }
    }

    pub(super) fn layout_pdf_sidebar(&mut self, ui: &Ui, canvas: Rect, th: &Theme) -> Option<Rect> {
        self.pdf_sidebar_rect = None;
        let top = canvas.top() + self.inset_top.max(self.overlay_top) + 8.0;
        let available = vec2(canvas.width() - 12.0, canvas.bottom() - top);
        if !self.has_pdf_background()
            || !self.wants_pdf_sidebar()
            || !Self::pdf_sidebar_fits(available)
        {
            return None;
        }
        let min = Self::pdf_sidebar_min_width();
        let max = (available.x - Self::pdf_sidebar_gap() - 192.0).min(420.0);
        let width = self.pdf_sidebar_width.clamp(min, max);
        let mut sidebar = Rect::from_min_size(
            pos2(canvas.left() + 8.0, top),
            vec2(width, available.y - 8.0),
        );
        let gap = Self::pdf_sidebar_gap();
        let handle = Rect::from_min_size(sidebar.right_top(), vec2(gap, sidebar.height()));
        let grip = ui.interact(
            handle,
            ui.scope_id()
                .with(("pdf_sidebar_resize", &self.file.meta.id)),
            Sense::drag(),
        );
        let active = grip.hovered() || grip.dragged();
        if active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if grip.dragged() && grip.drag_delta().x != 0.0 {
            self.pdf_sidebar_width = (width + grip.drag_delta().x).clamp(min, max);
            sidebar.max.x = sidebar.left() + self.pdf_sidebar_width;
        }
        let mark = Rect::from_center_size(
            sidebar.right_center() + vec2(gap / 2.0, 0.0),
            vec2(3.0, 44.0),
        );
        ui.painter()
            .rect_filled(mark, 2.0, if active { th.acc } else { th.line2 });
        self.pdf_sidebar_rect = Some(sidebar);
        Some(sidebar)
    }

    pub(super) fn pdf_controls_docked(&self) -> bool {
        self.pdf_sidebar_rect.is_some() || self.pdf_navigation_docked
    }

    pub(crate) fn pdf_footer_fits(&self, area: Rect) -> bool {
        self.has_pdf_background()
            && area.width() >= Self::pdf_controls_min_width()
            && area.height() >= PDF_FOOTER_H + 72.0
    }

    pub(crate) fn navigation_page_list_min_width(&self) -> f32 {
        if self.has_pdf_background() {
            Self::pdf_sidebar_min_width()
        } else {
            130.0
        }
    }

    pub(crate) fn pdf_sidebar_controls(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        th: &Theme,
        icons: &mut Icons,
    ) -> f32 {
        let nav_width = if cfg!(target_os = "android") {
            144.0
        } else {
            120.0
        };
        let nav = Rect::from_center_size(
            pos2(area.center().x, area.bottom() - PDF_PILL_H / 2.0),
            vec2(nav_width, PDF_PILL_H),
        );
        let zoom = Rect::from_center_size(
            pos2(nav.center().x, nav.top() - 8.0 - PDF_PILL_H / 2.0),
            vec2(area.width().min(PILL_W), PDF_PILL_H),
        );
        self.zoom_controls(ui, zoom, th, icons);
        self.nav(ui, nav, th, icons);
        zoom.top() - 6.0
    }

    /// The page pill at the bottom right (page arrows and "1 / 3").
    pub(super) fn nav_rect(canvas: Rect) -> Rect {
        Rect::from_min_size(
            canvas.right_bottom() - vec2(16.0 + 120.0, 16.0 + 46.0),
            vec2(120.0, 46.0),
        )
    }

    pub(super) fn floating_nav_rect(&self, canvas: Rect) -> Rect {
        let mut nav = Self::nav_rect(canvas);
        if self.has_pdf_background() {
            nav.min.x = nav.min.x.max(canvas.left() + self.inset_left + 8.0);
        }
        nav
    }

    /// Zoom sits next to the page counter, or above it when the workspace is narrow.
    pub(super) fn zoom_rect(&self, canvas: Rect) -> Option<Rect> {
        if self.pdf_controls_docked() {
            return None;
        }
        let nav = self.floating_nav_rect(canvas);
        let free = canvas.left() + self.inset_left + 8.0;
        let (width, height) = if self.has_pdf_background() {
            let available = nav.right() - free;
            if available <= 0.0 {
                return None;
            }
            let width = if available < Self::pdf_controls_min_width() {
                available.min(76.0)
            } else {
                available.min(PILL_W)
            };
            (width, PDF_PILL_H)
        } else {
            (PILL_W, PILL_H)
        };
        [
            pos2(nav.left() - 10.0 - width, nav.bottom() - height),
            pos2(nav.right() - width, nav.top() - 10.0 - height),
        ]
        .into_iter()
        .find(|at| at.x >= free)
        .map(|at| Rect::from_min_size(at, vec2(width, height)))
    }

    /// Both pills together.
    pub(super) fn pills_rect(&self, canvas: Rect) -> Rect {
        if self.pdf_controls_docked() {
            return Rect::NOTHING;
        }
        let nav = self.floating_nav_rect(canvas);
        self.zoom_rect(canvas).map_or(nav, |zoom| zoom.union(nav))
    }

    /// Both pills: the pen and the mouse start nothing there.
    pub(super) fn nav_blocks(&self, canvas: Rect, pos: Pos2) -> bool {
        self.has_page_navigation()
            && !self.pdf_controls_docked()
            && (self.floating_nav_rect(canvas).contains(pos)
                || self.zoom_rect(canvas).is_some_and(|r| r.contains(pos)))
    }

    /// Zoom around the middle of the canvas to `zoom` (clamped).
    pub(super) fn zoom_to(&mut self, zoom: f32) {
        let Some(rect) = self.canvas_rect else {
            return;
        };
        let nz = zoom.clamp(MIN, MAX);
        let a = rect.center() - rect.min;
        self.offset = a - (a - self.offset) * (nz / self.zoom);
        self.zoom = nz;
        self.fling = None;
        self.stop_wheel_motion();
    }

    /// Next preset step up or down from the current zoom.
    fn zoom_step(&self, up: bool) -> f32 {
        let now = self.zoom * 100.0;
        let next = if up {
            PRESETS.iter().map(|&p| p as f32).find(|&p| p > now + 0.5)
        } else {
            PRESETS
                .iter()
                .rev()
                .map(|&p| p as f32)
                .find(|&p| p < now - 0.5)
        };
        next.map_or(if up { MAX } else { MIN }, |p| p / 100.0)
    }

    /// Draw the zoom pill and act on it.
    pub(super) fn zoom_pill(&mut self, ui: &mut Ui, canvas: Rect, th: &Theme, icons: &mut Icons) {
        let Some(r) = self.zoom_rect(canvas) else {
            return;
        };
        self.zoom_controls(ui, r, th, icons);
    }

    pub(super) fn zoom_controls(&mut self, ui: &mut Ui, r: Rect, th: &Theme, icons: &mut Icons) {
        let p = ui.painter().clone();
        let (bg, fg) = if th.dark {
            (Color32::from_rgb(0x3A, 0x3C, 0x42), Color32::WHITE)
        } else {
            (th.surface, th.ink)
        };
        Self::soft_shadow(&p, r, 23, th);
        p.rect_filled(r, CornerRadius::same(23), bg);
        let y = r.center().y;
        let pdf = self.has_pdf_background();
        let compact = pdf && r.width() < Self::pdf_controls_min_width();
        let cell = r.width() / 4.0;
        let center = |slot: f32, legacy: f32| {
            pos2(r.left() + if pdf { (slot + 0.5) * cell } else { legacy }, y)
        };
        let hit = if pdf {
            vec2(cell, r.height())
        } else {
            vec2(36.0, 36.0)
        };
        let label = if compact {
            r
        } else {
            Rect::from_center_size(center(1.0, 72.0), if pdf { hit } else { vec2(58.0, 34.0) })
        };
        let percent = ui
            .interact(label, ui.scope_id().with("zoom_level"), Sense::click())
            .on_hover_text(crate::i18n::t("Zoomstufe wählen"));
        if percent.hovered() {
            p.rect_filled(label, CornerRadius::same(16), th.hover());
        }
        p.text(
            label.center(),
            Align2::CENTER_CENTER,
            format!("{} %", (self.zoom * 100.0).round() as i64),
            font(15.0, W::Semi),
            fg,
        );
        let mut fit = None;
        if !compact {
            let mut button = |at: Pos2, id: &str, tip: &'static str, icon: &'static str| {
                let response = ui
                    .interact(
                        Rect::from_center_size(at, hit),
                        ui.scope_id().with(id),
                        Sense::click(),
                    )
                    .on_hover_text(crate::i18n::t(tip));
                if response.hovered() {
                    let glow = Rect::from_center_size(at, Vec2::splat(32.0));
                    p.rect_filled(glow, CornerRadius::same(16), th.hover());
                }
                icons.paint(&p, at, 20.0, icon, fg);
                response
            };
            let at = center(3.0, r.width() - 26.0);
            let divider = at.x - if pdf { cell / 2.0 } else { 22.0 };
            p.vline(divider, (y - 12.0)..=(y + 12.0), Stroke::new(1.0, th.line2));
            let out = button(center(0.0, 24.0), "zoom_out", "Verkleinern", "mi_ZoomOut");
            let into = button(center(2.0, 120.0), "zoom_in", "Vergrössern", "mi_ZoomIn");
            let fitted = button(
                at,
                "zoom_fit",
                if self.is_endless_page() {
                    "Zum Ursprung des Endlosblatts"
                } else {
                    "Seite einpassen"
                },
                "r_fit",
            );
            if out.clicked() || into.clicked() {
                self.zoom_to(self.zoom_step(into.clicked()));
            }
            if pdf {
                egui::Popup::menu(&fitted)
                    .app_menu()
                    .frame(pointer::menu_frame(ui, th))
                    .align(egui::RectAlign::TOP_END)
                    .show(|ui| fit = self.pdf_fit_menu(ui, th, icons));
            } else if fitted.clicked() {
                self.fit_pending = true;
            }
        }
        let mut chosen = None;
        egui::Popup::menu(&percent)
            .app_menu()
            .frame(pointer::menu_frame(ui, th))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(150.0);
                if compact {
                    for (up, icon, label) in [
                        (false, "mi_ZoomOut", "Verkleinern"),
                        (true, "mi_ZoomIn", "Vergrössern"),
                    ] {
                        if pointer::menu_row(ui, icons, th, icon, label, "", true).clicked() {
                            chosen = Some(self.zoom_step(up));
                            ui.close();
                        }
                    }
                }
                for level in PRESETS.iter().rev() {
                    let on = ((self.zoom * 100.0).round() as u32) == *level;
                    if pointer::menu_choice(ui, icons, th, &format!("{level} %"), on).clicked() {
                        chosen = Some(*level as f32 / 100.0);
                        ui.close();
                    }
                }
                ui.separator();
                if pdf {
                    fit = self.pdf_fit_menu(ui, th, icons);
                } else if pointer::menu_row(ui, icons, th, "r_fit", "Seite einpassen", "", true)
                    .clicked()
                {
                    fit = Some(false);
                    ui.close();
                }
                ui.separator();
                // Own value: type it and press Enter.
                ui.horizontal(|ui| {
                    let id = ui.scope_id().with("zoom_typed");
                    let mut text = ui.data_mut(|d| {
                        d.get_temp::<String>(id)
                            .unwrap_or_else(|| format!("{}", (self.zoom * 100.0).round() as i64))
                    });
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut text)
                            .desired_width(56.0)
                            .char_limit(4),
                    );
                    text.retain(|c| c.is_ascii_digit());
                    ui.label("%");
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if enter {
                        if let Ok(v) = text.parse::<f32>() {
                            chosen = Some(v / 100.0);
                        }
                        ui.data_mut(|d| d.remove::<String>(id));
                        ui.close();
                    } else {
                        ui.data_mut(|d| d.insert_temp(id, text));
                    }
                });
            });
        if let Some(z) = chosen {
            self.zoom_to(z);
        }
        if let Some(height) = fit {
            self.pdf_fit_height = height;
            self.fit_pending = true;
        }
    }

    fn pdf_fit_menu(&self, ui: &mut Ui, th: &Theme, icons: &mut Icons) -> Option<bool> {
        for (height, label) in [(false, "An Breite anpassen"), (true, "An Höhe anpassen")] {
            if pointer::menu_choice(ui, icons, th, label, self.pdf_fit_height == height).clicked() {
                ui.close();
                return Some(height);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_util::{editor_pages, frame_with};
    use super::*;

    #[test]
    fn the_zoom_steps_through_the_presets_around_the_middle_and_fits_again() {
        let mut ed = editor_pages(2, Tool::Pen("BALLPOINT"));
        let ctx = egui::Context::default();
        frame_with(&mut ed, &ctx, vec![], vec![]);
        let rect = ed.canvas_rect.unwrap();
        let fit = ed.zoom;
        let middle = ed.view(rect).to_page(rect.center());
        ed.zoom = 1.1;
        assert_eq!(ed.zoom_step(true), 1.25);
        assert_eq!(ed.zoom_step(false), 1.0);
        ed.zoom = 1.0;
        assert_eq!(ed.zoom_step(true), 1.25, "from a preset to the next one");
        ed.zoom = fit;
        ed.zoom_to(2.0);
        assert_eq!(ed.zoom, 2.0);
        let after = ed.view(rect).to_page(rect.center());
        assert!(
            (after.0 - middle.0).abs() < 0.5 && (after.1 - middle.1).abs() < 0.5,
            "around the middle"
        );
        ed.zoom_to(50.0);
        assert_eq!(ed.zoom, MAX);
        ed.fit_pending = true;
        frame_with(&mut ed, &ctx, vec![], vec![]);
        assert!((ed.zoom - fit).abs() < 1e-4);
    }

    #[test]
    fn the_pen_starts_nothing_on_the_zoom_pill() {
        use super::super::test_util::pen;
        use crate::pen::Phase;
        let mut ed = editor_pages(2, Tool::Pen("BALLPOINT"));
        let ctx = egui::Context::default();
        frame_with(&mut ed, &ctx, vec![], vec![]);
        let rect = ed.canvas_rect.unwrap();
        let at = ed.zoom_rect(rect).unwrap().center();
        frame_with(
            &mut ed,
            &ctx,
            vec![],
            vec![
                pen(Phase::Down, at),
                pen(Phase::Move, at + vec2(30.0, 0.0)),
                pen(Phase::Up, at + vec2(40.0, 0.0)),
            ],
        );
        assert!(ed.elements().is_empty());
    }

    #[test]
    fn pdf_fit_width_and_height_use_different_viewport_dimensions() {
        let mut ed = editor_pages(1, Tool::Pen("BALLPOINT"));
        ed.file.meta.pages[0]
            .extra
            .insert("src".into(), "sample.pdf".into());
        let ctx = egui::Context::default();
        frame_with(&mut ed, &ctx, vec![], vec![]);
        let rect = ed.canvas_rect.unwrap();
        let width = ed.zoom * ed.page_ref().w as f32;
        assert!((width - (rect.width() - ed.inset_left - ed.inset_right - 32.0)).abs() < 0.01);

        ed.pdf_fit_height = true;
        ed.fit_pending = true;
        frame_with(&mut ed, &ctx, vec![], vec![]);
        let height = ed.zoom * ed.page_ref().h as f32;
        let top = ed.page_fit_top_margin();
        assert!((height - (rect.height() - ed.inset_bottom - top - 16.0)).abs() < 0.01);
        assert!(ed.zoom * (ed.page_ref().w as f32) < width);
    }

    #[test]
    fn pdf_controls_use_the_interface_pen_cursor_instead_of_the_sheet_cursor() {
        let mut ed = editor_pages(2, Tool::Eraser);
        ed.file.meta.pages[0]
            .extra
            .insert("src".into(), "sample.pdf".into());
        ed.hover_dot = false;
        let ctx = egui::Context::default();
        frame_with(&mut ed, &ctx, vec![], vec![]);
        let canvas = ed.canvas_rect.unwrap();
        let color = Color32::from_rgb(1, 2, 3);
        for at in [
            Editor::nav_rect(canvas).center(),
            ed.zoom_rect(canvas).unwrap().center(),
        ] {
            assert_eq!(ed.pen_cursor_color(&ctx, at, true, color), Some(color));
        }
        assert_eq!(
            ed.pen_cursor_color(&ctx, canvas.center(), true, color),
            None
        );
    }

    #[test]
    fn pdf_sidebar_resizes_the_canvas_and_keeps_navigation_when_collapsed() {
        let file = kritzl_core::KritzlFile::read(include_bytes!(
            "../../claude/beispiele/pdf-links/Beispiel PDF-Links.kritzel"
        ))
        .unwrap();
        for (ribbon, simplified) in [(false, false), (true, false), (true, true)] {
            let mut ed = Editor::new(file.clone(), None);
            ed.one_note_layout = ribbon;
            ed.simplified_ui = simplified;
            let ctx = egui::Context::default();
            let frame = |ed: &mut Editor, events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ed.editor_ui(
                            ui,
                            &Theme::LIGHT,
                            &mut Icons::default(),
                            &PenFrame {
                                samples: Vec::new(),
                                near: false,
                            },
                            false,
                        );
                    },
                );
                output.textures_delta.clear();
            };
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(&mut ed, vec![]);
            let sidebar = ed.pdf_sidebar_rect.unwrap();
            let canvas = ed.canvas_rect.unwrap();
            assert!(sidebar.right() < canvas.left());
            assert!(ed.zoom_rect(canvas).is_none(), "zoom is in the sidebar");
            let zoom = ed.zoom;
            let grip = sidebar.right_center() + vec2(Editor::pdf_sidebar_gap() / 2.0, 0.0);
            let wider = grip + vec2(72.0, 0.0);
            frame(&mut ed, vec![egui::Event::PointerMoved(grip)]);
            frame(&mut ed, vec![button(grip, true)]);
            frame(&mut ed, vec![egui::Event::PointerMoved(wider)]);
            frame(&mut ed, vec![button(wider, false)]);
            let sidebar = ed.pdf_sidebar_rect.unwrap();
            assert!(ed.canvas_rect.unwrap().left() > canvas.left() + 30.0);
            assert!(
                ed.zoom < zoom,
                "a width-fitted page follows the new canvas width"
            );

            let collapse = if cfg!(target_os = "android") {
                sidebar.center_top() + vec2(50.0, 25.0)
            } else {
                sidebar.center_top() + vec2(-50.0, 59.0)
            };
            frame(&mut ed, vec![egui::Event::PointerMoved(collapse)]);
            frame(&mut ed, vec![button(collapse, true)]);
            frame(&mut ed, vec![button(collapse, false)]);
            frame(&mut ed, vec![]);
            assert!(ed.pdf_sidebar_rect.is_none());
            let canvas = ed.canvas_rect.unwrap();
            assert!(ed.zoom_rect(canvas).is_some(), "zoom floats after collapse");
            assert!(ed.nav_blocks(canvas, Editor::nav_rect(canvas).center()));

            let narrow = Rect::from_min_size(Pos2::ZERO, vec2(152.0, 500.0));
            let zoom = ed
                .zoom_rect(narrow)
                .expect("the compact zoom menu fits a narrow pane");
            let nav = ed.floating_nav_rect(narrow);
            assert!(narrow.contains_rect(zoom) && narrow.contains_rect(nav));
            assert!(zoom.bottom() < nav.top());
        }
    }
}
