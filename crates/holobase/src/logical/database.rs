//! Holobase - Databases and transactions
//! ======================================
//!
//! Opens and creates database files, and starts the transactions that their
//! tables are read and written in.

mod opening;

use self::opening::{OpenMode, OpeningFile};
use super::{Sealed, TableErr, table::TableSpec};
use crate::identity::Ident;
use ::redb::{
    DatabaseError, Key, MultimapTableDefinition, MultimapTableHandle, ReadableDatabase,
    ReadableMultimapTable, ReadableTable, StorageError, TableDefinition, TableError, TableHandle,
    Value, backends::FileBackend,
};
use core::{
    cell::Cell,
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

/// A database operation failure.
#[derive(Debug, thiserror::Error)]
pub enum DatabaseErr {
    #[error("the database file already exists")]
    FileExists,
    #[error("the database file or its folder does not exist")]
    FileMissing,
    #[error("the database file is damaged: {message}")]
    FileDamaged { message: String },
    #[error("the database file has tables but no holobase marker")]
    FileForeign,
    #[error("the database file has format {found} instead of {}", Database::FORMAT)]
    FileFormat { found: u64 },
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

/// An open database file.
///
/// It is opened with the list of all its tables. Those that the file does not have
/// yet are created, and one that is stored with other types or indexes is an error.
/// Stored tables that are not listed are left alone.
pub struct Database {
    database: Arc<::redb::Database>,
}

impl Database {
    /// Goes up when the encoding or order of values or the naming of tables changes,
    /// because nothing else in a file shows that.
    const FORMAT: u64 = 1;
    /// Marks a file as ours. Its only row is the format.
    const MARKER: TableDefinition<'static, (), u64> = TableDefinition::new("holobase");

    pub fn builder() -> RawDatabaseBuilder {
        RawDatabaseBuilder(::redb::Database::builder())
    }

    /// Creates a database in a new file.
    pub fn create_new(path: impl AsRef<Path>, tables: &[TableSpec]) -> Result<Self, DatabaseErr> {
        Self::builder().create_new(path, tables)
    }

    /// Opens the database in an existing file.
    pub fn open_existing(
        path: impl AsRef<Path>,
        tables: &[TableSpec],
    ) -> Result<Self, DatabaseErr> {
        Self::builder().open_existing(path, tables)
    }

    /// Opens the database in a file, or creates it if the file is missing.
    pub fn open_or_create(
        path: impl AsRef<Path>,
        tables: &[TableSpec],
    ) -> Result<Self, DatabaseErr> {
        Self::builder().open_or_create(path, tables)
    }

    /// Opens the database in an existing file, and changes its indexes to the
    /// declared ones if they differ.
    ///
    /// New indexes are filled from the records, and those that are not declared any
    /// more are removed. All of it is one commit, so either everything changes or
    /// nothing does.
    pub fn reconcile(path: impl AsRef<Path>, tables: &[TableSpec]) -> Result<Self, DatabaseErr> {
        Self::builder().reconcile(path, tables)
    }

    /// Checks the whole file for damage, because opening it trusts what it contains.
    pub fn check_integrity(path: impl AsRef<Path>) -> Result<(), DatabaseErr> {
        let mut checked = ::redb::Database::builder();
        // Filling redb's cache takes longer than reading the file again.
        checked.set_check_integrity_on_open(true).set_cache_size(0);
        catch_unwind(AssertUnwindSafe(|| match checked.open_read_only(&path) {
            // A crash left it open, and only an opening for writing can repair that.
            Err(DatabaseError::RepairAborted) => {
                OpeningFile::open(path.as_ref(), OpenMode::Existing, &checked).map(drop)
            }
            opened => Self::stored_tables(&opened.map_err(DatabaseErr::database)?).map(drop),
        }))
        // At some damage redb panics instead.
        .map_err(|_| DatabaseErr::FileDamaged {
            message: "redb panicked".to_owned(),
        })?
    }

    fn new(
        opened: ::redb::Database,
        tables: &[TableSpec],
        stored: &[String],
    ) -> Result<Self, DatabaseErr> {
        let database = Self {
            database: Arc::new(opened),
        };
        TableSpec::assert_distinct(tables);
        database.check_tables(tables, stored)?;

        Ok(database)
    }

    /// Returns the names of all stored tables, or fails if they are not ours.
    fn stored_tables(database: &impl ReadableDatabase) -> Result<Vec<String>, DatabaseErr> {
        let backend = |error| DatabaseErr::backend("open", error);
        let read = database
            .begin_read()
            .map_err(|error| DatabaseErr::backend("open", error))?;
        let tables = read.list_tables().map_err(backend)?;
        let multimap_tables = read.list_multimap_tables().map_err(backend)?;
        let mut stored: Vec<_> = tables.map(|table| table.name().to_owned()).collect();
        let ordinary = stored.len();
        stored.extend(multimap_tables.map(|table| table.name().to_owned()));
        if stored.is_empty() {
            return Ok(stored);
        }

        let format = match read.open_table(Self::MARKER) {
            Ok(marker) => marker.get(()).map_err(backend)?.map(|row| row.value()),
            Err(TableError::Storage(error)) => return Err(backend(error)),
            Err(_) => None,
        };
        match format {
            Some(Self::FORMAT) => {}
            Some(found) => return Err(DatabaseErr::FileFormat { found }),
            None => return Err(DatabaseErr::FileForeign),
        }

        // An index is only current if the stored primary maintains it.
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
    fn check_tables(&self, tables: &[TableSpec], stored: &[String]) -> Result<(), DatabaseErr> {
        let backend = |error| DatabaseErr::backend("open", error);
        let write = self.write()?;
        let transaction = &write.transaction;
        if stored.is_empty() {
            let mut marker = transaction
                .open_table(Self::MARKER)
                .map_err(DatabaseErr::table)?;
            marker.insert((), Self::FORMAT).map_err(backend)?;
        }
        for table in tables {
            if let Some(name) = stored.iter().find(|name| table.has_other_indexes(name)) {
                return Err(DatabaseErr::IndexesChanged {
                    stored: name.clone(),
                    declared: table.physical_name,
                });
            }
            if let Some(index) = table.missing_index(stored) {
                return Err(DatabaseErr::IndexMissing { index });
            }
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

    /// Starts a read transaction. It sees the database as it is now, whatever is
    /// written later.
    pub fn read(&self) -> Result<ReadTransaction, DatabaseErr> {
        let transaction = self
            .database
            .begin_read()
            .map_err(|error| DatabaseErr::backend("read", error))?;

        Ok(ReadTransaction {
            transaction: Arc::new((transaction, Arc::clone(&self.database))),
        })
    }

    /// Starts a write transaction. There can be only one, so this waits until any
    /// other has ended.
    pub fn write(&self) -> Result<WriteTransaction, DatabaseErr> {
        let transaction = self
            .database
            .begin_write()
            .map_err(|error| DatabaseErr::backend("write", error))?;

        Ok(WriteTransaction {
            transaction,
            has_failed: AtomicBool::new(false),
        })
    }
}

/// Opens a database with the tables declared by `database!`.
#[must_use]
pub struct DatabaseBuilder<D> {
    builder: RawDatabaseBuilder,
    tables: &'static [TableSpec],
    wrap: fn(Database) -> D,
}

impl<D> DatabaseBuilder<D> {
    /// Sets the cache budget in bytes for each database opened by this builder.
    /// Reads and pending writes share the budget, which defaults to 1 GiB.
    /// Zero keeps no read pages cached. Active writes can exceed the budget.
    pub fn cache_size(mut self, bytes: usize) -> Self {
        self.builder = self.builder.cache_size(bytes);
        self
    }

    /// Creates the database in a new file.
    pub fn create_new(&self, path: impl AsRef<Path>) -> Result<D, DatabaseErr> {
        self.builder.create_new(path, self.tables).map(self.wrap)
    }

    /// Opens the database in an existing file.
    pub fn open_existing(&self, path: impl AsRef<Path>) -> Result<D, DatabaseErr> {
        self.builder.open_existing(path, self.tables).map(self.wrap)
    }

    /// Opens the database or creates it if the file is missing.
    pub fn open_or_create(&self, path: impl AsRef<Path>) -> Result<D, DatabaseErr> {
        self.builder
            .open_or_create(path, self.tables)
            .map(self.wrap)
    }

    /// Opens an existing database and updates its indexes to match the declaration.
    pub fn reconcile(&self, path: impl AsRef<Path>) -> Result<D, DatabaseErr> {
        self.builder.reconcile(path, self.tables).map(self.wrap)
    }
}

/// Opens a database with the table list supplied at each call.
#[must_use]
pub struct RawDatabaseBuilder(::redb::Builder);

impl RawDatabaseBuilder {
    #[doc(hidden)]
    pub fn for_tables<D>(
        self,
        tables: &'static [TableSpec],
        wrap: fn(Database) -> D,
    ) -> DatabaseBuilder<D> {
        DatabaseBuilder {
            builder: self,
            tables,
            wrap,
        }
    }

    /// Sets the cache budget in bytes, as in [`DatabaseBuilder::cache_size`].
    pub fn cache_size(mut self, bytes: usize) -> Self {
        self.0.set_cache_size(bytes);
        self
    }

    pub fn create_new(
        &self,
        path: impl AsRef<Path>,
        tables: &[TableSpec],
    ) -> Result<Database, DatabaseErr> {
        self.open(path.as_ref(), OpenMode::New, tables)
    }

    pub fn open_existing(
        &self,
        path: impl AsRef<Path>,
        tables: &[TableSpec],
    ) -> Result<Database, DatabaseErr> {
        self.open(path.as_ref(), OpenMode::Existing, tables)
    }

    pub fn open_or_create(
        &self,
        path: impl AsRef<Path>,
        tables: &[TableSpec],
    ) -> Result<Database, DatabaseErr> {
        self.open(path.as_ref(), OpenMode::OpenOrCreate, tables)
    }

    fn open(
        &self,
        path: &Path,
        mode: OpenMode,
        tables: &[TableSpec],
    ) -> Result<Database, DatabaseErr> {
        let (database, stored) = OpeningFile::open(path, mode, &self.0)?;
        Database::new(database, tables, &stored)
    }

    pub fn reconcile(
        &self,
        path: impl AsRef<Path>,
        tables: &[TableSpec],
    ) -> Result<Database, DatabaseErr> {
        let opened = self.open_existing(path.as_ref(), tables);
        if !matches!(
            opened,
            Err(DatabaseErr::IndexesChanged { .. } | DatabaseErr::IndexMissing { .. })
        ) {
            return opened;
        }

        // Without the list, because the tables are compared below.
        let database = self.open_existing(path, &[])?;
        let write = database.write()?;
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

        Ok(database)
    }
}

/// What a table is read in: a read, or a write with the changes it has made.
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

/// A database as it was when the transaction started.
#[derive(Clone)]
pub struct ReadTransaction {
    // With the database, because closing it would end the read.
    transaction: Arc<(::redb::ReadTransaction, Arc<::redb::Database>)>,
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
    }

    impl Disk {
        /// Makes a disk that has the humans 0 to 9.
        fn new() -> Self {
            let disk = Self {
                bytes: Arc::new(InMemoryBackend::new()),
                operations_until_failure: Arc::new(AtomicUsize::new(usize::MAX)),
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
            let opened = ::redb::Database::builder()
                .set_cache_size(0)
                .create_with_backend(self.clone())
                .map_err(DatabaseErr::database)?;
            let stored = Database::stored_tables(&opened)?;

            Database::new(opened, &[Humans::<1>::SPEC], &stored)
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
}
