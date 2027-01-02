//! "Mit einem Ordner verknüpfen" (host part): a folder of the library, e.g. "linalg › test", linked with a folder in
//! OneDrive, in the Nextcloud or on this device. New PDFs there become notebooks in the library folder; its notebooks
//! lie in the subfolder `00_Kritzel` of the linked folder and go both ways. Rules in the core
//! (`kritzl_core::folder_link`).
//!
//! The parts are those of a linked subject: `nextcloud_ablage::sync` keeps a local copy of the cloud folder,
//! `pdf_inbox` turns its PDFs into notebooks. New is only the exchange between that copy and the library. Everything
//! runs on one background thread, never while a document is open; a frame only compares a few values.
use super::*;
use crate::folder_cloud::{self, FolderCloud};
use crate::nextcloud_ablage::{self as ablage, Hooks};
use crate::onedrive_host::{Account, Provider, debug_log};
use kritzl_core::folder_link::{self as rules, Bookmarks, Pair, Side, Step, Version};
use kritzl_core::library::in_folder_tree;
use kritzl_core::notebook_locations::{LinkedFolder, NotebookLocation};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

/// What one run did for one linked folder.
#[derive(Debug, Default)]
struct Outcome {
    /// New notebooks from PDFs.
    pdfs: usize,
    /// Notebooks that came into the library or were replaced there, and those that went out.
    arrived: usize,
    sent: usize,
    removed: usize,
    /// Deleted in the linked folder: the app moves them into the trash.
    trash: Vec<String>,
    conflicts: Vec<String>,
    failed: Vec<String>,
}

/// Notebook files read before, so that a run only opens what changed: size, time, ID and folder.
type Read = HashMap<PathBuf, (u64, i64, String, String)>;

/// Survives from run to run.
#[derive(Default)]
struct Memory {
    read: Read,
    failures: HashMap<String, pdf_inbox::Failures>,
}

struct Job {
    rx: mpsc::Receiver<Vec<(LinkedFolder, Result<Outcome, String>)>>,
    cancel: Arc<AtomicBool>,
    quiet: bool,
}

#[derive(Default)]
pub(super) struct FolderLinks {
    job: Option<Job>,
    memory: Arc<Mutex<Memory>>,
    /// A document is open: the next PDF waits.
    rest: Arc<AtomicBool>,
    last: Option<Instant>,
    /// Run at the next opportunity; `false`: the user asked for it and wants to hear the result.
    due: Option<bool>,
    /// Why a link does not work at the moment, by the ID of its target.
    problems: HashMap<String, String>,
}

impl FolderLinks {
    pub fn run_soon(&mut self, quiet: bool) {
        self.due = Some(quiet && self.due.unwrap_or(true));
    }

    /// Folders of the library are about to change: a running exchange must not take that for deleted notebooks.
    pub fn stop(&self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    pub fn problem(&self, link: &LinkedFolder) -> Option<&str> {
        self.problems.get(&link.target.id).map(String::as_str)
    }

    /// The link is gone. Nothing is deleted.
    pub fn forget(&mut self, link: &LinkedFolder) {
        self.stop();
        self.problems.remove(&link.target.id);
        ablage::forget(&link.target.id);
        if let Some(file) = bookmark_file(&link.target.id) {
            let _ = std::fs::remove_file(file);
        }
    }
}

fn bookmark_file(id: &str) -> Option<PathBuf> {
    ablage::base_dir().map(|dir| dir.join(format!("{id}.hefte.json")))
}

/// Bookmarks of this library; those of another one do not count.
fn load_bookmarks(id: &str, library: &str) -> Bookmarks {
    bookmark_file(id)
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .filter(|b: &Bookmarks| b.library == library)
        .unwrap_or_else(|| Bookmarks {
            library: library.to_owned(),
            ..Default::default()
        })
}

fn save_bookmarks(id: &str, bookmarks: &Bookmarks) -> Result<(), String> {
    let file = bookmark_file(id).ok_or("Kein Ordner für die Merkliste.")?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = file.with_extension("json.tmp");
    let text = serde_json::to_string(bookmarks).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, &file))
        .map_err(|e| e.to_string())
}

fn version(path: &Path) -> Option<Version> {
    let meta = std::fs::metadata(path).ok()?;
    Some(Version {
        name: path.file_name()?.to_string_lossy().into_owned(),
        size: meta.len(),
        mtime: ablage::mtime_ms(&meta),
    })
}

