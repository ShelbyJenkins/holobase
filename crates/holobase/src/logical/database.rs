//! Holobase - Databases and transactions
//! ======================================
//!
//! Opens and creates database files, and starts the transactions that their
//! tables are read and written in.

use super::{CodecErr, Sealed, TableErr, TableSpec};
use crate::identity::Ident;
use ::redb::{
    DatabaseError, Key, MultimapTableDefinition, MultimapTableHandle, ReadOnlyDatabase,
    ReadableDatabase, ReadableMultimapTable, ReadableTable, StorageError, TableDefinition,
    TableError, TableHandle, Value, backends::FileBackend,
};
use core::{
    cell::Cell,
    ops::{Deref, DerefMut},
    sync::atomic::{AtomicBool, Ordering},
};
use std::{fs::OpenOptions, io::ErrorKind, path::Path, sync::Arc};

/// A database operation failure.
#[derive(Debug, thiserror::Error)]
pub enum DatabaseErr {
    #[error("the database file already exists")]
    FileExists,
    #[error("the database file does not exist")]
    FileMissing,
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
    #[error(transparent)]
    Codec(#[from] CodecErr),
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
    database: CatchDrop<::redb::Database>,
}

impl Database {
    /// Goes up when the encoding or order of values or the naming of tables changes,
    /// because nothing else in a file shows that.
    const FORMAT: u64 = 1;
    /// Marks a file as ours. Its only row is the format.
    const MARKER: TableDefinition<'static, (), u64> = TableDefinition::new("holobase");

    /// Creates a database in a new file.
    pub fn create_new(path: impl AsRef<Path>, tables: &[TableSpec]) -> Result<Self, DatabaseErr> {
        // redb opens a file that exists, so the new one is made here.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| match error.kind() {
                ErrorKind::AlreadyExists => DatabaseErr::FileExists,
                _ => DatabaseErr::backend("create", error),
            })?;

        Self::new(
            ::redb::Database::builder().create_with_backend(FileBackend::new(file)),
            tables,
        )
    }

    /// Opens the database in an existing file.
    pub fn open_existing(
        path: impl AsRef<Path>,
        tables: &[TableSpec],
    ) -> Result<Self, DatabaseErr> {
        Self::check_file(path.as_ref())?;
        match CodecErr::catch(|| ::redb::Database::open(path))? {
            Err(DatabaseError::Storage(StorageError::Io(error)))
                if error.kind() == ErrorKind::NotFound =>
            {
                Err(DatabaseErr::FileMissing)
            }
            opened => Self::new(opened, tables),
        }
    }

    /// Opens the database in a file, or creates it if the file is missing.
    pub fn open_or_create(
        path: impl AsRef<Path>,
        tables: &[TableSpec],
    ) -> Result<Self, DatabaseErr> {
        Self::check_file(path.as_ref())?;
        Self::new(CodecErr::catch(|| ::redb::Database::create(path))?, tables)
    }

    /// Opens the database in an existing file, and changes its indexes to the
    /// declared ones if they differ.
    ///
    /// New indexes are filled from the records, and those that are not declared any
    /// more are removed. All of it is one commit, so either everything changes or
    /// nothing does.
    pub fn reconcile(path: impl AsRef<Path>, tables: &[TableSpec]) -> Result<Self, DatabaseErr> {
        let opened = Self::open_existing(path.as_ref(), tables);
        if !matches!(
            opened,
            Err(DatabaseErr::IndexesChanged { .. } | DatabaseErr::IndexMissing { .. })
        ) {
            return opened;
        }

        // Without the list, because the tables are compared below.
        let database = Self::new(CodecErr::catch(|| ::redb::Database::open(path))?, &[])?;
        CodecErr::catch(|| {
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
        })?
    }

    fn new(
        opened: Result<::redb::Database, DatabaseError>,
        tables: &[TableSpec],
    ) -> Result<Self, DatabaseErr> {
        let database = match opened {
            Ok(database) => Self {
                database: CatchDrop(Some(database)),
            },
            Err(DatabaseError::DatabaseAlreadyOpen) => return Err(DatabaseErr::AlreadyOpen),
            Err(error) => return Err(DatabaseErr::backend("open", error)),
        };
        TableSpec::assert_distinct(tables);

        CodecErr::catch(|| {
            database.check_tables(tables)?;

            Ok(database)
        })?
    }

    /// Refuses a file that is not ours while it is still unchanged, because redb
    /// writes to every file that it opens for writing.
    fn check_file(path: &Path) -> Result<(), DatabaseErr> {
        CodecErr::catch(|| match ReadOnlyDatabase::open(path) {
            Ok(database) => Self::stored_tables(&database).map(drop),
            // It is missing or empty, needs a repair before it can be read, or fails
            // to open for writing too.
            Err(_) => Ok(()),
        })?
    }

    /// Returns the names of all stored tables, or fails if they are not ours.
    fn stored_tables(database: &impl ReadableDatabase) -> Result<Vec<String>, DatabaseErr> {
        let backend = |error| DatabaseErr::backend("open", error);
        let read = database
            .begin_read()
            .map_err(|error| DatabaseErr::backend("open", error))?;
        let tables = read.list_tables().map_err(backend)?;
        let multimap_tables = read.list_multimap_tables().map_err(backend)?;
        let stored: Vec<_> = tables
            .map(|table| table.name().to_owned())
            .chain(multimap_tables.map(|table| table.name().to_owned()))
            .collect();
        if stored.is_empty() {
            return Ok(stored);
        }

        let format = match read.open_table(Self::MARKER) {
            Ok(marker) => marker.get(()).map_err(backend)?.map(|row| row.value()),
            Err(TableError::Storage(error)) => return Err(backend(error)),
            Err(_) => None,
        };
        match format {
            Some(Self::FORMAT) => Ok(stored),
            Some(found) => Err(DatabaseErr::FileFormat { found }),
            None => Err(DatabaseErr::FileForeign),
        }
    }

    /// Compares the listed tables with the stored ones and creates those that are
    /// missing.
    fn check_tables(&self, tables: &[TableSpec]) -> Result<(), DatabaseErr> {
        let backend = |error| DatabaseErr::backend("open", error);
        let stored = Self::stored_tables(&*self.database)?;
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
            if let Some(index) = table.missing_index(&stored) {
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
        let transaction = CodecErr::catch(|| self.database.begin_read())?
            .map_err(|error| DatabaseErr::backend("read", error))?;

        Ok(ReadTransaction {
            transaction: Arc::new(transaction),
        })
    }

    /// Starts a write transaction. There can be only one, so this waits until any
    /// other has ended.
    pub fn write(&self) -> Result<WriteTransaction, DatabaseErr> {
        // After a commit that panicked, this does too.
        let transaction = CodecErr::catch(|| self.database.begin_write())?
            .map_err(|error| DatabaseErr::backend("write", error))?;

        Ok(WriteTransaction {
            transaction: CatchDrop(Some(transaction)),
            damaged: AtomicBool::new(false),
        })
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
    ) -> Result<Result<Self::Table<K, V>, TableError>, TableErr>;

    #[doc(hidden)]
    fn open_multimap_table<K: Key + 'static, V: Key + 'static>(
        &self,
        definition: MultimapTableDefinition<'_, K, V>,
    ) -> Result<Result<Self::MultimapTable<K, V>, TableError>, TableErr>;
}

