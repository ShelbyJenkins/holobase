use super::{
    api::{MultimapRecord, Record, TryGet, TryInsert},
    encoding,
};
use redb::{ReadableDatabase as _, ReadableMultimapTable as _, ReadableTable as _};

const TYPE_NAMESPACE: &str = "larder::storage::redb";

#[derive(Debug, thiserror::Error)]
#[error("{operation} failed: {message}")]
pub struct StorageError {
    operation: &'static str,
    message: String,
}

impl StorageError {
    fn new(operation: &'static str, source: impl core::fmt::Display) -> Self {
        Self {
            operation,
            message: source.to_string(),
        }
    }

    pub const fn operation(&self) -> &'static str {
        self.operation
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{operation} on table '{table_name}' failed during {stage}: {message}")]
pub struct CrudErr {
    table_name: &'static str,
    operation: &'static str,
    stage: &'static str,
    message: String,
}

impl CrudErr {
    fn new(
        operation: &'static str,
        table_name: &'static str,
        stage: &'static str,
        source: impl core::fmt::Display,
    ) -> Self {
        Self {
            table_name,
            operation,
            stage,
            message: source.to_string(),
        }
    }

    pub const fn table_name(&self) -> &'static str {
        self.table_name
    }

    pub const fn operation(&self) -> &'static str {
        self.operation
    }

    pub const fn stage(&self) -> &'static str {
        self.stage
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

pub(super) struct Db {
    inner: ::redb::Database,
}

pub(super) struct ReadTransaction {
    inner: ::redb::ReadTransaction,
}

pub(super) struct WriteTransaction {
    inner: ::redb::WriteTransaction,
}

impl Db {
    pub(super) fn create_at(path: &std::path::Path) -> Result<Self, StorageError> {
        let inner = ::redb::Database::create(path)
            .map_err(|source| StorageError::new("create database", source))?;

        Ok(Self { inner })
    }

    pub(super) fn read(&self) -> Result<ReadTransaction, StorageError> {
        let inner = self
            .inner
            .begin_read()
            .map_err(|source| StorageError::new("begin read transaction", source))?;

        Ok(ReadTransaction { inner })
    }

    pub(super) fn write(&self) -> Result<WriteTransaction, StorageError> {
        let inner = self
            .inner
            .begin_write()
            .map_err(|source| StorageError::new("begin write transaction", source))?;

        Ok(WriteTransaction { inner })
    }
}

impl ReadTransaction {
    pub(super) fn try_get<T: Record>(&self, key: &T::Key) -> Result<TryGet<T>, CrudErr> {
        let key = Encoded::<SingleKey<T>>::encode(key)
            .map_err(|source| CrudErr::new("get", T::TABLE_NAME, "encode key", source))?;

        let table = match self.inner.open_table(SingleKey::<T>::definition()) {
            Ok(table) => table,
            Err(::redb::TableError::TableDoesNotExist(_)) => return Ok(TryGet::NotFound),
            Err(source) => {
                return Err(CrudErr::new("get", T::TABLE_NAME, "open table", source));
            }
        };

        let stored = table
            .get(&key)
            .map_err(|source| CrudErr::new("get", T::TABLE_NAME, "read record", source))?;

        match stored {
            Some(stored) => {
                let stored = stored.value();
                let value = stored.decode().map_err(|source| {
                    CrudErr::new("get", T::TABLE_NAME, "decode record", source)
                })?;

                Ok(TryGet::Found(value))
            }
            None => Ok(TryGet::NotFound),
        }
    }

