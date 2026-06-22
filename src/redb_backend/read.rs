//! RedbDber - redb reads
//! =====================
//!
//! Owns read transactions, existing-table opening, and typed read operations.

use super::{BackendErr, Db, Operation, OwnedValue, PhysicalTableInventory};

/// A backend-owned consistent read snapshot.
pub(crate) struct ReadTransaction {
    pub(crate) inner: ::redb::ReadTransaction,
}

impl ReadTransaction {
    pub(crate) fn new(db: &super::Db) -> Result<ReadTransaction, BackendErr> {
        let inner = ::redb::ReadableDatabase::begin_read(&db.inner)
            .map_err(|source| BackendErr::transaction(Operation::BeginRead, source))?;
        Ok(ReadTransaction { inner })
    }

    pub(crate) fn open_table<'transaction, K: ::redb::Key + 'static, V: ::redb::Value + 'static>(
        &'transaction self,
        name: &str,
    ) -> Result<Option<ReadTable<'transaction, K, V>>, BackendErr> {
        BackendErr::validate_table_name(Operation::OpenTable, name)?;
        let definition = ::redb::TableDefinition::<K, V>::new(name);

        match self.inner.open_table(definition) {
            Ok(inner) => Ok(Some(ReadTable {
                inner,
                name: name.to_owned(),
                transaction: std::marker::PhantomData,
            })),
            Err(::redb::TableError::TableDoesNotExist(_)) => Ok(None),
            Err(source) => Err(BackendErr::table(Operation::OpenTable, name, source)),
        }
    }

    pub(crate) fn close(self) -> Result<(), BackendErr> {
        self.inner
            .close()
            .map_err(|source| BackendErr::transaction(Operation::CloseRead, source))
    }
}

/// An existing single-value table opened from a read transaction.
pub(crate) struct ReadTable<'transaction, K: ::redb::Key + 'static, V: ::redb::Value + 'static> {
    inner: ::redb::ReadOnlyTable<K, V>,
    name: String,
    transaction: std::marker::PhantomData<&'transaction ReadTransaction>,
}

impl<'transaction, K: ::redb::Key + 'static, V: ::redb::Value + 'static>
    ReadTable<'transaction, K, V>
{
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn get<'key>(
        &self,
        key: impl std::borrow::Borrow<K::SelfType<'key>>,
    ) -> Result<Option<OwnedValue<V>>, BackendErr> {
        let stored = self
            .inner
            .get(key)
            .map_err(|source| BackendErr::storage(Operation::Get, Some(&self.name), source))?;

        Ok(stored.as_ref().map(OwnedValue::copy_from_guard))
    }
}
