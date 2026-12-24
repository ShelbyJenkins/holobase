//! Holotype - Record tables and indexes
//! =====================================
//!
//! Defines record table contracts, index declarations, guarded readers, and
//! logical-to-redb query adapters.

use super::{
    CodecErr, CodecPhase,
    database::{DatabaseErr, ReadTransaction, WriteTransaction},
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
use ::redb::{
    MultimapTableHandle, ReadableMultimapTable, ReadableTable, ReadableTableMetadata, TableHandle,
};
use core::{cell::OnceCell, marker::PhantomData, ops::RangeBounds};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, OnceLock},
};

type IndexedValue<T, Name> = FieldValue<<T as RecordTable>::Record, Name>;
type IndexKey<T, Name> = ValueBytes<IndexedValue<T, Name>, TableIndexIdentity<T, Name>>;
type RecordKey<T> = ValueBytes<<T as RecordTable>::Key, TableKeyIdentity<T>>;
type RecordValue<T> = ValueBytes<<T as RecordTable>::Record, TableRecordIdentity<T>>;

pub trait RecordTable: Sealed + Copy + 'static {
    /// The primary key.
    ///
    /// A key is compared, so it must be [`Orderable`]. The record is not: an
    /// ordinary table's value is stored and returned but never compared, so a
    /// record with nothing to compare is a legal value here.
    type Key: Orderable;
    type Record: Storable + FieldsSchema;
    /// This table in a read transaction, with a function for each of its indexes.
    type Reader;
    /// This table in a write transaction.
    type Writer<'write>;

    const ID: RecordIdentifier<'static>;
    const KEY_SCHEMA_ID: &'static str;
    const RECORD_SCHEMA_ID: &'static str;

    /// The physical name of the primary record table.
    const PHYSICAL_NAME: &'static str = PhysicalName::unindexed::<Self>().encode();

    /// Opens the primary record table for guarded reads.
    fn open(self, read: &ReadTransaction) -> Result<RecordReader<Self>, TableErr> {
        let records = RecordReader::new(read);
        records.table()?;

        Ok(records)
    }
}

/// A record table without indexes, so its row is all a write has to change.
pub trait UnindexedRecordTable: RecordTable {
    /// This table in the list that a database is opened with.
    const SPEC: TableSpec = TableSpec::unindexed::<Self>();

    /// Opens the primary record table for writes, creating it if it is missing.
    fn open_write(self, write: &WriteTransaction) -> Result<RecordWriter<'_, Self>, TableErr> {
        let records = RecordWriter::new(write);
        records.table()?;

        Ok(records)
    }
}

pub trait IndexedRecordTable: RecordTable {
    /// The record's declared indexes.
    ///
    /// A slice rather than a nested tuple lets the physical manifest be
    /// derived by walking it. Each entry is checked against the record's field
    /// declarations when constructed.
    const INDEXES: &'static [IndexSpec<Self>];

    /// The physical name of an indexed record table.
    const INDEXED_PHYSICAL_NAME: &'static str = PhysicalName::indexed::<Self>().encode();

    /// This table in the list that a database is opened with.
    const SPEC: TableSpec = TableSpec::indexed::<Self>();

    /// Opens the record table and its indexes for writes, creating those that
    /// are missing.
    fn open_write(
        self,
        write: &WriteTransaction,
    ) -> Result<IndexedRecordWriter<'_, Self>, TableErr> {
        let mut table = IndexedRecordWriter::new(write);
        table.records.table()?;
        table.open_indexes()?;

        Ok(table)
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

/// One declared table and its indexes, with their types erased.
pub struct TableSpec {
    pub(crate) id: RecordIdentifier<'static>,
    pub(crate) physical_name: &'static str,
    /// Creates the tables that are missing and compares the types of the others.
    pub(crate) open_write: fn(&::redb::WriteTransaction) -> Result<(), ::redb::TableError>,
    /// Adds the records to the indexes that have no entries yet.
    pub(crate) fill_indexes: fn(&::redb::WriteTransaction) -> Result<(), DatabaseErr>,
}

impl TableSpec {
    const fn unindexed<T: UnindexedRecordTable>() -> Self {
        Self {
            id: T::ID,
            physical_name: T::PHYSICAL_NAME,
            open_write: |write| Self::open_records::<T>(write).map(drop),
            fill_indexes: |_| Ok(()),
        }
    }

    const fn indexed<T: IndexedRecordTable>() -> Self {
        Self {
            id: T::ID,
            physical_name: T::PHYSICAL_NAME,
            open_write: |write| {
                Self::open_records::<T>(write)?;
                for index in T::INDEXES {
                    (index.open_write)(write)?;
                }

                Ok(())
            },
            fill_indexes: |write| {
                let records = Self::open_records::<T>(write).map_err(DatabaseErr::table)?;
                for index in T::INDEXES {
                    (index.open_write)(write)
                        .map_err(DatabaseErr::table)?
                        .fill(&records)?;
                }

                Ok(())
            },
        }
    }

    /// Refuses a list in which two tables have the same name and version.
    #[doc(hidden)]
    pub const fn assert_distinct(tables: &[Self]) {
        let mut left = 0;
        while left < tables.len() {
            let id = &tables[left].id;
            let mut right = left + 1;
            while right < tables.len() {
                if id.const_eq(&tables[right].id) {
                    const_panic::concat_panic!("two listed tables have the name ", id.encode());
                }
                right += 1;
            }
            left += 1;
        }
    }

