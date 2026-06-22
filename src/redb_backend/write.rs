//! RedbDber - redb writes
//! ======================
//!
//! Owns write transactions, table opening and creation, mutation, and commit.

use super::{BackendErr, Db, FailureKind, Operation, OwnedValue, PhysicalTableInventory};

/// A backend-owned transaction that publishes changes only on commit.
pub(crate) struct WriteTransaction {
    inner: ::redb::WriteTransaction,
}

/// A single-value table opened from a write transaction.
pub(crate) struct WriteTable<'transaction, K: ::redb::Key + 'static, V: ::redb::Value + 'static> {
    inner: ::redb::Table<'transaction, K, V>,
    name: String,
}

impl Db {
    pub(crate) fn begin_write(&self) -> Result<WriteTransaction, BackendErr> {
        let inner = self
            .inner
            .begin_write()
            .map_err(|source| BackendErr::transaction(Operation::BeginWrite, source))?;

        Ok(WriteTransaction { inner })
    }
}

impl WriteTransaction {
    pub(crate) fn inventory(&self) -> Result<PhysicalTableInventory, BackendErr> {
        PhysicalTableInventory::from_write(&self.inner)
    }

    pub(crate) fn open_table<'transaction, K: ::redb::Key + 'static, V: ::redb::Value + 'static>(
        &'transaction self,
        name: &str,
    ) -> Result<Option<WriteTable<'transaction, K, V>>, BackendErr> {
        BackendErr::validate_table_name(Operation::OpenTable, name)?;
        let inventory = self.inventory()?;

        if !inventory.contains_table(name) && !inventory.contains_multimap_table(name) {
            return Ok(None);
        }

        let definition = ::redb::TableDefinition::<K, V>::new(name);
        let inner = self
            .inner
            .open_table(definition)
            .map_err(|source| BackendErr::table(Operation::OpenTable, name, source))?;

        Ok(Some(WriteTable {
            inner,
            name: name.to_owned(),
        }))
    }

    pub(crate) fn create_table<
        'transaction,
        K: ::redb::Key + 'static,
        V: ::redb::Value + 'static,
    >(
        &'transaction self,
        name: &str,
    ) -> Result<WriteTable<'transaction, K, V>, BackendErr> {
        BackendErr::validate_table_name(Operation::CreateTable, name)?;
        let inventory = self.inventory()?;

        if inventory.contains_table(name) || inventory.contains_multimap_table(name) {
            return Err(BackendErr::without_source(
                Operation::CreateTable,
                Some(name),
                FailureKind::TableExists,
                "a physical table with this name already exists",
            ));
        }

        let definition = ::redb::TableDefinition::<K, V>::new(name);
        let inner = self
            .inner
            .open_table(definition)
            .map_err(|source| BackendErr::table(Operation::CreateTable, name, source))?;

        Ok(WriteTable {
            inner,
            name: name.to_owned(),
        })
    }

    pub(crate) fn commit(self) -> Result<(), BackendErr> {
        self.inner
            .commit()
            .map_err(|source| BackendErr::commit(Operation::CommitWrite, source))
    }

    pub(crate) fn abort(self) -> Result<(), BackendErr> {
        self.inner
            .abort()
            .map_err(|source| BackendErr::storage(Operation::AbortWrite, None, source))
    }
}

impl<'transaction, K: ::redb::Key + 'static, V: ::redb::Value + 'static>
    WriteTable<'transaction, K, V>
{
    pub(crate) fn insert<'key, 'value>(
        &mut self,
        key: impl std::borrow::Borrow<K::SelfType<'key>>,
        value: impl std::borrow::Borrow<V::SelfType<'value>>,
    ) -> Result<Option<OwnedValue<V>>, BackendErr> {
        let previous = self
            .inner
            .insert(key, value)
            .map_err(|source| BackendErr::storage(Operation::Insert, Some(&self.name), source))?;

        Ok(previous.as_ref().map(OwnedValue::copy_from_guard))
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn get<'key>(
        &self,
        key: impl std::borrow::Borrow<K::SelfType<'key>>,
    ) -> Result<Option<OwnedValue<V>>, BackendErr> {
        let stored = ::redb::ReadableTable::get(&self.inner, key)
            .map_err(|source| BackendErr::storage(Operation::Get, Some(&self.name), source))?;

        Ok(stored.as_ref().map(OwnedValue::copy_from_guard))
    }

    pub(crate) fn remove<'key>(
        &mut self,
        key: impl std::borrow::Borrow<K::SelfType<'key>>,
    ) -> Result<Option<OwnedValue<V>>, BackendErr> {
        let removed = self
            .inner
            .remove(key)
            .map_err(|source| BackendErr::storage(Operation::Remove, Some(&self.name), source))?;

        Ok(removed.as_ref().map(OwnedValue::copy_from_guard))
    }
}

impl PhysicalTableInventory {
    fn from_write(transaction: &::redb::WriteTransaction) -> Result<Self, BackendErr> {
        let tables = transaction
            .list_tables()
            .map_err(|source| BackendErr::storage(Operation::Inventory, None, source))?
            .map(|table| ::redb::TableHandle::name(&table).to_owned())
            .collect();
        let multimap_tables = transaction
            .list_multimap_tables()
            .map_err(|source| BackendErr::storage(Operation::Inventory, None, source))?
            .map(|table| ::redb::MultimapTableHandle::name(&table).to_owned())
            .collect();

        Ok(Self {
            tables,
            multimap_tables,
        })
    }
}
