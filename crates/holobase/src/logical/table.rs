//! Holobase - Record tables and indexes
//! =====================================
//!
//! Defines record table contracts, index declarations, guarded readers, and
//! logical-to-redb query adapters.

use super::{
    CodecErr,
    database::{DatabaseErr, ReadTransaction, Transaction, WriteTransaction},
    orderable::Orderable,
    redb::{KeyAccess, StorableAccess, ValueBytes},
    rkyv::Damaged,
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
use core::{
    marker::PhantomData,
    ops::{Deref, RangeBounds},
};
use std::sync::OnceLock;

type IndexedValue<T, Name> = FieldValue<<T as RecordTable>::Record, Name>;
type IndexKey<T, Name> = ValueBytes<IndexedValue<T, Name>, TableIndexIdentity<T, Name>>;
type RecordKey<T> = ValueBytes<<T as RecordTable>::Key, TableKeyIdentity<T>>;
type RecordValue<T> = ValueBytes<<T as RecordTable>::Record, TableRecordIdentity<T>>;
type ReadRecords<T> = ::redb::ReadOnlyTable<RecordKey<T>, RecordValue<T>>;

#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a table declared by `record_table!`",
    label = "expected a declared table and version"
)]
pub trait TableReference {
    type Declared: RecordTable;
}

#[diagnostic::on_unimplemented(
    message = "no table was declared for `{Self}`",
    label = "this table version is not declared",
    note = "use the table name and version from `record_table!` in `database!`"
)]
pub trait RecordTable: Sealed + Copy + 'static {
    /// The primary key.
    ///
    /// A key is compared, so it must be [`Orderable`]. The record is not: an
    /// ordinary table's value is stored and returned but never compared.
    type Key: Orderable;
    type Record: Storable + FieldsSchema;
    /// This table in a read transaction, with a function for each of its indexes.
    type Reader;
    /// This table in a write transaction.
    type Writer<'write>;

    const ID: RecordIdentifier<'static>;
    const TABLE_SPEC: TableSpec;
    const KEY_SCHEMA_ID: &'static str;
    const RECORD_SCHEMA_ID: &'static str;

    /// The physical name of the primary record table.
    const PHYSICAL_NAME: &'static str = PhysicalName::unindexed::<Self>().encode();
}

/// A record table without indexes, so its row is all a write has to change.
pub trait UnindexedRecordTable: RecordTable {
    /// This table in the list that a database is opened with.
    const SPEC: TableSpec = TableSpec::unindexed::<Self>();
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

