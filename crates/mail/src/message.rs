//! Reads headers and bodies with any charset and encoding.

use std::fmt::Write as _;

use jiff::Timestamp;
use mail_parser::{MessageParser, PartKind, html_to_text};
use sha2::{Digest, Sha256};

use crate::pattern::Pattern;
use crate::text;

/// Text read for classification. Employers say what matters near the top.
const BODY_CHARS: usize = 6000;

/// The header fields that decide what a message is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Head {
    pub(crate) message_id: String,
    pub(crate) from_name: String,
    pub(crate) from_address: String,
    pub(crate) subject: String,
    pub(crate) date: Option<Timestamp>,
}

impl Head {
    pub(crate) fn parse(raw: &[u8]) -> Self {
        let Some(message) = MessageParser::default().parse_headers(raw) else {
            return Self::default();
        };
        let sender = message.from().and_then(|from| from.first());
        let message_id = text::one_line(message.message_id().unwrap_or_default());
        Self {
            message_id: if message_id.is_empty() {
                fingerprint(raw)
            } else {
                message_id
            },
            from_name: text::one_line(sender.and_then(|sender| sender.name()).unwrap_or_default()),
            from_address: text::one_line(
                sender
                    .and_then(|sender| sender.address())
                    .unwrap_or_default(),
            ),
            subject: text::one_line(message.subject().unwrap_or_default()),
            date: message
                .date()
                .and_then(|date| Timestamp::from_second(date.to_timestamp()).ok()),
        }
    }
}

/// Stands in for a missing `Message-ID`. It depends only on the headers, so it
/// stays the same in another folder and after the server renumbers its mail.
fn fingerprint(raw: &[u8]) -> String {
    let digest = Sha256::digest(raw.trim_ascii());
    let mut id = String::with_capacity(64);
    for byte in digest.iter().take(16) {
        let _ = write!(id, "{byte:02x}");
    }
    id.push_str("@no-message-id.jobhelm");
    id
}

static QUOTE_STARTS: Pattern =
    Pattern::new(r"^(on\ .{6,200}\ wrote: | -{2,}\ ?original\ message\ ?-{2,} | _{20,})$");

/// The first line of the block that Outlook puts above a quoted message.
static QUOTED_FROM: Pattern = Pattern::new(r"^\*?from:");
static QUOTED_DATE: Pattern = Pattern::new(r"^\*?(sent | date):");
static QUOTED_REST: Pattern = Pattern::new(r"^\*?(to | subject):");

/// True when these lines start such a block. One line alone can be the
/// employer's own, as in "From: 9:00".
fn starts_quoted_header(lines: &[&str]) -> bool {
    let [first, rest @ ..] = lines else {
        return false;
    };
    let near = &rest[..rest.len().min(4)];
    let any = |pattern: &Pattern| near.iter().any(|line| pattern.is_match(line.trim()));
    QUOTED_FROM.is_match(first.trim()) && any(&QUOTED_DATE) && any(&QUOTED_REST)
}

/// The readable start of a message: its plain text, or its HTML when there is
/// no plain text. Attachments and the quoted message below a reply are left out.
pub(crate) fn body(raw: &[u8]) -> String {
    let Some(message) = MessageParser::default().parse(raw) else {
        return String::new();
    };
    let plain = message
        .text_body()
        .filter(|part| !part.is_attachment())
        .find_map(|part| match part.kind() {
            PartKind::Text => part.text().map(|content| text::plain(&content)),
            _ => None,
        })
        .filter(|content| !content.is_empty());
    let content = plain.or_else(|| {
        let mut html = message
            .html_body()
            .filter(|part| !part.is_attachment() && matches!(part.kind(), PartKind::Html));
        html.find_map(|part| part.text())
            .map(|content| text::plain(&html_to_text(&content)))
    });
    let content = content.unwrap_or_default();
    text::start(without_quote(&content), BODY_CHARS)
        .trim_end()
        .to_owned()
}

