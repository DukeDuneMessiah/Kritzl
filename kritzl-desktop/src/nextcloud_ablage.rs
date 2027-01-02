//! Subject directly in the cloud (host part): it lives in the Nextcloud or in OneDrive. Kritzl keeps a local copy of
//! that folder (with the same subfolders and file names as on the PC) and syncs it file by file, without the
//! cloud's own client. Meant for the new Android app and later the iPad; on the PC it also works without a client.
//!
//! Rules in the core (`kritzl_core::folder_sync`), the clouds in `folder_cloud.rs`, flow in `docs/NEXTCLOUD.md`.
//! Folder, file and type names still say Nextcloud, which came first; existing copies depend on them.
//! Everything
//! runs in its own thread; within a frame the app only checks the channel. While a notebook is open, sync rests like
//! the OneDrive sync (spares the pen path) and never touches the open file.

use crate::folder_cloud::{self, FolderCloud};
use crate::onedrive_host::{Account, UploadError, debug_log};
use kritzl_core::folder_sync::{self as plan_rules, Known, LocalFile, RemoteFile, Snapshot, Step};
use kritzl_core::notebook_locations::{NotebookLocation, RemoteFolder};
use kritzl_core::pdf_inbox;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// While the library is open, a subject that takes over new PDFs looks into the cloud this often.
pub const REFRESH: Duration = Duration::from_secs(60);
/// Bookmark key for the ETag of the whole folder (starts with ".", so never a synced path).
const ROOT_KEY: &str = ".";
/// Files stored here that were deleted in Nextcloud (instead of deleting them right away).
const DELETED_DIR: &str = ".geloescht";
/// Files in `.geloescht/` are removed for good after this many days (counted from when the sync put them there).
const DELETED_KEEP_DAYS: u64 = 30;

pub(crate) fn base_dir() -> Option<PathBuf> {
    crate::config_path().and_then(|p| p.parent().map(|d| d.join("nextcloud-ablagen")))
}

/// Local copy of a Nextcloud storage location: `<Konfiguration>/nextcloud-ablagen/<Kennung>/<Name>`.
pub fn mirror_dir(location_id: &str, name: &str) -> Option<PathBuf> {
    let name = kritzl_core::sync_decision::sanitize_name(name);
    Some(
        base_dir()?
            .join(location_id)
            .join(if name.is_empty() { "Fach".into() } else { name }),
    )
}

fn state_file(location_id: &str) -> Option<PathBuf> {
    base_dir().map(|d| d.join(format!("{location_id}.json")))
}

fn load_snapshot(location_id: &str) -> Snapshot {
    state_file(location_id)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|t| Snapshot::read(&t))
        .unwrap_or_default()
}

fn save_snapshot(location_id: &str, snapshot: &Snapshot) {
    let Some(file) = state_file(location_id) else {
        return;
    };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = file.with_extension("json.tmp");
    if std::fs::write(&tmp, snapshot.write()).is_ok() {
        let _ = std::fs::rename(&tmp, &file);
    }
}

/// Result of a sync.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub downloaded: usize,
    pub uploaded: usize,
    pub deleted_local: usize,
    pub deleted_remote: usize,
    pub conflicts: Vec<String>,
    pub failed: Vec<String>,
    /// Some notebooks of the cloud are not here yet: PDFs must wait, one of them may already have its notebook.
    pub notebooks_missing: bool,
}

impl Report {
    /// Did anything change locally (reload the library)?
    pub fn changed_local(&self) -> bool {
        self.downloaded + self.deleted_local > 0 || !self.conflicts.is_empty()
    }

    /// Short message, `None` if nothing happened. `provider`: "Nextcloud" or "OneDrive".
    pub fn summary(&self, name: &str, provider: &str) -> Option<String> {
        let mut parts = Vec::new();
        if self.downloaded > 0 {
            parts.push(format!("{} geladen", self.downloaded));
        }
        if self.uploaded > 0 {
            parts.push(format!("{} hochgeladen", self.uploaded));
        }
        if self.deleted_local + self.deleted_remote > 0 {
            parts.push(format!(
                "{} gelöscht",
                self.deleted_local + self.deleted_remote
            ));
        }
        let mut text = if parts.is_empty() {
            String::new()
        } else {
            format!("{provider}-Ablage „{name}“: {}.", parts.join(", "))
        };
        if !self.conflicts.is_empty() {
            text += &format!(
                " {} Datei(en) auf beiden Seiten geändert, die Fassung aus {provider} liegt als „… (Konflikt …)“ daneben: {}.",
                self.conflicts.len(),
                self.conflicts.join(", ")
            );
        }
        if !self.failed.is_empty() {
            text += &format!(" Fehler: {}", self.failed.join("; "));
        }
        let text = text.trim().to_owned();
        (!text.is_empty()).then_some(text)
    }
}

/// Feedback and control (the app sets them, the sync thread calls them).
pub struct Hooks<'a> {
    pub progress: &'a dyn Fn(usize, usize, &str),
    pub cancelled: &'a dyn Fn() -> bool,
    /// Path of the notebook currently open in the editor.
    pub editing: &'a dyn Fn() -> Option<PathBuf>,
    pub paused: &'a dyn Fn(bool),
}

