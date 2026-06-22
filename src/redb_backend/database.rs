//! RedbDber - redb database adapter
//! =================================
//!
//! Owns database opening, shared backend values, physical table inventory,
//! and redb error translation.

use super::ReadTransaction;

/// A redb database handle confined to the backend boundary.
pub(crate) struct Db {
    pub(super) inner: ::redb::Database,
}

impl Db {
    pub(crate) fn create_new(path: impl AsRef<std::path::Path>) -> Result<Self, BackendErr> {
        let path = path.as_ref();
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|source| BackendErr::io(Operation::CreateNewDatabase, source))?;
        let inner = ::redb::Database::builder()
            .create_file(file)
            .map_err(|source| BackendErr::database(Operation::CreateNewDatabase, source))?;

        Ok(Self { inner })
    }

    pub(crate) fn open_existing(path: impl AsRef<std::path::Path>) -> Result<Self, BackendErr> {
        let inner = ::redb::Database::open(path)
            .map_err(|source| BackendErr::database(Operation::OpenExistingDatabase, source))?;

        Ok(Self { inner })
    }

    pub(crate) fn open_or_create(path: impl AsRef<std::path::Path>) -> Result<Self, BackendErr> {
        let inner = ::redb::Database::create(path)
            .map_err(|source| BackendErr::database(Operation::OpenOrCreateDatabase, source))?;

        Ok(Self { inner })
    }

    pub(crate) fn begin_read(&self) -> Result<ReadTransaction, BackendErr> {
        ReadTransaction::new(&self)
    }

    pub(crate) fn inventory(&self) -> Result<PhysicalTableInventory, BackendErr> {
        PhysicalTableInventory::from_read(&self)
    }
}

/// The owned names of every physical single-value and multimap table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PhysicalTableInventory {
    pub(super) tables: std::collections::BTreeSet<String>,
    pub(super) multimap_tables: std::collections::BTreeSet<String>,
}

impl PhysicalTableInventory {
    fn from_read(db: &super::Db) -> Result<Self, BackendErr> {
        let transaction = db.begin_read()?;
        let tables = transaction
            .inner
            .list_tables()
            .map_err(|source| BackendErr::storage(Operation::Inventory, None, source))?
            .map(|table| ::redb::TableHandle::name(&table).to_owned())
            .collect();
        let multimap_tables = transaction
            .inner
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

/// The backend operation that was active when a failure occurred.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operation {
    CreateNewDatabase,
    OpenExistingDatabase,
    OpenOrCreateDatabase,
    BeginRead,
    BeginWrite,
    CloseRead,
    CommitWrite,
    AbortWrite,
    Inventory,
    OpenTable,
    CreateTable,
    Get,
    Insert,
    Remove,
}

/// A redb-independent classification of a backend failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureKind {
    DatabaseAlreadyOpen,
    RepairAborted,
    UpgradeRequired { file_format: u8 },
    TransactionInProgress,
    Corrupted,
    ValueTooLarge { bytes: usize },
    Io { kind: std::io::ErrorKind },
    PreviousIo,
    DatabaseClosed,
    LockPoisoned,
    ReadTransactionStillInUse,
    TableTypeMismatch,
    TableIsMultimap,
    TableIsNotMultimap,
    TypeDefinitionChanged,
    TableDoesNotExist,
    TableExists,
    TableAlreadyOpen,
    InvalidTableName,
    Other,
}

/// A contextual backend failure that keeps redb types out of caller signatures.
#[derive(Debug)]
pub(crate) struct BackendErr {
    operation: Operation,
    table_name: Option<String>,
    kind: FailureKind,
    message: String,
    source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

/// A copied redb value whose bytes no longer borrow from a guard or transaction.
pub(crate) struct OwnedValue<V: ::redb::Value + 'static> {
    bytes: Vec<u8>,
    value: std::marker::PhantomData<fn() -> V>,
}

impl<V: ::redb::Value + 'static> OwnedValue<V> {
    pub(super) fn copy_from_guard(guard: &::redb::AccessGuard<'_, V>) -> Self {
        let value = guard.value();
        let bytes = V::as_bytes(&value);

        Self {
            bytes: bytes.as_ref().to_vec(),
            value: std::marker::PhantomData,
        }
    }

    pub(crate) fn value(&self) -> V::SelfType<'_> {
        V::from_bytes(&self.bytes)
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

impl<V: ::redb::Value + 'static> std::fmt::Debug for OwnedValue<V> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OwnedValue")
            .field("len", &self.bytes.len())
            .finish()
    }
}

impl PhysicalTableInventory {
    pub(crate) fn is_empty(&self) -> bool {
        self.tables.is_empty() && self.multimap_tables.is_empty()
    }

    pub(crate) fn contains_table(&self, name: &str) -> bool {
        self.tables.contains(name)
    }

    pub(crate) fn contains_multimap_table(&self, name: &str) -> bool {
        self.multimap_tables.contains(name)
    }

    pub(crate) fn table_names(&self) -> impl Iterator<Item = &str> {
        self.tables.iter().map(String::as_str)
    }

    pub(crate) fn multimap_table_names(&self) -> impl Iterator<Item = &str> {
        self.multimap_tables.iter().map(String::as_str)
    }
}

impl BackendErr {
    pub(super) fn validate_table_name(operation: Operation, name: &str) -> Result<(), Self> {
        if name.is_empty() {
            return Err(Self::without_source(
                operation,
                None,
                FailureKind::InvalidTableName,
                "table name must not be empty",
            ));
        }

        Ok(())
    }