struct Found {
    id: String,
    folder: String,
    version: Version,
}

/// The notebooks in a directory, and whether all of them could be read.
fn scan(dir: &Path, read: &mut Read) -> Result<(Vec<Found>, bool), String> {
    let mut found = Vec::new();
    let mut complete = true;
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Only in the cloud (Nextcloud client): not downloaded for this.
        let cloud_only = name.ends_with(".kritzel.nextcloud")
            || (name.ends_with(".kritzel")
                && crate::nextcloud_client_host::is_dehydrated(&path, &name));
        if cloud_only {
            complete = false;
            continue;
        }
        if !name.ends_with(".kritzel") {
            continue;
        }
        let Some(version) = version(&path) else {
            complete = false;
            continue;
        };
        let known = read
            .get(&path)
            .filter(|(size, mtime, ..)| (*size, *mtime) == (version.size, version.mtime))
            .map(|(_, _, id, folder)| (id.clone(), folder.clone()));
        let (id, folder) = match known {
            Some(known) => known,
            None => match host::read_notebook_meta(&path) {
                Ok(meta) if kritzl_core::storage::validate_document_id(&meta.id).is_ok() => {
                    let entry = (
                        version.size,
                        version.mtime,
                        meta.id.clone(),
                        meta.folder.clone(),
                    );
                    read.insert(path, entry);
                    (meta.id, meta.folder)
                }
                _ => {
                    complete = false;
                    continue;
                }
            },
        };
        found.push(Found {
            id,
            folder,
            version,
        });
    }
    Ok((found, complete))
}

/// Several files with one ID (copies of a sync client): the one used before, otherwise the newest.
fn pick(side: &mut Side, id: &str, version: Version, before: Option<&Version>) {
    let better = side.notebooks.get(id).is_none_or(|have| {
        let used = |v: &Version| before.is_some_and(|b| b.name == v.name);
        (used(&version), version.mtime) > (used(have), have.mtime)
    });
    if better {
        side.notebooks.insert(id.to_owned(), version);
    }
}

fn load(path: &Path) -> Result<KritzlFile, String> {
    kritzl_core::storage::read_archive(path).map_err(|e| e.to_string())
}

struct Exchange<'a> {
    link: &'a LinkedFolder,
    /// Directory of the library and storage subfolder of the linked folder.
    library: &'a Path,
    linked: &'a Path,
    by_title: bool,
    hooks: &'a Hooks<'a>,
}

