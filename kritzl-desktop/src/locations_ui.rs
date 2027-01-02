//! Native folder picker and linking of local storage locations. The path rules live in the core.
use super::*;
use crate::host::fs;
use crate::onedrive_host::{Account, Provider};
use crate::theme::AppMenu;
use kritzl_core::notebook_locations::{NotebookLocation, NotebookLocations, RemoteFolder};
use std::sync::mpsc;

#[derive(Default)]
pub(super) struct LocationsUi {
    pub open: bool,
    picker: Option<mpsc::Receiver<Option<PathBuf>>>,
    /// The default subfolder was changed in the dialog and is not saved yet.
    subfolder_dirty: bool,
    /// Folders of the Nextcloud client, read once each time the dialog opens (small file).
    client_folders: Option<Vec<kritzl_core::nextcloud_client::ClientFolder>>,
    /// The dialog shows its sign-in page for this cloud; the folder choice follows by itself.
    sign_in: Option<Provider>,
    /// Choose the folder of a subject directly in the cloud.
    remote: Option<RemoteBrowser>,
    /// The dialog is about linking this library folder (`folder_links`) instead of the subjects.
    folder: Option<String>,
}

/// Folder picker in the cloud: current path, its subfolders (read in the background).
struct RemoteBrowser {
    account: Account,
    path: String,
    folders: Vec<String>,
    error: String,
    /// The same folder on this device, kept there by the OneDrive client.
    local: Option<PathBuf>,
    loading: Option<mpsc::Receiver<Listing>>,
}

/// Subfolders, and the local folder of the OneDrive client.
type Listing = (Result<Vec<String>, String>, Option<PathBuf>);

impl RemoteBrowser {
    fn open(ctx: &egui::Context, account: Account, path: String) -> Self {
        let mut browser = RemoteBrowser {
            account,
            path: String::new(),
            folders: vec![],
            error: String::new(),
            local: None,
            loading: None,
        };
        browser.go(ctx, path);
        browser
    }

    /// Switch to `path` and read its subfolders in the background.
    fn go(&mut self, ctx: &egui::Context, path: String) {
        let (tx, rx) = mpsc::channel();
        let (account, target, ctx) = (self.account.clone(), path.clone(), ctx.clone());
        std::thread::spawn(move || {
            let local = (account.provider() == Provider::OneDrive && !target.is_empty())
                .then(|| onedrive_client_path(&target))
                .flatten();
            let result = crate::folder_cloud::FolderCloud::new(account)
                .children(&target)
                .map(|entries| {
                    let mut names: Vec<String> = entries
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|e| e.is_folder && !kritzl_core::folder_sync::ignored(&e.name))
                        .map(|e| e.name)
                        .collect();
                    names.sort_by_key(|n| n.to_lowercase());
                    names
                });
            let _ = tx.send((result, local));
            ctx.request_repaint();
        });
        self.path = path;
        self.folders.clear();
        self.error.clear();
        self.local = None;
        self.loading = Some(rx);
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.loading
            && let Ok((result, local)) = rx.try_recv()
        {
            self.local = local;
            match result {
                Ok(folders) => self.folders = folders,
                Err(error) => self.error = error,
            }
            self.loading = None;
        }
    }
}

enum Action {
    Select(Option<String>),
    Unlink(String),
    Reorder(String, usize),
    /// Take over new PDFs of this subject automatically (on or off).
    ImportPdfs(String, bool),
    Pick,
    Link(PathBuf),
    /// Choose a folder in the cloud (shows the folder picker or, when not signed in, the sign-in page).
    BrowseRemote(Provider),
    LinkRemote(String),
    /// Library folder: sync its link now, or remove the link.
    SyncFolder,
    UnlinkFolder(String),
}

/// Short form "cloud.example.org › 01_Uni/E2" for notices.
fn remote_label(server: &str, path: &str) -> String {
    let host = server.split_once("://").map_or(server, |(_, h)| h);
    if path.trim_matches('/').is_empty() {
        host.to_owned()
    } else {
        format!("{host} › {}", path.trim_matches('/'))
    }
}

/// Hint for a storage location: Nextcloud storage location or a folder synced by the Nextcloud client.
fn nextcloud_note(
    location: Option<&NotebookLocation>,
    dir: &Path,
    client: &[kritzl_core::nextcloud_client::ClientFolder],
) -> Option<String> {
    if let Some(remote) = location.and_then(NotebookLocation::remote) {
        let provider = remote.provider();
        let place = if remote.is_onedrive() {
            remote.path
        } else {
            remote_label(&remote.server, &remote.path)
        };
        return Some(format!("{provider}-Ablage · {place}"));
    }
    let (folder, remote) = crate::nextcloud_client_host::client_folder_of(dir, client)?;
    Some(format!(
        "Nextcloud-Client · {}{}",
        remote_label(&folder.server, &remote),
        if folder.virtual_files {
            " · Dateien auf Abruf"
        } else {
            ""
        }
    ))
}

pub(super) fn location_directory(
    location: &NotebookLocation,
    create: bool,
) -> Result<PathBuf, String> {
    let requested = location.data_path()?;
    let parent = fs::canonicalize(&location.parent).map_err(|error| {
        format!(
            "Fachordner „{}“ ist nicht erreichbar: {error}",
            location.name
        )
    })?;
    if create {
        match fs::create_dir(&requested) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(format!(
                    "Ablageordner konnte nicht angelegt werden: {error}"
                ));
            }
        }
    }
    let directory = fs::canonicalize(&requested).map_err(|error| {
        format!(
            "Ablageordner „{}“ ist nicht erreichbar: {error}",
            requested.display()
        )
    })?;
    if !directory.is_dir() || directory.parent() != Some(parent.as_path()) {
        return Err("Die Ablage muss ein Unterordner des gewählten Fachordners sein.".into());
    }
    Ok(directory)
}

