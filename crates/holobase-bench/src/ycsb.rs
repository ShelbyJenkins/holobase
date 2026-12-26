//! Holobase Bench - YCSB
//! ======================
//!
//! The core workloads of the Yahoo! Cloud Serving Benchmark. They follow its files
//! `workloada` to `workloadf` and its `CoreWorkload` in
//! <https://github.com/brianfrankcooper/YCSB>, with one client.

use crate::{data::*, sqlite::*, store::*};
use holobase::{database, holobase, logical::TableErr, record_table};
use rusqlite::{Row, params, params_from_iter};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    iter,
    ops::Bound,
    path::Path,
};

#[holobase]
#[derive(Hash)]
pub struct Record {
    pub fields: [String; 10],
}

impl Record {
    fn new(rng: &mut Rng) -> Self {
        Self {
            fields: core::array::from_fn(|_| Self::field(rng)),
        }
    }

    fn field(rng: &mut Rng) -> String {
        rng.text(100, 101)
    }

    /// The whole record is there, but only a little of it is needed to notice a wrong one.
    fn sum(self) -> u64 {
        let first = |field: &String| u64::from(field.as_bytes()[0]);

        black_box(self).fields.iter().map(first).sum()
    }
}

pub enum Operation {
    Read(String),
    Update(Update),
    Insert(String, Box<Record>),
    Scan {
        start: String,
        limit: usize,
    },
    /// A read and then an update, which are two transactions.
    ReadModifyWrite(Update),
    Remove(String),
}

/// A new value for one field.
pub struct Update {
    key: String,
    field: usize,
    value: String,
}

/// Which records are read and changed the most.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Popular {
    /// The same few, which are spread over all keys.
    Few,
    Latest,
}

/// How many of 100 operations are of each kind.
pub struct Mix {
    letter: u8,
    read: u64,
    update: u64,
    insert: u64,
    scan: u64,
    read_modify_write: u64,
    popular: Popular,
}

impl Mix {
    const NONE: Self = Self {
        letter: 0,
        read: 0,
        update: 0,
        insert: 0,
        scan: 0,
        read_modify_write: 0,
        popular: Popular::Few,
    };
    pub const A: Self = Self {
        letter: b'A',
        read: 50,
        update: 50,
        ..Self::NONE
    };
    pub const B: Self = Self {
        letter: b'B',
        read: 95,
        update: 5,
        ..Self::NONE
    };
    pub const C: Self = Self {
        letter: b'C',
        read: 100,
        ..Self::NONE
    };
    pub const D: Self = Self {
        letter: b'D',
        read: 95,
        insert: 5,
        popular: Popular::Latest,
        ..Self::NONE
    };
    pub const E: Self = Self {
        letter: b'E',
        scan: 95,
        insert: 5,
        ..Self::NONE
    };
    pub const F: Self = Self {
        letter: b'F',
        read: 50,
        read_modify_write: 50,
        ..Self::NONE
    };

    const MAX_SCAN: u64 = 100;

    pub fn work(&self, data: &Data, round: usize, operations: usize) -> Work<Operation> {
        let rng = &mut Rng::new(self.letter.into(), round);
        let mut count = data.rows;
        // Some of these keys do not exist yet, so that the popular ones stay the same while
        // records are inserted.
        let keys = data.rows + operations as u64 * self.insert * 2 / 100 + 1;
        let few = Zipfian::few();
        let mut latest = Zipfian::new(match self.popular {
            Popular::Few => 0,
            Popular::Latest => data.rows,
        });
        let mut undo = vec![];
        let mut one = |_| {
            let mut key = |rng: &mut Rng| {
                let number = match self.popular {
                    Popular::Few => iter::repeat_with(|| Self::scramble(few.next(rng)) % keys)
                        .find(|number| *number < count)
                        .unwrap(),
                    Popular::Latest => {
                        latest.grow(count);
                        count - 1 - latest.next(rng)
                    }
                };
                Self::key(number)
            };
            let update = |key, rng: &mut Rng| Update {
                key,
                field: rng.below(10) as usize,
                value: Record::field(rng),
            };
            let mut kind = rng.below(100);
            let mut is = |share| match kind.checked_sub(share) {
                Some(rest) => {
                    kind = rest;
                    false
                }
                None => true,
            };

            if is(self.read) {
                Operation::Read(key(rng))
            } else if is(self.update) {
                Operation::Update(update(key(rng), rng))
            } else if is(self.insert) {
                let key = Self::key(count);
                count += 1;
                undo.push(Operation::Remove(key.clone()));
                Operation::Insert(key, Box::new(Record::new(rng)))
            } else if is(self.scan) {
                Operation::Scan {
                    start: key(rng),
                    limit: 1 + rng.below(Self::MAX_SCAN) as usize,
                }
            } else if is(self.read_modify_write) {
                Operation::ReadModifyWrite(update(key(rng), rng))
            } else {
                unreachable!("the shares are 100 together")
            }
        };
        let steps = Vec::from_iter((0..operations).map(&mut one));

        Work {
            steps,
            operations,
            undo: (self.read < 100).then_some(undo),
        }
    }

