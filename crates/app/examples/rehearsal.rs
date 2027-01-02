//! JobHelm for a rehearsal with a test mail server, in a debug build only.
//!
//! It is the real program with two differences: the mail server may have any
//! certificate, and passwords are kept in memory and gone when it stops.
//!
//! ```sh
//! cargo run -p jobhelm --example rehearsal -- --data-dir /tmp/rehearsal --port 4700
//! ```
//!
//! `crates/mail/README.md` says how to start the mail server. Add the account
//! with the server name `127.0.0.1`.

#[path = "../tests/common/mod.rs"]
mod common;

use std::{io, process::ExitCode, sync::Arc};

use clap::Parser;
use common::{FakeSecrets, rehearsal::Rehearsal};
use jobhelm_app::{
    cli::{self, Cli, Parts},
    live::Live,
    secrets::Secrets,
    server,
};

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    if cli.data_dir.is_none() {
        eprintln!("Choose a folder for the rehearsal with --data-dir.");
        return ExitCode::FAILURE;
    }
    let live = match Live::new() {
        Ok(live) => live,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let secrets: Arc<dyn Secrets> = Arc::new(FakeSecrets::default());
    let parts = Parts {
        services: Arc::new(Rehearsal(live)),
        secrets: Box::new(move |_| Ok(Arc::clone(&secrets))),
        assets: server::embedded,
        open_browser: |url| open::that_detached(url),
        show_problem: |text| eprintln!("{text}"),
    };
    cli::run(cli, parts, &mut io::stdout())
        .await
        .unwrap_or_else(|problem| {
            eprintln!("{problem}");
            ExitCode::FAILURE
        })
}
