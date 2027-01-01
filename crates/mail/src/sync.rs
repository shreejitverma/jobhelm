//! Reads what is new in every folder of an account.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use jiff::civil::Date;
use jiff::{Span, Timestamp, tz::TimeZone};
use jobhelm_core::Reply;
use rustls::pki_types::ServerName;
use rustls_platform_verifier::BuilderVerifierExt;
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio_rustls::{TlsConnector, client::TlsStream};

use crate::filter::{Companies, is_job};
use crate::folders::{Folder, select};
use crate::imap::{Connection, RawHead, Session};
use crate::message::{Head, body};
use crate::{MailError, classify, text};

/// Messages whose headers are asked for at once.
const BATCH: usize = 200;
const SNIPPET_CHARS: usize = 500;
const MAX_DAYS: u32 = 3650;
const CONNECT_TIME: Duration = Duration::from_secs(20);

/// A mailbox to read. The password is never part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// The email address, which is also the name to sign in with.
    pub address: String,
    /// The IMAP server; see [`guess_host`].
    pub host: String,
    /// The server's TLS port, normally 993.
    pub port: u16,
}

/// How far a folder has been read. Save it only after its replies are stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    /// The server's version of the folder's numbering. When it changes, the
    /// numbers mean nothing and the folder is read again.
    pub uid_validity: u32,
    /// The last message that was read.
    pub last_uid: u32,
    /// The earliest day that was read.
    pub since: Date,
    /// The employers whose mail was looked for by name. Mail from one that is
    /// not here may have been passed over, so it is looked for again.
    #[serde(default)]
    pub companies: Vec<String>,
}

/// What one folder held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRead {
    /// The folder's name, and the key of its checkpoint.
    pub folder: String,
    /// New job mail, oldest first.
    pub replies: Vec<Reply>,
    /// New messages looked at, job mail or not.
    pub read: usize,
    /// Where to continue next time. `None` unless the folder was read completely.
    pub checkpoint: Option<Checkpoint>,
    /// Why the folder could not be read. The others are read all the same.
    pub error: Option<String>,
}

/// Choices for one [`sync`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncOptions {
    /// Employers the user applied to, whose mail counts as job mail by name.
    pub companies: Vec<String>,
    /// How many days back the first read of a folder goes. A larger number
    /// later also reads the days missed before.
    pub days: u32,
    /// Read the spam folder too.
    pub include_spam: bool,
}

impl Default for SyncOptions {
    /// Thirty days back, without spam.
    fn default() -> Self {
        Self {
            companies: Vec::new(),
            days: 30,
            include_spam: false,
        }
    }
}

/// The IMAP server of a well-known mail provider.
///
/// Microsoft's addresses are missing on purpose: Outlook no longer accepts
/// passwords over IMAP, only its own sign-in page.
#[must_use]
pub fn guess_host(address: &str) -> Option<&'static str> {
    let (_, domain) = address.trim().rsplit_once('@')?;
    Some(match domain.to_lowercase().as_str() {
        "gmail.com" | "googlemail.com" => "imap.gmail.com",
        "icloud.com" | "me.com" | "mac.com" => "imap.mail.me.com",
        "yahoo.com" | "ymail.com" | "rocketmail.com" => "imap.mail.yahoo.com",
        "aol.com" => "imap.aol.com",
        "fastmail.com" | "fastmail.fm" => "imap.fastmail.com",
        "zoho.com" | "zohomail.com" => "imap.zoho.com",
        "gmx.com" => "imap.gmx.com",
        "gmx.de" | "gmx.net" | "gmx.at" | "gmx.ch" => "imap.gmx.net",
        "web.de" => "imap.web.de",
        _ => return None,
    })
}

/// Reads new job mail from every folder that can hold received mail.
///
/// `checkpoints` are the ones earlier reads returned, by folder name. An error
/// means nothing could be read at all; a folder that fails is reported in its
/// own [`FolderRead`] and the others are still read.
///
/// Mail that came before a company was added may have been passed over then.
/// So for a company its checkpoint does not know, a folder is searched again
/// from the first day that was read, for that company's name only.
#[expect(clippy::implicit_hasher, reason = "callers keep a plain HashMap")]
pub async fn sync(
    account: &Account,
    password: &str,
    checkpoints: &HashMap<String, Checkpoint>,
    options: &SyncOptions,
) -> Result<Vec<FolderRead>, MailError> {
    let dial = Tls::trusting_system(account)?;
    sync_over(
        &dial,
        account,
        password,
        checkpoints,
        options,
        Timestamp::now(),
    )
    .await
}