    fn open_records<T: RecordTable>(
        write: &::redb::WriteTransaction,
    ) -> Result<::redb::Table<'_, RecordKey<T>, RecordValue<T>>, ::redb::TableError> {
        write.open_table(::redb::TableDefinition::new(T::PHYSICAL_NAME))
    }

    /// Whether a stored table is this record table with other indexes, which are
    /// part of its name.
    pub(crate) fn has_other_indexes(&self, stored: &str) -> bool {
        let record = format!("<{}>record:", self.id.encode());

        stored.starts_with(&record) && stored != self.physical_name
    }

    /// Returns a declared index whose table is missing beside the stored record table.
    pub(crate) fn missing_index(&self, stored: &[String]) -> Option<String> {
        if !stored.iter().any(|name| name == self.physical_name) {
            return None;
        }

        // The record table's name lists the declared ones: `[created:map,email:set]`.
        let (_, declared) = self.physical_name.strip_suffix(']')?.split_once('[')?;
        declared
            .split_terminator(',')
            .map(|index| format!("<{}>index:{index}", self.id.encode()))
            .find(|index| !stored.contains(index))
    }

    /// Gives the stored record table its declared name and deletes the indexes that
    /// are not declared.
    pub(crate) fn remove_other_indexes(
        &self,
        write: &::redb::WriteTransaction,
    ) -> Result<(), ::redb::TableError> {
        let prefix = format!("<{}>index:", self.id.encode());
        let is_other = |stored: &str| {
            stored.strip_prefix(&prefix).is_some_and(|index| {
                // The record table's name lists the declared ones: `[created:map,email:set]`.
                let mut declared = self.physical_name.split(['[', ',', ']']);
                declared.all(|declared| declared != index)
            })
        };

        for table in write.list_tables()? {
            if self.has_other_indexes(table.name()) {
                let name = ::redb::TableDefinition::<(), ()>::new(self.physical_name);
                write.rename_table(table, name)?;
            } else if is_other(table.name()) {
                write.delete_table(table)?;
            }
        }
        for table in write.list_multimap_tables()? {
            if is_other(table.name()) {
                write.delete_multimap_table(table)?;
            }
        }

        Ok(())
    }
}

/// One declared index of `T`, with its independently storable field type erased.
pub struct IndexSpec<T: RecordTable> {
    name: Ident<'static>,
    kind: MapKind,
    open_write:
        fn(&::redb::WriteTransaction) -> Result<Box<dyn IndexWriter<T> + '_>, ::redb::TableError>,
}

impl<T: RecordTable> IndexSpec<T> {
    /// Declares a unique index over the field named `Name`.
    ///
    /// The indexed field becomes the index table's key, so its value type must
    /// be [`Orderable`]. That is a property of the field's type, not of its role
    /// in the record: a payload field is excluded from the record's own
    /// comparison but still indexable.
    pub const fn unique<Name>() -> Self
    where
        T: IndexSchemaIdentity<Name>,
        Name: tstr::IsTStr + ?Sized,
        T::Record: FieldSchema<Name>,
        IndexedValue<T, Name>: Orderable,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            kind: MapKind::Set,
            open_write: |write| {
                let definition = ::redb::TableDefinition::new(Index::<T, Name>::PHYSICAL_NAME);
                let table = write.open_table(definition)?;

                Ok(Box::new(IndexTable::<T, Name>::Unique(table)))
            },
        }
    }

    /// Declares a non-unique index over the field named `Name`.
    ///
    /// The indexed field is the multimap's key and the primary key is its
    /// member, so both are compared and both must be [`Orderable`].
    pub const fn multi<Name>() -> Self
    where
        T: IndexSchemaIdentity<Name>,
        Name: tstr::IsTStr + ?Sized,
        T::Record: FieldSchema<Name>,
        IndexedValue<T, Name>: Orderable,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            kind: MapKind::Map,
            open_write: |write| {
                let definition =
                    ::redb::MultimapTableDefinition::new(MultimapIndex::<T, Name>::PHYSICAL_NAME);
                let table = write.open_multimap_table(definition)?;

                Ok(Box::new(IndexTable::<T, Name>::Multi(table)))
            },
        }
    }

    /// Returns the index with the first name after `last`.
    const fn next_by_name(
        indexes: &'static [Self],
        last: Option<Ident<'static>>,
    ) -> Option<&'static Self> {
        let mut next: Option<&'static Self> = None;
        let mut at = 0;
        while at < indexes.len() {
            let index = &indexes[at];
            let is_listed = matches!(last, Some(last) if !last.const_lt(&index.name));
            let is_later = matches!(next, Some(next) if !index.name.const_lt(&next.name));
            if !is_listed && !is_later {
                next = Some(index);
            }

            at += 1;
        }

        next
    }
}

