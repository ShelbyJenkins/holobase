//! Holobase - Databases and transactions
//! ======================================
//!
//! Opens and creates database files, and starts the transactions that their
//! tables are read and written in.

mod opening;
mod shared;

use self::opening::{OpenMode, OpeningFile};
use super::{
    Sealed, TableErr,
    table::{TableCheck, TableSpec},
};
use crate::identity::Ident;
use ::redb::{
    CompactionMode, ConcurrencyMode, DatabaseError, Key, MultimapTableDefinition,
    MultimapTableHandle, ReadableDatabase, ReadableMultimapTable, ReadableTable, StorageError,
    TableDefinition, TableError, TableHandle, Value, backends::FileBackend,
};
use core::{
    cell::Cell,
    num::NonZeroU64,
    sync::atomic::{AtomicBool, Ordering},
};
use std::{
    collections::HashSet,
    fs::OpenOptions,
    io::ErrorKind,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::Arc,
};

pub use shared::SharedOpenErr;

/// A database operation failure.
#[derive(Debug, thiserror::Error)]
pub enum DatabaseErr {
    #[error("the database file already exists")]
    FileExists,
    #[error("the database file or its folder does not exist")]
    FileMissing,
    #[error("the database file is damaged: {message}")]
    FileDamaged { message: String },
    #[error("the database file has no valid holobase marker")]
    FileForeign,
    #[error("the database file has format {found} instead of {}", Database::FORMAT)]
    FileFormat { found: u64 },
    #[error("the database file belongs to {found:?} instead of {expected:?}")]
    FileIdentity {
        expected: &'static str,
        found: String,
    },
    #[error("the application database has version {stored} instead of {declared}")]
    DatabaseVersion {
        stored: NonZeroU64,
        declared: NonZeroU64,
    },
    #[error("the database is already open")]
    AlreadyOpen,
    #[error("a stored table differs from its declaration: {message}")]
    TableChanged { message: String },
    #[error("{stored} is now declared as {declared}, opening with `reconcile` changes its indexes")]
    IndexesChanged {
        stored: String,
        declared: &'static str,
    },
    #[error("the index table {index} is missing, opening with `reconcile` creates and fills it")]
    IndexMissing { index: String },
    #[error(
        "records {:?} and {:?} of {table} have the same {}, so it cannot be unique",
        .keys[0], .keys[1], .field.encode()
    )]
    ValueShared {
        table: &'static str,
        field: Ident<'static>,
        /// The keys of both records as they are stored. `Storable::view` reads them.
        keys: Box<[Vec<u8>; 2]>,
    },
    #[error("nothing was stored: an earlier write of this transaction failed")]
    WriteFailed,
    #[error("database operation {operation} failed: {message}")]
    Backend {
        operation: &'static str,
        message: String,
    },
}

impl DatabaseErr {
    pub(crate) fn backend(operation: &'static str, error: impl core::fmt::Display) -> Self {
        Self::Backend {
            operation,
            message: error.to_string(),
        }
    }

    fn database(error: DatabaseError) -> Self {
        match error {
            DatabaseError::DatabaseAlreadyOpen => Self::AlreadyOpen,
            DatabaseError::Storage(StorageError::Corrupted(message)) => {
                Self::FileDamaged { message }
            }
            DatabaseError::Storage(StorageError::Io(error))
                if error.kind() == ErrorKind::NotFound =>
            {
                Self::FileMissing
            }
            error => Self::backend("open", error),
        }
    }

    pub(crate) fn table(error: TableError) -> Self {
        match error {
            TableError::Storage(error) => Self::backend("open", error),
            error => Self::TableChanged {
                message: error.to_string(),
            },
        }
    }
}

