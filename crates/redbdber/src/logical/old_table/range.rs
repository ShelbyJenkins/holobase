//! RedbDber - Logical table ranges
//! =================================
//!
//! Provides range-bound encoding and lazy ordinary-table and multimap
//! iteration.

use super::*;

impl<S: Storable + ?Sized> ValueBytes<S> {
    fn encode_bounds<'a, Q, R>(
        range: &'a R,
    ) -> Result<
        (
            core::ops::Bound<S::Bytes<'a>>,
            core::ops::Bound<S::Bytes<'a>>,
        ),
        CodecErr,
    >
    where
        Q: ?Sized + core::borrow::Borrow<S::Input> + 'a,
        R: core::ops::RangeBounds<Q>,
    {
        let start = match <R as core::ops::RangeBounds<Q>>::start_bound(range) {
            core::ops::Bound::Included(key) => core::ops::Bound::Included(Self::encode(
                <Q as core::borrow::Borrow<S::Input>>::borrow(key),
            )?),
            core::ops::Bound::Excluded(key) => core::ops::Bound::Excluded(Self::encode(
                <Q as core::borrow::Borrow<S::Input>>::borrow(key),
            )?),
            core::ops::Bound::Unbounded => core::ops::Bound::Unbounded,
        };
        let end = match <R as core::ops::RangeBounds<Q>>::end_bound(range) {
            core::ops::Bound::Included(key) => core::ops::Bound::Included(Self::encode(
                <Q as core::borrow::Borrow<S::Input>>::borrow(key),
            )?),
            core::ops::Bound::Excluded(key) => core::ops::Bound::Excluded(Self::encode(
                <Q as core::borrow::Borrow<S::Input>>::borrow(key),
            )?),
            core::ops::Bound::Unbounded => core::ops::Bound::Unbounded,
        };

        Ok((start, end))
    }

    fn byte_bound<B: AsRef<[u8]>>(bound: &core::ops::Bound<B>) -> core::ops::Bound<&[u8]> {
        match bound {
            core::ops::Bound::Included(bytes) => core::ops::Bound::Included(bytes.as_ref()),
            core::ops::Bound::Excluded(bytes) => core::ops::Bound::Excluded(bytes.as_ref()),
            core::ops::Bound::Unbounded => core::ops::Bound::Unbounded,
        }
    }
}

/// A lazy ordinary-table range or full-table iterator.
pub struct TableRange<'a, K: Storable + ?Sized, V: Storable + ?Sized> {
    inner: ::redb::Range<'a, ValueBytes<K>, ValueBytes<V>>,
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> TableRange<'a, K, V> {
    fn new(inner: ::redb::Range<'a, ValueBytes<K>, ValueBytes<V>>) -> Self {
        Self { inner }
    }
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> Iterator for TableRange<'a, K, V> {
    type Item = Result<(KeyAccess<'a, K>, StorableAccess<'a, V>), TableErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|entry| {
            entry
                .map(|(key, value)| (KeyAccess::new(key), StorableAccess::new(value)))
                .map_err(|error| TableErr::backend("iterate", error))
        })
    }
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> DoubleEndedIterator for TableRange<'a, K, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(|entry| {
            entry
                .map(|(key, value)| (KeyAccess::new(key), StorableAccess::new(value)))
                .map_err(|error| TableErr::backend("iterate", error))
        })
    }
}

/// A lazy iterator over all ordered values stored for one multimap key.
pub struct MultimapValues<'a, V: Storable + ?Sized> {
    inner: ::redb::MultimapValue<'a, ValueBytes<V>>,
}

impl<'a, V: Storable + ?Sized> MultimapValues<'a, V> {
    pub(super) fn new(inner: ::redb::MultimapValue<'a, ValueBytes<V>>) -> Self {
        Self { inner }
    }
}

impl<'a, V: Storable + ?Sized> Iterator for MultimapValues<'a, V> {
    type Item = Result<KeyAccess<'a, V>, TableErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|value| {
            value
                .map(KeyAccess::new)
                .map_err(|error| TableErr::backend("iterate multimap values", error))
        })
    }
}