pub(crate) fn wait_while_editing(hooks: &Hooks) {
    let mut announced = false;
    while (hooks.editing)().is_some() && !(hooks.cancelled)() {
        if !announced {
            (hooks.paused)(true);
            announced = true;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    if announced {
        (hooks.paused)(false);
    }
}

fn local_path(root: &Path, rel: &str) -> Result<PathBuf, String> {
    if !kritzl_core::backup::safe_path(rel) {
        return Err("Ungültiger Pfad aus der Cloud".into());
    }
    Ok(rel
        .split('/')
        .fold(root.to_path_buf(), |p, part| p.join(part)))
}

fn dav_path(remote: &RemoteFolder, rel: &str) -> String {
    let base = remote.path.trim_matches('/');
    match (base.is_empty(), rel.is_empty()) {
        (true, _) => rel.to_owned(),
        (false, true) => base.to_owned(),
        (false, false) => format!("{base}/{rel}"),
    }
}

pub(crate) fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

/// Reads the local folder (without excluded names, without following links). A folder that cannot be read is an error:
/// its files would look deleted here and then go in the cloud too.
fn scan_local(root: &Path) -> Result<BTreeMap<String, LocalFile>, String> {
    fn walk(
        dir: &Path,
        rel: &str,
        out: &mut BTreeMap<String, LocalFile>,
    ) -> Result<(), std::io::Error> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if plan_rules::ignored(&name) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let child = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            if meta.is_dir() {
                out.insert(
                    child.clone(),
                    LocalFile {
                        size: 0,
                        mtime: 0,
                        folder: true,
                    },
                );
                walk(&entry.path(), &child, out)?;
            } else {
                out.insert(
                    child,
                    LocalFile {
                        size: meta.len(),
                        mtime: mtime_ms(&meta),
                        folder: false,
                    },
                );
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(root, "", &mut out).map_err(|e| format!("Lokale Kopie lesen: {e}"))?;
    Ok(out)
}

/// Reads the Nextcloud folder. Subfolders whose ETag has not changed since the last sync come from the
/// bookmarks (no call). Also returns the ETag of the whole folder.
fn scan_remote(
    cloud: &FolderCloud,
    remote: &RemoteFolder,
    known: &Snapshot,
) -> Result<(BTreeMap<String, RemoteFile>, String), String> {
    let root = cloud.stat(&remote.path)?.ok_or_else(|| {
        format!(
            "Der Ordner „{}“ fehlt in {}.",
            remote.path,
            remote.provider()
        )
    })?;
    let root_etag = root.etag.unwrap_or_default();
    // Nothing changed since the last sync: a single request.
    if !root_etag.is_empty()
        && known
            .entries
            .get(ROOT_KEY)
            .is_some_and(|k| k.etag == root_etag)
    {
        let all = known
            .entries
            .iter()
            .filter(|(p, _)| p.as_str() != ROOT_KEY)
            .map(|(p, k)| {
                (
                    p.clone(),
                    RemoteFile {
                        etag: k.etag.clone(),
                        size: k.size,
                        folder: k.folder,
                        id: k.id.clone(),
                    },
                )
            })
            .collect();
        return Ok((all, root_etag));
    }
    fn walk(
        cloud: &FolderCloud,
        remote: &RemoteFolder,
        rel: &str,
        known: &Snapshot,
        out: &mut BTreeMap<String, RemoteFile>,
    ) -> Result<(), String> {
        let Some(children) = cloud.children(&dav_path(remote, rel))? else {
            return Ok(());
        };
        for child in children {
            let name = child.name.clone();
            if plan_rules::ignored(&name)
                || !kritzl_core::backup::safe_path(&name)
                || name.contains('/')
            {
                continue;
            }
            let path = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            let file = RemoteFile {
                etag: child.etag.clone().unwrap_or_default(),
                size: child.size.max(0) as u64,
                folder: child.is_folder,
                id: child.id.clone(),
            };
            if file.folder {
                let unchanged = !file.etag.is_empty()
                    && known
                        .entries
                        .get(&path)
                        .is_some_and(|k| k.folder && k.etag == file.etag);
                if unchanged {
                    out.extend(plan_rules::unchanged_subtree(known, &path));
                } else {
                    walk(cloud, remote, &path, known, out)?;
                }
            }
            out.insert(path, file);
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(cloud, remote, "", known, &mut out)?;
    Ok((out, root_etag))
}

pub(crate) fn stamp() -> String {
    crate::onedrive_host::local_label(crate::library::now_ms()).replace(':', ".")
}

/// Store the Nextcloud version as a conflict copy next to `local`. Notebooks get their own ID and the
/// reference to the original, so the library lets them be resolved like any conflict copy.
fn save_conflict_copy(cloud: &FolderCloud, dav: &str, local: &Path) -> Result<PathBuf, String> {
    let name = local
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stamp = stamp();
    let mut copy = local.with_file_name(plan_rules::conflict_name(&name, &stamp));
    let mut n = 2;
    while copy.exists() {
        copy = local.with_file_name(plan_rules::conflict_name(&name, &format!("{stamp} {n}")));
        n += 1;
    }
    cloud.download(dav, &copy)?;
    if name.ends_with(".kritzel") {
        mark_conflict(&copy, local, &stamp)?;
    }
    Ok(copy)
}

/// Turns the downloaded version of a notebook into a Kritzl conflict copy (new ID, `conflict.of`).
pub(crate) fn mark_conflict(copy: &Path, original: &Path, stamp: &str) -> Result<(), String> {
    let original_id = kritzl_core::storage::read_archive_meta(original)
        .map(|m| m.id)
        .unwrap_or_default();
    let bytes = std::fs::read(copy).map_err(|e| e.to_string())?;
    let mut file = kritzl_core::archive::KritzlFile::read(&bytes).map_err(|e| e.to_string())?;
    let now = crate::library::now_ms();
    if original_id.is_empty() || file.meta.id == original_id {
        file.meta.id = format!("{now:x}");
    }
    file.meta.title = format!("{} (Konflikt {stamp})", file.meta.title);
    if !original_id.is_empty() {
        file.meta.extra.insert(
            "conflict".into(),
            serde_json::json!({
                "of": original_id,
                "at": now,
                "reason": "Beide Seiten hatten das Heft geändert. Dies ist die Fassung aus der Cloud.",
            }),
        );
    }
    kritzl_core::storage::save_archive(&file, copy).map_err(|e| e.to_string())
}

fn known_local(path: &Path, etag: String, id: String) -> Known {
    let meta = std::fs::metadata(path).ok();
    Known {
        etag,
        size: meta.as_ref().map_or(0, |m| m.len()),
        mtime: meta.as_ref().map_or(0, mtime_ms),
        folder: false,
        id,
    }
}

/// The versions in the cloud and here may differ without anybody having to choose: the same notebook made on two
/// devices from one PDF, or the list of PDFs taken over, which then holds what both have.
enum Settled {
    /// A real conflict: a copy of the version from the cloud lies next to the local one, which must go up.
    No,
    /// The version from the cloud is now here.
    Theirs,
    /// Both together are now here and must go up.
    Merged,
}

fn settle(theirs: &Path, local: &Path) -> Settled {
    let name = local
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (Ok(there), Ok(here)) = (std::fs::read(theirs), std::fs::read(local)) else {
        return Settled::No;
    };
    if there == here || (name.ends_with(".kritzel") && plan_rules::same_notebook(&there, &here)) {
        return if std::fs::rename(theirs, local).is_ok() {
            Settled::Theirs
        } else {
            Settled::No
        };
    }
    if pdf_inbox::is_seen_file(&name) {
        let read = |bytes: &[u8]| {
            std::str::from_utf8(bytes)
                .ok()
                .and_then(|text| pdf_inbox::Seen::read(text).ok())
        };
        if let (Some(mut seen), Some(other)) = (read(&there), read(&here)) {
            seen.merge(other);
            if std::fs::write(theirs, seen.write()).is_ok()
                && std::fs::rename(theirs, local).is_ok()
            {
                return Settled::Merged;
            }
        }
    }
    Settled::No
}

/// Both sides changed `local`. What cannot be settled stays as it is here, and the version from the cloud is placed
/// next to it. Also returns what to remember about the file.
fn resolve_conflict(
    cloud: &FolderCloud,
    dav: &str,
    local: &Path,
    remote_etag: &str,
    id: String,
) -> Result<(Known, Settled), String> {
    let name = local
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = local.with_file_name(format!(".{name}.vergleich"));
    cloud.download(dav, &tmp)?;
    let settled = settle(&tmp, local);
    let _ = std::fs::remove_file(&tmp);
    let done = known_local(local, remote_etag.to_owned(), id);
    // Should the upload fail: the version there is dealt with, the next sync only uploads (no second copy).
    let pending = Known {
        size: u64::MAX,
        ..done.clone()
    };
    let state = match settled {
        Settled::Theirs => done,
        Settled::Merged => pending,
        Settled::No => {
            save_conflict_copy(cloud, dav, local)?;
            pending
        }
    };
    Ok((state, settled))
}

/// Syncs a subject directly in the cloud. Errors of single files are in the report; an overall error (no connection,
/// folder missing) aborts without changing anything locally.
pub fn sync(
    cloud: &FolderCloud,
    location: &NotebookLocation,
    remote: &RemoteFolder,
    hooks: &Hooks,
) -> Result<Report, String> {
    wait_while_editing(hooks);
    let root = location.parent.clone();
    // The local copy is gone as a whole (app data cleared): load it again instead of deleting everything in the cloud.
    let mut known = if root.is_dir() {
        load_snapshot(&location.id)
    } else {
        Snapshot::default()
    };
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    (hooks.progress)(0, 0, "Ordner lesen …");
    let (remote_files, root_etag) = scan_remote(cloud, remote, &known)?;
    let local_files = scan_local(&root)?;
    let editing_rel = |hooks: &Hooks| {
        (hooks.editing)().and_then(|p| {
            p.strip_prefix(&root)
                .ok()
                .map(|r| r.to_string_lossy().replace('\\', "/"))
        })
    };
    let open = editing_rel(hooks);
    let steps = plan_rules::plan(&local_files, &remote_files, &known, &|p| {
        Some(p) == open.as_deref()
    });
    let mut report = Report::default();
    let mut remote_touched = false;
    // Paths this run leaves unfinished, and the tags of the folders read: they count only once all below is done (the
    // app may end at any time on the tablet).
    let mut unfinished: Vec<String> = open.iter().cloned().collect();
    let mut folder_tags: Vec<(String, String)> = Vec::new();
    let notebooks = format!("{}/", location.subdirectory);
    let total = steps.len();
    for (index, step) in steps.iter().enumerate() {
        wait_while_editing(hooks);
        if (hooks.cancelled)() {
            report.failed.push("abgebrochen".into());
            unfinished.extend(steps[index..].iter().map(|s| s.path().to_owned()));
            break;
        }
        let rel = step.path().to_owned();
        // Opened in the meantime: do not touch, next sync.
        if editing_rel(hooks).as_deref() == Some(rel.as_str()) {
            unfinished.push(rel);
            continue;
        }
        (hooks.progress)(index, total, &rel);
        let Ok(local) = local_path(&root, &rel) else {
            report
                .failed
                .push(format!("{rel}: Ungültiger Pfad aus der Cloud"));
            continue;
        };
        let dav = dav_path(remote, &rel);
        let r = remote_files.get(&rel);
        let result: Result<(), String> = (|| {
            match step {
                Step::MakeLocalDir(_) => {
                    std::fs::create_dir_all(&local).map_err(|e| e.to_string())?;
                    known.entries.insert(
                        rel.clone(),
                        Known {
                            folder: true,
                            ..Default::default()
                        },
                    );
                    folder_tags.extend(r.map(|r| (rel.clone(), r.etag.clone())));
                }
                Step::MakeRemoteDir(_) => {
                    cloud.mkdir(&dav)?;
                    remote_touched = true;
                    known.entries.insert(
                        rel.clone(),
                        Known {
                            folder: true,
                            ..Default::default()
                        },
                    );
                }
                Step::Record(_) => {
                    known.entries.insert(
                        rel.clone(),
                        Known {
                            folder: true,
                            ..Default::default()
                        },
                    );
                    folder_tags.extend(r.map(|r| (rel.clone(), r.etag.clone())));
                }
                Step::Forget(_) => {
                    known.entries.remove(&rel);
                }
                Step::Download(_) => {
                    let r = r.ok_or("in der Cloud nicht mehr da")?;
                    cloud.download(&dav, &local)?;
                    known.entries.insert(
                        rel.clone(),
                        known_local(&local, r.etag.clone(), r.id.clone()),
                    );
                    report.downloaded += 1;
                }
                Step::Upload { if_match, .. } => {
                    match cloud.upload(&dav, &local, if_match.as_deref()) {
                        Ok(item) => {
                            remote_touched = true;
                            known.entries.insert(
                                rel.clone(),
                                known_local(&local, item.etag.unwrap_or_default(), item.id),
                            );
                            report.uploaded += 1;
                        }
                        // Changed in Nextcloud in the meantime: next sync (then as a conflict).
                        Err(UploadError::Changed) => unfinished.push(rel.clone()),
                        Err(UploadError::Other(error)) => return Err(error),
                    }
                }
                Step::Conflict { remote_etag, .. } | Step::Compare { remote_etag, .. } => {
                    let id = r.map(|r| r.id.clone()).unwrap_or_default();
                    let (state, settled) = resolve_conflict(cloud, &dav, &local, remote_etag, id)?;
                    known.entries.insert(rel.clone(), state);
                    if matches!(settled, Settled::No) {
                        report.conflicts.push(rel.clone());
                    }
                    if !matches!(settled, Settled::Theirs) {
                        match cloud.upload(&dav, &local, Some(remote_etag)) {
                            Ok(item) => {
                                remote_touched = true;
                                known.entries.insert(
                                    rel.clone(),
                                    known_local(&local, item.etag.unwrap_or_default(), item.id),
                                );
                            }
                            Err(UploadError::Changed) => unfinished.push(rel.clone()),
                            Err(UploadError::Other(error)) => return Err(error),
                        }
                    }
                }
                Step::DeleteLocal(_) => {
                    // Do not delete permanently: put it in `.geloescht/` (never synced).
                    let target = local_path(&root.join(DELETED_DIR), &rel)?;
                    if let Some(dir) = target.parent() {
                        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                    }
                    let _ = std::fs::remove_file(&target);
                    std::fs::rename(&local, &target).map_err(|e| e.to_string())?;
                    // The file keeps its old modification time; stamp the moment of deletion so that the clean-up
                    // counts the 30 days from here.
                    if let Ok(file) = std::fs::File::options().write(true).open(&target) {
                        let _ = file.set_modified(std::time::SystemTime::now());
                    }
                    known.entries.remove(&rel);
                    report.deleted_local += 1;
                }
                Step::DeleteRemote { if_match, .. } => {
                    if cloud.delete(&dav, Some(if_match))? {
                        remote_touched = true;
                        known.entries.remove(&rel);
                        report.deleted_remote += 1;
                    }
                }
                Step::RemoveLocalDir(_) => {
                    // Remove only when empty; if something remains (e.g. excluded items), the folder stays.
                    if std::fs::remove_dir(&local).is_ok() || !local.exists() {
                        known.entries.remove(&rel);
                    }
                }
                Step::RemoveRemoteDir(_) => {
                    cloud.delete(&dav, None)?;
                    remote_touched = true;
                    known.entries.remove(&rel);
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            report.failed.push(format!("{rel}: {error}"));
            if rel.starts_with(&notebooks) && !matches!(step, Step::Upload { .. }) {
                report.notebooks_missing = true;
            }
            unfinished.push(rel);
        }
        if index % 20 == 19 {
            save_snapshot(&location.id, &known);
        }
    }
    for (path, etag) in folder_tags {
        if let Some(entry) = known.entries.get_mut(&path) {
            entry.etag = etag;
        }
    }
    plan_rules::reread_folders_of(&mut known, &unfinished);
    // The ETag of the whole folder only counts if this run changed nothing there and everything succeeded; otherwise
    // the next run reads again (unchanged subfolders still from the bookmarks).
    if !remote_touched && unfinished.is_empty() && !root_etag.is_empty() {
        known.entries.insert(
            ROOT_KEY.into(),
            Known {
                folder: true,
                etag: root_etag,
                ..Default::default()
            },
        );
    } else {
        known.entries.remove(ROOT_KEY);
    }
    save_snapshot(&location.id, &known);
    purge_deleted(&root.join(DELETED_DIR), DELETED_KEEP_DAYS);
    (hooks.progress)(total, total, "");
    debug_log(&format!(
        "{}-Ablage {}: {} Schritte, {} Fehler",
        remote.provider(),
        location.id,
        total,
        report.failed.len()
    ));
    Ok(report)
}

/// Removes what has been in `.geloescht/` for longer than `days` (by modification time, which the sync sets when it
/// moves a file there), then empty folders. Runs in the sync thread, never in a frame.
fn purge_deleted(dir: &Path, days: u64) {
    let Some(limit) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(days * 24 * 3600))
    else {
        return;
    };
    fn walk(dir: &Path, limit: std::time::SystemTime) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                walk(&path, limit);
                let _ = std::fs::remove_dir(&path);
            } else if meta.modified().is_ok_and(|m| m < limit) && moved_before(&meta, limit) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    walk(dir, limit);
}

/// Unix: moving a file into `.geloescht/` sets its status change time, even where stamping the modification time
/// failed (a read-only file). Such a file only goes once that move is old enough as well.
#[cfg(unix)]
fn moved_before(meta: &std::fs::Metadata, limit: std::time::SystemTime) -> bool {
    use std::os::unix::fs::MetadataExt;
    let limit = limit
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    meta.ctime() < limit
}

#[cfg(not(unix))]
fn moved_before(_meta: &std::fs::Metadata, _limit: std::time::SystemTime) -> bool {
    true
}

/// Remove the bookmarks of an unlinked storage location (the local copy stays).
pub fn forget(location_id: &str) {
    if let Some(file) = state_file(location_id) {
        let _ = std::fs::remove_file(file);
    }
}

// ---------- Job for the app ----------

struct Job {
    rx: mpsc::Receiver<Result<Report, String>>,
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<(usize, usize, bool)>>,
    location: NotebookLocation,
    quiet: bool,
}

/// Finished sync.
pub struct Finished {
    pub location: NotebookLocation,
    pub result: Result<Report, String>,
    /// Started by itself: says something only when something changed, not every minute that there is no network.
    pub quiet: bool,
}

/// At most one sync of a subject directly in the cloud runs at a time.
#[derive(Default)]
pub struct AblageSync {
    job: Option<Job>,
    editing: Arc<Mutex<Option<PathBuf>>>,
    /// End of the last sync.
    last: Option<Instant>,
    /// Subjects whose notebooks have all arrived in this session.
    complete: HashSet<String>,
}

impl AblageSync {
    /// Starts the sync in the background. `false` if one is already running or the location is not a Nextcloud one.
    pub fn start(
        &mut self,
        ctx: &eframe::egui::Context,
        account: Account,
        location: NotebookLocation,
        quiet: bool,
    ) -> bool {
        if self.job.is_some() {
            return false;
        }
        let Some(remote) = location.remote() else {
            return false;
        };
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new((0, 0, false)));
        let (flag, shared, editing, ctx2, loc) = (
            cancel.clone(),
            progress.clone(),
            self.editing.clone(),
            ctx.clone(),
            location.clone(),
        );
        std::thread::spawn(move || {
            let update = |change: &dyn Fn(&mut (usize, usize, bool))| {
                if let Ok(mut p) = shared.lock() {
                    change(&mut p);
                }
                ctx2.request_repaint();
            };
            let hooks = Hooks {
                progress: &|done, total, _| {
                    update(&|p| {
                        p.0 = done;
                        p.1 = total;
                    })
                },
                cancelled: &|| flag.load(Ordering::Relaxed),
                editing: &|| editing.lock().ok().and_then(|e| e.clone()),
                paused: &|paused| update(&|p| p.2 = paused),
            };
            let result = if folder_cloud::belongs_to(&account, &remote) {
                sync(&FolderCloud::new(account), &loc, &remote, &hooks)
            } else {
                Err(format!(
                    "„{}“ gehört zu einem anderen {}-Konto ({}). Bitte dort anmelden.",
                    loc.name,
                    remote.provider(),
                    if remote.is_onedrive() {
                        &remote.user
                    } else {
                        &remote.server
                    }
                ))
            };
            let _ = tx.send(result);
            ctx2.request_repaint();
        });
        self.job = Some(Job {
            rx,
            cancel,
            progress,
            location,
            quiet,
        });
        true
    }

    /// Result of a sync that has just ended.
    pub fn poll(&mut self) -> Option<Finished> {
        let job = self.job.as_ref()?;
        let result = match job.rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err("Abgleich unerwartet beendet".into()),
        };
        let job = self.job.take()?;
        self.last = Some(Instant::now());
        match &result {
            Ok(report) if !report.notebooks_missing && !job.cancel.load(Ordering::Relaxed) => {
                self.complete.insert(job.location.id.clone());
            }
            _ => {
                self.complete.remove(&job.location.id);
            }
        }
        Some(Finished {
            location: job.location,
            result,
            quiet: job.quiet,
        })
    }

    /// Counts as a look into the cloud, also when none could start.
    pub fn looked(&mut self) {
        self.last = Some(Instant::now());
    }

    /// Time until a subject should look into the cloud again.
    pub fn refresh_in(&self) -> Duration {
        self.last
            .map_or(Duration::ZERO, |t| REFRESH.saturating_sub(t.elapsed()))
    }

    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// May PDFs in this subject become notebooks now? Not while files arrive or notebooks are still missing: the PDF
    /// may already have its notebook, made on another device.
    pub fn ready_for_pdfs(&self, location: &NotebookLocation) -> bool {
        location.remote().is_none()
            || (self.complete.contains(&location.id)
                && self
                    .job
                    .as_ref()
                    .is_none_or(|j| j.location.id != location.id))
    }

    /// (done, total, paused) for the display.
    pub fn status(&self) -> Option<(usize, usize, bool)> {
        self.job
            .as_ref()
            .and_then(|j| Some((j.quiet, *j.progress.lock().ok()?)))
            // A look into the cloud that finds nothing stays invisible.
            .filter(|(quiet, (_, total, _))| !quiet || *total > 0)
            .map(|(_, progress)| progress)
    }

    /// Aborts this storage location's sync (for example because it is being unlinked). Already synced files stay.
    pub fn cancel_for(&self, location_id: &str) {
        if let Some(job) = &self.job
            && job.location.id == location_id
        {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The open notebook, shared with the sync threads.
    pub fn editing(&self) -> Arc<Mutex<Option<PathBuf>>> {
        self.editing.clone()
    }

    /// Reports the open notebook (every frame; copies only on change).
    pub fn set_editing(&self, path: Option<&Path>) {
        if let Ok(mut open) = self.editing.lock()
            && open.as_deref() != path
        {
            *open = path.map(Path::to_path_buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A subject "Mathe" in the cloud and its (still empty) copy on this device.
    struct Subject {
        dir: PathBuf,
        cloud: FolderCloud,
        location: NotebookLocation,
    }

    impl Drop for Subject {
        fn drop(&mut self) {
            forget(&self.location.id);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Subject {
        fn new(name: &str, folder_tags: bool) -> Self {
            let dir =
                std::env::temp_dir().join(format!("kritzl-cloud-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("cloud/Mathe/00_Kritzel")).unwrap();
            std::fs::create_dir_all(dir.join("cloud/Mathe/Serien")).unwrap();
            let mut location = NotebookLocation {
                id: format!("cloud-{name}"),
                name: "Mathe".into(),
                parent: dir.join("Mathe"),
                subdirectory: "00_Kritzel".into(),
                extra: Default::default(),
            };
            location.set_remote(Some(&RemoteFolder {
                server: kritzl_core::notebook_locations::ONEDRIVE.into(),
                user: String::new(),
                path: "Mathe".into(),
            }));
            Subject {
                cloud: FolderCloud::fake(dir.join("cloud"), folder_tags),
                location,
                dir,
            }
        }

        fn sync(&self) -> Report {
            let hooks = Hooks {
                progress: &|_, _, _| {},
                cancelled: &|| false,
                editing: &|| None,
                paused: &|_| {},
            };
            let remote = self.location.remote().unwrap();
            sync(&self.cloud, &self.location, &remote, &hooks).unwrap()
        }

        fn there(&self, path: &str) -> PathBuf {
            self.dir.join("cloud/Mathe").join(path)
        }

        fn here(&self, path: &str) -> PathBuf {
            self.location.parent.join(path)
        }
    }

    fn notebook(title: &str, now: i64) -> Vec<u8> {
        let meta = serde_json::from_value(serde_json::json!({
            "id": "pdf1", "title": title, "created": now, "modified": now,
            "pages": [{"id": "p0", "w": 595, "h": 842}]
        }))
        .unwrap();
        kritzl_core::archive::KritzlFile::new(meta).write().unwrap()
    }

    #[test]
    fn a_pdf_put_into_the_cloud_arrives_and_the_notebook_goes_up() {
        for folder_tags in [true, false] {
            let s = Subject::new(&format!("arrive-{folder_tags}"), folder_tags);
            std::fs::write(s.there("Serien/Serie 1.pdf"), b"%PDF-1").unwrap();
            let report = s.sync();
            assert_eq!((report.downloaded, report.failed.len()), (1, 0));
            assert!(!report.notebooks_missing);
            assert_eq!(
                std::fs::read(s.here("Serien/Serie 1.pdf")).unwrap(),
                b"%PDF-1"
            );
            // The notebook made from it, then handwriting in it.
            std::fs::write(s.here("00_Kritzel/a.kritzel"), notebook("Serie 1", 1)).unwrap();
            assert_eq!(s.sync().uploaded, 1);
            let written = notebook("Serie 1 mit Notizen", 2);
            std::fs::write(s.here("00_Kritzel/a.kritzel"), &written).unwrap();
            assert_eq!(s.sync().uploaded, 1);
            assert_eq!(
                std::fs::read(s.there("00_Kritzel/a.kritzel")).unwrap(),
                written
            );
            // Nothing new. With tags for folders this costs one request once a run has seen them.
            assert_eq!(s.sync().summary("Mathe", "OneDrive"), None);
            s.cloud.as_fake().listed.borrow_mut().clear();
            assert_eq!(s.sync().summary("Mathe", "OneDrive"), None);
            assert_eq!(s.cloud.as_fake().listed.borrow().is_empty(), folder_tags);
            // Another PDF, deep in the folder.
            std::fs::write(s.there("Serien/Serie 2.pdf"), b"%PDF-2").unwrap();
            assert_eq!(s.sync().downloaded, 1);
        }
    }

    #[test]
    fn a_file_that_did_not_arrive_is_fetched_next_time() {
        let s = Subject::new("retry", true);
        std::fs::write(s.there("Serien/Serie 1.pdf"), b"%PDF-1").unwrap();
        std::fs::write(s.there("00_Kritzel/a.kritzel"), notebook("Alt", 1)).unwrap();
        *s.cloud.as_fake().broken.borrow_mut() = Some(".pdf");
        let report = s.sync();
        assert_eq!((report.downloaded, report.failed.len()), (1, 1));
        assert!(!report.notebooks_missing);
        *s.cloud.as_fake().broken.borrow_mut() = Some(".kritzel");
        std::fs::write(s.there("00_Kritzel/b.kritzel"), notebook("Neu", 1)).unwrap();
        let report = s.sync();
        assert!(s.here("Serien/Serie 1.pdf").exists());
        assert!(report.notebooks_missing, "PDFs wait for the notebook");
        *s.cloud.as_fake().broken.borrow_mut() = None;
        assert_eq!(s.sync().downloaded, 1);
        assert!(s.here("00_Kritzel/b.kritzel").exists());
    }

    #[test]
    fn two_devices_that_took_over_the_same_pdf_have_no_conflict() {
        let s = Subject::new("same", true);
        s.sync();
        let list = |name: &str| {
            let mut seen = pdf_inbox::Seen::default();
            seen.add(name, name);
            seen.write()
        };
        std::fs::write(s.there("00_Kritzel/a.kritzel"), notebook("Serie 1", 1)).unwrap();
        std::fs::write(s.here("00_Kritzel/a.kritzel"), notebook("Serie 1", 2)).unwrap();
        let seen = "00_Kritzel/_pdf_import.json";
        std::fs::write(s.there(seen), list("Serie 1.pdf")).unwrap();
        std::fs::write(s.here(seen), list("Serie 22.pdf")).unwrap();
        let report = s.sync();
        assert!(report.conflicts.is_empty() && report.failed.is_empty());
        for path in [s.there(seen), s.here(seen)] {
            let text = std::fs::read_to_string(path).unwrap();
            let both = pdf_inbox::Seen::read(&text).unwrap();
            assert!(both.knows_path("Serie 1.pdf") && both.knows_path("Serie 22.pdf"));
        }
        assert_eq!(
            std::fs::read(s.there("00_Kritzel/a.kritzel")).unwrap(),
            std::fs::read(s.here("00_Kritzel/a.kritzel")).unwrap()
        );
        assert_eq!(s.sync().summary("Mathe", "OneDrive"), None);
        assert_eq!(std::fs::read_dir(s.here("00_Kritzel")).unwrap().count(), 2);
    }

    #[test]
    fn a_conflict_gives_one_copy_even_when_the_upload_fails() {
        let s = Subject::new("conflict", true);
        s.sync();
        std::fs::write(s.there("Serien/n.md"), b"dort").unwrap();
        std::fs::write(s.here("Serien/n.md"), b"hier geschrieben").unwrap();
        // The download works, the upload does not.
        let mut readonly = std::fs::metadata(s.there("Serien/n.md"))
            .unwrap()
            .permissions();
        let writable = readonly.clone();
        readonly.set_readonly(true);
        std::fs::set_permissions(s.there("Serien/n.md"), readonly).unwrap();
        let report = s.sync();
        assert_eq!((report.conflicts.len(), report.failed.len()), (1, 1));
        // The copy inherits the write protection from the fake cloud only.
        for entry in std::fs::read_dir(s.here("Serien")).unwrap().flatten() {
            std::fs::set_permissions(entry.path(), writable.clone()).unwrap();
        }
        std::fs::set_permissions(s.there("Serien/n.md"), writable).unwrap();
        let report = s.sync();
        assert!(report.conflicts.is_empty() && report.failed.is_empty());
        assert_eq!(
            std::fs::read(s.there("Serien/n.md")).unwrap(),
            b"hier geschrieben"
        );
        assert_eq!(std::fs::read_dir(s.there("Serien")).unwrap().count(), 2);
    }

    #[test]
    fn a_lost_local_copy_is_loaded_again_and_nothing_is_deleted_in_the_cloud() {
        let s = Subject::new("lost", false);
        std::fs::write(s.there("Serien/Serie 1.pdf"), b"%PDF-1").unwrap();
        s.sync();
        std::fs::remove_dir_all(&s.location.parent).unwrap();
        let report = s.sync();
        assert_eq!((report.downloaded, report.deleted_remote), (1, 0));
        assert!(s.there("Serien/Serie 1.pdf").exists());
        // A single deleted file still goes on both sides.
        std::fs::remove_file(s.here("Serien/Serie 1.pdf")).unwrap();
        assert_eq!(s.sync().deleted_remote, 1);
        assert!(!s.there("Serien/Serie 1.pdf").exists());
    }

    #[test]
    fn remote_paths_join_the_linked_folder() {
        let remote = RemoteFolder {
            server: "s".into(),
            user: "u".into(),
            path: "/01_Uni/E2/".into(),
        };
        assert_eq!(
            dav_path(&remote, "00_Kritzel/a.kritzel"),
            "01_Uni/E2/00_Kritzel/a.kritzel"
        );
        assert_eq!(dav_path(&remote, ""), "01_Uni/E2");
        let whole = RemoteFolder {
            path: String::new(),
            ..remote
        };
        assert_eq!(dav_path(&whole, "a.pdf"), "a.pdf");
    }

    #[test]
    fn the_local_scan_skips_hidden_temporary_and_deleted_files() {
        let dir = std::env::temp_dir().join(format!("kritzl-ablage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("00_Kritzel")).unwrap();
        std::fs::create_dir_all(dir.join(DELETED_DIR)).unwrap();
        std::fs::write(dir.join("00_Kritzel/a.kritzel"), b"abc").unwrap();
        std::fs::write(dir.join("Skript.pdf"), b"pdf").unwrap();
        std::fs::write(dir.join("x.kritzel.tmp"), b"t").unwrap();
        std::fs::write(dir.join(DELETED_DIR).join("alt.pdf"), b"o").unwrap();
        let files = scan_local(&dir).unwrap();
        let names: Vec<&str> = files.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            vec!["00_Kritzel", "00_Kritzel/a.kritzel", "Skript.pdf"]
        );
        assert_eq!(files["00_Kritzel/a.kritzel"].size, 3);
        assert!(files["00_Kritzel"].folder);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleted_files_go_after_the_keep_time_and_recent_ones_stay() {
        let dir = std::env::temp_dir().join(format!("kritzl-ablage-purge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let old = dir.join("sub/alt.kritzel");
        let new = dir.join("neu.kritzel");
        std::fs::write(&old, b"o").unwrap();
        std::fs::write(&new, b"n").unwrap();
        let long_ago =
            std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 24 * 3600);
        std::fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        std::fs::create_dir_all(dir.join("leer")).unwrap();
        purge_deleted(&dir, 30);
        // On Unix the move into `.geloescht/` (here: the creation) is recent, so even an old modification time does
        // not let the file go yet; elsewhere the stamped modification time alone decides.
        assert_eq!(old.exists(), cfg!(unix));
        assert!(!dir.join("leer").exists(), "empty folders go");
        assert!(new.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_report_speaks_only_when_something_happened() {
        assert_eq!(Report::default().summary("E2", "Nextcloud"), None);
        let report = Report {
            downloaded: 2,
            conflicts: vec!["a.kritzel".into()],
            ..Default::default()
        };
        let text = report.summary("E2", "Nextcloud").unwrap();
        assert!(text.contains("2 geladen") && text.contains("Konflikt"));
        assert!(report.changed_local());
    }

    #[test]
    fn local_path_blocks_traversal_and_unsafe_cloud_paths() {
        let root = Path::new("/tmp/kritzl-root");
        assert_eq!(
            local_path(root, "00_Kritzel/a.kritzel").unwrap(),
            root.join("00_Kritzel").join("a.kritzel")
        );
        for bad in [
            "",
            "..",
            "../secret.txt",
            "a/../../etc/passwd",
            "/etc/passwd",
            "C:\\Windows\\win.ini",
            "a\\b",
            "a:b",
            "a/./b",
        ] {
            assert!(
                local_path(root, bad).is_err(),
                "local_path must reject {bad:?}"
            );
        }
    }
}
