// Let macro-emitted `::holobase::...` paths resolve inside this crate too
// (e.g. in tests), not only in downstream crates.
extern crate self as holobase;

pub use holobase_derive::{RkyvAdmitted, database, holobase, record_table};

pub mod identity;
pub mod logical;
pub mod schema;

/// Implementation details named by macros in downstream crates.
#[doc(hidden)]
pub mod __private {
    pub use crate::logical::__private::*;
    pub use rkyv;
    pub use tstr;
}

use core::marker::PhantomData;
use identity::*;
use schema::*;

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