    /// Records are inserted in the order of their numbers, but not of their keys.
    fn key(number: u64) -> String {
        format!("user{}", Self::scramble(number))
    }

    /// FNV-1a.
    fn scramble(number: u64) -> u64 {
        let hash = number
            .to_le_bytes()
            .iter()
            .fold(0xCBF2_9CE4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(1_099_511_628_211)
            });

        hash.cast_signed().unsigned_abs()
    }

    fn records(data: &Data) -> impl Iterator<Item = (String, Record)> {
        let mut rng = Rng::new(0, 0);

        (0..data.rows).map(move |number| (Self::key(number), Record::new(&mut rng)))
    }
}

/// Picks numbers from 0 on, and the smaller ones much more often. From "Quickly Generating
/// Billion-Record Synthetic Databases" by Gray and others.
struct Zipfian {
    count: u64,
    /// The sum of `1 / number.powf(THETA)` for all numbers up to `count`.
    zeta: f64,
}

impl Zipfian {
    const THETA: f64 = 0.99;

    fn new(count: u64) -> Self {
        let mut zipfian = Self {
            count: 0,
            zeta: 0.0,
        };
        zipfian.grow(count);

        zipfian
    }

    /// YCSB always picks from this many and scrambles the result.
    fn few() -> Self {
        Self {
            count: 10_000_000_001,
            zeta: 26.469_028_201_783_02,
        }
    }

    fn grow(&mut self, count: u64) {
        for number in self.count + 1..=count {
            self.zeta += (number as f64).powf(-Self::THETA);
        }
        self.count = count;
    }

    fn next(&self, rng: &mut Rng) -> u64 {
        let two = 1.0 + 0.5_f64.powf(Self::THETA);
        let at = rng.fraction();
        let sum = at * self.zeta;
        if sum < 1.0 {
            return 0;
        }
        if sum < two {
            return 1;
        }
        let rest = 1.0 - Self::THETA;
        let eta = (1.0 - (2.0 / self.count as f64).powf(rest)) / (1.0 - two / self.zeta);

        (self.count as f64 * (eta * at - eta + 1.0).powf(1.0 / rest)) as u64
    }
}

record_table!(String, Record, pub UserTable, 1);

database! {
    pub Ycsb {
        usertable: UserTable<1>,
    }
}

impl Ycsb {
    fn get(&self, key: &str) -> u64 {
        let usertable = self.read().unwrap().usertable;
        let record = usertable.get(key).unwrap().unwrap();

        record.to_owned().unwrap().sum()
    }

    fn update(&self, Update { key, field, value }: &Update) {
        self.write(|tx| {
            let mut record = tx.usertable.get(key)?.unwrap().to_owned()?;
            record.fields[*field].clone_from(value);
            assert!(tx.usertable.replace(key, &record)?);

            Ok::<_, TableErr>(())
        })
        .unwrap();
    }

    fn run_one(&self, operation: &Operation) -> u64 {
        match operation {
            Operation::Read(key) => self.get(key),
            Operation::Update(update) => {
                self.update(update);
                0
            }
            Operation::Insert(key, record) => {
                self.write(|tx| tx.usertable.insert(key, record)).unwrap();
                0
            }
            Operation::Scan { start, limit } => {
                let usertable = self.read().unwrap().usertable;
                let keys = (Bound::Included(start.as_str()), Bound::Unbounded);
                let records = usertable.range(keys).unwrap().take(*limit);
                records
                    .map(|row| row.unwrap().1.to_owned().unwrap().sum())
                    .sum()
            }
            Operation::ReadModifyWrite(update) => {
                let sum = self.get(&update.key);
                self.update(update);
                sum
            }
            Operation::Remove(key) => {
                assert!(self.write(|tx| tx.usertable.remove(key)).unwrap());
                0
            }
        }
    }
}

impl Runs<Operation> for Ycsb {
    fn load(dir: &Path, _: Setup, data: &Data) -> Self {
        let app = Self::create_new(dir.join("ycsb.redb")).unwrap();
        app.write(|tx| {
            Mix::records(data).try_for_each(|(key, record)| tx.usertable.insert(&key, &record))
        })
        .unwrap();

        app
    }

    fn run(&self, operations: &[Operation]) -> u64 {
        operations.iter().map(|one| self.run_one(one)).sum()
    }