impl App {
    pub(super) fn locations_ui(&mut self, ctx: &egui::Context, th: &Theme) {
        let mut action = None;
        if let Some(result) = self
            .locations_ui
            .picker
            .as_ref()
            .and_then(|rx| match rx.try_recv() {
                Ok(path) => Some(path),
                Err(mpsc::TryRecvError::Disconnected) => Some(None),
                Err(mpsc::TryRecvError::Empty) => None,
            })
        {
            self.locations_ui.picker = None;
            action = result.map(Action::Link);
        }
        if !self.locations_ui.open {
            if let Some(action) = action {
                self.location_action(ctx, action);
            }
            return;
        }
        if self.locations_ui.client_folders.is_none() {
            self.locations_ui.client_folders = Some(crate::nextcloud_client_host::client_folders());
        }
        if let Some(browser) = &mut self.locations_ui.remote {
            browser.poll();
        }
        if let Some(provider) = self.locations_ui.sign_in
            && let Some(account) = self.onedrive.subject_account(provider)
        {
            self.locations_ui.sign_in = None;
            self.onedrive.end_ablage_sign_in();
            let linked = self
                .locations_ui
                .folder
                .as_deref()
                .and_then(|f| self.cfg.locations.linked_folder(f));
            if linked.is_some() {
                // Only the sign-in was missing.
                self.folder_links.run_soon(false);
            } else {
                self.locations_ui.remote = Some(RemoteBrowser::open(ctx, account, String::new()));
            }
        }
        let client = self.locations_ui.client_folders.clone().unwrap_or_default();

        let mut close = false;
        let mut save_error = None;
        let active = self.cfg.locations.active.clone();
        let width = (ctx.content_rect().width() - 56.0).clamp(260.0, 600.0);
        // The look of the newer dialogs (`material::card`, `widgets`), user feedback 2026-12-13.
        let icons = &mut self.icons;
        let modal = crate::material::card(
            ctx,
            th,
            egui::Id::unique("kritzl_notebook_locations"),
            width,
            |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                if let Some(provider) = self.locations_ui.sign_in {
                    let (title, hint) = match (provider, &self.locations_ui.folder) {
                        (Provider::Nextcloud, None) => (
                            "Fach aus der Nextcloud",
                            "Melde dich an, dann wählst du hier den Ordner des Fachs.",
                        ),
                        (Provider::OneDrive, None) => (
                            "Fach aus OneDrive",
                            "Melde dich an, dann wählst du hier den Ordner des Fachs.",
                        ),
                        (Provider::Nextcloud, Some(_)) => (
                            "Bei der Nextcloud anmelden",
                            "Melde dich an, dann wählst du hier den Ordner.",
                        ),
                        (Provider::OneDrive, Some(_)) => (
                            "Bei OneDrive anmelden",
                            "Melde dich an, dann wählst du hier den Ordner.",
                        ),
                    };
                    crate::material::card_title(ui, th, title, Some(hint));
                    let mut client_id = self.cfg.settings.one_drive_client_id.clone();
                    if self
                        .onedrive
                        .ablage_sign_in_ui(ui, ctx, th, icons, &mut client_id)
                    {
                        self.locations_ui.sign_in = None;
                        self.onedrive.end_ablage_sign_in();
                    }
                    if client_id != self.cfg.settings.one_drive_client_id {
                        self.cfg.settings.one_drive_client_id = client_id;
                        save_error = self.cfg.save().err();
                    }
                    return;
                }
                if let Some(browser) = &mut self.locations_ui.remote {
                    let folder = self.locations_ui.folder.as_deref();
                    if remote_browser_ui(ui, ctx, th, icons, browser, folder, &client, &mut action)
                    {
                        self.locations_ui.remote = None;
                    }
                    return;
                }
                if let Some(folder) = &self.locations_ui.folder {
                    match self.cfg.locations.linked_folder(folder) {
                        Some(link) => {
                            let remote = link.target.remote();
                            let sign_in = remote
                                .map(|r| match r.is_onedrive() {
                                    true => Provider::OneDrive,
                                    false => Provider::Nextcloud,
                                })
                                .filter(|p| self.onedrive.subject_account(*p).is_none());
                            let state =
                                (self.folder_links.running(), self.folder_links.problem(link));
                            close =
                                linked_folder_ui(ui, th, icons, link, state, sign_in, &mut action);
                        }
                        None => {
                            let busy = self.locations_ui.picker.is_some();
                            close = link_folder_ui(ui, th, icons, folder, busy, &mut action);
                        }
                    }
                    return;
                }
                let sub = self.cfg.settings.notebook_subfolder.trim().to_string();
                crate::material::card_title(
                    ui,
                    th,
                    "Fächer und Ablagen",
                    Some(&crate::i18n::trs(format!(
                        "Jedes Fach ist ein Ordner, z. B. Mathe. Kritzl legt seine Hefte darin im Unterordner „{}“ ab; \
                         PDFs und andere Unterlagen bleiben, wo sie sind. Das gewählte Fach zeigt die Bibliothek.",
                        if sub.is_empty() { "00_Kritzel" } else { &sub }
                    ))),
                );
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() * 0.5).max(120.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if let Some(root) = &self.cfg.root {
                            let mut path =
                                kritzl_core::file_browser::display_path(&root.join("_data"));
                            if let Some(note) = nextcloud_note(None, &root.join("_data"), &client) {
                                path = format!("{note} · {path}");
                            }
                            if let Some(CardAction::Select) = location_card(
                                ui,
                                th,
                                icons,
                                crate::i18n::t("Kritzl-Ordner"),
                                &path,
                                active.is_none(),
                                None,
                                &mut Vec::new(),
                            ) {
                                action = Some(Action::Select(None));
                            }
                        }
                        let mut rows = Vec::new();
                        let total = self.cfg.locations.entries.len();
                        for (i, location) in self.cfg.locations.entries.iter().enumerate() {
                            let mut path = location
                                .data_path()
                                .map(|p| kritzl_core::file_browser::display_path(&p))
                                .unwrap_or_default();
                            if let Some(note) =
                                nextcloud_note(Some(location), &location.parent, &client)
                            {
                                path = if location.remote().is_some() {
                                    note
                                } else {
                                    format!("{note} · {path}")
                                };
                            }
                            let selected = active.as_deref() == Some(location.id.as_str());
                            let imports = location.imports_pdfs();
                            if imports {
                                path =
                                    format!("{} · {path}", crate::i18n::t("Neue PDFs automatisch"));
                            }
                            match location_card(
                                ui,
                                th,
                                icons,
                                &location.name,
                                &path,
                                selected,
                                Some((&location.id, i, total, imports)),
                                &mut rows,
                            ) {
                                Some(CardAction::Select) => {
                                    action = Some(Action::Select(Some(location.id.clone())))
                                }
                                Some(CardAction::Unlink) => {
                                    action = Some(Action::Unlink(location.id.clone()))
                                }
                                Some(CardAction::ImportPdfs(on)) => {
                                    action = Some(Action::ImportPdfs(location.id.clone(), on))
                                }
                                Some(CardAction::Move(to)) => {
                                    action = Some(Action::Reorder(location.id.clone(), to))
                                }
                                None => {}
                            }
                        }
                        if let Some((from, to)) = location_drop(ui, th, &rows) {
                            action = Some(Action::Reorder(
                                self.cfg.locations.entries[from].id.clone(),
                                to,
                            ));
                        }
                        if self.cfg.locations.entries.is_empty() && self.cfg.root.is_none() {
                            ui.label(
                                egui::RichText::new(crate::i18n::t("Noch kein Fach verknüpft."))
                                    .color(th.muted),
                            );
                        }
                    });
                // For the subject shown in the library; the others have the same switch in their menu.
                if let Some(location) = self
                    .cfg
                    .locations
                    .entries
                    .iter()
                    .find(|l| Some(&l.id) == active.as_ref())
                {
                    let mut on = location.imports_pdfs();
                    if crate::widgets::switch_row(
                        ui,
                        th,
                        &mut on,
                        &crate::i18n::trs(format!(
                            "Neue PDFs in „{}“ automatisch übernehmen",
                            location.name
                        )),
                    )
                    .on_hover_text(crate::i18n::t(IMPORT_PDFS_HINT))
                    .changed()
                    {
                        action = Some(Action::ImportPdfs(location.id.clone(), on));
                    }
                }
                ui.add_space(4.0);
                // Subfolder for new subjects (same setting as under Settings › storage location).
                crate::widgets::row(ui, |ui| {
                    ui.label(
                        egui::RichText::new(crate::i18n::t("Unterordner für neue Fächer"))
                            .font(font(13.0, W::Medium))
                            .color(th.ink),
                    );
                    let edit = crate::widgets::text_field(
                        ui,
                        th,
                        &mut self.cfg.settings.notebook_subfolder,
                        "00_Kritzel",
                        160.0,
                    );
                    if edit.changed() {
                        self.locations_ui.subfolder_dirty = true;
                    }
                    if edit.lost_focus() && self.locations_ui.subfolder_dirty {
                        self.locations_ui.subfolder_dirty = false;
                        if let Err(error) = self.cfg.save() {
                            action = None;
                            ui.label(egui::RichText::new(crate::i18n::tx(&error)).color(th.err));
                        }
                    }
                });
                let valid = kritzl_core::notebook_locations::validate_subdirectory(
                    self.cfg.settings.notebook_subfolder.trim(),
                );
                if let Err(error) = &valid {
                    ui.label(
                        egui::RichText::new(crate::i18n::tx(error))
                            .font(font(12.0, W::Regular))
                            .color(th.err),
                    );
                }
                ui.add_space(6.0);
                crate::widgets::row(ui, |ui| {
                    use crate::widgets::Kind::{Primary, Secondary};
                    let add = crate::widgets::button(
                        ui,
                        th,
                        icons,
                        Primary,
                        Some("m_add"),
                        "Fach hinzufügen …",
                        self.locations_ui.picker.is_none() && valid.is_ok(),
                    )
                    .on_hover_text(crate::i18n::t(
                        "Ordner wählen, z. B. Mathe. Der Unterordner für Hefte wird angelegt.",
                    ));
                    if add.clicked() {
                        action = Some(Action::Pick);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::button(ui, th, icons, Secondary, None, "Fertig", true)
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });
                // Without the cloud's own client, which the tablet does not have.
                crate::widgets::row(ui, |ui| {
                    use crate::widgets::Kind::Secondary;
                    for (provider, label, hint) in [
                        (
                            Provider::OneDrive,
                            "Aus OneDrive …",
                            crate::i18n::t(
                                "Ein Fach direkt aus OneDrive, ohne OneDrive-App (z. B. am Tablet): gleiche Ordner und Dateinamen wie am PC.",
                            ),
                        ),
                        (
                            Provider::Nextcloud,
                            "Aus der Nextcloud …",
                            crate::i18n::t(
                                "Ein Fach direkt aus der Nextcloud, ohne Nextcloud-Client (z. B. am Tablet): gleiche Ordner und Dateinamen wie am PC.",
                            ),
                        ),
                    ] {
                        let from = crate::widgets::button(
                            ui,
                            th,
                            icons,
                            Secondary,
                            Some("r_cloud"),
                            label,
                            valid.is_ok(),
                        );
                        if from.on_hover_text(hint).clicked() {
                            action = Some(Action::BrowseRemote(provider));
                        }
                    }
                });
            },
        );
        if let Some(error) = save_error {
            self.toast(error);
        }
        if close || modal.should_close() {
            self.locations_ui.open = false;
            self.locations_ui.client_folders = None;
            self.locations_ui.remote = None;
            self.locations_ui.sign_in = None;
            if self.locations_ui.folder.take().is_some() {
                // A folder chosen after this would be linked as a subject.
                self.locations_ui.picker = None;
            }
            self.onedrive.end_ablage_sign_in();
            if std::mem::take(&mut self.locations_ui.subfolder_dirty) {
                if let Err(error) = self.cfg.save() {
                    self.toast(error);
                }
            }
        }
        if let Some(action) = action {
            self.location_action(ctx, action);
        }
    }

    /// The dialog for the link of a library folder.
    pub(super) fn open_folder_link(&mut self, folder: String) {
        self.locations_ui = LocationsUi {
            open: true,
            folder: Some(folder),
            ..Default::default()
        };
    }

    pub(super) fn select_location(&mut self, ctx: &egui::Context, id: Option<String>) {
        self.location_action(ctx, Action::Select(id));
    }

    fn location_action(&mut self, ctx: &egui::Context, action: Action) {
        let mut locations = self.cfg.locations.clone();
        let result = match action {
            Action::Reorder(id, to) => {
                if locations.move_to(&id, to) {
                    self.store_locations(Some(ctx), locations, false)
                } else {
                    Ok(())
                }
            }
            Action::ImportPdfs(id, on) => {
                if let Some(location) = locations.entries.iter_mut().find(|l| l.id == id) {
                    location.set_imports_pdfs(on);
                }
                // Only a mark in the configuration: the library stays as it is.
                let previous = std::mem::replace(&mut self.cfg.locations, locations);
                self.pdf_inbox.check_soon();
                ctx.request_repaint();
                self.cfg
                    .save()
                    .inspect_err(|_| self.cfg.locations = previous)
            }
            Action::Select(id) => locations
                .select(id)
                .and_then(|()| self.store_locations(Some(ctx), locations, true)),
            Action::Unlink(id) => {
                // Subject directly in the cloud: the bookmark goes away, the local copy stays (nothing is deleted).
                if let Some(location) = locations.entries.iter().find(|l| l.id == id)
                    && location.remote().is_some()
                {
                    self.ablage.cancel_for(&id);
                    crate::nextcloud_ablage::forget(&id);
                    self.toast(format!(
                        "Verknüpfung gelöst. Die lokale Kopie bleibt unter {}.",
                        location.parent.display()
                    ));
                }
                locations.unlink(&id);
                self.store_locations(Some(ctx), locations, false)
            }
            Action::Pick => {
                let (tx, rx) = mpsc::channel();
                let ctx = ctx.clone();
                let title = match self.locations_ui.folder {
                    Some(_) => "Ordner wählen",
                    None => "Fachordner wählen (z. B. Mathe)",
                };
                std::thread::spawn(move || {
                    let picked = crate::dialoge::pick_folder(title);
                    let _ = tx.send(picked);
                    ctx.request_repaint();
                });
                self.locations_ui.picker = Some(rx);
                Ok(())
            }
            Action::Link(parent) => {
                self.locations_ui.remote = None;
                match self.locations_ui.folder.clone() {
                    Some(folder) => self.link_library_folder(folder, None, parent),
                    None => self.link_location(locations, parent),
                }
            }
            Action::BrowseRemote(provider) => {
                match self.onedrive.subject_account(provider) {
                    Some(account) => {
                        self.locations_ui.remote =
                            Some(RemoteBrowser::open(ctx, account, String::new()));
                    }
                    None => {
                        // Sign in first, on a page of this dialog (only for storage locations; the Kritzl folder
                        // keeps syncing as before).
                        self.locations_ui.sign_in = Some(provider);
                        self.onedrive.begin_ablage_sign_in(provider);
                    }
                }
                Ok(())
            }
            Action::LinkRemote(path) => {
                let account = self.locations_ui.remote.take().map(|b| b.account);
                match (account, self.locations_ui.folder.clone()) {
                    (Some(account), Some(folder)) => {
                        let path = path.trim_matches('/').to_owned();
                        let remote = crate::folder_cloud::remote_folder(&account, path);
                        self.link_library_folder(folder, Some(remote), PathBuf::new())
                    }
                    (Some(account), None) => self.link_remote(locations, &account, path),
                    (None, _) => Ok(()),
                }
            }
            Action::SyncFolder => {
                self.folder_links.run_soon(false);
                ctx.request_repaint();
                Ok(())
            }
            Action::UnlinkFolder(folder) => self.unlink_folder(&folder),
        };
        if let Err(error) = result {
            self.toast(error);
        }
    }

    /// Links a library folder with a folder in the cloud (`remote`, with a local copy) or on this device (`parent`).
    fn link_library_folder(
        &mut self,
        folder: String,
        remote: Option<RemoteFolder>,
        parent: PathBuf,
    ) -> Result<(), String> {
        let subdirectory = match self.cfg.settings.notebook_subfolder.trim() {
            "" => "00_Kritzel".to_string(),
            name => name.to_string(),
        };
        let id = format!("location-{}", now_ms());
        let last = match &remote {
            Some(remote) => remote.path.rsplit('/').next().map(str::to_owned),
            None => parent.file_name().map(|n| n.to_string_lossy().into_owned()),
        };
        let name = last
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Ordner".into());
        let parent = match &remote {
            Some(_) => crate::nextcloud_ablage::mirror_dir(&id, &name)
                .ok_or("Kein Ordner für die lokale Kopie.")?,
            None => parent,
        };
        let mut target = NotebookLocation {
            id,
            name,
            parent,
            subdirectory,
            extra: Default::default(),
        };
        target.set_remote(remote.as_ref());
        self.link_folder(folder.clone(), target)?;
        let leaf = folder.rsplit('/').next().unwrap_or(&folder).to_owned();
        self.toast(format!("„{leaf}“ verknüpft · wird abgeglichen …"));
        Ok(())
    }

    /// Links the chosen subject folder with the configured subfolder (default `00_Kritzel`).
    pub(super) fn link_location(
        &mut self,
        mut locations: NotebookLocations,
        parent: PathBuf,
    ) -> Result<(), String> {
        let subdirectory = match self.cfg.settings.notebook_subfolder.trim() {
            "" => "00_Kritzel".to_string(),
            name => name.to_string(),
        };
        let name = parent
            .file_name()
            .map_or_else(|| "Fach".into(), |n| n.to_string_lossy().into_owned());
        let mut location = NotebookLocation {
            id: format!("location-{}", now_ms()),
            name: name.clone(),
            parent,
            subdirectory: subdirectory.clone(),
            extra: Default::default(),
        };
        let directory = location_directory(&location, true)?;
        location.parent = directory
            .parent()
            .ok_or("Ablageordner hat keinen Fachordner.")?
            .to_path_buf();
        locations.insert(location)?;
        self.store_locations(None, locations, false)?;
        self.toast(format!(
            "Fach „{name}“ verknüpft · Hefte in {name}/{subdirectory}"
        ));
        Ok(())
    }

    /// Subject directly in the cloud: local copy of the folder there under the program data, linked with this folder.
    /// The first sync then downloads everything (starts when switching to the subject).
    fn link_remote(
        &mut self,
        mut locations: NotebookLocations,
        account: &Account,
        path: String,
    ) -> Result<(), String> {
        let subdirectory = match self.cfg.settings.notebook_subfolder.trim() {
            "" => "00_Kritzel".to_string(),
            name => name.to_string(),
        };
        let remote = crate::folder_cloud::remote_folder(account, path.trim_matches('/').to_owned());
        let name = remote
            .path
            .rsplit('/')
            .next()
            .filter(|n| !n.is_empty())
            .map_or_else(|| remote.provider().to_owned(), str::to_owned);
        let id = format!("location-{}", now_ms());
        let mirror = crate::nextcloud_ablage::mirror_dir(&id, &name)
            .ok_or("Kein Ordner für die lokale Kopie.")?;
        fs::create_dir_all(&mirror).map_err(|e| format!("Lokale Kopie anlegen: {e}"))?;
        let mut location = NotebookLocation {
            id,
            name: name.clone(),
            parent: mirror,
            subdirectory,
            extra: Default::default(),
        };
        location.set_remote(Some(&remote));
        let directory = location_directory(&location, true)?;
        location.parent = directory
            .parent()
            .ok_or("Ablageordner hat keinen Fachordner.")?
            .to_path_buf();
        locations.insert(location)?;
        self.store_locations(None, locations, false)?;
        self.toast(format!(
            "{}-Ordner „{name}“ verknüpft · wird geladen …",
            remote.provider()
        ));
        Ok(())
    }

    fn store_locations(
        &mut self,
        ctx: Option<&egui::Context>,
        locations: NotebookLocations,
        close: bool,
    ) -> Result<(), String> {
        let active = self.cfg.locations.active().ok().flatten();
        let next_active = locations.active().ok().flatten();
        let switching = self.cfg.locations.active != locations.active;
        let refresh = switching || active != next_active;
        let stay_in_document = switching
            && self.cfg.settings.one_note_layout
            && (self.document_open() || self.ribbon_transitioning());
        if switching {
            self.save_documents()?;
        }
        let previous = std::mem::replace(&mut self.cfg.locations, locations);
        if let Err(error) = self.cfg.save() {
            self.cfg.locations = previous;
            return Err(error);
        }
        if switching {
            self.retire_location_editor();
            self.opening = None;
            self.tab_group.clear();
            self.tab_synced = None;
        }
        if refresh || (close && !self.document_open()) {
            self.refresh_library_location_with(ctx);
        } else {
            self.sync_library_subjects();
        }
        if stay_in_document {
            if (!self.lib.is_scanning() || self.lib.has_cached_scan())
                && self.try_open_recent_in_location()
            {
                self.pending_subject_open = false;
                self.subject_switch_since = None;
            } else if self.lib.is_scanning() {
                self.pending_subject_open = true;
                self.opening_in_ribbon = true;
                self.subject_switch_since = Some(Instant::now());
            } else {
                self.pending_subject_open = false;
                self.opening_in_ribbon = false;
                self.subject_switch_since = None;
            }
        } else if switching {
            self.pending_subject_open = false;
            self.opening_in_ribbon = false;
            self.subject_switch_since = None;
        }
        if close {
            self.lib.close_subjects();
            self.locations_ui.open = false;
        }
        Ok(())
    }
}

