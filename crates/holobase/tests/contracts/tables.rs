//! Holobase Contracts - Tables and indexes
//! =========================================
//!
//! Compares random writes and every kind of lookup with a plain map.

#![allow(dead_code)]

use super::new_path;
use core::{
    fmt::Debug,
    ops::{Bound, RangeBounds},
};
use holobase::{
    database, holobase,
    logical::{RecordRow, TableErr, Transaction},
    record_table,
};
use std::collections::BTreeMap;

/// The same numbers in every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;

        self.0 % limit
    }
}

#[holobase]
#[derive(Clone, PartialEq)]
pub struct Human {
    created: u64,
    email: String,
    badge: u64,
    #[holobase(payload)]
    photo: Vec<u8>,
}

impl Human {
    /// The values repeat, so unique ones are often taken. Some records are larger
    /// than a page.
    fn random(rng: &mut Rng) -> Self {
        Self {
            created: rng.below(10),
            email: format!("{}@x", rng.below(60)),
            badge: rng.below(60),
            photo: vec![rng.below(256) as u8; [0, 100, 5_000][rng.below(3) as usize]],
        }
    }
}

record_table!(String, Human, pub Humans, 1, indexes(unique email, many created, unique badge));

database! {
    pub AppDatabase {
        humans: Humans<1>,
        places: Places<1>,
    }
}

type Model = BTreeMap<String, Human>;
type Row<'t> = RecordRow<'t, Humans<1>>;

/// Makes one write and compares its answer with the model.
fn write(tx: &mut AppDatabaseWrite<'_>, model: &mut Model, rng: &mut Rng) -> Result<(), TableErr> {
    let key = rng.below(60).to_string();
    let human = Human::random(rng);
    let others = || model.iter().filter(|(other, _)| **other != key);
    let taken = if others().any(|(_, other)| other.email == human.email) {
        Some("email")
    } else if others().any(|(_, other)| other.badge == human.badge) {
        Some("badge")
    } else {
        None
    };

    let written = match rng.below(3) {
        0 => tx.humans.insert(&key, &human).map(|()| true),
        1 => tx.humans.replace(&key, &human),
        _ => {
            assert_eq!(tx.humans.remove(&key)?, model.remove(&key).is_some());
            return Ok(());
        }
    };
    match written {
        Ok(true) => {
            assert_eq!(taken, None);
            model.insert(key, human);
        }
        Ok(false) => assert!(!model.contains_key(&key)),
        Err(TableErr::KeyExists) => assert!(model.contains_key(&key)),
        Err(TableErr::ValueExists { field }) => assert_eq!(Some(field.encode()), taken),
        Err(error) => return Err(error),
    }

    Ok(())
}

/// Reads the table in every way and compares the rows with the model.
fn check<Tx: Transaction>(humans: &HumansReader<1, Tx>, model: &Model) {
    assert_eq!(humans.len().unwrap(), model.len() as u64);
    for number in 0..60 {
        let key = number.to_string();
        let human = humans.get(&key).unwrap();
        assert!(human.map(|human| human.to_owned().unwrap()) == model.get(&key).cloned());

        let email = format!("{number}@x");
        let found = humans.email().get_owned(&email).unwrap();
        let expected = model.iter().find(|(_, human)| human.email == email);
        assert!(found == expected.map(|(key, human)| (key.clone(), human.clone())));
    }

    for keys in ranges("2", "5") {
        let expected = model.range::<str, _>(keys).map(|(key, _)| key.clone());
        check_rows(|| humans.range(keys).unwrap(), expected.collect(), model);
    }
    for emails in ranges("2@x", "5@x") {
        let expected = ordered_by(model, |human| human.email.as_str(), emails);
        check_rows(|| humans.email().range(emails).unwrap(), expected, model);
    }
    for created in ranges(&2, &5) {
        let expected = ordered_by(model, |human| &human.created, created);
        check_rows(|| humans.created().range(created).unwrap(), expected, model);
    }
    for created in 0..10 {
        let expected = ordered_by(model, |human| &human.created, created..=created);
        check_rows(|| humans.created().get(&created).unwrap(), expected, model);
    }
}

