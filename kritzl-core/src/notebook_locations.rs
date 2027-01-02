//! Local mapping of subject folders to freely named subfolders for notebooks.
use crate::model::Extra;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotebookLocation {
    pub id: String,
    pub name: String,
    pub parent: PathBuf,
    pub subdirectory: String,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Nextcloud folder mirrored by a storage location (Nextcloud storage location, `docs/NEXTCLOUD.md`): the subject
/// folder `parent` is then a local copy of this folder, and Kritzl syncs both file by file (`folder_sync`). A OneDrive
/// folder is the same with [`ONEDRIVE`] as the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFolder {
    /// `https://cloud.example.org`
    pub server: String,
    /// User ID of the account (WebDAV path).
    pub user: String,
    /// Folder from the account's root, e.g. `01_Uni/Semester 3/Physik 2`.
    pub path: String,
}

const REMOTE_KEY: &str = "nextcloud";
/// Own key: a version that only knows the Nextcloud then sees an ordinary folder and does not sync it wrongly.
const ONEDRIVE_KEY: &str = "onedrive";
/// Server of a OneDrive folder ([`RemoteFolder::server`]); `user` is then the Microsoft account.
pub const ONEDRIVE: &str = "OneDrive";
const IMPORT_PDFS_KEY: &str = "importPdfs";

impl RemoteFolder {
    pub fn is_onedrive(&self) -> bool {
        self.server == ONEDRIVE
    }

    /// "Nextcloud" or "OneDrive", for messages.
    pub fn provider(&self) -> &'static str {
        if self.is_onedrive() {
            ONEDRIVE
        } else {
            "Nextcloud"
        }
    }
}

impl NotebookLocation {
    /// Linked cloud folder if the subject lives directly in the Nextcloud or in OneDrive.
    pub fn remote(&self) -> Option<RemoteFolder> {
        [REMOTE_KEY, ONEDRIVE_KEY]
            .iter()
            .find_map(|key| self.extra.get(*key))
            .and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    /// Does the subject live directly in the cloud? Cheap enough for every frame.
    pub fn is_remote(&self) -> bool {
        self.extra.contains_key(REMOTE_KEY) || self.extra.contains_key(ONEDRIVE_KEY)
    }

    pub fn set_remote(&mut self, remote: Option<&RemoteFolder>) {
        self.extra.remove(REMOTE_KEY);
        self.extra.remove(ONEDRIVE_KEY);
        if let Some((remote, value)) = remote.and_then(|r| Some((r, serde_json::to_value(r).ok()?)))
        {
            let key = if remote.is_onedrive() {
                ONEDRIVE_KEY
            } else {
                REMOTE_KEY
            };
            self.extra.insert(key.into(), value);
        }
    }

    /// New PDFs in the subject folder become notebooks by themselves (`pdf_inbox`). Off unless switched on.
    pub fn imports_pdfs(&self) -> bool {
        self.extra
            .get(IMPORT_PDFS_KEY)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    }

    pub fn set_imports_pdfs(&mut self, on: bool) {
        if on {
            self.extra.insert(IMPORT_PDFS_KEY.into(), true.into());
        } else {
            self.extra.remove(IMPORT_PDFS_KEY);
        }
    }

    pub fn data_path(&self) -> Result<PathBuf, String> {
        if self.id.is_empty() || self.name.trim().is_empty() || !self.parent.is_absolute() {
            return Err("Name und absoluter Fachordner sind erforderlich.".into());
        }
        validate_subdirectory(&self.subdirectory)?;
        Ok(self.parent.join(&self.subdirectory))
    }
}

/// The name is exactly one level below the subject folder and usable on Windows/Linux.
pub fn validate_subdirectory(name: &str) -> Result<(), String> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].into_iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        });
    if name.is_empty()
        || name.trim() != name
        || name.ends_with('.')
        || reserved
        || name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
    {
        return Err(
            "Gib einen einzelnen gültigen Unterordnernamen ein, zum Beispiel 00_Kritzel.".into(),
        );
    }
    Ok(())
}