pub(super) struct LocationDrag(pub usize);

pub(super) fn location_drop(ui: &egui::Ui, th: &Theme, rows: &[Rect]) -> Option<(usize, usize)> {
    let from = egui::DragAndDrop::payload::<LocationDrag>(ui.ctx())?.0;
    rows.get(from)?;
    let area = rows
        .first()?
        .union(*rows.last()?)
        .expand2(vec2(0., 4.))
        .intersect(ui.clip_rect());
    let pos = ui.input(|i| i.pointer.interact_pos())?;
    let (gap, marker) = crate::drag_order::drop_in_line(rows, area, pos, true)?;
    let to = crate::drag_order::moved_to(from, gap)?;
    ui.painter().rect_filled(marker, 2.0, th.acc);
    if ui.input(|i| i.pointer.any_released()) {
        egui::DragAndDrop::clear_payload(ui.ctx());
        Some((from, to))
    } else {
        None
    }
}

pub(super) fn location_order_handle(
    ui: &egui::Ui,
    th: &Theme,
    rect: Rect,
    id: &str,
    index: usize,
    count: usize,
) {
    if count < 2 {
        return;
    }
    let drag = ui.interact(rect, ui.scope_id().with((id, index)), egui::Sense::drag());
    drag.dnd_set_drag_payload(LocationDrag(index));
    drag.on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text(crate::i18n::t("Fach verschieben"));
    for dy in [-4.0, 0.0, 4.0] {
        let pos = rect.center() + vec2(0.0, dy);
        ui.painter().line_segment(
            [pos - vec2(5.0, 0.0), pos + vec2(5.0, 0.0)],
            Stroke::new(1.5, th.muted),
        );
    }
}