impl Exchange<'_> {
    /// Copies `from` over `to` (or into a new file) with the folder as the other side names it. `expected`: `to` as it
    /// was looked at; if it has changed since, the next run compares again.
    fn copy(
        &self,
        from: &Path,
        to: &Path,
        expected: Option<&Version>,
        folder: impl Fn(&str) -> String,
    ) -> Result<bool, String> {
        let mut file = load(from)?;
        file.meta.folder = folder(&file.meta.folder);
        if version(to).as_ref() != expected || (self.hooks.editing)().as_deref() == Some(to) {
            return Ok(false);
        }
        host::save_notebook(&file, to)?;
        Ok(true)
    }

    fn inside(&self, folder: &str) -> String {
        rules::folder_inside(folder, &self.link.folder).unwrap_or_default()
    }

    fn outside(&self, folder: &str) -> String {
        rules::folder_outside(folder, &self.link.folder)
    }

    fn new_library_file(&self, id: &str, title: &str) -> PathBuf {
        let plain = self.library.join(format!("{id}.kritzel"));
        if self.by_title || plain.exists() {
            let name = crate::notebook_tabs::free_notebook_name(self.library, title, None);
            self.library.join(name)
        } else {
            plain
        }
    }

    /// Both sides were changed: the linked version comes into the library as a conflict copy beside the notebook.
    fn conflict_copy(&self, here: &Path, there: &KritzlFile) -> Result<(), String> {
        let stamp = ablage::stamp();
        let title = format!("{} (Konflikt {stamp})", there.meta.title);
        let name = crate::notebook_tabs::free_notebook_name(self.library, &title, None);
        let copy = self.library.join(name);
        let mut file = there.clone();
        file.meta.folder = self.outside(&there.meta.folder);
        // Under its own ID from the first moment.
        file.meta.id = format!("{:x}", now_ms());
        host::save_notebook(&file, &copy)?;
        ablage::mark_conflict(&copy, here, &stamp)
    }

    /// Brings library and linked folder to the same state. Returns whether the linked folder changed.
    fn run(
        &self,
        linked_complete: bool,
        read: &mut Read,
        out: &mut Outcome,
    ) -> Result<bool, String> {
        let id = &self.link.target.id;
        let mut marks = load_bookmarks(id, &self.library.to_string_lossy());
        let info = match std::fs::read_to_string(self.library.join("_library.json")) {
            Ok(text) => kritzl_core::library::parse_library(&text)
                .ok_or("Die Liste der Ordner ist nicht lesbar.")?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(error) => return Err(error.to_string()),
        };
        let (found, complete) = scan(self.library, read)?;
        let root = self.link.folder.as_str();
        // Renamed or deleted on another device and synced to here: that is no reason to empty the linked folder.
        if !info.folders.iter().any(|f| in_folder_tree(f, root))
            && !found.iter().any(|f| in_folder_tree(&f.folder, root))
        {
            return Err(format!(
                "Den Ordner „{root}“ gibt es nicht mehr. Löse die Verknüpfung oder lege ihn wieder an."
            ));
        }
        let mut library = Side {
            complete,
            ..Default::default()
        };
        for f in found {
            if in_folder_tree(&f.folder, root) && !info.trashed.contains(&f.id) {
                let before = marks.pairs.get(&f.id).map(|p| &p.library);
                pick(&mut library, &f.id, f.version, before);
            } else {
                library.elsewhere.insert(f.id);
            }
        }
        let (found, complete) = scan(self.linked, read)?;
        let mut linked = Side {
            complete: complete && linked_complete,
            ..Default::default()
        };
        for f in found {
            let before = marks.pairs.get(&f.id).map(|p| &p.linked);
            pick(&mut linked, &f.id, f.version, before);
        }
        let mut changed = false;
        for step in rules::plan(&library, &linked, &marks.pairs) {
            ablage::wait_while_editing(self.hooks);
            if (self.hooks.cancelled)() {
                break;
            }
            match self.step(&step, &library, &linked, &mut marks, out) {
                Ok(there) => changed |= there,
                Err(error) => out.failed.push(error),
            }
            save_bookmarks(id, &marks)?;
        }
        Ok(changed)
    }

    fn step(
        &self,
        step: &Step,
        library: &Side,
        linked: &Side,
        marks: &mut Bookmarks,
        out: &mut Outcome,
    ) -> Result<bool, String> {
        let here = |id: &str| {
            let v = library.notebooks.get(id);
            (v, v.map(|v| self.library.join(&v.name)))
        };
        let there = |id: &str| {
            let v = linked.notebooks.get(id);
            (v, v.map(|v| self.linked.join(&v.name)))
        };
        let gone = || "Heft nicht mehr da".to_owned();
        let named = |path: &Path, error: String| {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            format!("{}: {error}", name.unwrap_or_default())
        };
        let mut remember = |id: &str, here: &Path, there: &Path| {
            if let (Some(library), Some(linked)) = (version(here), version(there)) {
                marks.pairs.insert(id.to_owned(), Pair { library, linked });
            }
        };
        match step {
            Step::Export(id) => {
                let from = here(id).1.ok_or_else(gone)?;
                let (before, to) = there(id);
                let to = match to {
                    Some(to) => to,
                    None => {
                        let title = host::read_notebook_meta(&from)?.title;
                        let name =
                            crate::notebook_tabs::free_notebook_name(self.linked, &title, None);
                        self.linked.join(name)
                    }
                };
                if !self
                    .copy(&from, &to, before, |f| self.inside(f))
                    .map_err(|e| named(&from, e))?
                {
                    return Ok(false);
                }
                remember(id, &from, &to);
                out.sent += 1;
                Ok(true)
            }
            Step::Import(id) => {
                let from = there(id).1.ok_or_else(gone)?;
                let (before, to) = here(id);
                let to = match to {
                    Some(to) => to,
                    None => {
                        let title = host::read_notebook_meta(&from)?.title;
                        self.new_library_file(id, &title)
                    }
                };
                if self
                    .copy(&from, &to, before, |f| self.outside(f))
                    .map_err(|e| named(&from, e))?
                {
                    remember(id, &to, &from);
                    out.arrived += 1;
                }
                Ok(false)
            }
            Step::Compare(id) => {
                let (Some(ours), (before, Some(theirs))) = (here(id).1, there(id)) else {
                    return Err(gone());
                };
                let (a, b) = (load(&ours)?, load(&theirs)?);
                if rules::same_content(&a, &b) {
                    remember(id, &ours, &theirs);
                    return Ok(false);
                }
                self.conflict_copy(&ours, &b)?;
                out.conflicts.push(a.meta.title);
                out.arrived += 1;
                if self.copy(&ours, &theirs, before, |f| self.inside(f))? {
                    remember(id, &ours, &theirs);
                    return Ok(true);
                }
                Ok(false)
            }
            Step::RemoveLinked(id) => {
                let (before, path) = there(id);
                let path = path.ok_or_else(gone)?;
                if version(&path).as_ref() != before {
                    return Ok(false);
                }
                std::fs::remove_file(&path).map_err(|e| named(&path, e.to_string()))?;
                marks.pairs.remove(id);
                out.removed += 1;
                Ok(true)
            }
            Step::Trash(id) => {
                marks.pairs.remove(id);
                out.trash.push(id.clone());
                Ok(false)
            }
            Step::Forget(id) => {
                marks.pairs.remove(id);
                Ok(false)
            }
        }
    }
}

