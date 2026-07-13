//! RedbDber - Private table tests
//! =================================
//!
//! Pins database-backed table behavior that is not yet reachable through a public facade.

use super::*;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering as AtomicOrdering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

struct TestDatabase {
    database: Option<::redb::Database>,
    path: PathBuf,
}

impl TestDatabase {
    fn create(test_name: &str) -> Self {
        let nonce = NEXT_DATABASE.fetch_add(1, AtomicOrdering::Relaxed);
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is before the Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "redbdber-{test_name}-{}-{timestamp}-{nonce}.redb",
            std::process::id()
        ));
        let database = ::redb::Database::create(&path).expect("create test database");

        Self {
            database: Some(database),
            path,
        }
    }

    fn database(&self) -> &::redb::Database {
        self.database.as_ref().expect("test database remains open")
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        drop(self.database.take());
        if let Err(error) = std::fs::remove_file(&self.path) {
            eprintln!(
                "failed to remove test database {}: {error}",
                self.path.display()
            );
        }
    }
}

#[redbdber::key]
#[derive(Debug, PartialEq)]
struct MixedDirectionKey {
    tenant: u64,
    #[redbdber(desc)]
    time: u64,
    id: u64,
}

#[redbdber::key]
#[derive(Debug, PartialEq)]
struct DescendingOptionKey {
    #[redbdber(desc)]
    value: Option<u64>,
}

#[redbdber::key]
#[derive(Debug, PartialEq)]
enum RankedKey {
    #[redbdber(2)]
    Low,
    #[redbdber(0)]
    Critical(
        #[redbdber(1)] u64,
        #[redbdber(0, desc)] String,
        #[redbdber(payload)] f32,
    ),
    #[redbdber(1)]
    High {
        #[redbdber(1)]
        tenant: u64,
        #[redbdber(0, desc)]
        deadline: u64,
        #[redbdber(payload)]
        data: Vec<u8>,
    },
}

#[redbdber::key]
struct AttachmentKey {
    id: u64,
    #[redbdber(payload)]
    blob: Vec<u8>,
}

#[redbdber::key]
struct PayloadOnlyKey {
    #[redbdber(payload)]
    blob: Vec<u8>,
    #[redbdber(payload)]
    measurement: f32,
}

#[redbdber::key]
struct AttachmentMember {
    id: u64,
    #[redbdber(payload)]
    blob: Vec<u8>,
}

#[redbdber::key]
struct DeclarationOrderKey {
    first: u64,
    second: u64,
}

#[redbdber::key]
struct ReorderedKey {
    #[redbdber(1)]
    first: u64,
    #[redbdber(0)]
    second: u64,
}

#[redbdber::key(newtype)]
struct UserId(u64);

#[redbdber::key(newtype)]
struct RenamedUserId(u64);

#[test]
fn ordinary_table_iterates_by_mixed_field_directions() {
    const TABLE: TableDefinition<MixedDirectionKey, u64> =
        TableDefinition::new(TableIdentity::new("mixed_direction", 1));
    let test_database = TestDatabase::create("mixed-direction");
    let transaction = test_database.database().begin_write().unwrap();

    let ordered = {
        let mut table = TABLE.open(&transaction).unwrap();
        for key in [
            MixedDirectionKey {
                tenant: 1,
                time: 10,
                id: 2,
            },
            MixedDirectionKey {
                tenant: 1,
                time: 20,
                id: 3,
            },
            MixedDirectionKey {
                tenant: 0,
                time: 5,
                id: 9,
            },
            MixedDirectionKey {
                tenant: 1,
                time: 20,
                id: 1,
            },
        ] {
            assert!(table.insert(&key, &0).unwrap().is_none());
        }

        table
            .iter()
            .unwrap()
            .map(|entry| entry.unwrap().0.to_owned_or_panic())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        ordered,
        [
            MixedDirectionKey {
                tenant: 0,
                time: 5,
                id: 9,
            },
            MixedDirectionKey {
                tenant: 1,
                time: 20,
                id: 1,
            },
            MixedDirectionKey {
                tenant: 1,
                time: 20,
                id: 3,
            },
            MixedDirectionKey {
                tenant: 1,
                time: 10,
                id: 2,
            },
        ]
    );

    transaction.commit().unwrap();
}

#[test]
fn descending_option_reverses_the_complete_child_relation() {
    const TABLE: TableDefinition<DescendingOptionKey, u64> =
        TableDefinition::new(TableIdentity::new("descending_option", 1));
    let test_database = TestDatabase::create("descending-option");
    let transaction = test_database.database().begin_write().unwrap();

    let ordered = {
        let mut table = TABLE.open(&transaction).unwrap();
        for value in [None, Some(1), Some(2)] {
            assert!(
                table
                    .insert(&DescendingOptionKey { value }, &0)
                    .unwrap()
                    .is_none()
            );
        }

        table
            .iter()
            .unwrap()
            .map(|entry| entry.unwrap().0.to_owned_or_panic())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        ordered,
        [
            DescendingOptionKey { value: Some(2) },
            DescendingOptionKey { value: Some(1) },
            DescendingOptionKey { value: None },
        ]
    );

    transaction.commit().unwrap();
}

