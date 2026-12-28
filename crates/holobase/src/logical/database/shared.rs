//! Holobase - Shared database opening
//! ==================================
//!
//! A read-only guard excludes catalog changes while redb admits a shared writer.

use super::*;
use ::redb::{ReadOnlyDatabase, TransactionError};
use std::{
    fs::{File, Metadata},
    io, thread,
    time::Duration,
};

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
    /// Use a local filesystem. Without byte-range locks, opening fails with
    /// [`SharedOpenErr::Unsupported`].
    ///
    /// Writes and calls to this method can wait for an active write transaction
    /// on the same file to finish. There is no timeout.
    ///
    /// Drop all handles and snapshots before replacing the database file.
    /// Existing handles keep using the original file. New opens can use the
    /// replacement without warning.
    ///
    /// # Platforms
    ///
    /// On Unix, a child created by `fork` without `exec` can keep database locks
    /// alive after the parent exits.
    ///
    /// Shared access is tested on Windows, Linux and macOS. Other Apple targets
    /// are untested. On iOS, drop all handles and snapshots before suspension.
    /// The system can terminate an app suspended while holding a file lock.
    pub fn open_shared_existing(&self, path: impl AsRef<Path>) -> Result<D, SharedOpenErr> {
        TableSpec::assert_distinct(self.tables);
        let file = SharedFile::open(path.as_ref())
            .map_err(|error| SharedOpenErr::database(error.into()))?;
        let mut builder = self.redb_builder(ConcurrencyMode::MultiWriter);
        builder.set_repair_callback(::redb::RepairSession::abort);

        // Validate before redb can write even a recovery header. Keep the guard
        // open across both checks, but let each snapshot end with its check.
        let guard = self
            .open_shared_reader(file.reader, &builder)
            .map_err(SharedOpenErr::database)?;
        self.checked_read(&guard)?;

        // Buffered opening writes would outlive redb's writer lock and could
        // overwrite a peer's commit. Let redb publish them under its own lock.
        let database = builder
            .create_with_backend(FileBackend::new(file.writer))
            .map_err(SharedOpenErr::database)?;
        self.checked_read(&database)?;
        guard.close().map_err(SharedOpenErr::database)?;

        Ok((self.wrap)(Database {
            database: Arc::new(database),
        }))
    }

    fn open_shared_reader(
        &self,
        file: File,
        builder: &::redb::Builder,
    ) -> Result<ReadOnlyDatabase, DatabaseError> {
        loop {
            for _ in 0..3 {
                let backend = FileBackend::new(file.try_clone()?);
                match builder.open_read_only_with_backend(backend) {
                    Err(DatabaseError::RepairAborted) => thread::sleep(Duration::from_millis(5)),
                    opened => return opened,
                }
            }

            // redb also reports RepairAborted while a live writer is still opening.
            // Confirm recovery with a read-only open that excludes shared writers.
            let exclusive = self.redb_builder(ConcurrencyMode::ExclusiveWriter);
            match OpeningFile::open_read_only(file.try_clone()?, &exclusive) {
                Ok(probe) => probe.close()?,
                Err(DatabaseError::DatabaseAlreadyOpen) => {}
                Err(error) => return Err(error),
            }
        }
    }

    fn checked_read(
        &self,
        database: &impl ReadableDatabase,
    ) -> Result<::redb::ReadTransaction, SharedOpenErr> {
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
        Ok(read)
    }
}

impl ReadTransaction {
    pub fn read_existing<D>(
        builder: &DatabaseBuilder<D>,
        path: &Path,
    ) -> Result<Self, SharedOpenErr> {
        let (file, _) = SharedFile::open_regular(path, OpenOptions::new().read(true))
            .map_err(|error| SharedOpenErr::database(error.into()))?;
        let shared = builder.redb_builder(ConcurrencyMode::MultiWriter);
        let database = builder
            .open_shared_reader(file, &shared)
            .map_err(SharedOpenErr::database)?;
        let transaction = builder.checked_read(&database)?;
        Ok(Self {
            transaction: Arc::new((transaction, None)),
        })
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
        let (writer, _writer_metadata) =
            Self::open_regular(path, OpenOptions::new().read(true).write(true))?;

        #[cfg(windows)]
        let reader = Self::reopen(&writer)?;
        #[cfg(unix)]
        let reader = {
            use std::os::unix::fs::MetadataExt;
            let (reader, metadata) = Self::open_regular(path, OpenOptions::new().read(true))?;
            if (_writer_metadata.dev(), _writer_metadata.ino()) != (metadata.dev(), metadata.ino())
            {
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

    fn open_regular(path: &Path, options: &mut OpenOptions) -> io::Result<(File, Metadata)> {
        #[cfg(any(target_os = "linux", target_vendor = "apple"))]
        {
            use std::os::unix::fs::OpenOptionsExt;

            // Opening a FIFO can wait before we can inspect the descriptor.
            options.custom_flags(libc::O_NONBLOCK);
        }

        let file = options.open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "expected a regular database file",
            ));
        }
        Ok((file, metadata))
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
