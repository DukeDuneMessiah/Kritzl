//! "Neue PDFs automatisch übernehmen" (host part): PDFs that appear in a linked subject folder (put there in Explorer,
//! or by the OneDrive or Nextcloud client) become notebooks of that subject. Rules in the core
//! (`kritzl_core::pdf_inbox`).
//!
//! Listing the folders, reading the PDFs and saving the notebooks all happen on a background thread; a frame only
//! compares a few times and polls the channel. While a document is open, a check starts only after a pause without
//! input, and the next PDF waits as soon as the pen comes back. The PDFs themselves are never changed.
use super::*;
use kritzl_core::notebook_locations::NotebookLocation;
use kritzl_core::pdf_inbox::{self as rules, Existing, Seen};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::SystemTime;

/// Time between two checks. Coming back to the window or to the library checks at once.
const EVERY: Duration = Duration::from_secs(20);
/// Pause without input before a check while a document is open.
const PAUSE: Duration = Duration::from_secs(5);
/// A PDF whose size or time changes within this time is still being copied and waits for the next check.
const SETTLE: Duration = Duration::from_millis(1500);
/// A file that cannot be read (still locked, offline) is reported only after this many checks.
const READ_TRIES: u8 = 3;

type Stamp = (u64, Option<SystemTime>);

/// Files that failed: with this state they are not converted (`tries` = [`u8::MAX`]) or reported again.
#[derive(Default)]
pub(super) struct Failures(HashMap<PathBuf, (Stamp, u8)>);

#[derive(Default)]
struct Report {
    /// Location ID, name and number of new notebooks.
    imported: Vec<(String, String, usize)>,
    failed: Vec<String>,
    /// Stopped because the user went on writing.
    stopped: bool,
}

struct Job {
    rx: mpsc::Receiver<(Report, Failures)>,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
pub(super) struct PdfInbox {
    job: Option<Job>,
    failures: Failures,
    last: Option<Instant>,
    last_input: Option<Instant>,
    was_focused: bool,
    was_open: bool,
}

impl PdfInbox {
    /// Check at the next opportunity (switched on, subject linked).
    pub fn check_soon(&mut self) {
        self.last = None;
    }
}

struct Candidate {
    path: PathBuf,
    /// Path in the subject folder with `/`.
    rel: String,
    stamp: Stamp,
}

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

/// PDFs in the subject folder and its subfolders that are not in `seen`, in natural order. `skip`: folders with
/// notebooks (this subject's and those of subjects inside it).
fn list(root: &Path, skip: &[PathBuf], seen: &Seen) -> Vec<Candidate> {
    fn walk(
        dir: &Path,
        rel: &str,
        depth: usize,
        skip: &[PathBuf],
        seen: &Seen,
        out: &mut Vec<Candidate>,
    ) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // Links are not followed (OneDrive's files on demand do not count as links).
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let child = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if kind.is_dir() {
                if depth < 8 && rules::searched_folder(&name) && !skip.contains(&entry.path()) {
                    walk(&entry.path(), &child, depth + 1, skip, seen, out);
                }
            } else if kind.is_file()
                && rules::is_pdf(&name)
                && !seen.knows_path(&child)
                && let Some(stamp) = stamp(&entry.path())
                && stamp.0 > 0
            {
                out.push(Candidate {
                    path: entry.path(),
                    rel: child,
                    stamp,
                });
            }
        }
    }
    let mut out = Vec::new();
    walk(root, "", 0, skip, seen, &mut out);
    out.sort_by(|a, b| kritzl_core::onenote::natural_cmp(&a.rel, &b.rel));
    out
}

/// The PDFs taken over so far. An unreadable list is an error: without it every PDF would come again.
fn read_seen(data: &Path) -> Result<Seen, String> {
    let mut seen = Seen::default();
    for entry in std::fs::read_dir(data).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if rules::is_seen_file(&name) {
            let text = std::fs::read_to_string(entry.path()).map_err(|e| format!("{name}: {e}"))?;
            seen.merge(Seen::read(&text).map_err(|e| format!("{name}: {e}"))?);
        }
    }
    Ok(seen)
}