#[test]
fn ranked_enum_uses_variant_rank_and_local_payload_order() {
    const TABLE: TableDefinition<RankedKey, u64> =
        TableDefinition::new(TableIdentity::new("ranked_enum", 1));
    let test_database = TestDatabase::create("ranked-enum");
    let transaction = test_database.database().begin_write().unwrap();

    let ordered = {
        let mut table = TABLE.open(&transaction).unwrap();
        let keys = [
            RankedKey::Low,
            RankedKey::High {
                tenant: 2,
                deadline: 10,
                data: vec![1],
            },
            RankedKey::Critical(99, "a".to_owned(), 1.25),
            RankedKey::High {
                tenant: 1,
                deadline: 20,
                data: vec![2],
            },
            RankedKey::Critical(10, "z".to_owned(), 2.5),
            RankedKey::High {
                tenant: 0,
                deadline: 20,
                data: vec![3],
            },
            RankedKey::Critical(5, "z".to_owned(), 5.0),
        ];
        for key in keys {
            assert!(table.insert(&key, &0).unwrap().is_none());
        }

        table
            .iter()
            .unwrap()
            .map(|entry| entry.unwrap().0.to_owned_or_panic())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        ordered,
        [
            RankedKey::Critical(5, "z".to_owned(), 5.0),
            RankedKey::Critical(10, "z".to_owned(), 2.5),
            RankedKey::Critical(99, "a".to_owned(), 1.25),
            RankedKey::High {
                tenant: 0,
                deadline: 20,
                data: vec![3],
            },
            RankedKey::High {
                tenant: 1,
                deadline: 20,
                data: vec![2],
            },
            RankedKey::High {
                tenant: 2,
                deadline: 10,
                data: vec![1],
            },
            RankedKey::Low,
        ]
    );

    transaction.commit().unwrap();
}

#[test]
fn ordinary_payload_equality_uses_comparator_for_unequal_key_bytes() {
    const TABLE: TableDefinition<AttachmentKey, u64> =
        TableDefinition::new(TableIdentity::new("attachment_keys", 1));
    let test_database = TestDatabase::create("attachment-keys");
    let transaction = test_database.database().begin_write().unwrap();

    {
        let mut table = TABLE.open(&transaction).unwrap();
        let first = AttachmentKey {
            id: 7,
            blob: vec![1, 2],
        };
        let second = AttachmentKey {
            id: 7,
            blob: vec![8, 9],
        };
        let first_bytes = AttachmentKey::bytes(&first).unwrap();
        let second_bytes = AttachmentKey::bytes(&second).unwrap();

        assert_ne!(first_bytes.as_ref(), second_bytes.as_ref());

        assert!(table.insert(&first, &10).unwrap().is_none());
        {
            let previous = table.insert(&second, &20).unwrap().unwrap();
            assert_eq!(previous.to_owned_or_panic(), 10);
        }
        assert_eq!(table.len().unwrap(), 1);
        assert_eq!(table.get(&first).unwrap().unwrap().to_owned_or_panic(), 20);
        assert_eq!(table.get(&second).unwrap().unwrap().to_owned_or_panic(), 20);
    }

    transaction.commit().unwrap();
}

#[test]
fn payload_only_ordinary_keys_have_one_logical_identity() {
    const TABLE: TableDefinition<PayloadOnlyKey, u64> =
        TableDefinition::new(TableIdentity::new("payload_only", 1));
    let test_database = TestDatabase::create("payload-only");
    let transaction = test_database.database().begin_write().unwrap();

    {
        let mut table = TABLE.open(&transaction).unwrap();
        assert!(
            table
                .insert(
                    &PayloadOnlyKey {
                        blob: vec![1],
                        measurement: 1.0,
                    },
                    &10,
                )
                .unwrap()
                .is_none()
        );
        assert!(
            table
                .insert(
                    &PayloadOnlyKey {
                        blob: vec![2, 3],
                        measurement: 9.5,
                    },
                    &20,
                )
                .unwrap()
                .is_some()
        );
        assert_eq!(table.len().unwrap(), 1);
    }

    transaction.commit().unwrap();
}

#[test]
fn multimap_payload_equality_uses_comparator_for_unequal_member_bytes() {
    const TABLE: MultimapTableDefinition<u64, AttachmentMember> =
        MultimapTableDefinition::new(TableIdentity::new("attachment_members", 1));
    let test_database = TestDatabase::create("attachment-members");
    let transaction = test_database.database().begin_write().unwrap();

    {
        let mut table = TABLE.open(&transaction).unwrap();
        let first = AttachmentMember {
            id: 11,
            blob: vec![1, 2],
        };
        let second = AttachmentMember {
            id: 11,
            blob: vec![8, 9],
        };
        let first_bytes = AttachmentMember::bytes(&first).unwrap();
        let second_bytes = AttachmentMember::bytes(&second).unwrap();

        assert_ne!(first_bytes.as_ref(), second_bytes.as_ref());

        let first_already_existed = table.insert(&5, &first).unwrap();
        let second_already_existed = table.insert(&5, &second).unwrap();

        assert!(!first_already_existed);
        assert!(second_already_existed);
        assert_eq!(table.get(&5).unwrap().count(), 1);
    }

    transaction.commit().unwrap();
}

