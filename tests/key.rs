// show changing of newtype inner privacy
// show changing of newtype name (or document if changing name does not require a migration)
// show changing of key_name

// each macro flavor gets its own sub module within here for organization
// each macro implements versioning from 0 -> 1 -> 2
// with helper functions to run the tests

use redbdber::redb_backend::key::VersionedKey;

// ---------------------------------------------------------------------------
// helpers used by the tests below
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// `define_native_key!` — native codec; the macro defines the wrapper struct
// ---------------------------------------------------------------------------

mod native_generated {
    use redbdber::redb_backend::key::define_native_key;

    pub mod v0 {
        use super::*;

        // generates `pub struct AccountId(pub u16);` plus the key wiring
        define_native_key! {
            pub key AccountId {
                native = u16;
            }
        }
    }

    pub mod v1 {
        use super::*;

        define_native_key! {
            pub key AccountId {
                version = 1;
                previous = super::v0::AccountIdKeyV0;

                migrate(previous) {
                    Ok(Self(u32::from(previous.into_inner().0)))
                }

                native = u32;
            }
        }
    }

    // current version
    define_native_key! {
        pub key AccountId {
            version = 2;
            previous = v1::AccountIdKeyV1;

            migrate(previous) {
                Ok(Self(u64::from(previous.into_inner().0)))
            }

            native = u64;
        }
    }
}

// ---------------------------------------------------------------------------
// `define_native_newtype_key!` — native codec over an already-defined newtype
// ---------------------------------------------------------------------------

mod native_newtype {
    use redbdber::redb_backend::key::define_native_newtype_key;

    pub mod v0 {
        use super::*;

        #[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub struct JobId(pub u16);

        define_native_newtype_key! {
            pub key JobId {
                key_name = "JobId";
                native = u16;
            }
        }
    }

    pub mod v1 {
        use super::*;

        #[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub struct JobId(pub u32);

        define_native_newtype_key! {
            pub key JobId {
                key_name = "JobId";
                version = 1;
                previous = super::v0::JobIdKeyV0;

                migrate(previous) {
                    Ok(Self(u32::from(previous.into_inner().0)))
                }

                native = u32;
            }
        }
    }

    // current version
    #[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub struct JobId(pub u64);

    define_native_newtype_key! {
        pub key JobId {
            key_name = "JobId";
            version = 2;
            previous = v1::JobIdKeyV1;

            migrate(previous) {
                Ok(Self(u64::from(previous.into_inner().0)))
            }

            native = u64;
        }
    }
}

// ---------------------------------------------------------------------------
// `define_rkyv_key!` — rkyv codec
// ---------------------------------------------------------------------------

mod rkyv_codec {
    use redbdber::redb_backend::key::define_rkyv_key;

    pub mod v0 {
        use super::*;

