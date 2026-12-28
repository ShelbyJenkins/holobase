use super::*;
use crate::identity::SchemaIdentity;
use core::{
    any::TypeId,
    ops::{Bound, RangeBounds},
};
use std::borrow::Cow;

/// The redb type of a column that stores an `S`. redb only sees bytes, which
/// [`Storable`] encodes and decodes.
///
/// A wrapper is needed because Rust does not allow `redb::Value` to be implemented for
/// every `S: Storable`.
pub(crate) struct ValueBytes<S: Storable + ?Sized, I: SchemaIdentity<S>>(
    PhantomData<fn() -> (*const S, *const I)>,
);

impl<S: Storable + ?Sized, I: SchemaIdentity<S>> ValueBytes<S, I> {
    pub(crate) fn encode(value: &S::Input) -> Result<impl AsRef<[u8]> + '_, CodecErr> {
        let bytes = S::input_bytes(value)?;
        if let Some(width) = S::FIXED_WIDTH {
            assert_eq!(
                bytes.as_ref().len(),
                width,
                "a value must have its type's width"
            );
        }

        Ok(bytes)
    }
}

impl<S: Orderable, I: SchemaIdentity<S>> ValueBytes<S, I> {
    /// Stores a row unless its key is taken. Returns whether it did.
    pub(crate) fn insert_new<V: Storable, J: SchemaIdentity<V>>(
        table: &mut ::redb::Table<'_, Self, ValueBytes<V, J>>,
        key: &[u8],
        value: &[u8],
    ) -> Result<bool, ::redb::StorageError> {
        let old = table.insert(key, value)?.map(|old| old.value().to_vec());
        let Some(old) = old else {
            return Ok(true);
        };

        // The key was taken, so its value goes back.
        table.insert(key, old.as_slice())?;

        Ok(false)
    }

    /// Encodes the ends of a range of keys and passes them to `read`.
    pub(crate) fn with_range<R>(
        keys: impl RangeBounds<S::Input>,
        read: impl FnOnce((Bound<&[u8]>, Bound<&[u8]>)) -> R,
    ) -> Result<R, CodecErr> {
        let encode = |end| {
            Ok::<_, CodecErr>(match end {
                Bound::Included(key) => Bound::Included(Self::encode(key)?),
                Bound::Excluded(key) => Bound::Excluded(Self::encode(key)?),
                Bound::Unbounded => Bound::Unbounded,
            })
        };
        let start = encode(keys.start_bound())?;
        let end = encode(keys.end_bound())?;

        Ok(read((
            start.as_ref().map(AsRef::as_ref),
            end.as_ref().map(AsRef::as_ref),
        )))
    }
}

impl<S: Storable + ?Sized, I: SchemaIdentity<S>> core::fmt::Debug for ValueBytes<S, I> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ValueBytes")
    }
}

impl<S: Storable + ?Sized, I: SchemaIdentity<S>> ::redb::Value for ValueBytes<S, I> {
    type SelfType<'a>
        = &'a [u8]
    where
        Self: 'a;
    type AsBytes<'a>
        = &'a [u8]
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        S::FIXED_WIDTH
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
        // The id arrives already rendered and already checked: every shape
        // validates its own tokens while building its const, so a type that
        // reaches redb has passed the grammar at `cargo check` rather than at
        // the first table open.
        ::redb::TypeName::new(I::REDB_TYPE_NAME)
    }
}

// redb keys ordinary-table keys, multimap keys, and multimap members through
// this impl.
impl<S: Orderable, I: SchemaIdentity<S>> ::redb::Key for ValueBytes<S, I> {
    fn compare(left: &[u8], right: &[u8]) -> ::core::cmp::Ordering {
        S::cmp_key(left, right)
    }

    fn separator<'a>(left: &'a [u8], right: &'a [u8]) -> Cow<'a, [u8]> {
        // Vec<u8> sorts bytewise and every prefix is a valid key.
        if TypeId::of::<S>() == TypeId::of::<Vec<u8>>() {
            <&[u8] as ::redb::Key>::separator(left, right)
        } else {
            Cow::Borrowed(left)
        }
    }
}

/// A stored record, not decoded yet.
pub struct StorableAccess<'guard, S: Storable + ?Sized, I: SchemaIdentity<S>> {
    guard: ::redb::AccessGuard<'guard, ValueBytes<S, I>>,
}

impl<'guard, S: Storable + ?Sized, I: SchemaIdentity<S>> StorableAccess<'guard, S, I> {
    pub(crate) fn new(guard: ::redb::AccessGuard<'guard, ValueBytes<S, I>>) -> Self {
        Self { guard }
    }

    /// Reads the record. Its view has a function for each field, which checks only that
    /// field. Panics on malformed bytes.
    pub fn view(&self) -> S::View<'_> {
        S::view(self.guard.value())
    }

    /// Decodes an owned copy. Panics on malformed bytes.
    pub fn to_owned(&self) -> S::Owned {
        S::to_owned(self.view())
    }
}

/// A stored key, not decoded yet.
pub struct KeyAccess<'guard, S: Storable + ?Sized, I: SchemaIdentity<S>> {
    guard: ::redb::AccessGuard<'guard, ValueBytes<S, I>>,
}

impl<'guard, S: Storable + ?Sized, I: SchemaIdentity<S>> KeyAccess<'guard, S, I> {
    pub(crate) fn new(guard: ::redb::AccessGuard<'guard, ValueBytes<S, I>>) -> Self {
        Self { guard }
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        self.guard.value()
    }

    /// Reads the key. The view of a struct has a function for each field, which checks
    /// only that field. Panics on malformed bytes.
    pub fn view(&self) -> S::View<'_> {
        S::view(self.guard.value())
    }

    /// Decodes an owned copy. Panics on malformed bytes.
    pub fn to_owned(&self) -> S::Owned {
        S::to_owned(self.view())
    }
}