/// Signs in and lists the folders that [`sync`] would read.
pub async fn test_login(account: &Account, password: &str) -> Result<Vec<String>, MailError> {
    test_login_over(&Tls::trusting_system(account)?, account, password).await
}

/// Opens connections to one mail server.
pub(crate) trait Dial: Sync {
    type Stream: Connection;
    fn dial(&self) -> impl Future<Output = Result<Self::Stream, MailError>> + Send;
}

/// TLS connections to an account's server.
pub(crate) struct Tls<'a> {
    account: &'a Account,
    config: Arc<rustls::ClientConfig>,
}

impl<'a> Tls<'a> {
    /// Accepts the certificates the operating system accepts.
    fn trusting_system(account: &'a Account) -> Result<Self, MailError> {
        let failed = |error: rustls::Error| connect_error(account, &error);
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .and_then(BuilderVerifierExt::with_platform_verifier)
            .map_err(failed)?
            .with_no_client_auth();
        Ok(Self {
            account,
            config: Arc::new(config),
        })
    }

    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn with_config(account: &'a Account, config: rustls::ClientConfig) -> Self {
        Self {
            account,
            config: Arc::new(config),
        }
    }
}

impl Dial for Tls<'_> {
    type Stream = TlsStream<TcpStream>;

    async fn dial(&self) -> Result<Self::Stream, MailError> {
        let Account { host, port, .. } = self.account;
        let failed = |error: &dyn std::fmt::Display| connect_error(self.account, error);
        let name = ServerName::try_from(host.clone()).map_err(|error| failed(&error))?;
        let connect = async {
            let stream = TcpStream::connect((host.as_str(), *port)).await?;
            TlsConnector::from(Arc::clone(&self.config))
                .connect(name, stream)
                .await
        };
        tokio::time::timeout(CONNECT_TIME, connect)
            .await
            .map_err(|_| failed(&"it took too long to answer"))?
            .map_err(|error| failed(&error))
    }
}

pub(crate) fn connect_error(account: &Account, reason: &dyn std::fmt::Display) -> MailError {
    MailError::Connect {
        host: text::one_line(&account.host),
        reason: text::one_line(&reason.to_string()),
    }
}

async fn open<D: Dial>(
    dial: &D,
    account: &Account,
    password: &str,
) -> Result<Session<D::Stream>, MailError> {
    Session::sign_in(
        dial.dial().await?,
        &account.host,
        &account.address,
        password,
    )
    .await
}

pub(crate) async fn test_login_over<D: Dial>(
    dial: &D,
    account: &Account,
    password: &str,
) -> Result<Vec<String>, MailError> {
    let mut session = open(dial, account, password).await?;
    let folders = select(session.folders().await?, false);
    session.sign_out().await;
    if folders.is_empty() {
        return Err(MailError::NoFolders);
    }
    Ok(folders.into_iter().map(|folder| folder.name).collect())
}

pub(crate) async fn sync_over<D: Dial>(
    dial: &D,
    account: &Account,
    password: &str,
    checkpoints: &HashMap<String, Checkpoint>,
    options: &SyncOptions,
    now: Timestamp,
) -> Result<Vec<FolderRead>, MailError> {
    let mut session = open(dial, account, password).await?;
    let folders = select(session.folders().await?, options.include_spam);
    if folders.is_empty() {
        return Err(MailError::NoFolders);
    }
    let reader = Reader {
        account,
        names: &options.companies,
        companies: Companies::new(&options.companies),
        since: first_day(now, options.days),
        now,
    };
    // After a lost connection, one new one is tried for each folder left. If
    // that fails too, its error stands for all of them.
    let mut connection = Ok(session);
    let mut reads = Vec::with_capacity(folders.len());
    for folder in folders {
        if matches!(connection, Err((_, true))) {
            connection = open(dial, account, password)
                .await
                .map_err(|error| (error, false));
        }
        let result = match &mut connection {
            Ok(session) => {
                reader
                    .read(session, &folder, checkpoints.get(&folder.name))
                    .await
            }
            Err((error, _)) => Err(error.clone()),
        };
        reads.push(match result {
            Ok(read) => read,
            Err(error) => {
                let failed = FolderRead {
                    folder: folder.name,
                    replies: Vec::new(),
                    read: 0,
                    checkpoint: None,
                    error: Some(error.to_string()),
                };
                if connection.is_ok() && !error.leaves_connection() {
                    connection = Err((error, true));
                }
                failed
            }
        });
    }
    if let Ok(session) = connection {
        session.sign_out().await;
    }
    Ok(reads)
}

