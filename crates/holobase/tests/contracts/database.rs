//! Holobase Contracts - Database files
//! =====================================
//!
//! Opens files that are new, foreign, changed or damaged.

#![allow(dead_code)]

use super::new_path;
use core::num::NonZeroU64;
#[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
use holobase::logical::SharedOpenErr;
use holobase::{
    holobase,
    logical::{DatabaseErr, TableErr},
};
use redb::{MultimapTableHandle, ReadableDatabase, TableDefinition, TableHandle};
use std::{
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

#[holobase]
#[derive(Debug, PartialEq)]
pub struct Human {
    created: u64,
    email: String,
}

impl Human {
    fn new(created: u64, email: &str) -> Self {
        Self {
            created,
            email: email.to_owned(),
        }
    }
}

#[holobase]
pub struct HumanWithName {
    created: u64,
    email: String,
    name: String,
}

/// The same table, as the code declares it at different times.
macro_rules! declare {
    ($name:ident, $($table:tt)*) => {
        mod $name {
            use super::*;
            use holobase::{database, record_table};

            record_table!($($table)*);

            database! {
                pub AppDatabase<1> {
                    humans: Humans<1>,
                }
            }
        }
    };
}

declare!(plain, u64, Human, pub Humans, 1);
declare!(indexed, u64, Human, pub Humans, 1, indexes(unique email, many created));
declare!(unique_created, u64, Human, pub Humans, 1, indexes(unique created));
declare!(created_first, u64, Human, pub Humans, 1, indexes(many created, unique email));
declare!(nonzero_key, NonZeroU64, Human, pub Humans, 1);
declare!(with_name, u64, HumanWithName, pub Humans, 1);

/// Changes a file without holobase.
fn change(path: &Path, change: impl FnOnce(&redb::WriteTransaction)) {
    let database = redb::Database::create(path).unwrap();
    let write = database.begin_write().unwrap();
    change(&write);
    write.commit().unwrap();
}

/// Replaces bytes wherever they are in a file.
fn damage(path: &Path, stored: &[u8], damaged: u8) {
    let mut file = fs::read(path).unwrap();
    while let Some(at) = file.windows(stored.len()).position(|bytes| bytes == stored) {
        file[at..at + stored.len()].fill(damaged);
    }
    fs::write(path, file).unwrap();
}

fn panics<R>(call: impl FnOnce() -> R) -> bool {
    catch_unwind(AssertUnwindSafe(call)).is_err()
}

/// Sets redb's flag for a file that a crash left open.
fn crash(path: &Path) {
    let mut file = fs::read(path).unwrap();
    file[9] |= 2;
    fs::write(path, file).unwrap();
}

#[test]
fn a_new_file_has_every_table_and_opens_again() {
    let path = new_path("new.redb");
    let missing = indexed::AppDatabase::open_existing(&path);
    assert!(matches!(missing, Err(DatabaseErr::FileMissing)));
    let missing_parent = indexed::AppDatabase::create_new(path.join("child.redb"));
    assert!(matches!(missing_parent, Err(DatabaseErr::FileMissing)));

    let builder = indexed::AppDatabase::builder().cache_size(4096);
    let database = builder.create_new(&path).unwrap();
    let second = builder.create_new(&path);
    assert!(matches!(second, Err(DatabaseErr::FileExists)));
    // A read keeps the file open.
    let read = database.read().unwrap();
    drop(database);
    let second = builder.open_or_create(&path);
    assert!(matches!(second, Err(DatabaseErr::AlreadyOpen)));
    assert_eq!(read.humans.len().unwrap(), 0);
    drop(read);

    let database = redb::Database::open(&path).unwrap();
    let read = database.begin_read().unwrap();
    let tables = read.list_tables().unwrap();
    let multimap_tables = read.list_multimap_tables().unwrap();
    let mut names = Vec::from_iter(tables.map(|table| table.name().to_owned()));
    names.extend(multimap_tables.map(|table| table.name().to_owned()));
    names.sort();
    assert_eq!(
        names,
        [
            "<Humans:1>index:created:map",
            "<Humans:1>index:email:set",
            "<Humans:1>record:indexed_set:[created:map,email:set]",
            "holobase",
        ]
    );
    drop((read, database));

    // A new version of a table can coexist with the old one in the same database.
    use holobase::{database, record_table};

    record_table!(u64, HumanWithName, Humans, 2);
    database! {
        AppDatabase<1> {
            humans: indexed::Humans<1>,
            with_names: Humans<2>,
        }
    }
    #[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
    {
        let before = fs::read(&path).unwrap();
        for result in [
            AppDatabase::read_existing(&path).map(drop),
            AppDatabase::builder().open_shared_existing(&path).map(drop),
        ] {
            assert!(matches!(
                result,
                Err(SharedOpenErr::TableMissing { table: "Humans:2" })
            ));
        }
        assert!(fs::read(&path).unwrap() == before);
    }
    let extended = AppDatabase::open_existing(&path).unwrap();
    assert_eq!(extended.read().unwrap().with_names.len().unwrap(), 0);
    drop(extended);
    assert!(indexed::AppDatabase::open_or_create(&path).is_ok());
}

#[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
#[test]
fn read_existing_needs_only_read_permission() {
    use indexed::AppDatabase;

    let path = new_path("readonly.redb");
    let directory = path.parent().unwrap();
    assert!(AppDatabase::read_existing(directory).is_err());
    assert!(
        AppDatabase::builder()
            .open_shared_existing(directory)
            .is_err()
    );
    assert!(matches!(
        AppDatabase::read_existing(&path),
        Err(SharedOpenErr::Database(DatabaseErr::FileMissing))
    ));
    fs::File::create_new(&path).unwrap();
    assert!(AppDatabase::read_existing(&path).is_err());
    assert_eq!(fs::metadata(&path).unwrap().len(), 0);

    let db = AppDatabase::open_or_create(&path).unwrap();
    db.write(|tx| tx.humans.insert(&1, &Human::new(7, "a@x")))
        .unwrap();
    drop(db);

    let before = fs::read(&path).unwrap();
    let original = fs::metadata(&path).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly).unwrap();
    #[cfg(windows)]
    let write = fs::OpenOptions::new().write(true).open(&path);
    let first = AppDatabase::read_existing(&path);
    let second = AppDatabase::read_existing(&path);
    fs::set_permissions(&path, original).unwrap();

    #[cfg(windows)]
    assert_eq!(
        write.unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let first: indexed::AppDatabaseRead = first.unwrap();
    let second = second.unwrap();
    assert_eq!(
        first.humans.get(&1).unwrap().unwrap().to_owned(),
        Human::new(7, "a@x")
    );
    drop(first);
    assert!(matches!(
        AppDatabase::open_existing(&path),
        Err(DatabaseErr::AlreadyOpen)
    ));
    assert_eq!(
        second.humans.email().get_owned("a@x").unwrap(),
        Some((1, Human::new(7, "a@x")))
    );
    drop(second);
    assert!(fs::read(&path).unwrap() == before);
    drop(AppDatabase::open_existing(&path).unwrap());
}

#[test]
fn try_write_commits_conditional_changes_and_preserves_application_errors() {
    #[derive(Debug, thiserror::Error)]
    enum ChangeErr {
        #[error(transparent)]
        Table(#[from] TableErr),
        #[error("application would block")]
        WouldBlock,
    }

    let path = new_path("try-write.redb");
    let database = indexed::AppDatabase::create_new(&path).unwrap();
    let mut calls = 0;
    let count = database.try_write(|tx| {
        calls += 1;
        tx.humans.insert(&1, &Human::new(7, "a@x"))?;
        tx.humans.len()
    });
    assert_eq!(count.unwrap(), Some(1));
    assert_eq!(calls, 1);

    let aborted = database.try_write(|tx| {
        assert!(tx.humans.remove(&1)?);
        tx.humans.insert(&2, &Human::new(8, "a@x"))?;
        Err::<(), _>(ChangeErr::WouldBlock)
    });
    assert!(matches!(aborted, Err(ChangeErr::WouldBlock)));
    let read = database.read().unwrap();
    assert_eq!(read.humans.len().unwrap(), 1);
    assert_eq!(
        read.humans.email().get_owned("a@x").unwrap(),
        Some((1, Human::new(7, "a@x")))
    );

    let remove_if_created = |expected| {
        database.try_write(|tx| {
            if tx
                .humans
                .get(&1)?
                .is_some_and(|row| row.view().created() == expected)
            {
                tx.humans.remove(&1)
            } else {
                Ok(false)
            }
        })
    };
    assert_eq!(remove_if_created(8).unwrap(), Some(false));
    assert_eq!(remove_if_created(7).unwrap(), Some(true));
    assert_eq!(database.read().unwrap().humans.len().unwrap(), 0);
    drop((read, database));
    indexed::AppDatabase::check_integrity(&path).unwrap();
}

#[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
#[test]
fn shared_handles_see_commits_and_keep_the_catalog_fixed() {
    let path = new_path("shared.redb");
    let builder = indexed::AppDatabase::builder().cache_size(0);
    let exclusive = builder.create_new(&path).unwrap();
    assert!(matches!(
        builder.open_shared_existing(&path),
        Err(SharedOpenErr::Database(DatabaseErr::AlreadyOpen))
    ));
    drop(exclusive);

    let first = builder.open_shared_existing(&path).unwrap();
    for result in [
        plain::AppDatabase::read_existing(&path).map(drop),
        plain::AppDatabase::builder()
            .open_shared_existing(&path)
            .map(drop),
    ] {
        assert!(matches!(
            result,
            Err(SharedOpenErr::Database(DatabaseErr::IndexesChanged { .. }))
        ));
    }
    let second = builder.open_shared_existing(&path).unwrap();
    let old = first.read().unwrap();
    second
        .write(|tx| tx.humans.insert(&1, &Human::new(7, "a@x")))
        .unwrap();
    assert_eq!(old.humans.len().unwrap(), 0);
    let current = first.read().unwrap();
    assert_eq!(
        current.humans.email().get_owned("a@x").unwrap(),
        Some((1, Human::new(7, "a@x")))
    );
    assert_eq!(current.humans.created().get_owned(&7).unwrap().len(), 1);
    assert!(matches!(
        first.write(|tx| tx.humans.insert(&2, &Human::new(8, "a@x"))),
        Err(TableErr::ValueExists { .. })
    ));
    drop((first, second, current));
    assert!(matches!(
        plain::AppDatabase::reconcile(&path),
        Err(DatabaseErr::AlreadyOpen)
    ));
    drop(old);
    builder.check_integrity(&path).unwrap();

    crash(&path);
    let before = fs::read(&path).unwrap();
    assert!(matches!(
        builder.open_shared_existing(&path),
        Err(SharedOpenErr::RecoveryRequired)
    ));
    assert!(fs::read(&path).unwrap() == before);
    drop(builder.open_existing(&path).unwrap());
    assert!(builder.open_shared_existing(&path).is_ok());
}

#[test]
fn other_files_are_refused_and_stay_as_they_are() {
    use holobase::{database, record_table};

    record_table!(u64, Human, Visitors, 1);
    database! { OtherDatabase<1> { visitors: Visitors<1> } }
    database! { AppDatabase<2> { humans: plain::Humans<1> } }

    let builder = plain::AppDatabase::builder().cache_size(4096);
    let refused = |path: &Path| {
        let before = fs::read(path).unwrap();
        assert!(plain::AppDatabase::read_existing(path).is_err());
        assert!(builder.open_shared_existing(path).is_err());
        let errors = [
            plain::AppDatabase::open_existing(path).map(drop),
            plain::AppDatabase::open_or_create(path).map(drop),
            plain::AppDatabase::reconcile(path).map(drop),
            plain::AppDatabase::check_integrity(path),
            builder.open_existing(path).map(drop),
            builder.check_integrity(path),
        ]
        .map(Result::unwrap_err);
        assert!(fs::read(path).unwrap() == before);

        errors
    };

    let text = new_path("text.redb");
    fs::write(&text, "not a database").unwrap();
    assert!(matches!(refused(&text)[0], DatabaseErr::Backend { .. }));

    let unidentified = new_path("unidentified.redb");
    change(&unidentified, |write| {
        let marker = TableDefinition::<(), u64>::new("holobase");
        write.open_table(marker).unwrap().insert((), 1).unwrap();
    });
    for error in refused(&unidentified) {
        assert!(matches!(error, DatabaseErr::FileForeign));
    }

    let path = new_path("foreign.redb");
    change(&path, |write| {
        let numbers = TableDefinition::<u64, u64>::new("numbers");
        write.open_table(numbers).unwrap();
    });

    // What an interrupted creation leaves. Only an open that can create finishes it.
    let unfinished = new_path("unfinished.redb");
    drop(redb::Database::create(&unfinished).unwrap());
    // redb writes the file length, then the header, and its magic number last.
    let mut stages = vec![fs::read(&unfinished).unwrap()];
    let (header, rest) = stages[0].split_at(320);
    let without_magic = [&[0; 9], &header[9..], &vec![0; rest.len()]].concat();
    stages.push(vec![0; without_magic.len()]);
    stages.push(without_magic);
    stages.push(Vec::new());
    for stage in stages {
        let path = new_path("stage.redb");
        fs::write(&path, &stage).unwrap();
        assert!(plain::AppDatabase::open_existing(&path).is_err());
        assert!(plain::AppDatabase::read_existing(&path).is_err());
        assert!(builder.open_shared_existing(&path).is_err());
        assert!(fs::read(&path).unwrap() == stage);
        drop(plain::AppDatabase::open_or_create(&path).unwrap());
        plain::AppDatabase::check_integrity(&path).unwrap();

        #[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
        {
            fs::write(&path, &stage).unwrap();
            drop(builder.open_shared_or_create(&path).unwrap());
            plain::AppDatabase::check_integrity(&path).unwrap();
        }
    }
    let mut data_after_zeros = vec![0; 100_000];
    *data_after_zeros.last_mut().unwrap() = 1;
    let zeros = new_path("zeros.bin");
    fs::write(&zeros, data_after_zeros).unwrap();
    assert!(matches!(refused(&zeros)[0], DatabaseErr::Backend { .. }));
    #[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
    assert!(matches!(
        plain::AppDatabase::read_existing(&unfinished),
        Err(SharedOpenErr::Database(DatabaseErr::FileForeign))
    ));
    for error in [
        plain::AppDatabase::open_existing(&unfinished).err(),
        plain::AppDatabase::reconcile(&unfinished).err(),
        plain::AppDatabase::check_integrity(&unfinished).err(),
    ] {
        assert!(matches!(error, Some(DatabaseErr::FileForeign)));
    }
    drop(plain::AppDatabase::open_or_create(&unfinished).unwrap());
    plain::AppDatabase::check_integrity(&unfinished).unwrap();

    let format = new_path("format.redb");
    let marker = TableDefinition::<(), (u64, u64, &[u8])>::new("holobase");
    change(&format, |write| {
        let mut table = write.open_table(marker).unwrap();
        table.insert((), (2, 1, b"AppDatabase".as_slice())).unwrap();
    });
    let other = new_path("other.redb");
    drop(OtherDatabase::create_new(&other).unwrap());
    let newer = new_path("newer.redb");
    drop(AppDatabase::open_or_create(&newer).unwrap());
    #[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
    for file in [&text, &unidentified, &zeros, &path, &format, &other, &newer] {
        let before = fs::read(file).unwrap();
        assert!(builder.open_shared_or_create(file).is_err());
        assert!(fs::read(file).unwrap() == before);
    }
    for crashed in [false, true] {
        if crashed {
            for file in [&path, &format, &other, &newer] {
                crash(file);
            }
        }
        for error in refused(&path) {
            assert!(matches!(error, DatabaseErr::FileForeign));
        }
        for error in refused(&format) {
            assert!(matches!(error, DatabaseErr::FileFormat { found: 2 }));
        }
        for error in refused(&other) {
            assert!(
                matches!(error, DatabaseErr::FileIdentity { expected: "AppDatabase", found }
                if found == "OtherDatabase")
            );
        }
        for error in refused(&newer) {
            assert!(
                matches!(error, DatabaseErr::DatabaseVersion { stored, declared }
                if stored.get() == 2 && declared.get() == 1)
            );
        }
    }
    AppDatabase::check_integrity(&newer).unwrap();
    OtherDatabase::open_existing(&other).unwrap();

    let older = new_path("older.redb");
    drop(plain::AppDatabase::create_new(&older).unwrap());
    let before = fs::read(&older).unwrap();
    assert!(matches!(AppDatabase::open_or_create(&older),
        Err(DatabaseErr::DatabaseVersion { stored, declared })
        if stored.get() == 1 && declared.get() == 2));
    assert!(fs::read(&older).unwrap() == before);

    for (version, name) in [(0, b"AppDatabase".as_slice()), (1, b""), (1, b"\xff")] {
        change(&format, |write| {
            write
                .open_table(marker)
                .unwrap()
                .insert((), (1, version, name))
                .unwrap();
        });
        for error in refused(&format) {
            assert!(matches!(error, DatabaseErr::FileDamaged { .. }));
        }
    }
}

#[test]
fn a_table_with_other_types_is_refused() {
    let path = new_path("types.redb");
    drop(plain::AppDatabase::open_or_create(&path).unwrap());

    #[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
    {
        let before = fs::read(&path).unwrap();
        for result in [
            nonzero_key::AppDatabase::read_existing(&path).map(drop),
            with_name::AppDatabase::read_existing(&path).map(drop),
            nonzero_key::AppDatabase::builder()
                .open_shared_existing(&path)
                .map(drop),
            with_name::AppDatabase::builder()
                .open_shared_existing(&path)
                .map(drop),
        ] {
            assert!(matches!(
                result,
                Err(SharedOpenErr::Database(DatabaseErr::TableChanged { .. }))
            ));
        }
        assert!(fs::read(&path).unwrap() == before);
    }

    for refused in [
        nonzero_key::AppDatabase::check_integrity(&path).err(),
        nonzero_key::AppDatabase::open_existing(&path).err(),
        nonzero_key::AppDatabase::reconcile(&path).err(),
        with_name::AppDatabase::open_existing(&path).err(),
        with_name::AppDatabase::reconcile(&path).err(),
    ] {
        assert!(matches!(refused, Some(DatabaseErr::TableChanged { .. })));
    }
}

#[test]
fn reconcile_gives_a_file_the_declared_indexes() {
    let path = new_path("indexes.redb");
    let database = plain::AppDatabase::open_or_create(&path).unwrap();
    database
        .write(|tx| {
            tx.humans.insert(&1, &Human::new(7, "a@x"))?;
            tx.humans.insert(&2, &Human::new(7, "b@x"))
        })
        .unwrap();
    drop(database);

    // Both have the same value, so nothing changes.
    let shared = unique_created::AppDatabase::reconcile(&path).err().unwrap();
    let DatabaseErr::ValueShared { field, keys, .. } = shared else {
        panic!("{shared}");
    };
    assert_eq!(field.encode(), "created");
    assert_eq!(*keys, [1_u64, 2].map(|key| key.to_le_bytes().to_vec()));
    assert!(plain::AppDatabase::open_existing(&path).is_ok());

    let builder = indexed::AppDatabase::builder().cache_size(0);
    let reconcile = |email: &str| {
        let database = builder.reconcile(&path).unwrap();
        let humans = &database.read().unwrap().humans;
        let second = humans.email().get_owned(email).unwrap();
        assert_eq!(second, Some((2, Human::new(7, email))));
        assert_eq!(humans.email().range(..).unwrap().count(), 2);
        assert_eq!(humans.created().get_owned(&7).unwrap().len(), 2);
    };
    let check = || builder.check_integrity(&path);
    assert!(matches!(check(), Err(DatabaseErr::IndexesChanged { .. })));
    let refused = indexed::AppDatabase::open_existing(&path);
    assert!(matches!(refused, Err(DatabaseErr::IndexesChanged { .. })));
    reconcile("b@x");

    // An index that is not declared for a while does not come back outdated.
    let database = plain::AppDatabase::reconcile(&path).unwrap();
    database
        .write(|tx| tx.humans.replace(&2, &Human::new(7, "c@x")))
        .unwrap();
    drop(database);
    reconcile("c@x");

    check().unwrap();
    let email = TableDefinition::<(), ()>::new("<Humans:1>index:email:set");
    let backup = TableDefinition::<(), ()>::new("backup");
    change(&path, |write| write.rename_table(email, backup).unwrap());
    #[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
    {
        let before = fs::read(&path).unwrap();
        for result in [
            indexed::AppDatabase::read_existing(&path).map(drop),
            builder.open_shared_existing(&path).map(drop),
        ] {
            assert!(matches!(
                result,
                Err(SharedOpenErr::Database(DatabaseErr::IndexMissing { .. }))
            ));
        }
        assert!(fs::read(&path).unwrap() == before);
    }
    let refused = indexed::AppDatabase::open_existing(&path);
    assert!(matches!(refused, Err(DatabaseErr::IndexMissing { .. })));
    assert!(matches!(check(), Err(DatabaseErr::IndexMissing { .. })));
    reconcile("c@x");

    // Restoring only the old index keeps its count but changes a mapping.
    let database = indexed::AppDatabase::open_existing(&path).unwrap();
    database
        .write(|tx| tx.humans.replace(&2, &Human::new(7, "d@x")))
        .unwrap();
    drop(database);
    change(&path, |write| {
        write.delete_table(email).unwrap();
        write.rename_table(backup, email).unwrap();
    });
    let before = fs::read(&path).unwrap();
    assert!(
        matches!(check(), Err(DatabaseErr::FileDamaged { message }) if message.contains("email"))
    );
    assert!(fs::read(&path).unwrap() == before);
    crash(&path);
    assert!(matches!(check(), Err(DatabaseErr::FileDamaged { .. })));
    change(&path, |write| {
        write.delete_table(email).unwrap();
    });
    reconcile("d@x");
    check().unwrap();

    // A primary that stopped maintaining the indexes can leave them stale.
    let plain = TableDefinition::<(), ()>::new("<Humans:1>record:unindexed_set");
    change(&path, |write| {
        let mut tables = write.list_tables().unwrap();
        let records = tables.find(|table| table.name().contains(">record:"));
        write.rename_table(records.unwrap(), plain).unwrap();
    });
    let before = fs::read(&path).unwrap();
    assert!(matches!(
        indexed::AppDatabase::reconcile(&path),
        Err(DatabaseErr::FileDamaged { .. })
    ));
    assert!(fs::read(&path).unwrap() == before);

    // A missing primary cannot be rebuilt from the surviving indexes.
    change(&path, |write| {
        write.delete_table(plain).unwrap();
    });
    let before = fs::read(&path).unwrap();
    for result in [
        indexed::AppDatabase::check_integrity(&path),
        indexed::AppDatabase::open_existing(&path).map(drop),
        indexed::AppDatabase::open_or_create(&path).map(drop),
        indexed::AppDatabase::reconcile(&path).map(drop),
        plain::AppDatabase::reconcile(&path).map(drop),
    ] {
        assert!(matches!(result, Err(DatabaseErr::FileDamaged { .. })));
    }
    assert!(fs::read(&path).unwrap() == before);
}

#[test]
fn the_check_finds_damage_that_opening_does_not() {
    let path = new_path("checked.redb");
    let check = || plain::AppDatabase::check_integrity(&path);
    assert!(matches!(check(), Err(DatabaseErr::FileMissing)));
    let database = plain::AppDatabase::create_new(&path).unwrap();
    database
        .write(|tx| tx.humans.insert(&1, &Human::new(1, "damaged@x")))
        .unwrap();
    assert!(matches!(check(), Err(DatabaseErr::AlreadyOpen)));
    drop(database);

    let file = fs::read(&path).unwrap();
    check().unwrap();
    assert!(fs::read(&path).unwrap() == file);
    crash(&path);
    check().unwrap();

    damage(&path, b"damaged@x", b'x');
    assert!(plain::AppDatabase::open_existing(&path).is_ok());
    assert!(matches!(check(), Err(DatabaseErr::FileDamaged { .. })));
    crash(&path);
    assert!(matches!(check(), Err(DatabaseErr::FileDamaged { .. })));
}

#[test]
fn damage_panics_and_never_stores_half_a_write() {
    let path = new_path("damaged.redb");
    let [first, second] = [1, 0x1122_3344_5566_7788].map(|key| NonZeroU64::new(key).unwrap());
    let database = nonzero_key::AppDatabase::create_new(&path).unwrap();
    database
        .write(|tx| tx.humans.insert(&first, &Human::new(1, "damaged@x")))
        .unwrap();
    drop(database);

    damage(&path, b"damaged@x", 0xFF);
    let database = nonzero_key::AppDatabase::open_existing(&path).unwrap();
    let read = database.read().unwrap();
    let humans = &read.humans;
    assert!(panics(|| humans.get(&first).unwrap().unwrap().to_owned()));
    database
        .write(|tx| tx.humans.insert(&second, &Human::new(2, "b@x")))
        .unwrap();
    drop((read, database));

    // A key that is zero cannot be compared.
    damage(&path, &second.get().to_le_bytes(), 0);
    let database = nonzero_key::AppDatabase::open_existing(&path).unwrap();
    assert!(panics(|| database.write(|tx| tx.humans.remove(&first))));
    let change = |tx: &mut nonzero_key::AppDatabaseWrite<'_>| {
        assert!(panics(|| tx.humans.remove(&first)));

        Ok::<_, TableErr>(())
    };
    for written in [database.write(change).map(Some), database.try_write(change)] {
        assert!(matches!(
            written,
            Err(TableErr::Database(DatabaseErr::WriteFailed))
        ));
    }
    assert_eq!(database.read().unwrap().humans.len().unwrap(), 2);
}

#[test]
fn only_the_field_that_is_read_is_checked() {
    let path = new_path("damaged-field.redb");
    let database = created_first::AppDatabase::create_new(&path).unwrap();
    database
        .write(|tx| tx.humans.insert(&1, &Human::new(1, "damaged@x")))
        .unwrap();
    drop(database);

    damage(&path, b"damaged@x", 0xFF);
    let database = created_first::AppDatabase::open_existing(&path).unwrap();
    let read = database.read().unwrap();
    let human = read.humans.get(&1).unwrap().unwrap();
    assert_eq!(human.view().created(), 1);
    assert!(panics(|| human.view().email()));
    assert!(panics(|| human.to_owned()));

    let written = database.write(|tx| {
        assert!(panics(|| tx.humans.replace(&1, &Human::new(2, "b@x"))));
        // The first index had changed when the second one read the damage.
        assert_eq!(tx.humans.created().get_keys(&1).unwrap().count(), 0);

        Ok::<_, TableErr>(())
    });
    assert!(written.is_err());
}

#[cfg(any(windows, target_os = "linux", target_vendor = "apple"))]
#[test]
fn close_waits_for_no_snapshot_and_leaves_a_clean_file() {
    use holobase::logical::CloseErr;
    use indexed::AppDatabase;

    let path = new_path("close.redb");
    let human = || Human::new(7, "a@x");
    let database = AppDatabase::create_new(&path).unwrap();
    database.write(|tx| tx.humans.insert(&1, &human())).unwrap();

    // A snapshot keeps the database, which comes back still open.
    let read = database.read().unwrap();
    let Err(CloseErr::SnapshotsOpen(database)) = database.close() else {
        panic!("closed under a snapshot")
    };
    assert_eq!(read.humans.get(&1).unwrap().unwrap().to_owned(), human());
    assert!(matches!(
        AppDatabase::open_existing(&path),
        Err(DatabaseErr::AlreadyOpen)
    ));
    database
        .write(|tx| tx.humans.insert(&2, &Human::new(8, "b@x")))
        .unwrap();
    drop(read);
    database.close().unwrap();

    // `read_existing` never repairs, so the file was left clean and unlocked.
    let read = AppDatabase::read_existing(&path).unwrap();
    assert_eq!(read.humans.len().unwrap(), 2);
    drop(read);
    AppDatabase::open_existing(&path).unwrap().close().unwrap();

    // One shared handle closes without the other.
    let builder = AppDatabase::builder();
    let first = builder.open_shared_existing(&path).unwrap();
    let second = builder.open_shared_existing(&path).unwrap();
    first.close().unwrap();
    assert!(second.write(|tx| tx.humans.remove(&2)).unwrap());
    assert_eq!(second.read().unwrap().humans.len().unwrap(), 1);
    second.close().unwrap();
    assert_eq!(
        AppDatabase::read_existing(&path)
            .unwrap()
            .humans
            .len()
            .unwrap(),
        1
    );
    AppDatabase::open_existing(&path).unwrap().close().unwrap();
    AppDatabase::check_integrity(&path).unwrap();
}