        #[derive(
            rkyv::Archive,
            rkyv::Serialize,
            rkyv::Deserialize,
            Debug,
            Clone,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
        )]
        pub struct ScheduledJob {
            pub id: u16,
            pub run_at_ms: u64,
            pub priority: u16,
            pub queue: String,
        }

        define_rkyv_key! {
            pub key ScheduledJob {
                key_name = "ScheduledJob";

                compare(left, right) {
                    left.run_at_ms
                        .to_native()
                        .cmp(&right.run_at_ms.to_native())
                        .then_with(|| left.id.to_native().cmp(&right.id.to_native()))
                }
            }
        }
    }

    pub mod v1 {
        use super::*;

        #[derive(
            rkyv::Archive,
            rkyv::Serialize,
            rkyv::Deserialize,
            Debug,
            Clone,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
        )]
        pub struct ScheduledJob {
            pub id: u32,
            pub run_at_ms: u64,
            pub priority: u16,
            pub queue: String,
        }

        define_rkyv_key! {
            pub key ScheduledJob {
                key_name = "ScheduledJob";
                version = 1;
                previous = super::v0::ScheduledJobKeyV0;

                migrate(previous) {
                    let previous = previous.into_inner();
                    Ok(Self {
                        id: u32::from(previous.id),
                        run_at_ms: previous.run_at_ms,
                        priority: previous.priority,
                        queue: previous.queue,
                    })
                }

                compare(left, right) {
                    left.run_at_ms
                        .to_native()
                        .cmp(&right.run_at_ms.to_native())
                        .then_with(|| left.id.to_native().cmp(&right.id.to_native()))
                }
            }
        }
    }

    // current version
    #[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, Debug, Clone, PartialEq, Eq)]
    pub struct ScheduledJob {
        pub id: u64,
        pub run_at_ms: u64,
        pub priority: u16,
        pub queue: String,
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

    define_rkyv_key! {
        pub key ScheduledJob {
            key_name = "ScheduledJob";
            version = 2;
            previous = v1::ScheduledJobKeyV1;

            migrate(previous) {
                let previous = previous.into_inner();
                Ok(Self {
                    id: u64::from(previous.id),
                    run_at_ms: previous.run_at_ms,
                    priority: previous.priority,
                    queue: previous.queue,
                })
            }

            compare(left, right) {
                left.run_at_ms
                    .to_native()
                    .cmp(&right.run_at_ms.to_native())
                    .then_with(|| left.id.to_native().cmp(&right.id.to_native()))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// migration chains: each flavor walks v0 -> v1 -> v2 over its full key types
// ---------------------------------------------------------------------------

#[test]
fn native_generated_migration_chain() {
    use native_generated::{AccountId, AccountIdKeyV2, v0, v1};

    let v0 = v0::AccountIdKeyV0::from(v0::AccountId(7));

    let v1 = <v1::AccountIdKeyV1 as VersionedKey>::migrate_from_previous(v0).unwrap();

    let v2 = <AccountIdKeyV2 as VersionedKey>::migrate_from_previous(v1).unwrap();

    assert_eq!(v2, AccountIdKeyV2::from(AccountId(7)));
}

#[test]
fn native_newtype_migration_chain() {
    use native_newtype::{JobId, JobIdKeyV2, v0, v1};

    let v0 = v0::JobIdKeyV0::from(v0::JobId(7));

    let v1 = <v1::JobIdKeyV1 as VersionedKey>::migrate_from_previous(v0).unwrap();

    let v2 = <JobIdKeyV2 as VersionedKey>::migrate_from_previous(v1).unwrap();

    assert_eq!(v2, JobIdKeyV2::from(JobId(7)));
}

#[test]
fn rkyv_migration_chain() {
    use rkyv_codec::{ScheduledJob, ScheduledJobKeyV2, v0, v1};

    let v0 = v0::ScheduledJobKeyV0::from(v0::ScheduledJob {
        id: 7,
        run_at_ms: 1_725_000_000_000,
        priority: 10,
        queue: String::from("critical"),
    });

    let v1 = <v1::ScheduledJobKeyV1 as VersionedKey>::migrate_from_previous(v0).unwrap();

    let v2 = <ScheduledJobKeyV2 as VersionedKey>::migrate_from_previous(v1).unwrap();

    assert_eq!(
        v2,
        ScheduledJobKeyV2::from(ScheduledJob {
            id: 7,
            run_at_ms: 1_725_000_000_000,
            priority: 10,
            queue: String::from("critical"),
        }),
    );
}

// ---------------------------------------------------------------------------
// native codecs serialize through the underlying native type
// ---------------------------------------------------------------------------

#[test]
fn native_generated_uses_u64_codec() {
    use native_generated::{AccountId, AccountIdKeyV2};

    key_type_check_owned(AccountIdKeyV2::from(AccountId(42)));

    let wrapped_key = AccountIdKeyV2::from(AccountId(42));

    let wrapped_bytes = <AccountIdKeyV2 as ::redb::Value>::as_bytes(&wrapped_key);

    let native_bytes = <u64 as ::redb::Value>::as_bytes(&42_u64);

    assert_eq!(wrapped_bytes.as_ref(), native_bytes.as_ref());
}

#[test]
fn native_newtype_uses_u64_codec() {
    use native_newtype::{JobId, JobIdKeyV2};

    key_type_check_owned(JobIdKeyV2::from(JobId(42)));

    let key = JobIdKeyV2::from(JobId(7));
    key_type_check_borrowed(&key);

    let wrapped_key = JobIdKeyV2::from(JobId(42));

    let wrapped_bytes = <JobIdKeyV2 as ::redb::Value>::as_bytes(&wrapped_key);

    let native_bytes = <u64 as ::redb::Value>::as_bytes(&42_u64);

    assert_eq!(wrapped_bytes.as_ref(), native_bytes.as_ref());
}

// ---------------------------------------------------------------------------
// rkyv codec round-trips and compares correctly
// ---------------------------------------------------------------------------

#[test]
fn rkyv_key_round_trips() {
    use rkyv_codec::{ScheduledJob, ScheduledJobKeyV2};

    let job = ScheduledJob {
        id: 1,
        run_at_ms: 1_725_000_000_000,
        priority: 10,
        queue: String::from("critical"),
    };

    key_type_check_owned(ScheduledJobKeyV2::from(job.clone()));

    let key = ScheduledJobKeyV2::from(job);

    let bytes = <ScheduledJobKeyV2 as ::redb::Value>::as_bytes(&key);

    let decoded = <ScheduledJobKeyV2 as ::redb::Value>::from_bytes(bytes.as_ref());

    assert_eq!(decoded, key);
}

#[test]
fn archived_compare_matches_ord() {
    use rkyv_codec::{ScheduledJob, ScheduledJobKeyV2};

    let first = ScheduledJobKeyV2::from(ScheduledJob {
        id: 1,
        run_at_ms: 1_725_000_000_000,
        priority: 10,
        queue: String::from("critical"),
    });

    let second = ScheduledJobKeyV2::from(ScheduledJob {
        id: 2,
        run_at_ms: 1_725_000_000_000,
        priority: 5,
        queue: String::from("default"),
    });

    let first_bytes = <ScheduledJobKeyV2 as ::redb::Value>::as_bytes(&first);

    let second_bytes = <ScheduledJobKeyV2 as ::redb::Value>::as_bytes(&second);

    let ordering =
        <ScheduledJobKeyV2 as ::redb::Key>::compare(first_bytes.as_ref(), second_bytes.as_ref());

    assert_eq!(ordering, first.as_inner().cmp(second.as_inner()));
}

// ---------------------------------------------------------------------------
// type names and schema assertions for the current version of each flavor
// ---------------------------------------------------------------------------

#[test]
fn type_names_come_from_versioned_key() {
    assert_eq!(
        <native_generated::AccountIdKeyV2 as ::redb::Value>::type_name(),
        ::redb::TypeName::new("AccountId@2"),
    );

    assert_eq!(
        <native_newtype::JobIdKeyV2 as ::redb::Value>::type_name(),
        ::redb::TypeName::new("JobId@2"),
    );

    assert_eq!(
        <rkyv_codec::ScheduledJobKeyV2 as ::redb::Value>::type_name(),
        ::redb::TypeName::new("ScheduledJob@2"),
    );
}

#[test]
fn schema_assertions_are_available_on_key_aliases() {
    let _: () = native_generated::AccountIdKeyV2::assert_schema();
    let _: () = native_newtype::JobIdKeyV2::assert_schema();
    let _: () = rkyv_codec::ScheduledJobKeyV2::assert_schema();
}
