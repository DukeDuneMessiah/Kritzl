//! "Neue PDFs automatisch übernehmen" (take over new PDFs automatically): every PDF put into a linked subject folder
//! becomes a notebook of that subject. Pure rules; the host lists the folder, reads the files and saves the notebooks
//! (`kritzl-desktop/src/pdf_inbox.rs`).
//!
//! What was taken over is remembered in [`SEEN_NAME`] beside the notebooks. The file travels with the folder (OneDrive,
//! Nextcloud, Git), so a second device does not take the same PDF over again. A copy a sync client made of it after a
//! conflict (`_pdf_import-PC.json`) counts too: all of them are read together ([`Seen::merge`]).
use crate::library::normalize_folder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const SEEN_NAME: &str = "_pdf_import.json";

/// Is this file the list of PDFs taken over, or a conflict copy of it?
pub fn is_seen_file(name: &str) -> bool {
    name.starts_with("_pdf_import") && name.ends_with(".json")
}

/// PDFs already taken over: path in the subject folder (with `/`) → fingerprint of the content.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    pub files: BTreeMap<String, String>,
    #[serde(flatten)]
    extra: crate::model::Extra,
}

impl Seen {
    pub fn read(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    pub fn write(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn merge(&mut self, other: Seen) {
        for (path, print) in other.files {
            self.files.entry(path).or_insert(print);
        }
        for (key, value) in other.extra {
            self.extra.entry(key).or_insert(value);
        }
    }

    pub fn knows_path(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// The same content under another name or in another subfolder: the PDF was only moved, renamed or copied.
    pub fn knows_content(&self, print: &str) -> bool {
        self.files.values().any(|known| known == print)
    }

    pub fn add(&mut self, path: &str, print: &str) {
        self.files.insert(path.to_owned(), print.to_owned());
    }
}

/// Is this folder searched for PDFs? Not hidden folders and not the source folders of notebooks (`<id>.src`); the
/// folder with the notebooks itself is left out by the host.
pub fn searched_folder(name: &str) -> bool {
    !crate::folder_sync::ignored(name) && !name.to_ascii_lowercase().ends_with(".src")
}

pub fn is_pdf(name: &str) -> bool {
    !crate::folder_sync::ignored(name) && name.to_ascii_lowercase().ends_with(".pdf")
}

/// Title and Kritzl folder of the notebook for a PDF: `Serien/Serie 1.pdf` → (`Serie 1`, `Serien`).
pub fn target(path: &str) -> (String, String) {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let title = name
        .len()
        .checked_sub(4)
        .and_then(|end| name.get(..end))
        .unwrap_or(name);
    (title.trim().to_owned(), normalize_folder(folder))
}

/// Fingerprint of a PDF (FNV-1a, 64 bit, with the length). Only tells files apart, no protection against tampering.
pub fn fingerprint(bytes: &[u8]) -> String {
    format!("{:x}-{:016x}", bytes.len(), fnv(bytes))
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// ID of the notebook. It follows from the subject and the content, so two devices that take over the same PDF before
/// they synced create the same notebook (shown once) instead of two.
pub fn notebook_id(subject: &str, print: &str) -> String {
    format!("pdf{:016x}", fnv(format!("{subject}\n{print}").as_bytes()))
}

/// Notebooks of the subject, to recognize PDFs that already have one.
#[derive(Default)]
pub struct Existing {
    ids: HashSet<String>,
    titles: HashSet<(String, String)>,
}

impl Existing {
    fn key(title: &str, folder: &str) -> (String, String) {
        (title.trim().to_lowercase(), folder.to_lowercase())
    }

    pub fn add(&mut self, id: &str, title: &str, folder: &str) {
        self.ids.insert(id.to_owned());
        self.titles.insert(Self::key(title, folder));
    }

    /// There is a notebook with this ID, or one with the same title in the same folder (opened by hand before, or the
    /// PDF is the notebook's own export).
    pub fn has(&self, id: &str, title: &str, folder: &str) -> bool {
        self.ids.contains(id) || self.titles.contains(&Self::key(title, folder))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subfolders_become_kritzl_folders() {
        assert_eq!(target("Skript.pdf"), ("Skript".into(), String::new()));
        assert_eq!(
            target("Serien/2026/Übung 1.PDF"),
            ("Übung 1".into(), "Serien/2026".into())
        );
        assert!(is_pdf("Übung 1.PDF"));
        for name in [
            "~$Skript.pdf",
            ".Skript.pdf",
            "Skript.pdf.part",
            "Notiz.txt",
        ] {
            assert!(!is_pdf(name), "{name}");
        }
        assert!(searched_folder("Serien"));
        assert!(!searched_folder(".git"));
        assert!(!searched_folder("w1.src"));
    }

    #[test]
    fn moved_pdfs_and_conflict_copies_of_the_list_are_recognized() {
        let print = fingerprint(b"%PDF-1");
        let mut seen = Seen::default();
        seen.add("a.pdf", &print);
        let mut other = Seen::default();
        other.add("b.pdf", &fingerprint(b"%PDF-2"));
        seen.merge(other);
        let back = Seen::read(&seen.write()).unwrap();
        assert_eq!(back, seen);
        assert!(back.knows_path("a.pdf") && back.knows_path("b.pdf"));
        assert!(!back.knows_path("Alt/a.pdf") && back.knows_content(&print));
        assert!(!back.knows_content(&fingerprint(b"%PDF-3")));
        assert!(Seen::read("{\"files\":").is_err());
        assert!(is_seen_file(SEEN_NAME) && is_seen_file("_pdf_import-PC.json"));
        assert!(!is_seen_file("_library.json"));
        // Has to reach the other devices.
        assert!(!crate::folder_sync::ignored(SEEN_NAME));
    }

    #[test]
    fn two_devices_give_the_same_notebook_the_same_id() {
        let print = fingerprint(b"%PDF-1");
        assert_eq!(notebook_id("Mathe", &print), notebook_id("Mathe", &print));
        assert_ne!(notebook_id("Mathe", &print), notebook_id("Physik", &print));
    }

    #[test]
    fn a_notebook_with_the_same_title_counts_only_in_the_same_folder() {
        let mut have = Existing::default();
        have.add("w1", "Serie 1", "Analysis");
        assert!(have.has("x", "serie 1", "Analysis"));
        assert!(!have.has("x", "Serie 1", "Algebra"));
        assert!(have.has("w1", "Anderes", ""));
    }
}
