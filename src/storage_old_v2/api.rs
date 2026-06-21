use super::*;

pub(super) struct Db {
    inner: ::redb::Database,
}

impl Db {
    pub const DEFAULT_DB_PATH: &'static str = "default.redb";

    pub fn create() -> Result<Self, StorageError> {
        Self::create_at(Self::DEFAULT_DB_PATH)
    }

    pub fn create_at(path: impl AsRef<std::path::Path>) -> Result<Self, StorageError> {
        Ok(Self {
            inner: redb_backend::Db::create_at(path.as_ref())?,
        })
    }

    pub fn read(&self) -> Result<ReadTransaction, StorageError> {
        Ok(ReadTransaction {
            inner: self.inner.read()?,
        })
    }

    pub fn write(&self) -> Result<WriteTransaction, StorageError> {
        Ok(WriteTransaction {
            inner: self.inner.write()?,
        })
    }
}

pub struct ReadTransaction {
    inner: redb_backend::ReadTransaction,
}

impl ReadTransaction {
    pub fn try_get<T: Record>(&self, key: &T::Key) -> Result<TryGet<T>, CrudErr> {
        self.inner.try_get(key)
    }

    pub fn try_get_multi<T: MultimapRecord>(
        &self,
        key: &T::Key,
    ) -> Result<TryGet<Vec<T>>, CrudErr> {
        self.inner.try_get_multi(key)
    }
}

pub struct WriteTransaction {
    inner: redb_backend::WriteTransaction,
}

impl WriteTransaction {
    pub fn try_get<T: Record>(&self, key: &T::Key) -> Result<TryGet<T>, CrudErr> {
        self.inner.try_get(key)
    }

    pub fn try_insert<T: Record>(&self, key: &T::Key, value: &T) -> Result<TryInsert, CrudErr> {
        self.inner.try_insert(key, value)
    }

    pub fn try_insert_multi<T: MultimapRecord>(
        &self,
        key: &T::Key,
        value: &T,
    ) -> Result<TryInsert, CrudErr> {
        self.inner.try_insert_multi(key, value)
    }

    pub fn commit(self) -> Result<(), StorageError> {
        self.inner.commit()
    }
}

pub trait StorageKey:
    serde::Serialize + serde::de::DeserializeOwned + Clone + Ord + 'static
{
}

impl<T> StorageKey for T where
    T: serde::Serialize + serde::de::DeserializeOwned + Clone + Ord + 'static
{
}

pub trait Record: serde::Serialize + serde::de::DeserializeOwned + Sized + 'static {
    type Key: StorageKey;

    const TABLE_NAME: &'static str;
    const SCHEMA_VERSION: u64 = 1;
}

pub trait MultimapRecord: StorageKey {
    type Key: StorageKey;

    const TABLE_NAME: &'static str;
    const SCHEMA_VERSION: u64 = 1;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TryGet<T> {
    Found(T),
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TryInsert {
    Inserted,
    AlreadyExists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TryUpdate {
    Updated,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TryRemove<T> {
    Removed(T),
    NotFound,
}
