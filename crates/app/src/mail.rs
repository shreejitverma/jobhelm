//! The user's mailboxes, and looking for employers' replies in them.

use std::collections::{BTreeSet, HashMap};

use jiff::{Timestamp, ToSpan, civil::Date, tz::TimeZone};
use jobhelm_core::{Store, StoreError};
use jobhelm_mail::{Account, Checkpoint, FolderRead, MailError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::{
    App, Kind, Problem,
    live::sentence,
    secrets::{Secret, forget},
    state::lock,
};

/// An account, under its address.
pub(crate) const ACCOUNT: &str = "mail_account:";
/// How the last check of an account went, under its address.
pub(crate) const LOG: &str = "mail_sync:";
/// Where to continue in each folder, under the account's address.
pub(crate) const CHECKPOINTS: &str = "mail_checkpoints:";

/// The day after which nobody has read the mail of an account, under its address
/// in small letters, since the user may type it in another way after a restore.
const UNREAD_SINCE: &str = "mail_unread_since:";

fn unread_since(address: &str) -> String {
    format!("{UNREAD_SINCE}{}", address.to_lowercase())
}

/// The standard port for IMAP over TLS.
const IMAPS: u16 = 993;

/// The name of a password in the password store. It holds the whole
/// destination, so a changed server never finds the password of another.
fn secret_name(account: &Account) -> String {
    let Account {
        address,
        host,
        port,
    } = account;
    format!("mail:{address} at {}:{port}", host.to_lowercase())
}

/// The accounts that are connected, by address, each with the name of its
/// password. An account that cannot be read has no name, and is still one that
/// the user has to connect again.
pub(crate) fn connected(store: &Store) -> Result<HashMap<String, Option<String>>, StoreError> {
    let accounts = store.list::<Value>(ACCOUNT)?;
    let named = accounts.into_iter().map(|(address, account)| {
        let account = serde_json::from_value(account).ok();
        (address, account.as_ref().map(secret_name))
    });
    Ok(named.collect())
}

/// Notes in a backup since when nobody has read the mail of its accounts, and of
/// those that are connected now. What came after the backup was made is unknown
/// to it, however long ago that was.
pub(crate) fn note_unread<'a>(
    backup: &mut Store,
    connected: impl Iterator<Item = &'a String>,
) -> Result<(), StoreError> {
    let accounts = backup.list::<Value>(ACCOUNT)?.into_iter();
    let addresses: BTreeSet<String> = accounts
        .map(|(address, _)| address)
        .chain(connected.cloned())
        .map(|address| address.to_lowercase())
        .collect();
    let logs: HashMap<String, Value> = backup
        .list::<Value>(LOG)?
        .into_iter()
        .map(|(address, log)| (address.to_lowercase(), log))
        .collect();
    let applications = backup.applications()?;
    let last_change = applications.iter().map(|each| each.updated_at).max();
    for address in addresses {
        let log = logs.get(&address);
        let last_sync = log.and_then(|log| serde_json::from_value(log["last_sync"].clone()).ok());
        let noted: Option<Value> = backup.get(&unread_since(&address))?;
        let is_noted = noted.is_some_and(|day| serde_json::from_value::<Date>(day).is_ok());
        if last_sync.is_none() && is_noted {
            continue;
        }
        if let Some(last) = last_sync.or(last_change) {
            // A day earlier, for the time zones of everyone involved.
            let day = last.to_zoned_datetime(TimeZone::UTC).date();
            let day = day.saturating_sub(1.days());
            backup.put(&unread_since(&address), &day)?;
        }
    }
    backup.list::<Date>(UNREAD_SINCE)?;
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Log {
    last_sync: Option<Timestamp>,
    failures: Vec<MailFailure>,
}

/// The mailboxes and how checking them goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct MailStatus {
    /// Each mailbox, without its password.
    pub accounts: Vec<MailAccountStatus>,
    /// When any mailbox was last read.
    #[ts(type = "string | null")]
    pub last_sync: Option<Timestamp>,
    /// What could not be read the last time.
    pub failures: Vec<MailFailure>,
    /// What to know about the change that was just made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub warning: Option<String>,
}