    fn settle(&self) {}

    fn hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for row in self.read().unwrap().usertable.range(..).unwrap() {
            let (key, record) = row.unwrap();
            (key.to_owned().unwrap(), record.to_owned().unwrap()).hash(&mut hasher);
        }

        hasher.finish()
    }
}

impl Record {
    /// The table of YCSB's own JDBC client. `WITHOUT ROWID` would put a part of every
    /// record on a page of its own, because they are larger than a quarter of a page.
    const TABLE: &'static str = "
        CREATE TABLE usertable (
            ycsb_key TEXT PRIMARY KEY NOT NULL, field0 TEXT NOT NULL, field1 TEXT NOT NULL,
            field2 TEXT NOT NULL, field3 TEXT NOT NULL, field4 TEXT NOT NULL,
            field5 TEXT NOT NULL, field6 TEXT NOT NULL, field7 TEXT NOT NULL,
            field8 TEXT NOT NULL, field9 TEXT NOT NULL
        ) STRICT;";
    const UPDATES: [&'static str; 10] = [
        "UPDATE usertable SET field0 = ?2 WHERE ycsb_key = ?1",
        "UPDATE usertable SET field1 = ?2 WHERE ycsb_key = ?1",
        "UPDATE usertable SET field2 = ?2 WHERE ycsb_key = ?1",
        "UPDATE usertable SET field3 = ?2 WHERE ycsb_key = ?1",
        "UPDATE usertable SET field4 = ?2 WHERE ycsb_key = ?1",
        "UPDATE usertable SET field5 = ?2 WHERE ycsb_key = ?1",
        "UPDATE usertable SET field6 = ?2 WHERE ycsb_key = ?1",
        "UPDATE usertable SET field7 = ?2 WHERE ycsb_key = ?1",
        "UPDATE usertable SET field8 = ?2 WHERE ycsb_key = ?1",
        "UPDATE usertable SET field9 = ?2 WHERE ycsb_key = ?1",
    ];
    const INSERT: &'static str = "INSERT INTO usertable VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

    fn from_row(row: &Row<'_>) -> Self {
        Self {
            fields: core::array::from_fn(|at| row.get_unwrap(1 + at)),
        }
    }

    fn insert(&self, insert: &mut Statement<'_>, key: &String) {
        insert.run(params_from_iter(iter::once(key).chain(&self.fields)));
    }
}

impl Runs<Operation> for Sqlite {
    fn load(dir: &Path, setup: Setup, data: &Data) -> Self {
        let store = Self::new(dir, setup, 1);
        store.connection.execute_batch(Record::TABLE).unwrap();
        let mut insert = store.lookup(Record::INSERT);
        store.transaction("BEGIN IMMEDIATE", || {
            Mix::records(data).for_each(|(key, record)| record.insert(&mut insert, &key))
        });
        drop(insert);
        store.finish_loading();

        store
    }

    fn run(&self, operations: &[Operation]) -> u64 {
        let mut get = self.lookup("SELECT * FROM usertable WHERE ycsb_key = ?1");
        let mut updates = Record::UPDATES.map(|sql| self.lookup(sql));
        let mut insert = self.lookup(Record::INSERT);
        let mut scan =
            self.lookup("SELECT * FROM usertable WHERE ycsb_key >= ?1 ORDER BY ycsb_key LIMIT ?2");
        let mut remove = self.lookup("DELETE FROM usertable WHERE ycsb_key = ?1");
        let mut get = |key: &String| get.one([key], |row| Ok(Record::from_row(row).sum()));
        let mut update = |Update { key, field, value }: &Update| {
            assert_eq!(updates[*field].run([key, value]), 1);
        };

        let run_one = |operation: &Operation| match operation {
            Operation::Read(key) => get(key),
            Operation::Update(change) => {
                update(change);
                0
            }
            Operation::Insert(key, record) => {
                record.insert(&mut insert, key);
                0
            }
            Operation::Scan { start, limit } => scan.each(params![start, *limit as i64], |row| {
                Ok(Record::from_row(row).sum())
            }),
            Operation::ReadModifyWrite(change) => {
                let sum = get(&change.key);
                update(change);
                sum
            }
            Operation::Remove(key) => {
                assert_eq!(remove.run([key]), 1);
                0
            }
        };

        operations.iter().map(run_one).sum()
    }

    fn settle(&self) {
        self.checkpoint("RESTART");
    }

    fn hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.scan("SELECT * FROM usertable ORDER BY ycsb_key")
            .each([], |row| {
                (row.get::<_, String>(0)?, Record::from_row(row)).hash(&mut hasher);
                Ok(0)
            });

        hasher.finish()
    }
}
