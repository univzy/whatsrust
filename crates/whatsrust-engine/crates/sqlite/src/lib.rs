//! SQLite storage backend for WhatsRust.
//!
//! Implements the backend traits from `wacore::store::traits`.

mod schema;
mod shared;
mod sqlite_store;
mod wire;

pub use shared::SharedSqlite;
pub use sqlite_store::{ConnectionInitHook, SqliteStore, SqliteStoreConfig, Synchronous};
