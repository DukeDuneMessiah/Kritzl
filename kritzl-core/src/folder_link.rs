//! A folder of the library ("linalg/test") linked with a folder in the cloud or on this device. Library folders are only
//! a field of the notebooks, so the notebooks in it are exchanged with the storage subfolder of the linked folder
//! (`00_Kritzel`), where they look like those of a linked subject: paths there count from the linked folder. The rules
//! are here, files and clouds in the host (`kritzl-desktop/src/folder_links.rs`).
use crate::archive::KritzlFile;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A notebook file as it was seen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Version {
    /// File name. Another name alone is no change.
    pub name: String,
    pub size: u64,
    pub mtime: i64,
}

impl Version {
    fn same(&self, other: &Version) -> bool {
        self.size == other.size && self.mtime == other.mtime
    }
}

/// A notebook as both sides had it after the last exchange.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pair {
    pub library: Version,
    pub linked: Version,
}

/// What the last exchange left behind, by notebook ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmarks {
    /// Directory of the library they belong to. In another one every notebook would look deleted.
    pub library: String,
    pub pairs: BTreeMap<String, Pair>,
}

/// The notebooks of one side.
#[derive(Clone, Debug, Default)]
pub struct Side {
    pub notebooks: BTreeMap<String, Version>,
    /// Notebooks in the library that lie in another folder or in the trash.
    pub elsewhere: BTreeSet<String>,
    /// Every file could be read. Otherwise a missing notebook may be one of the others.
    pub complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Library → linked folder.
    Export(String),
    /// Linked folder → library.
    Import(String),
    /// New or changed on both sides: compare the contents.
    Compare(String),
    /// Moved away, trashed or deleted in the library.
    RemoveLinked(String),
    /// Deleted in the linked folder: into the trash of the library.
    Trash(String),
    /// No longer watched.
    Forget(String),
}

/// Compares both sides with the last exchange. Whatever changed wins over a deletion on the other side.
pub fn plan(library: &Side, linked: &Side, known: &BTreeMap<String, Pair>) -> Vec<Step> {
    let ids: BTreeSet<&String> = library
        .notebooks
        .keys()
        .chain(linked.notebooks.keys())
        .chain(known.keys())
        .collect();
    let mut steps = Vec::new();
    for id in ids {
        let pair = known.get(id);
        let away = library.elsewhere.contains(id);
        let step = match (library.notebooks.get(id), linked.notebooks.get(id), pair) {
            (Some(here), Some(there), Some(pair)) => {
                match (!here.same(&pair.library), !there.same(&pair.linked)) {
                    (false, false) => None,
                    (true, false) => Some(Step::Export(id.clone())),
                    (false, true) => Some(Step::Import(id.clone())),
                    (true, true) => Some(Step::Compare(id.clone())),
                }
            }
            (Some(_), Some(_), None) => Some(Step::Compare(id.clone())),
            (Some(_), None, _) if !linked.complete => None,
            (Some(here), None, Some(pair)) if here.same(&pair.library) => {
                Some(Step::Trash(id.clone()))
            }
            (Some(_), None, _) => Some(Step::Export(id.clone())),
            // The library has it in another folder: not a second time.
            (None, Some(_), None) if away => None,
            (None, Some(_), _) if !away && !library.complete => None,
            (None, Some(_), None) => Some(Step::Import(id.clone())),
            (None, Some(there), Some(pair)) => Some(if there.same(&pair.linked) {
                Step::RemoveLinked(id.clone())
            } else if away {
                Step::Forget(id.clone())
            } else {
                Step::Import(id.clone())
            }),
            (None, None, _) => {
                (library.complete && linked.complete).then(|| Step::Forget(id.clone()))
            }
        };
        steps.extend(step);
    }
    steps
}

/// Folder of a notebook as the linked folder knows it: "linalg/test/Serien" in "linalg/test" → "Serien".
pub fn folder_inside(folder: &str, root: &str) -> Option<String> {
    let rest = crate::library::remap_folder(folder, root, "")?;
    Some(rest.trim_start_matches('/').to_owned())
}

