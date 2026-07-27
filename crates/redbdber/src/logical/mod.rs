//! RedbDber - Logical layer
//! =========================
//!
//! Defines the logical schema, storage and comparison contracts, native-type
//! implementations, table access, and managed map/index contracts used to adapt
//! logical values to redb.

pub mod native;
pub mod schema;
pub mod storable;

use super::*;

pub use schema::*;
pub use storable::*;
