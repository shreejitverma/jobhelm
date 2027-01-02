//! Passwords and keys, kept in the operating system's password store.

use std::{
    fmt,
    path::{Path, PathBuf},
};

use keyring::{Entry, Error};
use serde::Deserialize;

/// A password or key. It cannot be printed or turned into JSON.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// Wraps a password or key.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The text itself. Pass it on; never log, store, or return it.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// True when there is nothing in it.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.0.trim().is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(hidden)")
    }
}

/// The password store could not be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("JobHelm could not use this computer's password store ({0}).")]
pub struct SecretsError(pub String);

/// Where passwords and keys are kept, by name. Calls may block.
pub trait Secrets: Send + Sync {
    /// Reads one. `None` when there is none with that name.
    fn get(&self, name: &str) -> Result<Option<Secret>, SecretsError>;
    /// Saves one, replacing what was there.
    fn set(&self, name: &str, secret: &Secret) -> Result<(), SecretsError>;
    /// Removes one. Removing one that is not there is fine.
    fn delete(&self, name: &str) -> Result<(), SecretsError>;
}

/// Removes entries that are of no use any more. Says so when one stays behind.
pub(crate) fn forget(
    secrets: &dyn Secrets,
    names: impl IntoIterator<Item = String>,
) -> Option<String> {
    let failed = names
        .into_iter()
        .filter_map(|name| secrets.delete(&name).err())
        .last()?;
    Some(format!(
        "JobHelm could not remove an old password or key from your computer's password store \
         ({failed}). Nothing uses it any more. To remove it yourself, open the password store and \
         look for JobHelm."
    ))
}

/// The name JobHelm's entries have in the password store.
const SERVICE: &str = "JobHelm";

/// Keychain on macOS, Credential Manager on Windows, Secret Service on Linux.
///
/// Every data folder has entries of its own, named after where it is. So a
/// JobHelm started with another folder cannot read, change, or remove the
/// passwords of the usual one. A folder that is moved needs them again.
#[derive(Debug, Clone)]
pub struct Keychain {
    folder: PathBuf,
}

impl Keychain {
    /// The entries of a data folder, which must exist.
    pub fn new(folder: &Path) -> std::io::Result<Self> {
        // The same folder must give the same names however it is written.
        Ok(Self {
            folder: folder.canonicalize()?,
        })
    }

    fn name(&self, secret: &str) -> String {
        format!("{secret} in {}", self.folder.display())
    }

    fn entry(&self, secret: &str) -> Result<Entry, SecretsError> {
        Entry::new(SERVICE, &self.name(secret)).map_err(|error| failure(&error))
    }
}

impl Secrets for Keychain {
    fn get(&self, name: &str) -> Result<Option<Secret>, SecretsError> {
        match self.entry(name)?.get_password() {
            Ok(text) => Ok(Some(Secret(text))),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(failure(&error)),
        }
    }

    fn set(&self, name: &str, secret: &Secret) -> Result<(), SecretsError> {
        self.entry(name)?
            .set_password(&secret.0)
            .map_err(|error| failure(&error))
    }

    fn delete(&self, name: &str) -> Result<(), SecretsError> {
        match self.entry(name)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(failure(&error)),
        }
    }
}

/// Describes an error without the secret some of them carry.
fn failure(error: &Error) -> SecretsError {
    SecretsError(match error {
        Error::NoStorageAccess(_) => "it is locked or JobHelm is not allowed to use it".into(),
        Error::NoDefaultStore => "it is not available here".into(),
        Error::PlatformFailure(cause) => cause.to_string(),
        Error::TooLong(..) => "the text is too long for it".into(),
        _ => "it gave an unexpected answer".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_never_prints() {
        let secret = Secret::new("hunter2");
        assert_eq!(format!("{secret:?}"), "Secret(hidden)");
    }

    #[test]
    fn every_data_folder_has_entries_of_its_own() {
        let home = tempfile::tempdir().unwrap();
        let (usual, test) = (home.path().join("usual"), home.path().join("test"));
        for folder in [&usual, &test] {
            std::fs::create_dir(folder).unwrap();
        }
        let name = |folder: &Path| Keychain::new(folder).unwrap().name("ai");
        assert_ne!(name(&usual), name(&test));
        assert_eq!(name(&usual), name(&test.join("..").join("usual")));
        assert!(Keychain::new(&home.path().join("missing")).is_err());
    }

    #[test]
    fn an_unreadable_entry_is_not_quoted_in_the_error() {
        let error = failure(&Error::BadEncoding(b"hunter2".to_vec()));
        assert!(!format!("{error} {error:?}").contains("hunter2"));
        assert!(!format!("{error:?}").contains("104"));
    }
}
