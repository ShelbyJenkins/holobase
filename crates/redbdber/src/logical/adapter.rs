use super::CodecError;
use core::{cmp::Ordering, marker::PhantomData};

/// A validated logical type name: non-empty, `[a-z0-9-]` only.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct LogicalTypeName(&'static str);

impl LogicalTypeName {
    pub const fn new(name: &'static str) -> Self {
        let bytes = name.as_bytes();

        assert!(!bytes.is_empty(), "logical type name must be non-empty");

        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            let ok = matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-');
            assert!(ok, "logical type name must be lowercase [a-z0-9-]");
            i += 1;
        }

        Self(name)
    }

    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}

impl core::fmt::Display for LogicalTypeName {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.0)
    }
}

pub(crate) mod sealed {
    pub trait SealedValue {}
    pub trait SealedKey {}
}

/// What a table column is parameterised over.
///
/// `Input` is the caller-facing type (what you pass to `insert`/`get`): the bare
/// payload, never the [`Encoded`] tag.
pub trait LogicalValue: sealed::SealedValue + 'static {
    type Input: ?Sized + 'static;
    type Owned: 'static;
    type View<'a>: 'a
    where
        Self: 'a;
    type Bytes<'a>: AsRef<[u8]> + 'a
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError>;

    #[track_caller]
    fn bytes_or_panic(value: &Self::Input) -> Self::Bytes<'_> {
        match Self::bytes(value) {
            Ok(bytes) => bytes,
            Err(error) => panic!("{error}"),
        }
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError>;

    #[track_caller]
    fn view_or_panic(bytes: &[u8]) -> Self::View<'_> {
        match Self::view(bytes) {
            Ok(view) => view,
            Err(error) => panic!("{error}"),
        }
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError>;

    #[track_caller]
    fn to_owned_or_panic(view: Self::View<'_>) -> Self::Owned {
        match Self::to_owned(view) {
            Ok(owned) => owned,
            Err(error) => panic!("{error}"),
        }
    }
}

/// A column whose stored bytes are totally ordered, usable as a redb key.
pub trait LogicalKey: LogicalValue + sealed::SealedKey {
    fn compare(data1: &[u8], data2: &[u8]) -> Ordering;
}

/// redb sees every logical column as opaque bytes; the spec does the rest.
#[doc(hidden)]
pub struct LogicalValueBytes<S: LogicalValue + ?Sized>(PhantomData<fn() -> *const S>);

impl<S: LogicalValue + ?Sized> core::fmt::Debug for LogicalValueBytes<S> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("LogicalValueBytes")
    }
}

impl<S: LogicalValue + ?Sized> ::redb::Value for LogicalValueBytes<S> {
    type SelfType<'a>
        = &'a [u8]
    where
        Self: 'a;
    type AsBytes<'a>
        = &'a [u8]
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        S::fixed_width()
    }

    fn from_bytes<'a>(data: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        data
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        *value
    }

    fn type_name() -> ::redb::TypeName {
        const NAME: LogicalTypeName = LogicalTypeName::new("logical-bytes");
        ::redb::TypeName::new(NAME.as_str())
    }
}

// `redb::Key: redb::Value` is satisfied because `LogicalKey: LogicalValue`.
impl<S: LogicalKey + ?Sized> ::redb::Key for LogicalValueBytes<S> {
    fn compare(data1: &[u8], data2: &[u8]) -> Ordering {
        S::compare(data1, data2)
    }
}

/// Typed, lazy read access over a stored value's bytes.
pub struct LogicalAccess<'a, S: LogicalValue + ?Sized> {
    guard: ::redb::AccessGuard<'a, LogicalValueBytes<S>>,
}

impl<'a, S: LogicalValue + ?Sized> LogicalAccess<'a, S> {
    pub fn new(guard: ::redb::AccessGuard<'a, LogicalValueBytes<S>>) -> Self {
        Self { guard }
    }

    pub fn view(&self) -> Result<S::View<'_>, CodecError> {
        S::view(self.guard.value())
    }

    #[track_caller]
    pub fn view_or_panic(&self) -> S::View<'_> {
        S::view_or_panic(self.guard.value())
    }

    pub fn to_owned(&self) -> Result<S::Owned, CodecError> {
        S::to_owned(self.view()?)
    }

    #[track_caller]
    pub fn to_owned_or_panic(&self) -> S::Owned {
        S::to_owned_or_panic(self.view_or_panic())
    }
}