/// A primary-table operation failure.
#[derive(Debug, thiserror::Error)]
pub enum TableErr {
    #[error(transparent)]
    Database(#[from] DatabaseErr),
    #[error(transparent)]
    Codec(#[from] CodecErr),
    #[error("the key already has a record")]
    KeyExists,
    #[error("another record already has this {}", .field.encode())]
    ValueExists { field: Ident<'static> },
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
    Database(#[from] DatabaseErr),
    #[error(transparent)]
    Codec(#[from] CodecErr),
    #[error(transparent)]
    Table(#[from] TableErr),
    #[error("the index lists a key that has no record")]
    RecordMissing,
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

/// A key and its record, neither decoded yet.
pub type RecordRow<'table, T> = (
    KeyAccess<'table, <T as RecordTable>::Key, TableKeyIdentity<T>>,
    StorableAccess<'table, <T as RecordTable>::Record, TableRecordIdentity<T>>,
);

/// A reconstructed key and its record.
pub type OwnedRow<T> = (
    <<T as RecordTable>::Key as Storable>::Owned,
    <<T as RecordTable>::Record as Storable>::Owned,
);

/// A primary record table in a read transaction, opened when it is first used.
pub struct RecordReader<T: RecordTable> {
    read: Arc<::redb::ReadTransaction>,
    table: OnceLock<::redb::ReadOnlyTable<RecordKey<T>, RecordValue<T>>>,
}

impl<T: RecordTable> RecordReader<T> {
    pub fn new(read: &ReadTransaction) -> Self {
        Self {
            read: read.transaction.clone(),
            table: OnceLock::new(),
        }
    }

    fn table(&self) -> Result<&::redb::ReadOnlyTable<RecordKey<T>, RecordValue<T>>, TableErr> {
        if let Some(table) = self.table.get() {
            return Ok(table);
        }

        let definition = ::redb::TableDefinition::new(T::PHYSICAL_NAME);
        let table = self
            .read
            .open_table(definition)
            .map_err(|error| TableErr::backend("record open", error))?;

        Ok(self.table.get_or_init(|| table))
    }

    /// Looks up a record without decoding its stored value.
    pub fn get(
        &self,
        key: &<T::Key as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Record, TableRecordIdentity<T>>>, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let table = self.table()?;
        let entry = CodecErr::catch(|| table.get(key.as_ref()))?
            .map_err(|error| TableErr::backend("record get", error))?;

        Ok(entry.map(StorableAccess::new))
    }

    /// Iterates over the records in a range of keys, in key order. `..` is all of
    /// them.
    pub fn range(
        &self,
        keys: impl RangeBounds<<T::Key as Storable>::Input>,
    ) -> Result<impl DoubleEndedIterator<Item = Result<RecordRow<'_, T>, TableErr>>, TableErr> {
        Self::range_in(self.table()?, keys)
    }

    /// Returns the number of records.
    pub fn len(&self) -> Result<u64, TableErr> {
        self.table()?
            .len()
            .map_err(|error| TableErr::backend("record len", error))
    }

    /// Looks up the record of a key that an index lists.
    fn indexed<'table>(
        &'table self,
        key: KeyAccess<'table, T::Key, TableKeyIdentity<T>>,
    ) -> Result<RecordRow<'table, T>, QueryErr> {
        let table = self.table()?;
        let record = CodecErr::catch(|| table.get(key.bytes()))?
            .map_err(|error| TableErr::backend("record get", error))?
            .ok_or(QueryErr::RecordMissing)?;

        Ok((key, StorableAccess::new(record)))
    }

    /// Reads a range of a record table that is open for reads or for writes.
    fn range_in<'table>(
        table: &'table impl ReadableTable<
            ValueBytes<T::Key, TableKeyIdentity<T>>,
            ValueBytes<T::Record, TableRecordIdentity<T>>,
        >,
        keys: impl RangeBounds<<T::Key as Storable>::Input>,
    ) -> Result<impl DoubleEndedIterator<Item = Result<RecordRow<'table, T>, TableErr>>, TableErr>
    {
        let backend = |error| TableErr::backend("record range", error);
        let rows =
            ValueBytes::<T::Key, TableKeyIdentity<T>>::with_range(keys, |keys| table.range(keys))?
                .map_err(backend)?;

        Ok(Steps::new(rows.map(move |row| {
            let (key, record) = row.map_err(backend)?;

            Ok((KeyAccess::new(key), StorableAccess::new(record)))
        })))
    }
}

/// The rows of a range, or the members of an index entry. A step that panics at
/// damaged data returns an error instead. The first error is the last step, because
/// redb would go on returning errors forever.
struct Steps<Rows> {
    rows: Rows,
    failed: bool,
}

impl<Rows> Steps<Rows> {
    fn new(rows: Rows) -> Self {
        Self {
            rows,
            failed: false,
        }
    }

    #[inline]
    fn step<Row, Error: From<CodecErr>>(
        &mut self,
        step: impl FnOnce(&mut Rows) -> Option<Result<Row, Error>>,
    ) -> Option<Result<Row, Error>> {
        if self.failed {
            return None;
        }

        // `CodecErr::catch` would copy every row once more.
        catch_unwind(AssertUnwindSafe(|| {
            let row = step(&mut self.rows);
            // Checking the row after the call would copy it too.
            if let Some(Err(_)) = row {
                self.failed = true;
            }

            row
        }))
        .unwrap_or_else(|panic| {
            self.failed = true;

            Some(Err(CodecErr::from_panic(panic).into()))
        })
    }
}

impl<Row, Error, Rows> Iterator for Steps<Rows>
where
    Error: From<CodecErr>,
    Rows: Iterator<Item = Result<Row, Error>>,
{
    type Item = Rows::Item;

    fn next(&mut self) -> Option<Self::Item> {
        self.step(Rows::next)
    }
}

impl<Row, Error, Rows> DoubleEndedIterator for Steps<Rows>
where
    Error: From<CodecErr>,
    Rows: DoubleEndedIterator<Item = Result<Row, Error>>,
{
    fn next_back(&mut self) -> Option<Self::Item> {
        self.step(Rows::next_back)
    }
}

/// A primary record table in a write transaction, opened when it is first used.
pub struct RecordWriter<'write, T: RecordTable> {
    write: &'write WriteTransaction,
    table: OnceCell<::redb::Table<'write, RecordKey<T>, RecordValue<T>>>,
}

impl<'write, T: UnindexedRecordTable> RecordWriter<'write, T> {
    pub fn new(write: &'write WriteTransaction) -> Self {
        Self {
            write,
            table: OnceCell::new(),
        }
    }
}

impl<'write, T: RecordTable> RecordWriter<'write, T> {
    fn table(&self) -> Result<&::redb::Table<'write, RecordKey<T>, RecordValue<T>>, TableErr> {
        if let Some(table) = self.table.get() {
            return Ok(table);
        }

