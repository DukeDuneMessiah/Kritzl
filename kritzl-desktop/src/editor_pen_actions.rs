use super::*;
impl Editor {
    pub fn release_pen_hold(&mut self) {
        self.shortcut_eraser = false;
        if let Some(previous) = self.held_tool.take() {
            self.select_tool(previous);
        }
        self.held_tool_return = None;
        self.release_comment_pen_hold();
    }

    /// After a held lasso: as soon as the selection is gone, the previous tool comes back.
    pub(super) fn settle_held_tool(&mut self) {
        let Some((held, previous)) = self.held_tool_return else {
            return;
        };
        if self.tool != held {
            self.held_tool_return = None;
        } else if self.sel.is_empty() && !self.tool_busy() {
            self.select_tool(previous);
            self.held_tool_return = None;
        }
    }

    /// The pen is on the sheet with the current tool: another one now would throw away what it is drawing.
    fn tool_busy(&self) -> bool {
        self.live.is_some()
            || self.erasing
            || self.lasso.is_some()
            || self.drag_sel.is_some()
            || self.shape_draft.is_some()
    }

    /// A text box, table cell or card is being written: keys are letters there.
    pub(crate) fn takes_typing(&self) -> bool {
        let ed = self.active();
        ed.text_edit.is_some() || ed.inline_table.is_some() || ed.cards.writing()
    }

    /// A presentation with slides: some keys turn them.
    pub(crate) fn presents_slides(&self) -> bool {
        self.presentation.as_ref().is_some_and(|p| p.has_slides())
    }

    /// The tool an action takes; `None` for commands. The pen is the one used last; from a highlighter it is the last
    /// ordinary pen.
    fn tool_for(&self, id: &str) -> Option<Tool> {
        Some(match id {
            "PEN" if self.hl() || matches!(self.tool, Tool::Pen(_)) => Tool::Pen(self.writing_pen),
            "PEN" => Tool::Pen(self.shape_pen),
            "HIGHLIGHTER" => Tool::Pen("HIGHLIGHTER"),
            "ERASER" => Tool::Eraser,
            "LASSO" => Tool::Lasso,
            "TEXT" => Tool::Text,
            "SHAPE" => Tool::Shape,
            "HAND" => Tool::Hand,
            "ZOOM" => Tool::Zoom,
            "BUCKET" => Tool::Bucket,
            "LASER" => Tool::Laser,
            _ => return None,
        })
    }

    /// Where pressing the key of the current tool again leads: the tool before, or the pen.
    fn tool_before(&self, tool: Tool) -> Tool {
        match (tool, self.previous_tool) {
            (Tool::Pen("HIGHLIGHTER"), _) => Tool::Pen(self.writing_pen),
            (Tool::Eraser, Tool::Lasso) => Tool::Pen(self.shape_pen),
            (_, previous) if previous == tool => Tool::Pen(self.shape_pen),
            (_, previous) => previous,
        }
    }

    /// Key or button that only switches to a tool and stays there; commands act as usual.
    pub fn pen_choice(&mut self, id: &str) -> Result<(), String> {
        match self.tool_for(id) {
            Some(tool) if self.tool == tool => Ok(()),
            _ => self.pen_action(id, None),
        }
    }

