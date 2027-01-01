# Working on JobHelm

Read `docs/DESIGN.md` first: it holds the principles, the contracts between parts, and the theme.
Then read `docs/QUALITY.md`: it is the bar every change and release is held to.

- Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny check`.
- Web, in `web/`: `npm run check`, `npm test`, `npm run build`.
- No test touches the network, a real mailbox, or the user's keychain. Use recorded fixtures and local servers.
- Fixtures, examples, and screenshots use invented people and companies only.
- Never log or return passwords, API keys, mail bodies, or CV text.
