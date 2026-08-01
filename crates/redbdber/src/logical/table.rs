//! RedbDber - Record tables and indexes
//! =====================================
//!
//! Defines record table contracts, index declarations, guarded readers, and
//! logical-to-redb query adapters.

use super::{
    CodecErr,
    orderable::Orderable,
    redb::{KeyAccess, StorableAccess, ValueBytes},
    storable::Storable,
};
use crate::{
    MapKind, RecordIdentifier,
    identity::Ident,
    logical::Sealed,
    schema::__private::{FieldSchema, FieldValue, FieldsSchema},
};
use core::marker::PhantomData;

type IndexedValue<T, Name> = FieldValue<<T as RecordTable>::Record, Name>;

pub trait RecordTable: Sealed + Copy + 'static {
    /// The primary key.
    ///
    /// A key is compared, so it must be [`Orderable`]. The record is not: an
    /// ordinary table's value is stored and returned but never compared, so a
    /// record with nothing to compare is a legal value here.
    type Key: Orderable;
    type Record: Storable + FieldsSchema;

    const ID: RecordIdentifier<'static>;

    /// Returns the physical name of the primary record table.
    fn physical_name() -> String {
        todo!()
    }

    /// Opens the primary record table for guarded reads.
    fn open(self, read: &::redb::ReadTransaction) -> Result<RecordReader<Self>, TableErr> {
        RecordReader::open(read)
    }
}

pub trait IndexedRecordTable: RecordTable {
    /// The record's declared indexes.
    ///
    /// A slice rather than a nested tuple lets the physical manifest be
    /// derived by walking it. Each entry is checked against the record's field
    /// declarations when constructed.
    const INDEXES: &'static [IndexSpec<Self::Record>];
}

/// One declared index, with its independently storable field type erased.
pub struct IndexSpec<Record: ?Sized> {
    name: Ident<'static>,
    kind: MapKind,
    record: PhantomData<fn(&Record)>,
}

impl<Record: ?Sized> IndexSpec<Record> {
    /// Declares a unique index over the field named `Name`.
    ///
    /// The indexed field becomes the index table's key, so its value type must
    /// be [`Orderable`]. That is a property of the field's type, not of its role
    /// in the record: a payload field is excluded from the record's own
    /// comparison but still indexable.
    pub const fn unique<Name>() -> Self
    where
        Record: FieldSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
        FieldValue<Record, Name>: Orderable,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            kind: MapKind::Set,
            record: PhantomData,
        }
    }

    /// Declares a non-unique index over the field named `Name`.
    ///
    /// The indexed field is the multimap's key and the primary key is its
    /// member, so both are compared and both must be [`Orderable`].
    pub const fn multi<Name>() -> Self
    where
        Record: FieldSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
        FieldValue<Record, Name>: Orderable,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            kind: MapKind::Map,
            record: PhantomData,
        }
    }
}

/// A primary-table operation failure.
#[derive(Debug, thiserror::Error)]
pub enum TableErr {
    #[error(transparent)]
    Codec(#[from] CodecErr),
    #[error("table operation {operation} failed: {message}")]
    Backend {
        operation: &'static str,
        message: String,
    },
}

impl TableErr {
    fn backend(operation: &'static str, error: impl core::fmt::Display) -> Self {
        Self::Backend {
            operation,
            message: error.to_string(),
        }
    }
}

/// An index operation failure.
#[derive(Debug, thiserror::Error)]
pub enum QueryErr {
    #[error(transparent)]
    Codec(#[from] CodecErr),
    #[error("index operation {operation} failed: {message}")]
    Backend {
        operation: &'static str,
        message: String,
    },
}

impl QueryErr {
    fn backend(operation: &'static str, error: impl core::fmt::Display) -> Self {
        Self::Backend {
            operation,
            message: error.to_string(),
        }
    }
}

/// An opened primary record table.
pub struct RecordReader<T: RecordTable> {
    table: ::redb::ReadOnlyTable<ValueBytes<T::Key>, ValueBytes<T::Record>>,
}

impl<T: RecordTable> RecordReader<T> {
    fn open(read: &::redb::ReadTransaction) -> Result<Self, TableErr> {
        let physical_name = T::physical_name();
        let definition = ::redb::TableDefinition::new(&physical_name);
        let table = read
            .open_table(definition)
            .map_err(|error| TableErr::backend("record open", error))?;

        Ok(Self { table })
    }

    /// Looks up a record without decoding its stored value.
    pub fn get(
        &self,
        key: &<T::Key as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Record>>, TableErr> {
        let key = ValueBytes::<T::Key>::encode(key)?;
        let entry = <::redb::ReadOnlyTable<_, _> as ::redb::ReadableTable<_, _>>::get(
            &self.table,
            key.as_ref(),
        )
        .map_err(|error| TableErr::backend("record get", error))?;

        Ok(entry.map(StorableAccess::new))
    }
}

/// A unique index over `T`'s field named `Name`.
pub struct Index<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    record: RecordIdentifier<'static>,
    table: PhantomData<fn() -> *const T>,
    field: PhantomData<fn() -> *const Name>,
}

impl<T, Name> Index<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    pub const fn new() -> Self {
        Self {
            record: T::ID,
            table: PhantomData,
            field: PhantomData,
        }
    }

