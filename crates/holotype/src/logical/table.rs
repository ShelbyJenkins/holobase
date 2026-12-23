//! Holotype - Record tables and indexes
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
    MapKind, RecordIdentifier, RecordKind,
    identity::{Ident, SchemaIdentity},
    logical::Sealed,
    schema::__private::{FieldSchema, FieldValue, FieldsSchema},
};
use ::redb::{ReadableMultimapTable, ReadableTable};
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
    const KEY_SCHEMA_ID: &'static str;
    const RECORD_SCHEMA_ID: &'static str;

    /// Returns the physical name of the primary record table.
    fn physical_name() -> String {
        format!("<{}>record:{}", Self::ID.encode(), RecordKind::UnindexedSet)
    }

    /// Opens the primary record table for guarded reads.
    fn open(self, read: &::redb::ReadTransaction) -> Result<RecordReader<Self>, TableErr> {
        RecordReader::open(read)
    }
}

/// A record table without indexes, so its row is all a write has to change.
pub trait UnindexedRecordTable: RecordTable {
    /// Opens the primary record table for writes, creating it if it is missing.
    fn open_write(
        self,
        write: &::redb::WriteTransaction,
    ) -> Result<RecordWriter<'_, Self>, TableErr> {
        RecordWriter::open(write)
    }
}

pub trait IndexedRecordTable: RecordTable {
    /// The record's declared indexes.
    ///
    /// A slice rather than a nested tuple lets the physical manifest be
    /// derived by walking it. Each entry is checked against the record's field
    /// declarations when constructed.
    const INDEXES: &'static [IndexSpec<Self::Record>];

    /// Returns the physical name of an indexed record table.
    fn indexed_physical_name() -> String {
        // Sorted, so declaring the indexes in another order keeps the same name.
        let mut indexes: Vec<_> = Self::INDEXES.iter().collect();
        indexes.sort_by_key(|index| index.name);
        debug_assert!(
            indexes.windows(2).all(|pair| pair[0].name != pair[1].name),
            "declared indexes must not repeat a field"
        );

        let indexes = indexes
            .iter()
            .map(|index| format!("{}:{}", index.name.encode(), index.kind))
            .collect::<Vec<_>>()
            .join(",");

        format!(
            "<{}>record:{}:[{}]",
            Self::ID.encode(),
            RecordKind::IndexedSet,
            indexes
        )
    }
}

/// Supplies the materialized schema id for one declared index field.
#[doc(hidden)]
pub trait IndexSchemaIdentity<Name>: RecordTable
where
    Name: tstr::IsTStr + ?Sized,
    Self::Record: FieldSchema<Name>,
{
    const SCHEMA_ID: &'static str;
}

/// Selects a table's materialized primary-key identity.
#[doc(hidden)]
pub struct TableKeyIdentity<T>(PhantomData<fn() -> T>);

impl<T: RecordTable> SchemaIdentity<T::Key> for TableKeyIdentity<T> {
    const REDB_TYPE_NAME: &'static str = T::KEY_SCHEMA_ID;
}

/// Selects a table's materialized record identity.
#[doc(hidden)]
pub struct TableRecordIdentity<T>(PhantomData<fn() -> T>);

impl<T: RecordTable> SchemaIdentity<T::Record> for TableRecordIdentity<T> {
    const REDB_TYPE_NAME: &'static str = T::RECORD_SCHEMA_ID;
}

/// Selects a table's materialized identity for one indexed field.
#[doc(hidden)]
pub struct TableIndexIdentity<T, Name: ?Sized>(PhantomData<fn() -> (*const T, *const Name)>);

impl<T, Name> SchemaIdentity<IndexedValue<T, Name>> for TableIndexIdentity<T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
{
    const REDB_TYPE_NAME: &'static str = <T as IndexSchemaIdentity<Name>>::SCHEMA_ID;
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
    #[error("the key already has a record")]
    KeyExists,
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
    table: ::redb::ReadOnlyTable<
        ValueBytes<T::Key, TableKeyIdentity<T>>,
        ValueBytes<T::Record, TableRecordIdentity<T>>,
    >,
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
    ) -> Result<Option<StorableAccess<'_, T::Record, TableRecordIdentity<T>>>, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let entry = self
            .table
            .get(key.as_ref())
            .map_err(|error| TableErr::backend("record get", error))?;

        Ok(entry.map(StorableAccess::new))
    }
}

/// A primary record table opened for writes.
pub struct RecordWriter<'write, T: RecordTable> {
    table: ::redb::Table<
        'write,
        ValueBytes<T::Key, TableKeyIdentity<T>>,
        ValueBytes<T::Record, TableRecordIdentity<T>>,
    >,
}

impl<'write, T: RecordTable> RecordWriter<'write, T> {
    fn open(write: &'write ::redb::WriteTransaction) -> Result<Self, TableErr> {
        let physical_name = T::physical_name();
        let definition = ::redb::TableDefinition::new(&physical_name);
        let table = write
            .open_table(definition)
            .map_err(|error| TableErr::backend("record open", error))?;

        Ok(Self { table })
    }