struct Run<'a> {
    link: &'a LinkedFolder,
    /// Directory of the library.
    library: &'a Path,
    /// Storage subfolders of the subjects: no PDFs are taken from there.
    skip: &'a [PathBuf],
    by_title: bool,
    hooks: &'a Hooks<'a>,
    /// The next PDF waits (a document was opened).
    rest: &'a AtomicBool,
}

/// One run for one link: fetch from the cloud, exchange the notebooks, take over new PDFs, send to the cloud.
fn run_link(
    run: &Run,
    cloud: Option<&FolderCloud>,
    memory: &mut Memory,
) -> Result<Outcome, String> {
    let target = &run.link.target;
    let remote = target.remote();
    let mut out = Outcome::default();
    let sync = |out: &mut Outcome| -> Result<bool, String> {
        let (Some(cloud), Some(remote)) = (cloud, &remote) else {
            return Ok(true);
        };
        let report = ablage::sync(cloud, target, remote, run.hooks)?;
        // Conflict copies of the sync are notebooks of the linked folder and come into the library with the others.
        out.failed.extend(report.failed);
        Ok(!report.notebooks_missing)
    };
    let complete = sync(&mut out)?;
    if (run.hooks.cancelled)() {
        return Ok(out);
    }
    let linked = locations_ui::location_directory(target, true)?;
    let exchange = Exchange {
        link: run.link,
        library: run.library,
        linked: &linked,
        by_title: run.by_title,
        hooks: run.hooks,
    };
    let mut changed = exchange.run(complete, &mut memory.read, &mut out)?;
    // PDFs wait until all notebooks are here: one of them may already have its notebook, made on another device.
    if complete && !(run.hooks.cancelled)() {
        let failures = memory.failures.entry(target.id.clone()).or_default();
        let (count, failed) = pdf_inbox::import_folder(target, run.skip, true, run.rest, failures);
        out.failed.extend(failed);
        if count > 0 {
            let mut taken = Outcome::default();
            exchange.run(complete, &mut memory.read, &mut taken)?;
            out.pdfs = count;
            out.failed.extend(taken.failed);
            changed = true;
        }
    }
    if changed && !(run.hooks.cancelled)() {
        sync(&mut out)?;
    }
    Ok(out)
}

/// Would the linked folder contain the library or lie in it? Then the notebooks would be exchanged with themselves.
pub(super) fn overlaps(target: &NotebookLocation, library: &Path) -> bool {
    let full = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (folder, library) = (full(&target.parent), full(library));
    library.starts_with(&folder) || folder.starts_with(&library)
}

impl App {
    /// Links `folder` of the library shown now with `target` and starts the first run.
    pub(super) fn link_folder(
        &mut self,
        folder: String,
        target: NotebookLocation,
    ) -> Result<(), String> {
        let library = self.lib.data_dir().ok_or("Zuerst eine Ablage wählen.")?;
        if overlaps(&target, library) {
            return Err(
                "Dieser Ordner enthält die Hefte von Kritzl selbst. Wähle einen anderen Ordner."
                    .into(),
            );
        }
        let mut locations = self.cfg.locations.clone();
        locations.link_folder(LinkedFolder {
            folder: folder.clone(),
            library: locations.active.clone(),
            target,
        })?;
        // So that the folder stays when its last notebook leaves it.
        self.lib.edit_library_file(|text| {
            kritzl_core::library::create_folder(text, "", &folder, library::QUICK_FOLDER)
                .map(|created| created.text)
        })?;
        self.store_folder_links(locations)?;
        self.folder_links.run_soon(false);
        Ok(())
    }