/// The way back: "Serien" → "linalg/test/Serien".
pub fn folder_outside(inside: &str, root: &str) -> String {
    match crate::library::normalize_folder(inside) {
        inside if inside.is_empty() => root.to_owned(),
        inside => format!("{root}/{inside}"),
    }
}

/// Both sides hold the same notebook, apart from its times and its place in the library.
pub fn same_content(a: &KritzlFile, b: &KritzlFile) -> bool {
    let plain = |file: &KritzlFile| {
        let mut file = file.clone();
        file.meta.created = 0;
        file.meta.modified = 0;
        file.meta.folder = String::new();
        file
    };
    plain(a) == plain(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(mtime: i64) -> Version {
        Version {
            name: "a.kritzel".into(),
            size: 10,
            mtime,
        }
    }

    fn side(notebook: Option<i64>) -> Side {
        Side {
            notebooks: notebook
                .map(|m| ("a".to_owned(), version(m)))
                .into_iter()
                .collect(),
            complete: true,
            ..Default::default()
        }
    }

    fn known() -> BTreeMap<String, Pair> {
        let pair = Pair {
            library: version(1),
            linked: version(1),
        };
        [("a".to_owned(), pair)].into()
    }

    #[test]
    fn changes_go_to_the_side_that_did_not_change() {
        let a = || "a".to_owned();
        let none = BTreeMap::new();
        for (library, linked, known, step) in [
            (Some(1), None, &none, Some(Step::Export(a()))),
            (None, Some(1), &none, Some(Step::Import(a()))),
            (Some(1), Some(1), &none, Some(Step::Compare(a()))),
            (Some(1), Some(1), &known(), None),
            (Some(2), Some(1), &known(), Some(Step::Export(a()))),
            (Some(1), Some(2), &known(), Some(Step::Import(a()))),
            (Some(2), Some(2), &known(), Some(Step::Compare(a()))),
            (None, Some(1), &known(), Some(Step::RemoveLinked(a()))),
            (Some(1), None, &known(), Some(Step::Trash(a()))),
            // Written on after it was deleted on the other side: it stays.
            (Some(2), None, &known(), Some(Step::Export(a()))),
            (None, Some(2), &known(), Some(Step::Import(a()))),
            (None, None, &known(), Some(Step::Forget(a()))),
        ] {
            let steps = plan(&side(library), &side(linked), known);
            assert_eq!(steps, Vec::from_iter(step), "{library:?} {linked:?}");
        }
    }

    #[test]
    fn nothing_counts_as_deleted_while_files_cannot_be_read() {
        let unreadable = Side {
            complete: false,
            ..Default::default()
        };
        assert_eq!(plan(&unreadable, &side(Some(1)), &known()), []);
        assert_eq!(plan(&unreadable, &side(Some(1)), &BTreeMap::new()), []);
        assert_eq!(plan(&side(Some(1)), &unreadable, &known()), []);
        assert_eq!(plan(&side(Some(1)), &unreadable, &BTreeMap::new()), []);
        assert_eq!(plan(&unreadable, &side(None), &known()), []);
    }

    #[test]
    fn a_notebook_in_another_folder_leaves_and_never_comes_twice() {
        let mut library = side(None);
        library.elsewhere.insert("a".into());
        library.complete = false;
        let remove = [Step::RemoveLinked("a".into())];
        assert_eq!(plan(&library, &side(Some(1)), &known()), remove);
        assert_eq!(plan(&library, &side(Some(1)), &BTreeMap::new()), []);
        let forget = [Step::Forget("a".into())];
        assert_eq!(plan(&library, &side(Some(2)), &known()), forget);
    }

    #[test]
    fn folders_count_from_the_linked_one() {
        for (outside, inside) in [("linalg/test", ""), ("linalg/test/Serien", "Serien")] {
            assert_eq!(
                folder_inside(outside, "linalg/test").as_deref(),
                Some(inside)
            );
            assert_eq!(folder_outside(inside, "linalg/test"), outside);
        }
        assert_eq!(folder_inside("linalg/test2", "linalg/test"), None);
        assert_eq!(folder_inside("linalg", "linalg/test"), None);
    }
}