/// A failure to close a database.
#[derive(thiserror::Error)]
pub enum CloseErr<D> {
    /// Nothing was closed. Drop the snapshots and close the returned database again.
    #[error("a read snapshot still uses the database")]
    SnapshotsOpen(D),
    /// The database is gone, closed as far as it could be.
    #[error(transparent)]
    Database(#[from] DatabaseErr),
}

// A database has no `Debug`, and `unwrap` needs one here.
impl<D> core::fmt::Debug for CloseErr<D> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::SnapshotsOpen(_) => f.write_str("SnapshotsOpen"),
            Self::Database(error) => f.debug_tuple("Database").field(error).finish(),
        }
    }
}

/// An open database file.
///
/// Opening creates the declared tables that are missing, except for
/// [`DatabaseBuilder::open_shared_existing`], which requires all of them. A stored
/// table with other types is an error, and one with other indexes needs
/// [`DatabaseBuilder::reconcile`]. Stored tables that are not declared are left alone.
pub struct Database {
    database: Arc<::redb::Database>,
}

impl Database {
    /// Covers Holobase metadata, table naming, encoding and ordering. Raising it is a breaking
    /// change, so the version of the crate goes up with it.
    const FORMAT: u64 = 1;
    /// One row holds the Holobase format, application version and database name.
    const MARKER: TableDefinition<'static, (), (u64, u64, &'static [u8])> =
        TableDefinition::new("holobase");

    pub fn builder<D>(
        id: DatabaseId,
        tables: &'static [TableSpec],
        wrap: fn(Database) -> D,
    ) -> DatabaseBuilder<D> {
        DatabaseBuilder {
            id,
            tables,
            wrap,
            cache_size: None,
        }
    }

    fn check_indexes(
        database: &impl ReadableDatabase,
        tables: &[TableSpec],
        stored: &[String],
    ) -> Result<(), DatabaseErr> {
        let read = database
            .begin_read()
            .map_err(|error| DatabaseErr::backend("check", error))?;
        for table in tables {
            if table.is_stored(stored)? {
                (table.check)(&read, TableCheck::Integrity)?;
            }
        }
        Ok(())
    }

    fn new(
        opened: ::redb::Database,
        tables: &[TableSpec],
        catalog: Catalog,
        mode: OpenMode,
    ) -> Result<Self, DatabaseErr> {
        let database = Self {
            database: Arc::new(opened),
        };
        TableSpec::assert_distinct(tables);
        match database.check_tables(database.write()?, tables, catalog) {
            Err(DatabaseErr::IndexesChanged { .. } | DatabaseErr::IndexMissing { .. })
                if matches!(mode, OpenMode::Reconcile) =>
            {
                database.reconcile(tables)?
            }
            result => result?,
        }

        Ok(database)
    }

    fn has_no_tables(database: &impl ReadableDatabase) -> Result<bool, DatabaseErr> {
        let backend = |error| DatabaseErr::backend("open", error);
        let read = database
            .begin_read()
            .map_err(|error| DatabaseErr::backend("open", error))?;
        let tables = read.list_tables().map_err(backend)?.count();
        let multimap_tables = read.list_multimap_tables().map_err(backend)?.count();

        Ok(tables + multimap_tables == 0)
    }

    /// Returns the names of all stored tables, or fails if they are not ours.
    fn stored_tables(
        database: &impl ReadableDatabase,
        id: DatabaseId,
    ) -> Result<Vec<String>, DatabaseErr> {
        let read = database
            .begin_read()
            .map_err(|error| DatabaseErr::backend("open", error))?;
        Self::snapshot_tables(&read, id)
    }

    fn snapshot_tables(
        read: &::redb::ReadTransaction,
        id: DatabaseId,
    ) -> Result<Vec<String>, DatabaseErr> {
        let backend = |error| DatabaseErr::backend("open", error);
        let marker = match read.open_table(Self::MARKER) {
            Ok(marker) => marker,
            Err(TableError::Storage(error)) => return Err(backend(error)),
            Err(_) => return Err(DatabaseErr::FileForeign),
        };
        let row = marker
            .get(())
            .map_err(backend)?
            .ok_or(DatabaseErr::FileForeign)?;
        let (found, version, name) = row.value();
        if found != Self::FORMAT {
            return Err(DatabaseErr::FileFormat { found });
        }
        id.check(name, version)?;

        // An index is only current if the stored primary maintains it.
        let tables = read.list_tables().map_err(backend)?;
        let multimap_tables = read.list_multimap_tables().map_err(backend)?;
        let mut stored: Vec<_> = tables.map(|table| table.name().to_owned()).collect();
        let ordinary = stored.len();
        stored.extend(multimap_tables.map(|table| table.name().to_owned()));
        const INDEXED: &str =
            const_format::concatcp!(">record:", crate::RecordKind::INDEXED_SET, ":[");
        let mut indexes = HashSet::new();
        for name in &stored[..ordinary] {
            if let Some((id, fields)) = name
                .strip_suffix(']')
                .and_then(|name| name.split_once(INDEXED))
            {
                indexes.extend(fields.split_terminator(',').map(|field| (id, field)));
            }
        }
        for name in &stored {
            if let Some(index) = name.split_once(">index:")
                && !indexes.contains(&index)
            {
                return Err(DatabaseErr::FileDamaged {
                    message: format!("no stored record table declares the index {name}"),
                });
            }
        }

        Ok(stored)
    }

    /// Compares the listed tables with the stored ones and creates those that are
    /// missing.
    fn check_tables(
        &self,
        write: WriteTransaction,
        tables: &[TableSpec],
        catalog: Catalog,
    ) -> Result<(), DatabaseErr> {
        let backend = |error| DatabaseErr::backend("open", error);
        let transaction = &write.transaction;
        let stored: &[String] = match &catalog {
            Catalog::New(id) => {
                let mut marker = transaction
                    .open_table(Self::MARKER)
                    .map_err(DatabaseErr::table)?;
                let value = (Self::FORMAT, id.version.get(), id.name.encode().as_bytes());
                marker.insert((), value).map_err(backend)?;
                &[]
            }
            Catalog::Existing(stored) => stored,
        };
        for table in tables {
            table.is_stored(stored)?;
            (table.open_write)(transaction).map_err(DatabaseErr::table)?;
        }

        // A commit waits for the disk, so there is none unless a table is new.
        let tables_now = transaction.list_tables().map_err(backend)?.count();
        let multimaps_now = transaction.list_multimap_tables().map_err(backend)?.count();
        if tables_now + multimaps_now > stored.len() {
            write.commit()?;
        }

        Ok(())
    }

    // Keep the file locked between checking the declaration and changing the indexes.
    fn reconcile(&self, tables: &[TableSpec]) -> Result<(), DatabaseErr> {
        let write = self.write()?;
        let transaction = &write.transaction;
        for table in tables {
            table
                .remove_other_indexes(transaction)
                .map_err(DatabaseErr::table)?;
            (table.open_write)(transaction).map_err(DatabaseErr::table)?;
        }
        // No record is read before the types of all tables are compared.
        for table in tables {
            (table.fill_indexes)(transaction)?;
        }
        write.commit()?;

        Ok(())
    }

    /// Starts a read transaction. It sees the database as it is now, whatever is
    /// written later.
    pub fn read(&self) -> Result<ReadTransaction, DatabaseErr> {
        let transaction = self
            .database
            .begin_read()
            .map_err(|error| DatabaseErr::backend("read", error))?;

        Ok(ReadTransaction {
            transaction: Arc::new((transaction, Some(Arc::clone(&self.database)))),
        })
    }

    /// Starts a write transaction. There can be only one, so this waits until any
    /// other has ended.
    pub fn write(&self) -> Result<WriteTransaction, DatabaseErr> {
        let transaction = self
            .database
            .begin_write()
            .map_err(|error| DatabaseErr::backend("write", error))?;

        Ok(WriteTransaction::new(transaction))
    }

    pub fn try_write(&self) -> Result<Option<WriteTransaction>, DatabaseErr> {
        match self.database.try_begin_write() {
            Ok(transaction) => Ok(Some(WriteTransaction::new(transaction))),
            Err(::redb::TransactionError::WouldBlock) => Ok(None),
            Err(error) => Err(DatabaseErr::backend("write", error)),
        }
    }

    /// Closes the file, or returns the database if a snapshot still uses it. redb would
    /// close the file under the snapshot and fail its later reads.
    pub fn close<D>(self, wrap: fn(Self) -> D) -> Result<(), CloseErr<D>> {
        let database = Arc::try_unwrap(self.database)
            .map_err(|database| CloseErr::SnapshotsOpen(wrap(Self { database })))?;
        database
            .close()
            .map_err(|error| DatabaseErr::backend("close", error))?;

        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct DatabaseId {
    name: Ident<'static>,
    version: NonZeroU64,
}

impl DatabaseId {
    pub const fn new(name: &'static str, version: u64) -> Self {
        let Ok(name) = Ident::try_new(name) else {
            const_panic::concat_panic!("invalid database name: ", name);
        };
        let version = NonZeroU64::new(version).expect("database version must be greater than zero");
        Self { name, version }
    }

    fn check(self, name: &[u8], version: u64) -> Result<(), DatabaseErr> {
        let name = str::from_utf8(name)
            .ok()
            .and_then(|name| Ident::try_new(name).ok());
        let (Some(found), Some(stored)) = (name, NonZeroU64::new(version)) else {
            return Err(DatabaseErr::FileDamaged {
                message: "invalid application database identity".to_owned(),
            });
        };
        if found != self.name {
            return Err(DatabaseErr::FileIdentity {
                expected: self.name.encode(),
                found: found.encode().to_owned(),
            });
        }
        if stored != self.version {
            return Err(DatabaseErr::DatabaseVersion {
                stored,
                declared: self.version,
            });
        }
        Ok(())
    }
}

enum Catalog {
    New(DatabaseId),
    Existing(Vec<String>),
}

/// Opens a database with the identity and tables declared by `database!`.
///
/// Exclusive opens fail if the filesystem supports neither byte-range locks
/// nor whole-file locks.
#[must_use]
pub struct DatabaseBuilder<D> {
    id: DatabaseId,
    tables: &'static [TableSpec],
    wrap: fn(Database) -> D,
    cache_size: Option<usize>,
}

impl<D> DatabaseBuilder<D> {
    /// Sets the cache budget in bytes for each database opened by this builder.
    /// Reads and pending writes share the budget, which defaults to 1 GiB.
    /// Zero keeps no read pages cached. Active writes can exceed the budget.
    pub fn cache_size(mut self, bytes: usize) -> Self {
        self.cache_size = Some(bytes);
        self
    }

    /// Creates the database in a new file.
    ///
    /// If this fails, an unfinished file can stay behind, and a retry returns
    /// [`DatabaseErr::FileExists`]. [`Self::open_or_create`] finishes such a file.
    pub fn create_new(&self, path: impl AsRef<Path>) -> Result<D, DatabaseErr> {
        self.open(path.as_ref(), OpenMode::New)
    }

    /// Opens the database in an existing file.
    pub fn open_existing(&self, path: impl AsRef<Path>) -> Result<D, DatabaseErr> {
        self.open(path.as_ref(), OpenMode::Existing)
    }

    /// Opens the database or creates it if the file is missing.
    pub fn open_or_create(&self, path: impl AsRef<Path>) -> Result<D, DatabaseErr> {
        self.open(path.as_ref(), OpenMode::OpenOrCreate)
    }

    /// Opens the database in an existing file, and changes its indexes to the declared
    /// ones if they differ, in one commit.
    pub fn reconcile(&self, path: impl AsRef<Path>) -> Result<D, DatabaseErr> {
        self.open(path.as_ref(), OpenMode::Reconcile)
    }

    /// Checks the file for damage and verifies the declared indexes against their
    /// records. Opening a file skips this scan.
    pub fn check_integrity(&self, path: impl AsRef<Path>) -> Result<(), DatabaseErr> {
        let path = path.as_ref();
        let mut checked = self.redb_builder(ConcurrencyMode::ExclusiveWriter);
        checked.set_check_integrity_on_open(true);
        catch_unwind(AssertUnwindSafe(|| {
            let opened = std::fs::File::open(path)
                .map_err(DatabaseError::from)
                .and_then(|file| OpeningFile::open_read_only(file, &checked));
            match opened {
                // A crash left it open, and only an opening for writing can repair that.
                Err(DatabaseError::RepairAborted) => {
                    let (database, Catalog::Existing(stored)) =
                        OpeningFile::open(path, OpenMode::Existing, self.id, &checked)?
                    else {
                        unreachable!("opening an existing file cannot create a catalog")
                    };
                    Database::check_indexes(&database, self.tables, &stored)
                }
                opened => {
                    let database = opened.map_err(DatabaseErr::database)?;
                    let stored = Database::stored_tables(&database, self.id)?;
                    Database::check_indexes(&database, self.tables, &stored)
                }
            }
        }))
        // Either redb or a field decoder can panic on damaged data.
        .map_err(|_| DatabaseErr::FileDamaged {
            message: "reading stored data panicked".to_owned(),
        })?
    }

    /// Shrinks the file, which must not be open anywhere. A larger file takes longer.
    /// The next write can double the size again, so this helps most after removing many
    /// records.
    pub fn compact(&self, path: impl AsRef<Path>) -> Result<(), DatabaseErr> {
        let builder = self.redb_builder(ConcurrencyMode::ExclusiveWriter);
        let (mut database, _) =
            OpeningFile::open(path.as_ref(), OpenMode::Existing, self.id, &builder)?;
        database
            .compact(CompactionMode::default())
            .map_err(|error| DatabaseErr::backend("compact", error))?;
        database
            .close()
            .map_err(|error| DatabaseErr::backend("close", error))
    }

    fn redb_builder(&self, mode: ConcurrencyMode) -> ::redb::Builder {
        let mut builder = ::redb::Database::builder();
        builder.set_concurrency_mode(mode);
        if let Some(bytes) = self.cache_size {
            builder.set_cache_size(bytes);
        }
        builder
    }

    fn open(&self, path: &Path, mode: OpenMode) -> Result<D, DatabaseErr> {
        // The writer must keep exclusive ownership through catalog validation and replay.
        let builder = self.redb_builder(ConcurrencyMode::ExclusiveWriter);
        let (database, catalog) = OpeningFile::open(path, mode, self.id, &builder)?;
        Database::new(database, self.tables, catalog, mode).map(self.wrap)
    }
}

/// A transaction that tables can be read in: a read, or a write, which also shows its
/// own changes.
pub trait Transaction: Sealed + Clone {
    #[doc(hidden)]
    type Table<K: Key + 'static, V: Value + 'static>: ReadableTable<K, V>;
    #[doc(hidden)]
    type MultimapTable<K: Key + 'static, V: Key + 'static>: ReadableMultimapTable<K, V>;
    /// Keeps threads from sharing a table in a write, where only one of them could
    /// open it.
    #[doc(hidden)]
    type Sharing;

    #[doc(hidden)]
    fn open_table<K: Key + 'static, V: Value + 'static>(
        &self,
        definition: TableDefinition<'_, K, V>,
    ) -> Result<Self::Table<K, V>, TableError>;

    #[doc(hidden)]
    fn open_multimap_table<K: Key + 'static, V: Key + 'static>(
        &self,
        definition: MultimapTableDefinition<'_, K, V>,
    ) -> Result<Self::MultimapTable<K, V>, TableError>;
}

// Keep the readers private here, even to the module that declared the database.
pub struct ReadSnapshot<Tables>(Tables);

impl<Tables: From<ReadTransaction>> ReadSnapshot<Tables> {
    pub fn new(transaction: ReadTransaction) -> Self {
        Self(Tables::from(transaction))
    }

    pub fn tables(&self) -> &Tables {
        &self.0
    }
}

/// A database as it was when the transaction started.
#[derive(Clone)]
pub struct ReadTransaction {
    // Dropping a writable database closes its reads. A read-only transaction
    // keeps the file open on its own.
    transaction: Arc<(::redb::ReadTransaction, Option<Arc<::redb::Database>>)>,
}

impl Sealed for ReadTransaction {}

impl Transaction for ReadTransaction {
    type Table<K: Key + 'static, V: Value + 'static> = ::redb::ReadOnlyTable<K, V>;
    type MultimapTable<K: Key + 'static, V: Key + 'static> = ::redb::ReadOnlyMultimapTable<K, V>;
    type Sharing = ();

    fn open_table<K: Key + 'static, V: Value + 'static>(
        &self,
        definition: TableDefinition<'_, K, V>,
    ) -> Result<Self::Table<K, V>, TableError> {
        self.transaction.0.open_table(definition)
    }

    fn open_multimap_table<K: Key + 'static, V: Key + 'static>(
        &self,
        definition: MultimapTableDefinition<'_, K, V>,
    ) -> Result<Self::MultimapTable<K, V>, TableError> {
        self.transaction.0.open_multimap_table(definition)
    }
}

/// Changes that nobody else sees until they are committed. Dropping it discards
/// them.
pub struct WriteTransaction {
    transaction: ::redb::WriteTransaction,
    has_failed: AtomicBool,
}

/// A write that is not done yet. Dropping it fails the transaction.
struct Unfinished<'write>(&'write AtomicBool);