/// Everything, and what is between two values with either of them left out.
fn ranges<'v, V: ?Sized>(low: &'v V, high: &'v V) -> [(Bound<&'v V>, Bound<&'v V>); 3] {
    [
        (Bound::Unbounded, Bound::Unbounded),
        (Bound::Included(low), Bound::Excluded(high)),
        (Bound::Excluded(low), Bound::Included(high)),
    ]
}

/// The keys of the records with a value in the range, in the order of an index.
fn ordered_by<V: Ord + ?Sized>(
    model: &Model,
    value: impl Fn(&Human) -> &V,
    range: impl RangeBounds<V>,
) -> Vec<String> {
    let mut rows = Vec::from_iter(
        model
            .iter()
            .filter(|(_, human)| range.contains(value(human))),
    );
    rows.sort_by_key(|row| value(row.1));

    rows.into_iter().map(|(key, _)| key.clone()).collect()
}

/// Reads the same rows forward and backward.
fn check_rows<'t, E: Debug, Rows: DoubleEndedIterator<Item = Result<Row<'t>, E>>>(
    read: impl Fn() -> Rows,
    mut expected: Vec<String>,
    model: &Model,
) {
    let key = |row: Result<Row<'t>, E>| {
        let (key, human) = row.unwrap();
        let key = key.to_owned().unwrap();
        assert!(human.to_owned().unwrap() == model[&key]);

        key
    };
    assert_eq!(Vec::from_iter(read().map(key)), expected);
    expected.reverse();
    assert_eq!(Vec::from_iter(read().rev().map(key)), expected);
}

#[test]
fn random_writes_and_lookups_match_a_plain_map() {
    let path = new_path("tables.redb");
    let database = AppDatabase::create_new(&path).unwrap();
    let mut rng = Rng(1);
    let mut model = Model::new();
    for _ in 0..60 {
        let before = model.clone();
        let read_before = database.read().unwrap();
        let fails = rng.below(4) == 0;
        let result = database.write(|tx| {
            for _ in 0..rng.below(20) {
                write(tx, &mut model, &mut rng)?;
            }
            check(&tx.humans, &model);

            if fails {
                Err(TableErr::KeyExists)
            } else {
                Ok(())
            }
        });
        match result {
            Err(TableErr::KeyExists) if fails => model = before.clone(),
            result => result.unwrap(),
        }

        // The tables are opened on first use, here by two threads at once.
        let read = database.read().unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| check(&read.humans, &model));
            scope.spawn(|| check(&read.humans, &model));
        });
        check(&read_before.humans, &before);
    }
    drop(database);

    let database = AppDatabase::open_existing(&path).unwrap();
    check(&database.read().unwrap().humans, &model);
}

#[holobase]
#[derive(Debug, PartialEq)]
pub struct Place {
    id: u64,
    #[holobase(payload)]
    label: String,
}

impl Place {
    fn new(label: &str) -> Self {
        Self {
            id: 1,
            label: label.to_owned(),
        }
    }
}

record_table!(Place, Place, pub Places, 1);

/// A payload field does not make it another key.
#[test]
fn a_refused_insert_keeps_the_stored_key_and_record() {
    let database = AppDatabase::create_new(new_path("payload.redb")).unwrap();
    let first = Place::new("first");
    database
        .write(|tx| tx.places.insert(&first, &first))
        .unwrap();
    // redb rewrites the key too when the record has another length.
    let other = Place::new("a longer label");
    let refused = database.write(|tx| Ok::<_, TableErr>(tx.places.insert(&other, &other)));
    assert!(matches!(refused, Ok(Err(TableErr::KeyExists))));

    let places = database.read().unwrap().places;
    let (key, record) = places.range(..).unwrap().next().unwrap().unwrap();
    assert_eq!(key.to_owned().unwrap(), first);
    assert_eq!(record.to_owned().unwrap(), first);

    // The random writes only go to a table with indexes.
    database
        .write(|tx| {
            assert!(tx.places.replace(&first, &first)?);
            assert!(tx.places.remove(&first)?);
            assert!(!tx.places.replace(&first, &first)?);
            assert!(!tx.places.remove(&first)?);

            Ok::<_, TableErr>(())
        })
        .unwrap();
}