/// A database as it was when the transaction started.
#[derive(Clone)]
pub struct ReadTransaction {
    transaction: Arc<::redb::ReadTransaction>,
}

impl Sealed for ReadTransaction {}

impl Transaction for ReadTransaction {
    type Table<K: Key + 'static, V: Value + 'static> = ::redb::ReadOnlyTable<K, V>;
    type MultimapTable<K: Key + 'static, V: Key + 'static> = ::redb::ReadOnlyMultimapTable<K, V>;
    type Sharing = ();

    fn open_table<K: Key + 'static, V: Value + 'static>(
        &self,
        definition: TableDefinition<'_, K, V>,
    ) -> Result<Result<Self::Table<K, V>, TableError>, TableErr> {
        Ok(CodecErr::catch(|| self.transaction.open_table(definition))?)
    }

    fn open_multimap_table<K: Key + 'static, V: Key + 'static>(
        &self,
        definition: MultimapTableDefinition<'_, K, V>,
    ) -> Result<Result<Self::MultimapTable<K, V>, TableError>, TableErr> {
        Ok(CodecErr::catch(|| {
            self.transaction.open_multimap_table(definition)
        })?)
    }
}

/// Changes that nobody else sees until they are committed. Dropping it discards
/// them.
pub struct WriteTransaction {
    transaction: CatchDrop<::redb::WriteTransaction>,
    damaged: AtomicBool,
}

impl WriteTransaction {
    /// Makes one write. Damaged data or an error of redb can stop it half way, so
    /// nothing can be committed after that.
    pub(crate) fn attempt<R>(
        &self,
        write: impl FnOnce() -> Result<R, TableErr>,
    ) -> Result<R, TableErr> {
        let written = CodecErr::catch(write);
        if matches!(written, Err(_) | Ok(Err(TableErr::Backend { .. }))) {
            self.damaged.store(true, Ordering::Relaxed);
        }

        written?
    }

    /// Stores all of the changes or none. After an error it can be either, and the
    /// database may have to be opened again before the next write.
    pub fn commit(mut self) -> Result<(), DatabaseErr> {
        if self.damaged.into_inner() {
            return Err(DatabaseErr::WriteFailed);
        }
        let transaction = self.transaction.0.take().expect("only taken here");

        CodecErr::catch(|| transaction.commit())?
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
    ) -> Result<Result<Self::Table<K, V>, TableError>, TableErr> {
        self.attempt(|| Ok(self.transaction.open_table(definition)))
    }

    fn open_multimap_table<K: Key + 'static, V: Key + 'static>(
        &self,
        definition: MultimapTableDefinition<'_, K, V>,
    ) -> Result<Result<Self::MultimapTable<K, V>, TableError>, TableErr> {
        self.attempt(|| Ok(self.transaction.open_multimap_table(definition)))
    }
}

/// redb's database, write transaction or table. Dropping it closes it or undoes the
/// writes, where redb can panic at damaged data. The panic ends here, because a drop
/// cannot return an error.
pub struct CatchDrop<T>(pub Option<T>);

impl<T> Deref for CatchDrop<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.0.as_ref().expect("only `commit` takes it")
    }
}

impl<T> DerefMut for CatchDrop<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.0.as_mut().expect("only `commit` takes it")
    }
}

impl<T> Drop for CatchDrop<T> {
    fn drop(&mut self) {
        let _ = CodecErr::catch(|| drop(self.0.take()));
    }
}