        let definition = ::redb::TableDefinition::new(T::PHYSICAL_NAME);
        let table = self
            .write
            .transaction
            .open_table(definition)
            .map_err(|error| TableErr::backend("record open", error))?;

        Ok(self.table.get_or_init(|| table))
    }

    fn table_mut(
        &mut self,
    ) -> Result<&mut ::redb::Table<'write, RecordKey<T>, RecordValue<T>>, TableErr> {
        self.table()?;

        Ok(self.table.get_mut().expect("the table was just opened"))
    }

    /// Looks up a record, with the changes this transaction has made.
    pub fn get(
        &self,
        key: &<T::Key as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Record, TableRecordIdentity<T>>>, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let table = self.table()?;
        let entry = CodecErr::catch(|| table.get(key.as_ref()))?
            .map_err(|error| TableErr::backend("record get", error))?;

        Ok(entry.map(StorableAccess::new))
    }

    /// Iterates over the records in a range of keys, in key order. `..` is all of
    /// them.
    pub fn range(
        &self,
        keys: impl RangeBounds<<T::Key as Storable>::Input>,
    ) -> Result<impl DoubleEndedIterator<Item = Result<RecordRow<'_, T>, TableErr>>, TableErr> {
        RecordReader::range_in(self.table()?, keys)
    }

    /// Returns the number of records.
    pub fn len(&self) -> Result<u64, TableErr> {
        self.table()?
            .len()
            .map_err(|error| TableErr::backend("record len", error))
    }

    /// Stores a new record. Fails if the key already has one.
    pub fn insert(
        &mut self,
        key: &<T::Key as Storable>::Input,
        record: &<T::Record as Storable>::Input,
    ) -> Result<(), TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let record = ValueBytes::<T::Record, TableRecordIdentity<T>>::encode(record)?;
        let write = self.write;
        let table = self.table_mut()?;
        let stored = write
            .attempt(|| ValueBytes::insert_new(table, key.as_ref(), record.as_ref()))?
            .map_err(|error| TableErr::backend("record insert", error))?;

        if stored {
            Ok(())
        } else {
            Err(TableErr::KeyExists)
        }
    }

    /// Replaces a key's record. Stores nothing and returns `false` if it has none.
    pub fn replace(
        &mut self,
        key: &<T::Key as Storable>::Input,
        record: &<T::Record as Storable>::Input,
    ) -> Result<bool, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let record = ValueBytes::<T::Record, TableRecordIdentity<T>>::encode(record)?;

        self.write.attempt(|| {
            let Some(mut current) = self
                .table_mut()?
                .get_mut(key.as_ref())
                .map_err(|error| TableErr::backend("record replace", error))?
            else {
                return Ok(false);
            };

            current
                .insert(record.as_ref())
                .map_err(|error| TableErr::backend("record replace", error))?;

            Ok(true)
        })?
    }

    /// Removes a key's record and returns it, or `None` if it has none.
    pub fn remove(
        &mut self,
        key: &<T::Key as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Record, TableRecordIdentity<T>>>, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let write = self.write;
        let table = self.table_mut()?;
        let old = write
            .attempt(|| table.remove(key.as_ref()))?
            .map_err(|error| TableErr::backend("record remove", error))?;

        Ok(old.map(StorableAccess::new))
    }
}

/// A record table and its indexes in a write transaction, opened when they are
/// first used.
///
/// Every write changes the record and its index entries together, or nothing.
pub struct IndexedRecordWriter<'write, T: IndexedRecordTable> {
    records: RecordWriter<'write, T>,
    /// Empty until the first write.
    indexes: Vec<Box<dyn IndexWriter<T> + 'write>>,
}

impl<'write, T: IndexedRecordTable> IndexedRecordWriter<'write, T> {
    pub fn new(write: &'write WriteTransaction) -> Self {
        Self {
            records: RecordWriter {
                write,
                table: OnceCell::new(),
            },
            indexes: Vec::new(),
        }
    }

