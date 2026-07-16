//! RedbDber - Logical layer
//! =========================
//!
//! Defines the logical schema, storage and comparison contracts, native-type
//! implementations, and table access used to adapt logical values to redb.

pub mod native;
pub mod schema;
pub mod storable;
pub mod table;

use core::marker::PhantomData;
pub use schema::*;
pub use storable::*;
