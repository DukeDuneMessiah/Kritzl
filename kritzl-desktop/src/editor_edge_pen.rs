//! Pen button at the edge of the sheet (GitHub #5, setting "Stift-Knopf am Rand"): one tap brings the pen back from any
//! other tool. With the pen in hand it opens the saved pens and the most used tools right there, so that the hand does
//! not have to reach across a wide tablet. The same button in every layout.

use super::*;
use kritzl_core::settings::EdgePen;

/// Button and cells; large enough for a finger.
const SIZE: f32 = 48.0;
const GAP: f32 = 12.0;
const PAD: f32 = 6.0;
/// Saved pens shown; the rest is in the favorites.
const PENS: usize = 8;

/// What the open panel offers besides the saved pens.
const TOOLS: [(&str, &str, &str); 4] = [
    ("UNDO", "r_undo", "Rückgängig"),
    ("REDO", "r_redo", "Wiederholen"),
    ("ERASER", "g_erase", "Radierer"),
    ("LASSO", "g_lasso", "Lasso"),
];

impl Editor {
    /// Button and open panel on the notebook's part of the canvas; empty when switched off.
    pub(super) fn edge_pen_rects(&self, span: Rect) -> Option<(Rect, Option<Rect>)> {
        let right = match self.edge_pen {
            EdgePen::Off => return None,
            EdgePen::Left => false,
            EdgePen::Right => true,
        };
        if self.read_only || self.presentation.is_some() || self.changes.is_some() {
            return None;
        }
        let x = if right {
            span.right() - self.inset_right - GAP - SIZE / 2.0
        } else {
            span.left() + self.inset_left + GAP + SIZE / 2.0
        };
        let button = Rect::from_center_size(pos2(x, span.center().y), vec2(SIZE, SIZE));
        let panel = self.edge_pen_open.then(|| {
            let rows = (TOOLS.len() + self.presets.len().min(PENS)).div_ceil(2);
            let size = vec2(2.0 * SIZE + 2.0 * PAD, rows as f32 * SIZE + 2.0 * PAD);
            let left = if right {
                button.left() - 8.0 - size.x
            } else {
                button.right() + 8.0
            };
            let top = (button.center().y - size.y / 2.0)
                .min(span.bottom() - 8.0 - size.y)
                .max(span.top() + 8.0);
            Rect::from_min_size(pos2(left, top), size)
        });
        Some((button, panel))
    }