    /// This table's reader in a write transaction.
    type ReaderInWrite<'write>: ReaderInWrite<'write, Self>;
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

#[derive(Clone, Copy)]
pub enum TableCheck {
    Schema,
    Integrity,
}

/// One declared table and its indexes, with their types erased.
pub struct TableSpec {
    pub(crate) id: RecordIdentifier<'static>,
    physical_name: &'static str,
    pub(crate) check: fn(&::redb::ReadTransaction, TableCheck) -> Result<(), DatabaseErr>,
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
            check: |read, check| Self::check::<T>(read, &[], check),
            open_write: |write| Self::open_records::<T>(write).map(drop),
            fill_indexes: |_| Ok(()),
        }
    }

    const fn indexed<T: IndexedRecordTable>() -> Self {
        Self {
            id: T::ID,
            physical_name: T::PHYSICAL_NAME,
            check: |read, check| Self::check::<T>(read, T::INDEXES, check),
            open_write: |write| {
                Self::open_records::<T>(write)?;
                for index in T::INDEXES {
                    drop((index.open_write)(write)?);
                }

                Ok(())
            },
            fill_indexes: |write| {
                let records = Self::open_records::<T>(write).map_err(DatabaseErr::table)?;
                for index in T::INDEXES {
                    let fill = (index.open_write)(write).map_err(DatabaseErr::table)?;
                    fill(&records)?;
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

    fn check<T: RecordTable>(
        read: &::redb::ReadTransaction,
        indexes: &[IndexSpec<T>],
        check: TableCheck,
    ) -> Result<(), DatabaseErr> {
        let records = read
            .open_table(::redb::TableDefinition::new(T::PHYSICAL_NAME))
            .map_err(DatabaseErr::table)?;
        for index in indexes {
            (index.check)(index, read, &records, check)?;
        }
        Ok(())
    }

    fn open_records<T: RecordTable>(
        write: &::redb::WriteTransaction,
    ) -> Result<::redb::Table<'_, RecordKey<T>, RecordValue<T>>, ::redb::TableError> {
        write.open_table(::redb::TableDefinition::new(T::PHYSICAL_NAME))
    }

    /// Whether a stored table is this record table with other indexes, which are
    /// part of its name.
    fn has_other_indexes(&self, stored: &str) -> bool {
        let record = format!("<{}>record:", self.id.encode());

        stored.starts_with(&record) && stored != self.physical_name
    }

    /// A new table can be absent. A stored table must have all its declared indexes.
    pub(crate) fn is_stored(&self, stored: &[String]) -> Result<bool, DatabaseErr> {
        if let Some(name) = stored.iter().find(|name| self.has_other_indexes(name)) {
            return Err(DatabaseErr::IndexesChanged {
                stored: name.clone(),
                declared: self.physical_name,
            });
        }
        if !stored.iter().any(|name| name == self.physical_name) {
            return Ok(false);
        }

        // The record table's name lists the declared ones: `[created:map,email:set]`.
        if let Some(name) = self.physical_name.strip_suffix(']')
            && let Some((_, declared)) = name.split_once('[')
        {
            for field in declared.split_terminator(',') {
                let index = format!("<{}>index:{field}", self.id.encode());
                if !stored.contains(&index) {
                    return Err(DatabaseErr::IndexMissing { index });
                }
            }
        }
        Ok(true)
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
    check:
        fn(&Self, &::redb::ReadTransaction, &ReadRecords<T>, TableCheck) -> Result<(), DatabaseErr>,
    open_write: fn(&::redb::WriteTransaction) -> Result<FillIndex<'_, T>, ::redb::TableError>,
}

/// Adds an entry for every record to an index, unless it has entries already.
type FillIndex<'write, T> = Box<
    dyn FnOnce(&::redb::Table<'_, RecordKey<T>, RecordValue<T>>) -> Result<(), DatabaseErr>
        + 'write,
>;

impl<T: RecordTable> IndexSpec<T> {
    /// Declares a unique index over the field named `Name`.
    ///
    /// The indexed field becomes the index table's key, so its value type must
    /// be [`Orderable`].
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
            check: Self::check::<Name>,
            open_write: |write| {
                let mut table = write.open_table(Index::<T, Name>::DEFINITION)?;

                Ok(Box::new(move |records| {
                    IndexTable::<T, Name>::Unique(&mut table).fill(records)
                }))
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
            check: Self::check::<Name>,
            open_write: |write| {
                let mut table = write.open_multimap_table(MultimapIndex::<T, Name>::DEFINITION)?;

                Ok(Box::new(move |records| {
                    IndexTable::<T, Name>::Multi(&mut table).fill(records)
                }))
            },
        }
    }

    fn check<Name>(
        &self,
        read: &::redb::ReadTransaction,
        records: &ReadRecords<T>,
        check: TableCheck,
    ) -> Result<(), DatabaseErr>
    where
        T: IndexSchemaIdentity<Name>,
        Name: tstr::IsTStr,
        T::Record: FieldSchema<Name>,
        IndexedValue<T, Name>: Orderable,
    {
        let backend = |error| DatabaseErr::backend("index check", error);
        let damaged = |reason: &str| DatabaseErr::FileDamaged {
            message: format!(
                "index {} of {} {reason}",
                self.name.encode(),
                T::ID.encode()
            ),
        };
        let mut entries = 0_u64;
        let mut check_entry = |field: &[u8], key: &[u8]| {
            let Some(record) = records.get(key).map_err(backend)? else {
                return Err(damaged("lists a key with no record"));
            };
            let value = <T::Record as FieldSchema<Name>>::read(record.value());
            let value = IndexedValue::<T, Name>::from_archived(value);
            let expected = IndexKey::<T, Name>::encode(value.as_input())
                .map_err(|_| damaged("has a record with an oversized field"))?;
            if !IndexedValue::<T, Name>::cmp_key(field, expected.as_ref()).is_eq() {
                return Err(damaged("disagrees with its record"));
            }
            entries += 1;
            Ok(())
        };

        match self.kind {
            MapKind::Set => {
                let index = read
                    .open_table(Index::<T, Name>::DEFINITION)
                    .map_err(DatabaseErr::table)?;
                if matches!(check, TableCheck::Schema) {
                    return Ok(());
                }
                for entry in index.iter().map_err(backend)? {
                    let (field, key) = entry.map_err(backend)?;
                    check_entry(field.value(), key.value())?;
                }
            }
            MapKind::Map => {
                let index = read
                    .open_multimap_table(MultimapIndex::<T, Name>::DEFINITION)
                    .map_err(DatabaseErr::table)?;
                if matches!(check, TableCheck::Schema) {
                    return Ok(());
                }
                for entry in index.iter().map_err(backend)? {
                    let (field, keys) = entry.map_err(backend)?;
                    for key in keys {
                        check_entry(field.value(), key.map_err(backend)?.value())?;
                    }
                }
            }
        }

        // Each record matches just one field value and redb stores each pair once.
        if entries != records.len().map_err(backend)? {
            return Err(damaged("does not list every record"));
        }
        Ok(())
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

/// A failed read or write of a table.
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

/// A primary record table in a transaction, opened when it is first used.
pub struct RecordReader<T: RecordTable, Tx: Transaction = ReadTransaction> {
    transaction: Tx,
    table: OnceLock<Tx::Table<RecordKey<T>, RecordValue<T>>>,
    sharing: PhantomData<Tx::Sharing>,
}

impl<T: RecordTable, Tx: Transaction> RecordReader<T, Tx> {
    #[doc(hidden)]
    pub fn new(transaction: &Tx) -> Self {
        Self {
            transaction: transaction.clone(),
            table: OnceLock::new(),
            sharing: PhantomData,
        }
    }

    fn table(&self) -> Result<&Tx::Table<RecordKey<T>, RecordValue<T>>, TableErr> {
        if let Some(table) = self.table.get() {
            return Ok(table);
        }

        let definition = ::redb::TableDefinition::new(T::PHYSICAL_NAME);
        let table = self
            .transaction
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
        let entry = self
            .table()?
            .get(key.as_ref())
            .map_err(|error| TableErr::backend("record get", error))?;

        Ok(entry.map(StorableAccess::new))
    }

    /// Iterates over the records in a range of keys, in key order. `..` is all of
    /// them.
    pub fn range(
        &self,
        keys: impl RangeBounds<<T::Key as Storable>::Input>,
    ) -> Result<impl DoubleEndedIterator<Item = Result<RecordRow<'_, T>, TableErr>>, TableErr> {
        let backend = |error| TableErr::backend("record range", error);
        let table = self.table()?;
        let rows =
            ValueBytes::<T::Key, TableKeyIdentity<T>>::with_range(keys, |keys| table.range(keys))?
                .map_err(backend)?;

        Ok(Steps::new(rows.map(move |row| {
            let (key, record) = row.map_err(backend)?;

            Ok((KeyAccess::new(key), StorableAccess::new(record)))
        })))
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
    ) -> Result<RecordRow<'table, T>, TableErr> {
        let record = self
            .table()?
            .get(key.bytes())
            .map_err(|error| TableErr::backend("record get", error))?
            .unwrap_or_else(|| Damaged::panic("an index lists a key that has no record"));

        Ok((key, StorableAccess::new(record)))
    }
}

impl<'write, T: RecordTable> RecordReader<T, &'write WriteTransaction> {
    fn table_mut(
        &mut self,
    ) -> Result<&mut ::redb::Table<'write, RecordKey<T>, RecordValue<T>>, TableErr> {
        self.table()?;

        Ok(self.table.get_mut().expect("the table was just opened"))
    }
}

/// The rows of a range, or the members of an index entry. The first error is the last
/// step, because redb would go on returning errors forever.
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
    fn step<Row, Error>(
        &mut self,
        step: impl FnOnce(&mut Rows) -> Option<Result<Row, Error>>,
    ) -> Option<Result<Row, Error>> {
        if self.failed {
            return None;
        }

        let row = step(&mut self.rows);
        self.failed = matches!(row, Some(Err(_)));

        row
    }
}

impl<Row, Error, Rows: Iterator<Item = Result<Row, Error>>> Iterator for Steps<Rows> {
    type Item = Rows::Item;

    fn next(&mut self) -> Option<Self::Item> {
        self.step(Rows::next)
    }
}

impl<Row, Error, Rows: DoubleEndedIterator<Item = Result<Row, Error>>> DoubleEndedIterator
    for Steps<Rows>
{
    fn next_back(&mut self) -> Option<Self::Item> {
        self.step(Rows::next_back)
    }
}

/// A primary record table in a write transaction, opened when it is first used. It
/// is read like any [`RecordReader`], with the changes this transaction has made.
pub struct RecordWriter<'write, T: UnindexedRecordTable> {
    records: RecordReader<T, &'write WriteTransaction>,
}

