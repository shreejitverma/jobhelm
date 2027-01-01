//! A strict, read-only IMAP session.
//!
//! The library's own `list`, `uid_search`, and `uid_fetch` end quietly when the
//! server refuses a command or hangs up, which would look like "no more mail"
//! and lose messages for good. [`Session::run`] accepts an answer only when the
//! server says it is complete.

use std::collections::BTreeSet;
use std::fmt::{Debug, Write as _};
use std::future::Future;
use std::time::Duration;

use async_imap::imap_proto::{
    AttributeValue, Capability, MailboxDatum, MessageSection, Response, ResponseCode, SectionPath,
    Status,
};
use async_imap::{Client, error::Error};
use jiff::Timestamp;
use jiff::civil::Date;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::folders::Folder;
use crate::{MailError, text};

/// The longest silence accepted while waiting for the server.
const PATIENCE: Duration = Duration::from_secs(60);
/// The most of one message that is downloaded.
const BODY_BYTES: u32 = 256 * 1024;

/// A connection that can carry IMAP.
pub(crate) trait Connection: AsyncRead + AsyncWrite + Unpin + Debug + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Debug + Send> Connection for T {}

/// Gmail's own search, which leaves out what the user sent, from any address.
const NOT_SENT: &str = "X-GM-RAW \"-in:sent\" ";

/// A signed-in connection.
pub(crate) struct Session<S: Connection> {
    inner: async_imap::Session<S>,
    /// What every search in the open folder starts with.
    only: &'static str,
}

/// What the server says about an open folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Opened {
    pub(crate) uid_validity: Option<u32>,
    pub(crate) uid_next: Option<u32>,
}

/// The header fields of one message, as sent.
pub(crate) struct RawHead {
    pub(crate) uid: u32,
    pub(crate) received: Option<Timestamp>,
    /// Bytes in the whole message.
    pub(crate) size: Option<u32>,
    pub(crate) header: Vec<u8>,
}

async fn patiently<T>(future: impl Future<Output = T> + Send) -> Result<T, MailError> {
    tokio::time::timeout(PATIENCE, future)
        .await
        .map_err(|_| MailError::TimedOut)
}

fn plain_error(error: Error) -> MailError {
    match error {
        Error::Io(error) => error.into(),
        Error::ConnectionLost => MailError::Lost,
        // The other messages may quote what the server sent.
        _ => MailError::Unreadable,
    }
}

impl<S: Connection> Session<S> {
    pub(crate) async fn sign_in(
        stream: S,
        host: &str,
        address: &str,
        password: &str,
    ) -> Result<Self, MailError> {
        let mut client = Client::new(stream);
        let greeting = patiently(client.read_response())
            .await??
            .ok_or(MailError::Lost)?;
        if !matches!(
            greeting.parsed(),
            Response::Data {
                status: Status::Ok,
                ..
            }
        ) {
            return Err(MailError::Refused(
                "the server is not accepting connections now".to_owned(),
            ));
        }
        match patiently(client.login(address, password)).await? {
            Ok(inner) => Ok(Self { inner, only: "" }),
            Err((Error::No(_) | Error::Bad(_) | Error::Validate(_), _)) => Err(MailError::SignIn {
                host: host.to_owned(),
            }),
            Err((error, _)) => Err(plain_error(error)),
        }
    }

