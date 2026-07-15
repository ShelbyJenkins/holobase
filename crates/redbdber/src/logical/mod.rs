//! RedbDber - Logical layer
//! =========================
//!
//! Defines the shared persistent schema vocabulary and the storage, ordering,
//! native-type, and table-access contracts used to adapt logical values to redb.

pub mod native;
pub mod orderable;
pub mod schema;
pub mod storable;
pub mod table;

use core::marker::PhantomData;
pub use orderable::*;
pub use schema::*;
pub use storable::*;
