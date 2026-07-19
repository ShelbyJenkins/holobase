//! RedbDber - Logical layer
//! =========================
//!
//! Defines the logical schema, storage and comparison contracts, native-type
//! implementations, table access, and managed map/index contracts used to adapt
//! logical values to redb.

pub mod map;
pub mod map_identity;
pub mod native;
pub mod schema;
pub mod storable;

// #[allow(dead_code, unreachable_pub)]
// pub(crate) mod v1;

// #[allow(dead_code, unreachable_pub)]
// pub(crate) mod v2;

use core::marker::PhantomData;
pub use schema::*;
pub use storable::*;
