//! The JobHelm program: command line, local server, and embedded web app.
//!
//! What reaches beyond this computer sits behind [`services::Services`], and
//! passwords behind [`secrets::Secrets`], so tests need neither.

pub mod assistant;
pub mod boards;
pub mod cli;
pub mod cv;
pub mod data;
mod export;
pub mod import;
pub mod jobs;
pub mod live;
pub mod mail;
mod problem;
pub mod secrets;
pub mod server;
pub mod services;
pub mod shortcut;
mod state;

pub use problem::{Kind, Problem};
pub use state::App;

/// The notices that the licenses of built-in data and software ask to be shown.
fn licenses() -> String {
    // Made by scripts/licenses.py.
    const SOFTWARE: &str = include_str!("../licenses.txt");
    const WORDS: &str = include_str!("../../cv/data/COPYRIGHT-ESDB.txt");
    format!(
        "{}\n## Word list\n\nUsed for finding misspellings in a CV \
         (`crates/cv/data/words.bin`).\n\n{WORDS}\n\n{SOFTWARE}",
        jobhelm_sources::THIRD_PARTY_NOTICES
    )
}