/// A folder of a library linked with a folder in the cloud or on this device (`folder_link`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedFolder {
    /// Path in the library, e.g. `linalg/test`.
    pub folder: String,
    /// Subject whose library has the folder; `None` = the main folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// The linked folder. In the cloud `parent` is its local copy, as for a subject.
    pub target: NotebookLocation,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotebookLocations {
    pub entries: Vec<NotebookLocation>,
    pub active: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<LinkedFolder>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl NotebookLocations {
    pub fn active(&self) -> Result<Option<&NotebookLocation>, String> {
        let Some(id) = &self.active else {
            return Ok(None);
        };
        self.entries
            .iter()
            .find(|loc| &loc.id == id)
            .map(Some)
            .ok_or_else(|| "Die gewählte Ablage ist nicht mehr verknüpft.".into())
    }

    pub fn insert(&mut self, location: NotebookLocation) -> Result<(), String> {
        let path = location.data_path()?;
        if self
            .entries
            .iter()
            .any(|entry| entry.id == location.id || entry.data_path().as_ref() == Ok(&path))
        {
            return Err("Diese Ablage ist schon verknüpft.".into());
        }
        self.active = Some(location.id.clone());
        self.entries.push(location);
        Ok(())
    }

    pub fn select(&mut self, id: Option<String>) -> Result<(), String> {
        if let Some(id) = &id {
            let location = self
                .entries
                .iter()
                .find(|loc| &loc.id == id)
                .ok_or("Die gewählte Ablage ist nicht mehr verknüpft.")?;
            location.data_path()?;
        }
        self.active = id;
        Ok(())
    }

    /// Moves a linked subject to a list position. The ID of the active storage location stays.
    pub fn move_to(&mut self, id: &str, to: usize) -> bool {
        let Some(from) = self.entries.iter().position(|location| location.id == id) else {
            return false;
        };
        if from == to || to >= self.entries.len() {
            return false;
        }
        let location = self.entries.remove(from);
        self.entries.insert(to, location);
        true
    }

    /// Links a library folder. Neither it nor a folder above or below may be linked already.
    pub fn link_folder(&mut self, link: LinkedFolder) -> Result<(), String> {
        use crate::library::in_folder_tree;
        let path = link.target.data_path()?;
        if self.folders.iter().any(|l| {
            l.library == link.library
                && (in_folder_tree(&l.folder, &link.folder)
                    || in_folder_tree(&link.folder, &l.folder))
        }) {
            return Err("Dieser Ordner, ein Ordner darin oder darüber ist schon verknüpft.".into());
        }
        let remote = link.target.remote();
        let taken = |other: &NotebookLocation| {
            other.data_path().as_ref() == Ok(&path)
                || (remote.is_some() && other.remote() == remote)
        };
        if self.entries.iter().any(taken) || self.folders.iter().any(|l| taken(&l.target)) {
            return Err("Diese Ablage ist schon verknüpft.".into());
        }
        self.folders.push(link);
        Ok(())
    }

    /// The link of exactly this folder in the library shown now.
    pub fn linked_folder(&self, folder: &str) -> Option<&LinkedFolder> {
        self.folders
            .iter()
            .find(|l| l.library == self.active && l.folder == folder)
    }

    /// A folder of the library shown now was renamed or moved: links in it follow. `false`: there are none.
    pub fn relocate_folder(&mut self, from: &str, to: &str) -> bool {
        let mut changed = false;
        for link in self.folders.iter_mut().filter(|l| l.library == self.active) {
            if let Some(folder) = crate::library::remap_folder(&link.folder, from, to) {
                link.folder = folder;
                changed = true;
            }
        }
        changed
    }

    /// Removes the links of a folder of the library shown now and of the folders in it.
    pub fn unlink_folder(&mut self, folder: &str) -> Vec<LinkedFolder> {
        let active = self.active.clone();
        let (gone, kept) = std::mem::take(&mut self.folders)
            .into_iter()
            .partition(|l| {
                l.library == active && crate::library::in_folder_tree(&l.folder, folder)
            });
        self.folders = kept;
        gone
    }

    pub fn unlink(&mut self, id: &str) {
        self.entries.retain(|entry| entry.id != id);
        self.folders.retain(|l| l.library.as_deref() != Some(id));
        if self.active.as_deref() == Some(id) {
            self.active = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_cannot_escape_the_selected_parent() {
        for name in [
            "",
            ".",
            "..",
            "dir/inside",
            r"dir\inside",
            "C:other",
            "NUL.txt",
            "COM1",
            "Ende.",
            "Notizen ",
            "a\0b",
        ] {
            assert!(validate_subdirectory(name).is_err(), "{name:?}");
        }
        for name in [
            "00_Kritzel",
            "01 Notizen",
            "_data",
            "Mitschriften.2026",
            "Übungen",
        ] {
            assert!(validate_subdirectory(name).is_ok(), "{name:?}");
        }
    }

    #[test]
    fn locations_keep_independent_paths_and_an_explicit_selection() {
        let parent = std::env::temp_dir();
        let math = NotebookLocation {
            id: "math".into(),
            name: "Mathe".into(),
            parent: parent.join("mathe"),
            subdirectory: "01_Kritzel".into(),
            extra: Extra::default(),
        };
        let physics = NotebookLocation {
            id: "physics".into(),
            name: "Physik".into(),
            parent: parent.join("physik"),
            subdirectory: "00_Notizen".into(),
            extra: Extra::default(),
        };
        let mut locations = NotebookLocations::default();
        locations.insert(math.clone()).unwrap();
        locations.insert(physics.clone()).unwrap();
        assert_eq!(locations.active().unwrap(), Some(&physics));
        assert!(locations
            .insert(NotebookLocation {
                id: "duplicate".into(),
                ..math.clone()
            })
            .is_err());
        assert!(locations.move_to("physics", 0));
        assert!(!locations.move_to("physics", 0));
        assert!(!locations.move_to("physics", 2));
        assert!(!locations.move_to("missing", 1));
        assert_eq!(locations.active().unwrap(), Some(&physics));
        let mut reopened: NotebookLocations =
            serde_json::from_slice(&serde_json::to_vec(&locations).unwrap()).unwrap();
        assert_eq!(reopened.entries, [physics.clone(), math.clone()]);
        reopened.select(Some(math.id.clone())).unwrap();
        assert_eq!(
            reopened.active().unwrap().unwrap().data_path().unwrap(),
            parent.join("mathe/01_Kritzel")
        );
        reopened.unlink(&math.id);
        assert_eq!(reopened.active().unwrap(), None);
        assert_eq!(reopened.entries, [physics]);
    }

    #[test]
    fn a_library_folder_is_linked_once_and_follows_its_folder() {
        let link = |id: &str, folder: &str, library: Option<&str>| LinkedFolder {
            folder: folder.into(),
            library: library.map(str::to_owned),
            target: NotebookLocation {
                id: id.into(),
                name: id.into(),
                parent: std::env::temp_dir().join(id),
                subdirectory: "00_Kritzel".into(),
                extra: Extra::default(),
            },
        };
        let mut locations = NotebookLocations::default();
        assert!(!serde_json::to_string(&locations)
            .unwrap()
            .contains("folders"));
        locations
            .link_folder(link("a", "linalg/test", None))
            .unwrap();
        for folder in ["linalg", "linalg/test", "linalg/test/Serien"] {
            assert!(locations.link_folder(link("b", folder, None)).is_err());
        }
        assert!(locations.link_folder(link("a", "Physik", None)).is_err());
        locations
            .link_folder(link("b", "linalg/test2", None))
            .unwrap();
        locations
            .link_folder(link("c", "linalg/test", Some("math")))
            .unwrap();
        let text = serde_json::to_string(&locations).unwrap();
        assert_eq!(
            serde_json::from_str::<NotebookLocations>(&text).unwrap(),
            locations
        );

        assert!(locations.relocate_folder("linalg", "Algebra"));
        assert!(!locations.relocate_folder("linalg", "Algebra"));
        assert!(locations.linked_folder("Algebra/test").is_some());
        assert!(locations.linked_folder("linalg/test").is_none());
        assert_eq!(locations.unlink_folder("Algebra").len(), 2);
        // The one of the other library is untouched until that is unlinked.
        assert_eq!(locations.folders.len(), 1);
        locations.unlink("math");
        assert!(locations.folders.is_empty());
    }

    #[test]
    fn a_nextcloud_folder_link_survives_saving_and_can_be_removed() {
        let mut location = NotebookLocation {
            id: "nc".into(),
            name: "Physik 2".into(),
            parent: PathBuf::from("/spiegel/Physik 2"),
            subdirectory: "00_Kritzel".into(),
            extra: Extra::default(),
        };
        assert_eq!(location.remote(), None);
        let remote = RemoteFolder {
            server: "https://cloud.example.org".into(),
            user: "anna".into(),
            path: "01_Uni/Physik 2".into(),
        };
        location.set_remote(Some(&remote));
        let text = serde_json::to_string(&location).unwrap();
        assert!(text.contains("\"nextcloud\""));
        let back: NotebookLocation = serde_json::from_str(&text).unwrap();
        assert_eq!(back.remote(), Some(remote));
        let onedrive = RemoteFolder {
            server: ONEDRIVE.into(),
            user: "anna@example.org".into(),
            path: "Studium/Mathe".into(),
        };
        location.set_remote(Some(&onedrive));
        let text = serde_json::to_string(&location).unwrap();
        assert!(text.contains("\"onedrive\"") && !text.contains("\"nextcloud\""));
        let back: NotebookLocation = serde_json::from_str(&text).unwrap();
        assert_eq!(back.remote().unwrap().provider(), "OneDrive");
        location.set_remote(None);
        assert_eq!(location.remote(), None);
        assert!(!location.imports_pdfs());
        location.set_imports_pdfs(true);
        let text = serde_json::to_string(&location).unwrap();
        let mut back: NotebookLocation = serde_json::from_str(&text).unwrap();
        assert!(back.imports_pdfs());
        back.set_imports_pdfs(false);
        assert!(!back.imports_pdfs());
    }
}
