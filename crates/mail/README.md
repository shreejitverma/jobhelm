# jobhelm-mail

Reads employer replies over IMAP without changing the mailbox.

- Folders are opened with `EXAMINE`, and messages are fetched with `BODY.PEEK`.
- Sender and subject decide what is job mail; no other body is downloaded.
  Mail from the own domain of a tracked employer counts, but never from a domain that many share, such as gmail.com or greenhouse.io.
- Gmail is read through All Mail, without what the user sent. Elsewhere Sent, Drafts, Trash, and Junk are skipped.
- A checkpoint is returned only for a folder that was read completely.

## Why commands bypass the library's helpers

`async-imap` 0.12 ends `list`, `uid_search`, and `uid_fetch` quietly when the server answers `NO` or hangs up.
A checkpoint written after that would skip mail for good.
`src/imap.rs` therefore sends commands itself and accepts an answer only when the server says it is complete.

The library also writes every line, the password included, to the `trace` log.
The `log` features in `Cargo.toml` remove `trace` logging from the whole program at compile time; keep them.

## What the classifier can and cannot do

It reads English phrasing, one sentence at a time.
Mail in other languages is `Other`, which changes nothing until the user decides.
The first version was right for 31 of 40 fresh messages it had not been tuned on, and answered `Other` for the rest.
The rules have become more careful since then, and that figure was not measured again.

## End-to-end check

Unit tests use an in-process server.
One ignored test uses a real one with real TLS:

```sh
docker run -d --rm --name jobhelm-greenmail \
  -p 127.0.0.1:3993:3993 -p 127.0.0.1:3025:3025 \
  -e GREENMAIL_OPTS='-Dgreenmail.setup.test.smtp -Dgreenmail.setup.test.imaps -Dgreenmail.hostname=0.0.0.0 -Dgreenmail.users=me:secret@example.test -Dgreenmail.users.login=email' \
  greenmail/standalone:2.1.3
cargo test -p jobhelm-mail -- --ignored greenmail
docker stop jobhelm-greenmail
```

Another ignored test takes a reply from that server to an approved change in the app:

```sh
cargo test -p jobhelm --test greenmail -- --ignored
```

To try it in the browser, start the app with `cargo run -p jobhelm --example rehearsal -- --data-dir FOLDER --port 4700`, and add `me@example.test` with the server `127.0.0.1` and port 3993.
Both use the `testing` feature of this crate, which accepts any certificate and does not compile in a release build.
Start a fresh container for each run, because the test expects an empty mailbox.
Set `GREENMAIL_IMAPS` and `GREENMAIL_SMTP` to use other ports.