impl Drop for Unfinished<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl WriteTransaction {
    fn new(transaction: ::redb::WriteTransaction) -> Self {
        Self {
            transaction,
            has_failed: AtomicBool::new(false),
        }
    }

    pub fn run<R, E: From<TableErr>>(
        self,
        change: impl FnOnce(&Self) -> Result<R, E>,
    ) -> Result<R, E> {
        let result = change(&self)?;
        self.commit().map_err(TableErr::Database)?;
        Ok(result)
    }

    /// Makes one write. A panic or an error of redb can stop it half way, so nothing
    /// can be written or committed after that.
    pub(crate) fn attempt<R>(
        &self,
        write: impl FnOnce() -> Result<R, TableErr>,
    ) -> Result<R, TableErr> {
        if self.has_failed.load(Ordering::Relaxed) {
            return Err(DatabaseErr::WriteFailed.into());
        }

        let unfinished = Unfinished(&self.has_failed);
        let written = write();
        match written {
            Ok(_)
            | Err(TableErr::Codec(_) | TableErr::KeyExists | TableErr::ValueExists { .. }) => {
                core::mem::forget(unfinished);
            }
            Err(TableErr::Backend { .. } | TableErr::Database(_)) => {}
        }

        written
    }

    /// Stores all of the changes or none. After an error it can be either, and the
    /// database may have to be opened again before the next write.
    pub fn commit(self) -> Result<(), DatabaseErr> {
        if self.has_failed.into_inner() {
            return Err(DatabaseErr::WriteFailed);
        }

        self.transaction
            .commit()
            .map_err(|error| DatabaseErr::backend("commit", error))
    }
}

