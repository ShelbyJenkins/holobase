//! Holotype - Databases and transactions
//! ======================================
//!
//! Opens and creates database files, and starts the transactions that their
//! tables are read and written in.

use ::redb::{DatabaseError, ReadableDatabase, StorageError, backends::FileBackend};
use std::{fs::OpenOptions, io::ErrorKind, path::Path, sync::Arc};

/// A database operation failure.
#[derive(Debug, thiserror::Error)]
pub enum DatabaseErr {
    #[error("the database file already exists")]
    FileExists,
    #[error("the database file does not exist")]
    FileMissing,
    #[error("the database is already open")]
    AlreadyOpen,
    #[error("database operation {operation} failed: {message}")]
    Backend {
        operation: &'static str,
        message: String,
    },
}

impl DatabaseErr {
    fn backend(operation: &'static str, error: impl core::fmt::Display) -> Self {
        Self::Backend {
            operation,
            message: error.to_string(),
        }
    }
}

/// An open database file.
pub struct Database {
    database: ::redb::Database,
}

impl Database {
    /// Creates a database in a new file.
    pub fn create_new(path: impl AsRef<Path>) -> Result<Self, DatabaseErr> {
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

        Self::new(::redb::Database::builder().create_with_backend(FileBackend::new(file)))
    }

    /// Opens the database in an existing file.
    pub fn open_existing(path: impl AsRef<Path>) -> Result<Self, DatabaseErr> {
        match ::redb::Database::open(path) {
            Err(DatabaseError::Storage(StorageError::Io(error)))
                if error.kind() == ErrorKind::NotFound =>
            {
                Err(DatabaseErr::FileMissing)
            }
            opened => Self::new(opened),
        }
    }

    /// Opens the database in a file, or creates it if the file is missing.
    pub fn open_or_create(path: impl AsRef<Path>) -> Result<Self, DatabaseErr> {
        Self::new(::redb::Database::create(path))
    }

    fn new(opened: Result<::redb::Database, DatabaseError>) -> Result<Self, DatabaseErr> {
        match opened {
            Ok(database) => Ok(Self { database }),
            Err(DatabaseError::DatabaseAlreadyOpen) => Err(DatabaseErr::AlreadyOpen),
            Err(error) => Err(DatabaseErr::backend("open", error)),
        }
    }

    /// Starts a read transaction. It sees the database as it is now, whatever is
    /// written later.
    pub fn read(&self) -> Result<ReadTransaction, DatabaseErr> {
        let transaction = self
            .database
            .begin_read()
            .map_err(|error| DatabaseErr::backend("read", error))?;

        Ok(ReadTransaction {
            transaction: Arc::new(transaction),
        })
    }

    /// Starts a write transaction. There can be only one, so this waits until any
    /// other has ended.
    pub fn write(&self) -> Result<WriteTransaction, DatabaseErr> {
        let transaction = self
            .database
            .begin_write()
            .map_err(|error| DatabaseErr::backend("write", error))?;

        Ok(WriteTransaction { transaction })
    }
}

/// A database as it was when the transaction started.
pub struct ReadTransaction {
    pub(crate) transaction: Arc<::redb::ReadTransaction>,
}

/// Changes that nobody else sees until they are committed. Dropping it discards
/// them.
pub struct WriteTransaction {
    pub(crate) transaction: ::redb::WriteTransaction,
}

impl WriteTransaction {
    /// Stores all of the changes or none. After an error it can be either, and the
    /// database may have to be opened again before the next write.
    pub fn commit(self) -> Result<(), DatabaseErr> {
        self.transaction
            .commit()
            .map_err(|error| DatabaseErr::backend("commit", error))
    }
}
