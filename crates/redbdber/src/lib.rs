// Let macro-emitted `::redbdber::...` paths resolve inside this crate too
// (e.g. in tests), not only in downstream crates.
extern crate self as redbdber;

pub use redbdber_derive::{RkyvAdmitted, redbdber};

pub mod identity;
pub mod logical_new;
// pub mod map_catalog;
pub mod example_api;

/// Implementation support for generated storage contracts.
#[doc(hidden)]
pub mod __private {
    pub use crate::logical_new::__private::{
        RkyvAdmitted, assert_archived_size_sum, assert_storable, cmp_field_at,
    };
}

use core::marker::PhantomData;
// use record_id_old::*;
use identity::*;
use logical_new::*;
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

#[derive(Debug)]
enum RecordKind {
    UnindexedSet,
    IndexedSet,
    Map,
}

impl RecordKind {
    const UNINDEXED_SET: &'static str = "unindexed_set";
    const INDEXED_SET: &'static str = "indexed_set";
    const MAP: &'static str = "map";

    fn decode(record_str: &str) -> Option<Self> {
        if record_str == Self::UNINDEXED_SET {
            Some(Self::UnindexedSet)
        } else if record_str == Self::INDEXED_SET {
            Some(Self::IndexedSet)
        } else if record_str == Self::MAP {
            Some(Self::Map)
        } else {
            None
        }
    }
}

impl core::fmt::Display for RecordKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            RecordKind::UnindexedSet => write!(f, "{}", Self::UNINDEXED_SET),
            RecordKind::IndexedSet => write!(f, "{}", Self::INDEXED_SET),
            RecordKind::Map => write!(f, "{}", Self::MAP),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum MapKind {
    Set,
    Map,
}

impl MapKind {
    const SET: &'static str = "set";
    const MAP: &'static str = "map";

    fn decode(index_str: &str) -> Option<Self> {
        if index_str == Self::SET {
            Some(Self::Set)
        } else if index_str == Self::MAP {
            Some(Self::Map)
        } else {
            None
        }
    }
}

impl core::fmt::Display for MapKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            MapKind::Set => write!(f, "{}", Self::SET),
            MapKind::Map => write!(f, "{}", Self::MAP),
        }
    }
}
