//! First-run guide built from the same settings and controls as the preferences: one question per step, every tile
//! shows the whole window with the answers so far (user report 2026-12-30: two ready-made profiles explained nothing
//! and left out most combinations). The tiles are shared with Settings › Anordnung.
use super::*;
use crate::settings_preview::{Mock, tiles, tiles_wide};
use crate::setup_pictures::{Answer, Part, answers};
use kritzl_core::{
    endless::CanvasMode,
    paper_look::PaperLook,
    settings::{Layout, SectionTabs, Settings, Switching},
};

/// `settings` with one answer changed: what the picture of this answer shows.
fn with(settings: &Settings, change: impl FnOnce(&mut Settings)) -> Settings {
    let mut shown = settings.clone();
    change(&mut shown);
    shown
}

pub(super) fn layout_answers(ui: &mut egui::Ui, th: &Theme, s: &mut Settings) -> bool {
    let options = [
        (
            Layout::Ribbon,
            "Ribbon",
            "Feste Leiste über der Seite. Alle Stifte sind immer sichtbar.",
        ),
        (
            Layout::Classic,
            "Klassisch",
            "Alle Werkzeuge in einer Zeile, deine Lieblingsstifte stehen am Rand der Seite.",
        ),
        (
            Layout::Simplified,
            "Schwebend",
            "Kleine Leiste mit dem Nötigsten, sie schwebt über der Seite. Früher «Vereinfacht».",
        ),
    ]
    .map(|(layout, label, help)| Answer {
        value: layout,
        label,
        help,
        shown: with(s, |s| s.set_layout(layout)),
    });
    let mut layout = s.layout();
    let changed = answers(ui, th, Part::Tools, &mut layout, &options);
    if changed {
        s.set_layout(layout);
    }
    changed
}

pub(super) fn switching_answers(ui: &mut egui::Ui, th: &Theme, s: &mut Settings) -> bool {
    let mut options = vec![
        (
            Switching::Folder,
            "Tabs: alle Hefte im Ordner",
            "Jedes Heft im Ordner hat oben einen Tab, auch wenn du es noch nie geöffnet hast.",
        ),
        (
            Switching::Sections,
            "Seitenleiste",
            "Links stehen die Hefte im Ordner und daneben die Seiten des offenen Hefts.",
        ),
        (
            Switching::Hidden,
            "Nur der Name",
            "Keine Tabs. Ein Klick auf den Namen zeigt die anderen Hefte im Ordner.",
        ),
    ];
    let mut switching = s.switching();
    // Android and the browser have no tabs of opened notebooks yet (docs/PLATFORM_DIFFERENCES.md).
    if cfg!(any(windows, target_os = "linux")) {
        options.insert(
            0,
            (
                Switching::Open,
                "Tabs: nur offene Hefte",
                "Wie im Browser: Ein Tab erscheint, wenn du ein Heft öffnest, und geht mit × wieder zu.",
            ),
        );
    } else if switching == Switching::Open {
        switching = Switching::Hidden;
    }
    let options: Vec<_> = options
        .into_iter()
        .map(|(switching, label, help)| Answer {
            value: switching,
            label,
            help,
            shown: with(s, |s| s.set_switching(switching)),
        })
        .collect();
    let changed = answers(ui, th, Part::Notebooks, &mut switching, &options);
    if changed {
        s.set_switching(switching);
    }
    changed
}

pub(super) fn sections_answers(ui: &mut egui::Ui, th: &Theme, s: &mut Settings) -> bool {
    let options = [
        (SectionTabs::Left, "Links", "Vor den Heften."),
        (
            SectionTabs::Center,
            "In der Mitte",
            "Über der Mitte der Seite.",
        ),
        (SectionTabs::Right, "Rechts", "Hinter den Heften."),
    ]
    .map(|(place, label, help)| Answer {
        value: place,
        label,
        help,
        shown: with(s, |s| s.section_tabs = Some(place)),
    });
    let mut place = s.section_tabs();
    let changed = answers(ui, th, Part::Sections, &mut place, &options);
    if changed {
        s.section_tabs = Some(place);
    }
    changed
}