impl<'write, T: UnindexedRecordTable> RecordWriter<'write, T> {
    #[doc(hidden)]
    pub fn new(write: &'write WriteTransaction) -> Self {
        Self {
            records: RecordReader::new(&write),
        }
    }

    /// Stores a new record. Fails if the key already has one.
    pub fn insert(
        &mut self,
        key: &<T::Key as Storable>::Input,
        record: &<T::Record as Storable>::Input,
    ) -> Result<(), TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let record = ValueBytes::<T::Record, TableRecordIdentity<T>>::encode(record)?;
        let write = self.records.transaction;
        let table = self.records.table_mut()?;
        let stored = write.attempt(|| {
            ValueBytes::insert_new(table, key.as_ref(), record.as_ref())
                .map_err(|error| TableErr::backend("record insert", error))
        })?;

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

        self.records.transaction.attempt(|| {
            let Some(mut current) = self
                .records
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
        })
    }

    /// Removes a key's record. Returns `false` if it has none.
    pub fn remove(&mut self, key: &<T::Key as Storable>::Input) -> Result<bool, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let write = self.records.transaction;
        let table = self.records.table_mut()?;

        write.attempt(|| {
            let old = table
                .remove(key.as_ref())
                .map_err(|error| TableErr::backend("record remove", error))?;

            // redb removes the record when `old` is dropped, and can panic in that too.
            Ok(old.is_some())
        })
    }
}