    /// Returns the persistent name of this index's field.
    pub const fn name(&self) -> Ident<'static> {
        Ident::from_type_name::<Name>()
    }

    /// Returns the physical redb table name backing this index.
    pub fn physical_name(&self) -> String {
        todo!()
    }

    /// Opens the index once for guarded, repeated lookups.
    pub fn open(&self, read: &::redb::ReadTransaction) -> Result<IndexReader<T, Name>, QueryErr> {
        let physical_name = self.physical_name();
        let definition = ::redb::TableDefinition::new(&physical_name);
        let table = read
            .open_table(definition)
            .map_err(|error| QueryErr::backend("index open", error))?;

        Ok(IndexReader {
            table,
            field: PhantomData,
        })
    }

    /// Opens the index and reconstructs one primary key immediately.
    pub fn get_owned(
        &self,
        read: &::redb::ReadTransaction,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<<T::Key as Storable>::Owned>, QueryErr> {
        self.open(read)?.get_owned(key)
    }
}

/// An opened unique index from field values to primary keys.
pub struct IndexReader<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    table: ::redb::ReadOnlyTable<ValueBytes<IndexedValue<T, Name>>, ValueBytes<T::Key>>,
    field: PhantomData<fn() -> *const Name>,
}

impl<T, Name> IndexReader<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    /// Looks up a primary key without decoding the stored value.
    pub fn get(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Key>>, QueryErr> {
        let key = ValueBytes::<IndexedValue<T, Name>>::encode(key)?;
        let entry = <::redb::ReadOnlyTable<_, _> as ::redb::ReadableTable<_, _>>::get(
            &self.table,
            key.as_ref(),
        )
        .map_err(|error| QueryErr::backend("index get", error))?;

        Ok(entry.map(StorableAccess::new))
    }

    /// Reconstructs one primary key immediately.
    pub fn get_owned(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<<T::Key as Storable>::Owned>, QueryErr> {
        self.get(key)?
            .map(|access| access.to_owned().map_err(QueryErr::from))
            .transpose()
    }
}

/// A non-unique index over `T`'s field named `Name`.
pub struct MultimapIndex<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    record: RecordIdentifier<'static>,
    table: PhantomData<fn() -> *const T>,
    field: PhantomData<fn() -> *const Name>,
}

impl<T, Name> MultimapIndex<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    pub const fn new() -> Self {
        Self {
            record: T::ID,
            table: PhantomData,
            field: PhantomData,
        }
    }

    /// Returns the persistent name of this index's field.
    pub const fn name(&self) -> Ident<'static> {
        Ident::from_type_name::<Name>()
    }

    /// Returns the physical redb multimap name backing this index.
    pub fn physical_name(&self) -> String {
        todo!()
    }

    /// Opens the index once for guarded, repeated lookups.
    pub fn open(
        &self,
        read: &::redb::ReadTransaction,
    ) -> Result<MultimapIndexReader<T, Name>, QueryErr> {
        let physical_name = self.physical_name();
        let definition = ::redb::MultimapTableDefinition::new(&physical_name);
        let table = read
            .open_multimap_table(definition)
            .map_err(|error| QueryErr::backend("index open", error))?;

        Ok(MultimapIndexReader {
            table,
            field: PhantomData,
        })
    }

    /// Opens the index and reconstructs all matching primary keys immediately.
    pub fn get_owned(
        &self,
        read: &::redb::ReadTransaction,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Vec<<T::Key as Storable>::Owned>, QueryErr> {
        self.open(read)?.get_owned(key)
    }
}

/// An opened multimap index from field values to primary-key members.
pub struct MultimapIndexReader<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    table: ::redb::ReadOnlyMultimapTable<ValueBytes<IndexedValue<T, Name>>, ValueBytes<T::Key>>,
    field: PhantomData<fn() -> *const Name>,
}

impl<T, Name> MultimapIndexReader<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    /// Returns a lazy iterator over matching primary-key members.
    pub fn get(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<MultimapValues<'_, T::Key>, QueryErr> {
        let key = ValueBytes::<IndexedValue<T, Name>>::encode(key)?;
        let members = <::redb::ReadOnlyMultimapTable<_, _> as ::redb::ReadableMultimapTable<
            _,
            _,
        >>::get(&self.table, key.as_ref())
        .map_err(|error| QueryErr::backend("index get", error))?;

        Ok(MultimapValues { members })
    }

    /// Reconstructs all matching primary keys immediately.
    pub fn get_owned(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Vec<<T::Key as Storable>::Owned>, QueryErr> {
        self.get(key)?
            .map(|member| member?.to_owned().map_err(QueryErr::from))
            .collect()
    }
}

/// A lazy guarded iterator over multimap members.
pub struct MultimapValues<'reader, S: Orderable> {
    members: ::redb::MultimapValue<'reader, ValueBytes<S>>,
}

impl<'reader, S: Orderable> Iterator for MultimapValues<'reader, S> {
    type Item = Result<KeyAccess<'reader, S>, QueryErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.members.next().map(|member| {
            member
                .map(KeyAccess::new)
                .map_err(|error| QueryErr::backend("index member", error))
        })
    }
}

impl<S: Orderable> DoubleEndedIterator for MultimapValues<'_, S> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.members.next_back().map(|member| {
            member
                .map(KeyAccess::new)
                .map_err(|error| QueryErr::backend("index member", error))
        })
    }
}
