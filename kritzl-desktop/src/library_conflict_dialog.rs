//! "Konflikt lösen": the warning sign on a notebook opens the choice which version stays. It works by touch and from
//! the original as well as from the copy; the right-click menu offers the same choices on the copy only.
//! Resolving itself is in `library_conflicts.rs`.
use super::*;
use crate::material;

/// One version of the notebook as the dialog names it.
struct Version {
    id: String,
    path: PathBuf,
    detail: String,
}

impl Version {
    fn of(e: &Entry) -> Self {
        let pages = crate::i18n::plural(e.meta.pages.len() as u64, "{} Seite", "{} Seiten");
        Self {
            id: e.meta.id.clone(),
            path: e.path.clone(),
            detail: format!("{} · {pages}", changed_at(e.meta.modified)),
        }
    }
}

/// Date and time: two versions of one notebook are often from the same day.
fn changed_at(ms: i64) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::onedrive_host::local_label(ms)
    }
    #[cfg(target_arch = "wasm32")]
    {
        date_shown(ms)
    }
}

pub(super) struct ConflictDialog {
    title: String,
    original: Option<Version>,
    /// Unresolved copies of the notebook, newest first; never empty.
    copies: Vec<Version>,
    copy: usize,
    choice: ConflictChoice,
}

/// The choices with their explanation. Without the original there is nothing to merge or compare with.
fn choices(has_original: bool) -> Vec<(ConflictChoice, &'static str, &'static str)> {
    let mut out = Vec::new();
    if has_original {
        out.push((
            ConflictChoice::Merge,
            "Zusammenführen",
            "Übernimmt alles aus beiden Fassungen in ein Heft.",
        ));
        // The change view is desktop only (like Git).
        if !cfg!(any(target_arch = "wasm32", target_os = "android")) {
            out.push((
                ConflictChoice::Compare,
                "Im Heft vergleichen …",
                "Zeigt die Unterschiede auf den Seiten, du wählst einzeln.",
            ));
        }
        out.push((
            ConflictChoice::DropCopy,
            "Original behalten",
            "Die Konfliktkopie kommt in den Papierkorb.",
        ));
    }
    out.push((
        ConflictChoice::KeepCopy,
        "Diese Fassung behalten",
        if has_original {
            "Die Konfliktkopie ersetzt das Original, das in den Papierkorb kommt."
        } else {
            "Die Konfliktkopie tritt an die Stelle des fehlenden Originals."
        },
    ));
    out.push((
        ConflictChoice::KeepBoth,
        if has_original {
            "Beide behalten"
        } else {
            "Als eigenes Heft behalten"
        },
        "Entfernt nur die Markierung.",
    ));
    out
}

impl Library {
    /// Can the warning sign of this entry open the choice? Cheap: asked for every card with a warning in a frame.
    pub(super) fn conflict_resolvable(&self, e: &Entry) -> bool {
        !self.in_trash
            && !self.selecting()
            && (self.conflict_ids.contains(&e.meta.id) || !client_conflict_files(e).is_empty())
    }

