//! Header bar of the OneNote view, concept A from the prototype
//! (`docs/referenzen/Wunschlayout_Mocku_zum_testen/Prototyp_Oberflaeche.html`):
//! the subject on the left, next to it the storage location's notebooks as pills, subfolders as tab groups,
//! the ribbon sections on the right. If not all tabs fit, `▾` collects the rest as in OneNote;
//! the active tab always stays visible and replaces the last one.
//! Inactive notebooks remember page and view (`NotebookTabs`).
use super::*;
use crate::editor::{NotebookView, Ribbon};
use crate::new_menu::{New, NewMenu, plus_menu};
use crate::theme::AppMenu;
use kritzl_core::settings::{Layout, SectionTabs, Switching};

/// Inputs in a tab's menu: new name and name of a new group.
pub(super) struct TabEdit {
    path: PathBuf,
    name: String,
    group: String,
}

impl TabEdit {
    /// The inputs of the menu of the tab at `path`, fresh if the menu was last open on another tab.
    pub(super) fn of<'a>(
        slot: &'a mut Option<TabEdit>,
        path: &Path,
        title: &str,
    ) -> &'a mut TabEdit {
        if slot.as_ref().is_none_or(|edit| edit.path != path) {
            *slot = Some(TabEdit {
                path: path.to_path_buf(),
                name: title.to_owned(),
                group: String::new(),
            });
        }
        slot.as_mut().expect("just set")
    }

    pub(super) fn name_mut(&mut self) -> &mut String {
        &mut self.name
    }
}

/// What the name and color rows at the top of a tab menu want.
pub(super) enum NameOrColor {
    Rename(String),
    /// `None`: back to the automatic color from the notebook's ID.
    Color(Option<u32>),
}

/// Name field and color swatches of a tab menu, in the header bar's and the classic view's tab menu alike. `color`
/// is the notebook's own tab color (`None` = automatic).
pub(super) fn name_and_color_rows(
    ui: &mut egui::Ui,
    th: &Theme,
    icons: &mut crate::icons::Icons,
    name: &mut String,
    title: &str,
    color: Option<u32>,
) -> Option<NameOrColor> {
    use crate::editor::{menu_caption, menu_choice};
    use crate::widgets;
    let mut act = None;
    menu_caption(ui, th, "Name");
    widgets::row(ui, |ui| {
        ui.add_space(4.0);
        let renamed = name.trim() != title && !name.trim().is_empty();
        let field = widgets::text_field(ui, th, name, "Name", 160.0);
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (widgets::button(
            ui,
            th,
            icons,
            widgets::Kind::Secondary,
            None,
            "Übernehmen",
            renamed,
        )
        .clicked()
            || enter)
            && renamed
        {
            act = Some(NameOrColor::Rename(name.clone()));
        }
    });
    ui.add_space(4.0);
    menu_caption(ui, th, "Farbe");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.add_space(4.0);
        for value in TAB_COLORS {
            let (r, response) = ui.allocate_exact_size(vec2(34.0, 34.0), egui::Sense::click());
            let p = ui.painter();
            p.circle_filled(r.center(), 11.0, rgb(value));
            p.circle_stroke(r.center(), 11.0, Stroke::new(0.5, th.line2));
            if color == Some(value) {
                p.circle_stroke(r.center(), 13.5, Stroke::new(2.5, th.acc));
            } else if response.hovered() {
                p.circle_stroke(r.center(), 13.0, Stroke::new(1.5, th.line2));
            }
            if response.clicked() {
                act = Some(NameOrColor::Color(Some(value)));
            }
        }
    });
    if menu_choice(ui, icons, th, "Automatische Farbe", color.is_none()).clicked()
        && color.is_some()
    {
        act = Some(NameOrColor::Color(None));
    }
    act
}
use eframe::egui::Pos2;

/// Height of the header bar (also of the own title bar, `title_bar`).
pub(crate) const HEAD_HEIGHT: f32 = if cfg!(target_os = "android") {
    48.0
} else {
    40.0
};
const PILL_H: f32 = 28.0;
const TAB_TEXT_MAX: f32 = 150.0;
const UTIL_W: f32 = 30.0;
/// Below this width the header shrinks: subject only as an icon, sections as a dropdown.
const TINY: f32 = 640.0;
/// Muted tab colors, fixed per notebook from its ID.
pub(super) const TAB_COLORS: [u32; 12] = [
    0x6A3FA0, 0x7A5A3C, 0x5B7A2E, 0x46695F, 0x0E5C4A, 0xA22B2F, 0x1B57A5, 0x8F6A00, 0x2F7D33,
    0x7C1FA8, 0x0F6E78, 0xB4478A,
];

#[derive(Default)]
pub(super) struct NotebookTabs {
    tabs: Vec<Tab>,
}

struct Tab {
    location: Option<PathBuf>,
    path: PathBuf,
    view: NotebookView,
}

impl NotebookTabs {
    pub fn remember(&mut self, location: Option<&Path>, editor: &Editor) {
        let Some(path) = &editor.path else { return };
        let next = Tab {
            location: location.map(Path::to_path_buf),
            path: path.clone(),
            view: editor.notebook_view(),
        };
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.location.as_deref() == location && &tab.path == path)
        {
            *tab = next;
        } else {
            self.tabs.push(next);
        }
    }

    /// A renamed file keeps its remembered view.
    pub fn moved(&mut self, from: &Path, to: &Path) {
        for tab in &mut self.tabs {
            if tab.path == from {
                tab.path = to.to_path_buf();
            }
        }
    }

    pub fn forget(&mut self, path: &Path) {
        self.tabs.retain(|tab| tab.path != path);
    }

    pub fn view(&self, location: Option<&Path>, path: &Path) -> Option<&NotebookView> {
        self.tabs
            .iter()
            .find(|tab| tab.location.as_deref() == location && tab.path == path)
            .map(|tab| &tab.view)
    }
}

/// Tab color of a notebook: custom color from `doc.json`, otherwise fixed from the ID.
/// Free file name for a notebook titled `title` in folder `dir` (rule in the core). `current` is the
/// notebook's own file when renaming and does not count as taken.
pub(super) fn free_notebook_name(dir: &Path, title: &str, current: Option<&Path>) -> String {
    let taken = taken_names(dir, current);
    kritzl_core::library::notebook_file_name(title, |name| taken.contains(&name.to_lowercase()))
}

/// Names of the files in `dir` in lowercase, without that of `current`.
pub(super) fn taken_names(dir: &Path, current: Option<&Path>) -> std::collections::HashSet<String> {
    let own = current
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().to_lowercase());
    crate::host::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_lowercase())
                .filter(|n| Some(n) != own.as_ref())
                .collect()
        })
        .unwrap_or_default()
}

/// See [`App::names_files_by_title`].
pub(super) fn names_files_by_title(cfg: &Config) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        cfg.settings.file_names_from_titles && cfg.locations.active.is_some()
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = cfg;
        false
    }
}

pub(super) fn notebook_color(meta: &DocMeta) -> Color32 {
    kritzl_core::library::tab_color(meta).map_or_else(|| tab_color(&meta.id), rgb)
}

fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Fixed color of a notebook from its ID.
pub(super) fn tab_color(id: &str) -> Color32 {
    let hash = id.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    let v = TAB_COLORS[hash as usize % TAB_COLORS.len()];
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Corner of the pills in the header bar (tabs, sections, buttons): rounded rectangles like the ribbon's buttons, not
/// full capsules (look "H4", user choice 2026-12-12).
const PILL_R: u8 = 9;

/// Fill of the open notebook's tab: its color, lightly over the header (look "H4": a tinted pill instead of a solid
/// one, with the full-width line in the same color below).
fn tab_tint(th: &Theme, color: Color32) -> Color32 {
    th.head
        .lerp_to_gamma(color, if th.dark { 0.34 } else { 0.2 })
}

/// Text on [`tab_tint`]: the ink, drawn a little toward the notebook color.
fn tab_text(th: &Theme, color: Color32) -> Color32 {
    th.ink.lerp_to_gamma(color, if th.dark { 0.3 } else { 0.4 })
}

/// Visible tabs: as many as fit in `avail`. The active tab replaces the last one if it would otherwise be missing.
pub(super) fn fit_tabs(widths: &[f32], active: Option<usize>, avail: f32) -> Vec<usize> {
    let mut used = 0.0;
    let mut shown = Vec::new();
    for (i, w) in widths.iter().enumerate() {
        if used + w > avail {
            break;
        }
        used += w;
        shown.push(i);
    }
    if shown.is_empty() && !widths.is_empty() {
        shown.push(active.unwrap_or(0));
        return shown;
    }
    if let Some(a) = active
        && a < widths.len()
        && !shown.contains(&a)
    {
        while !shown.is_empty() && shown.iter().map(|&i| widths[i]).sum::<f32>() + widths[a] > avail
        {
            shown.pop();
        }
        shown.push(a);
    }
    shown
}

pub(super) enum HeadAction {
    Open(PathBuf),
    Rename(PathBuf, String),
    Color(PathBuf, Option<u32>),
    Move(PathBuf, String),
    Trash(PathBuf, String),
    TogglePin(String),
    /// Tab menu "Tabs sortieren": the tabs of the shown group by this order (stored as the own order).
    SortTabs(kritzl_core::library_sort::SortOrder),
    Group(String),
    Library,
    /// The tabs of the opened notebooks, shown in this header.
    OpenTabs(crate::classic_tabs::ClassicTabAction),
    New(New),
    Ribbon(Ribbon),
    /// Undo (false) or redo (true) in the open notebook, from the header of the navigation layout or the simplified
    /// header.
    History(bool),
    /// Simplified header: open the search of the notebook.
    Search,
    /// Simplified header: open the settings.
    Settings,
    /// Simplified header: full view on (`true`) or off.
    FullView(bool),
    /// An editor command from the simplified header (share menu, second notebook …).
    Editor(super::EdAction),
    #[cfg(not(target_arch = "wasm32"))]
    Locations,
    #[cfg(not(target_arch = "wasm32"))]
    SelectLocation(Option<String>),
}

/// `text` shortened with "…" to `max` points, and its width. It measures exactly the text that is painted: names go
/// in as they are shown (translated by the caller where Kritzl gave the name).
pub(super) fn truncate(ui: &egui::Ui, text: &str, max: f32, size: f32) -> (String, f32) {
    let width = |t: &str| {
        ui.painter()
            .layout_no_wrap(t.to_owned(), font(size, W::Semi), Color32::WHITE)
            .size()
            .x
    };
    let full = width(text);
    if full <= max {
        return (text.into(), full);
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.len() > 1 {
        chars.pop();
        let t: String = chars.iter().collect::<String>() + "…";
        let w = width(&t);
        if w <= max {
            return (t, w);
        }
    }
    ("…".into(), width("…"))
}

/// Small notebook as in the concept image: colored cover with rings.
pub(crate) fn paint_notebook(p: &egui::Painter, center: Pos2, color: Color32) {
    let r = Rect::from_center_size(center + vec2(1.0, 0.0), vec2(14.0, 19.0));
    p.rect_filled(r, CornerRadius::same(3), color);
    p.rect_filled(
        Rect::from_min_max(
            pos2(r.right() - 4.0, r.top()),
            pos2(r.right() - 2.5, r.bottom()),
        ),
        CornerRadius::ZERO,
        Color32::from_black_alpha(45),
    );
    p.rect_filled(
        Rect::from_min_size(r.min + vec2(3.0, 3.5), vec2(5.0, 3.5)),
        CornerRadius::same(1),
        Color32::from_white_alpha(190),
    );
    for i in 0..4 {
        let y = r.top() + 3.5 + i as f32 * 4.0;
        p.line_segment(
            [pos2(r.left() - 2.0, y), pos2(r.left() + 1.5, y)],
            Stroke::new(1.4, Color32::from_rgb(20, 22, 26)),
        );
    }
}

impl App {
    pub(super) fn notebook_tabs_ui(&mut self, ui: &mut egui::Ui, th: &Theme) -> egui::Ui {
        if let Some(ed) = &self.editor
            && let Some(path) = &ed.path
        {
            if self.notebook_tabs.view(self.lib.data_dir(), path).is_none() {
                self.notebook_tabs.remember(self.lib.data_dir(), ed);
            }
            // The tabs follow the folder of the open notebook as soon as another notebook is open.
            if self.tab_synced.as_deref() != Some(path.as_path()) {
                self.tab_synced = Some(path.clone());
                self.tab_group = ed.file.meta.folder.clone();
            }
        }
        if let (Some(note), Some(folder)) = (&self.note, self.note_folder())
            && self.tab_synced.as_deref() != Some(note.path.as_path())
        {
            self.tab_synced = Some(note.path.clone());
            self.tab_group = folder;
        }
        let rect = ui.max_rect();
        let full = Rect::from_min_size(rect.min, vec2(rect.width(), HEAD_HEIGHT));
        ui.painter().rect_filled(full, 0.0, th.head);
        // Own window frame: the header is the title bar (window buttons on the right, empty space moves the window);
        // subject and tabs get the rest. The subject picker sits at the left edge and leads back to the library; the
        // Kritzl logo stands there only when there is a single subject (see `head_row`).
        let mut bar = full;
        if crate::title_bar::shown(ui.ctx(), &self.cfg.settings) {
            crate::title_bar::drag_area(ui, full);
            let right = crate::title_bar::caption_buttons(ui, full, th);
            bar = Rect::from_min_max(full.min, pos2(right, full.bottom()));
        }
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("notebook_head")
                .max_rect(bar),
        );
        row.set_clip_rect(ui.clip_rect().intersect(bar));
        if self.settings_open || self.location_dialog_open() {
            row.disable();
        }
        // While drawing and moving, the header accepts nothing but stays equally bright (no graying out).
        let drawing = self.editor.as_ref().is_some_and(Editor::drawing);
        let action = self.head_row(&mut row, bar, th).filter(|_| !drawing);
        match action {
            Some(HeadAction::Open(path)) => self.open(&path),
            Some(HeadAction::Group(folder)) => {
                let (tabs, _) = self.lib.tab_model(&folder);
                // Opening a group shows its first notebook; an empty group shows its library list.
                if let Some(first) = tabs.first() {
                    self.open(&first.path);
                } else {
                    self.close_editor();
                    if !self.document_open() {
                        self.lib.browse_folder(&folder);
                    }
                }
            }
            Some(HeadAction::Rename(path, title)) => self.rename_notebook(&path, &title),
            Some(HeadAction::Color(path, color)) => {
                self.edit_notebook_meta(&path, |meta, now| {
                    Ok(kritzl_core::library::set_tab_color(meta, color, now))
                });
            }
            Some(HeadAction::Trash(path, id)) => {
                if let Err(error) = self.trash_tab(&path, &id) {
                    self.toast(error);
                }
            }
            Some(HeadAction::TogglePin(id)) => {
                kritzl_core::tab_groups::toggle_pinned(&mut self.cfg.settings.pinned_tabs, &id);
                self.navigation.reorder();
                if let Err(error) = self.cfg.save() {
                    self.toast(error);
                }
            }
            Some(HeadAction::SortTabs(order)) => self.sort_tabs(order),
            Some(HeadAction::Move(path, folder)) => {
                let folder = kritzl_core::library::normalize_folder(&folder);
                let changed = self.edit_notebook_meta(&path, |meta, now| {
                    Ok(kritzl_core::library::move_to_folder(meta, &folder, now))
                });
                if changed && self.open_path() == Some(path.as_path()) {
                    self.tab_group = folder;
                }
            }
            Some(HeadAction::Library) => self.leave_document(),
            Some(HeadAction::OpenTabs(action)) => {
                let ctx = ui.ctx().clone();
                self.apply_classic_tab_action(&ctx, action);
            }
            Some(HeadAction::New(new)) => {
                let ctx = ui.ctx().clone();
                let folder = self.tab_group.clone();
                self.create(&ctx, new, &folder, true);
            }
            Some(HeadAction::History(redo)) => {
                if let Some(ed) = &mut self.editor {
                    ed.history_step(redo);
                }
            }
            Some(HeadAction::Search) => {
                if let Some(ed) = &mut self.editor {
                    ed.begin_search();
                }
            }
            Some(HeadAction::Settings) => self.settings_open = true,
            Some(HeadAction::FullView(on)) => {
                let ctx = ui.ctx().clone();
                self.set_full_view(&ctx, on);
            }
            Some(HeadAction::Editor(action)) => {
                self.pending_editor_action = Some(action);
            }
            Some(HeadAction::Ribbon(ribbon)) => {
                self.ribbon = ribbon;
                if let Some(ed) = &mut self.editor {
                    ed.ribbon = ribbon;
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Some(HeadAction::Locations) => self.locations_ui.open = true,
            #[cfg(not(target_arch = "wasm32"))]
            Some(HeadAction::SelectLocation(id)) => {
                let ctx = ui.ctx().clone();
                self.select_location(&ctx, id);
            }
            None => {}
        }
        ui.new_child(
            egui::UiBuilder::new()
                .id_salt("notebook_tab_body")
                .max_rect(Rect::from_min_max(
                    pos2(rect.left(), full.bottom()),
                    rect.max,
                )),
        )
    }

    /// Sorts the tabs of the shown group once (`tabOrder`); tabs without known metadata keep their place at the end.
    fn sort_tabs(&mut self, order: kritzl_core::library_sort::SortOrder) {
        let (tabs, _) = self.lib.tab_model(&self.tab_group);
        let mut known: Vec<(&str, &kritzl_core::model::DocMeta)> = tabs
            .iter()
            .filter_map(|t| Some((t.id.as_str(), self.lib.meta_of(&t.path)?)))
            .collect();
        kritzl_core::library_sort::sort_notebooks(&mut known, order, |(_, meta)| (meta, true));
        let mut sorted: Vec<&str> = known.iter().map(|(id, _)| *id).collect();
        let rest: Vec<&str> = tabs
            .iter()
            .map(|t| t.id.as_str())
            .filter(|id| !sorted.contains(id))
            .collect();
        sorted.extend(rest);
        let next = kritzl_core::library::sort_tabs(&self.cfg.settings.tab_order, &sorted);
        if next != self.cfg.settings.tab_order {
            self.cfg.settings.tab_order = next;
            self.navigation.reorder();
            if let Err(error) = self.cfg.save() {
                self.toast(error);
            }
        }
    }

    /// The Kritzl logo in the title bar: close the notebook and show the library at its top level.
    pub(super) fn go_home(&mut self) {
        self.pending_subject_open = false;
        self.opening_in_ribbon = false;
        self.subject_switch_since = None;
        self.leave_document();
        if !self.document_open() {
            self.lib.browse_folder("");
        }
    }

    /// Section picker of a narrow header (the sections do not fit as tabs): one choice row per ribbon section, like
    /// the other app menus (docs/UI_STYLE.md).
    fn ribbon_pick_items(&mut self, ui: &mut egui::Ui, th: &Theme) -> Option<HeadAction> {
        let mut act = None;
        ui.set_width(crate::editor::menu_width(
            ui,
            Ribbon::ALL.iter().map(|r| (r.label(), "")),
        ));
        for ribbon in Ribbon::ALL {
            if crate::editor::menu_choice(
                ui,
                &mut self.icons,
                th,
                ribbon.label(),
                self.ribbon == ribbon,
            )
            .clicked()
            {
                act = Some(HeadAction::Ribbon(ribbon));
                ui.close();
            }
        }
        act
    }

    /// Tab menu: rename, color, move into a group (subfolder), new group, pin, trash. App menu rows, the text field
    /// and pill buttons of `widgets.rs`, swatches like the tool row (docs/UI_STYLE.md).
    fn tab_menu(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        tab: &crate::library::TabEntry,
    ) -> Option<HeadAction> {
        use crate::editor::{menu_caption, menu_choice, menu_row, menu_separator};
        use crate::widgets;
        if tab.placeholder {
            ui.label(
                egui::RichText::new(crate::i18n::t("Das Heft wird beim Öffnen geladen."))
                    .font(font(13.0, W::Medium))
                    .color(th.muted),
            );
            return None;
        }
        let open_here = self.opening.is_none() && self.open_path() == Some(tab.path.as_path());
        let folders = self.lib.all_folders();
        let edit = TabEdit::of(&mut self.tab_edit, &tab.path, &tab.title);
        let icons = &mut self.icons;
        let mut act = None;
        ui.set_width(280.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        // The open notebook's pages, to the side (user wish 2026-12-17): jump to one or add one.
        if open_here && let Some(ed) = self.editor.as_mut() {
            let count = ed.navigation_page_indices().1.len();
            let label = crate::i18n::trs(format!("Seiten ({count})"));
            let extra = crate::new_menu::Extra {
                unfolded: Some(false),
                ..Default::default()
            };
            let trigger = crate::new_menu::row(ui, th, icons, "r_side", &label, extra);
            let choice = egui::containers::menu::SubMenu::new()
                .show(ui, &trigger, |ui| ed.page_list_items(ui, th, icons))
                .and_then(|menu| menu.inner);
            if let Some(choice) = choice {
                ed.run_page_list_choice(choice);
                ui.close();
            }
            menu_separator(ui, th);
        }
        match name_and_color_rows(ui, th, icons, &mut edit.name, &tab.title, tab.color) {
            Some(NameOrColor::Rename(name)) => {
                act = Some(HeadAction::Rename(tab.path.clone(), name))
            }
            Some(NameOrColor::Color(color)) => {
                act = Some(HeadAction::Color(tab.path.clone(), color))
            }
            None => {}
        }
        menu_separator(ui, th);
        menu_caption(ui, th, "In Gruppe verschieben");
        let current = self.tab_group.clone();
        if menu_choice(ui, icons, th, "Oberste Ebene", current.is_empty()).clicked()
            && !current.is_empty()
        {
            act = Some(HeadAction::Move(tab.path.clone(), String::new()));
        }
        crate::wheel_scroll::vertical(
            ui,
            "notebook_tabs_list",
            egui::ScrollArea::vertical().max_height(180.0),
            |ui| {
                for folder in &folders {
                    if menu_choice(ui, icons, th, folder, *folder == current).clicked()
                        && *folder != current
                    {
                        act = Some(HeadAction::Move(tab.path.clone(), folder.clone()));
                    }
                }
            },
        );
        widgets::row(ui, |ui| {
            ui.add_space(4.0);
            let field = widgets::text_field(ui, th, &mut edit.group, "Neue Gruppe", 160.0);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let name = kritzl_core::library::normalize_folder(&edit.group);
            if widgets::button(
                ui,
                th,
                icons,
                widgets::Kind::Secondary,
                Some("m_add"),
                "Anlegen",
                !name.is_empty(),
            )
            .on_hover_text(crate::i18n::t(
                "Legt einen Unterordner an und verschiebt das Heft hinein",
            ))
            .clicked()
                || enter && !name.is_empty()
            {
                let folder = if current.is_empty() {
                    name
                } else {
                    format!("{current}/{name}")
                };
                act = Some(HeadAction::Move(tab.path.clone(), folder));
            }
        });
        menu_separator(ui, th);
        // Sorting writes the own order once; dragging a tab changes it afterwards (pinned tabs stay first).
        menu_caption(ui, th, "Tabs sortieren");
        {
            use kritzl_core::library_sort::{SortKey, SortOrder};
            for (label, key, ascending) in [
                ("Nach Name", SortKey::Name, true),
                ("Zuletzt geändert zuerst", SortKey::Modified, false),
                ("Zuletzt erstellt zuerst", SortKey::Created, false),
            ] {
                if menu_choice(ui, icons, th, label, false).clicked() {
                    act = Some(HeadAction::SortTabs(SortOrder { key, ascending }));
                }
            }
        }
        menu_separator(ui, th);
        let pinned = self.cfg.settings.pinned_tabs.iter().any(|p| p == &tab.id);
        let (pin_icon, pin_label) = if pinned {
            ("mi_LockOpen", "Tab lösen")
        } else {
            ("mi_Lock", "Tab anheften")
        };
        if menu_row(ui, icons, th, pin_icon, pin_label, "", true).clicked() {
            act = Some(HeadAction::TogglePin(tab.id.clone()));
        }
        if menu_row(ui, icons, th, "r_del", "In den Papierkorb", "", true).clicked() {
            act = Some(HeadAction::Trash(tab.path.clone(), tab.id.clone()));
        }
        if act.is_some() {
            self.tab_edit = None;
        }
        act
    }

    /// Neighboring openable notebook/note in the same Ribbon tab group before `id` is removed.
    fn ribbon_neighbor_after_trash(&self, id: &str) -> Option<PathBuf> {
        let (tabs, _) = self.lib.tab_model(&self.tab_group);
        let ordered = crate::notebook_navigation::ordered(
            tabs,
            &self.cfg.settings.tab_order,
            &self.cfg.settings.pinned_tabs,
        );
        let pos = ordered.iter().position(|t| t.id == id)?;
        ordered[pos + 1..]
            .iter()
            .chain(ordered[..pos].iter().rev())
            .find(|t| !t.placeholder)
            .map(|t| t.path.clone())
    }

    pub(super) fn trash_tab(&mut self, path: &Path, id: &str) -> Result<(), String> {
        let neighbor = if !self.open_tabs() {
            self.ribbon_neighbor_after_trash(id)
        } else {
            None
        };
        if self.note.as_ref().is_some_and(|note| note.path == path) {
            self.set_notebook_trashed(id, true)?;
            self.classic_tab_forget(path);
            self.retire_note();
            self.tab_synced = None;
            if !self.open_tabs() {
                if let Some(next) = neighbor.filter(|p| self.lib.meta_of(p).is_some()) {
                    self.opening_in_ribbon = true;
                    self.open(&next);
                    return Ok(());
                }
                if self.try_open_recent_in_location() {
                    return Ok(());
                }
            }
            self.lib.browse_folder(&self.tab_group);
            return Ok(());
        }
        let open = self
            .editor
            .as_mut()
            .filter(|editor| editor.path.as_deref() == Some(path));
        let was_open = open.is_some();
        if let Some(editor) = open {
            editor.release_pen_hold();
            editor.save()?;
            self.lib.update_cached_notebook_meta(&editor.file.meta);
        }
        if let Some(pdf) = self.alongside_pdfs.get_mut(path) {
            pdf.save()?;
        }
        self.set_notebook_trashed(id, true)?;
        self.alongside_pdfs.remove(path);
        self.alongside_saving.remove(path);
        self.notebook_tabs.forget(path);
        self.classic_tab_forget(path);
        self.fresh_quick.remove(id);
        if was_open {
            self.pen_router.cancel();
            if let Some(mut editor) = self.editor.take() {
                self.keep_copy(&mut editor);
            }
            self.tab_synced = None;
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.ablage_due = true;
            }
            if !self.open_tabs() {
                if let Some(next) = neighbor.filter(|p| self.lib.meta_of(p).is_some()) {
                    self.opening_in_ribbon = true;
                    self.open(&next);
                    return Ok(());
                }
                if self.try_open_recent_in_location() {
                    return Ok(());
                }
            }
            self.lib.browse_folder(&self.tab_group);
        }
        Ok(())
    }

    /// Renames a notebook. In a subject storage location the file is then named like the notebook too.
    pub(super) fn rename_notebook(&mut self, path: &Path, title: &str) {
        if markdown::is_markdown(path) {
            self.rename_note(path, title);
            return;
        }
        let changed = self.edit_notebook_meta(path, |meta, now| {
            kritzl_core::library::rename(meta, title, now)
        });
        if !changed || !self.names_files_by_title() {
            return;
        }
        let Some(dir) = path.parent() else { return };
        let target = dir.join(free_notebook_name(dir, title, Some(path)));
        if target == path {
            return;
        }
        if let Err(error) = crate::host::fs::rename(path, &target) {
            self.toast(format!("Datei konnte nicht umbenannt werden: {error}"));
            return;
        }
        if let Some(ed) = &mut self.editor {
            ed.moved(path, &target);
        }
        if let Some(pdf) = self.alongside_pdfs.remove(path) {
            self.alongside_pdfs.insert(target.clone(), pdf);
        }
        if self.alongside_saving.remove(path) {
            self.alongside_saving.insert(target.clone());
        }
        self.notebook_tabs.moved(path, &target);
        self.classic_tab_moved(path, &target);
        if self.tab_synced.as_deref() == Some(path) {
            self.tab_synced = Some(target);
        }
        self.lib.scan();
    }

    /// Notebooks in linked subject storage locations are named by their title. The existing `_data` folder keeps
    /// `<id>.kritzel`, because the Android sync recognizes notebooks there by that name.
    pub(super) fn names_files_by_title(&self) -> bool {
        names_files_by_title(&self.cfg)
    }

    /// Changes a notebook's metadata: directly in the open editor, otherwise in the file. Returns whether anything
    /// changed.
    pub(super) fn edit_notebook_meta(
        &mut self,
        path: &Path,
        edit: impl FnOnce(&mut DocMeta, i64) -> Result<bool, String>,
    ) -> bool {
        match self.change_notebook_meta(path, edit) {
            Ok(true) => {
                self.lib.scan();
                true
            }
            Ok(false) => false,
            Err(error) => {
                self.toast(error);
                false
            }
        }
    }

    /// Change and save a notebook's header even if it is currently open; without reloading the library.
    pub(super) fn change_notebook_meta(
        &mut self,
        path: &Path,
        edit: impl FnOnce(&mut DocMeta, i64) -> Result<bool, String>,
    ) -> Result<bool, String> {
        if markdown::is_markdown(path) {
            return self.change_note_meta(path, edit);
        }
        let now = now_ms();
        match self
            .editor
            .as_mut()
            .filter(|ed| ed.path.as_deref() == Some(path))
        {
            Some(ed) => edit(&mut ed.file.meta, now).and_then(|changed| {
                if changed {
                    ed.dirty = true;
                    ed.save()?;
                }
                Ok(changed)
            }),
            None => crate::host::read_notebook(path).and_then(|mut file| {
                let changed = edit(&mut file.meta, now)?;
                if changed {
                    crate::host::save_notebook(&file, path)?;
                }
                Ok(changed)
            }),
        }
    }

    /// Menu "Neu" for the level the tabs show.
    pub(super) fn new_menu(&self, hints: bool) -> NewMenu<'static> {
        NewMenu {
            endless: self.cfg.settings.new_notes_endless,
            folder: "",
            new_folder: Some("Neue Gruppe"),
            hints,
            quick: true,
        }
    }

    /// Menu behind the subject name: to the library, to another subject, then everything new.
    pub(super) fn subject_menu(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        menu: Option<NewMenu<'_>>,
    ) -> Option<HeadAction> {
        use crate::i18n::t;
        use crate::new_menu::{Extra, caption, row};
        let mut act = None;
        let icons = &mut self.icons;
        if row(
            ui,
            th,
            icons,
            "r_lib",
            t("Bibliothek öffnen"),
            Extra::default(),
        )
        .clicked()
        {
            act = Some(HeadAction::Library);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            caption(ui, th, t("Fach wechseln"));
            let active = self.cfg.locations.active.as_deref();
            let mut subjects = Vec::new();
            if self.cfg.root.is_some() {
                subjects.push((None, t("Hauptordner")));
            }
            for location in &self.cfg.locations.entries {
                subjects.push((Some(location.id.as_str()), location.name.as_str()));
            }
            for (id, name) in subjects {
                let extra = Extra {
                    on: active == id,
                    ..Default::default()
                };
                if row(ui, th, icons, "lib_folder", name, extra).clicked() {
                    act = Some(HeadAction::SelectLocation(id.map(str::to_owned)));
                }
            }
            let label = t("Fächer verwalten …");
            if row(ui, th, icons, "r_gear", label, Extra::default()).clicked() {
                act = Some(HeadAction::Locations);
            }
        }
        menu.and_then(|menu| menu.show(ui, th, icons))
            .map(HeadAction::New)
            .or(act)
    }

    /// More than one subject to choose from (the entries of [`Self::subject_menu`]). With a single one its name says
    /// nothing, and the header and the side list do without it (user wish 2026-12-30).
    pub(super) fn several_subjects(&self) -> bool {
        !cfg!(target_arch = "wasm32")
            && usize::from(self.cfg.root.is_some()) + self.cfg.locations.entries.len() > 1
    }

    /// Name of the storage location, otherwise the name of the existing Kritzl folder.
    pub(super) fn fach_name(&self) -> String {
        let root_name = self
            .cfg
            .root
            .as_ref()
            .and_then(|root| root.file_name())
            .map(|name| name.to_string_lossy().into_owned());
        #[cfg(not(target_arch = "wasm32"))]
        let fach_name = self
            .lib
            .location_name()
            .map(str::to_string)
            .or(root_name)
            .unwrap_or_else(|| "Kritzl".into());
        // In the browser the folder is named "browser" only internally.
        #[cfg(target_arch = "wasm32")]
        let fach_name = {
            let _ = root_name;
            String::from("Kritzl")
        };
        fach_name
    }

    /// Folder button of the header: folder, subject name (at most `max` wide), chevron and its menu.
    fn fach_button(
        &mut self,
        ui: &mut egui::Ui,
        x: f32,
        bar: Rect,
        th: &Theme,
        act: &mut Option<HeadAction>,
        max_name_w: f32,
    ) -> Rect {
        let tiny = bar.width() < TINY;
        let cy = bar.center().y;
        // ---------------- Subject
        let fach_name = self.fach_name();
        let (name, name_w) = truncate(ui, &fach_name, max_name_w, 13.0);
        let fach_w = if tiny {
            12.0 + 18.0 + 6.0 + 14.0 + 8.0
        } else {
            12.0 + 18.0 + 8.0 + name_w + 6.0 + 14.0 + 10.0
        };
        let fach = Rect::from_min_size(pos2(x, bar.top()), vec2(fach_w, bar.height()));
        let resp = ui.interact(fach, ui.scope_id().with("head_fach"), egui::Sense::click());
        let label = crate::i18n::t("Fach wechseln, Bibliothek, neues Heft");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        // A pen hover at the tablet's subject button could place the tooltip over the eraser.
        let resp = if cfg!(target_os = "android") {
            resp
        } else {
            resp.on_hover_text(label)
        };
        if resp.hovered() {
            ui.painter()
                .rect_filled(fach, CornerRadius::ZERO, th.hover());
        }
        // With the own title bar the subject shows a folder (as in the library), otherwise the drawn notebook.
        if crate::title_bar::shown(ui.ctx(), &self.cfg.settings) {
            self.icons.paint(
                ui.painter(),
                pos2(fach.left() + 21.0, cy),
                18.0,
                "lib_folder",
                th.muted,
            );
        } else {
            paint_notebook(ui.painter(), pos2(fach.left() + 21.0, cy), th.star);
        }
        if !tiny {
            ui.painter().text(
                pos2(fach.left() + 38.0, cy),
                Align2::LEFT_CENTER,
                name,
                font(13.0, W::Semi),
                th.ink,
            );
        }
        self.icons.paint(
            ui.painter(),
            pos2(fach.right() - 17.0, cy),
            14.0,
            "r_chev",
            th.ink.gamma_multiply(0.8),
        );
        let menu = self.new_menu(false);
        egui::Popup::menu(&resp)
            .app_menu()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                crate::new_menu::scrolling(ui, 270.0, |ui| {
                    if let Some(action) = self.subject_menu(ui, th, Some(menu)) {
                        *act = Some(action);
                        ui.close();
                    }
                });
            });
        fach
    }

    /// The button that shows or hides the navigation (sections and pages) at `left`. Returns its rectangle.
    fn navigation_toggle(&mut self, ui: &mut egui::Ui, left: f32, bar: Rect, th: &Theme) -> Rect {
        // Match the header height on Android so the toggle has a 48 dp touch target.
        let width = if cfg!(target_os = "android") {
            HEAD_HEIGHT
        } else {
            30.0
        };
        let toggle = Rect::from_min_size(pos2(left, bar.top()), vec2(width, bar.height()));
        let expanded = self.navigation.is_expanded();
        let label = crate::i18n::t(if expanded {
            "Navigation ausblenden"
        } else {
            "Navigation anzeigen"
        });
        let response = ui.interact(
            toggle,
            ui.scope_id().with("notebook_navigation_toggle"),
            egui::Sense::click(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), expanded, label)
        });
        let response = response.on_hover_text(label);
        if expanded || response.hovered() || response.has_focus() {
            ui.painter().rect_filled(
                toggle.shrink2(vec2(2.0, 4.0)),
                6.0,
                if expanded { th.accc } else { th.hover() },
            );
        }
        let center = toggle.center();
        let panel = Rect::from_center_size(center, vec2(16.0, 14.0));
        let stroke = Stroke::new(1.25, if expanded { th.acc } else { th.ink });
        ui.painter()
            .rect_stroke(panel, 3.0, stroke, egui::StrokeKind::Inside);
        ui.painter().line_segment(
            [
                pos2(panel.left() + 5.5, panel.top() + 1.0),
                pos2(panel.left() + 5.5, panel.bottom() - 1.0),
            ],
            stroke,
        );
        if response.clicked() && !self.editor.as_ref().is_some_and(Editor::drawing) {
            self.navigation.toggle();
        }
        toggle
    }

    fn ribbon_tab_width(&self, ui: &egui::Ui, ribbon: Ribbon) -> f32 {
        let on = self.ribbon == ribbon;
        let galley = ui.painter().layout_no_wrap(
            crate::i18n::tx(ribbon.label()),
            font(13.0, if on { W::Bold } else { W::Medium }),
            Color32::WHITE,
        );
        galley.size().x + 22.0
    }

    /// One section tab (Zeichnen, Einfügen, Seite, Lernen) in `r`: the chosen one a light pill, the others plain text.
    /// True when it was clicked.
    fn ribbon_tab(&mut self, ui: &mut egui::Ui, r: Rect, ribbon: Ribbon, th: &Theme) -> bool {
        self.ribbon_tab_styled(ui, r, ribbon, th, th.toolbar, th.hover())
    }

    /// [`Self::ribbon_tab`] with explicit pill colors, for the capsule of the simplified header.
    fn ribbon_tab_styled(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        ribbon: Ribbon,
        th: &Theme,
        active_fill: Color32,
        hover_fill: Color32,
    ) -> bool {
        let on = self.ribbon == ribbon;
        let galley = ui.painter().layout_no_wrap(
            crate::i18n::tx(ribbon.label()),
            font(13.0, if on { W::Bold } else { W::Medium }),
            th.ink,
        );
        let resp = ui.interact(
            r,
            ui.scope_id().with(("head_ribbon", ribbon)),
            egui::Sense::click(),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                true,
                on,
                crate::i18n::tx(ribbon.label()),
            )
        });
        let color = if on || resp.hovered() {
            th.ink
        } else {
            th.muted
        };
        // The chosen section is a light pill in the ribbon's color (look "H4"), the others plain text.
        let pill = Rect::from_center_size(r.center(), vec2(r.width() - 4.0, PILL_H));
        if on {
            ui.painter()
                .rect_filled(pill, CornerRadius::same(PILL_R), active_fill);
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(pill, CornerRadius::same(PILL_R), hover_fill);
        }
        ui.painter().galley(
            pos2(r.left() + 11.0, r.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        resp.clicked()
    }

    fn ribbon_picker_width(&self, ui: &egui::Ui) -> f32 {
        let label = self.ribbon.label();
        16.0 + ui
            .painter()
            .layout_no_wrap(crate::i18n::tx(label), font(13.0, W::Semi), Color32::WHITE)
            .size()
            .x
            + 20.0
    }

    /// Narrow windows: the chosen section with a menu of all sections, in `r`.
    fn ribbon_picker(&mut self, ui: &mut egui::Ui, r: Rect, th: &Theme) -> Option<HeadAction> {
        let label = self.ribbon.label();
        let cy = r.center().y;
        let resp = ui
            .interact(
                r,
                ui.scope_id().with("head_ribbon_pick"),
                egui::Sense::click(),
            )
            .on_hover_text(crate::i18n::t("Bereich wählen"));
        ui.painter().text(
            pos2(r.left() + 8.0, cy),
            Align2::LEFT_CENTER,
            crate::i18n::tx(label),
            font(13.0, W::Semi),
            th.ink,
        );
        self.icons.paint(
            ui.painter(),
            pos2(r.right() - 12.0, cy),
            12.0,
            "r_chev",
            th.ink,
        );
        egui::Popup::menu(&resp)
            .app_menu()
            .show(|ui| self.ribbon_pick_items(ui, th))
            .and_then(|inner| inner.inner)
    }

    /// Width of one header icon button; header-high buttons on the tablet give 48 dp touch targets.
    fn head_button_width() -> f32 {
        if cfg!(target_os = "android") {
            HEAD_HEIGHT
        } else {
            34.0
        }
    }

    /// Undo and redo buttons of the header at `x`, shared by the navigation header and the simplified header.
    /// Returns the x after them. `always` also draws them disabled when no editor is open.
    #[allow(clippy::too_many_arguments)]
    fn head_history_buttons(
        &mut self,
        ui: &mut egui::Ui,
        mut x: f32,
        bar: Rect,
        button_w: f32,
        th: &Theme,
        act: &mut Option<HeadAction>,
        always: bool,
    ) -> f32 {
        let (can_undo, can_redo) = match self.editor.as_ref() {
            Some(ed) => ed.history_enabled(),
            None if always => (false, false),
            None => return x,
        };
        for (redo, enabled, icon, tip) in [
            (false, can_undo, "r_undo", "Rückgängig"),
            (true, can_redo, "r_redo", "Wiederholen"),
        ] {
            let r = Rect::from_min_size(pos2(x, bar.top()), vec2(button_w, bar.height()));
            if self.head_icon(ui, r, icon, tip, enabled, th) {
                *act = Some(HeadAction::History(redo));
            }
            x = r.right();
        }
        x
    }

    /// Total width of the four ribbon section tabs in the header.
    fn ribbon_tabs_width(&self, ui: &egui::Ui) -> f32 {
        Ribbon::ALL
            .iter()
            .map(|r| self.ribbon_tab_width(ui, *r))
            .sum()
    }

    /// The four ribbon section tabs from `left`, plain or in the pill colors of the simplified capsule.
    fn ribbon_tabs_row(
        &mut self,
        ui: &mut egui::Ui,
        left: f32,
        bar: Rect,
        th: &Theme,
        styled: Option<(Color32, Color32)>,
    ) -> (f32, Option<HeadAction>) {
        let mut x = left;
        let mut act = None;
        for ribbon in Ribbon::ALL {
            let w = self.ribbon_tab_width(ui, ribbon);
            let r = Rect::from_min_size(pos2(x, bar.top()), vec2(w, bar.height()));
            let clicked = match styled {
                Some((active, hover)) => self.ribbon_tab_styled(ui, r, ribbon, th, active, hover),
                None => self.ribbon_tab(ui, r, ribbon, th),
            };
            if clicked {
                act = Some(HeadAction::Ribbon(ribbon));
            }
            x += w;
        }
        (x, act)
    }

    /// A plain icon button of header height; a disabled one is muted and ignores clicks.
    fn head_icon_response(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        icon: &'static str,
        tip: &'static str,
        enabled: bool,
        th: &Theme,
    ) -> egui::Response {
        let sense = if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let label = crate::i18n::t(tip);
        let resp = ui.interact(r, ui.scope_id().with(("head_icon", icon)), sense);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        let resp = if cfg!(target_os = "android") {
            resp
        } else {
            resp.on_hover_text(label)
        };
        if enabled && resp.hovered() {
            ui.painter()
                .rect_filled(r.shrink2(vec2(2.0, 4.0)), 6.0, th.hover());
        }
        let ink = if enabled {
            th.ink
        } else {
            th.muted.gamma_multiply(0.6)
        };
        self.icons.paint(ui.painter(), r.center(), 18.0, icon, ink);
        resp
    }

    /// A plain icon button of header height; true when clicked.
    fn head_icon(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        icon: &'static str,
        tip: &'static str,
        enabled: bool,
        th: &Theme,
    ) -> bool {
        // Drawn first: a disabled button stays visible, only muted.
        let resp = self.head_icon_response(ui, r, icon, tip, enabled, th);
        enabled && resp.clicked()
    }

    /// Display title of the open notebook or note for the simplified breadcrumb.
    fn open_title(&self) -> String {
        if let Some(ed) = &self.editor {
            ed.file.meta.title.clone()
        } else if let Some(note) = &self.note {
            note.title().to_owned()
        } else {
            String::new()
        }
    }

    /// Menu of the notebook title in the simplified header: the notebooks of this group.
    fn notebook_menu(&mut self, ui: &mut egui::Ui, th: &Theme) -> Option<HeadAction> {
        let mut act = None;
        let current = self
            .opening
            .as_ref()
            .map(|o| o.path.clone())
            .or_else(|| self.open_path().map(Path::to_path_buf));
        let (tabs, _) = self.lib.tab_model(&self.tab_group);
        if !tabs.is_empty() {
            crate::new_menu::caption(ui, th, crate::i18n::t("Notizbücher"));
            for tab in &tabs {
                let on = current.as_deref() == Some(tab.path.as_path());
                let extra = crate::new_menu::Extra {
                    on,
                    ..Default::default()
                };
                if crate::new_menu::row(ui, th, &mut self.icons, "g_bookClosed", &tab.title, extra)
                    .clicked()
                {
                    act = Some(HeadAction::Open(tab.path.clone()));
                    ui.close();
                }
            }
        }
        act
    }

    /// The header above a document, put together from parts the user chooses one by one (user wish 2026-12-30: "as
    /// modular as possible"): how to switch notebooks (`Switching`), where the sections of the ribbon sit
    /// (`section_tabs`) and where the tools are (`Layout`). It replaced three headers, of the ribbon, the
    /// side bar and the simplified layout, which each had only some of the parts.
    fn head_row(&mut self, ui: &mut egui::Ui, bar: Rect, th: &Theme) -> Option<HeadAction> {
        let mut act = None;
        let layout = self.cfg.settings.layout();
        let floating = layout == Layout::Simplified;
        let side_list = self.uses_notebook_navigation();
        let switching = match self.cfg.settings.switching() {
            // No side list here, for example in the full view: tabs, or the name with the floating tools.
            Switching::Sections if !side_list && !floating => Switching::Folder,
            // Android and the browser have no tabs of opened notebooks yet (docs/PLATFORM_DIFFERENCES.md).
            Switching::Open if !cfg!(any(windows, target_os = "linux")) => Switching::Hidden,
            other => other,
        };
        // ---------------- Left: back, side list, undo, folder
        let button_w = Self::head_button_width();
        let mut x = bar.left();
        if floating {
            let back = Rect::from_min_size(pos2(x + 6.0, bar.top()), vec2(button_w, bar.height()));
            if self.head_icon(ui, back, "m_back", "Zurück", true, th) {
                act = Some(HeadAction::Library);
            }
            x = back.right() + 4.0;
        }
        if side_list {
            let from = if floating { x } else { x + 6.0 };
            x = self.navigation_toggle(ui, from, bar, th).right() + 4.0;
            if layout == Layout::Ribbon {
                x = self.head_history_buttons(ui, x, bar, button_w, th, &mut act, false) + 6.0;
            }
        }
        // The open side list names folder and notebook itself, tabs name the notebook, and a single subject needs no
        // name: the logo leads to the library then, in the floating layout the arrow on the left does.
        let named = side_list && self.navigation.is_expanded();
        let subject = !named && self.several_subjects();
        if !named && !subject && !floating {
            let from = Rect::from_min_max(pos2(x, bar.top()), bar.max);
            let (width, home) = crate::title_bar::logo(ui, from, th, bar.width() >= TINY);
            if home.is_some() {
                act = Some(HeadAction::Library);
            }
            x += width + 8.0;
        }
        if subject {
            let max = if floating { 120.0 } else { 150.0 };
            x = self.fach_button(ui, x, bar, th, &mut act, max).right()
                + if floating { 4.0 } else { 8.0 };
        }
        // ---------------- Right: buttons of the floating layout, then the sections of the ribbon
        let mut right = if floating {
            self.head_utilities(ui, bar, th, &mut act) - 8.0
        } else {
            bar.right() - 6.0
        };
        if self.editor.is_some() && layout != Layout::Classic {
            let reserve = match switching {
                _ if named => 0.0,
                Switching::Open | Switching::Folder => 160.0,
                Switching::Sections | Switching::Hidden => 80.0,
            };
            if let Some(taken) = self.head_sections(ui, bar, x, right, reserve, th, &mut act) {
                if self.cfg.settings.section_tabs() == SectionTabs::Left {
                    x = taken.right() + 8.0;
                } else {
                    // Free space beside a capsule in the middle moves the window.
                    self.caption_gap(ui, bar, taken.right(), right);
                    right = taken.left() - 6.0;
                }
            }
        }
        // ---------------- In between: the notebooks
        match switching {
            Switching::Open => {
                let strip = Rect::from_min_max(pos2(x, bar.top()), pos2(right, bar.bottom()));
                if strip.width() > 0.0 {
                    let mut row = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt("head_open_tabs")
                            .max_rect(strip),
                    );
                    row.set_clip_rect(ui.clip_rect().intersect(strip));
                    if let Some(action) = self.classic_tab_strip(&mut row, strip, th) {
                        act = Some(HeadAction::OpenTabs(action));
                    }
                }
            }
            Switching::Folder => {
                if let Some(action) = self.folder_tabs(ui, bar, x, right, th) {
                    act = Some(action);
                }
            }
            Switching::Sections | Switching::Hidden => {
                if !named && right - x >= 60.0 && !self.open_title().is_empty() {
                    x = self.notebook_button(ui, x, right - x, bar, th, !subject, &mut act);
                }
                self.caption_gap(ui, bar, x + 6.0, right);
            }
        }
        act
    }

    /// Empty room in the header moves the window natively on Windows.
    fn caption_gap(&self, ui: &egui::Ui, bar: Rect, from: f32, to: f32) {
        if to - from > 6.0 && crate::title_bar::shown(ui.ctx(), &self.cfg.settings) {
            crate::title_bar::add_caption_rect(Rect::from_min_max(
                pos2(from, bar.top()),
                pos2(to, bar.bottom()),
            ));
        }
    }

    /// Zeichnen, Einfügen, Seite and Lernen between `left` and `right`: pills at one end or a capsule in the
    /// middle, on one axis with the page (`section_tabs`); one button with a menu where they do not fit.
    /// `reserve` stays free on the left for the tabs or the name of the notebook. Returns the room taken.
    #[allow(clippy::too_many_arguments)]
    fn head_sections(
        &mut self,
        ui: &mut egui::Ui,
        bar: Rect,
        left: f32,
        right: f32,
        reserve: f32,
        th: &Theme,
        act: &mut Option<HeadAction>,
    ) -> Option<Rect> {
        let available = right - left;
        if available <= 0.0 {
            return None;
        }
        let place = self.cfg.settings.section_tabs();
        let centered = place == SectionTabs::Center;
        let full_w = self.ribbon_tabs_width(ui) + if centered { 8.0 } else { 0.0 };
        let full = full_w + reserve <= available && (centered || bar.width() >= TINY);
        let width = if full {
            full_w
        } else {
            self.ribbon_picker_width(ui) + if centered { 24.0 } else { 0.0 }
        }
        .min(available);
        if !centered {
            let from = if place == SectionTabs::Left {
                left
            } else {
                right - width
            };
            let r = Rect::from_min_size(pos2(from, bar.top()), vec2(width, bar.height()));
            if full {
                let (_, a) = self.ribbon_tabs_row(ui, r.left(), bar, th, None);
                if a.is_some() {
                    *act = a;
                }
            } else if let Some(pick) = self.ribbon_picker(ui, r, th) {
                *act = Some(pick);
            }
            return Some(r);
        }
        // On one axis with the tool bar and the page below; it used to sit in the middle of the room left between
        // the title and the buttons (user report 2026-12-30: "not centered").
        let first = left + reserve.min(available - width);
        let middle = self
            .editor
            .as_ref()
            .and_then(Editor::tool_bar_center)
            .unwrap_or(bar.center().x)
            .min(right - width / 2.0)
            .max(first + width / 2.0);
        let capsule =
            Rect::from_center_size(pos2(middle, bar.center().y), vec2(width, PILL_H + 8.0));
        let cap_fill = if th.dark {
            th.toolbar
        } else {
            th.head.lerp_to_gamma(th.ink, 0.06)
        };
        ui.painter().rect(
            capsule,
            CornerRadius::same((PILL_H / 2.0 + 4.0) as u8),
            cap_fill,
            Stroke::new(1.0, th.line2),
            StrokeKind::Inside,
        );
        if full {
            let active_fill = if th.dark {
                th.toolbar.lerp_to_gamma(th.ink, 0.14)
            } else {
                th.surface
            };
            let hover_fill = if th.dark {
                th.toolbar.lerp_to_gamma(th.ink, 0.08)
            } else {
                th.surface2
            };
            let (_, a) = self.ribbon_tabs_row(
                ui,
                capsule.left() + 4.0,
                bar,
                th,
                Some((active_fill, hover_fill)),
            );
            if a.is_some() {
                *act = a;
            }
        } else {
            let r = Rect::from_min_size(
                pos2(capsule.left() + 4.0, bar.top()),
                vec2((capsule.width() - 8.0).max(0.0), bar.height()),
            );
            if let Some(pick) = self.ribbon_picker(ui, r, th) {
                *act = Some(pick);
            }
        }
        Some(capsule)
    }

    /// The open notebook as a button with the other notebooks of its folder in a menu, with `new` also everything
    /// new (it is in the menu of the subject otherwise). Returns its right edge.
    #[allow(clippy::too_many_arguments)]
    fn notebook_button(
        &mut self,
        ui: &mut egui::Ui,
        x: f32,
        room: f32,
        bar: Rect,
        th: &Theme,
        new: bool,
        act: &mut Option<HeadAction>,
    ) -> f32 {
        let cy = bar.center().y;
        let title = self.open_title();
        let (title_text, title_w) = truncate(ui, &title, (room - 44.0).clamp(20.0, 180.0), 13.0);
        let width = (14.0 + title_w + 6.0 + 12.0 + 8.0).min(room);
        // Full header height as hit target (48 dp on the tablet).
        let notebook = Rect::from_min_size(pos2(x, bar.top()), vec2(width, bar.height()));
        let resp = ui.interact(
            notebook,
            ui.scope_id().with("head_notebook"),
            egui::Sense::click(),
        );
        let label = crate::i18n::t("Notizbuch wechseln");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let resp = if cfg!(target_os = "android") {
            resp
        } else {
            resp.on_hover_text(label)
        };
        if resp.hovered() || resp.is_pointer_button_down_on() {
            ui.painter()
                .rect_filled(notebook, CornerRadius::same(PILL_R), th.hover());
        }
        let p = ui.painter();
        p.text(
            pos2(notebook.left() + 12.0, cy),
            Align2::LEFT_CENTER,
            title_text,
            font(13.0, W::Medium),
            th.ink,
        );
        self.icons.paint(
            p,
            pos2(notebook.right() - 14.0, cy),
            12.0,
            "r_chev",
            th.muted,
        );
        let menu = new.then(|| self.new_menu(false));
        egui::Popup::menu(&resp)
            .app_menu()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                crate::new_menu::scrolling(ui, 280.0, |ui| {
                    if let Some(a) = self.notebook_menu(ui, th) {
                        *act = Some(a);
                    }
                    if let Some(new) = menu.and_then(|menu| menu.show(ui, th, &mut self.icons)) {
                        *act = Some(HeadAction::New(new));
                        ui.close();
                    }
                });
            });
        notebook.right()
    }

    /// Buttons at the right end of the header for the floating tools, whose bar has no room for them: undo, redo,
    /// search, share and more. Returns their left edge.
    fn head_utilities(
        &mut self,
        ui: &mut egui::Ui,
        bar: Rect,
        th: &Theme,
        act: &mut Option<HeadAction>,
    ) -> f32 {
        let button_w = Self::head_button_width();
        let editor_open = self.editor.is_some();
        let show_search = bar.width() >= 560.0;
        let show_share = bar.width() >= 640.0;
        let right_count = 3 + usize::from(show_search) + usize::from(show_share);
        let right_start = bar.right() - 6.0 - right_count as f32 * button_w;
        let mut rx = self.head_history_buttons(ui, right_start, bar, button_w, th, act, true);
        if show_search {
            let r = Rect::from_min_size(pos2(rx, bar.top()), vec2(button_w, bar.height()));
            let resp =
                self.head_icon_response(ui, r, "r_search", "Im Heft suchen", editor_open, th);
            if editor_open && resp.clicked() {
                *act = Some(HeadAction::Search);
            }
            rx += button_w;
        }
        if show_share {
            let r = Rect::from_min_size(pos2(rx, bar.top()), vec2(button_w, bar.height()));
            let resp = self.head_icon_response(
                ui,
                r,
                "r_share",
                "Teilen und exportieren",
                editor_open,
                th,
            );
            if editor_open {
                egui::Popup::menu(&resp)
                    .app_menu()
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        if let Some(a) = crate::editor::share_menu_items(ui, th, &mut self.icons) {
                            *act = Some(HeadAction::Editor(a));
                        }
                    });
            }
            rx += button_w;
        }
        let r_more = Rect::from_min_size(pos2(rx, bar.top()), vec2(button_w, bar.height()));
        let resp = self.head_icon_response(ui, r_more, "r_more", "Mehr", true, th);
        egui::Popup::menu(&resp)
            .app_menu()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(
                    crate::editor::menu_width(
                        ui,
                        [
                            ("Vollansicht", ""),
                            ("Zweites Heft daneben …", ""),
                            ("Einstellungen", ""),
                        ],
                    )
                    .max(220.0),
                );
                if crate::editor::menu_row(
                    ui,
                    &mut self.icons,
                    th,
                    "r_full",
                    "Vollansicht",
                    "",
                    true,
                )
                .clicked()
                {
                    *act = Some(HeadAction::FullView(true));
                    ui.close();
                }
                if editor_open
                    && crate::editor::menu_row(
                        ui,
                        &mut self.icons,
                        th,
                        "a_viewColumn",
                        "Zweites Heft daneben …",
                        "",
                        true,
                    )
                    .clicked()
                {
                    *act = Some(HeadAction::Editor(EdAction::Split));
                    ui.close();
                }
                if crate::editor::menu_row(
                    ui,
                    &mut self.icons,
                    th,
                    "r_gear",
                    "Einstellungen",
                    "",
                    true,
                )
                .clicked()
                {
                    *act = Some(HeadAction::Settings);
                    ui.close();
                }
            });
        right_start
    }

    /// Tabs of all notebooks in the folder between `left` and `right`, with subfolders, overflow menu and "+".
    fn folder_tabs(
        &mut self,
        ui: &mut egui::Ui,
        bar: Rect,
        left: f32,
        right: f32,
        th: &Theme,
    ) -> Option<HeadAction> {
        let mut act = None;
        let cy = bar.center().y;
        let avail = (right - left).max(0.0);
        let (tabs, groups) = self.lib.tab_model(&self.tab_group);
        // Own order from dragging (`tabOrder`), pinned tabs always stay first, new notebooks at the end.
        let tabs = {
            let ids: Vec<&str> = tabs.iter().map(|t| t.id.as_str()).collect();
            let order = kritzl_core::library::tab_order(&ids, &self.cfg.settings.tab_order);
            let mut slots: Vec<Option<crate::library::TabEntry>> =
                tabs.into_iter().map(Some).collect();
            let mut ordered: Vec<_> = order.into_iter().filter_map(|i| slots[i].take()).collect();
            kritzl_core::tab_groups::sort_pinned(&mut ordered, |t| {
                self.cfg.settings.pinned_tabs.iter().any(|p| p == &t.id)
            });
            ordered
        };
        // A clicked tab is active immediately, even if its notebook is still loading in the background.
        let current = self
            .opening
            .as_ref()
            .map(|o| o.path.clone())
            .or_else(|| self.open_path().map(Path::to_path_buf));
        let active = tabs.iter().position(|t| Some(&t.path) == current.as_ref());
        let measured: Vec<(String, f32)> = tabs
            .iter()
            .map(|t| {
                let (text, w) = truncate(ui, &t.title, TAB_TEXT_MAX, 12.5);
                (text, 10.0 + 8.0 + 7.0 + w + 12.0 + 3.0)
            })
            .collect();
        let back_w = if self.tab_group.is_empty() {
            0.0
        } else {
            let name = crate::library::folder_label(&self.tab_group);
            truncate(ui, &name, 110.0, 12.5).1 + 8.0 + 16.0 + 6.0 + 12.0 + 3.0
        };
        let group_ws: Vec<f32> = groups
            .iter()
            .map(|g| truncate(ui, &g.name, 110.0, 12.5).1 + 10.0 + 16.0 + 6.0 + 10.0 + 3.0)
            .collect();
        let widths: Vec<f32> = measured.iter().map(|m| m.1).collect();
        let all = back_w + widths.iter().sum::<f32>() + UTIL_W + 3.0 + group_ws.iter().sum::<f32>();
        let (shown, overflow) = if all <= avail {
            ((0..tabs.len()).collect::<Vec<_>>(), false)
        } else {
            let room = avail - back_w - 2.0 * (UTIL_W + 3.0);
            (fit_tabs(&widths, active, room), true)
        };
        let mut x = left;
        let pill_rect =
            |x: f32, w: f32| Rect::from_min_size(pos2(x, cy - PILL_H / 2.0), vec2(w - 3.0, PILL_H));
        if !self.tab_group.is_empty() {
            let name = crate::library::folder_label(&self.tab_group);
            let (text, _) = truncate(ui, &name, 110.0, 12.5);
            let r = pill_rect(x, back_w);
            let resp = ui
                .interact(r, ui.scope_id().with("head_back"), egui::Sense::click())
                .on_hover_text(crate::i18n::t("Zurück zur übergeordneten Ebene"));
            ui.painter().rect_filled(
                r,
                CornerRadius::same(PILL_R),
                if resp.hovered() { th.line2 } else { th.hover() },
            );
            self.icons.paint(
                ui.painter(),
                pos2(r.left() + 16.0, cy),
                16.0,
                "r_chevl",
                th.ink,
            );
            ui.painter().text(
                pos2(r.left() + 28.0, cy),
                Align2::LEFT_CENTER,
                text,
                font(12.5, W::Semi),
                th.ink,
            );
            if resp.clicked() {
                let parent = self
                    .tab_group
                    .rsplit_once('/')
                    .map_or(String::new(), |(p, _)| p.to_string());
                act = Some(HeadAction::Group(parent));
            }
            x += back_w;
        }
        let mut visible_tabs = 0;
        // Shown tabs with their pill, for dropping a dragged tab.
        let mut tab_rects: Vec<(usize, Rect)> = Vec::new();
        for &i in &shown {
            let tab = &tabs[i];
            let (text, w) = &measured[i];
            let reserved = if overflow {
                2.0 * (UTIL_W + 3.0)
            } else {
                UTIL_W + 3.0
            };
            let width = w.min((right - x - reserved).max(0.0));
            let min_width = 30.0;
            if width < min_width {
                break;
            }
            visible_tabs += 1;
            let r = pill_rect(x, width);
            let color = tab.color.map_or_else(|| tab_color(&tab.id), rgb);
            let on = active == Some(i);
            tab_rects.push((i, r));
            // Press and drag moves the tab (user request 2026-11-19); a click still opens it.
            let resp = ui
                .interact(
                    r,
                    ui.scope_id().with(("head_tab", &tab.path)),
                    egui::Sense::click_and_drag(),
                )
                .on_hover_text(format!(
                    "{}\n{}",
                    tab.title,
                    crate::i18n::t(if cfg!(target_os = "android") {
                        "Lange drücken: Heft verwalten"
                    } else {
                        "Rechtsklick: Heft verwalten"
                    })
                ));
            if resp.drag_started() {
                self.tab_drag = Some(tab.id.clone());
                self.tab_edit = None;
            }
            let dragged = self.tab_drag.as_deref() == Some(tab.id.as_str());
            let p = ui.painter();
            let fg = if on {
                tab_text(th, color)
            } else if resp.hovered() {
                th.ink
            } else {
                th.muted
            };
            if dragged {
                // Its place stays as a faint outline while it hangs on the pointer.
                p.rect_stroke(
                    r,
                    CornerRadius::same(PILL_R),
                    Stroke::new(1.0, th.line2),
                    StrokeKind::Inside,
                );
                x += width;
                continue;
            }
            if on {
                p.rect_filled(r, CornerRadius::same(PILL_R), tab_tint(th, color));
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(PILL_R), th.hover());
            }
            let pinned = self.cfg.settings.pinned_tabs.iter().any(|id| id == &tab.id);
            if pinned {
                // Pinned tabs show a double-ring dot so they stand out cleanly.
                let dot = pos2(r.left() + 14.0, cy);
                let c = color;
                p.circle_stroke(dot, 5.2, Stroke::new(1.4, c));
                p.circle_filled(dot, 2.4, c);
            } else {
                p.circle_filled(pos2(r.left() + 14.0, cy), 4.0, color);
            }
            let text_right = r.right() - 3.0;
            let title_rect = r.with_max_x(text_right.max(r.left()));
            p.with_clip_rect(p.clip_rect().intersect(title_rect)).text(
                pos2(r.left() + 25.0, cy),
                Align2::LEFT_CENTER,
                text,
                font(12.5, if on { W::Semi } else { W::Medium }),
                fg,
            );
            if resp.clicked() && !on {
                act = Some(HeadAction::Open(tab.path.clone()));
            }
            // No ⋮ on the open tab (user request 2026-12-12): its menu opens with a right-click, a click on the open
            // tab itself, or a long touch on the tablet. Not on mere hover: a gliding pen would open it by accident.
            let opens = (on && resp.clicked()) || resp.secondary_clicked() || resp.long_touched();
            if opens {
                self.tab_edit = Some(TabEdit {
                    path: tab.path.clone(),
                    name: tab.title.clone(),
                    group: String::new(),
                });
            }
            egui::Popup::menu(&resp)
                .open_memory(opens.then_some(egui::SetOpenCommand::Bool(true)))
                .app_menu()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    if let Some(a) = self.tab_menu(ui, th, tab) {
                        act = Some(a);
                        ui.close();
                    }
                });
            x += width;
        }
        // Dragged tab: hangs on the pointer, a marker shows where it lands; releasing outside the bar cancels.
        if let Some(id) = self.tab_drag.clone() {
            let (pointer, down) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.any_down()));
            let rects: Vec<Rect> = tab_rects.iter().map(|(_, r)| *r).collect();
            let drop = pointer.and_then(|p| crate::drag_order::drop_in_line(&rects, bar, p, false));
            if let Some(tab) = tabs.iter().find(|t| t.id == id) {
                if down {
                    if let Some((_, marker)) = drop {
                        ui.painter()
                            .rect_filled(marker, CornerRadius::same(2), th.acc);
                    }
                    if let Some(p) = pointer {
                        let w = tab_rects
                            .iter()
                            .find(|(i, _)| tabs[*i].id == id)
                            .map_or(120.0, |(_, r)| r.width());
                        let ghost = Rect::from_center_size(pos2(p.x, cy), vec2(w, PILL_H));
                        let layer = ui.ctx().layer_painter(egui::LayerId::new(
                            egui::Order::Tooltip,
                            egui::Id::unique("tab_drag"),
                        ));
                        let color = tab.color.map_or_else(|| tab_color(&tab.id), rgb);
                        layer.rect_filled(ghost, CornerRadius::same(PILL_R), tab_tint(th, color));
                        layer.rect_stroke(
                            ghost,
                            CornerRadius::same(PILL_R),
                            Stroke::new(1.0, color),
                            StrokeKind::Inside,
                        );
                        layer.circle_filled(pos2(ghost.left() + 14.0, cy), 4.0, color);
                        let (text, _) = truncate(ui, &tab.title, TAB_TEXT_MAX, 12.5);
                        layer.text(
                            pos2(ghost.left() + 25.0, cy),
                            Align2::LEFT_CENTER,
                            text,
                            font(12.5, W::Semi),
                            tab_text(th, color),
                        );
                    }
                } else {
                    if let Some((at, _)) = drop {
                        let ids: Vec<&str> = tabs.iter().map(|t| t.id.as_str()).collect();
                        let before = tab_rects.get(at).map(|(i, _)| tabs[*i].id.as_str());
                        let order = kritzl_core::library::move_tab(
                            &self.cfg.settings.tab_order,
                            &ids,
                            &id,
                            before,
                        );
                        if order != self.cfg.settings.tab_order {
                            self.cfg.settings.tab_order = order;
                            self.navigation.reorder();
                            if let Err(error) = self.cfg.save() {
                                self.toast(error);
                            }
                        }
                    }
                    self.tab_drag = None;
                }
            } else {
                self.tab_drag = None;
            }
        }
        // Overflow and plus
        let util = |ui: &mut egui::Ui,
                    x: f32,
                    id: &str,
                    icon: &'static str,
                    tip: &str,
                    icons: &mut crate::icons::Icons| {
            let r = Rect::from_min_size(pos2(x, cy - PILL_H / 2.0), vec2(UTIL_W, PILL_H));
            let mut resp = ui.interact(r, ui.scope_id().with(id), egui::Sense::click());
            if !tip.is_empty() {
                resp = resp.on_hover_text(crate::i18n::tx(tip));
            }
            // Only a hover fill: at rest ▾ and + stand as plain icons (look "H4").
            if resp.hovered() || resp.is_pointer_button_down_on() {
                ui.painter()
                    .rect_filled(r, CornerRadius::same(PILL_R), th.hover());
            }
            icons.paint(ui.painter(), r.center(), 16.0, icon, th.ink);
            resp
        };
        if overflow {
            let resp = util(
                ui,
                x,
                "head_more",
                "r_chev",
                "Weitere Tabs und Gruppen",
                &mut self.icons,
            );
            egui::Popup::menu(&resp).app_menu().show(|ui| {
                ui.set_width(300.0);
                crate::wheel_scroll::vertical(
                    ui,
                    "notebook_tabs_menu",
                    egui::ScrollArea::vertical().max_height(300.0),
                    |ui| {
                        for (i, tab) in tabs
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| !shown[..visible_tabs].contains(i))
                        {
                            ui.push_id(&tab.path, |ui| {
                                ui.horizontal(|ui| {
                                    let width = ui.available_width() - 56.0;
                                    let open = ui
                                        .allocate_ui(vec2(width, 34.0), |ui| {
                                            ui.set_width(width);
                                            // The title is the user's own: never translated.
                                            crate::new_menu::row(
                                                ui,
                                                th,
                                                &mut self.icons,
                                                "a_description",
                                                &tab.title,
                                                crate::new_menu::Extra {
                                                    on: active == Some(i),
                                                    ..Default::default()
                                                },
                                            )
                                        })
                                        .inner;
                                    if open.clicked() {
                                        act = Some(HeadAction::Open(tab.path.clone()));
                                        ui.close();
                                    }
                                    ui.spacing_mut().interact_size = vec2(48.0, 48.0);
                                    ui.menu_button("⋯", |ui| {
                                        if let Some(a) = self.tab_menu(ui, th, tab) {
                                            act = Some(a);
                                            ui.close_kind(egui::UiKind::Menu);
                                        }
                                    })
                                    .response
                                    .on_hover_text(crate::i18n::t("Heft verwalten"));
                                });
                            });
                        }
                    },
                );
                if !groups.is_empty() {
                    ui.separator();
                    for g in &groups {
                        let icons = &mut self.icons;
                        let extra = crate::new_menu::Extra::default();
                        if crate::new_menu::row(ui, th, icons, "r_folder", &g.name, extra).clicked()
                        {
                            act = Some(HeadAction::Group(g.folder.clone()));
                            ui.close();
                        }
                    }
                }
            });
            x += UTIL_W + 3.0;
        }
        // Plain click: the default from the settings. Everything else is in the menu (right click, resting pointer).
        let resp = util(ui, x, "head_add", "r_plus", "", &mut self.icons);
        let label = crate::i18n::t("Neu");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
        if resp.clicked() {
            act = Some(HeadAction::New(New::Default));
        }
        let place = self.tab_group.clone();
        let menu = NewMenu {
            folder: &place,
            ..self.new_menu(true)
        };
        if let Some(new) = plus_menu(&resp, th, &mut self.icons, menu) {
            act = Some(HeadAction::New(new));
        }
        x += UTIL_W + 3.0;
        if !overflow {
            for (g, w) in groups.iter().zip(&group_ws) {
                let r = pill_rect(x, *w);
                let resp = ui
                    .interact(
                        r,
                        ui.scope_id().with(("head_group", &g.folder)),
                        egui::Sense::click(),
                    )
                    .on_hover_text(crate::i18n::trs(format!("Gruppe {} (Unterordner)", g.name)));
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(r, CornerRadius::same(14), th.hover());
                }
                self.icons.paint(
                    ui.painter(),
                    pos2(r.left() + 18.0, cy),
                    16.0,
                    "r_group",
                    g.color,
                );
                let (text, _) = truncate(ui, &g.name, 110.0, 12.5);
                ui.painter().text(
                    pos2(r.left() + 32.0, cy),
                    Align2::LEFT_CENTER,
                    text,
                    font(12.5, W::Medium),
                    if resp.hovered() { th.ink } else { th.muted },
                );
                if resp.clicked() {
                    act = Some(HeadAction::Group(g.folder.clone()));
                }
                x += w;
            }
        }
        // Empty space between tabs/groups and the right-hand section buttons moves the window natively on Windows.
        if crate::title_bar::shown(ui.ctx(), &self.cfg.settings) && x < right {
            crate::title_bar::add_caption_rect(Rect::from_min_max(
                pos2(x, bar.top()),
                pos2(right, bar.bottom()),
            ));
        }
        act
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tab menu (right-click on a tab or "Heft verwalten") and the section picker of a narrow header, drawn
    /// windowlessly in the app menu style: `cargo test -p kritzl-desktop --lib tab_menu_snapshot -- --ignored`,
    /// image `kopf-tab-menue.png` in `qa_render::dir()`.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "Fensterlose GPU-Aufnahme; benötigt lokalen wgpu-Adapter"]
    fn tab_menu_snapshot() {
        use crate::qa_render;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target/test-tab-menu")
            .join(std::process::id().to_string());
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("_data");
        std::fs::create_dir_all(&data).unwrap();
        let mut paths = Vec::new();
        for (n, folder) in ["Mathe/Analysis", "Physik", "Mathe/Algebra"]
            .iter()
            .enumerate()
        {
            let file = kritzl_core::notebook_new::create(
                &kritzl_core::notebook_new::NewNotebook {
                    title: &format!("Blatt {}", n + 1),
                    folder,
                    ..Default::default()
                },
                &format!("nb{n}"),
                n as i64,
            )
            .unwrap();
            let path = data.join(format!("nb{n}.kritzel"));
            crate::host::save_notebook(&file, &path).unwrap();
            paths.push(path);
        }
        let cfg = crate::Config {
            root: Some(root.clone()),
            ..Default::default()
        };
        let mut app = App::build(cfg, crate::pen::PenInput::empty(), None);
        app.lib.set_location(Some(data), None);
        app.lib.scan();
        let entry = crate::library::TabEntry {
            path: paths[0].clone(),
            id: "nb0".into(),
            title: "Blatt 1".into(),
            color: None,
            placeholder: false,
        };
        let th = Theme::LIGHT;
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        th.apply(&ctx);
        let (w, h) = (768.0, 704.0);
        let mut output = None;
        for frame in 0..5 {
            if let Some(out) = output.as_mut() {
                qa_render::upload(out);
            }
            output = Some(ctx.run_ui(qa_render::input(w, h, frame), |ui| {
                ui.painter()
                    .rect_filled(ui.max_rect(), CornerRadius::ZERO, th.bg);
                egui::Area::new(egui::Id::unique("qa_tab_menu"))
                    .fixed_pos(pos2(12.0, 12.0))
                    .show(ui.ctx(), |ui| {
                        crate::theme::menu_style(ui.style_mut());
                        egui::Frame::menu(ui.style()).show(ui, |ui| {
                            let _ = app.tab_menu(ui, &th, &entry);
                        });
                    });
                egui::Area::new(egui::Id::unique("qa_ribbon_pick"))
                    .fixed_pos(pos2(420.0, 12.0))
                    .show(ui.ctx(), |ui| {
                        crate::theme::menu_style(ui.style_mut());
                        egui::Frame::menu(ui.style()).show(ui, |ui| {
                            let _ = app.ribbon_pick_items(ui, &th);
                        });
                    });
            }));
        }
        qa_render::save(&ctx, output.unwrap(), w, h, "kopf-tab-menue");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn same_document_id_and_filename_in_two_locations_do_not_share_views() {
        let mut tabs = NotebookTabs::default();
        let book = |directory: &Path| {
            let meta = serde_json::from_value(serde_json::json!({
                "id": "week", "title": "Woche 1",
                "pages": [{"id":"p","w":595,"h":842,"tpl":"BLANK"}]
            }))
            .unwrap();
            Editor::new(KritzlFile::new(meta), Some(directory.join("week.kritzel")))
        };
        let math = Path::new("mathe");
        let physics = Path::new("physik");
        let mathe = book(math);
        let physik = book(physics);
        tabs.remember(Some(math), &mathe);
        tabs.remember(Some(physics), &physik);
        tabs.remember(Some(math), &mathe);
        assert_eq!(tabs.tabs.len(), 2);
        assert!(
            tabs.view(Some(math), mathe.path.as_deref().unwrap())
                .is_some()
        );
        assert!(
            tabs.view(Some(math), physik.path.as_deref().unwrap())
                .is_none()
        );
    }

    #[test]
    fn overflow_keeps_the_order_and_the_active_tab_replaces_the_last_visible_one() {
        let widths = [80.0; 10];
        assert_eq!(
            fit_tabs(&widths, Some(2), 1000.0),
            (0..10).collect::<Vec<_>>()
        );
        assert_eq!(fit_tabs(&widths, Some(1), 330.0), vec![0, 1, 2, 3]);
        assert_eq!(fit_tabs(&widths, Some(8), 330.0), vec![0, 1, 2, 8]);
        // A wide active tab pushes out as many as necessary.
        let mut wide = [80.0; 10];
        wide[9] = 200.0;
        assert_eq!(fit_tabs(&wide, Some(9), 330.0), vec![0, 9]);
        // Without room at least the active tab stays.
        assert_eq!(fit_tabs(&widths, Some(5), 20.0), vec![5]);
        assert!(fit_tabs(&[], None, 100.0).is_empty());
    }

    /// Windowless capture of the whole OneNote view with a test storage location, without a client window:
    /// `cargo test -p kritzl-desktop --lib snapshots -- --ignored`, images under `target/onenote-qa/`.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "Fensterlose GPU-Aufnahme; benötigt lokalen wgpu-Adapter"]
    fn head_snapshots() {
        use crate::qa_render;
        let root = qa_render::dir().join("ablage");
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("_data");
        std::fs::create_dir_all(&data).unwrap();
        let mut opamp = None;
        let books: Vec<(&str, &str)> = [
            "01 Grundlagen",
            "02 Dioden",
            "03 OpAmp",
            "04 Filter",
            "05 Transistoren",
            "06 Regelung",
            "Übung 3 (PDF)",
            "07 ADC und DAC",
            "08 Leistung",
            "Formeln",
            "Mindmap",
            "Prüfung 2024",
            "Prüfung 2025",
            "Fragen",
        ]
        .into_iter()
        .map(|t| (t, ""))
        .chain([
            ("Versuch 1", "Labor"),
            ("Versuch 2", "Labor"),
            ("Kapitel 1", "Theorie"),
        ])
        .collect();
        for (i, (title, folder)) in books.into_iter().enumerate() {
            let meta: DocMeta = serde_json::from_value(serde_json::json!({
                "id": format!("heft{i:02}"), "title": title, "folder": folder, "created": 1000 + i,
                "modified": 1000 + i, "pages": [{"id": "p1", "w": 595, "h": 842, "tpl": "LINED"}]
            }))
            .unwrap();
            let path = data.join(format!("heft{i:02}.kritzel"));
            crate::host::save_notebook(&KritzlFile::new(meta), &path).unwrap();
            if title == "03 OpAmp" {
                opamp = Some(path);
            }
        }
        for (name, dark, width, simplified) in [
            ("kopf-dunkel", true, 1440.0, false),
            ("kopf-hell", false, 1440.0, false),
            ("kopf-ueberlauf", true, 1024.0, false),
            ("kopf-schmal", true, 608.0, false),
            ("kopf-vereinfacht-dunkel", true, 1440.0, true),
            ("kopf-vereinfacht-hell", false, 1440.0, true),
            ("kopf-vereinfacht-schmal", true, 832.0, true),
        ] {
            let ctx = egui::Context::default();
            let mut cfg = Config {
                root: Some(root.clone()),
                ..Default::default()
            };
            cfg.settings.one_note_layout = true;
            cfg.settings.simplified_ui = simplified;
            cfg.settings.dark_mode = if dark { 2 } else { 1 };
            crate::theme::install_fonts(&ctx);
            let mut app = App::build(cfg, crate::pen::PenInput::empty(), None);
            app.open_wait(opamp.as_ref().unwrap());
            let mut frame = eframe::Frame::_new_kittest();
            let mut output = None;
            for i in 0..5 {
                if let Some(out) = output.as_mut() {
                    qa_render::upload(out);
                }
                output = Some(ctx.run_ui(qa_render::input(width, 200.0, i), |ui| {
                    eframe::App::ui(&mut app, ui, &mut frame);
                }));
            }
            qa_render::save(&ctx, output.unwrap(), width, 200.0, name);
        }
    }

    /// Visual check of the split view (header bar on the right, divider, hidden with a tab):
    /// `cargo test -p kritzl-desktop --lib split_snapshots -- --ignored`.
    #[test]
    #[ignore = "Fensterlose GPU-Aufnahme; benötigt lokalen wgpu-Adapter"]
    fn split_snapshots() {
        use crate::qa_render;
        let root = qa_render::dir().join("ablage-split");
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("_data");
        std::fs::create_dir_all(&data).unwrap();
        let meta: DocMeta = serde_json::from_value(serde_json::json!({
            "id": "links", "title": "Mitschrift", "created": 1, "modified": 1,
            "pages": [{"id": "p", "w": 595, "h": 842, "tpl": "LINED"}]
        }))
        .unwrap();
        let path = data.join("links.kritzel");
        crate::host::save_notebook(&KritzlFile::new(meta), &path).unwrap();
        for (name, hidden, ratio) in [
            ("split-mitte", false, 0.5),
            ("split-schmal", false, 0.7),
            ("split-ausgeblendet", true, 0.5),
        ] {
            let ctx = egui::Context::default();
            let cfg = Config {
                root: Some(root.clone()),
                ..Default::default()
            };
            crate::theme::install_fonts(&ctx);
            let mut app = App::build(cfg, crate::pen::PenInput::empty(), None);
            app.open_wait(&path);
            {
                let ed = app.editor.as_mut().unwrap();
                let right_meta: DocMeta = serde_json::from_value(serde_json::json!({
                    "id": "rechts", "title": "Skript", "pages": [{"id": "q", "w": 595, "h": 842, "tpl": "GRID"}]
                }))
                .unwrap();
                ed.open_split_for_test(
                    KritzlFile::new(right_meta),
                    PathBuf::from("/Fach/Analysis/Skript Analysis II – Kapitel 4.pdf"),
                    hidden,
                    ratio,
                );
            }
            let mut frame = eframe::Frame::_new_kittest();
            let mut output = None;
            for i in 0..5 {
                if let Some(out) = output.as_mut() {
                    qa_render::upload(out);
                }
                output = Some(ctx.run_ui(qa_render::input(1280.0, 720.0, i), |ui| {
                    eframe::App::ui(&mut app, ui, &mut frame);
                }));
            }
            qa_render::save(&ctx, output.unwrap(), 1280.0, 720.0, name);
        }
    }

    #[test]
    fn renaming_coloring_and_moving_a_closed_notebook_writes_its_file() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target/test-tabs")
            .join(format!("{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("_data");
        std::fs::create_dir_all(&data).unwrap();
        let meta: DocMeta = serde_json::from_value(serde_json::json!({
            "id": "w1", "title": "Woche 1", "created": 1, "modified": 1,
            "pages": [{"id": "p", "w": 595, "h": 842, "tpl": "LINED"}]
        }))
        .unwrap();
        let path = data.join("w1.kritzel");
        crate::host::save_notebook(&KritzlFile::new(meta), &path).unwrap();
        let cfg = Config {
            root: Some(root.clone()),
            ..Default::default()
        };
        let mut app = App::build(cfg, crate::pen::PenInput::empty(), None);
        app.edit_notebook_meta(&path, |meta, now| {
            kritzl_core::library::rename(meta, "Woche 2", now)
        });
        app.edit_notebook_meta(&path, |meta, now| {
            Ok(kritzl_core::library::set_tab_color(
                meta,
                Some(0x1B57A5),
                now,
            ))
        });
        app.edit_notebook_meta(&path, |meta, now| {
            Ok(kritzl_core::library::move_to_folder(meta, "Labor", now))
        });
        let meta = crate::host::read_notebook_meta(&path).unwrap();
        assert_eq!(
            (meta.title.as_str(), meta.folder.as_str()),
            ("Woche 2", "Labor")
        );
        assert_eq!(kritzl_core::library::tab_color(&meta), Some(0x1B57A5));
        let (top, groups) = app.lib.tab_model("");
        assert!(top.is_empty());
        assert_eq!(groups[0].name, "Labor");
        assert_eq!(app.lib.tab_model("Labor").0[0].color, Some(0x1B57A5));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Draw the loading bar over the page area windowlessly: `cargo test -p kritzl-desktop --lib
    /// loading_overlay_snapshot -- --ignored`, image `target/onenote-qa/laden.png`.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore]
    fn loading_overlay_snapshot() {
        use crate::qa_render;
        let th = &Theme::DARK;
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        th.apply(&ctx);
        let (_tx, rx) = std::sync::mpsc::channel();
        let opening = crate::Opening {
            path: PathBuf::from("C:/Fach/00_Kritzel/02.kritzel"),
            title: "02".into(),
            rx,
            since: Instant::now() - std::time::Duration::from_millis(600),
        };
        let (w, h) = (640.0, 360.0);
        let mut output = None;
        for frame in 0..3 {
            if let Some(out) = output.as_mut() {
                qa_render::upload(out);
            }
            output = Some(ctx.run_ui(qa_render::input(w, h, frame), |ui| {
                let rect = Rect::from_min_max(pos2(0.0, 40.0), pos2(w, h));
                ui.painter().rect_filled(
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(w, 40.0)),
                    CornerRadius::ZERO,
                    th.head,
                );
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::ZERO,
                    Color32::from_rgb(250, 250, 250),
                );
                crate::loading_overlay(ui, th, rect, &opening);
            }));
        }
        qa_render::save(&ctx, output.unwrap(), w, h, "laden");
    }

    #[test]
    fn tab_switch_is_instant_and_keeps_unsaved_edits() {
        let root = std::env::temp_dir().join(format!(
            "kritzl-tab-switch-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let data = root.join("_data");
        std::fs::create_dir_all(&data).unwrap();
        let book = |id: &str| {
            let meta: DocMeta = serde_json::from_value(serde_json::json!({
                "id": id, "title": id, "folder": "",
                "pages": [{"id": "p", "w": 595, "h": 842, "tpl": "BLANK"}]
            }))
            .unwrap();
            let path = data.join(format!("{id}.kritzel"));
            crate::host::save_notebook(&KritzlFile::new(meta), &path).unwrap();
            path
        };
        let (a, b) = (book("a"), book("b"));
        let mut app = App::build(
            Config {
                root: Some(root.clone()),
                ..Default::default()
            },
            crate::pen::PenInput::empty(),
            None,
        );
        app.cfg.settings.one_note_layout = true;
        app.open_wait(&a);
        let ed = app.editor.as_mut().unwrap();
        ed.file.meta.title = "A geändert".into();
        ed.dirty = true;
        // Click on tab B: returns immediately, B loads in the background, A stays in place until then and is locked.
        app.open(&b);
        assert!(app.opening.as_ref().is_some_and(|o| o.path == b));
        assert_eq!(
            app.editor.as_ref().unwrap().path.as_deref(),
            Some(a.as_path())
        );
        app.open_wait(&b);
        assert_eq!(
            app.editor.as_ref().unwrap().path.as_deref(),
            Some(b.as_path())
        );
        assert_eq!(app.retiring.len(), 1, "A speichert im Hintergrund");
        // Straight back to A: the in-memory state, not the (possibly still old) file.
        app.open(&a);
        assert!(app.opening.is_none());
        let ed = app.editor.as_mut().unwrap();
        assert_eq!(ed.file.meta.title, "A geändert");
        ed.save().unwrap();
        assert_eq!(
            crate::host::read_notebook_meta(&a).unwrap().title,
            "A geändert"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn trashing_an_open_tab_saves_its_edits_and_restores_the_notebook() {
        let root = std::env::temp_dir().join(format!(
            "kritzl-trash-tab-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let data = root.join("_data");
        std::fs::create_dir_all(&data).unwrap();
        let path = data.join("gesten.kritzel");
        let meta: DocMeta = serde_json::from_value(serde_json::json!({
            "id": "gesten", "title": "Gesten", "folder": "Mathe",
            "pages": [{"id": "p", "w": 595, "h": 842, "tpl": "BLANK"}]
        }))
        .unwrap();
        crate::host::save_notebook(&KritzlFile::new(meta), &path).unwrap();
        let mut app = App::build(
            Config {
                root: Some(root.clone()),
                ..Default::default()
            },
            crate::pen::PenInput::empty(),
            None,
        );
        app.cfg.settings.one_note_layout = true;
        app.open_wait(&path);
        let editor = app.editor.as_mut().unwrap();
        editor.file.meta.title = "Geändert".into();
        editor.dirty = true;
        app.tab_group = "Mathe".into();
        app.trash_tab(&path, "gesten").unwrap();
        assert!(app.editor.is_none());
        assert_eq!(app.lib.current_folder(), "Mathe");
        assert!(app.lib.tab_model("Mathe").0.is_empty());
        assert!(app.notebook_tabs.view(Some(&data), &path).is_none());
        assert_eq!(
            crate::host::read_notebook_meta(&path).unwrap().title,
            "Geändert"
        );
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        for (i, width) in [380.0, 1040.0].into_iter().enumerate() {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(i as f64),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 700.0))),
                    ..Default::default()
                },
                |ui| {
                    let editor_head = ui.scope_id().with("notebook_head").with("head_fach");
                    eframe::App::ui(&mut app, ui, &mut frame);
                    assert!(ctx.read_response(editor_head).is_none());
                },
            );
            output.textures_delta.clear();
        }
        app.lib.scan();
        assert!(!app.lib.has_notebook("gesten"));
        app.set_notebook_trashed("gesten", false).unwrap();
        assert_eq!(app.lib.tab_model("Mathe").0[0].title, "Geändert");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// "Tabs sortieren" writes the own order once; a pinned tab stays first (tab menu, 2026-12-12).
    #[test]
    fn sorting_the_tabs_by_name_or_date_keeps_pinned_tabs_first() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target/test-tab-sort")
            .join(format!("{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("_data");
        std::fs::create_dir_all(&data).unwrap();
        for (id, title, created, modified) in [
            ("n1", "Chemie", 1, 30),
            ("n2", "Analysis", 3, 10),
            ("n3", "Biologie", 2, 20),
        ] {
            let meta: DocMeta = serde_json::from_value(serde_json::json!({
                "id": id, "title": title, "created": created, "modified": modified,
                "pages": [{"id": "p", "w": 595, "h": 842, "tpl": "LINED"}]
            }))
            .unwrap();
            crate::host::save_notebook(&KritzlFile::new(meta), &data.join(format!("{id}.kritzel")))
                .unwrap();
        }
        let cfg = Config {
            root: Some(root.clone()),
            ..Default::default()
        };
        let mut app = App::build(cfg, crate::pen::PenInput::empty(), None);
        app.lib.scan();
        let shown = |app: &App| {
            let (tabs, _) = app.lib.tab_model("");
            let ids: Vec<&str> = tabs.iter().map(|t| t.id.as_str()).collect();
            let mut titles: Vec<String> =
                kritzl_core::library::tab_order(&ids, &app.cfg.settings.tab_order)
                    .into_iter()
                    .map(|i| tabs[i].title.clone())
                    .collect();
            kritzl_core::tab_groups::sort_pinned(&mut titles, |t| {
                t == "Chemie" && app.cfg.settings.pinned_tabs.contains(&"n1".to_string())
            });
            titles
        };
        use kritzl_core::library_sort::{SortKey, SortOrder};
        app.sort_tabs(SortOrder {
            key: SortKey::Name,
            ascending: true,
        });
        assert_eq!(shown(&app), ["Analysis", "Biologie", "Chemie"]);
        app.sort_tabs(SortOrder {
            key: SortKey::Modified,
            ascending: false,
        });
        assert_eq!(shown(&app), ["Chemie", "Biologie", "Analysis"]);
        app.sort_tabs(SortOrder {
            key: SortKey::Created,
            ascending: false,
        });
        assert_eq!(shown(&app), ["Analysis", "Biologie", "Chemie"]);
        app.cfg.settings.pinned_tabs = vec!["n1".into()];
        assert_eq!(
            shown(&app),
            ["Chemie", "Analysis", "Biologie"],
            "pinned stays first"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn tab_colors_are_stable_and_readable() {
        assert_eq!(tab_color("woche-1"), tab_color("woche-1"));
        // The open tab's text stays readable on its tint, for every color, light and dark (WCAG AA, 4.5:1).
        let rgb = |c: Color32| [c.r(), c.g(), c.b()];
        for th in [Theme::LIGHT, Theme::DARK] {
            let colors = TAB_COLORS.map(super::rgb);
            for color in colors
                .into_iter()
                .chain(["a", "b", "c", "d"].map(tab_color))
            {
                let ratio = kritzl_core::pen_symbol::contrast(
                    rgb(tab_text(&th, color)),
                    rgb(tab_tint(&th, color)),
                );
                assert!(ratio >= 4.5, "{color:?} dark={}: {ratio}", th.dark);
            }
        }
    }

    #[test]
    fn free_notebook_names_follow_the_title_and_skip_taken_files() {
        let dir =
            std::env::temp_dir().join(format!("kritzl-names-{}-{}", std::process::id(), now_ms()));
        crate::host::fs::create_dir_all(&dir).unwrap();
        crate::host::fs::write(dir.join("Serie 1.kritzel"), b"x").unwrap();
        assert_eq!(free_notebook_name(&dir, "Serie 2", None), "Serie 2.kritzel");
        assert_eq!(
            free_notebook_name(&dir, "serie 1", None),
            "serie 1 (2).kritzel"
        );
        // The notebook's own file does not count as taken when renaming.
        let own = dir.join("Serie 1.kritzel");
        assert_eq!(
            free_notebook_name(&dir, "Serie 1", Some(&own)),
            "Serie 1.kritzel"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn switching_subject_in_ribbon_opens_most_recent_notebook_without_returning_to_library() {
        let root = std::env::temp_dir().join(format!(
            "kritzl-subj-switch-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let mathe_parent = root.join("Mathe");
        let mathe_data = mathe_parent.join("00_Kritzel");
        let subject_parent = root.join("Physik");
        let subject_data = subject_parent.join("00_Kritzel");
        std::fs::create_dir_all(&mathe_data).unwrap();
        std::fs::create_dir_all(&subject_data).unwrap();

        let save = |dir: &Path, id: &str, title: &str, created: i64| -> PathBuf {
            let path = dir.join(format!("{id}.kritzel"));
            let meta: DocMeta = serde_json::from_value(serde_json::json!({
                "id": id, "title": title, "folder": "", "created": created, "modified": created,
                "pages": [{"id": "p1", "w": 595, "h": 842, "tpl": "BLANK"}]
            }))
            .unwrap();
            crate::host::save_notebook(&KritzlFile::new(meta), &path).unwrap();
            path
        };

        let mathe_nb = save(&mathe_data, "m1", "Analysis", 10);
        let subject_first = save(&subject_data, "s1", "Vorlesung 1", 10);
        let subject_recent = save(&subject_data, "s2", "Vorlesung 2", 20);
        let _ = &subject_first;

        let mut locations = kritzl_core::notebook_locations::NotebookLocations::default();
        locations
            .insert(kritzl_core::notebook_locations::NotebookLocation {
                id: "mathe".into(),
                name: "Mathe".into(),
                parent: mathe_parent,
                subdirectory: "00_Kritzel".into(),
                extra: Default::default(),
            })
            .unwrap();
        locations
            .insert(kritzl_core::notebook_locations::NotebookLocation {
                id: "physik".into(),
                name: "Physik".into(),
                parent: subject_parent,
                subdirectory: "00_Kritzel".into(),
                extra: Default::default(),
            })
            .unwrap();
        locations.select(Some("mathe".into())).unwrap();

        let mut cfg = Config {
            locations,
            ..Default::default()
        };
        cfg.settings.one_note_layout = true;
        cfg.settings.show_notebook_navigation = true;

        let mut app = App::build(cfg, crate::pen::PenInput::empty(), None);
        app.lib.mark_opened("s2");
        app.open_wait(&mathe_nb);
        assert_eq!(app.open_path(), Some(mathe_nb.as_path()));

        let ctx = egui::Context::default();
        app.select_location(&ctx, Some("physik".into()));
        assert!(
            app.ribbon_transitioning(),
            "must stay in Ribbon view while switching subjects (never bounce to library)"
        );
        assert!(
            app.uses_notebook_navigation(),
            "section/page sidebar stays visible during subject switch"
        );

        // Wait for the background scan of the subject to complete, then take over the auto-opened notebook.
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while app.lib.is_scanning() && Instant::now() < deadline {
            if app.lib.poll_scan(&ctx) && app.pending_subject_open {
                app.pending_subject_open = false;
                app.try_open_recent_in_location();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.poll_opening_wait();
        assert_eq!(
            app.open_path().map(|path| path.canonicalize().unwrap()),
            Some(subject_recent.canonicalize().unwrap()),
            "must automatically open the most recently opened notebook in the subject"
        );
        assert!(!app.ribbon_transitioning());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn trashing_open_notebook_in_ribbon_opens_neighbor_instead_of_library() {
        let root = std::env::temp_dir().join(format!(
            "kritzl-trash-neighbor-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let data = root.join("_data");
        std::fs::create_dir_all(&data).unwrap();
        let save = |id: &str, title: &str, created: i64| -> PathBuf {
            let path = data.join(format!("{id}.kritzel"));
            let meta: DocMeta = serde_json::from_value(serde_json::json!({
                "id": id, "title": title, "folder": "", "created": created, "modified": created,
                "pages": [{"id": "p1", "w": 595, "h": 842, "tpl": "BLANK"}]
            }))
            .unwrap();
            crate::host::save_notebook(&KritzlFile::new(meta), &path).unwrap();
            path
        };
        let nb1 = save("n1", "Erstes", 10);
        let nb2 = save("n2", "Zweites", 20);
        let mut cfg = Config {
            root: Some(root.clone()),
            ..Default::default()
        };
        cfg.settings.one_note_layout = true;
        cfg.settings.show_notebook_navigation = true;
        let mut app = App::build(cfg, crate::pen::PenInput::empty(), None);
        app.open_wait(&nb1);
        assert_eq!(app.open_path(), Some(nb1.as_path()));

        app.trash_tab(&nb1, "n1").unwrap();
        assert!(
            app.ribbon_transitioning(),
            "stays in Ribbon view while opening neighbor"
        );
        app.poll_opening_wait();
        assert_eq!(
            app.open_path(),
            Some(nb2.as_path()),
            "must switch to the neighboring notebook instead of bouncing to the library"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