/// Cuts off an earlier message quoted below a reply.
fn without_quote(text: &str) -> &str {
    let mut end = 0;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('>')
            || QUOTE_STARTS.is_match(trimmed)
            || starts_quoted_header(&lines[index..])
        {
            break;
        }
        end += line.len();
    }
    // Everything is a quote: then the quote is what there is to read.
    if text[..end].trim().is_empty() {
        text
    } else {
        text[..end].trim_end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_compile() {
        for pattern in [&QUOTE_STARTS, &QUOTED_FROM, &QUOTED_DATE, &QUOTED_REST] {
            assert!(pattern.compiles());
        }
    }

    #[test]
    fn headers_in_any_charset_are_read() {
        let head = Head::parse(
            b"From: =?ISO-8859-1?Q?J=F6rg_M=FCller?= <Joerg@Klinik.example>\r\n\
            Subject: =?UTF-8?B?RWlubGFkdW5nIHp1bSBHZXNwcsOkY2g=?=\r\n =?utf-8?q?_=E2=80=AEx?=\r\n\
            Message-ID: <abc@klinik.example>\r\nDate: Sat, 9 Jan 2027 10:00:00 +0100\r\n\r\n",
        );
        assert_eq!(head.from_name, "J\u{f6}rg M\u{fc}ller");
        assert_eq!(head.from_address, "Joerg@Klinik.example");
        assert_eq!(head.subject, "Einladung zum Gespr\u{e4}ch x");
        assert_eq!(head.message_id, "abc@klinik.example");
        assert_eq!(head.date, Some("2027-01-09T09:00:00Z".parse().unwrap()));
    }

    #[test]
    fn a_missing_message_id_gets_a_stable_substitute() {
        let raw =
            b"From: a@b.example\r\nSubject: Hello\r\nDate: Sat, 9 Jan 2027 10:00:00 +0100\r\n\r\n";
        let id = Head::parse(raw).message_id;
        assert_eq!(id, Head::parse(raw).message_id);
        assert!(id.ends_with("@no-message-id.jobhelm"));
        assert_ne!(
            id,
            Head::parse(b"From: a@b.example\r\nSubject: Other\r\n\r\n").message_id
        );
    }

    #[test]
    fn broken_headers_do_not_panic() {
        for raw in [
            &b""[..],
            b"\r\n",
            b"\xff\xfe\x00",
            b"From: \r\nSubject:\r\n\r\n",
            b"Subject: =?x?Q?=ZZ?=",
        ] {
            assert_eq!(Head::parse(raw).from_address, "");
        }
    }

    #[test]
    fn plain_text_is_preferred_and_attachments_are_ignored() {
        let raw = b"Content-Type: multipart/mixed; boundary=m\r\n\r\n\
            --m\r\nContent-Type: text/plain; name=cv.txt\r\nContent-Disposition: attachment; filename=cv.txt\r\n\r\nMY CV\r\n\
            --m\r\nContent-Type: multipart/alternative; boundary=a\r\n\r\n\
            --a\r\nContent-Type: text/plain; charset=windows-1252\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nCaf=E9 at nine=\r\n!\r\n\
            --a\r\nContent-Type: text/html\r\n\r\n<p>HTML</p>\r\n--a--\r\n--m--\r\n";
        assert_eq!(body(raw), "Caf\u{e9} at nine!");
    }

    #[test]
    fn html_only_mail_is_read() {
        let raw = "Content-Type: text/html; charset=utf-8\r\n\r\n<style>p{}</style><p>Caf\u{e9} &amp; tea</p><script>x()</script><p>Bye</p>";
        assert_eq!(body(raw.as_bytes()), "Caf\u{e9} & tea\nBye");
        let empty_plain = b"Content-Type: multipart/alternative; boundary=a\r\n\r\n\
            --a\r\nContent-Type: text/plain\r\n\r\n \r\n--a\r\nContent-Type: text/html\r\n\r\n<p>Real</p>\r\n--a--\r\n";
        assert_eq!(body(empty_plain), "Real");
    }

    #[test]
    fn a_message_cut_short_or_with_only_an_attachment_is_handled() {
        let cut = b"Content-Type: multipart/mixed; boundary=m\r\n\r\n--m\r\nContent-Type: text/plain\r\n\r\nFirst part\r\n--m\r\nContent-Type: image/png\r\nContent-Transfer-Encoding: base64\r\n\r\niVBORw0KG";
        assert_eq!(body(cut), "First part");
        let attachment = b"Content-Type: text/plain\r\nContent-Disposition: attachment; filename=a.txt\r\n\r\nsecret";
        assert_eq!(body(attachment), "");
    }

    #[test]
    fn a_quoted_message_is_left_out() {
        assert_eq!(
            without_quote(
                "See you then.\n\nOn Sat, 9 Jan 2027 at 10:00, Ana <a@b.example> wrote:\nOld"
            ),
            "See you then."
        );
        assert_eq!(without_quote("Yes\n> old\n> text"), "Yes");
        assert_eq!(without_quote("> only\n> quote"), "> only\n> quote");
    }

    #[test]
    fn a_message_quoted_the_way_outlook_does_is_left_out() {
        let new = "I have a new role that may suit you. Can we talk on Friday?";
        let old = "We will not be moving forward with your application.";
        for header in [
            "From: Jane Doe <jane@initech.example>\nSent: Monday, 4 January 2027 10:00\nTo: Ana\nSubject: Your application",
            "*From:* Jane Doe\n*Date:* 4 January 2027\n*To:* Ana\n*Subject:* Your application",
        ] {
            let text = format!("{new}\n\n{header}\n\n{old}");
            assert_eq!(without_quote(&text), new);
        }
        let own = "The course runs all day.\nFrom: 9:00\nTo: 17:00\nBring a pen.";
        assert_eq!(without_quote(own), own);

        let html = format!(
            "Content-Type: text/html; charset=utf-8\r\n\r\n<p>{new}</p><div><b>From:</b> Jane Doe<br><b>Sent:</b> Monday<br><b>To:</b> Ana<br><b>Subject:</b> Your application</div><p>{old}</p>"
        );
        assert_eq!(body(html.as_bytes()), new);
    }
}
