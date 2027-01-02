use super::*;
use kritzl_core::notebook_locations::{ONEDRIVE, RemoteFolder};
use std::cell::{Cell, RefCell};

const FOLDER: &str = "linalg/test";

/// A library with the folder "linalg › test", linked with "Uni/Linalg" in a fake cloud or with a folder on this device.
struct Bench {
    dir: PathBuf,
    library: PathBuf,
    link: LinkedFolder,
    cloud: Option<FolderCloud>,
    memory: RefCell<Memory>,
    cancelled: Cell<bool>,
    editing: RefCell<Option<PathBuf>>,
}

impl Drop for Bench {
    fn drop(&mut self) {
        FolderLinks::default().forget(&self.link);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Bench {
    fn new(name: &str, in_cloud: bool) -> Self {
        let dir = std::env::temp_dir().join(format!("kritzl-link-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let library = dir.join("Kritzel/_data");
        std::fs::create_dir_all(&library).unwrap();
        std::fs::create_dir_all(dir.join("cloud/Uni/Linalg")).unwrap();
        std::fs::write(
            library.join("_library.json"),
            r#"{"folders":["linalg/test"]}"#,
        )
        .unwrap();
        let mut target = NotebookLocation {
            id: format!("link-{name}-{}", std::process::id()),
            name: "Linalg".into(),
            parent: dir.join(if in_cloud {
                "mirror"
            } else {
                "cloud/Uni/Linalg"
            }),
            subdirectory: "00_Kritzel".into(),
            extra: Default::default(),
        };
        if in_cloud {
            target.set_remote(Some(&RemoteFolder {
                server: ONEDRIVE.into(),
                user: String::new(),
                path: "Uni/Linalg".into(),
            }));
        }
        let link = LinkedFolder {
            folder: FOLDER.into(),
            library: None,
            target,
        };
        FolderLinks::default().forget(&link);
        Bench {
            cloud: in_cloud.then(|| FolderCloud::fake(dir.join("cloud"), true)),
            dir,
            library,
            link,
            memory: Default::default(),
            cancelled: Cell::new(false),
            editing: Default::default(),
        }
    }

    fn try_run(&self) -> Result<Outcome, String> {
        let hooks = Hooks {
            progress: &|_, _, _| {},
            cancelled: &|| self.cancelled.get(),
            editing: &|| self.editing.borrow().clone(),
            paused: &|_| {},
        };
        let run = Run {
            link: &self.link,
            library: &self.library,
            skip: &[],
            by_title: false,
            hooks: &hooks,
            rest: &AtomicBool::new(false),
        };
        run_link(&run, self.cloud.as_ref(), &mut self.memory.borrow_mut())
    }

    fn run(&self) -> Outcome {
        let out = self.try_run().unwrap();
        assert_eq!(out.failed, Vec::<String>::new());
        out
    }

    /// Nothing left to do.
    fn at_rest(&self) {
        let out = self.run();
        let all = (
            out.pdfs,
            out.arrived,
            out.sent,
            out.removed,
            out.trash.len(),
        );
        assert_eq!(all, (0, 0, 0, 0, 0));
    }

    fn there(&self, path: &str) -> PathBuf {
        self.dir.join("cloud/Uni/Linalg").join(path)
    }

    /// (title, folder) of the notebooks in a directory.
    fn notebooks(dir: &Path) -> Vec<(String, String)> {
        let mut all: Vec<_> = files(dir)
            .iter()
            .map(|p| host::read_notebook_meta(p).unwrap())
            .map(|m| (m.title, m.folder))
            .collect();
        all.sort();
        all
    }

    fn here(&self) -> Vec<(String, String)> {
        Self::notebooks(&self.library)
    }

    fn in_cloud(&self) -> Vec<(String, String)> {
        Self::notebooks(&self.there("00_Kritzel"))
    }
}

fn files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "kritzel"))
        .collect()
}

/// The file of the notebook with this ID.
fn file_of(dir: &Path, id: &str) -> PathBuf {
    files(dir)
        .into_iter()
        .find(|p| host::read_notebook_meta(p).unwrap().id == id)
        .unwrap()
}

fn write(path: &Path, id: &str, title: &str, folder: &str) {
    let meta = serde_json::from_value(serde_json::json!({
        "id": id, "title": title, "folder": folder, "created": 1, "modified": 1,
        "pages": [{"id": "p0", "w": 595, "h": 842}]
    }))
    .unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    host::save_notebook(&KritzlFile::new(meta), path).unwrap();
}

fn pair(title: &str, folder: &str) -> (String, String) {
    (title.into(), folder.into())
}

#[test]
fn a_pdf_in_the_cloud_becomes_a_notebook_in_the_folder_and_notes_go_back() {
    let b = Bench::new("pdf", true);
    let pdf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kritzl-core/tests/fixtures/media.pdf");
    std::fs::create_dir_all(b.there("Serien")).unwrap();
    std::fs::copy(&pdf, b.there("Serien/Serie 1.pdf")).unwrap();
    // Notebooks from before: one in the folder goes out, the one outside stays private.
    write(&b.library.join("old.kritzel"), "old", "Notizen", FOLDER);
    write(
        &b.library.join("other.kritzel"),
        "other",
        "Privat",
        "linalg",
    );
    assert_eq!(b.run().pdfs, 1);
    assert_eq!(
        b.here(),
        [
            pair("Notizen", FOLDER),
            pair("Privat", "linalg"),
            pair("Serie 1", "linalg/test/Serien")
        ]
    );
    // There the folders count from the linked one, as for a subject on the PC.
    assert_eq!(
        b.in_cloud(),
        [pair("Notizen", ""), pair("Serie 1", "Serien")]
    );
    b.at_rest();

    // Written on here.
    write(&b.library.join("old.kritzel"), "old", "Notizen 2", FOLDER);
    assert_eq!(b.run().sent, 1);
    assert_eq!(b.in_cloud()[0], pair("Notizen 2", ""));
    // Written on by the PC.
    write(
        &file_of(&b.there("00_Kritzel"), "old"),
        "old",
        "Notizen vom PC",
        "",
    );
    assert_eq!(b.run().arrived, 1);
    assert_eq!(b.here()[0], pair("Notizen vom PC", FOLDER));
    b.at_rest();
}

#[test]
fn a_folder_on_this_device_works_without_a_cloud() {
    let b = Bench::new("local", false);
    write(
        &b.there("00_Kritzel/x.kritzel"),
        "x",
        "Vom Tablet",
        "Serien",
    );
    write(&b.library.join("a.kritzel"), "a", "Vom PC", FOLDER);
    let out = b.run();
    assert_eq!((out.arrived, out.sent), (1, 1));
    assert_eq!(b.here().len(), 2);
    assert_eq!(b.in_cloud().len(), 2);
    b.at_rest();
}

#[test]
fn moving_and_deleting_goes_both_ways_without_losing_a_notebook() {
    let b = Bench::new("delete", true);
    for id in ["a", "b", "c"] {
        write(&b.library.join(format!("{id}.kritzel")), id, id, FOLDER);
    }
    assert_eq!(b.run().sent, 3);
    // a moves to another folder, b goes into the trash here, c is deleted there.
    write(&b.library.join("a.kritzel"), "a", "a", "Physik");
    std::fs::write(
        b.library.join("_library.json"),
        r#"{"folders":["linalg/test"],"trashed":["b"]}"#,
    )
    .unwrap();
    std::fs::remove_file(file_of(&b.there("00_Kritzel"), "c")).unwrap();
    let out = b.run();
    assert_eq!((out.removed, out.trash), (2, vec!["c".to_owned()]));
    assert!(b.in_cloud().is_empty());
    // The files themselves are all still here.
    assert_eq!(files(&b.library).len(), 3);
}

#[test]
fn changes_on_both_sides_keep_both_versions() {
    let b = Bench::new("conflict", true);
    write(&b.library.join("a.kritzel"), "a", "Alt", FOLDER);
    b.run();
    write(&b.library.join("a.kritzel"), "a", "Hier weiter", FOLDER);
    write(
        &file_of(&b.there("00_Kritzel"), "a"),
        "a",
        "Dort weiter",
        "",
    );
    assert_eq!(b.run().conflicts, ["Hier weiter"]);
    let titles: Vec<String> = b.here().into_iter().map(|(t, _)| t).collect();
    assert_eq!(titles.len(), 2, "{titles:?}");
    assert!(titles[0].starts_with("Dort weiter (Konflikt") && titles[1] == "Hier weiter");
    b.run();
    assert_eq!(b.in_cloud().len(), 2);
    b.at_rest();
}

#[test]
fn a_missing_folder_or_another_library_never_empties_the_linked_folder() {
    let mut b = Bench::new("guard", true);
    write(&b.library.join("a.kritzel"), "a", "Serie", FOLDER);
    b.run();
    // Renamed on another device: the notebook and the folder list arrive here with the new name.
    write(&b.library.join("a.kritzel"), "a", "Serie", "Algebra/test");
    std::fs::write(b.library.join("_library.json"), r#"{"folders":[]}"#).unwrap();
    assert!(b.try_run().is_err());
    assert_eq!(b.in_cloud().len(), 1);
    // Another, empty library: the notebook comes instead of going.
    b.library = b.dir.join("Neu/_data");
    std::fs::create_dir_all(&b.library).unwrap();
    std::fs::write(
        b.library.join("_library.json"),
        r#"{"folders":["linalg/test"]}"#,
    )
    .unwrap();
    assert_eq!(b.run().arrived, 1);
    assert_eq!(b.in_cloud().len(), 1);
    // The local copy was lost.
    std::fs::remove_dir_all(b.dir.join("mirror")).unwrap();
    b.run();
    assert_eq!((b.here().len(), b.in_cloud().len()), (1, 1));
}

#[test]
fn a_stopped_run_and_unreadable_files_delete_nothing() {
    let b = Bench::new("stop", false);
    write(&b.library.join("a.kritzel"), "a", "Serie", FOLDER);
    b.run();
    let there = file_of(&b.there("00_Kritzel"), "a");
    std::fs::write(b.library.join("a.kritzel"), b"broken").unwrap();
    b.run();
    assert!(there.exists());
    std::fs::remove_file(b.library.join("a.kritzel")).unwrap();
    b.cancelled.set(true);
    b.run();
    assert!(there.exists());
}

#[test]
fn the_library_itself_cannot_be_linked() {
    let b = Bench::new("overlap", false);
    let mut target = b.link.target.clone();
    assert!(!overlaps(&target, &b.library));
    for parent in [b.dir.clone(), b.dir.join("Kritzel"), b.library.clone()] {
        target.parent = parent;
        assert!(overlaps(&target, &b.library));
    }
}
