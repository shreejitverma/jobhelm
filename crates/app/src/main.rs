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
    run(cli).unwrap_or_else(|problem| {
        if in_background {
            shortcut::show_problem(&problem);
        }
        eprintln!("{problem}");
        ExitCode::FAILURE
    })
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    let services = Live::new().map_err(|error| format!("JobHelm could not start. {error}"))?;
    let parts = Parts {
        services: Arc::new(services),
        secrets: Box::new(|folder| Ok(Arc::new(Keychain::new(folder)?))),
        assets: server::embedded,
        open_browser: |url| open::that_detached(url),
        show_problem: shortcut::show_problem,
    };
    let runtime = tokio::runtime::Runtime::new()
        .map_err(|error| format!("JobHelm could not start ({error})."))?;
    let result = runtime.block_on(cli::run(cli, parts, &mut io::stdout()));
    runtime.shutdown_timeout(LAST_MOMENTS);
    result.map_err(|problem| problem.to_string())
}