impl Sealed for &WriteTransaction {}

impl<'write> Transaction for &'write WriteTransaction {
    type Table<K: Key + 'static, V: Value + 'static> = ::redb::Table<'write, K, V>;
    type MultimapTable<K: Key + 'static, V: Key + 'static> = ::redb::MultimapTable<'write, K, V>;
    type Sharing = Cell<()>;

    fn open_table<K: Key + 'static, V: Value + 'static>(
        &self,
        definition: TableDefinition<'_, K, V>,
    ) -> Result<Self::Table<K, V>, TableError> {
        self.transaction.open_table(definition)
    }

    fn open_multimap_table<K: Key + 'static, V: Key + 'static>(
        &self,
        definition: MultimapTableDefinition<'_, K, V>,
    ) -> Result<Self::MultimapTable<K, V>, TableError> {
        self.transaction.open_multimap_table(definition)
    }
}

#[cfg(test)]
mod tests {
    //! Only this module can use a disk that fails, because a database is opened by
    //! its path.

    use super::*;
    use crate::{
        holobase,
        logical::{IndexedRecordWriter, table::IndexedRecordTable},
        record_table,
    };
    use ::redb::{BackendError, StorageBackend, backends::InMemoryBackend};
    use core::sync::atomic::AtomicUsize;

