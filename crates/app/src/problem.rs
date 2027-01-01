//! What went wrong, in words the user can act on.

use jobhelm_core::StoreError;

use crate::{secrets::SecretsError, services::ServiceError};

/// Who or what has to change for it to work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The request itself.
    Invalid,
    /// It asks for something that is not there.
    NotFound,
    /// It does not fit with what is stored or running.
    Conflict,
    /// The request is not from the JobHelm page.
    Forbidden,
    /// A link is not enough: the text of the job is needed too.
    NeedsText,
    /// The path exists, but not for this method.
    WrongMethod,
    /// The request is too big.
    TooLarge,
    /// A job board, mail server, or AI provider.
    Outside,
    /// JobHelm or this computer.
    Internal,
}

/// A failure with one plain sentence for the user.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct Problem {
    /// Where the fault lies.
    pub kind: Kind,
    /// What to show.
    pub message: String,
}

impl Problem {
    /// A problem of this kind.
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// The user asked for something that cannot work.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(Kind::Invalid, message)
    }
}

impl From<StoreError> for Problem {
    fn from(error: StoreError) -> Self {
        let kind = match error {
            StoreError::NotFound(_) => Kind::NotFound,
            StoreError::Invalid(_) => Kind::Invalid,
            StoreError::Conflict(_) => Kind::Conflict,
            _ => Kind::Internal,
        };
        Self::new(kind, error.to_string())
    }
}

impl From<SecretsError> for Problem {
    fn from(error: SecretsError) -> Self {
        Self::new(Kind::Internal, error.to_string())
    }
}

impl From<ServiceError> for Problem {
    fn from(error: ServiceError) -> Self {
        Self::new(Kind::Outside, error.0)
    }
}