fn location_order_buttons(
    ui: &mut egui::Ui,
    th: &Theme,
    icons: &mut crate::icons::Icons,
    index: usize,
    count: usize,
) -> Option<usize> {
    for (to, icon, label) in [
        (index.checked_sub(1), "r_up", "Nach oben"),
        (
            (index + 1 < count).then_some(index + 1),
            "r_down",
            "Nach unten",
        ),
    ] {
        if crate::editor::menu_row(ui, icons, th, icon, label, "", to.is_some()).clicked()
            && to.is_some()
        {
            return to;
        }
    }
    None
}

enum CardAction {
    Select,
    Unlink,
    Move(usize),
    ImportPdfs(bool),
}

const IMPORT_PDFS_HINT: &str = "Jede PDF im Fachordner und seinen Unterordnern wird einmal ein Heft, auch die schon vorhandenen. Die PDF-Dateien bleiben unverändert.";

/// Card of a subject: name, path of the storage location, active mark and a menu (order, take over PDFs, unlink).
#[allow(clippy::too_many_arguments)]
fn location_card(
    ui: &mut egui::Ui,
    th: &Theme,
    icons: &mut crate::icons::Icons,
    name: &str,
    path: &str,
    active: bool,
    location: Option<(&str, usize, usize, bool)>,
    rows: &mut Vec<Rect>,
) -> Option<CardAction> {
    let width = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(width, 62.0), egui::Sense::click());
    let fill = if active {
        th.accc
    } else if resp.hovered() {
        th.surface2
    } else {
        th.surface
    };
    ui.painter().rect(
        r,
        14.0,
        fill,
        Stroke::new(
            if active { 1.5 } else { 1.0 },
            if active { th.acc } else { th.line },
        ),
        egui::StrokeKind::Inside,
    );
    let dot = pos2(r.left() + 24.0, r.center().y);
    ui.painter()
        .circle_filled(dot, 7.0, if active { th.acc } else { th.line2 });
    if active {
        ui.painter().circle_filled(dot, 3.0, th.onacc);
    }
    let text_w = r.width()
        - 56.0
        - if location.is_some() { 96.0 } else { 0.0 }
        - if active { 64.0 } else { 0.0 };
    let line = |text: &str, size: f32, weight: W, color: Color32| {
        let mut job =
            egui::text::LayoutJob::simple_singleline(text.into(), font(size, weight), color);
        job.wrap = egui::text::TextWrapping {
            max_width: text_w.max(20.0),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        ui.painter().layout_job(job)
    };
    let title = line(name, 15.0, W::Semi, th.ink);
    ui.painter()
        .galley(pos2(r.left() + 44.0, r.top() + 11.0), title, th.ink);
    let sub = line(path, 12.0, W::Regular, th.muted);
    ui.painter()
        .galley(pos2(r.left() + 44.0, r.top() + 33.0), sub, th.muted);
    let mut act = None;
    let mut right = r.right() - 12.0;
    if let Some((id, i, count, imports)) = location {
        rows.push(r);
        let more = Rect::from_center_size(pos2(right - 24.0, r.center().y), vec2(48.0, 48.0));
        let more_resp = ui
            .interact(
                more,
                ui.scope_id().with(("location_more", id)),
                egui::Sense::click(),
            )
            .on_hover_text(crate::i18n::t("Mehr"));
        if more_resp.hovered() {
            ui.painter().circle_filled(more.center(), 16.0, th.line);
        }
        ui.painter().text(
            more.center(),
            Align2::CENTER_CENTER,
            "⋯",
            font(18.0, W::Semi),
            th.muted,
        );
        egui::Popup::menu(&more_resp).app_menu().show(|ui| {
            if let Some(to) = location_order_buttons(ui, th, icons, i, count) {
                act = Some(CardAction::Move(to));
                ui.close();
            }
            if crate::editor::menu_toggle(
                ui,
                icons,
                th,
                "r_pdf",
                "Neue PDFs automatisch übernehmen",
                imports,
            )
            .on_hover_text(crate::i18n::t(IMPORT_PDFS_HINT))
            .clicked()
            {
                act = Some(CardAction::ImportPdfs(!imports));
                ui.close();
            }
            if crate::editor::menu_row(ui, icons, th, "r_close", "Verknüpfung lösen", "", true)
                .on_hover_text(crate::i18n::t(
                    "Ordner und Hefte bleiben erhalten; Kritzl zeigt das Fach nur nicht mehr an.",
                ))
                .clicked()
            {
                act = Some(CardAction::Unlink);
            }
        });
        let grip = Rect::from_center_size(more.center() - vec2(48.0, 0.0), more.size());
        location_order_handle(ui, th, grip, "location_card", i, count);
        right -= 96.0;
    }
    if active {
        let pill =
            egui::Rect::from_min_size(pos2(right - 56.0, r.center().y - 11.0), vec2(56.0, 22.0));
        ui.painter().rect_filled(pill, 11.0, th.acc);
        ui.painter().text(
            pill.center(),
            Align2::CENTER_CENTER,
            crate::i18n::t("Aktiv"),
            font(11.5, W::Semi),
            th.onacc,
        );
    }
    if resp.clicked() && act.is_none() && !active {
        act = Some(CardAction::Select);
    }
    resp.on_hover_text(path);
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independently_named_locations_preserve_paths_and_never_fall_back_when_offline() {
        let base = std::env::temp_dir().join(format!(
            "kritzl-locations-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let parent_a = base.join("Mathe");
        let parent_b = base.join("Physik");
        fs::create_dir_all(&parent_a).unwrap();
        fs::create_dir_all(&parent_b).unwrap();
        let mut cfg = Config::from_json(serde_json::json!({
            "root": base.join("Alt"),
            "futureConfig": true
        }));
        let make = |id: &str, parent: &Path, name: &str| NotebookLocation {
            id: id.into(),
            name: parent.file_name().unwrap().to_string_lossy().into_owned(),
            parent: parent.to_path_buf(),
            subdirectory: name.into(),
            extra: Default::default(),
        };
        let math = make("math", &parent_a, "01_Kritzel");
        let physics = make("physics", &parent_b, "00_Notizen");
        let a = location_directory(&math, true).unwrap();
        let b = location_directory(&physics, true).unwrap();
        cfg.locations.insert(math).unwrap();
        cfg.locations.insert(physics).unwrap();
        for (directory, title) in [(&a, "Mathematik Woche 1"), (&b, "Physik Woche 1")] {
            let meta: DocMeta = serde_json::from_value(serde_json::json!({
                "id":"w1","title":title,"pages":[{"id":"p1","w":595,"h":842,"tpl":"LINED"}]
            }))
            .unwrap();
            crate::host::save_notebook(&KritzlFile::new(meta), &directory.join("w1.kritzel"))
                .unwrap();
        }
        cfg = Config::from_json(cfg.json());
        let mut lib = Library::new();
        lib.set_location(cfg.data_directory().unwrap(), Some("Physik".into()));
        assert_eq!(lib.split_candidates("")[0].meta.title, "Physik Woche 1");
        cfg.locations.select(Some("math".into())).unwrap();
        lib.set_location(cfg.data_directory().unwrap(), Some("Mathe".into()));
        assert_eq!(lib.split_candidates("")[0].meta.title, "Mathematik Woche 1");
        assert_eq!(lib.split_candidates("")[0].path, a.join("w1.kritzel"));
        fs::remove_file(a.join("w1.kritzel")).unwrap();
        fs::remove_dir(&a).unwrap();
        assert!(cfg.data_directory().is_err());
        assert_eq!(cfg.locations.active.as_deref(), Some("math"));
        assert!(cfg.json()["futureConfig"].as_bool().unwrap());
        assert!(!parent_a.join("01_Kritzel").exists());
        cfg.locations.select(None).unwrap();
        assert_eq!(
            cfg.data_directory().unwrap(),
            Some(base.join("Alt").join("_data"))
        );
        fs::remove_file(b.join("w1.kritzel")).unwrap();
        fs::remove_dir(&b).unwrap();
        fs::remove_dir(parent_a).unwrap();
        fs::remove_dir(parent_b).unwrap();
        fs::remove_dir(base).unwrap();
    }
}

/// Local folder of the Nextcloud client for a Nextcloud path, if it is already synced on this device.
fn client_local_path(
    server: &str,
    remote: &str,
    client: &[kritzl_core::nextcloud_client::ClientFolder],
) -> Option<PathBuf> {
    let remote = remote.trim_matches('/');
    client
        .iter()
        .filter(|f| f.server.eq_ignore_ascii_case(server.trim_end_matches('/')))
        .filter_map(|f| {
            let rest = if f.target_path.is_empty() {
                remote
            } else if remote == f.target_path {
                ""
            } else {
                remote.strip_prefix(&format!("{}/", f.target_path))?
            };
            let path = if rest.is_empty() {
                PathBuf::from(&f.local_path)
            } else {
                rest.split('/')
                    .fold(PathBuf::from(&f.local_path), |p, part| p.join(part))
            };
            path.is_dir().then_some(path)
        })
        .next()
}

/// Local folder of the OneDrive client for a folder in OneDrive (Windows names it in the environment).
fn onedrive_client_path(remote: &str) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    ["OneDriveConsumer", "OneDriveCommercial", "OneDrive"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|root| {
            remote
                .split('/')
                .fold(PathBuf::from(root), |p, part| p.join(part))
        })
        .find(|p| p.is_dir())
}

/// First page for a library folder without a link: where is the other folder? Returns `true` to close.
fn link_folder_ui(
    ui: &mut egui::Ui,
    th: &Theme,
    icons: &mut crate::icons::Icons,
    folder: &str,
    busy: bool,
    action: &mut Option<Action>,
) -> bool {
    use crate::widgets::Kind::{Primary, Secondary};
    use crate::widgets::button;
    let leaf = folder.rsplit('/').next().unwrap_or(folder);
    crate::material::card_title(
        ui,
        th,
        &crate::i18n::trs(format!("„{leaf}“ verknüpfen")),
        Some(crate::i18n::t(
            "PDFs aus dem verknüpften Ordner werden hier von selbst zu Heften. Die Hefte liegen auch dort, im \
             Unterordner 00_Kritzel, und gleichen sich in beide Richtungen ab.",
        )),
    );
    for (provider, icon, label) in [
        (Provider::OneDrive, "r_cloud", "Ordner in OneDrive …"),
        (Provider::Nextcloud, "r_cloud", "Ordner in der Nextcloud …"),
    ] {
        let kind = match provider {
            Provider::OneDrive => Primary,
            Provider::Nextcloud => Secondary,
        };
        if button(ui, th, icons, kind, Some(icon), label, true).clicked() {
            *action = Some(Action::BrowseRemote(provider));
        }
    }
    // The tablet has no folder that a cloud's client keeps up to date.
    if !cfg!(target_os = "android") {
        let local = button(
            ui,
            th,
            icons,
            Secondary,
            Some("r_folder"),
            "Ordner auf diesem Gerät …",
            !busy,
        );
        let hint = crate::i18n::t(
            "Auch ein Ordner, den die OneDrive-App von Windows hier bereithält. Das geht ohne Anmeldung in Kritzl.",
        );
        if local.on_hover_text(hint).clicked() {
            *action = Some(Action::Pick);
        }
    }
    ui.add_space(6.0);
    button(ui, th, icons, Secondary, None, "Abbrechen", true).clicked()
}

/// Page of a linked library folder: where it leads, whether it works, sync now and unlink. Returns `true` to close.
fn linked_folder_ui(
    ui: &mut egui::Ui,
    th: &Theme,
    icons: &mut crate::icons::Icons,
    link: &kritzl_core::notebook_locations::LinkedFolder,
    (running, problem): (bool, Option<&str>),
    sign_in: Option<Provider>,
    action: &mut Option<Action>,
) -> bool {
    use crate::widgets::Kind::{Primary, Secondary};
    use crate::widgets::button;
    let leaf = link.folder.rsplit('/').next().unwrap_or(&link.folder);
    let place = match link.target.remote() {
        Some(remote) => remote_label(&remote.server, &remote.path),
        None => kritzl_core::file_browser::display_path(&link.target.parent),
    };
    crate::material::card_title(ui, th, leaf, Some(&place));
    let (text, color) = match (running, sign_in, problem) {
        (true, ..) => (crate::i18n::t("Wird abgeglichen …"), th.muted),
        (_, Some(_), _) => (crate::i18n::t("Nicht angemeldet."), th.err),
        (_, _, Some(problem)) => (problem, th.err),
        _ => (
            crate::i18n::t(
                "Neue PDFs werden zu Heften, und die Hefte gleichen sich ab: jede Minute, solange die Bibliothek offen ist.",
            ),
            th.muted,
        ),
    };
    ui.label(
        egui::RichText::new(text)
            .font(font(13.0, W::Regular))
            .color(color),
    );
    ui.add_space(6.0);
    crate::widgets::row(ui, |ui| {
        match sign_in {
            Some(provider) => {
                if button(ui, th, icons, Primary, None, "Anmelden", true).clicked() {
                    *action = Some(Action::BrowseRemote(provider));
                }
            }
            None => {
                if button(ui, th, icons, Primary, None, "Jetzt abgleichen", !running).clicked() {
                    *action = Some(Action::SyncFolder);
                }
            }
        }
        let unlink = button(ui, th, icons, Secondary, None, "Verknüpfung lösen", true)
            .on_hover_text(crate::i18n::t(
                "Alle Hefte und PDFs bleiben auf beiden Seiten.",
            ));
        if unlink.clicked() {
            *action = Some(Action::UnlinkFolder(link.folder.clone()));
        }
    });
    button(ui, th, icons, Secondary, None, "Fertig", true).clicked()
}

/// Folder picker in the cloud. Returns `true` if it should close.
#[allow(clippy::too_many_arguments)]
fn remote_browser_ui(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    th: &Theme,
    icons: &mut crate::icons::Icons,
    browser: &mut RemoteBrowser,
    folder: Option<&str>,
    client: &[kritzl_core::nextcloud_client::ClientFolder],
    action: &mut Option<Action>,
) -> bool {
    use crate::widgets::Kind::{Primary, Secondary};
    use crate::widgets::button;
    let mut go_to: Option<String> = None;
    let mut cancel = false;
    let place: RemoteFolder =
        crate::folder_cloud::remote_folder(&browser.account, browser.path.clone());
    crate::material::card_title(
        ui,
        th,
        if place.is_onedrive() {
            "OneDrive-Ordner wählen"
        } else {
            "Nextcloud-Ordner wählen"
        },
        Some(crate::i18n::t(if folder.is_some() {
            "Wähle den Ordner mit deinen PDFs. Kritzl legt eine Kopie des ganzen Ordners auf dieses Gerät und gleicht sie ab."
        } else {
            "Wähle das Fach, z. B. Physik 2. Kritzl legt eine Kopie des ganzen Ordners (auch PDFs) auf dieses Gerät und \
             gleicht sie ab; die Hefte liegen darin im Unterordner wie am PC."
        })),
    );
    // Breadcrumbs: account › folder › subfolder
    ui.horizontal_wrapped(|ui| {
        let host = remote_label(&place.server, "");
        if ui.link(host).clicked() {
            go_to = Some(String::new());
        }
        let mut acc = String::new();
        for part in browser.path.split('/').filter(|p| !p.is_empty()) {
            ui.label(egui::RichText::new("›").color(th.muted));
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(part);
            if ui.link(part).clicked() {
                go_to = Some(acc.clone());
            }
        }
    });
    // Is the folder already available here via the cloud's client? Then better link the local folder.
    let local = if browser.path.is_empty() {
        None
    } else if !place.is_onedrive() {
        client_local_path(&place.server, &browser.path, client)
    } else {
        browser.local.clone()
    };
    if let Some(local) = local {
        ui.label(
            egui::RichText::new(crate::i18n::trs(format!(
                "Dieser Ordner ist auf diesem Gerät schon über den {}-Client da ({}). Dann besser den lokalen Ordner \
                 verknüpfen, sonst liegt er doppelt hier.",
                place.provider(),
                kritzl_core::file_browser::display_path(&local)
            )))
            .font(font(12.5, W::Regular))
            .color(th.acc),
        );
        if button(
            ui,
            th,
            icons,
            Secondary,
            Some("r_folder"),
            "Lokalen Ordner verknüpfen",
            true,
        )
        .clicked()
        {
            *action = Some(Action::Link(local));
        }
    }
    // Always the same height: the dialog does not change its size from folder to folder.
    let height = (ctx.content_rect().height() * 0.4).clamp(120.0, 300.0);
    crate::wheel_scroll::vertical(
        ui,
        "locations_list",
        egui::ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, false]),
        |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let note = |ui: &mut egui::Ui, text: &str, color: Color32| {
                ui.label(
                    egui::RichText::new(crate::i18n::tx(text))
                        .font(font(13.0, W::Regular))
                        .color(color),
                );
            };
            if browser.loading.is_some() {
                note(ui, "Lädt …", th.muted);
            } else if !browser.error.is_empty() {
                note(ui, &browser.error, th.err);
            } else if browser.folders.is_empty() {
                note(ui, "Keine Unterordner.", th.muted);
            }
            for name in &browser.folders {
                let extra = crate::new_menu::Extra {
                    unfolded: Some(false),
                    ..Default::default()
                };
                if crate::new_menu::row(ui, th, icons, "r_folder", name, extra).clicked() {
                    go_to = Some(if browser.path.is_empty() {
                        name.clone()
                    } else {
                        format!("{}/{name}", browser.path)
                    });
                }
            }
        },
    );
    ui.add_space(6.0);
    crate::widgets::row(ui, |ui| {
        // Up through the folders, then back to the subjects.
        if button(ui, th, icons, Secondary, None, "Zurück", true).clicked() {
            match browser.path.rsplit_once('/') {
                Some((parent, _)) => go_to = Some(parent.to_owned()),
                None if browser.path.is_empty() => cancel = true,
                None => go_to = Some(String::new()),
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ready = !browser.path.is_empty() && browser.loading.is_none();
            let link = button(
                ui,
                th,
                icons,
                Primary,
                None,
                "Diesen Ordner verknüpfen",
                ready,
            )
            .on_hover_text(crate::i18n::t(
                "Das ganze Konto lässt sich nicht verknüpfen, nur ein Ordner darin.",
            ));
            if link.clicked() {
                *action = Some(Action::LinkRemote(browser.path.clone()));
            }
        });
    });
    if let Some(path) = go_to {
        browser.go(ctx, path);
    }
    cancel
}

#[cfg(test)]
mod nextcloud_tests {
    use super::*;

    #[test]
    fn a_remote_folder_maps_back_to_the_local_client_folder() {
        let dir = std::env::temp_dir().join(format!("kritzl-loc-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Uni").join("E2")).unwrap();
        let local = dir
            .join("Uni")
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let client = vec![kritzl_core::nextcloud_client::ClientFolder {
            server: "https://cloud.example.org".into(),
            user: "anna".into(),
            display_name: String::new(),
            local_path: local,
            target_path: "01_Uni".into(),
            virtual_files: false,
            paused: false,
        }];
        assert_eq!(
            client_local_path("https://cloud.example.org/", "01_Uni/E2", &client),
            Some(dir.join("Uni").join("E2"))
        );
        assert_eq!(
            client_local_path("https://cloud.example.org", "01_Uni/Fehlt", &client),
            None
        );
        assert_eq!(
            client_local_path("https://andere.org", "01_Uni/E2", &client),
            None
        );
        assert_eq!(
            remote_label("https://cloud.example.org", "/a/b/"),
            "cloud.example.org › a/b"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