fn write_seen(data: &Path, seen: &Seen) -> Result<(), String> {
    let file = data.join(rules::SEEN_NAME);
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, seen.write())
        .and_then(|()| std::fs::rename(&tmp, &file))
        .map_err(|e| format!("{}: {e}", rules::SEEN_NAME))
}

fn existing(data: &Path) -> Existing {
    let mut have = Existing::default();
    for entry in std::fs::read_dir(data).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Notebooks that are only in the Nextcloud are not downloaded for this.
        if name.ends_with(".kritzel")
            && !crate::nextcloud_client_host::is_dehydrated(&entry.path(), &name)
            && let Ok(meta) = host::read_notebook_meta(&entry.path())
        {
            have.add(&meta.id, &meta.title, &meta.folder);
        }
    }
    have
}

impl Failures {
    fn known(&self, path: &Path, stamp: Stamp) -> u8 {
        self.0
            .get(path)
            .filter(|(at, _)| *at == stamp)
            .map_or(0, |(_, tries)| *tries)
    }
}

/// Takes over the new PDFs of one subject; the number of new notebooks.
fn import_subject(
    location: &NotebookLocation,
    skip: &[PathBuf],
    by_title: bool,
    settle: Duration,
    stop: &AtomicBool,
    failures: &mut Failures,
    report: &mut Report,
) -> usize {
    // Folder not reachable (drive not connected): try again later without a message.
    let Ok(data) = locations_ui::location_directory(location, false) else {
        return 0;
    };
    let seen_path = data.join(rules::SEEN_NAME);
    let mut seen = match read_seen(&data) {
        Ok(seen) => seen,
        Err(error) => {
            if failures.known(&seen_path, (0, None)) == 0 {
                failures.0.insert(seen_path, ((0, None), 1));
                report.failed.push(error);
            }
            return 0;
        }
    };
    failures.0.remove(&seen_path);
    // As it is spelled on disk (Windows ignores upper and lower case).
    let skip: Vec<PathBuf> = skip.iter().cloned().chain([data.clone()]).collect();
    let mut found = list(&location.parent, &skip, &seen);
    found.retain(|c| failures.known(&c.path, c.stamp) != u8::MAX);
    if found.is_empty() {
        return 0;
    }
    std::thread::sleep(settle);
    found.retain(|c| stamp(&c.path) == Some(c.stamp));
    let mut have = existing(&data);
    let mut count = 0;
    for pdf in found {
        if stop.load(Ordering::Relaxed) {
            report.stopped = true;
            break;
        }
        let (title, folder) = rules::target(&pdf.rel);
        let bytes = match std::fs::read(&pdf.path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let tries = failures.known(&pdf.path, pdf.stamp).saturating_add(1);
                if tries == READ_TRIES {
                    report.failed.push(format!("{}: {error}", pdf.rel));
                }
                failures
                    .0
                    .insert(pdf.path, (pdf.stamp, tries.min(READ_TRIES + 1)));
                continue;
            }
        };
        let print = rules::fingerprint(&bytes);
        let id = rules::notebook_id(&location.name, &print);
        if !seen.knows_content(&print) && !have.has(&id, &title, &folder) {
            // A damaged PDF must not end the thread and come back with every check.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                folder_import::import_file(
                    "pdf", "pdf", &bytes, &id, &title, &folder, false, &data, by_title,
                )
            }))
            .unwrap_or_else(|_| Err("Die PDF ist beschädigt.".into()));
            if let Err(error) = result {
                report.failed.push(format!("{}: {error}", pdf.rel));
                failures.0.insert(pdf.path, (pdf.stamp, u8::MAX));
                continue;
            }
            have.add(&id, &title, &folder);
            count += 1;
        }
        failures.0.remove(&pdf.path);
        seen.add(&pdf.rel, &print);
        // After every PDF: quitting in between does not take one over twice.
        if let Err(error) = write_seen(&data, &seen) {
            report.failed.push(error);
            break;
        }
    }
    count
}