    pub fn pen_action(&mut self, id: &str, held: Option<bool>) -> Result<(), String> {
        if let Some(result) = self.comment_pen_action(id, held) {
            return result;
        }
        if id == "CLIP" {
            use super::quick_clip::ClipMode;
            let mode = match held {
                Some(true) => ClipMode::Held,
                Some(false) => ClipMode::Off,
                None if self.clip_mode == ClipMode::Off && self.clip_stays => ClipMode::Stays,
                None if self.clip_mode == ClipMode::Off => ClipMode::Once,
                None => ClipMode::Off,
            };
            self.finish_pending_dot();
            self.set_clip_mode(mode);
            return Ok(());
        }
        // What the pen is drawing is finished first.
        if held != Some(false) && self.tool_for(id).is_some() {
            self.finish_pending_dot();
            if self.tool_busy() {
                return Ok(());
            }
        }
        if let Some(down) = held
            && id != "ERASER"
            && let Some(tool) = self.tool_for(id)
        {
            if down {
                if self.tool != tool {
                    // A tool that is still to go back (its selection stands) is not where this one returns to.
                    let previous = self
                        .held_tool_return
                        .take()
                        .filter(|(held, _)| *held == self.tool)
                        .map_or(self.tool, |(_, back)| back);
                    self.select_tool(tool);
                    // Two keys at once: the tool before the first one comes back.
                    self.held_tool.get_or_insert(previous);
                }
            } else if let Some(previous) = self.held_tool.take() {
                // A stroke is finished with the tool it began with, and a freshly drawn selection stays until it is
                // cleared; only then switch back.
                if self.tool_busy() || !self.sel.is_empty() {
                    self.held_tool_return = Some((self.tool, previous));
                } else {
                    self.select_tool(previous);
                }
            }
            return Ok(());
        }
        if let Some(down) = held {
            if id == "ERASER" {
                if down {
                    self.finish_pending_dot();
                    if let Some(right) = &mut self.split.editor {
                        right.finish_pending_dot();
                    }
                }
                self.shortcut_eraser = down;
            }
            return Ok(());
        }
        if let Some(tool) = self.tool_for(id) {
            if self.tool == tool {
                // "Zurück zum Stift" with the pen in hand has nothing to do.
                if id != "PEN" {
                    let back = self.tool_before(tool);
                    self.select_tool(back);
                }
            } else {
                self.select_tool(tool);
            }
            return Ok(());
        }
        match id {
            "LAST_TOOL" => self.select_tool(self.previous_tool),
            "UNDO" => self.active_mut().do_undo(),
            "REDO" => self.active_mut().do_redo(),
            "RULER" => self.active_mut().toggle_ruler(),
            "FIT" => self.active_mut().fit_pending = true,
            "PAGE_NEXT" => {
                let ed = self.active_mut();
                if ed.page + 1 < ed.file.meta.pages.len() {
                    ed.go(ed.page + 1);
                }
            }
            "PAGE_PREV" => {
                let ed = self.active_mut();
                if ed.page > 0 {
                    ed.go(ed.page - 1);
                }
            }
            "COPY" => self.clipboard_action(clipboard::ClipboardAction::Copy)?,
            "CUT" => self.clipboard_action(clipboard::ClipboardAction::Cut)?,
            "PASTE" => self.begin_paste(None),
            "PRESET_NEXT" | "PRESET_PREV" => {
                if let Some(index) = kritzl_core::pen_presets::cycle(
                    &self.presets,
                    matches!(self.tool, Tool::Pen(_))
                        .then(|| self.current_preset())
                        .as_ref(),
                    id == "PRESET_NEXT",
                ) {
                    self.apply_preset(self.presets[index].clone());
                } else {
                    return Err("Keine gespeicherten Stifte (Stern-Symbol)".into());
                }
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn editor() -> Editor {
        Editor::new(KritzlFile::new(serde_json::from_value(serde_json::json!({"id":"p","title":"Pen","pages":[{"id":"one","w":600,"h":800,"tpl":"BLANK"},{"id":"two","w":600,"h":800,"tpl":"BLANK"}]})).unwrap()), None)
    }
    #[test]
    fn mapped_tools_restore_previous_tool_and_hold_does_not_replace_selection() {
        let mut ed = editor();
        ed.select_tool(Tool::Pen("PENCIL"));
        ed.pen_action("ERASER", None).unwrap();
        assert!(ed.tool == Tool::Eraser);
        ed.pen_action("ERASER", None).unwrap();
        assert!(ed.tool == Tool::Pen("PENCIL"));
        ed.sel.push("keep".into());
        ed.pen_action("ERASER", Some(true)).unwrap();
        assert!(ed.shortcut_eraser);
        assert_eq!(ed.sel, vec!["keep"]);
        ed.release_pen_hold();
        assert!(!ed.shortcut_eraser);
        ed.pen_action("LASSO", None).unwrap();
        ed.pen_action("LAST_TOOL", None).unwrap();
        assert!(ed.tool == Tool::Pen("PENCIL"));
    }
    #[test]
    fn held_lasso_returns_to_the_pen_but_keeps_a_fresh_selection_until_it_is_dismissed() {
        let mut ed = editor();
        ed.select_tool(Tool::Pen("PENCIL"));
        // Short hold without a selection: switch back immediately on release.
        ed.pen_action("LASSO", Some(true)).unwrap();
        assert!(ed.tool == Tool::Lasso);
        ed.pen_action("LASSO", Some(false)).unwrap();
        assert!(ed.tool == Tool::Pen("PENCIL"));
        // With a selection: the lasso stays until the selection is cleared.
        ed.pen_action("LASSO", Some(true)).unwrap();
        ed.sel.push("strich".into());
        ed.pen_action("LASSO", Some(false)).unwrap();
        assert!(ed.tool == Tool::Lasso);
        ed.settle_held_tool();
        assert!(ed.tool == Tool::Lasso);
        ed.sel.clear();
        ed.settle_held_tool();
        assert!(ed.tool == Tool::Pen("PENCIL"));
        // Losing focus while holding also restores the tool.
        ed.pen_action("SHAPE", Some(true)).unwrap();
        assert!(ed.tool == Tool::Shape);
        ed.release_pen_hold();
        assert!(ed.tool == Tool::Pen("PENCIL"));
        assert!(!ed.dirty && ed.undo.is_empty());
    }
    #[test]
    fn page_actions_use_active_notebook_and_boundary_does_not_clear_undo() {
        let mut ed = editor();
        ed.undo
            .push(kritzl_core::history::ElementEdit::Replace(vec![]).into());
        ed.pen_action("PAGE_PREV", None).unwrap();
        assert_eq!(ed.undo.len(), 1);
        ed.split.open = true;
        ed.split.editor = Some(Box::new(editor()));
        ed.split.active = true;
        ed.pen_action("PAGE_NEXT", None).unwrap();
        assert_eq!(ed.page, 0);
        assert_eq!(ed.split.editor.as_ref().unwrap().page, 1);
        assert_eq!(ed.undo.len(), 1);
    }
    #[test]
    fn mapped_favorites_cycle_and_marker_width_does_not_bleed_into_pen() {
        let mut ed = editor();
        for _ in 0..8 {
            ed.pen_action("PRESET_NEXT", None).unwrap();
        }
        assert!(ed.tool == Tool::Pen("HIGHLIGHTER"));
        assert_eq!(ed.hl_w, 14.);
        ed.pen_action("PRESET_PREV", None).unwrap();
        assert!(ed.tool == Tool::Pen("FOUNTAIN"));
        assert_eq!(ed.pen_w, 1.);
    }

    use super::super::test_util::{editor_pages, frame_with, pen};
    use crate::pen::Phase;

    /// GitHub #6: every tool by key in its three ways; the pen button's "back to the pen" (GitHub #5) never leaves it.
    #[test]
    fn a_tool_key_toggles_holds_or_stays() {
        for (id, tool) in [
            ("HIGHLIGHTER", Tool::Pen("HIGHLIGHTER")),
            ("HAND", Tool::Hand),
            ("ZOOM", Tool::Zoom),
            ("LASSO", Tool::Lasso),
            ("SHAPE", Tool::Shape),
            ("BUCKET", Tool::Bucket),
            ("LASER", Tool::Laser),
        ] {
            let mut ed = editor();
            ed.select_tool(Tool::Pen("PENCIL"));
            ed.pen_action(id, None).unwrap();
            assert!(ed.tool == tool, "{id}: toggle on");
            ed.pen_action(id, None).unwrap();
            assert!(ed.tool == Tool::Pen("PENCIL"), "{id}: toggle off");
            ed.pen_action(id, Some(true)).unwrap();
            assert!(ed.tool == tool, "{id}: held");
            ed.pen_action(id, Some(false)).unwrap();
            assert!(ed.tool == Tool::Pen("PENCIL"), "{id}: released");
            ed.pen_choice(id).unwrap();
            ed.pen_choice(id).unwrap();
            assert!(ed.tool == tool, "{id}: stays");
            ed.pen_action("PEN", None).unwrap();
            assert!(ed.tool == Tool::Pen("PENCIL"), "{id}: back to the pen");
            ed.pen_action("PEN", None).unwrap();
            assert!(ed.tool == Tool::Pen("PENCIL"), "{id}: stays with the pen");
        }
    }

    #[test]
    fn a_key_released_while_drawing_waits_for_the_end_of_the_stroke() {
        let mut ed = editor_pages(1, Tool::Pen("BALLPOINT"));
        let ctx = egui::Context::default();
        frame_with(&mut ed, &ctx, vec![], vec![]);
        ed.pen_action("HIGHLIGHTER", Some(true)).unwrap();
        frame_with(
            &mut ed,
            &ctx,
            vec![],
            vec![pen(Phase::Down, pos2(300.0, 300.0))],
        );
        frame_with(
            &mut ed,
            &ctx,
            vec![],
            vec![pen(Phase::Move, pos2(360.0, 300.0))],
        );
        // Another key now would throw the stroke away.
        ed.pen_action("LASSO", None).unwrap();
        assert!(ed.tool == Tool::Pen("HIGHLIGHTER"));
        ed.pen_action("HIGHLIGHTER", Some(false)).unwrap();
        ed.settle_held_tool();
        assert!(ed.live.is_some(), "the stroke goes on");
        frame_with(
            &mut ed,
            &ctx,
            vec![],
            vec![
                pen(Phase::Move, pos2(420.0, 300.0)),
                pen(Phase::Up, pos2(420.0, 300.0)),
            ],
        );
        ed.settle_held_tool();
        assert!(ed.tool == Tool::Pen("BALLPOINT"));
        let Some(Element::Stroke(stroke)) = ed.elements().first() else {
            panic!("the stroke is kept")
        };
        assert_eq!(stroke.pen, "HIGHLIGHTER");
    }

    #[test]
    fn dragging_with_the_zoom_tool_zooms_about_the_press_and_a_tap_steps_in() {
        let mut ed = editor_pages(1, Tool::Pen("BALLPOINT"));
        let ctx = egui::Context::default();
        frame_with(&mut ed, &ctx, vec![], vec![]);
        ed.pen_action("ZOOM", Some(true)).unwrap();
        let rect = ed.canvas_rect.unwrap();
        let at = rect.center();
        let (zoom, point) = (ed.zoom, ed.view(rect).to_page(at));
        for (phase, dy) in [
            (Phase::Down, 0.0),
            (Phase::Move, -70.0),
            (Phase::Up, -140.0),
        ] {
            frame_with(&mut ed, &ctx, vec![], vec![pen(phase, at + vec2(0.0, dy))]);
        }
        assert!((ed.zoom / zoom - 2.0).abs() < 0.05, "{}", ed.zoom / zoom);
        let now = ed.view(rect).to_page(at);
        assert!((now.0 - point.0).abs() < 0.5 && (now.1 - point.1).abs() < 0.5);
        let zoom = ed.zoom;
        frame_with(
            &mut ed,
            &ctx,
            vec![],
            vec![pen(Phase::Down, at), pen(Phase::Up, at)],
        );
        assert!((ed.zoom / zoom - 1.5).abs() < 0.01);
        ed.pen_action("ZOOM", Some(false)).unwrap();
        assert!(ed.tool == Tool::Pen("BALLPOINT"));
        assert!(ed.elements().is_empty(), "nothing was drawn");
    }
}