    fn open_indexes(&mut self) -> Result<(), TableErr> {
        if self.indexes.is_empty() {
            self.indexes = T::INDEXES
                .iter()
                .map(|index| (index.open_write)(&self.records.write.transaction))
                .collect::<Result<_, _>>()
                .map_err(|error| TableErr::backend("index open", error))?;
        }

        Ok(())
    }

    /// Looks up a record, with the changes this transaction has made.
    pub fn get(
        &self,
        key: &<T::Key as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Record, TableRecordIdentity<T>>>, TableErr> {
        self.records.get(key)
    }

    /// Iterates over the records in a range of keys, in key order. `..` is all of
    /// them.
    pub fn range(
        &self,
        keys: impl RangeBounds<<T::Key as Storable>::Input>,
    ) -> Result<impl DoubleEndedIterator<Item = Result<RecordRow<'_, T>, TableErr>>, TableErr> {
        self.records.range(keys)
    }

    /// Returns the number of records.
    pub fn len(&self) -> Result<u64, TableErr> {
        self.records.len()
    }

    /// Stores a new record. Fails if the key already has one, or if another
    /// record has the value of a unique field.
    pub fn insert(
        &mut self,
        key: &<T::Key as Storable>::Input,
        record: &<T::Record as Storable>::Input,
    ) -> Result<(), TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let record = ValueBytes::<T::Record, TableRecordIdentity<T>>::encode(record)?;
        let new = Self::archived(record.as_ref())?;
        self.open_indexes()?;

        self.records.write.attempt(|| {
            let stored =
                ValueBytes::insert_new(self.records.table_mut()?, key.as_ref(), record.as_ref())
                    .map_err(|error| TableErr::backend("record insert", error))?;
            if !stored {
                return Err(TableErr::KeyExists);
            }
            if let Err(error) =
                Self::update_indexes(&mut self.indexes, key.as_ref(), None, Some(new))
            {
                self.records
                    .table_mut()?
                    .remove(key.as_ref())
                    .map_err(|error| TableErr::backend("record insert", error))?;
                return Err(error);
            }

            Ok(())
        })?
    }

    /// Replaces a key's record. Stores nothing and returns `false` if it has
    /// none. Fails if another record has the value of a unique field.
    pub fn replace(
        &mut self,
        key: &<T::Key as Storable>::Input,
        record: &<T::Record as Storable>::Input,
    ) -> Result<bool, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let record = ValueBytes::<T::Record, TableRecordIdentity<T>>::encode(record)?;
        let new = Self::archived(record.as_ref())?;
        self.open_indexes()?;

        self.records.write.attempt(|| {
            let Some(mut current) = self
                .records
                .table_mut()?
                .get_mut(key.as_ref())
                .map_err(|error| TableErr::backend("record replace", error))?
            else {
                return Ok(false);
            };

            let old = Self::archived(current.value())?;
            Self::update_indexes(&mut self.indexes, key.as_ref(), Some(old), Some(new))?;
            if let Err(error) = current.insert(record.as_ref()) {
                // The indexes have changed, so they go back.
                let old = Self::archived(current.value())?;
                Self::update_indexes(&mut self.indexes, key.as_ref(), Some(new), Some(old))?;
                return Err(TableErr::backend("record replace", error));
            }

            Ok(true)
        })?
    }

    /// Removes a key's record and returns it, or `None` if it has none.
    pub fn remove(
        &mut self,
        key: &<T::Key as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Record, TableRecordIdentity<T>>>, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        self.open_indexes()?;

        self.records.write.attempt(|| {
            let Some(old) = self
                .records
                .table()?
                .get(key.as_ref())
                .map_err(|error| TableErr::backend("record remove", error))?
            else {
                return Ok(None);
            };

            // Read before it is removed, so that a damaged record changes nothing.
            Self::update_indexes(
                &mut self.indexes,
                key.as_ref(),
                Some(Self::archived(old.value())?),
                None,
            )?;
            drop(old);

            let old = self
                .records
                .table_mut()?
                .remove(key.as_ref())
                .map_err(|error| TableErr::backend("record remove", error))?;

            Ok(old.map(StorableAccess::new))
        })?
    }

    fn archived(record: &[u8]) -> Result<&::rkyv::Archived<T::Record>, CodecErr> {
        ::rkyv::access::<::rkyv::Archived<T::Record>, ::rkyv::rancor::Error>(record)
            .map_err(|error| CodecErr::new(CodecPhase::View, error.to_string()))
    }

    /// Moves a key's entry in every index from its old record to its new one.
    fn update_indexes(
        indexes: &mut [Box<dyn IndexWriter<T> + 'write>],
        key: &[u8],
        old: Option<&::rkyv::Archived<T::Record>>,
        new: Option<&::rkyv::Archived<T::Record>>,
    ) -> Result<(), TableErr> {
        for at in 0..indexes.len() {
            if let Err(error) = indexes[at].change(key, old, new) {
                // The indexes before this one have changed, so they go back.
                for index in &mut indexes[..at] {
                    index.change(key, new, old)?;
                }
                return Err(error);
            }
        }

        Ok(())
    }
}