    /// Opens the choice for a notebook in a conflict (original or copy). Conflict files of the Nextcloud client
    /// first become Kritzl conflict copies, like "Als Konfliktkopie übernehmen" in the menu.
    pub(super) fn open_conflict_dialog(&mut self, e: &Entry) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let files = client_conflict_files(e);
            if !files.is_empty() {
                self.adopt_client_conflicts(&e.meta.id, files);
            }
        }
        self.conflict_dialog = self.conflict_dialog_for(&e.meta.id);
    }

    fn conflict_dialog_for(&self, id: &str) -> Option<ConflictDialog> {
        let map = self.conflict_map();
        let original_id = map.get(id).map_or(id, String::as_str);
        let mut copies: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| {
                e.meta.id == id && map.contains_key(id)
                    || !original_id.is_empty()
                        && map.get(&e.meta.id).is_some_and(|of| of == original_id)
            })
            .collect();
        copies.sort_by_key(|e| std::cmp::Reverse(e.meta.modified));
        let first = copies.first()?;
        let original = self.entries.iter().find(|e| e.meta.id == original_id);
        Some(ConflictDialog {
            title: original.unwrap_or(first).meta.title.clone(),
            copy: copies.iter().position(|e| e.meta.id == id).unwrap_or(0),
            choice: if original.is_some() {
                ConflictChoice::Merge
            } else {
                ConflictChoice::KeepBoth
            },
            original: original.map(Version::of),
            copies: copies.into_iter().map(Version::of).collect(),
        })
    }

    pub(super) fn conflict_dialog_ui(
        &mut self,
        ctx: &egui::Context,
        th: &Theme,
        icons: &mut Icons,
    ) -> Option<Action> {
        let mut dialog = self.conflict_dialog.take()?;
        let mut answer = None;
        let modal = material::card(
            ctx,
            th,
            egui::Id::unique("library_conflict_dialog"),
            440.0,
            |ui| {
                material::card_title(
                    ui,
                    th,
                    "Konflikt lösen",
                    Some(&crate::i18n::trs(format!(
                        "„{}“ wurde an zwei Orten geändert. Welche Fassung soll bleiben?",
                        dialog.title
                    ))),
                );
                // A tablet held sideways or a phone is lower than all choices together.
                let height = (ctx.content_rect().height() - 220.0).max(120.0);
                crate::wheel_scroll::vertical(
                    ui,
                    "conflict_choices",
                    egui::ScrollArea::vertical().max_height(height),
                    |ui| {
                        if let Some(original) = &dialog.original {
                            version_line(ui, th, "Original", &original.detail);
                        }
                        if let [copy] = dialog.copies.as_slice() {
                            version_line(ui, th, "Konfliktkopie", &copy.detail);
                        } else {
                            crate::widgets::group_label(ui, th, "Konfliktkopie");
                            for (i, copy) in dialog.copies.iter().enumerate() {
                                let on = i == dialog.copy;
                                if crate::widgets::choice_row(ui, th, icons, &copy.detail, on)
                                    .clicked()
                                {
                                    dialog.copy = i;
                                }
                            }
                        }
                        ui.add_space(6.0);
                        for (choice, title, detail) in choices(dialog.original.is_some()) {
                            let on = dialog.choice == choice;
                            if crate::widgets::option_card(ui, th, title, detail, on, f32::INFINITY)
                                .clicked()
                            {
                                dialog.choice = choice;
                            }
                        }
                    },
                );
                ui.add_space(8.0);
                answer = material::card_buttons(ui, th, Some("Abbrechen"), "Übernehmen", false);
            },
        );
        match answer {
            Some(true) => {
                let copy = dialog.copies.swap_remove(dialog.copy);
                Some(Action::Conflict(dialog.choice, copy.path, copy.id))
            }
            Some(false) => None,
            None => {
                if !modal.should_close() {
                    self.conflict_dialog = Some(dialog);
                }
                None
            }
        }
    }
}

/// Conflict files of the Nextcloud client in the group of this entry (the same notebook ID).
pub(super) fn client_conflict_files(e: &Entry) -> Vec<PathBuf> {
    if cfg!(target_arch = "wasm32") || markdown_files::is_note(&e.meta.id) {
        return vec![];
    }
    let dir = e.path.parent();
    std::iter::once(e.path.clone())
        .chain(e.copies.iter().filter_map(|n| dir.map(|d| d.join(n))))
        .filter(|p| {
            p.file_name().is_some_and(|n| {
                kritzl_core::nextcloud_client::is_conflict_file(&n.to_string_lossy())
            })
        })
        .collect()
}

