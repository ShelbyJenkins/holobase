// Let macro-emitted `::holotype::...` paths resolve inside this crate too
// (e.g. in tests), not only in downstream crates.
extern crate self as holotype;

pub use holotype_derive::{RkyvAdmitted, database, holotype, record_table};

pub mod example_api;
pub mod identity;
pub mod logical;
pub mod schema;

/// Implementation support for generated storage contracts.
///
/// The only path from outside this crate to anything below the table API. It
/// exists because a derive macro expands in the caller's crate and has to name
/// what it emits; it is not an alternative way in. Every trait reachable here
/// is sealed, so naming one of these paths still does not let a hand-written
/// impl through.
#[doc(hidden)]
pub mod __private {
    pub use crate::logical::__private::*;
    pub use rkyv;
    pub use tstr;
}

use core::marker::PhantomData;
// use record_id_old::*;
use identity::*;
use logical::*;
use schema::*;
use tstr::TS;

// /// Re-exports for macro-emitted code. Not public API.
// #[doc(hidden)]
// pub mod __private {
//     pub use crate::{
//         field::*,
//         logical::{ArchivedOrd, Schema, SchemaEntry},
//     };
//     pub use rkyv;
//     pub use tstr;
// }

enum RecordKind {}

impl RecordKind {
    const UNINDEXED_SET: &'static str = "unindexed_set";
    const INDEXED_SET: &'static str = "indexed_set";
}

#[derive(Debug, PartialEq, Eq)]
pub enum MapKind {
    Set,
    Map,
}

impl MapKind {
    const SET: &'static str = "set";
    const MAP: &'static str = "map";
}