/// Takes over the new PDFs of a folder linked with a library folder (`folder_links`): the number of new notebooks in its
/// storage subfolder, and errors.
pub(super) fn import_folder(
    location: &NotebookLocation,
    skip: &[PathBuf],
    by_title: bool,
    stop: &AtomicBool,
    failures: &mut Failures,
) -> (usize, Vec<String>) {
    let settle = if cfg!(test) { Duration::ZERO } else { SETTLE };
    let mut report = Report::default();
    let count = import_subject(
        location,
        skip,
        by_title,
        settle,
        stop,
        failures,
        &mut report,
    );
    (count, report.failed)
}

impl App {
    /// Called once per frame; `busy`: pen near or input in this frame.
    pub(super) fn pdf_inbox_step(&mut self, ctx: &egui::Context, busy: bool) {
        if self.pdf_inbox.job.is_some() {
            self.poll_pdf_inbox(ctx, busy);
            return;
        }
        if !self.cfg.locations.entries.iter().any(|l| l.imports_pdfs()) {
            return;
        }
        let open = self.document_open();
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let inbox = &mut self.pdf_inbox;
        if (focused && !inbox.was_focused) || (!open && inbox.was_open) {
            inbox.last = None;
        }
        inbox.was_focused = focused;
        inbox.was_open = open;
        if busy {
            inbox.last_input = Some(Instant::now());
        }
        let mut wait = inbox
            .last
            .map_or(Duration::ZERO, |t| EVERY.saturating_sub(t.elapsed()));
        if open && let Some(input) = inbox.last_input {
            wait = wait.max(PAUSE.saturating_sub(input.elapsed()));
        }
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        inbox.last = Some(Instant::now());
        let skip: Vec<PathBuf> = self
            .cfg
            .locations
            .entries
            .iter()
            .filter_map(|l| l.data_path().ok())
            .collect();
        let subjects: Vec<NotebookLocation> = self
            .cfg
            .locations
            .entries
            .iter()
            .filter(|l| l.imports_pdfs() && self.ablage.ready_for_pdfs(l))
            .cloned()
            .collect();
        let by_title = self.cfg.settings.file_names_from_titles;
        let mut failures = std::mem::take(&mut self.pdf_inbox.failures);
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        self.pdf_inbox.job = Some(Job {
            rx,
            stop: stop.clone(),
        });
        let ctx = ctx.clone();
        host::spawn_job(move || {
            let mut report = Report::default();
            for location in &subjects {
                let count = import_subject(
                    location,
                    &skip,
                    by_title,
                    SETTLE,
                    &stop,
                    &mut failures,
                    &mut report,
                );
                if count > 0 {
                    report
                        .imported
                        .push((location.id.clone(), location.name.clone(), count));
                }
            }
            let _ = tx.send((report, failures));
            ctx.request_repaint();
        });
    }

