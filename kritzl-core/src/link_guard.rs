//! Paths that come out of a notebook or note. The file may be from somebody else, so a path in it must not make Kritzl
//! contact another computer (on Windows `\\server\share\…` signs in there by itself) or read any file it likes.

use std::path::{Path, PathBuf};

/// Server and share of a network path (`\\server\share\…`), lower case. `Some(None)`: a device path (`\\.\…`).
fn network(path: &Path) -> Option<Option<(String, String)>> {
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let mut rest = text.strip_prefix("\\\\")?;
    if let Some(verbatim) = rest.strip_prefix("?\\") {
        match verbatim.strip_prefix("unc\\") {
            Some(unc) => rest = unc,
            // `\\?\C:\…` is an ordinary local path, as Windows writes it out in full.
            None if verbatim.as_bytes().get(1) == Some(&b':') => return None,
            None => return Some(None),
        }
    }
    let mut parts = rest.split('\\');
    let (server, share) = (parts.next()?, parts.next().unwrap_or_default());
    if matches!(server, "." | "?" | "") {
        return Some(None);
    }
    Some(Some((server.into(), share.into())))
}

/// May a path that stands in the file inside `home` be opened? Local paths may; network paths only on the share `home`
/// itself is on.
pub fn allowed(path: &Path, home: Option<&Path>) -> bool {
    match network(path) {
        None => true,
        Some(None) => false,
        Some(there) => home.and_then(network) == Some(there),
    }
}

/// Does `path` have one of these extensions (lower case)?
pub fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    extension.is_some_and(|e| extensions.contains(&e.as_str()))
}

/// Source PDF beside a notebook (`<notebook>.src/<source>.pdf`). `None` if the name of the source leads elsewhere.
pub fn side_pdf(notebook: &Path, source: &str) -> Option<PathBuf> {
    let plain = !source.is_empty() && !source.contains(['/', '\\', ':', '\0']);
    plain.then(|| notebook.with_extension("src").join(format!("{source}.pdf")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_paths_and_the_share_of_the_notebook_are_allowed() {
        let home = Path::new(r"C:\Notes");
        for local in [
            r"C:\Data\a.csv",
            "/home/me/a.csv",
            "../a.csv",
            r"\\?\C:\a.csv",
        ] {
            assert!(allowed(Path::new(local), Some(home)), "{local}");
        }
        for foreign in [
            r"\\evil\share\a.csv",
            "//evil/share/a.csv",
            r"\/evil\share/a.csv",
            r"\\?\UNC\evil\share\a.csv",
            r"\\.\pipe\a.csv",
        ] {
            assert!(!allowed(Path::new(foreign), Some(home)), "{foreign}");
            assert!(!allowed(Path::new(foreign), None), "{foreign}");
        }
        // A library on a network drive keeps its links.
        let share = Path::new(r"\\NAS\Study\Notes");
        assert!(allowed(Path::new(r"\\nas\study\Data\a.csv"), Some(share)));
        assert!(allowed(Path::new(r"\\?\UNC\nas\study\a.csv"), Some(share)));
        assert!(!allowed(Path::new(r"\\nas\other\a.csv"), Some(share)));
    }

    #[test]
    fn a_source_beside_the_notebook_cannot_lead_elsewhere() {
        let notebook = Path::new("/notes/a.kritzel");
        assert_eq!(
            side_pdf(notebook, "s1"),
            Some(PathBuf::from("/notes/a.src/s1.pdf"))
        );
        for bad in ["", "../b", r"\\evil\share\x", "/etc/x", "C:x"] {
            assert_eq!(side_pdf(notebook, bad), None, "{bad}");
        }
    }
}
