pub use redb_ops::RedbOpErr;
use redb_ops::*;

use crate::storage::{DecodeError, EncodeError, encoding};

pub const VALUE_TYPE_NAMESPACE: &str = "larder::storage::value";

pub struct EncodedRecord<T> {
    bytes: Vec<u8>,
    marker: std::marker::PhantomData<fn() -> T>,
}

impl<T> EncodedRecord<T> {
    pub(crate) fn from_raw(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            marker: std::marker::PhantomData,
        }
    }

    pub fn as_byte_slice(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

impl<T: Record> EncodedRecord<T>
where
    for<'a> T::Key: redb::Value<SelfType<'a> = T::Key>,
{
    pub(crate) fn encode(value: &T) -> Result<Self, EncodeError> {
        Ok(Self::from_raw(encoding::encode(value)?))
    }

    pub(crate) fn decode(&self) -> Result<T, DecodeError> {
        encoding::decode(&self.bytes)
    }
}

impl<T> core::fmt::Debug for EncodedRecord<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EncodedRecord")
            .field("len", &self.bytes.len())
            .finish()
    }
}

impl<T: Record> redb::Value for EncodedRecord<T>
where
    for<'a> T::Key: redb::Value<SelfType<'a> = T::Key>,
{
    type SelfType<'a> = Self;
    type AsBytes<'a> = &'a [u8];

    fn fixed_width() -> Option<usize> {
        None
    }

    fn from_bytes<'a>(data: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        Self::from_raw(data.to_vec())
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        value.as_byte_slice()
    }

    fn type_name() -> redb::TypeName {
        redb::TypeName::new(&format!(
            "{}::EncodedRecord<table={},codec={}>",
            VALUE_TYPE_NAMESPACE,
            T::TABLE_NAME,
            encoding::CODEC_ID,
        ))
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{op} on table '{table_name}' failed: {source}")]
pub struct CrudErr {
    table_name: &'static str,
    op: CrudOperation,
    #[source]
    source: CrudErrCause,
}

impl CrudErr {
    pub const fn table_name(&self) -> &'static str {
        self.table_name
    }

    pub const fn operation(&self) -> CrudOperation {
        self.op
    }

    pub const fn cause(&self) -> &CrudErrCause {
        &self.source
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CrudErrCause {
    #[error(transparent)]
    Encode(#[from] EncodeError),

    #[error(transparent)]
    Decode(#[from] DecodeError),

    #[error(transparent)]
    Redb(#[from] RedbOpErr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrudOperation {
    Get,
    Insert,
    Update,
    Remove,
}

impl core::fmt::Display for CrudOperation {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Get => "get",
            Self::Insert => "insert",
            Self::Update => "update",
            Self::Remove => "remove",
        })
    }
}

pub(crate) trait Contextualize<T> {
    fn at(self, op: CrudOperation, table_name: &'static str) -> Result<T, CrudErr>;
}

impl<T, E: Into<CrudErrCause>> Contextualize<T> for Result<T, E> {
    fn at(self, op: CrudOperation, table_name: &'static str) -> Result<T, CrudErr> {
        self.map_err(|source| CrudErr {
            table_name,
            op,
            source: source.into(),
        })
    }
}

pub trait Record: serde::Serialize + serde::de::DeserializeOwned + Sized + 'static
where
    for<'a> Self::Key: redb::Value<SelfType<'a> = Self::Key>,
{
    type Key: redb::Key + Clone + Eq + 'static;

    const TABLE_NAME: &'static str;

    const TABLE: redb::TableDefinition<'static, Self::Key, EncodedRecord<Self>> =
        redb::TableDefinition::new(Self::TABLE_NAME);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TryGet<T: Record>
where
    for<'a> T::Key: redb::Value<SelfType<'a> = T::Key>,
{
    Some(T),
    None,
}

impl<T: Record> TryGet<T>
where
    for<'a> T::Key: redb::Value<SelfType<'a> = T::Key>,
{
    pub fn try_get(read: &redb::ReadTransaction, key: &T::Key) -> Result<TryGet<T>, CrudErr> {
        use CrudOperation::Get;

        let table = open_read_table(read, T::TABLE).at(Get, T::TABLE_NAME)?;
        let stored = get_from_read_table(&table, key.clone()).at(Get, T::TABLE_NAME)?;

        match stored {
            Some(stored) => {
                let value = stored.value().decode().at(Get, T::TABLE_NAME)?;
                Ok(TryGet::Some(value))
            }
            None => Ok(TryGet::None),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TryInsert {
    Ok,
    AlreadyExists,
}

impl TryInsert {
    pub fn try_insert<T: Record>(
        write: &redb::WriteTransaction,
        key: &T::Key,
        value: &T,
    ) -> Result<TryInsert, CrudErr>
    where
        for<'a> T::Key: redb::Value<SelfType<'a> = T::Key>,
    {
        use CrudOperation::Insert;

        let mut table = open_write_table(write, T::TABLE).at(Insert, T::TABLE_NAME)?;
        let exists = get_from_write_table(&table, key.clone())
            .at(Insert, T::TABLE_NAME)?
            .is_some();

        if exists {
            return Ok(TryInsert::AlreadyExists);
        }

        let value = EncodedRecord::<T>::encode(value).at(Insert, T::TABLE_NAME)?;
        insert_record(&mut table, key.clone(), value).at(Insert, T::TABLE_NAME)?;

        Ok(TryInsert::Ok)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TryUpdate {
    Ok,
    DoesNotExist,
}

impl TryUpdate {
    pub fn try_update<T: Record>(
        write: &redb::WriteTransaction,
        key: &T::Key,
        value: &T,
    ) -> Result<TryUpdate, CrudErr>
    where
        for<'a> T::Key: redb::Value<SelfType<'a> = T::Key>,
    {
        use CrudOperation::Update;

        let mut table = open_write_table(write, T::TABLE).at(Update, T::TABLE_NAME)?;
        let exists = get_from_write_table(&table, key.clone())
            .at(Update, T::TABLE_NAME)?
            .is_some();

        if !exists {
            return Ok(TryUpdate::DoesNotExist);
        }

        let value = EncodedRecord::<T>::encode(value).at(Update, T::TABLE_NAME)?;
        insert_record(&mut table, key.clone(), value).at(Update, T::TABLE_NAME)?;

        Ok(TryUpdate::Ok)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TryRemove<T> {
    Ok(T),
    DoesNotExist,
}

impl<T: Record> TryRemove<T>
where
    for<'a> T::Key: redb::Value<SelfType<'a> = T::Key>,
{
    pub fn try_remove(
        write: &redb::WriteTransaction,
        key: &T::Key,
    ) -> Result<TryRemove<T>, CrudErr> {
        use CrudOperation::Remove;

        let mut table = open_write_table(write, T::TABLE).at(Remove, T::TABLE_NAME)?;
        let removed = remove_record(&mut table, key.clone()).at(Remove, T::TABLE_NAME)?;

        match removed {
            Some(removed) => {
                let value = removed.value().decode().at(Remove, T::TABLE_NAME)?;
                Ok(TryRemove::Ok(value))
            }
            None => Ok(TryRemove::DoesNotExist),
        }
    }
}

pub mod redb_ops {
    //! Thin, typed wrappers around the redb table APIs.
    //!
    //! It translates redb failures into [`RedbOpErr`],
    //! and keeps the lifetime-heavy signatures out of the rest implementation.

    #[derive(Debug, thiserror::Error)]
    pub enum RedbOpErr {
        #[error("failed to open read table: {source}")]
        OpenReadTable {
            #[source]
            source: TableError,
        },

        #[error("failed to open write table: {source}")]
        OpenWriteTable {
            #[source]
            source: TableError,
        },

        #[error("failed to open read multimap table: {source}")]
        OpenReadMultimapTable {
            #[source]
            source: TableError,
        },

        #[error("failed to open write multimap table: {source}")]
        OpenWriteMultimapTable {
            #[source]
            source: TableError,
        },

        #[error("failed to read record: {source}")]
        ReadRecord {
            #[source]
            source: StorageError,
        },

        #[error("failed to write record: {source}")]
        WriteRecord {
            #[source]
            source: StorageError,
        },

        #[error("failed to remove record: {source}")]
        RemoveRecord {
            #[source]
            source: StorageError,
        },

        #[error("failed to read multimap values: {source}")]
        ReadMultimap {
            #[source]
            source: StorageError,
        },

        #[error("failed to insert multimap value: {source}")]
        WriteMultimap {
            #[source]
            source: StorageError,
        },

        #[error("failed to remove multimap value: {source}")]
        RemoveMultimap {
            #[source]
            source: StorageError,
        },
    }

    use redb::{
        AccessGuard, Key, MultimapTable, MultimapTableDefinition, MultimapValue,
        ReadOnlyMultimapTable, ReadOnlyTable, ReadTransaction, ReadableMultimapTable,
        ReadableTable, StorageError, Table, TableDefinition, TableError, Value, WriteTransaction,
    };

    pub fn open_read_table<K: Key + 'static, V: Value + 'static>(
        read: &ReadTransaction,
        definition: TableDefinition<'_, K, V>,
    ) -> Result<ReadOnlyTable<K, V>, RedbOpErr> {
        read.open_table(definition)
            .map_err(|source| RedbOpErr::OpenReadTable { source })
    }

    pub fn open_write_table<'txn, K: Key + 'static, V: Value + 'static>(
        write: &'txn WriteTransaction,
        definition: TableDefinition<'_, K, V>,
    ) -> Result<Table<'txn, K, V>, RedbOpErr> {
        write
            .open_table(definition)
            .map_err(|source| RedbOpErr::OpenWriteTable { source })
    }

    /// Reads from a table opened by a read transaction.
    ///
    /// `ReadOnlyTable` keeps its read transaction alive internally, so the returned
    /// guard has a `'static` redb lifetime even though the value view obtained from
    /// the guard remains tied to the guard itself.
    pub fn get_from_read_table<'key, K: Key + 'static, V: Value + 'static>(
        table: &ReadOnlyTable<K, V>,
        key: K::SelfType<'key>,
    ) -> Result<Option<AccessGuard<'static, V>>, RedbOpErr> {
        table
            .get(key)
            .map_err(|source| RedbOpErr::ReadRecord { source })
    }

    /// Reads from a table opened by a write transaction.
    pub fn get_from_write_table<'table, 'txn, 'key, K: Key + 'static, V: Value + 'static>(
        table: &'table Table<'txn, K, V>,
        key: K::SelfType<'key>,
    ) -> Result<Option<AccessGuard<'table, V>>, RedbOpErr> {
        ReadableTable::get(table, key).map_err(|source| RedbOpErr::ReadRecord { source })
    }

    /// Inserts or replaces a table entry.
    ///
    /// Whether replacement is allowed is a CRUD-layer decision. This low-level
    /// helper intentionally drops the previous-value guard returned by redb.
    pub fn insert_record<'key, 'value, K: Key + 'static, V: Value + 'static>(
        table: &mut Table<'_, K, V>,
        key: K::SelfType<'key>,
        value: V::SelfType<'value>,
    ) -> Result<(), RedbOpErr> {
        table
            .insert(key, value)
            .map_err(|source| RedbOpErr::WriteRecord { source })?;

        Ok(())
    }

    pub fn remove_record<'table, 'txn, 'key, K: Key + 'static, V: Value + 'static>(
        table: &'table mut Table<'txn, K, V>,
        key: K::SelfType<'key>,
    ) -> Result<Option<AccessGuard<'table, V>>, RedbOpErr> {
        table
            .remove(key)
            .map_err(|source| RedbOpErr::RemoveRecord { source })
    }

    pub fn open_read_multimap_table<K: Key + 'static, V: Key + 'static>(
        read: &ReadTransaction,
        definition: MultimapTableDefinition<'_, K, V>,
    ) -> Result<ReadOnlyMultimapTable<K, V>, RedbOpErr> {
        read.open_multimap_table(definition)
            .map_err(|source| RedbOpErr::OpenReadMultimapTable { source })
    }

    pub fn open_write_multimap_table<'txn, K: Key + 'static, V: Key + 'static>(
        write: &'txn WriteTransaction,
        definition: MultimapTableDefinition<'_, K, V>,
    ) -> Result<MultimapTable<'txn, K, V>, RedbOpErr> {
        write
            .open_multimap_table(definition)
            .map_err(|source| RedbOpErr::OpenWriteMultimapTable { source })
    }

    /// Returns all values associated with `key` from a read transaction.
    ///
    /// Individual iterator items are still `Result<AccessGuard<_>, StorageError>`;
    /// the caller should map those iteration errors into its operation context.
    pub fn get_from_read_multimap_table<'key, K: Key + 'static, V: Key + 'static>(
        table: &ReadOnlyMultimapTable<K, V>,
        key: K::SelfType<'key>,
    ) -> Result<MultimapValue<'static, V>, RedbOpErr> {
        table
            .get(key)
            .map_err(|source| RedbOpErr::ReadMultimap { source })
    }

    /// Returns all values associated with `key` from a write transaction.
    pub fn get_from_write_multimap_table<'table, 'txn, 'key, K: Key + 'static, V: Key + 'static>(
        table: &'table MultimapTable<'txn, K, V>,
        key: K::SelfType<'key>,
    ) -> Result<MultimapValue<'table, V>, RedbOpErr> {
        ReadableMultimapTable::get(table, key).map_err(|source| RedbOpErr::ReadMultimap { source })
    }

    /// Inserts one `key -> value` pair.
    ///
    /// Returns `false` when this call inserted a new pair, or `true` when the pair
    /// was already present.
    pub fn insert_multimap_record<'key, 'value, K: Key + 'static, V: Key + 'static>(
        table: &mut MultimapTable<'_, K, V>,
        key: K::SelfType<'key>,
        value: V::SelfType<'value>,
    ) -> Result<bool, RedbOpErr> {
        table
            .insert(key, value)
            .map_err(|source| RedbOpErr::WriteMultimap { source })
    }

    /// Removes one `key -> value` pair.
    ///
    /// Returns `false` when the pair existed and was removed.
    pub fn remove_multimap_record<'key, 'value, K: Key + 'static, V: Key + 'static>(
        table: &mut MultimapTable<'_, K, V>,
        key: K::SelfType<'key>,
        value: V::SelfType<'value>,
    ) -> Result<bool, RedbOpErr> {
        table
            .remove(key, value)
            .map_err(|source| RedbOpErr::RemoveMultimap { source })
    }

    /// Removes every value associated with `key` and returns an iterator over the
    /// removed values.
    pub fn remove_all_multimap_records<'table, 'txn, 'key, K: Key + 'static, V: Key + 'static>(
        table: &'table mut MultimapTable<'txn, K, V>,
        key: K::SelfType<'key>,
    ) -> Result<MultimapValue<'table, V>, RedbOpErr> {
        table
            .remove_all(key)
            .map_err(|source| RedbOpErr::RemoveMultimap { source })
    }
}