    pub(super) fn unlink_folder(&mut self, folder: &str) -> Result<(), String> {
        let mut locations = self.cfg.locations.clone();
        let gone = locations.unlink_folder(folder);
        self.folder_links.stop();
        self.store_folder_links(locations)?;
        for link in &gone {
            self.folder_links.forget(link);
        }
        Ok(())
    }

    /// Only a mark in the configuration: the library stays as it is.
    fn store_folder_links(
        &mut self,
        locations: kritzl_core::notebook_locations::NotebookLocations,
    ) -> Result<(), String> {
        let previous = std::mem::replace(&mut self.cfg.locations, locations);
        self.cfg
            .save()
            .inspect_err(|_| self.cfg.locations = previous)?;
        self.sync_library_subjects();
        Ok(())
    }

    /// A folder of the library is now called `to`, or is gone (`None`).
    pub(super) fn folder_links_follow(&mut self, from: &str, to: Option<&str>) {
        if self.cfg.locations.folders.is_empty() {
            return;
        }
        let result = match to {
            Some(to) => {
                let mut locations = self.cfg.locations.clone();
                if !locations.relocate_folder(from, to) {
                    return;
                }
                self.store_folder_links(locations)
            }
            None => self.unlink_folder(from),
        };
        if let Err(error) = result {
            self.toast(error);
        }
        self.folder_links.run_soon(true);
    }

