// define_key!
// implements versionedKey and the codec trait for T
// generates a type alias for Key<T, C, VERSION> named TKey
// where the type alias is named TKeyV0 or TKeyV1 for version 0 or 1, respectively
// only the type alias is exported. the rest, although technically pub as required by the type alias, is still private
// if rykv is used, the required rykc derives are exported so the user doesn't need to add rkyv as a dependency
// macro will call compile time const check
//! Integration tests for keys.

use redbdber::redb_backend::key::define_key;

mod v0 {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub struct JobId(pub u16);

    define_key! {
        pub key JobId {
            name = "JobId";
            codec = native(u16) {
                from_native(value) {
                    Self(value)
                }
                as_native(this) {
                    &this.0
                }
            }
        }
    }
}

mod v1 {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub struct JobId(pub u32);

    define_key! {
        pub key JobId {
            name = "JobId";
            version = 1;
            previous = v0::JobIdKeyV0;

            migrate(previous) {
                Ok(Self(u32::from(previous.into_inner().0)))
            }

            codec = native(u32) {
                from_native(value) {
                    Self(value)
                }

                as_native(this) {
                    &this.0
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct JobId(u64);

define_key! {
    key JobId {
        name = "JobId";
        version = 2;
        previous = v1::JobIdKeyV1;

        migrate(previous) {
            Ok(Self(u64::from(previous.into_inner().0)))
        }

        codec = native(u64) {
            from_native(value) {
                Self(value)
            }

            as_native(this) {
                &this.0
            }
        }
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

define_key! {
    key ScheduledJob {
        name = "ScheduledJob";

        codec = rkyv {
            compare(left, right) {
                left.run_at_ms
                    .to_native()
                    .cmp(&right.run_at_ms.to_native())
                    .then_with(|| left.id.to_native().cmp(&right.id.to_native()))
            }
        }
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

// #[test]
// fn migration_chain_uses_full_key_types() {
//     let v0 = v0::JobIdKeyV0::from(v0::JobId(7));

//     let v1 = <v1::JobIdKeyV1 as VersionedKey>::migrate_from_previous(v0).unwrap();

//     let v2 = <JobIdKeyV2 as VersionedKey>::migrate_from_previous(v1).unwrap();

//     assert_eq!(v2, JobIdKeyV2::from(JobId(7)));
// }

#[test]
fn native_newtype_uses_u64_codec() {
    key_type_check_owned(JobIdKeyV2::from(JobId(42)));

    let key = JobIdKeyV2::from(JobId(7));
    key_type_check_borrowed(&key);

    let wrapped_key = JobIdKeyV2::from(JobId(42));

    let wrapped_bytes = <JobIdKeyV2 as ::redb::Value>::as_bytes(&wrapped_key);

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

    key_type_check_owned(ScheduledJobKeyV0::from(job.clone()));

    let key = ScheduledJobKeyV0::from(job);

    let bytes = <ScheduledJobKeyV0 as ::redb::Value>::as_bytes(&key);

    let decoded = <ScheduledJobKeyV0 as ::redb::Value>::from_bytes(bytes.as_ref());

    assert_eq!(decoded, key);
}

#[test]
fn archived_compare_matches_ord() {
    let first = ScheduledJobKeyV0::from(ScheduledJob {
        id: 1,
        run_at_ms: 1_725_000_000_000,
        priority: 10,
        queue: String::from("critical"),
    });

    let second = ScheduledJobKeyV0::from(ScheduledJob {
        id: 2,
        run_at_ms: 1_725_000_000_000,
        priority: 5,
        queue: String::from("default"),
    });

    let first_bytes = <ScheduledJobKeyV0 as ::redb::Value>::as_bytes(&first);

    let second_bytes = <ScheduledJobKeyV0 as ::redb::Value>::as_bytes(&second);

    let ordering =
        <ScheduledJobKeyV0 as ::redb::Key>::compare(first_bytes.as_ref(), second_bytes.as_ref());

    assert_eq!(ordering, first.as_inner().cmp(second.as_inner()));
}

#[test]
fn native_type_name_comes_from_versioned_key() {
    assert_eq!(
        <JobIdKeyV2 as ::redb::Value>::type_name(),
        ::redb::TypeName::new("JobId@2"),
    );
}

#[test]
fn rkyv_type_name_comes_from_versioned_key() {
    assert_eq!(
        <ScheduledJobKeyV0 as ::redb::Value>::type_name(),
        ::redb::TypeName::new("ScheduledJob@0"),
    );
}

#[test]
fn schema_assertions_are_available_on_key_aliases() {
    let _: () = JobIdKeyV2::assert_schema();
    let _: () = ScheduledJobKeyV0::assert_schema();
}
