//! What can go wrong while reading mail, in words a person can act on.

/// Why mail could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MailError {
    /// The server could not be reached, or its certificate was not accepted.
    #[error("could not connect to {host}: {reason}")]
    Connect {
        /// The mail server.
        host: String,
        /// What happened.
        reason: String,
    },
    /// The server did not accept the address and password.
    #[error(
        "{host} refused to sign in; use an app password from your mail provider, not your normal one"
    )]
    SignIn {
        /// The mail server.
        host: String,
    },
    /// The server refused one request.
    #[error("the mail server answered: {0}")]
    Refused(String),
    /// The connection ended before the answer was complete.
    #[error("the connection to the mail server was lost")]
    Lost,
    /// The server stopped answering.
    #[error("the mail server took too long to answer")]
    TimedOut,
    /// The server sent something that is not valid IMAP.
    #[error("the mail server sent an answer JobHelm could not read")]
    Unreadable,
    /// The account has no folder to read.
    #[error("the account has no readable folders")]
    NoFolders,
}

impl MailError {
    /// True when the same connection can still be used.
    pub(crate) fn leaves_connection(&self) -> bool {
        matches!(self, Self::Refused(_) | Self::NoFolders)
    }
}

/// Describes an I/O failure without its message: the IMAP library puts the raw
/// bytes it could not parse, which can be someone's mail, into that message.
impl From<std::io::Error> for MailError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::Other => Self::Unreadable,
            std::io::ErrorKind::TimedOut => Self::TimedOut,
            _ => Self::Lost,
        }
    }
}