    /// Once per frame: a few comparisons, nothing while a document is open or the window is in the background.
    pub(super) fn folder_links_step(&mut self, ctx: &egui::Context) {
        if self.cfg.locations.folders.is_empty() && self.folder_links.job.is_none() {
            return;
        }
        let open = self.document_open();
        self.folder_links.rest.store(open, Ordering::Relaxed);
        self.poll_folder_links(ctx);
        let active = &self.cfg.locations.active;
        if open
            || self.folder_links.job.is_some()
            || !self
                .cfg
                .locations
                .folders
                .iter()
                .any(|l| l.library == *active)
        {
            return;
        }
        let links = &mut self.folder_links;
        let quiet = match links.due.take() {
            Some(quiet) => quiet,
            None => {
                if !ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
                    return;
                }
                let wait = links.last.map_or(Duration::ZERO, |t| {
                    ablage::REFRESH.saturating_sub(t.elapsed())
                });
                if !wait.is_zero() {
                    ctx.request_repaint_after(wait);
                    return;
                }
                true
            }
        };
        self.start_folder_links(ctx, quiet);
    }

    fn start_folder_links(&mut self, ctx: &egui::Context, quiet: bool) {
        self.folder_links.last = Some(Instant::now());
        let Some(library) = self.lib.data_dir().map(Path::to_path_buf) else {
            return;
        };
        let links: Vec<LinkedFolder> = self
            .cfg
            .locations
            .folders
            .iter()
            .filter(|l| l.library == self.cfg.locations.active)
            .cloned()
            .collect();
        let work: Vec<(LinkedFolder, Option<Account>)> = links
            .into_iter()
            .map(|link| {
                let account = link.target.remote().and_then(|remote| {
                    self.onedrive.subject_account(if remote.is_onedrive() {
                        Provider::OneDrive
                    } else {
                        Provider::Nextcloud
                    })
                });
                (link, account)
            })
            .collect();
        let skip: Vec<PathBuf> = self
            .cfg
            .locations
            .entries
            .iter()
            .filter_map(|l| l.data_path().ok())
            .collect();
        let by_title = notebook_tabs::names_files_by_title(&self.cfg);
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (stop, rest, memory, editing) = (
            cancel.clone(),
            self.folder_links.rest.clone(),
            self.folder_links.memory.clone(),
            self.ablage.editing(),
        );
        self.folder_links.job = Some(Job { rx, cancel, quiet });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let hooks = Hooks {
                progress: &|_, _, _| {},
                cancelled: &|| stop.load(Ordering::Relaxed),
                editing: &|| editing.lock().ok().and_then(|e| e.clone()),
                paused: &|_| {},
            };
            // A panic in an earlier run leaves nothing half done here: it only remembers what was read.
            let mut memory = memory.lock().unwrap_or_else(|e| e.into_inner());
            let mut results = Vec::new();
            for (link, account) in work {
                let result = match (link.target.remote(), account) {
                    (Some(remote), None) => Err(format!(
                        "Bitte bei {} anmelden (im Menü des Ordners unter „Verknüpfter Ordner …“).",
                        remote.provider()
                    )),
                    (Some(remote), Some(account))
                        if !folder_cloud::belongs_to(&account, &remote) =>
                    {
                        Err(format!(
                            "„{}“ gehört zu einem anderen {}-Konto.",
                            link.target.name,
                            remote.provider()
                        ))
                    }
                    (_, account) => {
                        let cloud = account.map(FolderCloud::new);
                        let run = Run {
                            link: &link,
                            library: &library,
                            skip: &skip,
                            by_title,
                            hooks: &hooks,
                            rest: &rest,
                        };
                        run_link(&run, cloud.as_ref(), &mut memory)
                    }
                };
                results.push((link, result));
                if stop.load(Ordering::Relaxed) {
                    break;
                }
            }
            drop(memory);
            let _ = tx.send(results);
            ctx.request_repaint();
        });
    }

    fn poll_folder_links(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.folder_links.job else {
            return;
        };
        let results = match job.rx.try_recv() {
            Ok(results) => results,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Vec::new(),
        };
        let (quiet, stopped) = (job.quiet, job.cancel.load(Ordering::Relaxed));
        self.folder_links.job = None;
        self.folder_links.last = Some(Instant::now());
        let mut changed = false;
        let mut messages = Vec::new();
        for (link, result) in results {
            let here = link.library == self.cfg.locations.active;
            let name = link.folder.rsplit('/').next().unwrap_or(&link.folder);
            let problem = match result {
                Ok(out) => {
                    changed |= here && out.arrived + out.pdfs + out.trash.len() > 0;
                    if here {
                        for id in &out.trash {
                            if let Err(error) = self.lib.set_trashed(id, true) {
                                messages.push(error);
                            }
                        }
                    }
                    messages.extend(summary(name, &out, quiet));
                    out.failed.first().map(|error| {
                        let error = crate::i18n::tx(error);
                        match out.failed.len() - 1 {
                            0 => error,
                            more => format!("{error} (+{more})"),
                        }
                    })
                }
                Err(error) => Some(crate::i18n::tx(&error)),
            };
            // Links that are gone or were stopped have nothing to say.
            if stopped || self.cfg.locations.folders.iter().all(|l| l != &link) {
                continue;
            }
            let id = &link.target.id;
            match problem {
                Some(problem) => {
                    debug_log(&format!("Ordner-Verknüpfung {id}: {problem}"));
                    // Once, not every minute without a network.
                    if !quiet || self.folder_links.problems.get(id) != Some(&problem) {
                        messages.push(format!("„{name}“: {problem}"));
                    }
                    self.folder_links.problems.insert(id.clone(), problem);
                }
                None => {
                    self.folder_links.problems.remove(id);
                }
            }
        }
        if changed {
            self.lib.scan_async(ctx);
            self.lib.refresh_subject_counts();
            // The library itself may be in a cloud, too.
            self.queue_full_sync();
            self.start_ablage_sync(ctx, true);
        }
        if stopped {
            self.folder_links.run_soon(quiet);
        }
        if !messages.is_empty() {
            self.toast(messages.join(" "));
        }
        ctx.request_repaint_after(ablage::REFRESH);
    }
}

fn summary(name: &str, out: &Outcome, quiet: bool) -> Vec<String> {
    let mut parts = Vec::new();
    if out.pdfs > 0 {
        let pdfs = crate::i18n::plural(out.pdfs as u64, "{} neue PDF", "{} neue PDFs");
        parts.push(crate::i18n::trs(format!("{pdfs} in „{name}“ übernommen.")));
    }
    if !out.conflicts.is_empty() {
        parts.push(crate::i18n::trs(format!(
            "Auf beiden Seiten geändert, beide Fassungen sind jetzt da: {}.",
            out.conflicts.join(", ")
        )));
    }
    if !out.trash.is_empty() {
        let count = crate::i18n::plural(out.trash.len() as u64, "{} Heft", "{} Hefte");
        parts.push(crate::i18n::trs(format!(
            "{count} aus „{name}“ im Papierkorb, weil im verknüpften Ordner gelöscht."
        )));
    }
    if !quiet && parts.is_empty() && out.failed.is_empty() {
        parts.push(crate::i18n::trs(format!("„{name}“ ist abgeglichen.")));
    }
    parts
}

#[cfg(test)]
#[path = "folder_links_tests.rs"]
mod tests;
