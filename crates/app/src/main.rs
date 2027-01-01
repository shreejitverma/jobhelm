//! JobHelm: your whole job search in one app.

use std::{io, process::ExitCode, sync::Arc, time::Duration};

use clap::Parser;
use jobhelm_app::{
    cli::{self, Cli, Parts},
    live::Live,
    secrets::Keychain,
    server, shortcut,
};

/// How long unfinished work may hold up the end of the program.
const LAST_MOMENTS: Duration = Duration::from_secs(2);

fn main() -> ExitCode {
    let cli = Cli::parse();
    let in_background = cli.in_background || cli.background;
    let services = match Live::new() {
        Ok(services) => services,
        Err(error) => {
            eprintln!("JobHelm could not start. {error}");
            return ExitCode::FAILURE;
        }
    };
    let parts = Parts {
        services: Arc::new(services),
        secrets: Box::new(|folder| Ok(Arc::new(Keychain::new(folder)?))),
        assets: server::embedded,
        open_browser: |url| open::that_detached(url),
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("JobHelm could not start ({error}).");
            return ExitCode::FAILURE;
        }
    };
    let result = runtime.block_on(cli::run(cli, parts, &mut io::stdout()));
    runtime.shutdown_timeout(LAST_MOMENTS);
    result.unwrap_or_else(|problem| {
        if in_background {
            shortcut::show_problem(&problem.message);
        }
        eprintln!("{problem}");
        ExitCode::FAILURE
    })
}