    /// Stores a new record. Fails if the key already has one.
    pub fn insert(
        &mut self,
        key: &<T::Key as Storable>::Input,
        record: &<T::Record as Storable>::Input,
    ) -> Result<(), TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let record = ValueBytes::<T::Record, TableRecordIdentity<T>>::encode(record)?;
        // The write below can also replace the payload fields of a taken key.
        // Other keys skip this lookup, which makes a new row about a third slower.
        if T::Key::SCHEMA.has_payload_field()
            && self
                .table
                .get(key.as_ref())
                .map_err(|error| TableErr::backend("record insert", error))?
                .is_some()
        {
            return Err(TableErr::KeyExists);
        }

        let old = self
            .table
            .insert(key.as_ref(), record.as_ref())
            .map_err(|error| TableErr::backend("record insert", error))?
            .map(|old| old.value().to_vec());
        let Some(old) = old else {
            return Ok(());
        };

        // The key was taken, so its record goes back.
        self.table
            .insert(key.as_ref(), old.as_slice())
            .map_err(|error| TableErr::backend("record insert", error))?;

        Err(TableErr::KeyExists)
    }

    /// Replaces a key's record. Stores nothing and returns `false` if it has none.
    pub fn replace(
        &mut self,
        key: &<T::Key as Storable>::Input,
        record: &<T::Record as Storable>::Input,
    ) -> Result<bool, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let record = ValueBytes::<T::Record, TableRecordIdentity<T>>::encode(record)?;
        let Some(mut current) = self
            .table
            .get_mut(key.as_ref())
            .map_err(|error| TableErr::backend("record replace", error))?
        else {
            return Ok(false);
        };

        current
            .insert(record.as_ref())
            .map_err(|error| TableErr::backend("record replace", error))?;

        Ok(true)
    }

    /// Removes a key's record and returns it, or `None` if it has none.
    pub fn remove(
        &mut self,
        key: &<T::Key as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Record, TableRecordIdentity<T>>>, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let old = self
            .table
            .remove(key.as_ref())
            .map_err(|error| TableErr::backend("record remove", error))?;

        Ok(old.map(StorableAccess::new))
    }
}

/// A unique index over `T`'s field named `Name`.
pub struct Index<T, Name>
where
    T: IndexSchemaIdentity<Name>,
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
    T: IndexSchemaIdentity<Name>,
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
        format!(
            "<{}>index:{}:{}",
            self.record.encode(),
            self.name().encode(),
            MapKind::Set
        )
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
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    table: ::redb::ReadOnlyTable<
        ValueBytes<IndexedValue<T, Name>, TableIndexIdentity<T, Name>>,
        ValueBytes<T::Key, TableKeyIdentity<T>>,
    >,
    field: PhantomData<fn() -> *const Name>,
}

impl<T, Name> IndexReader<T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    /// Looks up a primary key without decoding the stored value.
    pub fn get(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Key, TableKeyIdentity<T>>>, QueryErr> {
        let key = ValueBytes::<IndexedValue<T, Name>, TableIndexIdentity<T, Name>>::encode(key)?;
        let entry = self
            .table
            .get(key.as_ref())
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
    T: IndexSchemaIdentity<Name>,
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
    T: IndexSchemaIdentity<Name>,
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
        format!(
            "<{}>index:{}:{}",
            self.record.encode(),
            self.name().encode(),
            MapKind::Map
        )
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
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    table: ::redb::ReadOnlyMultimapTable<
        ValueBytes<IndexedValue<T, Name>, TableIndexIdentity<T, Name>>,
        ValueBytes<T::Key, TableKeyIdentity<T>>,
    >,
    field: PhantomData<fn() -> *const Name>,
}

impl<T, Name> MultimapIndexReader<T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    /// Returns a lazy iterator over matching primary-key members.
    pub fn get(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<MultimapValues<'_, T::Key, TableKeyIdentity<T>>, QueryErr> {
        let key = ValueBytes::<IndexedValue<T, Name>, TableIndexIdentity<T, Name>>::encode(key)?;
        let members = self
            .table
            .get(key.as_ref())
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
pub struct MultimapValues<'reader, S: Orderable, I: SchemaIdentity<S>> {
    members: ::redb::MultimapValue<'reader, ValueBytes<S, I>>,
}

impl<'reader, S: Orderable, I: SchemaIdentity<S>> Iterator for MultimapValues<'reader, S, I> {
    type Item = Result<KeyAccess<'reader, S, I>, QueryErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.members.next().map(|member| {
            member
                .map(KeyAccess::new)
                .map_err(|error| QueryErr::backend("index member", error))
        })
    }
}

impl<S: Orderable, I: SchemaIdentity<S>> DoubleEndedIterator for MultimapValues<'_, S, I> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.members.next_back().map(|member| {
            member
                .map(KeyAccess::new)
                .map_err(|error| QueryErr::backend("index member", error))
        })
    }
}