    pub(super) fn try_get_multi<T: MultimapRecord>(
        &self,
        key: &T::Key,
    ) -> Result<TryGet<Vec<T>>, CrudErr> {
        let key = Encoded::<MultiKey<T>>::encode(key)
            .map_err(|source| CrudErr::new("get", T::TABLE_NAME, "encode key", source))?;

        let table = match self.inner.open_multimap_table(MultiKey::<T>::definition()) {
            Ok(table) => table,
            Err(::redb::TableError::TableDoesNotExist(_)) => return Ok(TryGet::NotFound),
            Err(source) => {
                return Err(CrudErr::new(
                    "get",
                    T::TABLE_NAME,
                    "open multimap table",
                    source,
                ));
            }
        };

        let stored_values = table
            .get(&key)
            .map_err(|source| CrudErr::new("get", T::TABLE_NAME, "read multimap values", source))?;

        let mut values = Vec::new();

        for stored in stored_values {
            let stored = stored.map_err(|source| {
                CrudErr::new("get", T::TABLE_NAME, "iterate multimap values", source)
            })?;
            let stored = stored.value();
            let value = stored.decode().map_err(|source| {
                CrudErr::new("get", T::TABLE_NAME, "decode multimap value", source)
            })?;

            values.push(value);
        }

        if values.is_empty() {
            Ok(TryGet::NotFound)
        } else {
            Ok(TryGet::Found(values))
        }
    }
}

impl WriteTransaction {
    pub(super) fn try_get<T: Record>(&self, key: &T::Key) -> Result<TryGet<T>, CrudErr> {
        let key = Encoded::<SingleKey<T>>::encode(key)
            .map_err(|source| CrudErr::new("get", T::TABLE_NAME, "encode key", source))?;

        let table = self
            .inner
            .open_table(SingleKey::<T>::definition())
            .map_err(|source| CrudErr::new("get", T::TABLE_NAME, "open table", source))?;

        let stored = table
            .get(&key)
            .map_err(|source| CrudErr::new("get", T::TABLE_NAME, "read record", source))?;

        match stored {
            Some(stored) => {
                let stored = stored.value();
                let value = stored.decode().map_err(|source| {
                    CrudErr::new("get", T::TABLE_NAME, "decode record", source)
                })?;

                Ok(TryGet::Found(value))
            }
            None => Ok(TryGet::NotFound),
        }
    }

    pub(super) fn try_insert<T: Record>(
        &self,
        key: &T::Key,
        value: &T,
    ) -> Result<TryInsert, CrudErr> {
        let key = Encoded::<SingleKey<T>>::encode(key)
            .map_err(|source| CrudErr::new("insert", T::TABLE_NAME, "encode key", source))?;
        let value = Encoded::<SingleValue<T>>::encode(value)
            .map_err(|source| CrudErr::new("insert", T::TABLE_NAME, "encode record", source))?;

        let mut table = self
            .inner
            .open_table(SingleKey::<T>::definition())
            .map_err(|source| CrudErr::new("insert", T::TABLE_NAME, "open table", source))?;

        let already_exists = table
            .get(&key)
            .map_err(|source| CrudErr::new("insert", T::TABLE_NAME, "check record", source))?
            .is_some();

        if already_exists {
            return Ok(TryInsert::AlreadyExists);
        }

        table
            .insert(&key, &value)
            .map_err(|source| CrudErr::new("insert", T::TABLE_NAME, "write record", source))?;

        Ok(TryInsert::Inserted)
    }

    pub(super) fn try_insert_multi<T: MultimapRecord>(
        &self,
        key: &T::Key,
        value: &T,
    ) -> Result<TryInsert, CrudErr> {
        let key = Encoded::<MultiKey<T>>::encode(key)
            .map_err(|source| CrudErr::new("insert", T::TABLE_NAME, "encode key", source))?;
        let value = Encoded::<MultiValue<T>>::encode(value).map_err(|source| {
            CrudErr::new("insert", T::TABLE_NAME, "encode multimap value", source)
        })?;

        let mut table = self
            .inner
            .open_multimap_table(MultiKey::<T>::definition())
            .map_err(|source| {
                CrudErr::new("insert", T::TABLE_NAME, "open multimap table", source)
            })?;

        let already_exists = table.insert(&key, &value).map_err(|source| {
            CrudErr::new("insert", T::TABLE_NAME, "write multimap value", source)
        })?;

        if already_exists {
            Ok(TryInsert::AlreadyExists)
        } else {
            Ok(TryInsert::Inserted)
        }
    }

    pub(super) fn commit(self) -> Result<(), StorageError> {
        self.inner
            .commit()
            .map_err(|source| StorageError::new("commit write transaction", source))
    }
}

trait WireType: 'static {
    type Domain: serde::Serialize + serde::de::DeserializeOwned + 'static;

    fn type_name() -> String;
}

