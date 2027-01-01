//! Which folders to read.

use async_imap::imap_proto::NameAttribute;
use base64::{Engine, alphabet, engine::GeneralPurpose, engine::general_purpose::NO_PAD};

use crate::pattern::Pattern;

/// What a folder is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    /// Every message of the account, as Gmail keeps them.
    All,
    Junk,
    /// Outgoing, deleted, or not mail at all.
    Skipped,
    Normal,
}

/// A folder of the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Folder {
    /// The name as the server writes it, for commands.
    pub(crate) raw: String,
    /// The name as a person reads it. It is also the checkpoint's key.
    pub(crate) name: String,
    purpose: Use,
}

static JUNK: Pattern = Pattern::new(r"^(junk | junk\ e?-?mail | spam | bulk\ mail)$");
static SKIPPED: Pattern = Pattern::new(
    r"^(sent | sent\ items | sent\ messages | sent\ mail | drafts | outbox | notes | journal | tasks | deleted\ items
    | deleted\ messages | trash | bin | conversation\ history | sync\ issues)$",
);

impl Folder {
    /// True when sent mail is among its messages too.
    pub(crate) fn holds_sent_mail(&self) -> bool {
        self.purpose == Use::All
    }

    /// A folder from a `LIST` answer, or `None` when it cannot be opened.
    pub(crate) fn new(
        raw: &str,
        delimiter: Option<&str>,
        attributes: &[NameAttribute<'_>],
    ) -> Option<Self> {
        let has = |wanted: &NameAttribute<'_>| attributes.contains(wanted);
        let missing = attributes
            .iter()
            .any(|a| matches!(a, NameAttribute::Extension(name) if name.eq_ignore_ascii_case("\\NonExistent")));
        if has(&NameAttribute::NoSelect) || missing {
            return None;
        }
        let name = decode(raw);
        let parts: Vec<&str> = match delimiter {
            Some(delimiter) if !delimiter.is_empty() => name.split(delimiter).collect(),
            _ => vec![&name],
        };
        // A folder inside Trash is trash too.
        let named = |pattern: &Pattern| parts.iter().any(|part| pattern.is_match(part.trim()));
        let purpose = if has(&NameAttribute::All) {
            Use::All
        } else if has(&NameAttribute::Junk) || named(&JUNK) {
            Use::Junk
        } else if [
            NameAttribute::Sent,
            NameAttribute::Drafts,
            NameAttribute::Trash,
        ]
        .iter()
        .any(has)
            || named(&SKIPPED)
        {
            Use::Skipped
        } else {
            Use::Normal
        };
        Some(Self {
            raw: raw.to_owned(),
            name,
            purpose,
        })
    }
}

/// The folders to read: only "All Mail" where there is one, otherwise every
/// folder that can hold received mail. Spam is added when asked for.
pub(crate) fn select(folders: Vec<Folder>, include_spam: bool) -> Vec<Folder> {
    let wanted = if folders.iter().any(|folder| folder.purpose == Use::All) {
        Use::All
    } else {
        Use::Normal
    };
    folders
        .into_iter()
        .filter(|folder| folder.purpose == wanted || (include_spam && folder.purpose == Use::Junk))
        .collect()
}

/// Reads IMAP's own form of UTF-7 (RFC 3501, section 5.1.3). A name that is
/// not valid stays as it is.
fn decode(raw: &str) -> String {
    const BASE64: GeneralPurpose = GeneralPurpose::new(&alphabet::IMAP_MUTF7, NO_PAD);
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((text, after)) = rest.split_once('&') {
        out.push_str(text);
        let Some((encoded, after)) = after.split_once('-') else {
            return raw.to_owned();
        };
        rest = after;
        if encoded.is_empty() {
            out.push('&');
            continue;
        }
        let units: Option<Vec<u16>> = BASE64.decode(encoded).ok().and_then(|bytes| {
            let (pairs, odd) = bytes.as_chunks::<2>();
            odd.is_empty()
                .then(|| pairs.iter().map(|pair| u16::from_be_bytes(*pair)).collect())
        });
        match units.and_then(|units| String::from_utf16(&units).ok()) {
            Some(text) => out.push_str(&text),
            None => return raw.to_owned(),
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(raw: &str, attributes: &[NameAttribute<'_>]) -> Option<Folder> {
        Folder::new(raw, Some("/"), attributes)
    }

    fn names(folders: &[Option<Folder>], include_spam: bool) -> Vec<String> {
        let folders = folders.iter().flatten().cloned().collect();
        select(folders, include_spam)
            .into_iter()
            .map(|folder| folder.name)
            .collect()
    }

    #[test]
    fn patterns_compile() {
        assert!(JUNK.compiles() && SKIPPED.compiles());
    }

    #[test]
    fn gmail_is_read_through_all_mail() {
        let gmail = [
            folder("INBOX", &[]),
            folder("[Gmail]", &[NameAttribute::NoSelect]),
            folder("[Gmail]/All Mail", &[NameAttribute::All]),
            folder("[Gmail]/Spam", &[NameAttribute::Junk]),
            folder("[Gmail]/Sent Mail", &[NameAttribute::Sent]),
        ];
        assert_eq!(names(&gmail, false), ["[Gmail]/All Mail"]);
        assert_eq!(names(&gmail, true), ["[Gmail]/All Mail", "[Gmail]/Spam"]);
    }

    #[test]
    fn elsewhere_outgoing_deleted_and_spam_folders_are_skipped() {
        let folders = [
            folder("INBOX", &[]),
            folder(
                "Jobs",
                &[NameAttribute::Extension("\\HasNoChildren".into())],
            ),
            folder("Jobs/2027", &[]),
            folder("Sent Items", &[]),
            folder("Papierkorb", &[NameAttribute::Trash]),
            folder("Trash/Old", &[]),
            folder("Junk E-mail", &[]),
            folder("Drafts", &[]),
            folder("Gone", &[NameAttribute::Extension("\\NonExistent".into())]),
        ];
        assert_eq!(names(&folders, false), ["INBOX", "Jobs", "Jobs/2027"]);
        assert_eq!(
            names(&folders, true),
            ["INBOX", "Jobs", "Jobs/2027", "Junk E-mail"]
        );
    }

    #[test]
    fn names_in_other_scripts_are_readable() {
        assert_eq!(decode("Entw&APw-rfe"), "Entw\u{fc}rfe");
        assert_eq!(decode("&U,BTFw-"), "\u{53f0}\u{5317}");
        assert_eq!(decode("R&-D"), "R&D");
        assert_eq!(decode("plain"), "plain");
        assert_eq!(decode("bad&!!-x"), "bad&!!-x");
        assert_eq!(decode("open&APw"), "open&APw");
    }
}