fn version_line(ui: &mut Ui, th: &Theme, name: &str, detail: &str) {
    ui.label(
        egui::RichText::new(format!("{}: {detail}", crate::i18n::tx(name)))
            .font(font(13.0, W::Medium))
            .color(th.ink),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, title: &str, modified: i64, extra: serde_json::Value) -> Entry {
        let mut v = serde_json::json!({
            "id": id, "title": title, "folder": "", "created": 1, "modified": modified,
            "pages": [{"id": "p", "w": 595, "h": 842, "tpl": "BLANK"}]
        });
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        Entry {
            path: PathBuf::from(format!("{id}.kritzel")),
            meta: serde_json::from_value(v).unwrap(),
            copies: vec![],
            placeholder: false,
        }
    }

    fn library() -> Library {
        let mut lib = Library::new();
        let of = serde_json::json!({"conflict": {"of": "orig"}});
        lib.entries = vec![
            entry("orig", "Serie 3", 5, serde_json::json!({})),
            entry("alt", "Serie 3 (Konflikt 1)", 6, of.clone()),
            entry("neu", "Serie 3 (Konflikt 2)", 7, of),
            entry("frei", "Anderes", 8, serde_json::json!({})),
        ];
        lib.recompute_conflicts();
        lib
    }

    #[test]
    fn original_and_copies_open_the_same_choice() {
        let lib = library();
        let ids = |d: &ConflictDialog| d.copies.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        let from_original = lib.conflict_dialog_for("orig").unwrap();
        assert_eq!(ids(&from_original), ["neu", "alt"]);
        assert_eq!(from_original.copy, 0, "the newest copy");
        let from_copy = lib.conflict_dialog_for("alt").unwrap();
        assert_eq!(ids(&from_copy), ["neu", "alt"]);
        assert_eq!(from_copy.copy, 1, "the copy that was tapped");
        assert_eq!(from_copy.title, "Serie 3");
        assert_eq!(from_copy.original.unwrap().id, "orig");
        assert!(lib.conflict_dialog_for("frei").is_none());
    }

    #[test]
    fn without_the_original_only_the_copy_can_be_kept() {
        let mut lib = library();
        lib.entries.remove(0);
        let dialog = lib.conflict_dialog_for("neu").unwrap();
        assert!(dialog.original.is_none());
        let offered: Vec<_> = choices(false).into_iter().map(|c| c.0).collect();
        assert_eq!(
            offered,
            [ConflictChoice::KeepCopy, ConflictChoice::KeepBoth]
        );
        assert!(offered.contains(&dialog.choice));
    }

    /// A tap on the warning sign opens the choice (not the notebook), "Übernehmen" resolves; on cards and in the list.
    #[test]
    fn a_tap_on_the_warning_sign_opens_the_choice_and_resolves() {
        for compact in [false, true] {
            let mut lib = library();
            lib.entries.truncate(2);
            lib.recompute_conflicts();
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            let mut icons = Icons::default();
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0));
            let mut run = |lib: &mut Library, events: Vec<egui::Event>| {
                let mut action = None;
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        let list = lib.entries.clone();
                        action = if compact {
                            lib.notebook_list(ui, &Theme::LIGHT, &mut icons, &list)
                        } else {
                            let r = Rect::from_min_size(pos2(20.0, 20.0), vec2(224.0, CARD_H));
                            lib.card(ui, &Theme::LIGHT, &mut icons, &list[0], r)
                        };
                        if let Some(a) = lib.conflict_dialog_ui(ui.ctx(), &Theme::LIGHT, &mut icons)
                        {
                            action = Some(a);
                        }
                    },
                );
                out.textures_delta.clear();
                (action, out.shapes)
            };
            run(&mut lib, vec![]);
            let sign = ctx
                .data(|d| d.get_temp::<Rect>(egui::Id::unique(("conflict_sign", "orig"))))
                .expect("warning sign shown");
            assert!(sign.width() >= 44.0 && sign.height() >= 44.0);
            let press = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let at = sign.center();
            run(
                &mut lib,
                vec![egui::Event::PointerMoved(at), press(at, true)],
            );
            let (action, _) = run(&mut lib, vec![press(at, false)]);
            assert!(action.is_none(), "the notebook must not open");
            assert!(lib.conflict_dialog.is_some(), "compact={compact}");
            run(&mut lib, vec![]);
            let (_, shapes) = run(&mut lib, vec![]);
            let confirm = super::super::subjects_overview_tests::find_text(&shapes, "Übernehmen")
                .expect("button");
            run(
                &mut lib,
                vec![egui::Event::PointerMoved(confirm), press(confirm, true)],
            );
            let (action, _) = run(&mut lib, vec![press(confirm, false)]);
            assert!(
                matches!(action, Some(Action::Conflict(ConflictChoice::Merge, _, ref id)) if id == "alt")
            );
            assert!(lib.conflict_dialog.is_none());
        }
    }
}