    /// Sends a command and hands each answer to `each`. Succeeds only when the
    /// server reports that the command completed.
    async fn run(
        &mut self,
        command: &str,
        mut each: impl FnMut(&Response<'_>) + Send,
    ) -> Result<(), MailError> {
        let id = patiently(self.inner.run_command(command))
            .await?
            .map_err(plain_error)?;
        loop {
            let answer = patiently(self.inner.read_response())
                .await??
                .ok_or(MailError::Lost)?;
            match answer.parsed() {
                Response::Done {
                    tag,
                    status,
                    outcome,
                } if *tag == id => {
                    return match status {
                        Status::Ok => Ok(()),
                        _ => Err(MailError::Refused(reason(outcome.information.as_deref()))),
                    };
                }
                Response::Data {
                    status: Status::Bye,
                    ..
                } => return Err(MailError::Lost),
                other => each(other),
            }
        }
    }

    pub(crate) async fn folders(&mut self) -> Result<Vec<Folder>, MailError> {
        let mut folders = Vec::new();
        self.run("LIST \"\" \"*\"", |answer| {
            if let Response::MailboxData(MailboxDatum::List(list)) = answer {
                folders.extend(Folder::new(
                    &list.name,
                    list.delimiter.as_deref(),
                    &list.name_attributes,
                ));
            }
        })
        .await?;
        Ok(folders)
    }

    /// Opens a folder read-only. Searches in it leave out sent mail where the
    /// server can tell.
    pub(crate) async fn examine(&mut self, folder: &Folder) -> Result<Opened, MailError> {
        let mut opened = Opened::default();
        self.run(&format!("EXAMINE {}", quoted(&folder.raw)?), |answer| {
            if let Response::Data {
                status: Status::Ok,
                outcome,
            } = answer
            {
                match outcome.code {
                    Some(ResponseCode::UidValidity(value)) => opened.uid_validity = Some(value),
                    Some(ResponseCode::UidNext(value)) => opened.uid_next = Some(value),
                    _ => {}
                }
            }
        })
        .await?;
        self.only = if folder.holds_sent_mail() && self.has_gmail_search().await? {
            NOT_SENT
        } else {
            ""
        };
        Ok(opened)
    }

    async fn has_gmail_search(&mut self) -> Result<bool, MailError> {
        let mut found = false;
        self.run("CAPABILITY", |answer| {
            if let Response::Capabilities(all) = answer {
                found |= all.iter().any(|capability| {
                    matches!(capability, Capability::Atom(name) if name.eq_ignore_ascii_case("X-GM-EXT-1"))
                });
            }
        })
        .await?;
        Ok(found)
    }

    /// Messages that arrived on or after `since`, and before `before` if given.
    pub(crate) async fn arrived(
        &mut self,
        since: Date,
        before: Option<Date>,
    ) -> Result<BTreeSet<u32>, MailError> {
        let day = |date: Date| date.strftime("%d-%b-%Y").to_string();
        let before = before.map_or_default(|date| format!(" BEFORE {}", day(date)));
        self.search(&format!("SINCE {}{before}", day(since))).await
    }

    /// Messages numbered above `last`.
    pub(crate) async fn after(&mut self, last: u32) -> Result<BTreeSet<u32>, MailError> {
        let Some(first) = last.checked_add(1) else {
            return Ok(BTreeSet::new());
        };
        let mut found = self.search(&format!("UID {first}:*")).await?;
        // "N:*" also names the newest message when it is numbered below N.
        found.retain(|uid| *uid > last);
        Ok(found)
    }

    async fn search(&mut self, criteria: &str) -> Result<BTreeSet<u32>, MailError> {
        let mut found = BTreeSet::new();
        let command = format!("UID SEARCH {}{criteria}", self.only);
        self.run(&command, |answer| {
            if let Response::MailboxData(MailboxDatum::Search(uids)) = answer {
                found.extend(uids);
            }
        })
        .await?;
        Ok(found)
    }

    /// Sender, subject, date, and id of each message, and nothing more of it.
    pub(crate) async fn heads(&mut self, uids: &[u32]) -> Result<Vec<RawHead>, MailError> {
        let mut heads = Vec::new();
        let command = format!(
            "UID FETCH {} (UID INTERNALDATE RFC822.SIZE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE MESSAGE-ID)])",
            uid_set(uids)
        );
        self.run(&command, |answer| {
            let Response::Fetch(_, attributes) = answer else {
                return;
            };
            let (mut uid, mut received, mut size, mut header) = (None, None, None, None);
            for attribute in attributes {
                match attribute {
                    AttributeValue::Uid(value) => uid = Some(*value),
                    AttributeValue::Rfc822Size(value) => size = Some(*value),
                    AttributeValue::InternalDate(value) => received = internal_date(value),
                    AttributeValue::BodySection {
                        section: Some(SectionPath::Full(MessageSection::Header)),
                        data: Some(data),
                        ..
                    } => header = Some(data.to_vec()),
                    _ => {}
                }
            }
            // A server may also report a flag change here, which has no header.
            if let (Some(uid), Some(header)) = (uid, header) {
                heads.push(RawHead {
                    uid,
                    received,
                    size,
                    header,
                });
            }
        })
        .await?;
        Ok(heads)
    }

    /// One message, or `None` when it is gone. Only the start of a large one is
    /// downloaded; a small one is asked for whole, which every server supports.
    pub(crate) async fn message(
        &mut self,
        uid: u32,
        size: Option<u32>,
    ) -> Result<Option<Vec<u8>>, MailError> {
        let part = match size {
            Some(size) if size <= BODY_BYTES => String::new(),
            _ => format!("<0.{BODY_BYTES}>"),
        };
        let mut message = None;
        self.run(
            &format!("UID FETCH {uid} (UID BODY.PEEK[]{part})"),
            |answer| {
                if let Response::Fetch(_, attributes) = answer
                    && attributes
                        .iter()
                        .any(|a| matches!(a, AttributeValue::Uid(value) if *value == uid))
                {
                    message = attributes.iter().find_map(|attribute| match attribute {
                        AttributeValue::BodySection {
                            section: None,
                            data: Some(data),
                            ..
                        } => Some(data.to_vec()),
                        _ => None,
                    });
                }
            },
        )
        .await?;
        Ok(message)
    }

    /// Says goodbye. Everything is already read, so a failure changes nothing.
    pub(crate) async fn sign_out(mut self) {
        let _ = tokio::time::timeout(Duration::from_secs(5), self.inner.logout()).await;
    }
}

fn reason(information: Option<&str>) -> String {
    let reason = text::one_line(information.unwrap_or_default());
    // A code the parser does not know stays in front of the text, as in "[LIMIT] Too much".
    let reason = match reason
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
    {
        Some((_, text)) if !text.trim().is_empty() => text.trim(),
        _ => &reason,
    };
    if reason.is_empty() {
        "the request was refused".to_owned()
    } else {
        text::start(reason, 200).to_owned()
    }
}

fn quoted(name: &str) -> Result<String, MailError> {
    if name.contains(['\r', '\n', '\0']) {
        return Err(MailError::Refused(
            "the folder's name cannot be used".to_owned(),
        ));
    }
    Ok(format!(
        "\"{}\"",
        name.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// Sorted numbers as a compact IMAP set, such as `3:5,9`.
fn uid_set(uids: &[u32]) -> String {
    let mut set = String::new();
    for run in uids.chunk_by(|a, b| a.checked_add(1) == Some(*b)) {
        if let [first, .., last] = run {
            let _ = write!(set, ",{first}:{last}");
        } else if let [only] = run {
            let _ = write!(set, ",{only}");
        }
    }
    set.split_off(usize::from(!set.is_empty()))
}

fn internal_date(text: &str) -> Option<Timestamp> {
    Timestamp::strptime("%d-%b-%Y %H:%M:%S %z", text.trim()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_well_formed() {
        assert_eq!(uid_set(&[1, 2, 3, 7, 9, 10]), "1:3,7,9:10");
        assert_eq!(uid_set(&[u32::MAX]), "4294967295");
        assert_eq!(uid_set(&[]), "");
        assert_eq!(quoted(r#"a"b\c"#), Ok(r#""a\"b\\c""#.to_owned()));
        assert!(quoted("a\r\nA1 DELETE INBOX").is_err());
    }

    #[test]
    fn arrival_times_are_read() {
        let want = Some("2027-01-09T09:00:00Z".parse().unwrap());
        assert_eq!(internal_date(" 9-Jan-2027 10:00:00 +0100"), want);
        assert_eq!(internal_date("09-Jan-2027 10:00:00 +0100"), want);
        assert_eq!(internal_date("yesterday"), None);
    }

    #[test]
    fn passwords_cannot_reach_the_log() {
        assert!(log::STATIC_MAX_LEVEL < log::LevelFilter::Trace);
    }
}
