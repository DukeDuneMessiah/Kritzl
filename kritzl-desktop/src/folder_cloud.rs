//! The cloud behind a subject that lives directly in the Nextcloud (WebDAV) or in OneDrive (Graph): the few commands the
//! folder sync (`nextcloud_ablage.rs`) and the folder picker need, the same for both. Paths count from the root of the
//! account. An entry's `etag` changes with the content of a file or of anything below a folder; a folder without one is
//! read every time.
//!
//! All calls block: only from background threads.
use crate::nextcloud_host as nch;
use crate::onedrive_host::{self as od, Account, UploadError};
use kritzl_core::notebook_locations::{ONEDRIVE, RemoteFolder};
use kritzl_core::sync_state::RemoteItem;
use std::cell::RefCell;
use std::path::Path;

pub struct FolderCloud {
    account: RefCell<Account>,
    /// A folder on this device in place of the cloud.
    #[cfg(test)]
    fake: Option<fake::Fake>,
}

/// The folder `path` of this account, as it is stored with the subject.
pub fn remote_folder(account: &Account, path: String) -> RemoteFolder {
    match account {
        Account::Nextcloud(account) => RemoteFolder {
            server: account.server.clone(),
            user: account.user_id.clone(),
            path,
        },
        Account::OneDrive(tokens) => RemoteFolder {
            server: ONEDRIVE.into(),
            user: tokens.account.clone(),
            path,
        },
    }
}

/// Is this the account the subject was linked with? A OneDrive account whose name could not be read counts.
pub fn belongs_to(account: &Account, remote: &RemoteFolder) -> bool {
    match account {
        Account::Nextcloud(account) => {
            remote.server.trim_end_matches('/') == account.server && remote.user == account.user_id
        }
        Account::OneDrive(tokens) => {
            remote.is_onedrive()
                && (remote.user.is_empty()
                    || tokens.account.is_empty()
                    || remote.user.eq_ignore_ascii_case(&tokens.account))
        }
    }
}

impl FolderCloud {
    pub fn new(account: Account) -> Self {
        Self {
            account: RefCell::new(account),
            #[cfg(test)]
            fake: None,
        }
    }

    /// Runs `dav` or `graph` (with a valid access token) for the account's provider.
    fn with<T, E: From<CloudError>>(
        &self,
        dav: impl FnOnce(&nch::Account) -> Result<T, E>,
        graph: impl FnOnce(&str) -> Result<T, E>,
    ) -> Result<T, E> {
        let token = match &mut *self.account.borrow_mut() {
            Account::Nextcloud(account) => return dav(account),
            Account::OneDrive(tokens) => od::content_token(tokens).map_err(CloudError)?,
        };
        graph(&token)
    }

    /// Entry at a path (`None` = does not exist).
    pub fn stat(&self, path: &str) -> Result<Option<RemoteItem>, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.stat(path);
        }
        self.with(
            |account| nch::dav_stat(account, path),
            |token| od::content_stat(path, token),
        )
    }

    /// Contents of a folder (`None` = does not exist).
    pub fn children(&self, path: &str) -> Result<Option<Vec<RemoteItem>>, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.children(path);
        }
        self.with(
            |account| {
                nch::dav_children(account, path)
                    .map(|list| list.map(|l| l.into_iter().map(|e| e.item).collect()))
            },
            |token| od::content_children(path, token),
        )
    }

    pub fn download(&self, path: &str, dest: &Path) -> Result<(), String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.download(path, dest);
        }
        self.with(
            |account| nch::dav_download(account, path, dest),
            |token| od::content_download(path, token, dest),
        )
    }

    /// Creates a folder including its parent folders.
    pub fn mkdir(&self, path: &str) -> Result<(), String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.mkdir(path);
        }
        self.with(
            |account| nch::dav_mkdir(account, path),
            |token| od::content_mkdir(path, token),
        )
    }

    /// Replaces the version `if_match`, or creates the file (`None`); otherwise [`UploadError::Changed`].
    pub fn upload(
        &self,
        path: &str,
        file: &Path,
        if_match: Option<&str>,
    ) -> Result<RemoteItem, UploadError> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.upload(path, file, if_match);
        }
        self.with(
            |account| nch::upload_local_file(account, path, file, if_match, if_match.is_none()),
            |token| od::content_upload(path, token, file, if_match),
        )
    }

    /// Into the trash of the cloud. `Ok(false)`: changed in the meantime and stayed.
    pub fn delete(&self, path: &str, if_match: Option<&str>) -> Result<bool, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.delete(path, if_match);
        }
        self.with(
            |account| nch::dav_delete(account, path, if_match),
            |token| od::content_delete(path, token, if_match),
        )
    }
}

/// Error before the actual command (sign-in expired).
struct CloudError(String);

impl From<CloudError> for String {
    fn from(error: CloudError) -> Self {
        error.0
    }
}

impl From<CloudError> for UploadError {
    fn from(error: CloudError) -> Self {
        UploadError::Other(error.0)
    }
}