impl<'write, T: UnindexedRecordTable> Deref for RecordWriter<'write, T> {
    type Target = RecordReader<T, &'write WriteTransaction>;

    fn deref(&self) -> &Self::Target {
        &self.records
    }
}

/// A record table and its indexes in a write transaction, opened when they are
/// first used. They are read like in a read transaction, with the changes this one
/// has made.
///
/// Every write changes the record and its index entries together, or nothing.
pub struct IndexedRecordWriter<'write, T: IndexedRecordTable> {
    reader: T::ReaderInWrite<'write>,
}

impl<'write, T: IndexedRecordTable> IndexedRecordWriter<'write, T> {
    #[doc(hidden)]
    pub fn new(write: &'write WriteTransaction) -> Self {
        Self {
            reader: T::ReaderInWrite::new(write),
        }
    }

    /// Returns the record table and all of its indexes, opened.
    fn open(
        &mut self,
    ) -> Result<
        (
            &mut RecordReader<T, &'write WriteTransaction>,
            impl AsMut<[&mut dyn IndexWriter<'write, T>]>,
        ),
        TableErr,
    > {
        let (records, mut indexes) = self.reader.tables();
        records.table()?;
        for index in indexes.as_mut() {
            index.open(records.transaction)?;
        }

        Ok((records, indexes))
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
        let (records, mut indexes) = self.open()?;

        records.transaction.attempt(|| {
            let stored =
                ValueBytes::insert_new(records.table_mut()?, key.as_ref(), record.as_ref())
                    .map_err(|error| TableErr::backend("record insert", error))?;
            if !stored {
                return Err(TableErr::KeyExists);
            }
            let updated =
                Self::update_indexes(indexes.as_mut(), key.as_ref(), None, Some(record.as_ref()));
            if let Err(TableErr::Codec(_) | TableErr::ValueExists { .. }) = updated {
                records
                    .table_mut()?
                    .remove(key.as_ref())
                    .map_err(|error| TableErr::backend("record insert", error))?;
            }

            updated
        })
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
        let (records, mut indexes) = self.open()?;

        records.transaction.attempt(|| {
            let Some(mut current) = records
                .table_mut()?
                .get_mut(key.as_ref())
                .map_err(|error| TableErr::backend("record replace", error))?
            else {
                return Ok(false);
            };

            Self::update_indexes(
                indexes.as_mut(),
                key.as_ref(),
                Some(current.value()),
                Some(record.as_ref()),
            )?;
            current
                .insert(record.as_ref())
                .map_err(|error| TableErr::backend("record replace", error))?;

            Ok(true)
        })
    }

    /// Removes a key's record. Returns `false` if it has none.
    pub fn remove(&mut self, key: &<T::Key as Storable>::Input) -> Result<bool, TableErr> {
        let key = ValueBytes::<T::Key, TableKeyIdentity<T>>::encode(key)?;
        let (records, mut indexes) = self.open()?;

        records.transaction.attempt(|| {
            let Some(old) = records
                .table()?
                .get(key.as_ref())
                .map_err(|error| TableErr::backend("record remove", error))?
            else {
                return Ok(false);
            };

            // The indexes change first, so that none of them ever lists a missing record.
            Self::update_indexes(indexes.as_mut(), key.as_ref(), Some(old.value()), None)?;
            drop(old);

            let old = records
                .table_mut()?
                .remove(key.as_ref())
                .map_err(|error| TableErr::backend("record remove", error))?;

            Ok(old.is_some())
        })
    }

    /// Moves a key's entry in every index from its old record to its new one.
    fn update_indexes(
        indexes: &mut [&mut dyn IndexWriter<'write, T>],
        key: &[u8],
        old: Option<&[u8]>,
        new: Option<&[u8]>,
    ) -> Result<(), TableErr> {
        for at in 0..indexes.len() {
            let changed = indexes[at].change(key, old, new);
            // The indexes before this one have changed, so they go back. After an error
            // of redb they stay, because nothing can be stored any more.
            if let Err(TableErr::Codec(_) | TableErr::ValueExists { .. }) = changed {
                for index in &mut indexes[..at] {
                    index.change(key, new, old)?;
                }
            }
            changed?;
        }

        Ok(())
    }
}

impl<'write, T: IndexedRecordTable> Deref for IndexedRecordWriter<'write, T> {
    type Target = T::ReaderInWrite<'write>;

    fn deref(&self) -> &Self::Target {
        &self.reader
    }
}

/// What a writer needs of its table's reader.
#[doc(hidden)]
pub trait ReaderInWrite<'write, T: RecordTable>:
    Deref<Target = RecordReader<T, &'write WriteTransaction>>
{
    fn new(write: &'write WriteTransaction) -> Self;

    /// Returns the record table and all of its indexes.
    fn tables(
        &mut self,
    ) -> (
        &mut RecordReader<T, &'write WriteTransaction>,
        impl AsMut<[&mut dyn IndexWriter<'write, T>]>,
    );
}

/// A unique index over `T`'s field named `Name`, opened when it is first used.
pub struct Index<T, Name, Tx = ReadTransaction>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
    Tx: Transaction,
{
    table: OnceLock<Tx::Table<IndexKey<T, Name>, RecordKey<T>>>,
}

impl<T, Name, Tx> Index<T, Name, Tx>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
    Tx: Transaction,
{
    /// The physical redb table name backing this index.
    pub const PHYSICAL_NAME: &'static str = PhysicalName::index::<T, Name>(MapKind::SET).encode();
    const DEFINITION: ::redb::TableDefinition<'static, IndexKey<T, Name>, RecordKey<T>> =
        ::redb::TableDefinition::new(Self::PHYSICAL_NAME);

    pub fn new() -> Self {
        Self {
            table: OnceLock::new(),
        }
    }

    fn table(
        &self,
        transaction: &Tx,
    ) -> Result<&Tx::Table<IndexKey<T, Name>, RecordKey<T>>, TableErr> {
        if let Some(table) = self.table.get() {
            return Ok(table);
        }

        let table = transaction
            .open_table(Self::DEFINITION)
            .map_err(|error| TableErr::backend("index open", error))?;

        Ok(self.table.get_or_init(|| table))
    }
}

/// A unique index from field values to records, read through its table.
pub struct IndexReader<'read, T, Name, Tx = ReadTransaction>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
    Tx: Transaction,
{
    index: &'read Index<T, Name, Tx>,
    records: &'read RecordReader<T, Tx>,
}

impl<'read, T, Name, Tx> IndexReader<'read, T, Name, Tx>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
    Tx: Transaction,
{
    /// `index` must always be read with the same `records`: once opened, it stays
    /// in their transaction.
    #[doc(hidden)]
    pub fn new(index: &'read Index<T, Name, Tx>, records: &'read RecordReader<T, Tx>) -> Self {
        Self { index, records }
    }

    /// Looks up a primary key without decoding the stored value.
    pub fn get_key(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<KeyAccess<'read, T::Key, TableKeyIdentity<T>>>, TableErr> {
        let key = ValueBytes::<IndexedValue<T, Name>, TableIndexIdentity<T, Name>>::encode(key)?;
        let entry = self
            .index
            .table(&self.records.transaction)?
            .get(key.as_ref())
            .map_err(|error| TableErr::backend("index get", error))?;

        Ok(entry.map(KeyAccess::new))
    }

    /// Looks up a key and its record without decoding them.
    pub fn get(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<RecordRow<'read, T>>, TableErr> {
        self.get_key(key)?
            .map(|key| self.records.indexed(key))
            .transpose()
    }

    /// Reconstructs one key and its record immediately.
    pub fn get_owned(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<OwnedRow<T>>, TableErr> {
        Ok(self
            .get(key)?
            .map(|(key, record)| (key.to_owned(), record.to_owned())))
    }

    /// Iterates over the records in a range of field values, in their order. `..`
    /// is all of them.
    pub fn range<Keys: RangeBounds<<IndexedValue<T, Name> as Storable>::Input>>(
        &self,
        keys: Keys,
    ) -> Result<
        impl DoubleEndedIterator<Item = Result<RecordRow<'read, T>, TableErr>>
        + use<'read, T, Name, Tx, Keys>,
        TableErr,
    > {
        let backend = |error| TableErr::backend("index range", error);
        let records = self.records;
        let table = self.index.table(&records.transaction)?;
        let entries =
            IndexKey::<T, Name>::with_range(keys, |keys| table.range(keys))?.map_err(backend)?;

        let keys = Steps::new(entries.map(move |entry| {
            let (_, key) = entry.map_err(backend)?;

            Ok::<_, TableErr>(KeyAccess::new(key))
        }));

        // A record that cannot be read does not end the range.
        Ok(keys.map(|key| records.indexed(key?)))
    }
}

/// A non-unique index over `T`'s field named `Name`, opened when it is first used.
pub struct MultimapIndex<T, Name, Tx = ReadTransaction>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
    Tx: Transaction,
{
    table: OnceLock<Tx::MultimapTable<IndexKey<T, Name>, RecordKey<T>>>,
}

impl<T, Name, Tx> MultimapIndex<T, Name, Tx>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
    Tx: Transaction,
{
    /// The physical redb multimap name backing this index.
    pub const PHYSICAL_NAME: &'static str = PhysicalName::index::<T, Name>(MapKind::MAP).encode();
    const DEFINITION: ::redb::MultimapTableDefinition<'static, IndexKey<T, Name>, RecordKey<T>> =
        ::redb::MultimapTableDefinition::new(Self::PHYSICAL_NAME);

    pub fn new() -> Self {
        Self {
            table: OnceLock::new(),
        }
    }

    fn table(
        &self,
        transaction: &Tx,
    ) -> Result<&Tx::MultimapTable<IndexKey<T, Name>, RecordKey<T>>, TableErr> {
        if let Some(table) = self.table.get() {
            return Ok(table);
        }

        let table = transaction
            .open_multimap_table(Self::DEFINITION)
            .map_err(|error| TableErr::backend("index open", error))?;

        Ok(self.table.get_or_init(|| table))
    }
}

/// A multimap index from field values to records, read through its table.
pub struct MultimapIndexReader<'read, T, Name, Tx = ReadTransaction>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
    Tx: Transaction,
{
    index: &'read MultimapIndex<T, Name, Tx>,
    records: &'read RecordReader<T, Tx>,
}

impl<'read, T, Name, Tx> MultimapIndexReader<'read, T, Name, Tx>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
    Tx: Transaction,
{
    /// `index` must always be read with the same `records`: once opened, it stays
    /// in their transaction.
    #[doc(hidden)]
    pub fn new(
        index: &'read MultimapIndex<T, Name, Tx>,
        records: &'read RecordReader<T, Tx>,
    ) -> Self {
        Self { index, records }
    }

    /// Returns a lazy iterator over matching primary-key members.
    pub fn get_keys(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<MultimapValues<'read, T::Key, TableKeyIdentity<T>>, TableErr> {
        let key = ValueBytes::<IndexedValue<T, Name>, TableIndexIdentity<T, Name>>::encode(key)?;
        let members = self
            .index
            .table(&self.records.transaction)?
            .get(key.as_ref())
            .map_err(|error| TableErr::backend("index get", error))?;

        Ok(MultimapValues {
            members: Steps::new(members),
        })
    }

    /// Returns a lazy iterator over matching keys and their records.
    pub fn get(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<
        impl DoubleEndedIterator<Item = Result<RecordRow<'read, T>, TableErr>> + use<'read, T, Name, Tx>,
        TableErr,
    > {
        let records = self.records;

        Ok(self.get_keys(key)?.map(|key| records.indexed(key?)))
    }

    /// Reconstructs all matching keys and their records immediately.
    pub fn get_owned(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Vec<OwnedRow<T>>, TableErr> {
        self.get(key)?
            .map(|row| row.map(|(key, record)| (key.to_owned(), record.to_owned())))
            .collect()
    }

    /// Iterates over the records in a range of field values, in their order. `..`
    /// is all of them.
    pub fn range<Keys: RangeBounds<<IndexedValue<T, Name> as Storable>::Input>>(
        &self,
        keys: Keys,
    ) -> Result<
        impl DoubleEndedIterator<Item = Result<RecordRow<'read, T>, TableErr>>
        + use<'read, T, Name, Tx, Keys>,
        TableErr,
    > {
        let backend = |error| TableErr::backend("index range", error);
        let records = self.records;
        let table = self.index.table(&records.transaction)?;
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
    type Item = Result<KeyAccess<'reader, S, I>, TableErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.members.next().map(|member| {
            member
                .map(KeyAccess::new)
                .map_err(|error| TableErr::backend("index member", error))
        })
    }
}

impl<S: Orderable, I: SchemaIdentity<S>> DoubleEndedIterator for MultimapValues<'_, S, I> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.members.next_back().map(|member| {
            member
                .map(KeyAccess::new)
                .map_err(|error| TableErr::backend("index member", error))
        })
    }
}

/// One index of `T` in a write transaction, with its field type erased.
#[doc(hidden)]
pub trait IndexWriter<'write, T: RecordTable> {
    fn open(&self, write: &'write WriteTransaction) -> Result<(), TableErr>;

    /// Moves a key's entry from its old stored record's value to its new one's, or
    /// fails and changes nothing. The index must be open.
    fn change(
        &mut self,
        key: &[u8],
        old: Option<&[u8]>,
        new: Option<&[u8]>,
    ) -> Result<(), TableErr>;
}

impl<'write, T, Name> IndexWriter<'write, T> for Index<T, Name, &'write WriteTransaction>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    fn open(&self, write: &'write WriteTransaction) -> Result<(), TableErr> {
        self.table(&write).map(|_| ())
    }

    fn change(
        &mut self,
        key: &[u8],
        old: Option<&[u8]>,
        new: Option<&[u8]>,
    ) -> Result<(), TableErr> {
        let table = self.table.get_mut().expect("the index is open");

        IndexTable::<T, Name>::Unique(table).change(key, old, new)
    }
}