trait OrderedWireType: WireType
where
    Self::Domain: Ord,
{
}

struct SingleKey<T>(std::marker::PhantomData<fn() -> T>);
struct SingleValue<T>(std::marker::PhantomData<fn() -> T>);
struct MultiKey<T>(std::marker::PhantomData<fn() -> T>);
struct MultiValue<T>(std::marker::PhantomData<fn() -> T>);

struct Encoded<S: WireType> {
    bytes: Vec<u8>,
    marker: std::marker::PhantomData<fn() -> S>,
}

impl<S: WireType> Encoded<S> {
    fn encode(value: &S::Domain) -> Result<Self, encoding::EncodeError> {
        Ok(Self {
            bytes: encoding::encode(value)?,
            marker: std::marker::PhantomData,
        })
    }

    fn decode(&self) -> Result<S::Domain, encoding::DecodeError> {
        encoding::decode(&self.bytes)
    }

    fn from_raw(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            marker: std::marker::PhantomData,
        }
    }
}

impl<S: WireType> core::fmt::Debug for Encoded<S> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("Encoded")
            .field("len", &self.bytes.len())
            .finish()
    }
}

impl<S: WireType> ::redb::Value for Encoded<S> {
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
        &value.bytes
    }

    fn type_name() -> ::redb::TypeName {
        ::redb::TypeName::new(&S::type_name())
    }
}

impl<S> ::redb::Key for Encoded<S>
where
    S: OrderedWireType,
    S::Domain: Ord,
{
    fn compare(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        match (
            encoding::decode::<S::Domain>(left),
            encoding::decode::<S::Domain>(right),
        ) {
            (Ok(left), Ok(right)) => left.cmp(&right),
            (Ok(_), Err(_)) => core::cmp::Ordering::Less,
            (Err(_), Ok(_)) => core::cmp::Ordering::Greater,
            (Err(_), Err(_)) => left.cmp(right),
        }
    }
}

impl<T: Record> WireType for SingleKey<T> {
    type Domain = T::Key;

    fn type_name() -> String {
        format!(
            "{TYPE_NAMESPACE}::single-key<table={},schema={},codec={}>",
            T::TABLE_NAME,
            T::SCHEMA_VERSION,
            encoding::CODEC_ID,
        )
    }
}

impl<T: Record> OrderedWireType for SingleKey<T> {}

impl<T: Record> WireType for SingleValue<T> {
    type Domain = T;

    fn type_name() -> String {
        format!(
            "{TYPE_NAMESPACE}::single-value<table={},schema={},codec={}>",
            T::TABLE_NAME,
            T::SCHEMA_VERSION,
            encoding::CODEC_ID,
        )
    }
}

impl<T: MultimapRecord> WireType for MultiKey<T> {
    type Domain = T::Key;

    fn type_name() -> String {
        format!(
            "{TYPE_NAMESPACE}::multi-key<table={},schema={},codec={}>",
            T::TABLE_NAME,
            T::SCHEMA_VERSION,
            encoding::CODEC_ID,
        )
    }
}

impl<T: MultimapRecord> OrderedWireType for MultiKey<T> {}

impl<T: MultimapRecord> WireType for MultiValue<T> {
    type Domain = T;

    fn type_name() -> String {
        format!(
            "{TYPE_NAMESPACE}::multi-value<table={},schema={},codec={}>",
            T::TABLE_NAME,
            T::SCHEMA_VERSION,
            encoding::CODEC_ID,
        )
    }
}

impl<T: MultimapRecord> OrderedWireType for MultiValue<T> {}

impl<T: Record> SingleKey<T> {
    fn definition() -> ::redb::TableDefinition<'static, Encoded<Self>, Encoded<SingleValue<T>>> {
        ::redb::TableDefinition::new(T::TABLE_NAME)
    }
}

impl<T: MultimapRecord> MultiKey<T> {
    fn definition(
    ) -> ::redb::MultimapTableDefinition<'static, Encoded<Self>, Encoded<MultiValue<T>>> {
        ::redb::MultimapTableDefinition::new(T::TABLE_NAME)
    }
}