    #[holobase]
    struct Human {
        email: String,
        created: u64,
    }

    impl Human {
        /// Every field has the order of the ids, and only a few humans fit in a page.
        fn new(id: u64) -> Self {
            Self {
                email: format!("{id:01000}@x"),
                created: id / 3,
            }
        }
    }

    record_table!(u64, Human, Humans, 1, indexes(unique email, many created));

    /// A disk in memory. One of its operations can fail, and those after it work.
    #[derive(Debug, Clone)]
    struct Disk {
        bytes: Arc<InMemoryBackend>,
        operations_until_failure: Arc<AtomicUsize>,
        closes: Arc<AtomicUsize>,
    }

    impl Disk {
        /// Makes a disk that has the humans 0 to 9.
        fn new() -> Self {
            let disk = Self {
                bytes: Arc::new(InMemoryBackend::new()),
                operations_until_failure: Arc::new(AtomicUsize::new(usize::MAX)),
                closes: Arc::new(AtomicUsize::new(0)),
            };
            let database = disk.open().unwrap();
            let write = database.write().unwrap();
            let mut humans = IndexedRecordWriter::<Humans<1>>::new(&write);
            for id in 0..10 {
                humans.insert(&id, &Human::new(id)).unwrap();
            }
            drop(humans);
            write.commit().unwrap();

            disk
        }