/// A unique index over `T`'s field named `Name`, opened at its first read.
pub struct Index<T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    table: OnceLock<::redb::ReadOnlyTable<IndexKey<T, Name>, RecordKey<T>>>,
}

impl<T, Name> Index<T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    /// The physical redb table name backing this index.
    pub const PHYSICAL_NAME: &'static str = PhysicalName::index::<T, Name>(MapKind::SET).encode();

    pub fn new() -> Self {
        Self {
            table: OnceLock::new(),
        }
    }

    /// Returns the persistent name of this index's field.
    pub const fn name(&self) -> Ident<'static> {
        Ident::from_type_name::<Name>()
    }

    fn table(
        &self,
        read: &::redb::ReadTransaction,
    ) -> Result<&::redb::ReadOnlyTable<IndexKey<T, Name>, RecordKey<T>>, QueryErr> {
        if let Some(table) = self.table.get() {
            return Ok(table);
        }

        let definition = ::redb::TableDefinition::new(Self::PHYSICAL_NAME);
        let table = read
            .open_table(definition)
            .map_err(|error| QueryErr::backend("index open", error))?;

        Ok(self.table.get_or_init(|| table))
    }
}

/// A unique index from field values to records, read through its table.
pub struct IndexReader<'read, T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    index: &'read Index<T, Name>,
    records: &'read RecordReader<T>,
}

impl<'read, T, Name> IndexReader<'read, T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    /// `index` must always be read with the same `records`: once opened, it stays
    /// in their transaction.
    pub fn new(index: &'read Index<T, Name>, records: &'read RecordReader<T>) -> Self {
        Self { index, records }
    }

    /// Looks up a primary key without decoding the stored value.
    pub fn get_key(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<KeyAccess<'read, T::Key, TableKeyIdentity<T>>>, QueryErr> {
        let key = ValueBytes::<IndexedValue<T, Name>, TableIndexIdentity<T, Name>>::encode(key)?;
        let table = self.index.table(&self.records.read)?;
        let entry = CodecErr::catch(|| table.get(key.as_ref()))?
            .map_err(|error| QueryErr::backend("index get", error))?;

        Ok(entry.map(KeyAccess::new))
    }

    /// Looks up a key and its record without decoding them.
    pub fn get(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<RecordRow<'read, T>>, QueryErr> {
        self.get_key(key)?
            .map(|key| self.records.indexed(key))
            .transpose()
    }

    /// Reconstructs one key and its record immediately.
    pub fn get_owned(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<OwnedRow<T>>, QueryErr> {
        self.get(key)?
            .map(|(key, record)| Ok((key.to_owned()?, record.to_owned()?)))
            .transpose()
    }

    /// Iterates over the records in a range of field values, in their order. `..`
    /// is all of them.
    pub fn range<Keys: RangeBounds<<IndexedValue<T, Name> as Storable>::Input>>(
        &self,
        keys: Keys,
    ) -> Result<
        impl DoubleEndedIterator<Item = Result<RecordRow<'read, T>, QueryErr>>
        + use<'read, T, Name, Keys>,
        QueryErr,
    > {
        let backend = |error| QueryErr::backend("index range", error);
        let records = self.records;
        let table = self.index.table(&records.read)?;
        let entries =
            IndexKey::<T, Name>::with_range(keys, |keys| table.range(keys))?.map_err(backend)?;

        let keys = Steps::new(entries.map(move |entry| {
            let (_, key) = entry.map_err(backend)?;

            Ok::<_, QueryErr>(KeyAccess::new(key))
        }));

        // A record that cannot be read does not end the range.
        Ok(keys.map(|key| records.indexed(key?)))
    }
}

/// A non-unique index over `T`'s field named `Name`, opened at its first read.
pub struct MultimapIndex<T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    table: OnceLock<::redb::ReadOnlyMultimapTable<IndexKey<T, Name>, RecordKey<T>>>,
}

impl<T, Name> MultimapIndex<T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    /// The physical redb multimap name backing this index.
    pub const PHYSICAL_NAME: &'static str = PhysicalName::index::<T, Name>(MapKind::MAP).encode();

    pub fn new() -> Self {
        Self {
            table: OnceLock::new(),
        }
    }

    /// Returns the persistent name of this index's field.
    pub const fn name(&self) -> Ident<'static> {
        Ident::from_type_name::<Name>()
    }

    fn table(
        &self,
        read: &::redb::ReadTransaction,
    ) -> Result<&::redb::ReadOnlyMultimapTable<IndexKey<T, Name>, RecordKey<T>>, QueryErr> {
        if let Some(table) = self.table.get() {
            return Ok(table);
        }

        let definition = ::redb::MultimapTableDefinition::new(Self::PHYSICAL_NAME);
        let table = read
            .open_multimap_table(definition)
            .map_err(|error| QueryErr::backend("index open", error))?;

        Ok(self.table.get_or_init(|| table))
    }
}

/// A multimap index from field values to records, read through its table.
pub struct MultimapIndexReader<'read, T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    index: &'read MultimapIndex<T, Name>,
    records: &'read RecordReader<T>,
}