impl<'write, T, Name> IndexWriter<'write, T> for MultimapIndex<T, Name, &'write WriteTransaction>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    fn open(&self, write: &'write WriteTransaction) -> Result<(), TableErr> {
        self.table(&write).map(|_| ())
    }

    fn change(
        &mut self,
        key: &[u8],
        old: Option<&[u8]>,
        new: Option<&[u8]>,
    ) -> Result<(), TableErr> {
        let table = self.table.get_mut().expect("the index is open");

        IndexTable::<T, Name>::Multi(table).change(key, old, new)
    }
}

/// The redb table behind one open index.
enum IndexTable<'table, 'write, T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    Unique(&'table mut ::redb::Table<'write, IndexKey<T, Name>, RecordKey<T>>),
    Multi(&'table mut ::redb::MultimapTable<'write, IndexKey<T, Name>, RecordKey<T>>),
}

impl<T, Name> IndexTable<'_, '_, T, Name>
where
    T: IndexSchemaIdentity<Name>,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Orderable,
{
    fn change(
        &mut self,
        key: &[u8],
        old: Option<&[u8]>,
        new: Option<&[u8]>,
    ) -> Result<(), TableErr> {
        let old = old.map(<T::Record as FieldSchema<Name>>::read);
        let new = new.map(<T::Record as FieldSchema<Name>>::read);
        if let (Some(old), Some(new)) = (old, new)
            && IndexedValue::<T, Name>::cmp_archived(old, new).is_eq()
        {
            return Ok(());
        }

        let old = old.map(IndexedValue::<T, Name>::from_archived);
        let new = new.map(IndexedValue::<T, Name>::from_archived);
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
            let value = <T::Record as FieldSchema<Name>>::read(record.value());
            let value = IndexedValue::<T, Name>::from_archived(value);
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
