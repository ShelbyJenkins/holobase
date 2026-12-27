//! Holobase - Shared database opening
//! ==================================
//!
//! A read-only guard excludes catalog changes while redb admits a shared writer.

use super::*;
use ::redb::TransactionError;
use std::{fs::File, io};

/// A failure to open an existing database for shared access.
#[derive(Debug, thiserror::Error)]
pub enum SharedOpenErr {
    #[error(transparent)]
    Database(#[from] DatabaseErr),
    #[error("the table {table} must be created by an exclusive open")]
    TableMissing { table: &'static str },
    #[error("the database needs an exclusive open for recovery")]
    RecoveryRequired,
    #[error("another process uses an incompatible file locking protocol")]
    LockProtocolMismatch,
    #[error("shared database access is unsupported on this platform or filesystem")]
    Unsupported,
}

impl SharedOpenErr {
    fn database(error: DatabaseError) -> Self {
        match error {
            DatabaseError::RepairAborted => Self::RecoveryRequired,
            DatabaseError::LockProtocolMismatch => Self::LockProtocolMismatch,
            DatabaseError::Storage(StorageError::Unsupported) => Self::Unsupported,
            DatabaseError::Storage(StorageError::Io(error))
                if error.kind() == ErrorKind::Unsupported =>
            {
                Self::Unsupported
            }
            error => Self::Database(DatabaseErr::database(error)),
        }
    }
}

impl<D> DatabaseBuilder<D> {
    /// Opens a prepared database for reading and writing alongside other shared handles.
    /// All declared tables and indexes must already exist. Use an exclusive open for
    /// initialization, recovery or reconciliation after all handles and snapshots close.
    ///
    /// All writers must use compatible Holobase schemas and keep the catalog unchanged.
    /// Use a local filesystem with byte-range locks on Windows, Linux or Apple platforms.
    /// Opening and writing can wait for another write transaction to finish.
    pub fn open_shared_existing(&self, path: impl AsRef<Path>) -> Result<D, SharedOpenErr> {
        TableSpec::assert_distinct(self.tables);
        let file = SharedFile::open(path.as_ref())
            .map_err(|error| SharedOpenErr::database(error.into()))?;
        let mut builder = self.redb_builder(ConcurrencyMode::MultiWriter);
        builder.set_repair_callback(::redb::RepairSession::abort);

        // Validate before redb can write even a recovery header. Keep the guard
        // open across both checks, but let each snapshot end with its check.
        let guard = builder
            .open_read_only_with_backend(FileBackend::new(file.reader))
            .map_err(SharedOpenErr::database)?;
        self.check_shared(&guard)?;

        // Buffered opening writes would outlive redb's writer lock and could
        // overwrite a peer's commit. Let redb publish them under its own lock.
        let database = builder
            .create_with_backend(FileBackend::new(file.writer))
            .map_err(SharedOpenErr::database)?;
        self.check_shared(&database)?;
        guard.close().map_err(SharedOpenErr::database)?;

        Ok((self.wrap)(Database {
            database: Arc::new(database),
        }))
    }

    fn check_shared(&self, database: &impl ReadableDatabase) -> Result<(), SharedOpenErr> {
        let read = database.begin_read().map_err(|error| match error {
            TransactionError::Storage(error) => SharedOpenErr::database(error.into()),
            error => SharedOpenErr::Database(DatabaseErr::backend("open", error)),
        })?;
        let stored = Database::snapshot_tables(&read, self.id)?;
        for table in self.tables {
            if !table.is_stored(&stored)? {
                return Err(SharedOpenErr::TableMissing {
                    table: table.id.encode(),
                });
            }
            (table.check)(&read, TableCheck::Schema)?;
        }
        Ok(())
    }
}

// Independent lock owners for the same file. A cloned handle can share locks.
struct SharedFile {
    reader: File,
    writer: File,
}

impl SharedFile {
    #[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
    fn open(path: &Path) -> io::Result<Self> {
        let writer = OpenOptions::new().read(true).write(true).open(path)?;
        let metadata = writer.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "expected a regular database file",
            ));
        }

        #[cfg(windows)]
        let reader = Self::reopen(&writer)?;
        #[cfg(unix)]
        let reader = {
            use std::os::unix::fs::MetadataExt;
            let reader = File::open(path)?;
            let other = reader.metadata()?;
            if (metadata.dev(), metadata.ino()) != (other.dev(), other.ino()) {
                return Err(io::Error::other("the database file changed while opening"));
            }
            reader
        };
        Ok(Self { reader, writer })
    }

    #[cfg(not(any(windows, target_os = "linux", target_vendor = "apple")))]
    fn open(_: &Path) -> io::Result<Self> {
        Err(ErrorKind::Unsupported.into())
    }

    #[cfg(windows)]
    fn reopen(file: &File) -> io::Result<File> {
        use std::os::windows::io::{AsHandle, BorrowedHandle, HandleOrInvalid, OwnedHandle};

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn ReOpenFile(
                file: BorrowedHandle<'_>,
                access: u32,
                share: u32,
                flags: u32,
            ) -> HandleOrInvalid;
        }

        const GENERIC_READ: u32 = 0x8000_0000;
        const SHARE_READ_WRITE_DELETE: u32 = 1 | 2 | 4;
        // SAFETY: The borrow keeps the regular file open for the call. ReOpenFile
        // returns a new owned handle or INVALID_HANDLE_VALUE, checked by try_from.
        let reader =
            unsafe { ReOpenFile(file.as_handle(), GENERIC_READ, SHARE_READ_WRITE_DELETE, 0) };
        OwnedHandle::try_from(reader)
            .map(File::from)
            .map_err(|_| io::Error::last_os_error())
    }
}
