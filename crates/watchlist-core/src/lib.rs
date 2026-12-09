//! Core of Watchlist: a Markdown vault with covers, imports and LAN sync.

pub mod config;
pub mod covers;
pub mod export;
pub mod imports;
pub mod model;
pub mod sync;
pub mod vault;

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
