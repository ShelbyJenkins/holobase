//! RedbDber - Logical layer
//! =========================
//!
//! Defines the storage, ordering, native-type, and table-access contracts used
//! to adapt logical values to redb.

pub mod native;
pub mod order;
pub mod orderable;
pub mod storable;
pub mod table;

use core::marker::PhantomData;
pub use orderable::*;
pub use storable::*;