    fn poll_pdf_inbox(&mut self, ctx: &egui::Context, busy: bool) {
        let open = self.document_open();
        let inbox = &mut self.pdf_inbox;
        if busy {
            inbox.last_input = Some(Instant::now());
        }
        let Some(job) = &inbox.job else {
            return;
        };
        if busy && open {
            job.stop.store(true, Ordering::Relaxed);
        }
        let report = match job.rx.try_recv() {
            Ok((report, failures)) => {
                inbox.failures = failures;
                report
            }
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Report::default(),
        };
        inbox.job = None;
        if report.stopped {
            inbox.last = None;
        }
        // Wakes up for the next check.
        ctx.request_repaint_after(if report.stopped { PAUSE } else { EVERY });
        if !report.imported.is_empty() {
            let active = self.cfg.locations.active.as_deref();
            if report
                .imported
                .iter()
                .any(|(id, ..)| Some(id.as_str()) == active)
            {
                self.lib.scan_async(ctx);
                // Subject directly in the cloud: upload the new notebooks.
                self.ablage_due = true;
            }
            self.lib.refresh_subject_counts();
        }
        let mut parts: Vec<String> = report
            .imported
            .iter()
            .map(|(_, name, count)| {
                let pdfs = crate::i18n::plural(*count as u64, "{} neue PDF", "{} neue PDFs");
                crate::i18n::trs(format!("{pdfs} in „{name}“ übernommen."))
            })
            .collect();
        if let Some(first) = report.failed.first() {
            parts.push(crate::i18n::trs(format!(
                "PDF nicht übernommen: {}",
                crate::i18n::tx(first)
            )));
            if report.failed.len() > 1 {
                parts.push(format!("(+{})", report.failed.len() - 1));
            }
        }
        if !parts.is_empty() {
            self.toast(parts.join(" "));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn subject(name: &str) -> (Folder, NotebookLocation, PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "kritzl-pdf-inbox-{name}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let parent = base.join("Mathe");
        std::fs::create_dir_all(&parent).unwrap();
        let mut location = NotebookLocation {
            id: "math".into(),
            name: "Mathe".into(),
            parent,
            subdirectory: "00_Kritzel".into(),
            extra: Default::default(),
        };
        let data = locations_ui::location_directory(&location, true).unwrap();
        location.parent = data.parent().unwrap().to_path_buf();
        location.set_imports_pdfs(true);
        (Folder(base), location, data)
    }

    fn pdf() -> Vec<u8> {
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../kritzl-core/tests/fixtures/media.pdf"),
        )
        .unwrap()
    }

    /// The same PDF with other content (bytes after the end are ignored).
    fn other_pdf(n: u8) -> Vec<u8> {
        let mut bytes = pdf();
        bytes.extend([b'\n', b'%', b'0' + n, b'\n']);
        bytes
    }

    fn check(location: &NotebookLocation, failures: &mut Failures) -> (usize, Report) {
        let mut report = Report::default();
        let count = import_subject(
            location,
            &[location.data_path().unwrap()],
            true,
            Duration::ZERO,
            &AtomicBool::new(false),
            failures,
            &mut report,
        );
        (count, report)
    }

    fn notebooks(data: &Path) -> Vec<(String, String)> {
        let mut all: Vec<_> = std::fs::read_dir(data)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".kritzel"))
            .map(|e| host::read_notebook_meta(&e.path()).unwrap())
            .map(|m| (m.folder, m.title))
            .collect();
        all.sort();
        all
    }

    #[test]
    fn a_pdf_put_into_the_subject_folder_becomes_one_notebook() {
        let (_guard, location, data) = subject("new");
        let mut failures = Failures::default();
        let skript = location.parent.join("Skript.pdf");
        std::fs::write(&skript, pdf()).unwrap();
        std::fs::create_dir(location.parent.join("Serien")).unwrap();
        std::fs::write(location.parent.join("Serien/Serie 1.pdf"), other_pdf(1)).unwrap();
        // Not a PDF of the subject: beside the notebooks.
        std::fs::write(data.join("Export.pdf"), other_pdf(2)).unwrap();
        assert_eq!(check(&location, &mut failures).0, 2);
        let expected = [
            (String::new(), "Skript".to_owned()),
            ("Serien".to_owned(), "Serie 1".to_owned()),
        ];
        assert_eq!(notebooks(&data), expected);
        assert_eq!(std::fs::read(&skript).unwrap(), pdf());
        // Nothing new, moved or renamed: no second notebook.
        assert_eq!(check(&location, &mut failures).0, 0);
        std::fs::rename(&skript, location.parent.join("Serien/Skript neu.pdf")).unwrap();
        assert_eq!(check(&location, &mut failures).0, 0);
        // A deleted notebook does not come back.
        std::fs::remove_file(data.join("Skript.kritzel")).unwrap();
        assert_eq!(check(&location, &mut failures).0, 0);
        assert_eq!(notebooks(&data).len(), 1);
        // Later another one.
        std::fs::write(location.parent.join("Serien/Serie 2.pdf"), other_pdf(3)).unwrap();
        assert_eq!(check(&location, &mut failures).0, 1);
    }

    #[test]
    fn a_broken_pdf_is_reported_once_and_does_not_stop_the_others() {
        let (_guard, location, data) = subject("broken");
        let mut failures = Failures::default();
        let broken = location.parent.join("A.pdf");
        std::fs::write(&broken, b"no pdf").unwrap();
        std::fs::write(location.parent.join("B.pdf"), pdf()).unwrap();
        let (count, report) = check(&location, &mut failures);
        assert_eq!((count, report.failed.len()), (1, 1));
        let (count, report) = check(&location, &mut failures);
        assert_eq!((count, report.failed.len()), (0, 0));
        // Copied again, now complete.
        std::fs::write(&broken, other_pdf(1)).unwrap();
        assert_eq!(check(&location, &mut failures).0, 1);
        assert_eq!(notebooks(&data).len(), 2);
    }

    #[test]
    fn without_a_readable_list_nothing_is_taken_over_again() {
        let (_guard, location, data) = subject("list");
        let mut failures = Failures::default();
        std::fs::write(location.parent.join("A.pdf"), pdf()).unwrap();
        std::fs::write(data.join(rules::SEEN_NAME), "{\"files\":").unwrap();
        let (count, report) = check(&location, &mut failures);
        assert_eq!((count, report.failed.len()), (0, 1));
        assert!(check(&location, &mut failures).1.failed.is_empty());
        assert!(notebooks(&data).is_empty());
    }

    /// The whole way in both views: the switch is on, the library shows the notebook by itself.
    #[test]
    fn the_library_shows_new_pdfs_in_the_classic_and_the_ribbon_view() {
        for ribbon in [false, true] {
            let (_guard, location, _data) = subject(if ribbon { "ribbon" } else { "classic" });
            std::fs::write(location.parent.join("Skript.pdf"), pdf()).unwrap();
            let mut cfg = Config::from_json(serde_json::json!({}));
            cfg.settings.one_note_layout = ribbon;
            cfg.locations.insert(location).unwrap();
            let mut app = App::build(cfg, crate::pen::PenInput::empty(), None);
            app.refresh_library_location();
            assert!(app.lib.split_candidates("").is_empty());
            let ctx = egui::Context::default();
            let mut frame = eframe::Frame::_new_kittest();
            let mut n = 0;
            let started = Instant::now();
            while app.lib.split_candidates("").is_empty() {
                assert!(
                    started.elapsed() < Duration::from_secs(30),
                    "ribbon {ribbon}"
                );
                let input = crate::qa_render::input(1200.0, 800.0, n);
                n += 1;
                let mut out = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
                out.textures_delta.clear();
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(app.lib.split_candidates("")[0].meta.title, "Skript");
            assert!(app.toast.is_some());
        }
    }

    /// Picture of the dialog and the library in the classic view:
    /// `cargo test -p kritzl-desktop --lib pdf_inbox_snapshot -- --ignored`, images in `qa_render::dir()`.
    #[test]
    #[ignore = "renders images"]
    fn pdf_inbox_snapshot() {
        use crate::qa_render;
        let (_guard, location, _data) = subject("snapshot");
        std::fs::write(location.parent.join("Skript.pdf"), pdf()).unwrap();
        let mut cfg = Config::from_json(serde_json::json!({}));
        cfg.settings.one_note_layout = false;
        cfg.locations.insert(location).unwrap();
        let mut app = App::build(cfg, crate::pen::PenInput::empty(), None);
        app.refresh_library_location();
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        for (name, dialog, frames) in [
            ("pdf_uebernahme_bibliothek", false, 150),
            ("pdf_uebernahme_dialog", true, 10),
        ] {
            app.locations_ui.open = dialog;
            let mut output = None;
            for n in 0..frames {
                let input = qa_render::input(1280.0, 720.0, n);
                let mut out = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
                qa_render::upload(&mut out);
                output = Some(out);
                std::thread::sleep(Duration::from_millis(20));
            }
            qa_render::save(&ctx, output.unwrap(), 1280.0, 720.0, name);
        }
    }
}