/// A mailbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct MailAccountStatus {
    /// Its address.
    pub address: String,
    /// Its server.
    pub host: String,
    /// The server's port.
    pub port: u16,
    /// When it was last read.
    #[ts(type = "string | null")]
    pub last_sync: Option<Timestamp>,
}

/// A mailbox or folder that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct MailFailure {
    /// The mailbox.
    pub address: String,
    /// The folder, or nothing when it was the whole mailbox.
    pub folder: Option<String>,
    /// What went wrong.
    pub error: String,
}

/// A mailbox to add.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct NewMailAccount {
    /// Its address.
    pub address: String,
    /// Its server, when it is not a well-known one.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub host: Option<String>,
    /// The server's port, when it is not 993.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub port: Option<u16>,
    /// The password, or an app password.
    #[ts(type = "string")]
    pub password: Secret,
}

/// The mailboxes and how checking them goes.
pub async fn status(app: &App) -> Result<MailStatus, Problem> {
    app.with_store(|store| read_status(store)).await
}

/// Adds a mailbox once its password is known to work, or changes one.
pub async fn add_account(app: &App, new: NewMailAccount) -> Result<MailStatus, Problem> {
    let account = checked(app, &new)?;
    if new.password.is_blank() {
        return Err(Problem::invalid("Enter the password."));
    }
    let _turn = take_turn(app)?;
    app.services()
        .test_login(&account, &new.password)
        .await
        .map_err(|error| Problem::invalid(error.0))?;
    let name = secret_name(&account);
    let warning = app
        .with_secrets_and_store(move |secrets, store| {
            let before = lock(store).get::<Account>(&format!("{ACCOUNT}{}", account.address))?;
            let kept = secrets.get(&name)?;
            secrets.set(&name, &new.password)?;
            if let Err(error) = lock(store).at_once(|store| save_account(store, &account)) {
                // The new password belongs to an account that was not saved.
                match kept {
                    Some(password) => secrets.set(&name, &password)?,
                    None => secrets.delete(&name)?,
                }
                return Err(error.into());
            }
            // The password for the server before is of no use any more. One that
            // stays behind can only ever go to that server.
            let old = before.map(|before| secret_name(&before));
            let old = old.filter(|old| *old != name);
            Ok(forget(secrets, old))
        })
        .await?;
    Ok(MailStatus {
        warning,
        ..status(app).await?
    })
}

fn save_account(store: &mut Store, account: &Account) -> Result<(), StoreError> {
    let address = &account.address;
    let setting = format!("{ACCOUNT}{address}");
    let before: Option<Account> = store.get(&setting)?;
    if before.is_some_and(|before| secret_name(&before) != secret_name(account)) {
        // The places in one server's folders mean nothing on another.
        store.remove(&format!("{CHECKPOINTS}{address}"))?;
    }
    store.remove(&format!("{LOG}{address}"))?;
    store.put(&setting, account)
}

/// Removes a mailbox and its password. Messages found in it stay.
pub async fn remove_account(app: &App, address: String) -> Result<(), Problem> {
    let _turn = take_turn(app)?;
    let setting = format!("{ACCOUNT}{address}");
    let known = app
        .with_store(move |store| store.get::<Account>(&setting))
        .await?
        .ok_or(StoreError::NotFound("mail account"))?;
    // The password goes first: if that fails, the account is still there to
    // try again with.
    let name = secret_name(&known);
    app.with_secrets(move |secrets| secrets.delete(&name))
        .await?;
    app.with_store(move |store| {
        store.at_once(|store| {
            for prefix in [CHECKPOINTS, LOG, ACCOUNT] {
                store.remove(&format!("{prefix}{address}"))?;
            }
            Ok(())
        })
    })
    .await
}