pub(super) fn options_answers(ui: &mut egui::Ui, th: &Theme, s: &mut Settings) -> bool {
    let options = [
        (
            true,
            "In einer Zeile",
            "Formen, Grössen und Farben stehen über der Seite, solange das Werkzeug gewählt ist.",
        ),
        (
            false,
            "In einem Fenster",
            "Das Fenster öffnet sich am Knopf und schliesst sich, sobald du gewählt hast.",
        ),
    ]
    .map(|(row, label, help)| Answer {
        value: row,
        label,
        help,
        shown: with(s, |s| s.set_tool_row(row)),
    });
    let mut row = s.tool_row();
    let changed = answers(ui, th, Part::Options, &mut row, &options);
    if changed {
        s.set_tool_row(row);
    }
    changed
}

/// Paper of new notebooks: template, spacing, line and paper color beside a close-up of the sheet.
pub(super) fn new_paper(ui: &mut egui::Ui, th: &Theme, s: &mut Settings) {
    use crate::paper_picker::{basics, closeup, lines, paper_colors};
    let mut look = s.paper_of_new(s.new_notes_endless);
    let before = look.clone();
    let room = ui.available_width();
    let beside = room >= 640.0;
    let gap = 20.0;
    let left = if beside { (room - gap) * 0.5 } else { room };
    let controls = |ui: &mut egui::Ui, look: &mut PaperLook| {
        ui.set_width(left);
        // Room for the frame around the chosen sample.
        ui.add_space(4.0);
        let tile = ((left - 3.0 * 12.0 - 6.0) / 4.0).min(112.0);
        basics(ui, th, look, [420.0, 420.0], tile);
        lines(ui, th, look, [595.0, 842.0]);
        ui.add_space(10.0);
        paper_colors(ui, th, look);
    };
    if beside {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let height = ui
                .vertical(|ui| controls(ui, &mut look))
                .response
                .rect
                .height();
            closeup(ui, th, &look, vec2(room - left - gap, height.max(240.0)));
        });
    } else {
        controls(ui, &mut look);
        ui.add_space(12.0);
        closeup(ui, th, &look, vec2(room, 150.0));
    }
    if look != before {
        s.new_paper = Some(look);
        // A paper chosen here counts, not the one of the last notebook.
        s.new_notes_like_last = false;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Layout,
    Options,
    Switching,
    Sections,
    Notebooks,
    Paper,
    Look,
    Pen,
}

impl Step {
    fn title(self) -> &'static str {
        match self {
            Step::Layout => "Wo sind die Werkzeuge?",
            Step::Options => "Du wählst ein Werkzeug: Wo erscheinen seine Optionen?",
            Step::Switching => "Wie wechselst du zu einem anderen Heft?",
            Step::Sections => "Wo stehen Zeichnen, Einfügen, Seite und Lernen?",
            Step::Notebooks => "Wie sind neue Hefte aufgeteilt?",
            Step::Paper => "Welches Papier haben neue Hefte?",
            Step::Look => "Wie soll Kritzl aussehen?",
            Step::Pen => "Womit zeichnest du?",
        }
    }
}

pub(super) struct Setup {
    draft: Settings,
    step: Step,
    pub(super) error: Option<String>,
}

impl Setup {
    pub(super) fn new(settings: &Settings) -> Self {
        Self {
            draft: settings.clone(),
            step: Step::Layout,
            error: None,
        }
    }

    /// The questions that make sense with the answers so far.
    fn steps(&self) -> Vec<Step> {
        [
            Step::Layout,
            Step::Options,
            Step::Switching,
            Step::Sections,
            Step::Notebooks,
            Step::Paper,
            Step::Look,
            Step::Pen,
        ]
        .into_iter()
        // The classic layout has no sections of the ribbon.
        .filter(|step| *step != Step::Sections || self.draft.layout() != Layout::Classic)
        .collect()
    }

