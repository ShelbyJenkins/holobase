//! RedbDber - redb backend
//! ========================
//!
//! Owns the redb database, transaction, table, primitive-operation, inventory,
//! and error-translation boundary. Every exported item remains crate-private.
//!
//! todo:
//!
//!
//! export rkyv so users don't need to add rkyv as a dependency.
//!
//! would a macro be able to detect if something was set to use rkyv when it's actually a type that redb supports natively and panic on that?

mod database;
pub mod key;
mod read;
mod table;
// mod value;
mod write;

pub(crate) use database::{
    BackendErr, Db, FailureKind, Operation, OwnedValue, PhysicalTableInventory,
};
pub(crate) use read::{ReadTable, ReadTransaction};
pub(crate) use write::{WriteTable, WriteTransaction};