/// A folder on this device that answers like the cloud, for the tests of the sync.
#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::path::PathBuf;

    pub struct Fake {
        pub root: PathBuf,
        /// Folders have a content tag (Nextcloud, private OneDrive) or none (OneDrive for Business).
        pub folder_tags: bool,
        /// Commands on paths with this ending fail.
        pub broken: RefCell<Option<&'static str>>,
        /// Folders listed so far.
        pub listed: RefCell<Vec<String>>,
    }

    impl FolderCloud {
        pub fn fake(root: PathBuf, folder_tags: bool) -> Self {
            Self {
                account: RefCell::new(Account::OneDrive(Default::default())),
                fake: Some(Fake {
                    root,
                    folder_tags,
                    broken: RefCell::new(None),
                    listed: RefCell::default(),
                }),
            }
        }

        pub fn as_fake(&self) -> &Fake {
            self.fake.as_ref().unwrap()
        }
    }

    fn hash(bytes: &[u8]) -> String {
        kritzl_core::pdf_inbox::fingerprint(bytes)
    }

    impl Fake {
        fn check(&self, path: &str) -> Result<(), String> {
            match *self.broken.borrow() {
                Some(end) if path.ends_with(end) => Err("Keine Verbindung".into()),
                _ => Ok(()),
            }
        }

        fn tag(path: &Path) -> String {
            if path.is_file() {
                return hash(&std::fs::read(path).unwrap());
            }
            let mut all: Vec<String> = std::fs::read_dir(path)
                .unwrap()
                .map(|e| e.unwrap().path())
                .map(|p| format!("{:?}{}", p.file_name(), Self::tag(&p)))
                .collect();
            all.sort();
            hash(all.concat().as_bytes())
        }

        pub fn stat(&self, path: &str) -> Result<Option<RemoteItem>, String> {
            let local = self.root.join(path);
            let Ok(meta) = std::fs::metadata(&local) else {
                return Ok(None);
            };
            Ok(Some(RemoteItem {
                id: path.to_owned(),
                name: local.file_name().unwrap().to_string_lossy().into_owned(),
                size: meta.len() as i64,
                modified: String::new(),
                is_folder: meta.is_dir(),
                hash: None,
                etag: (self.folder_tags || meta.is_file()).then(|| Self::tag(&local)),
            }))
        }

        pub fn children(&self, path: &str) -> Result<Option<Vec<RemoteItem>>, String> {
            self.check(path)?;
            self.listed.borrow_mut().push(path.to_owned());
            let Ok(entries) = std::fs::read_dir(self.root.join(path)) else {
                return Ok(None);
            };
            let mut items = Vec::new();
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                items.extend(self.stat(&format!("{path}/{name}"))?);
            }
            Ok(Some(items))
        }

        pub fn download(&self, path: &str, dest: &Path) -> Result<(), String> {
            self.check(path)?;
            std::fs::copy(self.root.join(path), dest)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }

        pub fn mkdir(&self, path: &str) -> Result<(), String> {
            std::fs::create_dir_all(self.root.join(path)).map_err(|e| e.to_string())
        }

        fn is(&self, path: &str, tag: &str) -> bool {
            let local = self.root.join(path);
            local.is_file() && Self::tag(&local) == tag
        }

        pub fn upload(
            &self,
            path: &str,
            file: &Path,
            if_match: Option<&str>,
        ) -> Result<RemoteItem, UploadError> {
            self.check(path).map_err(UploadError::Other)?;
            let local = self.root.join(path);
            if !if_match.map_or(!local.exists(), |tag| self.is(path, tag)) {
                return Err(UploadError::Changed);
            }
            std::fs::copy(file, &local).map_err(|e| UploadError::Other(e.to_string()))?;
            Ok(self.stat(path).ok().flatten().unwrap())
        }

        pub fn delete(&self, path: &str, if_match: Option<&str>) -> Result<bool, String> {
            if if_match.is_some_and(|tag| !self.is(path, tag)) {
                return Ok(false);
            }
            let local = self.root.join(path);
            if local.is_dir() {
                std::fs::remove_dir_all(local).map_err(|e| e.to_string())?;
            } else {
                std::fs::remove_file(local).map_err(|e| e.to_string())?;
            }
            Ok(true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subject_belongs_to_the_account_it_was_linked_with() {
        let account = |name: &str| {
            Account::OneDrive(od::Tokens {
                account: name.into(),
                ..Default::default()
            })
        };
        let anna = account("anna@example.org");
        let remote = remote_folder(&anna, "Studium/Mathe".into());
        assert!(remote.is_onedrive() && remote.path == "Studium/Mathe");
        assert!(belongs_to(&anna, &remote));
        assert!(belongs_to(&account("Anna@Example.org"), &remote));
        assert!(!belongs_to(&account("ben@example.org"), &remote));
        // Microsoft did not tell the name after the sign-in.
        assert!(belongs_to(&account(""), &remote));
        let nextcloud = RemoteFolder {
            server: "https://cloud.example.org".into(),
            ..remote
        };
        assert!(!belongs_to(&anna, &nextcloud));
    }
}
