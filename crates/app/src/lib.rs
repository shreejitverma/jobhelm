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
mod state;

pub use problem::{Kind, Problem};
pub use state::App;