        /// Opens the database without a cache, so it reads everything from the disk.
        fn open(&self) -> Result<Database, DatabaseErr> {
            let id = DatabaseId::new("Humans", 1);
            let new = self.bytes.len().unwrap() == 0;
            let opened = ::redb::Database::builder()
                .set_cache_size(0)
                .create_with_backend(self.clone())
                .map_err(DatabaseErr::database)?;
            let catalog = if new {
                Catalog::New(id)
            } else {
                Catalog::Existing(Database::stored_tables(&opened, id)?)
            };

            Database::new(
                opened,
                &[Humans::<1>::SPEC],
                catalog,
                OpenMode::OpenOrCreate,
            )
        }

        fn step(&self) -> Result<(), BackendError> {
            match self
                .operations_until_failure
                .fetch_sub(1, Ordering::Relaxed)
            {
                0 => Err(std::io::Error::other("the disk failed").into()),
                _ => Ok(()),
            }
        }
    }

    impl StorageBackend for Disk {
        fn len(&self) -> Result<u64, BackendError> {
            self.step()?;
            self.bytes.len()
        }

        fn read(&self, offset: u64, out: &mut [u8]) -> Result<(), BackendError> {
            self.step()?;
            self.bytes.read(offset, out)
        }

        fn set_len(&self, len: u64) -> Result<(), BackendError> {
            self.step()?;
            self.bytes.set_len(len)
        }