#[test]
fn multimap_payload_update_requires_remove_then_insert() {
    const TABLE: MultimapTableDefinition<u64, AttachmentMember> =
        MultimapTableDefinition::new(TableIdentity::new("attachment_update", 1));
    let test_database = TestDatabase::create("attachment-update");
    let transaction = test_database.database().begin_write().unwrap();

    {
        let mut table = TABLE.open(&transaction).unwrap();
        let old = AttachmentMember {
            id: 11,
            blob: vec![1, 2],
        };
        let replacement = AttachmentMember {
            id: 11,
            blob: vec![8, 9],
        };

        assert!(!table.insert(&5, &old).unwrap());
        assert!(table.insert(&5, &replacement).unwrap());
        assert!(table.remove(&5, &replacement).unwrap());
        assert!(!table.insert(&5, &replacement).unwrap());

        let mut values = table.get(&5).unwrap();
        let stored = values
            .next()
            .expect("replacement member is present")
            .unwrap()
            .to_owned_or_panic();
        assert_eq!(stored.id, 11);
        assert_eq!(stored.blob, [8, 9]);
        assert!(values.next().is_none());
    }

    transaction.commit().unwrap();
}

#[test]
fn typed_open_rejects_an_ordering_identity_change() {
    const ORIGINAL: TableDefinition<DeclarationOrderKey, u64> =
        TableDefinition::new(TableIdentity::new("ordering_mismatch", 1));
    const REORDERED: TableDefinition<ReorderedKey, u64> =
        TableDefinition::new(TableIdentity::new("ordering_mismatch", 1));
    let test_database = TestDatabase::create("ordering-mismatch");

    {
        let transaction = test_database.database().begin_write().unwrap();
        {
            let _table = ORIGINAL.open(&transaction).unwrap();
        }
        transaction.commit().unwrap();
    }

    let transaction = test_database.database().begin_write().unwrap();
    let error = match REORDERED.open(&transaction) {
        Ok(_) => panic!("ordering identity change unexpectedly opened"),
        Err(error) => error,
    };
    let TableErr::SchemaMismatch {
        expected_key,
        actual_key,
        expected_value,
        actual_value,
        ..
    } = error
    else {
        panic!("expected schema mismatch, got {error:?}");
    };

    let expected_storage =
        StorageId::try_from_encoded(&expected_key).expect("expected key has storage identity");
    let actual_storage =
        StorageId::try_from_encoded(&actual_key).expect("actual key has storage identity");
    let expected_order =
        OrderId::try_from_encoded(&expected_key).expect("expected key has ordering identity");
    let actual_order =
        OrderId::try_from_encoded(&actual_key).expect("actual key has ordering identity");

    assert_eq!(expected_storage, actual_storage);
    assert_ne!(expected_order, actual_order);
    assert_eq!(expected_value, actual_value);
}

#[test]
fn typed_open_rejects_a_nominal_key_newtype_rename() {
    const ORIGINAL: TableDefinition<UserId, u64> =
        TableDefinition::new(TableIdentity::new("newtype_rename", 1));
    const RENAMED: TableDefinition<RenamedUserId, u64> =
        TableDefinition::new(TableIdentity::new("newtype_rename", 1));
    let test_database = TestDatabase::create("newtype-rename");

    assert_eq!(
        UserId::bytes(&UserId(7)).unwrap().as_ref(),
        RenamedUserId::bytes(&RenamedUserId(7)).unwrap().as_ref()
    );

    {
        let transaction = test_database.database().begin_write().unwrap();
        {
            let _table = ORIGINAL.open(&transaction).unwrap();
        }
        transaction.commit().unwrap();
    }

    let transaction = test_database.database().begin_write().unwrap();
    let error = match RENAMED.open(&transaction) {
        Ok(_) => panic!("renamed nominal key unexpectedly opened"),
        Err(error) => error,
    };
    let TableErr::SchemaMismatch {
        expected_key,
        actual_key,
        expected_value,
        actual_value,
        ..
    } = error
    else {
        panic!("expected schema mismatch, got {error:?}");
    };

    assert_ne!(
        StorageId::try_from_encoded(&expected_key),
        StorageId::try_from_encoded(&actual_key)
    );
    assert_eq!(
        OrderId::try_from_encoded(&expected_key),
        OrderId::try_from_encoded(&actual_key)
    );
    assert_eq!(expected_value, actual_value);
}
