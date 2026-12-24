use super::*;
use crate::identity::SchemaIdentity;
use core::ops::{Bound, RangeBounds};

/// redb sees every storable column as opaque bytes; the [`Storable`] impl
/// does the rest.
///
/// Its redb type name contains one [schema id](crate::schema) for every column role. Payload
/// markers and non-default ordering metadata participate in that identity,
/// while payload values remain ordinary encoded record data and are skipped
/// only by generated comparison.
///
/// This wrapper exists because a `Storable` type cannot implement
/// `redb::Value` directly (foreign trait, bare type parameter — orphan rule;
/// and redb already implements `Value` for the native types). It also keeps
/// redb's infallible, eager `from_bytes` a no-op so that all real decoding
/// happens in the logical layer, where errors have somewhere to go.
pub(crate) struct ValueBytes<S: Storable + ?Sized, I: SchemaIdentity<S>>(
    PhantomData<fn() -> (*const S, *const I)>,
);

impl<S: Storable + ?Sized, I: SchemaIdentity<S>> ValueBytes<S, I> {
    pub(crate) fn encode<'a>(value: &'a S::Input) -> Result<S::Bytes<'a>, CodecErr> {
        let bytes = S::bytes(value)?;

        if let Some(expected_width) = S::fixed_width() {
            let actual_width = bytes.as_ref().len();
            if actual_width != expected_width {
                return Err(CodecErr::new(
                    CodecPhase::Bytes,
                    format!(
                        "encoded byte length {actual_width} does not match fixed width \
                         {expected_width}"
                    ),
                ));
            }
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
        // The write below can also replace the payload fields of a taken key.
        // Other keys skip this lookup, which makes a new row about a third slower.
        if S::SCHEMA.has_payload_field() && ::redb::ReadableTable::get(table, key)?.is_some() {
            return Ok(false);
        }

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

        // redb compares the two ends.
        CodecErr::catch(|| {
            read((
                start.as_ref().map(AsRef::as_ref),
                end.as_ref().map(AsRef::as_ref),
            ))
        })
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
        // The id arrives already rendered and already checked: every shape
        // validates its own tokens while building its const, so a type that
        // reaches redb has passed the grammar at `cargo check` rather than at
        // the first table open.
        ::redb::TypeName::new(I::REDB_TYPE_NAME)
    }
}

// Only an ordered root reaches a redb key position. redb keys ordinary-table
// keys, multimap keys, and multimap members through this impl, so restricting
// it is what makes an unordered column unrepresentable rather than silently
// collapsed to one entry.
impl<S: Orderable, I: SchemaIdentity<S>> ::redb::Key for ValueBytes<S, I> {
    fn compare(left: &[u8], right: &[u8]) -> ::core::cmp::Ordering {
        const {
            assert_ordered::<S>();
        }

        S::cmp_key(left, right)
    }
}

/// Guarded access to bytes read from a redb value position.
pub struct StorableAccess<'guard, S: Storable + ?Sized, I: SchemaIdentity<S>> {
    guard: ::redb::AccessGuard<'guard, ValueBytes<S, I>>,
}

impl<'guard, S: Storable + ?Sized, I: SchemaIdentity<S>> StorableAccess<'guard, S, I> {
    pub(crate) fn new(guard: ::redb::AccessGuard<'guard, ValueBytes<S, I>>) -> Self {
        Self { guard }
    }

    /// Decodes a view borrowing this access.
    pub fn view(&self) -> Result<S::View<'_>, CodecErr> {
        S::view(CodecErr::catch(|| self.guard.value())?)
    }

    /// Decodes a view borrowing this access, panicking on malformed bytes.
    #[track_caller]
    pub fn view_or_panic(&self) -> S::View<'_> {
        S::view_or_panic(self.guard.value())
    }

    /// Reconstructs an owned value from the guarded bytes.
    pub fn to_owned(&self) -> Result<S::Owned, CodecErr> {
        S::to_owned(self.view()?)
    }

    /// Reconstructs an owned value, panicking on malformed bytes.
    #[track_caller]
    pub fn to_owned_or_panic(&self) -> S::Owned {
        S::to_owned_or_panic(self.view_or_panic())
    }
}

/// Guarded access to bytes read from an ordered key or multimap-member position.
///
/// These bytes are a persisted representative of values that compare equal,
/// not necessarily a canonical encoding of that comparison class.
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

    /// Decodes a view borrowing this access.
    pub fn view(&self) -> Result<S::View<'_>, CodecErr> {
        S::view(CodecErr::catch(|| self.guard.value())?)
    }

    /// Decodes a view borrowing this access, panicking on malformed bytes.
    #[track_caller]
    pub fn view_or_panic(&self) -> S::View<'_> {
        S::view_or_panic(self.guard.value())
    }

    /// Reconstructs an owned value from the guarded bytes.
    pub fn to_owned(&self) -> Result<S::Owned, CodecErr> {
        S::to_owned(self.view()?)
    }

    /// Reconstructs an owned value, panicking on malformed bytes.
    #[track_caller]
    pub fn to_owned_or_panic(&self) -> S::Owned {
        S::to_owned_or_panic(self.view_or_panic())
    }
}