    /// Draws the button and its panel over the canvas and acts on them.
    pub(super) fn edge_pen_ui(
        &mut self,
        ui: &mut Ui,
        (button, panel): (Rect, Option<Rect>),
        th: &Theme,
        icons: &mut Icons,
    ) {
        let writing = matches!(self.tool, Tool::Pen(_));
        Self::float_block(ui, button, "edge_pen");
        let resp = ui
            .interact(
                button,
                ui.scope_id().with("edge_pen_button"),
                Sense::click(),
            )
            .on_hover_text(crate::i18n::t(if writing {
                "Stifte und Werkzeuge"
            } else {
                "Zurück zum Stift"
            }));
        let p = ui.painter().clone();
        Self::soft_shadow(&p, button, (SIZE / 2.0) as u8, th);
        p.circle(
            button.center(),
            SIZE / 2.0,
            if resp.hovered() {
                th.surface2
            } else {
                th.surface
            },
            if writing {
                Stroke::new(2.0, th.acc)
            } else {
                Stroke::new(1.0, th.line2)
            },
        );
        let (kind, color) = match self.tool {
            Tool::Pen(_) => {
                let preset = self.current_preset();
                (preset.kind, preset.color as u32)
            }
            _ => (self.shape_pen.to_owned(), self.edge_pen_color()),
        };
        self.edge_pen_symbol(&p, button.center(), &kind, argb(color), th, icons);
        if resp.clicked() {
            if writing {
                self.edge_pen_open = !self.edge_pen_open;
            } else {
                self.edge_pen_open = false;
                self.pending_pen_action = Some("PEN".into());
            }
        }
        let Some(panel) = panel else { return };
        Self::float_block(ui, panel, "edge_pen_panel");
        Self::panel(ui, panel, th, 1.0);
        let cell = |i: usize| {
            Rect::from_min_size(
                panel.min + vec2(PAD + (i % 2) as f32 * SIZE, PAD + (i / 2) as f32 * SIZE),
                vec2(SIZE, SIZE),
            )
        };
        let mark = |p: &egui::Painter, r: Rect, on: bool, hovered: bool| {
            if on || hovered {
                let fill = if on {
                    th.acc.gamma_multiply(0.18)
                } else {
                    th.hover()
                };
                p.rect_filled(r.shrink(3.0), CornerRadius::same(12), fill);
            }
        };
        for (i, (action, icon, tip)) in TOOLS.into_iter().enumerate() {
            let r = cell(i);
            let resp = ui
                .interact(r, ui.scope_id().with(("edge_pen_tool", i)), Sense::click())
                .on_hover_text(crate::i18n::t(tip));
            mark(&p, r, false, resp.hovered());
            icons.paint(&p, r.center(), 24.0, icon, th.ink);
            if resp.clicked() {
                self.pending_pen_action = Some(action.into());
                // Undo and redo are often pressed several times.
                self.edge_pen_open = matches!(action, "UNDO" | "REDO");
            }
        }
        let current = writing.then(|| self.current_preset());
        let mut chosen = None;
        for i in 0..self.presets.len().min(PENS) {
            let preset = self.presets[i].clone();
            let r = cell(TOOLS.len() + i);
            let resp = ui.interact(
                r,
                ui.scope_id().with(("edge_pen_preset", i)),
                Sense::click(),
            );
            let on = current.as_ref().is_some_and(|now| preset.matches(now));
            mark(&p, r, on, resp.hovered());
            self.edge_pen_symbol(
                &p,
                r.center(),
                &preset.kind,
                argb(preset.color as u32),
                th,
                icons,
            );
            if resp.clicked() {
                chosen = Some(preset);
            }
        }
        if let Some(preset) = chosen {
            self.apply_preset(preset);
            self.edge_pen_open = false;
        }
        // Writing on beside the panel puts it away.
        let beside = ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|at| !panel.contains(at) && !button.contains(at))
        });
        if beside || self.live.is_some() {
            self.edge_pen_open = false;
        }
    }

    /// Color of the pen that comes back.
    fn edge_pen_color(&self) -> u32 {
        if self.shape_pen == "HIGHLIGHTER" {
            self.hl_color
        } else {
            self.pen_color
        }
    }

    fn edge_pen_symbol(
        &mut self,
        p: &egui::Painter,
        at: Pos2,
        kind: &str,
        color: Color32,
        th: &Theme,
        icons: &mut Icons,
    ) {
        if !self
            .symbol_art
            .paint_symbol(p, at, 32.0, kind, color, th.dark)
        {
            let shown = Self::visible_pen_color(color, th.surface);
            icons.paint(p, at, 28.0, Self::favorite_icon(kind), shown);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ed: &mut Editor, ctx: &egui::Context, events: Vec<egui::Event>) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.))),
                events,
                ..Default::default()
            },
            |ui| {
                ed.editor_ui(
                    ui,
                    &Theme::LIGHT,
                    &mut Icons::default(),
                    &PenFrame {
                        samples: vec![],
                        near: false,
                    },
                    false,
                );
            },
        );
        output.textures_delta.clear();
    }

    fn click(ed: &mut Editor, ctx: &egui::Context, at: Pos2) {
        frame(ed, ctx, vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false] {
            frame(
                ed,
                ctx,
                vec![egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
        frame(ed, ctx, vec![]);
    }

    #[test]
    fn the_button_brings_the_pen_back_and_then_offers_pens_and_tools_in_every_layout() {
        for (ribbon, simplified) in [(false, false), (true, false), (true, true)] {
            for side in [EdgePen::Left, EdgePen::Right] {
                let mut ed = super::super::test_util::editor_pages(2, Tool::Pen("PENCIL"));
                (ed.one_note_layout, ed.simplified_ui) = (ribbon, simplified);
                ed.presets = kritzl_core::pen_presets::defaults();
                ed.edge_pen = side;
                let ctx = egui::Context::default();
                crate::theme::install_fonts(&ctx);
                frame(&mut ed, &ctx, vec![]);
                frame(&mut ed, &ctx, vec![]);
                let rects = |ed: &Editor| {
                    let canvas = ed.canvas_rect.unwrap();
                    ed.edge_pen_rects(canvas).unwrap()
                };
                let (button, panel) = rects(&ed);
                assert!(panel.is_none() && ed.canvas_rect.unwrap().contains_rect(button));
                assert!(ed.float_rects.contains(&button), "no stroke starts there");
                ed.select_tool(Tool::Text);
                click(&mut ed, &ctx, button.center());
                assert!(ed.tool == Tool::Pen("PENCIL"), "back to the pen");
                assert!(!ed.edge_pen_open);
                click(&mut ed, &ctx, button.center());
                let panel = rects(&ed).1.expect("open with the pen in hand");
                assert!(ed.canvas_rect.unwrap().contains_rect(panel));
                // Third cell: the eraser.
                click(
                    &mut ed,
                    &ctx,
                    panel.min + vec2(PAD + 24.0, PAD + SIZE + 24.0),
                );
                assert!(ed.tool == Tool::Eraser && !ed.edge_pen_open);
                assert!(ed.elements().is_empty());
            }
        }
    }

    /// Button and open panel in every layout: `cargo test -p kritzl-desktop --lib edge_pen_snapshots -- --ignored`,
    /// images `target/onenote-qa/randstift-*.png`.
    #[test]
    #[ignore = "Fensterlose GPU-Aufnahme; benötigt lokalen wgpu-Adapter"]
    fn edge_pen_snapshots() {
        use crate::qa_render;
        for (name, dark, ribbon, simplified, open, side) in [
            ("klassisch", false, false, false, true, EdgePen::Right),
            ("klassisch-links", true, false, false, true, EdgePen::Left),
            ("ribbon", true, true, false, true, EdgePen::Right),
            ("vereinfacht", false, true, true, false, EdgePen::Right),
        ] {
            let th = if dark { Theme::DARK } else { Theme::LIGHT };
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            th.apply(&ctx);
            let mut ed = super::super::test_util::editor_pages(2, Tool::Pen("FOUNTAIN"));
            (ed.one_note_layout, ed.simplified_ui) = (ribbon, simplified);
            ed.presets = kritzl_core::pen_presets::defaults();
            (ed.edge_pen, ed.edge_pen_open) = (side, open);
            if !open {
                ed.select_tool(Tool::Text);
            }
            let mut icons = Icons::default();
            let mut output: Option<egui::FullOutput> = None;
            for i in 0..5 {
                if let Some(out) = output.as_mut() {
                    qa_render::upload(out);
                }
                output = Some(ctx.run_ui(qa_render::input(1024.0, 640.0, i), |ui| {
                    ed.editor_ui(
                        ui,
                        &th,
                        &mut icons,
                        &PenFrame {
                            samples: vec![],
                            near: false,
                        },
                        false,
                    );
                }));
            }
            let name = format!("randstift-{name}");
            qa_render::save(&ctx, output.unwrap(), 1024.0, 640.0, &name);
        }
    }

    /// Example notebook: draw shapes by hand, tool keys, lasso by holding still, the pen button at the edge.
    #[test]
    #[ignore]
    fn example_notebook_quick_tools() {
        let meta: kritzl_core::DocMeta = serde_json::from_value(serde_json::json!({
            "id": "example-quick-tools", "title": "Beispiel Schnelle Werkzeuge", "pages": [
                {"id": "p1", "w": 595, "h": 842, "tpl": "BLANK"}
            ]
        }))
        .unwrap();
        let mut ed = Editor::new(kritzl_core::KritzlFile::new(meta), None);
        let text = |id: &str, y: f64, size: f64, text: &str| {
            serde_json::from_value(serde_json::json!({
                "t": "x", "id": id, "x": 48, "y": y, "size": size, "c": -16777216, "text": text
            }))
            .unwrap()
        };
        for (id, y, size, line) in [
            ("t1", 40.0, 18.0, "1. Formen von Hand"),
            (
                "t2",
                70.0,
                12.0,
                "Formen wählen, Rechteck, Kreis oder Dreieck zeichnen, Stift abheben.",
            ),
            ("t3", 270.0, 18.0, "2. Werkzeuge mit der Tastatur"),
            (
                "t4",
                300.0,
                12.0,
                "Einstellungen › Tastenkürzel: Vorschläge einfügen.",
            ),
            (
                "t5",
                318.0,
                12.0,
                "Leertaste halten und ziehen: Hand. E: Radierer, noch einmal E: zurück.",
            ),
            ("t6", 430.0, 18.0, "3. Stift ruhig halten: Lasso"),
            (
                "t7",
                460.0,
                12.0,
                "In den Einstellungen Lasso wählen, dann den Stift neben den Kreisen ruhig halten.",
            ),
            ("t8", 640.0, 18.0, "4. Stift-Knopf am Rand"),
            (
                "t9",
                670.0,
                12.0,
                "Einschalten, Radierer wählen und mit dem Knopf zurück zum Stift.",
            ),
        ] {
            ed.elements_mut().push(text(id, y, size, line));
        }
        for (index, (kind, x, y)) in [
            ("RECT", 60.0, 110.0),
            ("ELLIPSE", 230.0, 110.0),
            ("TRIANGLE", 400.0, 110.0),
            ("ELLIPSE", 80.0, 510.0),
            ("ELLIPSE", 200.0, 510.0),
        ]
        .into_iter()
        .enumerate()
        {
            let shape = kritzl_core::shapes::shape_from_drag(
                kind,
                (x, y),
                (x + 110.0, y + 90.0),
                &format!("shape-{index}"),
                "BALLPOINT",
                -14265912,
                2.0,
            )
            .unwrap();
            ed.elements_mut().push(shape);
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../claude/beispiele/schnelle-werkzeuge");
        std::fs::create_dir_all(&dir).unwrap();
        crate::host::save_notebook(&ed.file, &dir.join("Beispiel Schnelle Werkzeuge.kritzel"))
            .unwrap();
    }
}