    /// `top`: height of the title bar above the guide.
    fn ui(&mut self, ctx: &egui::Context, th: &Theme, top: f32) -> Option<bool> {
        let width = (ctx.content_rect().width() - 64.0).clamp(220.0, 1240.0);
        // The dialog is centered, so the title bar costs its height above and below.
        let height = (ctx.content_rect().height() - 210.0 - top).max(100.0);
        let steps = self.steps();
        let at = steps.iter().position(|s| *s == self.step).unwrap_or(0);
        let mut action = None;
        material::card(ctx, th, egui::Id::unique("quick_setup"), width, |ui| {
            material::card_title(ui, th, self.step.title(), None);
            // Progress: one dash per question.
            let (bar, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 4.0), egui::Sense::hover());
            let gap = 4.0;
            let w = (bar.width() + gap) / steps.len() as f32 - gap;
            for i in 0..steps.len() {
                let dash = Rect::from_min_size(
                    pos2(bar.left() + i as f32 * (w + gap), bar.top()),
                    vec2(w, 4.0),
                );
                ui.painter()
                    .rect_filled(dash, 2.0, if i <= at { th.acc } else { th.line2 });
            }
            ui.add_space(14.0);
            crate::wheel_scroll::vertical(
                ui,
                "quick_setup_options",
                egui::ScrollArea::vertical()
                    .min_scrolled_height(height)
                    .max_height(height),
                |ui| {
                    self.question(ui, th);
                    if let Some(error) = &self.error {
                        ui.colored_label(th.err, i18n::trs(error.clone()));
                    }
                },
            );
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                if at > 0 && widgets::chip(ui, th, false, "Zurück").clicked() {
                    self.step = steps[at - 1];
                }
                match steps.get(at + 1) {
                    Some(next) => {
                        if widgets::chip(ui, th, true, "Weiter").clicked() {
                            self.step = *next;
                        }
                    }
                    None => {
                        if widgets::chip(ui, th, true, "Fertig").clicked() {
                            action = Some(true);
                        }
                    }
                }
                if widgets::chip(ui, th, false, "Abbrechen").clicked() {
                    action = Some(false);
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(i18n::t(
                        "Alles lässt sich später in den Einstellungen ändern.",
                    ))
                    .color(th.muted),
                );
            });
        });
        action
    }

    fn question(&mut self, ui: &mut egui::Ui, th: &Theme) {
        let s = &mut self.draft;
        match self.step {
            Step::Layout => {
                layout_answers(ui, th, s);
            }
            Step::Options => {
                options_answers(ui, th, s);
            }
            Step::Switching => {
                switching_answers(ui, th, s);
            }
            Step::Sections => {
                sections_answers(ui, th, s);
            }
            Step::Notebooks => {
                // Pages or canvas and how to move on them, in one choice.
                let mut kind = match (s.new_notes_endless, s.endless_canvas_mode) {
                    (true, CanvasMode::OneNote) => 2,
                    (true, CanvasMode::Free) => 3,
                    _ => u8::from(s.page_view == "scroll"),
                };
                let options = [
                    (0, "Seiten zum Blättern", Mock::Flip),
                    (1, "Seiten zum Scrollen", Mock::Scroll),
                    (2, "Endlos nach rechts und unten", Mock::Bounded),
                    (3, "Endlos in alle Richtungen", Mock::Free),
                ];
                if tiles_wide(ui, th, &mut kind, &options, 190.0) {
                    s.new_notes_endless = kind >= 2;
                    match kind {
                        0 => s.page_view = "flip".into(),
                        1 => s.page_view = "scroll".into(),
                        2 => s.endless_canvas_mode = CanvasMode::OneNote,
                        _ => s.endless_canvas_mode = CanvasMode::Free,
                    }
                }
            }
            Step::Paper => new_paper(ui, th, s),
            Step::Look => settings_ui::section(ui, "Aussehen", th, |c| {
                use crate::theme::ThemeStyle;
                c.stacked("Farbschema", None, |ui| {
                    tiles(
                        ui,
                        th,
                        &mut s.dark_mode,
                        &[
                            (0, "Wie das System", Mock::ThemeSystem),
                            (1, "Hell", Mock::ThemeLight),
                            (2, "Dunkel", Mock::ThemeDark),
                        ],
                    );
                });
                c.stacked("Design-Stil", None, |ui| {
                    let mut style = ThemeStyle::parse(s.ui_theme());
                    let options: Vec<_> = ThemeStyle::ALL
                        .into_iter()
                        .map(|item| (item, item.label(), Mock::Style(item)))
                        .collect();
                    if tiles(ui, th, &mut style, &options) {
                        s.ui_theme = style.setting_value().to_string();
                    }
                });
                c.stacked("Leistenstil", Some(settings_ui::BAR_STYLE_NOTE), |ui| {
                    tiles(
                        ui,
                        th,
                        &mut s.tool_row_modern,
                        &[
                            (false, "Flach", Mock::Bars(false)),
                            (true, "Kacheln", Mock::Bars(true)),
                        ],
                    );
                });
            }),
            Step::Pen => settings_ui::section(ui, "Stift und Finger", th, |c| {
                c.switch(
                    &mut s.stylus_only,
                    "Nur mit dem Stift zeichnen",
                    Some("Finger verschieben die Seite. Ausgeschaltet zeichnest du auch mit Maus oder Finger."),
                );
                c.switch(&mut s.show_favorites, "Gespeicherte Stifte anzeigen", None);
            }),
        }
    }
}