impl<'read, T, Name> MultimapIndexReader<'read, T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    /// `index` must always be read with the same `records`: once opened, it stays
    /// in their transaction.
    pub fn new(index: &'read MultimapIndex<T, Name>, records: &'read RecordReader<T>) -> Self {
        Self { index, records }
    }

    /// Returns a lazy iterator over matching primary-key members.
    pub fn get_keys(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<MultimapValues<'read, T::Key, TableKeyIdentity<T>>, QueryErr> {
        let key = ValueBytes::<IndexedValue<T, Name>, TableIndexIdentity<T, Name>>::encode(key)?;
        let table = self.index.table(&self.records.read)?;
        let members = CodecErr::catch(|| table.get(key.as_ref()))?
            .map_err(|error| QueryErr::backend("index get", error))?;

        Ok(MultimapValues {
            members: Steps::new(members),
        })
    }

    /// Returns a lazy iterator over matching keys and their records.
    pub fn get(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<
        impl DoubleEndedIterator<Item = Result<RecordRow<'read, T>, QueryErr>> + use<'read, T, Name>,
        QueryErr,
    > {
        let records = self.records;

        Ok(self.get_keys(key)?.map(|key| records.indexed(key?)))
    }

    /// Reconstructs all matching keys and their records immediately.
    pub fn get_owned(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Vec<OwnedRow<T>>, QueryErr> {
        self.get(key)?
            .map(|row| {
                let (key, record) = row?;

                Ok((key.to_owned()?, record.to_owned()?))
            })
            .collect()
    }

    /// Iterates over the records in a range of field values, in their order. `..`
    /// is all of them.
    pub fn range<Keys: RangeBounds<<IndexedValue<T, Name> as Storable>::Input>>(
        &self,
        keys: Keys,
    ) -> Result<
        impl DoubleEndedIterator<Item = Result<RecordRow<'read, T>, QueryErr>>
        + use<'read, T, Name, Keys>,
        QueryErr,
    > {
        let backend = |error| QueryErr::backend("index range", error);
        let records = self.records;
        let table = self.index.table(&records.read)?;
        let entries =
            IndexKey::<T, Name>::with_range(keys, |keys| table.range(keys))?.map_err(backend)?;
        let entries = Steps::new(entries.map(move |entry| {
            let (_, members) = entry.map_err(backend)?;

            Ok(MultimapValues {
                members: Steps::new(members),
            })
        }));
        let keys = entries.flat_map(|entry| {
            let (members, error) = match entry {
                Ok(members) => (Some(members), None),
                Err(error) => (None, Some(Err(error))),
            };

            members.into_iter().flatten().chain(error)
        });

        Ok(keys.map(|key| records.indexed(key?)))
    }
}

/// A lazy guarded iterator over multimap members.
pub struct MultimapValues<'reader, S: Orderable, I: SchemaIdentity<S>> {
    members: Steps<::redb::MultimapValue<'reader, ValueBytes<S, I>>>,
}

impl<'reader, S: Orderable, I: SchemaIdentity<S>> Iterator for MultimapValues<'reader, S, I> {
    type Item = Result<KeyAccess<'reader, S, I>, QueryErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.members.step(|members| {
            members.next().map(|member| {
                member
                    .map(KeyAccess::new)
                    .map_err(|error| QueryErr::backend("index member", error))
            })
        })
    }
}

impl<S: Orderable, I: SchemaIdentity<S>> DoubleEndedIterator for MultimapValues<'_, S, I> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.members.step(|members| {
            members.next_back().map(|member| {
                member
                    .map(KeyAccess::new)
                    .map_err(|error| QueryErr::backend("index member", error))
            })
        })
    }
}

/// One index of `T` opened for writes, with its field type erased.
trait IndexWriter<T: RecordTable> {
    /// Moves a key's entry from its old record's value to its new one's, or
    /// fails and changes nothing.
    fn change(
        &mut self,
        key: &[u8],
        old: Option<&::rkyv::Archived<T::Record>>,
        new: Option<&::rkyv::Archived<T::Record>>,
    ) -> Result<(), TableErr>;

    /// Adds an entry for every record, unless the index has entries already.
    fn fill(
        &mut self,
        records: &::redb::Table<'_, RecordKey<T>, RecordValue<T>>,
    ) -> Result<(), DatabaseErr>;
}

/// The redb table behind one open index.
enum IndexTable<'write, T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    Unique(::redb::Table<'write, IndexKey<T, Name>, ValueBytes<T::Key, TableKeyIdentity<T>>>),
    Multi(
        ::redb::MultimapTable<'write, IndexKey<T, Name>, ValueBytes<T::Key, TableKeyIdentity<T>>>,
    ),
}

