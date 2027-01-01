//! Domain types shared by every part of JobHelm, and the local store.
//!
//! Types that reach the browser derive [`ts_rs::TS`]; `cargo test` writes their
//! TypeScript to `web/src/api/generated/`, so the two sides cannot drift.

mod matching;
mod model;
mod store;

pub use matching::{CompanyName, is_from_any, names_any};
pub use model::*;
pub use store::{
    BoardOutcome, Decision, JobQuery, Overview, Page, Rates, StageCount, StaleApplication, Store,
    StoreError, WeekCount,
};