impl App {
    pub(super) fn setup_ui(&mut self, ctx: &egui::Context, th: &Theme) {
        let Some(mut setup) = self.setup.take() else {
            return;
        };
        let top = if crate::title_bar::shown(ctx, &self.cfg.settings) {
            crate::notebook_tabs::HEAD_HEIGHT
        } else {
            0.0
        };
        match setup.ui(ctx, th, top) {
            Some(true) => {
                let before = std::mem::replace(&mut self.cfg.settings, setup.draft.clone());
                let completed = self.cfg.setup_completed;
                self.cfg.setup_completed = true;
                if let Err(error) = self.cfg.save() {
                    self.cfg.settings = before;
                    self.cfg.setup_completed = completed;
                    setup.error = Some(error);
                    self.setup = Some(setup);
                    return;
                }
                self.apply_prediction();
                if let Some(editor) = &mut self.editor {
                    editor.apply_settings_options(&before, &self.cfg.settings);
                }
                ctx.request_repaint();
            }
            Some(false) => {
                // First-run cancellation is remembered only after a successful save.
                let completed = self.cfg.setup_completed;
                self.cfg.setup_completed = true;
                if let Err(error) = self.cfg.save() {
                    self.cfg.setup_completed = completed;
                    setup.error = Some(error);
                    self.setup = Some(setup);
                }
            }
            None => self.setup = Some(setup),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "explicit GPU snapshot check"]
    fn guide_snapshots() {
        for (name, layout, step, width, height, th) in [
            (
                "1-anordnung",
                Layout::Ribbon,
                Step::Layout,
                1280.0,
                768.0,
                Theme::LIGHT,
            ),
            (
                "2-optionen",
                Layout::Ribbon,
                Step::Options,
                1280.0,
                768.0,
                Theme::LIGHT,
            ),
            (
                "3-hefte",
                Layout::Ribbon,
                Step::Switching,
                1280.0,
                768.0,
                Theme::LIGHT,
            ),
            (
                "3-hefte-klassisch",
                Layout::Classic,
                Step::Switching,
                1280.0,
                768.0,
                Theme::DARK,
            ),
            (
                "3-hefte-schwebend",
                Layout::Simplified,
                Step::Switching,
                1280.0,
                768.0,
                Theme::LIGHT,
            ),
            (
                "3b-reiter",
                Layout::Simplified,
                Step::Sections,
                1280.0,
                768.0,
                Theme::LIGHT,
            ),
            (
                "4-neue-hefte",
                Layout::Ribbon,
                Step::Notebooks,
                1280.0,
                768.0,
                Theme::DARK,
            ),
            (
                "4b-papier",
                Layout::Ribbon,
                Step::Paper,
                1280.0,
                768.0,
                Theme::LIGHT,
            ),
            (
                "telefon-papier",
                Layout::Ribbon,
                Step::Paper,
                384.0,
                768.0,
                Theme::DARK,
            ),
            (
                "5-aussehen",
                Layout::Ribbon,
                Step::Look,
                1280.0,
                768.0,
                Theme::LIGHT,
            ),
            (
                "6-stift",
                Layout::Ribbon,
                Step::Pen,
                1280.0,
                768.0,
                Theme::LIGHT,
            ),
            (
                "telefon",
                Layout::Classic,
                Step::Layout,
                384.0,
                768.0,
                Theme::LIGHT,
            ),
        ] {
            let ctx = egui::Context::default();
            theme::install_fonts(&ctx);
            let mut settings = Settings::default();
            settings.set_layout(layout);
            if name == "3-hefte-klassisch" {
                settings.set_switching(Switching::Hidden);
            }
            if name == "4b-papier" {
                settings.new_paper = Some(
                    PaperLook {
                        line: Some(0x7FA8E0),
                        ..Default::default()
                    }
                    .with_mm(8.0),
                );
            }
            let mut setup = Setup::new(&settings);
            setup.step = step;
            for frame in 0..3 {
                let mut output = ctx.run_ui(crate::qa_render::input(width, height, frame), |_| {
                    th.apply(&ctx);
                    // As in the app: under Kritzl's title bar on the PC, without one on the phone.
                    let phone = width < 500.0;
                    let top = crate::notebook_tabs::HEAD_HEIGHT;
                    setup.ui(&ctx, &th, if phone { 0.0 } else { top });
                    if !phone {
                        crate::title_bar::bar_over_dialog(&ctx, &th);
                    }
                });
                if frame == 2 {
                    crate::qa_render::save(&ctx, output, width, height, &format!("setup-{name}"));
                } else {
                    crate::qa_render::upload(&mut output);
                    output.drop_without_applying_deltas();
                }
            }
        }
    }

    #[test]
    fn first_run_state_survives_saving_and_preserves_existing_installations() {
        let mut fresh = Config::from_json(serde_json::Value::Null);
        assert!(!fresh.setup_completed);
        assert!(!Config::from_json(fresh.json()).setup_completed);
        fresh.setup_completed = true;
        assert!(Config::from_json(fresh.json()).setup_completed);
        let old = Config::from_json(serde_json::json!({
            "root": "example",
            "settings": {"oneNoteLayout": false, "smoothing": 2},
            "futureConfig": 42
        }));
        assert!(old.setup_completed);
        assert!(!old.settings.one_note_layout);
        assert_eq!(old.json()["futureConfig"], 42);
    }

    /// The guide starts from the current settings, asks only what fits and writes nothing before "Fertig".
    #[test]
    fn the_guide_starts_from_the_current_settings_and_skips_what_does_not_apply() {
        let mut settings = Settings::default();
        settings.set_layout(Layout::Classic);
        settings.set_switching(Switching::Folder);
        let original = settings.clone();
        let mut setup = Setup::new(&settings);
        assert_eq!(setup.draft, original);
        assert!(!setup.steps().contains(&Step::Sections));
        setup.draft.set_layout(Layout::Simplified);
        assert!(setup.steps().contains(&Step::Sections));
        assert_eq!(setup.draft.section_tabs(), SectionTabs::Center);
        assert_eq!(setup.draft.switching(), Switching::Folder);
        assert_eq!(settings, original);
    }

    #[test]
    fn guide_renders_every_step_in_desktop_tablet_and_phone_windows() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        for size in [
            vec2(1200.0, 800.0),
            vec2(834.0, 1194.0),
            vec2(500.0, 500.0),
            vec2(360.0, 720.0),
        ] {
            let mut setup = Setup::new(&Settings::default());
            for step in setup.steps() {
                setup.step = step;
                let output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), size)),
                        ..Default::default()
                    },
                    |_| {
                        assert_eq!(setup.ui(&ctx, &Theme::LIGHT, 0.0), None);
                    },
                );
                assert!(!output.shapes.is_empty());
                output.drop_without_applying_deltas();
            }
        }
    }
}