impl<'a, V: Storable + ?Sized> DoubleEndedIterator for MultimapValues<'a, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(|value| {
            value
                .map(KeyAccess::new)
                .map_err(|error| TableErr::backend("iterate multimap values", error))
        })
    }
}

/// A lazy multimap range or full-table iterator.
pub struct MultimapRange<'a, K: Storable + ?Sized, V: Storable + ?Sized> {
    inner: ::redb::MultimapRange<'a, ValueBytes<K>, ValueBytes<V>>,
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> MultimapRange<'a, K, V> {
    fn new(inner: ::redb::MultimapRange<'a, ValueBytes<K>, ValueBytes<V>>) -> Self {
        Self { inner }
    }
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> Iterator for MultimapRange<'a, K, V> {
    type Item = Result<(KeyAccess<'a, K>, MultimapValues<'a, V>), TableErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|entry| {
            entry
                .map(|(key, values)| (KeyAccess::new(key), MultimapValues::new(values)))
                .map_err(|error| TableErr::backend("iterate multimap", error))
        })
    }
}

impl<'a, K: Storable + ?Sized, V: Storable + ?Sized> DoubleEndedIterator
    for MultimapRange<'a, K, V>
{
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(|entry| {
            entry
                .map(|(key, values)| (KeyAccess::new(key), MultimapValues::new(values)))
                .map_err(|error| TableErr::backend("iterate multimap", error))
        })
    }
}

impl<'txn, K: Storable + ?Sized, V: Storable + ?Sized> Table<'txn, K, V> {
    pub fn range<Q, R>(&self, range: R) -> Result<TableRange<'_, K, V>, TableErr>
    where
        Q: ?Sized + core::borrow::Borrow<K::Input>,
        R: core::ops::RangeBounds<Q>,
    {
        let (start, end) = ValueBytes::<K>::encode_bounds::<Q, R>(&range)?;
        let start = ValueBytes::<K>::byte_bound(&start);
        let end = ValueBytes::<K>::byte_bound(&end);
        let inner = ::redb::ReadableTable::<ValueBytes<K>, ValueBytes<V>>::range::<
            <ValueBytes<K> as ::redb::Value>::SelfType<'_>,
        >(&self.inner, (start, end))
        .map_err(|error| TableErr::backend("range", error))?;

        Ok(TableRange::new(inner))
    }

    pub fn iter(&self) -> Result<TableRange<'_, K, V>, TableErr> {
        let inner = ::redb::ReadableTable::iter(&self.inner)
            .map_err(|error| TableErr::backend("iterate", error))?;

        Ok(TableRange::new(inner))
    }
}

impl<'txn, K: Storable + ?Sized, V: Storable + ?Sized> MultimapTable<'txn, K, V> {
    pub fn range<Q, R>(&self, range: R) -> Result<MultimapRange<'_, K, V>, TableErr>
    where
        Q: ?Sized + core::borrow::Borrow<K::Input>,
        R: core::ops::RangeBounds<Q>,
    {
        let (start, end) = ValueBytes::<K>::encode_bounds::<Q, R>(&range)?;
        let start = ValueBytes::<K>::byte_bound(&start);
        let end = ValueBytes::<K>::byte_bound(&end);
        let inner = ::redb::ReadableMultimapTable::<ValueBytes<K>, ValueBytes<V>>::range::<
            <ValueBytes<K> as ::redb::Value>::SelfType<'_>,
        >(&self.inner, (start, end))
        .map_err(|error| TableErr::backend("multimap range", error))?;

        Ok(MultimapRange::new(inner))
    }

    pub fn iter(&self) -> Result<MultimapRange<'_, K, V>, TableErr> {
        let inner = ::redb::ReadableMultimapTable::iter(&self.inner)
            .map_err(|error| TableErr::backend("iterate multimap", error))?;

        Ok(MultimapRange::new(inner))
    }
}