        fn sync_data(&self) -> Result<(), BackendError> {
            self.step()?;
            self.bytes.sync_data()
        }

        fn write(&self, offset: u64, data: &[u8]) -> Result<(), BackendError> {
            self.step()?;
            self.bytes.write(offset, data)
        }

        fn close(&self) -> Result<(), BackendError> {
            self.closes.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    }

    /// Reads the ids of all humans by each index and skips errors, so it only ends if
    /// a range does.
    fn read(database: &Database) -> Result<[Vec<u64>; 2], TableErr> {
        let humans = HumansReader::<1>::new(&database.read()?);
        let by_email = humans.email().range(..)?.flatten();
        let by_created = humans.created().range(..)?.flatten();

        Ok([
            by_email.map(|(id, _)| id.to_owned()).collect(),
            by_created.map(|(id, _)| id.to_owned()).collect(),
        ])
    }

    /// Replaces the humans 0 to 9 by 10 to 19, and goes on after an error.
    fn change(database: &Database) -> Result<(), DatabaseErr> {
        let write = database.write()?;
        let mut humans = IndexedRecordWriter::<Humans<1>>::new(&write);
        let mut has_failed = false;
        // Removing a human that does not exist only opens the tables.
        if humans.remove(&20).is_ok() {
            for id in 0..10 {
                has_failed |= humans.remove(&id).is_err();
                has_failed |= humans.insert(&(id + 10), &Human::new(id + 20)).is_err();
                has_failed |= humans.replace(&(id + 10), &Human::new(id + 10)).is_err();
            }
        }
        let written = humans.remove(&20);
        drop(humans);
        let committed = write.commit();
        if let Err(DatabaseErr::Backend { .. }) = committed {
            assert!(matches!(
                database.try_write(),
                Err(DatabaseErr::Backend { .. })
            ));
        }
        if has_failed {
            // Both are refused, because redb can panic if it goes on.
            assert!(matches!(
                written,
                Err(TableErr::Database(DatabaseErr::WriteFailed))
            ));
            assert!(matches!(committed, Err(DatabaseErr::WriteFailed)));
        }

        committed
    }