fn first_day(now: Timestamp, days: u32) -> Date {
    let today = now.to_zoned_datetime(TimeZone::UTC).date();
    today.saturating_sub(Span::new().days(i64::from(days.min(MAX_DAYS))))
}

/// The names in `now` that are not in `before`, whatever their letter case.
fn added(now: &[String], before: &[String]) -> Vec<String> {
    let fold = |name: &String| name.trim().to_lowercase();
    let before: HashSet<String> = before.iter().map(fold).collect();
    now.iter()
        .filter(|name| !before.contains(&fold(name)))
        .cloned()
        .collect()
}

fn is_job_head(head: &Head, companies: &Companies) -> bool {
    is_job(
        &head.from_address,
        &head.from_name,
        &head.subject,
        companies,
    )
}

/// What is the same for every folder of one sync.
struct Reader<'a> {
    account: &'a Account,
    names: &'a [String],
    companies: Companies,
    since: Date,
    now: Timestamp,
}

impl Reader<'_> {
    async fn read<S: Connection>(
        &self,
        session: &mut Session<S>,
        folder: &Folder,
        checkpoint: Option<&Checkpoint>,
    ) -> Result<FolderRead, MailError> {
        let opened = session.examine(folder).await?;
        let known = checkpoint.filter(|known| opened.uid_validity == Some(known.uid_validity));
        let uids = self.new_messages(session, known).await?;

        let mut replies = self
            .job_mail(session, &uids, |head| is_job_head(head, &self.companies))
            .await?;
        if let Some(known) = known {
            let added = Companies::new(&added(self.names, &known.companies));
            if !added.is_empty() {
                let mut passed = session.arrived(known.since, None).await?;
                passed.retain(|uid| *uid <= known.last_uid && !uids.contains(uid));
                let about_them =
                    |head: &Head| added.named_in_head(head) && is_job_head(head, &added);
                replies.extend(self.job_mail(session, &passed, about_them).await?);
            }
        }
        replies.sort_by_key(|reply| reply.received_at);

        // UIDNEXT covers messages that are older than the first day read.
        let newest = uids
            .last()
            .copied()
            .max(opened.uid_next.map(|next| next.saturating_sub(1)));
        Ok(FolderRead {
            folder: folder.name.clone(),
            replies,
            read: uids.len(),
            checkpoint: opened.uid_validity.map(|uid_validity| Checkpoint {
                uid_validity,
                last_uid: newest
                    .unwrap_or(0)
                    .max(known.map_or(0, |known| known.last_uid)),
                since: known.map_or(self.since, |known| known.since.min(self.since)),
                companies: self.names.to_vec(),
            }),
            error: None,
        })
    }

    /// The messages among `uids` whose headers `wanted` accepts. Only their
    /// bodies are downloaded.
    async fn job_mail<S: Connection>(
        &self,
        session: &mut Session<S>,
        uids: &BTreeSet<u32>,
        wanted: impl Fn(&Head) -> bool + Send + Sync,
    ) -> Result<Vec<Reply>, MailError> {
        let uids: Vec<u32> = uids.iter().copied().collect();
        let mut replies = Vec::new();
        for batch in uids.chunks(BATCH) {
            for raw in session.heads(batch).await? {
                let head = Head::parse(&raw.header);
                let own = head
                    .from_address
                    .eq_ignore_ascii_case(self.account.address.trim());
                if !own && wanted(&head) {
                    replies.push(self.reply(session, &raw, head).await?);
                }
            }
        }
        Ok(replies)
    }

    async fn new_messages<S: Connection>(
        &self,
        session: &mut Session<S>,
        known: Option<&Checkpoint>,
    ) -> Result<BTreeSet<u32>, MailError> {
        let Some(known) = known else {
            return session.arrived(self.since, None).await;
        };
        let mut uids = session.after(known.last_uid).await?;
        if self.since < known.since {
            uids.extend(session.arrived(self.since, Some(known.since)).await?);
        }
        Ok(uids)
    }

    async fn reply<S: Connection>(
        &self,
        session: &mut Session<S>,
        raw: &RawHead,
        head: Head,
    ) -> Result<Reply, MailError> {
        let content = session
            .message(raw.uid, raw.size)
            .await?
            .map_or_default(|message| body(&message));
        Ok(Reply {
            account: self.account.address.clone(),
            signal: classify(&head.subject, &content),
            snippet: text::start(&content, SNIPPET_CHARS).trim_end().to_owned(),
            received_at: raw.received.or(head.date).unwrap_or(self.now),
            message_id: head.message_id,
            from_name: head.from_name,
            from_address: head.from_address,
            subject: head.subject,
        })
    }
}

#[cfg(test)]
mod tests;
