//! Integration tests for keys.
use redbdber::{api::MigrationErr, redb_backend::key::*};

// define_key!
// implements versionedKey and the codec trait for T
// generates a type alias for Key<T, C, VERSION> named TKey
// where the type alias is named TKeyV0 or TKeyV1 for version 0 or 1, respectively
// only the type alias is exported. the rest, although technically pub as required by the type alias, is still private
// if rykv is used, the required rykc derives are exported so the user doesn't need to add rkyv as a dependency
// macro will call compile time const check
mod v0 {
    use super::*;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub struct JobId(pub u16);

    pub type JobIdKey = Key<JobId, Native, 0>;

    impl VersionedKey for JobId {
        type Codec = Native;
        type Previous = Self;

        const VERSION: usize = JobIdKey::KEY_VERSION;
        const NAME: &'static str = "myapp::JobId";

        fn migrate_from_previous(previous: Self::Previous) -> Result<Self, MigrationErr> {
            Ok(previous)
        }
    }

    impl NativeKey for JobId {
        type N = u16;

        fn from_native(value: Self::N) -> Self {
            Self(value)
        }

        fn as_native(&self) -> &Self::N {
            &self.0
        }
    }
}

mod v1 {
    use super::*;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub struct JobId(pub u32);

    pub type JobIdKey = Key<JobId, Native, 1>;

    impl VersionedKey for JobId {
        type Codec = Native;
        type Previous = v0::JobIdKey;

        const VERSION: usize = JobIdKey::KEY_VERSION;
        const NAME: &'static str = "myapp::JobId";

        fn migrate_from_previous(previous: Self::Previous) -> Result<Self, MigrationErr> {
            Ok(Self(u32::from(previous.into_inner().0)))
        }
    }

    impl NativeKey for JobId {
        type N = u32;

        fn from_native(value: Self::N) -> Self {
            Self(value)
        }

        fn as_native(&self) -> &Self::N {
            &self.0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct JobId(u64);

type JobIdKey = Key<JobId, Native, 2>;

impl VersionedKey for JobId {
    type Codec = Native;
    type Previous = v1::JobIdKey;

    const VERSION: usize = JobIdKey::KEY_VERSION;
    const NAME: &'static str = "myapp::JobId";

    fn migrate_from_previous(previous: Self::Previous) -> Result<Self, MigrationErr> {
        Ok(Self(u64::from(previous.into_inner().0)))
    }
}

impl NativeKey for JobId {
    type N = u64;

    fn from_native(value: u64) -> Self {
        Self(value)
    }

    fn as_native(&self) -> &u64 {
        &self.0
    }
}

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ScheduledJob {
    id: u16,
    run_at_ms: u64,
    priority: u16,
    queue: String,
}

impl Ord for ScheduledJob {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.run_at_ms
            .cmp(&other.run_at_ms)
            .then_with(|| self.id.cmp(&other.id))
    }
}

impl PartialOrd for ScheduledJob {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

type ScheduledJobKey = Key<ScheduledJob, Rkyv, 0>;

impl VersionedKey for ScheduledJob {
    type Codec = Rkyv;
    type Previous = Self;

    const VERSION: usize = ScheduledJobKey::KEY_VERSION;
    const NAME: &'static str = "myapp::ScheduledJob";

    fn migrate_from_previous(previous: Self::Previous) -> Result<Self, MigrationErr> {
        Ok(previous)
    }
}

impl RkyvKey for ScheduledJob {
    fn compare_with_partial_deserialization(
        left: &rkyv::Archived<Self>,
        right: &rkyv::Archived<Self>,
    ) -> std::cmp::Ordering
    where
        Self: rkyv::Archive,
        rkyv::Archived<Self>:
            rkyv::Deserialize<Self, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
    {
        left.run_at_ms
            .to_native()
            .cmp(&right.run_at_ms.to_native())
            .then_with(|| left.id.to_native().cmp(&right.id.to_native()))
    }
}

fn key_type_check_owned<T>(key: T)
where
    T: ::redb::Key + 'static,
    for<'a> T: ::redb::Value<SelfType<'a> = T>,
{
    let bytes = <T as ::redb::Value>::as_bytes(&key);

    let _ = <T as ::redb::Value>::from_bytes(bytes.as_ref());
}

fn key_type_check_borrowed<T>(key: &T)
where
    T: ::redb::Key + 'static,
    for<'a> T: ::redb::Value<SelfType<'a> = T>,
{
    let _ = <T as ::redb::Value>::as_bytes(key);
}

#[test]
fn migration_chain_uses_full_key_types() {
    let v0 = v0::JobIdKey::from(v0::JobId(7));

    let v1 = <v1::JobIdKey as VersionedKey>::migrate_from_previous(v0).unwrap();

    let v2 = <JobIdKey as VersionedKey>::migrate_from_previous(v1).unwrap();

    assert_eq!(v2, JobIdKey::from(JobId(7)));
}

#[test]
fn native_newtype_uses_u64_codec() {
    key_type_check_owned(JobIdKey::from(JobId(42)));

    let key = JobIdKey::from(JobId(7));
    key_type_check_borrowed(&key);

    let wrapped_key = JobIdKey::from(JobId(42));

    let wrapped_bytes = <JobIdKey as ::redb::Value>::as_bytes(&wrapped_key);

    let native_bytes = <u64 as ::redb::Value>::as_bytes(&42_u64);

    assert_eq!(wrapped_bytes.as_ref(), native_bytes.as_ref());
}

#[test]
fn rkyv_key_round_trips() {
    let job = ScheduledJob {
        id: 1,
        run_at_ms: 1_725_000_000_000,
        priority: 10,
        queue: String::from("critical"),
    };

    key_type_check_owned(ScheduledJobKey::from(job.clone()));

    let key = ScheduledJobKey::from(job);

    let bytes = <ScheduledJobKey as ::redb::Value>::as_bytes(&key);

    let decoded = <ScheduledJobKey as ::redb::Value>::from_bytes(bytes.as_ref());

    assert_eq!(decoded, key);
}

#[test]
fn archived_compare_matches_ord() {
    let first = ScheduledJobKey::from(ScheduledJob {
        id: 1,
        run_at_ms: 1_725_000_000_000,
        priority: 10,
        queue: String::from("critical"),
    });

    let second = ScheduledJobKey::from(ScheduledJob {
        id: 2,
        run_at_ms: 1_725_000_000_000,
        priority: 5,
        queue: String::from("default"),
    });

    let first_bytes = <ScheduledJobKey as ::redb::Value>::as_bytes(&first);

    let second_bytes = <ScheduledJobKey as ::redb::Value>::as_bytes(&second);

    let ordering =
        <ScheduledJobKey as ::redb::Key>::compare(first_bytes.as_ref(), second_bytes.as_ref());

    assert_eq!(ordering, first.as_inner().cmp(second.as_inner()));
}

#[test]
fn native_type_name_comes_from_versioned_key() {
    assert_eq!(
        <JobIdKey as ::redb::Value>::type_name(),
        ::redb::TypeName::new("myapp::JobId@2"),
    );
}

#[test]
fn rkyv_type_name_comes_from_versioned_key() {
    assert_eq!(
        <ScheduledJobKey as ::redb::Value>::type_name(),
        ::redb::TypeName::new("myapp::ScheduledJob@0"),
    );
}

#[test]
fn schema_assertions_are_available_on_key_aliases() {
    let _: () = JobIdKey::assert_schema();
    let _: () = ScheduledJobKey::assert_schema();
}