impl<T, Name> IndexWriter<T> for IndexTable<'_, T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    fn change(
        &mut self,
        key: &[u8],
        old: Option<&::rkyv::Archived<T::Record>>,
        new: Option<&::rkyv::Archived<T::Record>>,
    ) -> Result<(), TableErr> {
        let old = old.map(<T::Record as FieldSchema<Name>>::project_archived);
        let new = new.map(<T::Record as FieldSchema<Name>>::project_archived);
        if let (Some(old), Some(new)) = (old, new)
            && IndexedValue::<T, Name>::cmp_archived(old, new).is_eq()
        {
            return Ok(());
        }

        let to_owned = |value| {
            ::rkyv::deserialize::<IndexedValue<T, Name>, ::rkyv::rancor::Error>(value)
                .map_err(|error| CodecErr::new(CodecPhase::ToOwned, error.to_string()))
        };
        let old = old.map(to_owned).transpose()?;
        let new = new.map(to_owned).transpose()?;
        let old = old
            .as_ref()
            .map(|old| IndexKey::<T, Name>::encode(old.as_input()))
            .transpose()?;
        let new = new
            .as_ref()
            .map(|new| IndexKey::<T, Name>::encode(new.as_input()))
            .transpose()?;
        if let Some(new) = &new {
            let stored = match self {
                Self::Unique(table) => ValueBytes::insert_new(table, new.as_ref(), key),
                Self::Multi(table) => table.insert(new.as_ref(), key).map(|_| true),
            };
            if !stored.map_err(|error| TableErr::backend("index insert", error))? {
                return Err(TableErr::ValueExists {
                    field: Ident::from_type_name::<Name>(),
                });
            }
        }
        if let Some(old) = &old {
            match self {
                Self::Unique(table) => table.remove(old.as_ref()).map(drop),
                Self::Multi(table) => table.remove(old.as_ref(), key).map(drop),
            }
            .map_err(|error| TableErr::backend("index remove", error))?;
        }

        Ok(())
    }

    fn fill(
        &mut self,
        records: &::redb::Table<'_, RecordKey<T>, RecordValue<T>>,
    ) -> Result<(), DatabaseErr> {
        fn backend(error: impl core::fmt::Display) -> DatabaseErr {
            DatabaseErr::backend("index fill", error)
        }

        let is_empty = match self {
            Self::Unique(table) => table.is_empty(),
            Self::Multi(table) => table.is_empty(),
        };
        if !is_empty.map_err(backend)? {
            return Ok(());
        }

        for row in records.iter().map_err(backend)? {
            let (key, record) = row.map_err(backend)?;
            let damaged = |error: ::rkyv::rancor::Error| {
                let (table, key) = (T::ID.encode(), key.value());
                backend(format_args!("record {key:?} of {table}: {error}"))
            };
            let record = ::rkyv::access::<::rkyv::Archived<T::Record>, ::rkyv::rancor::Error>(
                record.value(),
            )
            .map_err(damaged)?;
            let value = ::rkyv::deserialize::<IndexedValue<T, Name>, ::rkyv::rancor::Error>(
                <T::Record as FieldSchema<Name>>::project_archived(record),
            )
            .map_err(damaged)?;
            let value = IndexKey::<T, Name>::encode(value.as_input()).map_err(backend)?;
            let other = match self {
                Self::Unique(table) => table
                    .insert(value.as_ref(), key.value())
                    .map(|other| other.map(|other| other.value().to_vec())),
                Self::Multi(table) => table.insert(value.as_ref(), key.value()).map(|_| None),
            };
            if let Some(other) = other.map_err(backend)? {
                return Err(DatabaseErr::ValueShared {
                    table: T::ID.encode(),
                    field: Ident::from_type_name::<Name>(),
                    keys: Box::new([other, key.value().to_vec()]),
                });
            }
        }

        Ok(())
    }
}

/// A physical table name, put together at compile time.
struct PhysicalName(const_format::StrWriter<[u8; PhysicalName::MAX_LEN]>);

impl PhysicalName {
    const MAX_LEN: usize = 1024;

    const fn unindexed<T: RecordTable>() -> Self {
        let mut name = const_format::StrWriter::new([0; Self::MAX_LEN]);
        const_format::unwrap!(const_format::writec!(
            name,
            "<{}>record:{}",
            T::ID.encode(),
            RecordKind::UNINDEXED_SET,
        ));

        Self(name)
    }

    const fn indexed<T: IndexedRecordTable>() -> Self {
        let mut name = const_format::StrWriter::new([0; Self::MAX_LEN]);
        const_format::unwrap!(const_format::writec!(
            name,
            "<{}>record:{}:[",
            T::ID.encode(),
            RecordKind::INDEXED_SET,
        ));

        // Sorted, so declaring the indexes in another order keeps the same name.
        let mut fits = true;
        let mut listed = 0;
        let mut last = None;
        while let Some(index) = IndexSpec::next_by_name(T::INDEXES, last) {
            let separator = if listed == 0 { "" } else { "," };
            let kind = match index.kind {
                MapKind::Set => MapKind::SET,
                MapKind::Map => MapKind::MAP,
            };
            fits &= const_format::writec!(name, "{}{}:{}", separator, index.name.encode(), kind)
                .is_ok();

            listed += 1;
            last = Some(index.name);
        }
        assert!(
            listed == T::INDEXES.len(),
            "declared indexes must not repeat a field"
        );
        fits &= const_format::writec!(name, "]").is_ok();
        assert!(fits, "the indexes do not fit in the table name");

        Self(name)
    }

    const fn index<T: RecordTable, Name: tstr::IsTStr>(kind: &str) -> Self {
        let mut name = const_format::StrWriter::new([0; Self::MAX_LEN]);
        const_format::unwrap!(const_format::writec!(
            name,
            "<{}>index:{}:{}",
            T::ID.encode(),
            Ident::from_type_name::<Name>().encode(),
            kind,
        ));

        Self(name)
    }

    const fn encode(&self) -> &str {
        let name: &const_format::StrWriter = &self.0;

        name.as_str()
    }
}
