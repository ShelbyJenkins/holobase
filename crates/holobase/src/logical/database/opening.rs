//! redb can write a recovery header before it can read the Holobase marker.
//! Hold those writes under redb's file lock until the catalog has been checked.

use super::*;
use ::redb::{BackendError, Builder, ReadOnlyDatabase, StorageBackend};
use core::ops::Bound;
use std::{
    fs::File,
    io,
    sync::{Mutex, OnceLock},
};

#[derive(Clone, Copy)]
pub enum OpenMode {
    New,
    Existing,
    Reconcile,
    OpenOrCreate,
}

#[derive(Clone, Debug)]
pub struct OpeningFile(Arc<Opening>);

#[derive(Debug)]
struct Opening {
    file: FileBackend,
    original_len: OnceLock<u64>,
    is_shared: bool,
    accepted: AtomicBool,
    changes: Mutex<Vec<Change>>,
}

#[derive(Debug)]
enum Change {
    Resize(u64),
    Write(u64, Vec<u8>),
    Sync,
}

impl OpeningFile {
    fn new(file: File) -> Self {
        Self::with(file, false)
    }

    /// Writes straight to the file. Buffered writes would outlive redb's writer lock and
    /// could overwrite a peer's commit.
    pub fn shared(file: File) -> Self {
        Self::with(file, true)
    }

    fn with(file: File, is_shared: bool) -> Self {
        Self(Arc::new(Opening {
            file: FileBackend::new(file),
            original_len: OnceLock::new(),
            is_shared,
            accepted: AtomicBool::new(is_shared),
            changes: Mutex::new(Vec::new()),
        }))
    }

    pub fn open_read_only(
        file: File,
        builder: &Builder,
    ) -> Result<ReadOnlyDatabase, DatabaseError> {
        let opening = Self::new(file);
        // Read-only checks need the same locking policy but have no writes to buffer.
        opening.accept()?;
        builder.open_read_only_with_backend(opening)
    }

    pub fn open(
        path: &Path,
        mode: OpenMode,
        id: DatabaseId,
        builder: &Builder,
    ) -> Result<(::redb::Database, Catalog), DatabaseErr> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(matches!(mode, OpenMode::New))
            .create(matches!(mode, OpenMode::OpenOrCreate))
            .open(path)
            .map_err(|error| match (mode, error.kind()) {
                (_, ErrorKind::NotFound) => DatabaseErr::FileMissing,
                (OpenMode::New, ErrorKind::AlreadyExists) => DatabaseErr::FileExists,
                (OpenMode::New, _) => DatabaseErr::backend("create", error),
                _ => DatabaseErr::database(error.into()),
            })?;
        let opening = Self::new(file);
        let database = builder
            .create_with_backend(opening.clone())
            .map_err(DatabaseErr::database)?;
        // Another opener may have initialized a newly created file before redb locked it.
        let len = opening
            .original_len()
            .map_err(|error| DatabaseErr::backend("open", error))?;
        let catalog = match (mode, len) {
            (OpenMode::New, 1..) => return Err(DatabaseErr::FileExists),
            (OpenMode::Existing | OpenMode::Reconcile, 0) => {
                return Err(DatabaseErr::backend("open", "the file is empty"));
            }
            (_, 0) => Catalog::New(id),
            // A creation that was interrupted leaves a file without any table.
            (OpenMode::OpenOrCreate, _) if Database::has_no_tables(&database)? => Catalog::New(id),
            _ => Catalog::Existing(Database::stored_tables(&database, id)?),
        };
        opening
            .accept()
            .map_err(|error| DatabaseErr::backend("open", error))?;

        Ok((database, catalog))
    }

    // Sample the length only after redb has acquired its lock. An unfinished file counts
    // as empty, so that redb initializes it again.
    fn original_len(&self) -> Result<u64, BackendError> {
        if let Some(&len) = self.0.original_len.get() {
            return Ok(len);
        }
        let mut len = self.0.file.len()?;
        if self.is_unfinished(len)? {
            len = 0;
        }
        Ok(*self.0.original_len.get_or_init(|| len))
    }

    // redb sets the length of a new file first and writes its magic number last. If that
    // is interrupted, the file has nothing but zeros around the rest of the header.
    fn is_unfinished(&self, len: u64) -> Result<bool, BackendError> {
        const MAGIC_NUMBER_LEN: usize = 9;
        const HEADER_LEN: usize = 320;
        const MAX_NEW_FILE_LEN: u64 = 1 << 20;

        if !(HEADER_LEN as u64..=MAX_NEW_FILE_LEN).contains(&len) {
            return Ok(false);
        }
        let mut bytes = vec![0; len as usize];
        self.0.file.read(0, &mut bytes)?;
        bytes.drain(MAGIC_NUMBER_LEN..HEADER_LEN);
        Ok(bytes.iter().all(|&byte| byte == 0))
    }

    fn accept(&self) -> Result<(), BackendError> {
        // Preserve the order of writes and durability barriers, including during recovery.
        let mut changes = self.0.changes.lock().unwrap();
        for change in core::mem::take(&mut *changes) {
            match change {
                Change::Resize(len) => self.0.file.set_len(len)?,
                Change::Write(offset, data) => self.0.file.write(offset, &data)?,
                Change::Sync => self.0.file.sync_data()?,
            }
        }
        self.0.accepted.store(true, Ordering::Release);
        Ok(())
    }

    fn lock_error(start: Bound<u64>, end: Bound<u64>, error: BackendError) -> BackendError {
        // redb retries unsupported ranges with a whole-file lock. If that too is
        // unsupported, it would open the file unlocked.
        if !matches!(start, Bound::Unbounded | Bound::Included(0)) || end != Bound::Unbounded {
            return error;
        }
        let error = io::Error::from(error);
        if error.kind() == ErrorKind::Unsupported {
            return io::Error::other("holobase requires file locking").into();
        }
        error.into()
    }
}

