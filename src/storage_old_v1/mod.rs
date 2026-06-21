//! Enabling redb's `uuid` feature lets tables use `uuid::Uuid` directly as keys or values by compiling in redb's `Value` and `Key` implementations for UUIDs; this gives us a fixed-width 16-byte on-disk representation and bytewise ordering without manually converting UUIDs to `[u8; 16]`, `u128`, or strings, while UUID generation itself still comes from the separate `uuid` crate features such as `v7` and `js`.

// RedbDber

mod encoding;
mod operations;

pub use encoding::{DecodeError, EncodeError};
pub use operations::RedbOpErr;

struct Db {
    db: ::redb::Database,
}

impl Db {
    const DEFAULT_DB_PATH: &'static str = "default.redb";

    pub fn create() -> Self {
        Self::create_at(Self::DEFAULT_DB_PATH)
    }

    pub fn create_at(path: impl AsRef<std::path::Path>) -> Self {
        let path = path.as_ref();
        let db = ::redb::Database::create(path).unwrap();

        Self { db }
    }

    fn write_transaction(&mut self) -> ::redb::WriteTransaction {
        self.db.begin_write().unwrap()
    }

    fn read_transaction(&self) -> ::redb::ReadTransaction {
        ::redb::ReadableDatabase::begin_read(&self.db).unwrap()
    }
}