    #[test]
    fn a_failing_disk_never_stores_half_a_write() {
        for operations in (0..).step_by(5) {
            let disk = Disk::new();
            let until_failure = &disk.operations_until_failure;
            until_failure.store(operations, Ordering::Relaxed);
            let changed = disk.open().and_then(|database| {
                let _ = read(&database);
                change(&database)
            });
            let has_failed = until_failure.swap(usize::MAX, Ordering::Relaxed) > operations;

            let [by_email, by_created] = read(&disk.open().unwrap()).unwrap();
            assert_eq!(by_email, by_created);
            if by_email.iter().copied().ne(10..20) {
                assert!(changed.is_err() && by_email.into_iter().eq(0..10));
            }
            if !has_failed {
                changed.unwrap();
                return;
            }
        }
    }

    #[test]
    fn close_shuts_the_disk_once_and_reports_its_failure() {
        let disk = Disk::new();
        let closes = || disk.closes.swap(0, Ordering::Relaxed);
        // Dropping the database that made the disk closed it.
        assert_eq!(closes(), 1);

        let database = disk.open().unwrap();
        let snapshot = database.read().unwrap();
        let Err(CloseErr::SnapshotsOpen(database)) = database.close(|database| database) else {
            panic!("closed under a snapshot")
        };
        assert_eq!(closes(), 0);
        drop(snapshot);
        database.close(|database| database).unwrap();
        assert_eq!(closes(), 1);

        let database = disk.open().unwrap();
        disk.operations_until_failure.store(0, Ordering::Relaxed);
        let closed = database.close(|database| database);
        disk.operations_until_failure
            .store(usize::MAX, Ordering::Relaxed);
        assert!(matches!(
            closed,
            Err(CloseErr::Database(DatabaseErr::Backend {
                operation: "close",
                ..
            }))
        ));
        assert_eq!(closes(), 1);
        let [by_email, _] = read(&disk.open().unwrap()).unwrap();
        assert!(by_email.into_iter().eq(0..10));
    }
}