impl StorageBackend for OpeningFile {
    fn len(&self) -> Result<u64, BackendError> {
        // redb asks for the length first, while its lock keeps every peer from writing.
        if self.0.is_shared && self.0.original_len.get().is_none() && self.original_len()? == 0 {
            self.0.file.set_len(0)?;
        }
        if self.0.accepted.load(Ordering::Acquire) {
            return self.0.file.len();
        }
        for change in self.0.changes.lock().unwrap().iter().rev() {
            if let Change::Resize(len) = change {
                return Ok(*len);
            }
        }
        self.original_len()
    }

    fn read(&self, offset: u64, out: &mut [u8]) -> Result<(), BackendError> {
        if self.0.accepted.load(Ordering::Acquire) {
            return self.0.file.read(offset, out);
        }
        let changes = self.0.changes.lock().unwrap();
        let mut len = self.original_len()?;
        let end = offset
            .checked_add(out.len() as u64)
            .ok_or_else(|| io::Error::from(ErrorKind::UnexpectedEof))?;
        let existing = len.min(end).saturating_sub(offset) as usize;
        self.0.file.read(offset, &mut out[..existing])?;
        out[existing..].fill(0);
        for change in changes.iter() {
            match change {
                Change::Resize(size) => {
                    len = *size;
                    out[len.min(end).saturating_sub(offset) as usize..].fill(0);
                }
                Change::Write(at, data) => {
                    let start = offset.max(*at);
                    let stop = end.min(at + data.len() as u64);
                    if start < stop {
                        out[(start - offset) as usize..(stop - offset) as usize]
                            .copy_from_slice(&data[(start - at) as usize..(stop - at) as usize]);
                    }
                }
                Change::Sync => {}
            }
        }
        if end > len {
            return Err(io::Error::from(ErrorKind::UnexpectedEof).into());
        }
        Ok(())
    }

    fn set_len(&self, len: u64) -> Result<(), BackendError> {
        if self.0.accepted.load(Ordering::Acquire) {
            return self.0.file.set_len(len);
        }
        self.0.changes.lock().unwrap().push(Change::Resize(len));
        Ok(())
    }

    fn write(&self, offset: u64, data: &[u8]) -> Result<(), BackendError> {
        if self.0.accepted.load(Ordering::Acquire) {
            return self.0.file.write(offset, data);
        }
        self.0
            .changes
            .lock()
            .unwrap()
            .push(Change::Write(offset, data.to_vec()));
        Ok(())
    }

    fn sync_data(&self) -> Result<(), BackendError> {
        if self.0.accepted.load(Ordering::Acquire) {
            return self.0.file.sync_data();
        }
        self.0.changes.lock().unwrap().push(Change::Sync);
        Ok(())
    }

    fn try_lock_range(&self, start: Bound<u64>, end: Bound<u64>) -> Result<bool, BackendError> {
        self.0
            .file
            .try_lock_range(start, end)
            .map_err(|error| Self::lock_error(start, end, error))
    }

    fn try_lock_shared_range(
        &self,
        start: Bound<u64>,
        end: Bound<u64>,
    ) -> Result<bool, BackendError> {
        self.0
            .file
            .try_lock_shared_range(start, end)
            .map_err(|error| Self::lock_error(start, end, error))
    }

    fn lock_range(&self, start: Bound<u64>, end: Bound<u64>) -> Result<(), BackendError> {
        self.0.file.lock_range(start, end)
    }

    fn lock_shared_range(&self, start: Bound<u64>, end: Bound<u64>) -> Result<(), BackendError> {
        self.0.file.lock_shared_range(start, end)
    }

    fn unlock_range(&self, start: Bound<u64>, end: Bound<u64>) -> Result<(), BackendError> {
        self.0.file.unlock_range(start, end)
    }

    fn query_lock_range(&self, start: Bound<u64>, end: Bound<u64>) -> Result<bool, BackendError> {
        self.0.file.query_lock_range(start, end)
    }

    fn close(&self) -> Result<(), BackendError> {
        self.0.file.close()
    }
}
