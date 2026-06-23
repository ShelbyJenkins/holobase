//! RedbDber - redb backend
//! ========================
//!
//! Owns the redb database, transaction, table, primitive-operation, inventory,
//! and error-translation boundary. Every exported item remains crate-private.
//!

mod database;
pub mod key;
mod read;
mod table;
mod value;
mod write;

pub(crate) use database::{
    BackendErr, Db, FailureKind, Operation, OwnedValue, PhysicalTableInventory,
};
pub(crate) use read::{ReadTable, ReadTransaction};
pub(crate) use write::{WriteTable, WriteTransaction};
