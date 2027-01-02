//! What can go wrong while reading a board, in words a person can act on.

use std::time::Duration;

/// Why a board could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SourceError {
    /// The board name holds characters the service never uses.
    #[error("\"{slug}\" is not a valid board name")]
    InvalidSlug {
        /// The name as given.
        slug: String,
    },
    /// The service has no such board: it has closed or moved, or never was.
    #[error("the job board \"{board}\" is not there; it has closed or moved, or the link is wrong")]
    NotFound {
        /// The board's key.
        board: String,
    },
    /// The employer took one job down since its board was last read. The board
    /// itself may be fine.
    #[error("this job is no longer listed; the employer has closed it or taken it down")]
    JobClosed,
    /// The service wants credentials, or has blocked the request.
    #[error("{host} refused to share this board; it may no longer be public")]
    Refused {
        /// The service's host name.
        host: String,
    },
    /// The service asked for fewer requests and kept asking.
    #[error("{host} is limiting requests; try again later")]
    RateLimited {
        /// The service's host name.
        host: String,
        /// How long it asked to wait; see [`SourceError::retry_after`].
        retry_after: Option<Duration>,
    },
    /// The service answered with another error status.
    #[error("{host} answered with error {status}")]
    Status {
        /// The service's host name.
        host: String,
        /// The HTTP status code.
        status: u16,
        /// How long it asked to wait; see [`SourceError::retry_after`].
        retry_after: Option<Duration>,
    },
    /// The service could not be reached, or stopped answering.
    #[error("could not reach {host}: {reason}")]
    Network {
        /// The service's host name.
        host: String,
        /// What happened.
        reason: String,
    },
    /// A redirect left `https` or pointed inside a private network.
    #[error("{host} redirected to an address JobHelm does not open")]
    UnsafeRedirect {
        /// The host that was asked.
        host: String,
    },
    /// The answer was larger than any real board.
    #[error("the answer from {host} was too large")]
    TooLarge {
        /// The service's host name.
        host: String,
    },
    /// The answer was not in the documented format.
    #[error("{host} sent an answer JobHelm could not read")]
    Format {
        /// The service's host name.
        host: String,
    },
    /// Some postings were not in the documented format. The others were read.
    #[error("{count} of the jobs from {host} could not be read")]
    SomeUnreadable {
        /// The service's host name.
        host: String,
        /// How many.
        count: usize,
    },
    /// The list ended before all the jobs it announced, which can happen when
    /// it changes while it is read.
    #[error("{host} gave only part of its list; the next refresh may complete it")]
    Shortened {
        /// The service's host name.
        host: String,
    },
    /// The service lists no jobs under this name, and does not say whether it
    /// knows the name at all.
    #[error(
        "{host} lists no jobs under this name; there may be no openings now, or the link may be wrong"
    )]
    NoJobsListed {
        /// The service's host name.
        host: String,
    },
    /// The HTTPS client could not start.
    #[error("could not start the web client: {reason}")]
    Setup {
        /// What happened.
        reason: String,
    },
}

impl SourceError {
    /// How long the service asked us to wait before the next request, counted
    /// from when the error arrived. At most 24 hours, and `None` when it did not
    /// ask. This also works for [`BoardRead::problem`](crate::BoardRead::problem).
    #[must_use]
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::RateLimited { retry_after, .. } | Self::Status { retry_after, .. } => {
                *retry_after
            }
            _ => None,
        }
    }
}
