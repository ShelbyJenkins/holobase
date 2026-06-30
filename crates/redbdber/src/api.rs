#[derive(Debug, thiserror::Error)]
#[error("Migration error for {migration_type}::{name} {from_version}v -> {to_version}v: {message}")]
pub struct MigrationErr {
    migration_type: &'static str,
    name: &'static str,
    from_version: usize,
    to_version: usize,
    message: String,
}

impl MigrationErr {
    pub fn new(
        migration_type: &'static str,
        name: &'static str,
        from_version: usize,
        to_version: usize,
        message: String,
    ) -> Self {
        Self {
            migration_type,
            name,
            from_version,
            to_version,
            message,
        }
    }
}

pub trait VersionedKey: Sized {
    type Previous: VersionedKey;

    const VERSION: usize;
    const NAME: &'static str;

    fn migration_error(message: impl Into<String>) -> MigrationErr {
        MigrationErr::new(
            "key",
            Self::NAME,
            Self::Previous::VERSION,
            Self::VERSION,
            message.into(),
        )
    }

    fn migrate_from_previous(previous: Self::Previous) -> Result<Self, MigrationErr>;
}