    fn io(operation: Operation, source: std::io::Error) -> Self {
        let message = source.to_string();

        Self {
            operation,
            table_name: None,
            kind: FailureKind::Io {
                kind: source.kind(),
            },
            message,
            source: Some(Box::new(source)),
        }
    }

    fn database(operation: Operation, source: ::redb::DatabaseError) -> Self {
        let kind = match &source {
            ::redb::DatabaseError::DatabaseAlreadyOpen => FailureKind::DatabaseAlreadyOpen,
            ::redb::DatabaseError::RepairAborted => FailureKind::RepairAborted,
            ::redb::DatabaseError::UpgradeRequired(file_format) => FailureKind::UpgradeRequired {
                file_format: *file_format,
            },
            ::redb::DatabaseError::TransactionInProgress => FailureKind::TransactionInProgress,
            ::redb::DatabaseError::Storage(source) => Self::storage_kind(source),
            _ => FailureKind::Other,
        };

        Self::with_source(operation, None, kind, source)
    }

    pub(super) fn transaction(operation: Operation, source: ::redb::TransactionError) -> Self {
        let kind = match &source {
            ::redb::TransactionError::Storage(source) => Self::storage_kind(source),
            ::redb::TransactionError::ReadTransactionStillInUse(_) => {
                FailureKind::ReadTransactionStillInUse
            }
            _ => FailureKind::Other,
        };

        Self::with_source(operation, None, kind, source)
    }

    pub(super) fn table(
        operation: Operation,
        table_name: &str,
        source: ::redb::TableError,
    ) -> Self {
        let kind = match &source {
            ::redb::TableError::TableTypeMismatch { .. } => FailureKind::TableTypeMismatch,
            ::redb::TableError::TableIsMultimap(_) => FailureKind::TableIsMultimap,
            ::redb::TableError::TableIsNotMultimap(_) => FailureKind::TableIsNotMultimap,
            ::redb::TableError::TypeDefinitionChanged { .. } => FailureKind::TypeDefinitionChanged,
            ::redb::TableError::TableDoesNotExist(_) => FailureKind::TableDoesNotExist,
            ::redb::TableError::TableExists(_) => FailureKind::TableExists,
            ::redb::TableError::TableAlreadyOpen(_, _) => FailureKind::TableAlreadyOpen,
            ::redb::TableError::Storage(source) => Self::storage_kind(source),
            _ => FailureKind::Other,
        };

        Self::with_source(operation, Some(table_name), kind, source)
    }

    pub(super) fn storage(
        operation: Operation,
        table_name: Option<&str>,
        source: ::redb::StorageError,
    ) -> Self {
        let kind = Self::storage_kind(&source);

        Self::with_source(operation, table_name, kind, source)
    }

    pub(super) fn commit(operation: Operation, source: ::redb::CommitError) -> Self {
        let kind = match &source {
            ::redb::CommitError::Storage(source) => Self::storage_kind(source),
            _ => FailureKind::Other,
        };

        Self::with_source(operation, None, kind, source)
    }

    fn storage_kind(source: &::redb::StorageError) -> FailureKind {
        match source {
            ::redb::StorageError::Corrupted(_) => FailureKind::Corrupted,
            ::redb::StorageError::ValueTooLarge(bytes) => {
                FailureKind::ValueTooLarge { bytes: *bytes }
            }
            ::redb::StorageError::Io(source) => FailureKind::Io {
                kind: source.kind(),
            },
            ::redb::StorageError::PreviousIo => FailureKind::PreviousIo,
            ::redb::StorageError::DatabaseClosed => FailureKind::DatabaseClosed,
            ::redb::StorageError::LockPoisoned(_) => FailureKind::LockPoisoned,
            _ => FailureKind::Other,
        }
    }

    fn with_source(
        operation: Operation,
        table_name: Option<&str>,
        kind: FailureKind,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        let message = source.to_string();

        Self {
            operation,
            table_name: table_name.map(str::to_owned),
            kind,
            message,
            source: Some(Box::new(source)),
        }
    }

    pub(super) fn without_source(
        operation: Operation,
        table_name: Option<&str>,
        kind: FailureKind,
        message: impl Into<String>,
    ) -> Self {
        Self {
            operation,
            table_name: table_name.map(str::to_owned),
            kind,
            message: message.into(),
            source: None,
        }
    }

    pub(crate) const fn operation(&self) -> Operation {
        self.operation
    }

    pub(crate) const fn kind(&self) -> FailureKind {
        self.kind
    }

    pub(crate) fn table_name(&self) -> Option<&str> {
        self.table_name.as_deref()
    }

    pub(crate) fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for BackendErr {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.table_name {
            Some(table_name) => write!(
                formatter,
                "{} on table '{}' failed: {}",
                self.operation, table_name, self.message
            ),
            None => write!(formatter, "{} failed: {}", self.operation, self.message),
        }
    }
}

impl std::error::Error for BackendErr {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

impl std::fmt::Display for Operation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::CreateNewDatabase => "create new database",
            Self::OpenExistingDatabase => "open existing database",
            Self::OpenOrCreateDatabase => "open or create database",
            Self::BeginRead => "begin read transaction",
            Self::BeginWrite => "begin write transaction",
            Self::CloseRead => "close read transaction",
            Self::CommitWrite => "commit write transaction",
            Self::AbortWrite => "abort write transaction",
            Self::Inventory => "inventory physical tables",
            Self::OpenTable => "open table",
            Self::CreateTable => "create table",
            Self::Get => "read value",
            Self::Insert => "insert value",
            Self::Remove => "remove value",
        })
    }
}
