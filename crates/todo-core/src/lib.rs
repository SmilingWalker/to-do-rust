//! Domain model, storage and sync logic for the desktop todo app.
//!
//! This crate has no UI dependency so it can be unit-tested in isolation.
//! Every function that depends on "now" takes the current date and timestamp as
//! arguments, which keeps the logic deterministic and testable.

pub mod ai;
pub mod export;
pub mod holiday;
pub mod http;
pub mod id;
pub mod lunar;
pub mod model;
pub mod query;
pub mod repeat;
pub mod review;
pub mod settings;
pub mod store;
pub mod text;
pub mod update;
pub mod weather;
pub mod webdav;

pub use id::Id;
pub use model::*;
pub use store::{Date, Store, StoreError};

#[cfg(test)]
mod testutil;
