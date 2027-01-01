//! Domain types shared by every part of JobHelm, and the local store.
//!
//! Types that reach the browser derive [`ts_rs::TS`]; `cargo test` writes their
//! TypeScript to `web/src/api/generated/`, so the two sides cannot drift.

mod model;

pub use model::*;