/// Looks for new replies in every mailbox, and returns how many there were. A
/// mailbox that cannot be read is in the status and does not stop the others.
pub async fn sync(app: &App) -> Result<usize, Problem> {
    let _turn = take_turn(app)?;
    let (accounts, companies) = app
        .with_store(|store| {
            let accounts = store.list::<Account>(ACCOUNT)?;
            let mut companies: Vec<String> = store
                .applications()?
                .into_iter()
                .map(|application| application.draft.company)
                .collect();
            companies.sort();
            companies.dedup();
            Ok((accounts, companies))
        })
        .await?;
    if accounts.is_empty() {
        return Err(Problem::invalid("Add a mail account first."));
    }
    let mut added = 0;
    for (_, account) in accounts {
        let (address, host) = (account.address.clone(), account.host.clone());
        // In a task of its own, a crash while reading one mailbox is reported
        // and does not stop the others.
        let read = tokio::spawn(read_account(app.clone(), account, companies.clone()))
            .await
            .unwrap_or_else(|_| Err("JobHelm stopped while reading this mailbox.".into()));
        added += app
            .with_store(move |store| store.at_once(|store| save_read(store, &address, &host, read)))
            .await?;
    }
    Ok(added)
}

async fn read_account(
    app: App,
    account: Account,
    companies: Vec<String>,
) -> Result<Vec<FolderRead>, String> {
    // What is stored can come from a backup, so the server is checked each time.
    let host = app.services().mail_host(&account.address, &account.host);
    if host.map_err(|error| error.0)? != account.host {
        return Err("Its mail server is not the right one. Connect this account again.".into());
    }
    let name = secret_name(&account);
    let password = app
        .with_secrets(move |secrets| secrets.get(&name))
        .await
        .map_err(|problem| problem.message)?
        .ok_or("Its password is missing. Connect this account again.")?;
    let setting = format!("{CHECKPOINTS}{}", account.address);
    let since = unread_since(&account.address);
    let (checkpoints, unread_since) = app
        .with_store(move |store| {
            let checkpoints = store.get::<HashMap<String, Checkpoint>>(&setting)?;
            Ok((checkpoints.unwrap_or_default(), store.get::<Date>(&since)?))
        })
        .await
        .map_err(|problem| problem.message)?;
    let read = app
        .services()
        .read_mail(&account, &password, &checkpoints, &companies, unread_since)
        .await;
    match read {
        Ok(folders) => Ok(folders),
        Err(error) => {
            let setting = format!("{LOG}{}", account.address);
            let log = app
                .with_store(move |store| store.get::<Log>(&setting))
                .await;
            let worked_before = matches!(log, Ok(Some(log)) if log.last_sync.is_some());
            let cancelled = matches!(error, MailError::SignIn { .. }) && worked_before;
            let why = cancelled.then(|| password_cancelled(&account.host));
            Err(why
                .flatten()
                .map_or_else(|| sentence(&error.to_string()), str::to_owned))
        }
    }
}

/// Why a sign-in that used to work is refused, where the usual reason is known.
fn password_cancelled(host: &str) -> Option<&'static str> {
    match host {
        "imap.gmail.com" => Some(
            "Gmail does not accept the app password any more. Changing your Google password cancels \
             app passwords. Make a new one at myaccount.google.com/apppasswords, and connect this \
             account again with it.",
        ),
        "imap.mail.me.com" => Some(
            "iCloud does not accept the app password any more. Changing your Apple password cancels \
             app passwords. Make a new one at account.apple.com, under Sign-In and Security, then \
             App-Specific Passwords, and connect this account again with it.",
        ),
        _ => None,
    }
}

