// Let macro-emitted `::redbdber::...` paths resolve inside this crate too
// (e.g. in tests), not only in downstream crates.
extern crate self as redbdber;

pub use redbdber_derive::{RkyvAdmitted, redbdber};

pub mod catalog;
pub mod logical;
pub mod record_id;

use record_id::*;

/// Re-exports for macro-emitted code. Not public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::logical::{ArchivedOrd, Schema, SchemaEntry};
    pub use ::rkyv;
}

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
enum MapKind {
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

#[derive(Debug)]
pub enum IndexFieldErr {
    Empty,
    TooLong { max: usize, length: usize },
}

const_format::impl_fmt! {
    impl IndexFieldErr;

    pub const fn const_display_fmt(
        &self,
        formatter: &mut const_format::Formatter<'_>,
    ) -> Result<(), const_format::Error> {
        match self {
            Self::Empty => {
                formatter.write_str("index field must not be empty")
            }
            Self::TooLong { max, length } => const_format::writec!(
                formatter,
                "index field exceeds {} bytes (length: {})",
                *max,
                *length,
            ),
        }
    }
}

impl IndexFieldErr {
    const fn message(&self) -> const_format::StrWriter<[u8; 128]> {
        let mut writer = const_format::StrWriter::new([0; 128]);

        {
            let writer_ref: &mut const_format::StrWriter = &mut writer;
            let mut formatter = writer_ref.make_formatter(const_format::FormattingFlags::NEW);

            const_format::unwrap!(self.const_display_fmt(&mut formatter));
        }

        writer
    }
}

impl core::fmt::Display for IndexFieldErr {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let message = self.message();
        let message: &const_format::StrWriter = &message;
        formatter.write_str(message.as_str())
    }
}

impl core::error::Error for IndexFieldErr {}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct IndexField(pub String);

impl IndexField {
    const MAX_LEN: usize = 128;

    fn decode(field_str: &str) -> Result<Self, IndexFieldErr> {
        Self::validate(field_str)?;
        Ok(Self(field_str.to_owned()))
    }

    const fn validate(field_str: &str) -> Result<(), IndexFieldErr> {
        match field_str.len() {
            0 => return Err(IndexFieldErr::Empty),
            len if len > Self::MAX_LEN => {
                return Err(IndexFieldErr::TooLong {
                    max: Self::MAX_LEN,
                    length: len,
                });
            }
            _ => {}
        }

        Ok(())
    }
}
