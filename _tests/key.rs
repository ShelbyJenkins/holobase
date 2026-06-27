// This suite demonstrates:
// - a public tuple field becoming private;
// - a Rust newtype rename while the logical key name stays stable;
// - a key_name change being rejected as a version-chain migration.
//
// Each macro flavor gets its own submodule for organization.
// Each macro implements versioning from 0 -> 1 -> 2.

use redbdber::key::VersionedKey;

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
    use redbdber::key::define_native_key;

    // This macro derives NAME from the Rust identifier, so renaming AccountId
    // would also change the logical key name and fail schema validation.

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
    use redbdber::key::define_native_newtype_key;

    pub mod v0 {
        use super::*;

        // v0 exposes the tuple field publicly.
        #[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub struct JobId(pub u16);

        define_native_newtype_key! {
            pub key JobId {
                key_name = "job_id";
                native = u16;
            }
        }
    }

    pub mod v1 {
        use super::*;

        // v1 makes the tuple field private and exposes domain methods instead.
        #[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub struct JobId(u32);

        impl JobId {
            pub const fn new(value: u32) -> Self {
                Self(value)
            }

            pub const fn into_native(self) -> u32 {
                self.0
            }

            pub const fn native(&self) -> &u32 {
                &self.0
            }
        }

        define_native_newtype_key! {
            pub key JobId {
                key_name = "job_id";
                version = 1;
                previous = super::v0::JobIdKeyV0;

                migrate(previous) {
                    Ok(Self::new(u32::from(previous.into_inner().0)))
                }

                native = u32;
                from_native(value) { Self::new(value) }
                as_native(this) { this.native() }
            }
        }
    }

    // The Rust type is renamed in v2, while the persisted logical key name
    // remains "job_id". Renaming the Rust type alone does not require a schema
    // migration; this version also widens the native representation to u64.
    #[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub struct TaskId(u64);

    impl TaskId {
        pub const fn new(value: u64) -> Self {
            Self(value)
        }

        pub const fn native(&self) -> &u64 {
            &self.0
        }
    }

    define_native_newtype_key! {
        pub key TaskId {
            key_name = "job_id";
            version = 2;
            previous = v1::JobIdKeyV1;

            migrate(previous) {
                Ok(Self::new(u64::from(previous.into_inner().into_native())))
            }

            native = u64;
            from_native(value) { Self::new(value) }
            as_native(this) { this.native() }
        }
    }
}

// ---------------------------------------------------------------------------
// `define_rkyv_key!` — rkyv codec
// ---------------------------------------------------------------------------

mod rkyv_codec {
    use redbdber::key::define_rkyv_key;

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
// invalid schema fixture: key_name is the stable logical identity
// ---------------------------------------------------------------------------

mod changed_key_name {
    pub struct V0;
    pub struct V1;

    impl redbdber::key::VersionedKey for V0 {
        type Codec = redbdber::key::native_key::NativeKeyMarker;
        type Previous = Self;

        const NAME: &'static str = "job_id";
        const VERSION: usize = 0;

        fn migrate_from_previous(
            previous: Self::Previous,
        ) -> Result<Self, redbdber::api::MigrationErr> {
            Ok(previous)
        }
    }

    impl redbdber::key::VersionedKey for V1 {
        type Codec = redbdber::key::native_key::NativeKeyMarker;
        type Previous = V0;

        const NAME: &'static str = "task_id";
        const VERSION: usize = 1;

        fn migrate_from_previous(
            _previous: Self::Previous,
        ) -> Result<Self, redbdber::api::MigrationErr> {
            Ok(Self)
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
fn native_newtype_privacy_and_rename_migration_chain() {
    use native_newtype::{TaskId, TaskIdKeyV2, v0, v1};

    let v0 = v0::JobIdKeyV0::from(v0::JobId(7));

    let v1 = <v1::JobIdKeyV1 as VersionedKey>::migrate_from_previous(v0).unwrap();

    assert_eq!(*v1.as_inner().native(), 7);

    let v2 = <TaskIdKeyV2 as VersionedKey>::migrate_from_previous(v1).unwrap();

    assert_eq!(v2, TaskIdKeyV2::from(TaskId::new(7)));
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
fn native_newtype_private_inner_uses_explicit_accessors() {
    use native_newtype::v1::{JobId, JobIdKeyV1};

    let key = JobIdKeyV1::from(JobId::new(42));

    key_type_check_owned(key);

    let wrapped_key = JobIdKeyV1::from(JobId::new(42));

    let wrapped_bytes = <JobIdKeyV1 as ::redb::Value>::as_bytes(&wrapped_key);

    let native_bytes = <u32 as ::redb::Value>::as_bytes(&42_u32);

    assert_eq!(wrapped_bytes.as_ref(), native_bytes.as_ref());
}

#[test]
fn native_newtype_uses_u64_codec() {
    use native_newtype::{TaskId, TaskIdKeyV2};

    key_type_check_owned(TaskIdKeyV2::from(TaskId::new(42)));

    let key = TaskIdKeyV2::from(TaskId::new(7));
    key_type_check_borrowed(&key);

    let wrapped_key = TaskIdKeyV2::from(TaskId::new(42));

    let wrapped_bytes = <TaskIdKeyV2 as ::redb::Value>::as_bytes(&wrapped_key);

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
        <native_newtype::TaskIdKeyV2 as ::redb::Value>::type_name(),
        ::redb::TypeName::new("job_id@2"),
    );

    assert_eq!(
        <rkyv_codec::ScheduledJobKeyV2 as ::redb::Value>::type_name(),
        ::redb::TypeName::new("ScheduledJob@2"),
    );
}

#[test]
fn rust_type_rename_preserves_the_logical_key_name() {
    assert_eq!(
        <native_newtype::v1::JobIdKeyV1 as VersionedKey>::NAME,
        "job_id",
    );

    assert_eq!(
        <native_newtype::TaskIdKeyV2 as VersionedKey>::NAME,
        "job_id",
    );

    assert_eq!(
        <native_newtype::v1::JobIdKeyV1 as ::redb::Value>::type_name(),
        ::redb::TypeName::new("job_id@1"),
    );

    assert_eq!(
        <native_newtype::TaskIdKeyV2 as ::redb::Value>::type_name(),
        ::redb::TypeName::new("job_id@2"),
    );
}

#[test]
#[should_panic(expected = "key NAME must be stable across the entire version chain")]
fn changing_key_name_is_rejected_as_a_version_chain() {
    // Macro-generated aliases run this assertion in a const context, so the
    // equivalent macro definition fails to compile. Calling it directly here
    // lets this unit test verify the invariant without a compile-fail harness.
    redbdber::key::assert_version_chain::<changed_key_name::V1>();
}

#[test]
fn schema_assertions_are_available_on_key_aliases() {
    let _: () = native_generated::AccountIdKeyV2::assert_schema();
    let _: () = native_newtype::TaskIdKeyV2::assert_schema();
    let _: () = rkyv_codec::ScheduledJobKeyV2::assert_schema();
}