/// Stores the messages and how far the mailbox was read. Nothing is kept when the
/// account was removed in the meantime, or moved to another server.
fn save_read(
    store: &mut Store,
    address: &str,
    host: &str,
    read: Result<Vec<FolderRead>, String>,
) -> Result<usize, StoreError> {
    let account: Option<Account> = store.get(&format!("{ACCOUNT}{address}"))?;
    if account.is_none_or(|account| account.host != host) {
        return Ok(0);
    }
    let now = Timestamp::now();
    let log_key = format!("{LOG}{address}");
    let failure = |folder: Option<String>, error: String| MailFailure {
        address: address.to_owned(),
        folder,
        error,
    };
    let folders = match read {
        Ok(folders) => folders,
        Err(error) => {
            let before: Log = store.get(&log_key)?.unwrap_or_default();
            let failures = vec![failure(None, error)];
            store.put(&log_key, &Log { failures, ..before })?;
            return Ok(0);
        }
    };
    let mut added = 0;
    let mut failures = Vec::new();
    let mut reached = HashMap::new();
    for folder in folders {
        added += store.queue_replies(&folder.replies, now)?;
        if let Some(checkpoint) = folder.checkpoint {
            reached.insert(folder.folder.clone(), checkpoint);
        }
        failures.extend(
            folder
                .error
                .map(|error| failure(Some(folder.folder), sentence(&error))),
        );
    }
    let setting = format!("{CHECKPOINTS}{address}");
    let mut checkpoints: HashMap<String, Checkpoint> = store.get(&setting)?.unwrap_or_default();
    checkpoints.extend(reached);
    store.put(&setting, &checkpoints)?;
    store.put(
        &log_key,
        &Log {
            last_sync: Some(now),
            failures,
        },
    )?;
    Ok(added)
}

fn take_turn(app: &App) -> Result<tokio::sync::MutexGuard<'_, ()>, Problem> {
    app.mail_turn().try_lock().map_err(|_| {
        Problem::new(
            Kind::Conflict,
            "JobHelm is already checking mail. Try again in a moment.",
        )
    })
}

fn checked(app: &App, new: &NewMailAccount) -> Result<Account, Problem> {
    let address = new.address.trim();
    let complete = address
        .split_once('@')
        .is_some_and(|(name, domain)| !name.is_empty() && !domain.is_empty());
    if !complete || address.contains(|c: char| c.is_whitespace() || c.is_control() || c == ':') {
        return Err(Problem::invalid(
            "That does not look like an email address. Check it and try again.",
        ));
    }
    let given = new.host.as_deref().map_or_default(str::trim);
    let host = app
        .services()
        .mail_host(address, given)
        .map_err(|error| Problem::invalid(error.0))?;
    let plain = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-');
    if !host.chars().all(plain) {
        return Err(Problem::invalid(
            "Enter only the name of the mail server, such as imap.example.com.",
        ));
    }
    Ok(Account {
        address: address.to_owned(),
        host,
        port: new.port.unwrap_or(IMAPS),
    })
}

fn read_status(store: &Store) -> Result<MailStatus, StoreError> {
    let mut status = MailStatus {
        accounts: Vec::new(),
        last_sync: None,
        failures: Vec::new(),
        warning: None,
    };
    for (address, account) in store.list::<Account>(ACCOUNT)? {
        let log: Log = store.get(&format!("{LOG}{address}"))?.unwrap_or_default();
        status.accounts.push(MailAccountStatus {
            address,
            host: account.host,
            port: account.port,
            last_sync: log.last_sync,
        });
        status.last_sync = status.last_sync.max(log.last_sync);
        status.failures.extend(log.failures);
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_kept_for_an_account_that_was_removed_or_moved() {
        let mut store = Store::in_memory().unwrap();
        let read = || {
            Ok(vec![FolderRead {
                folder: "INBOX".into(),
                replies: Vec::new(),
                read: 0,
                checkpoint: Some(Checkpoint {
                    uid_validity: 1,
                    last_uid: 7,
                    since: "2026-05-11".parse().unwrap(),
                    companies: Vec::new(),
                }),
                error: None,
            }])
        };
        let kept = |store: &Store| {
            let settings = store.list::<Value>("").unwrap();
            let names = settings.into_iter().map(|(name, _)| name);
            names.filter(|name| !name.starts_with(ACCOUNT)).count()
        };
        let address = "sam@mail.example";
        save_read(&mut store, address, "imap.old.example", read()).unwrap();
        assert_eq!(kept(&store), 0, "it was removed");

        let moved = Account {
            address: address.into(),
            host: "imap.new.example".into(),
            port: IMAPS,
        };
        store.put(&format!("{ACCOUNT}{address}"), &moved).unwrap();
        save_read(&mut store, address, "imap.old.example", read()).unwrap();
        assert_eq!(kept(&store), 0, "it moved");
        save_read(&mut store, address, "imap.new.example", read()).unwrap();
        assert_eq!(kept(&store), 2);
    }
}
